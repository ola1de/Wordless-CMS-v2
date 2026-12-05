//! One request's ad context: what the public renderer loads.
//!
//! Best-effort throughout: a failure to load settings or units
//! means "no ads on this page", never a failed page.

use wordless_db::{row::row_text, Db, Param, Row};
use wordless_kernel::error::WordlessError;

use crate::model::{AdsPageContext, PageAds, Placement};
use crate::settings::load_settings;
use crate::store::list_units;

/// The `_wl_ads` postmeta key (see [`PageAds`]).
pub const ADS_META_KEY: &str = "_wl_ads";

/// Load the context for one request: settings + enabled units,
/// filtered for this page/post when `post_id` is given (the `_wl_ads`
/// postmeta choice) and for the page kind (`show_on`: `all` /
/// `posts` / `pages`). `post_kind` is `"post"` / `"page"` / `""`
/// (lists and other pages).
pub async fn load_ads_context(
    db: &dyn Db,
    site_id: i64,
    post_id: Option<i64>,
    post_kind: &str,
    consent: crate::model::ConsentState,
) -> Result<AdsPageContext, WordlessError> {
    let settings = load_settings(db).await.unwrap_or_default();
    let mut units = list_units(db, site_id).await.unwrap_or_default();
    units.retain(|u| u.enabled);
    if !post_kind.is_empty() {
        units.retain(|u| {
            u.show_on == "all"
                || (post_kind == "post" && u.show_on == "posts")
                || (post_kind == "page" && u.show_on == "pages")
        });
    }
    if let Some(post_id) = post_id {
        if let Ok(Some(choice)) = read_page_ads(db, site_id, post_id).await {
            units.retain(|u| choice.placement_allowed(u.placement));
        }
    }
    Ok(AdsPageContext {
        settings,
        units,
        consent,
    })
}

/// Read one post's `_wl_ads` choice, if it stored one.
pub async fn read_page_ads(
    db: &dyn Db,
    site_id: i64,
    post_id: i64,
) -> Result<Option<PageAds>, WordlessError> {
    let row: Option<Row> = db
        .prepare(
            "SELECT meta_value FROM wp_postmeta WHERE post_id = ? AND meta_key = ? AND site_id = ? LIMIT 1",
        )
        .bind(vec![
            Param::Integer(post_id),
            Param::Text(ADS_META_KEY.to_string()),
            Param::Integer(site_id),
        ])
        .first()
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(PageAds::parse_lenient(&row_text(&row, "meta_value")))
}

/// Filter an already-loaded context for one post (the worker calls
/// this in `render_post_page`, where the post is known but the
/// context was loaded site-wide): `show_on` (`all` / `posts` /
/// `pages`) plus the `_wl_ads` postmeta choice. Returns the filtered
/// context.
pub async fn filter_context_for_post(
    db: &dyn Db,
    site_id: i64,
    post_id: i64,
    post_kind: &str,
    mut ctx: AdsPageContext,
) -> AdsPageContext {
    if !post_kind.is_empty() {
        ctx.units.retain(|u| {
            u.show_on == "all"
                || (post_kind == "post" && u.show_on == "posts")
                || (post_kind == "page" && u.show_on == "pages")
        });
    }
    if let Ok(Some(choice)) = read_page_ads(db, site_id, post_id).await {
        ctx.units
            .retain(|u| choice.placement_allowed(u.placement));
    }
    ctx
}

/// True when a placement has an enabled unit in this context.
pub fn placement_has_units(ctx: &AdsPageContext, placement: Placement) -> bool {
    ctx.units
        .iter()
        .any(|u| u.enabled && u.placement == placement)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AdSettings, ConsentState, Network};
    use crate::store::{create_unit, AdUnitInput};
    use crate::test_support::{block_on, TestDb};
    use wordless_db::Param;

    fn input() -> AdUnitInput {
        AdUnitInput {
            name: "In-content AdSense".to_string(),
            placement: Placement::InContent,
            network: Network::Adsense,
            slot: "1234567890".to_string(),
            format: crate::model::AdFormat::InArticle,
            enabled: true,
            show_on: "posts".to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn context_respects_show_on_and_page_choice() {
        let db = TestDb::new();
        block_on(async {
            let mut s = AdSettings::default();
            s.adsense_publisher_id = "ca-pub-1234567890123456".to_string();
            crate::settings::save_settings(&db, &s).await.unwrap();
            let unit = create_unit(&db, 1, &input(), &s).await.unwrap();
            // A page kind never sees a posts-only unit.
            let ctx = load_ads_context(&db, 1, None, "page", ConsentState::Unknown)
                .await
                .unwrap();
            assert!(ctx.units.is_empty());
            // A post kind does.
            let ctx = load_ads_context(&db, 1, None, "post", ConsentState::Unknown)
                .await
                .unwrap();
            assert_eq!(ctx.units.len(), 1);
            // …until the post turns in-content off.
            db.prepare(
                "INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, ?, ?, ?)",
            )
            .bind(vec![
                Param::Integer(42),
                Param::Text(ADS_META_KEY.to_string()),
                Param::Text(r#"{"disabled_placements":["in-content"]}"#.to_string()),
                Param::Integer(1),
            ])
            .run()
            .await
            .unwrap();
            let ctx = load_ads_context(&db, 1, Some(42), "post", ConsentState::Unknown)
                .await
                .unwrap();
            assert!(ctx.units.is_empty());
            // A different post is unaffected.
            let ctx = load_ads_context(&db, 1, Some(43), "post", ConsentState::Unknown)
                .await
                .unwrap();
            assert_eq!(ctx.units.len(), 1);
            let _ = unit;
        });
    }

    #[test]
    fn context_without_a_post_is_site_wide() {
        let db = TestDb::new();
        block_on(async {
            // No settings, no units: an empty but valid context.
            let ctx = load_ads_context(&db, 1, None, "", ConsentState::Unknown)
                .await
                .unwrap();
            assert!(ctx.units.is_empty());
            assert!(!ctx.has_anything_to_render());
        });
    }
}
