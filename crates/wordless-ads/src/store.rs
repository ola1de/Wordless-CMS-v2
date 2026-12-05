//! Ad-unit storage (`wl_ads_units`, migration `0030_ads.sql`).
//!
//! Units are per-site (`site_id`). Everything here is plain SQL
//! over the `Db` trait, same pattern as the analytics crate.

use wordless_db::{
    row::{row_int, row_opt_text, row_text},
    Db, Param, Row,
};
use wordless_kernel::{error::WordlessError, time::now_iso};

use crate::model::{AdFormat, AdSettings, AdUnit, Network, Placement};

/// The column as an integer, or `None` when it is missing, null or
/// non-numeric (there is no `row_opt_int` in `wordless-db`).
fn row_opt_int(row: &Row, key: &str) -> Option<i64> {
    match row.get(key) {
        Some(serde_json::Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f as i64)),
        Some(serde_json::Value::String(s)) => s.parse::<i64>().ok(),
        _ => None,
    }
}

fn unit_from_row(row: &Row) -> AdUnit {
    AdUnit {
        id: row_int(row, "id"),
        site_id: row_int(row, "site_id"),
        name: row_text(row, "name"),
        placement: Placement::parse(&row_text(row, "placement")).unwrap_or(Placement::Sidebar),
        network: Network::parse(&row_text(row, "network")).unwrap_or(Network::Generic),
        slot: row_text(row, "slot"),
        format: AdFormat::parse(&row_text(row, "format")).unwrap_or(AdFormat::Responsive),
        width: row_opt_int(row, "width").map(|v| v as u32),
        height: row_opt_int(row, "height").map(|v| v as u32),
        layout_key: row_opt_text(row, "layout_key").unwrap_or_default(),
        custom_code: row_opt_text(row, "custom_code").unwrap_or_default(),
        script_url: row_opt_text(row, "script_url").unwrap_or_default(),
        house_image_url: row_opt_text(row, "house_image_url").unwrap_or_default(),
        house_link_url: row_opt_text(row, "house_link_url").unwrap_or_default(),
        house_alt: row_opt_text(row, "house_alt").unwrap_or_default(),
        after_paragraphs: row_opt_int(row, "after_paragraphs").map(|v| v as u32),
        every_n: row_opt_int(row, "every_n").map(|v| v as u32),
        show_on: row_text(row, "show_on"),
        enabled: row_int(row, "enabled") != 0,
        house_clicks: row_int(row, "house_clicks"),
        created_at: row_text(row, "created_at"),
        updated_at: row_text(row, "updated_at"),
    }
}

/// The fields a create / update carries (no id, no counters).
#[derive(Debug, Clone, Default)]
pub struct AdUnitInput {
    pub name: String,
    pub placement: Placement,
    pub network: Network,
    pub slot: String,
    pub format: AdFormat,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub layout_key: String,
    pub custom_code: String,
    pub script_url: String,
    pub house_image_url: String,
    pub house_link_url: String,
    pub house_alt: String,
    pub after_paragraphs: Option<u32>,
    pub every_n: Option<u32>,
    pub show_on: String,
    pub enabled: bool,
}

impl AdUnitInput {
    fn to_unit(&self, id: i64, site_id: i64, house_clicks: i64, now: &str) -> AdUnit {
        AdUnit {
            id,
            site_id,
            name: self.name.clone(),
            placement: self.placement,
            network: self.network,
            slot: self.slot.clone(),
            format: self.format,
            width: self.width,
            height: self.height,
            layout_key: self.layout_key.clone(),
            custom_code: self.custom_code.clone(),
            script_url: self.script_url.clone(),
            house_image_url: self.house_image_url.clone(),
            house_link_url: self.house_link_url.clone(),
            house_alt: self.house_alt.clone(),
            after_paragraphs: self.after_paragraphs,
            every_n: self.every_n,
            show_on: if self.show_on.is_empty() {
                "all".to_string()
            } else {
                self.show_on.clone()
            },
            enabled: self.enabled,
            house_clicks,
            created_at: now.to_string(),
            updated_at: now.to_string(),
        }
    }
}

const COLUMNS: &str = "site_id, name, placement, network, slot, format, width, height, layout_key, custom_code, script_url, house_image_url, house_link_url, house_alt, after_paragraphs, every_n, show_on, enabled, created_at, updated_at";

fn params_for(input: &AdUnitInput, site_id: i64, now: &str) -> Vec<Param> {
    vec![
        Param::Integer(site_id),
        Param::Text(input.name.clone()),
        Param::Text(input.placement.name().to_string()),
        Param::Text(input.network.name().to_string()),
        Param::Text(input.slot.clone()),
        Param::Text(input.format.name().to_string()),
        opt_int(input.width),
        opt_int(input.height),
        Param::Text(input.layout_key.clone()),
        Param::Text(input.custom_code.clone()),
        Param::Text(input.script_url.clone()),
        Param::Text(input.house_image_url.clone()),
        Param::Text(input.house_link_url.clone()),
        Param::Text(input.house_alt.clone()),
        opt_int(input.after_paragraphs),
        opt_int(input.every_n),
        Param::Text(if input.show_on.is_empty() {
            "all".to_string()
        } else {
            input.show_on.clone()
        }),
        Param::Integer(if input.enabled { 1 } else { 0 }),
        Param::Text(now.to_string()),
        Param::Text(now.to_string()),
    ]
}

fn opt_int(v: Option<u32>) -> Param {
    match v {
        Some(n) => Param::Integer(n as i64),
        None => Param::Null,
    }
}

/// Create one unit. Validates against the site settings first.
pub async fn create_unit(
    db: &dyn Db,
    site_id: i64,
    input: &AdUnitInput,
    settings: &AdSettings,
) -> Result<AdUnit, WordlessError> {
    let probe = input.to_unit(0, site_id, 0, "");
    if let Some(problem) = probe.validation_error(settings) {
        return Err(WordlessError::new("invalid_ad_unit", 400, &problem));
    }
    let now = now_iso();
    let meta = db
        .prepare(&format!(
            "INSERT INTO wl_ads_units ({COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        ))
        .bind(params_for(input, site_id, &now))
        .run()
        .await?;
    let id = meta.last_row_id.unwrap_or(0);
    Ok(input.to_unit(id, site_id, 0, &now))
}

/// Every unit on a site, newest last (creation order — the render
/// order within a placement).
pub async fn list_units(db: &dyn Db, site_id: i64) -> Result<Vec<AdUnit>, WordlessError> {
    let rows: Vec<Row> = db
        .prepare("SELECT * FROM wl_ads_units WHERE site_id = ? ORDER BY id ASC")
        .bind(vec![Param::Integer(site_id)])
        .all()
        .await?;
    Ok(rows.iter().map(unit_from_row).collect())
}

/// One unit, or `None`.
pub async fn get_unit(
    db: &dyn Db,
    site_id: i64,
    id: i64,
) -> Result<Option<AdUnit>, WordlessError> {
    let row: Option<Row> = db
        .prepare("SELECT * FROM wl_ads_units WHERE site_id = ? AND id = ? LIMIT 1")
        .bind(vec![Param::Integer(site_id), Param::Integer(id)])
        .first()
        .await?;
    Ok(row.as_ref().map(unit_from_row))
}

/// Update one unit. Returns the updated unit, or `None` when the id
/// does not exist on this site. House clicks survive an update.
pub async fn update_unit(
    db: &dyn Db,
    site_id: i64,
    id: i64,
    input: &AdUnitInput,
    settings: &AdSettings,
) -> Result<Option<AdUnit>, WordlessError> {
    let Some(existing) = get_unit(db, site_id, id).await? else {
        return Ok(None);
    };
    let probe = input.to_unit(id, site_id, existing.house_clicks, "");
    if let Some(problem) = probe.validation_error(settings) {
        return Err(WordlessError::new("invalid_ad_unit", 400, &problem));
    }
    let now = now_iso();
    // The UPDATE takes the same values as the INSERT minus site_id
    // and created_at, plus the WHERE keys — built directly so the
    // placeholder count cannot drift from params_for.
    let params = vec![
        Param::Text(input.name.clone()),
        Param::Text(input.placement.name().to_string()),
        Param::Text(input.network.name().to_string()),
        Param::Text(input.slot.clone()),
        Param::Text(input.format.name().to_string()),
        opt_int(input.width),
        opt_int(input.height),
        Param::Text(input.layout_key.clone()),
        Param::Text(input.custom_code.clone()),
        Param::Text(input.script_url.clone()),
        Param::Text(input.house_image_url.clone()),
        Param::Text(input.house_link_url.clone()),
        Param::Text(input.house_alt.clone()),
        opt_int(input.after_paragraphs),
        opt_int(input.every_n),
        Param::Text(if input.show_on.is_empty() {
            "all".to_string()
        } else {
            input.show_on.clone()
        }),
        Param::Integer(if input.enabled { 1 } else { 0 }),
        Param::Text(now.clone()),
        Param::Integer(site_id),
        Param::Integer(id),
    ];
    db.prepare(
        "UPDATE wl_ads_units SET name = ?, placement = ?, network = ?, slot = ?, format = ?, width = ?, height = ?, layout_key = ?, custom_code = ?, script_url = ?, house_image_url = ?, house_link_url = ?, house_alt = ?, after_paragraphs = ?, every_n = ?, show_on = ?, enabled = ?, updated_at = ? WHERE site_id = ? AND id = ?",
    )
    .bind(params)
    .run()
    .await?;
    Ok(Some(input.to_unit(id, site_id, existing.house_clicks, &now)))
}

/// Delete one unit. Returns true when a row was removed.
pub async fn delete_unit(db: &dyn Db, site_id: i64, id: i64) -> Result<bool, WordlessError> {
    let done = db
        .prepare("DELETE FROM wl_ads_units WHERE site_id = ? AND id = ?")
        .bind(vec![Param::Integer(site_id), Param::Integer(id)])
        .run()
        .await?;
    Ok(done.changes > 0)
}

/// Count one real click on a house ad (through `/api/ads/click`).
/// Only house units count — a click on a network unit is the
/// network's business, not ours. Returns false when the unit is not
/// a house ad on this site.
pub async fn record_house_click(db: &dyn Db, site_id: i64, id: i64) -> Result<bool, WordlessError> {
    let Some(unit) = get_unit(db, site_id, id).await? else {
        return Ok(false);
    };
    if unit.network != Network::House {
        return Ok(false);
    }
    db.prepare("UPDATE wl_ads_units SET house_clicks = house_clicks + 1 WHERE site_id = ? AND id = ?")
        .bind(vec![Param::Integer(site_id), Param::Integer(id)])
        .run()
        .await?;
    Ok(true)
}

/// The placement inventory for the admin: every placement with its
/// units (enabled and disabled — the admin shows both) and the
/// honest reporting note per unit.
pub async fn inventory(
    db: &dyn Db,
    site_id: i64,
) -> Result<Vec<crate::model::PlacementInventory>, WordlessError> {
    let units = list_units(db, site_id).await?;
    Ok(Placement::ALL
        .iter()
        .map(|p| {
            let placed: Vec<AdUnit> = units
                .iter()
                .filter(|u| u.placement == *p)
                .cloned()
                .collect();
            let reporting = placed
                .iter()
                .map(crate::model::PlacementInventory::for_unit)
                .collect();
            crate::model::PlacementInventory {
                placement: *p,
                units: placed,
                reporting,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{block_on, TestDb};

    fn settings_with_adsense() -> AdSettings {
        let mut s = AdSettings::default();
        s.adsense_publisher_id = "ca-pub-1234567890123456".to_string();
        s
    }

    fn input() -> AdUnitInput {
        AdUnitInput {
            name: "Sidebar display".to_string(),
            placement: Placement::Sidebar,
            network: Network::Adsense,
            slot: "1234567890".to_string(),
            format: AdFormat::Responsive,
            enabled: true,
            show_on: "all".to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn crud_round_trip() {
        let db = TestDb::new();
        block_on(async {
            let settings = settings_with_adsense();
            let created = create_unit(&db, 1, &input(), &settings).await.unwrap();
            assert!(created.id > 0);
            assert_eq!(created.house_clicks, 0);
            let listed = list_units(&db, 1).await.unwrap();
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].name, "Sidebar display");
            let mut upd = input();
            upd.name = "Renamed".to_string();
            let updated = update_unit(&db, 1, created.id, &upd, &settings)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(updated.name, "Renamed");
            assert!(delete_unit(&db, 1, created.id).await.unwrap());
            assert!(list_units(&db, 1).await.unwrap().is_empty());
            // Other sites never see this site's units.
            let other = create_unit(&db, 2, &input(), &settings).await.unwrap();
            assert!(list_units(&db, 1).await.unwrap().is_empty());
            assert_eq!(list_units(&db, 2).await.unwrap().len(), 1);
            assert!(get_unit(&db, 1, other.id).await.unwrap().is_none());
        });
    }

    #[test]
    fn invalid_unit_is_refused_before_the_write() {
        let db = TestDb::new();
        block_on(async {
            let settings = AdSettings::default(); // no publisher id
            let err = create_unit(&db, 1, &input(), &settings).await.unwrap_err();
            assert_eq!(err.code, "invalid_ad_unit");
            assert!(list_units(&db, 1).await.unwrap().is_empty());
        });
    }

    #[test]
    fn house_clicks_count_only_for_house_ads() {
        let db = TestDb::new();
        block_on(async {
            let settings = settings_with_adsense();
            let network_unit = create_unit(&db, 1, &input(), &settings).await.unwrap();
            assert!(!record_house_click(&db, 1, network_unit.id).await.unwrap());
            let mut house = input();
            house.network = Network::House;
            house.slot.clear();
            house.house_image_url = "https://example.com/banner.png".to_string();
            house.house_link_url = "/courses".to_string();
            let house_unit = create_unit(&db, 1, &house, &settings).await.unwrap();
            assert!(record_house_click(&db, 1, house_unit.id).await.unwrap());
            assert!(record_house_click(&db, 1, house_unit.id).await.unwrap());
            let back = get_unit(&db, 1, house_unit.id).await.unwrap().unwrap();
            assert_eq!(back.house_clicks, 2);
        });
    }

    #[test]
    fn inventory_groups_by_placement() {
        let db = TestDb::new();
        block_on(async {
            let settings = settings_with_adsense();
            create_unit(&db, 1, &input(), &settings).await.unwrap();
            let inv = inventory(&db, 1).await.unwrap();
            assert_eq!(inv.len(), Placement::ALL.len());
            let sidebar = inv.iter().find(|i| i.placement == Placement::Sidebar).unwrap();
            assert_eq!(sidebar.units.len(), 1);
            assert_eq!(sidebar.reporting.len(), 1);
            assert!(sidebar.reporting[0].clicks.is_none());
            assert!(sidebar.reporting[0].impressions.is_none());
            assert!(sidebar.reporting[0].note.contains("Not reported by network"));
            let header = inv.iter().find(|i| i.placement == Placement::Header).unwrap();
            assert!(header.units.is_empty());
        });
    }
}
