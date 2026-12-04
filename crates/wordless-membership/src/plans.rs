//! Membership plans (`wl_membership_plans`, migration 0024).
//!
//! Money is integer minor units (kobo) — the v2 rule, unchanged.
//! Formatting to `₦25,000` happens at render time (admin + public
//! paywall), never in storage.

use serde::Serialize;
use wordless_db::row::{row_int, row_text};
use wordless_db::{Db, Param, Row};
use wordless_kernel::error::{bad_request, not_found, WordlessError};
use wordless_kernel::time::now_iso;

/// Billing intervals. `one_time` with no `duration_days` is lifetime
/// access; `monthly` is 30 days and `yearly` 365 days at activation.
pub const INTERVALS: [&str; 3] = ["monthly", "yearly", "one_time"];

/// Days of access one interval buys (`None` = lifetime, one-time only).
pub fn interval_days(interval: &str, duration_days: Option<i64>) -> Option<i64> {
    match interval {
        "monthly" => Some(30),
        "yearly" => Some(365),
        "one_time" => duration_days,
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: i64,
    pub site_id: i64,
    pub name: String,
    pub slug: String,
    pub description: String,
    pub price_minor: i64,
    pub currency: String,
    pub interval: String,
    pub duration_days: Option<i64>,
    pub active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone)]
pub struct NewPlan {
    pub name: String,
    pub slug: String,
    pub description: String,
    pub price_minor: i64,
    pub currency: String,
    pub interval: String,
    pub duration_days: Option<i64>,
}

fn plan_from_row(row: &Row) -> Plan {
    Plan {
        id: row_int(row, "id"),
        site_id: row_int(row, "site_id"),
        name: row_text(row, "name"),
        slug: row_text(row, "slug"),
        description: row_text(row, "description"),
        price_minor: row_int(row, "price_minor"),
        currency: row_text(row, "currency"),
        interval: row_text(row, "interval"),
        duration_days: match row.get("duration_days") {
            Some(serde_json::Value::Number(n)) => n.as_i64(),
            _ => None,
        },
        active: row_int(row, "active") != 0,
        created_at: row_text(row, "created_at"),
        updated_at: row_text(row, "updated_at"),
    }
}

fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 62
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && slug.chars().next().map(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).unwrap_or(false)
}

fn validate(input: &NewPlan) -> Result<(), WordlessError> {
    if input.name.trim().is_empty() || input.name.chars().count() > 80 {
        return Err(bad_request("Plan name must be 1–80 characters."));
    }
    if !valid_slug(&input.slug) {
        return Err(bad_request(
            "Plan slug must be lowercase letters, digits and hyphens, starting with a letter or digit.",
        ));
    }
    if input.price_minor < 0 {
        return Err(bad_request("Plan price cannot be negative (kobo, whole naira have no kobo)."));
    }
    if !INTERVALS.contains(&input.interval.as_str()) {
        return Err(bad_request("Plan interval must be monthly, yearly or one_time."));
    }
    if let Some(days) = input.duration_days {
        if days <= 0 {
            return Err(bad_request("Plan duration_days must be a positive number of days."));
        }
    }
    if input.interval != "one_time" && input.duration_days.is_some() {
        return Err(bad_request(
            "duration_days only applies to one_time plans; monthly is 30 days and yearly is 365 days.",
        ));
    }
    Ok(())
}

pub async fn create_plan(db: &dyn Db, site_id: i64, input: NewPlan) -> Result<Plan, WordlessError> {
    validate(&input)?;
    let now = now_iso();
    let meta = db
        .prepare(
            "INSERT INTO wl_membership_plans (site_id, name, slug, description, price_minor, currency, interval, duration_days, active, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?)",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(input.name.trim().to_string()),
            Param::Text(input.slug.clone()),
            Param::Text(input.description.clone()),
            Param::Integer(input.price_minor),
            Param::Text(if input.currency.is_empty() { "NGN".to_string() } else { input.currency.clone() }),
            Param::Text(input.interval.clone()),
            match input.duration_days {
                Some(d) => Param::Integer(d),
                None => Param::Null,
            },
            Param::Text(now.clone()),
            Param::Text(now),
        ])
        .run()
        .await
        .map_err(|e| {
            let msg = e.to_string();
            if msg.contains("UNIQUE") {
                bad_request(&format!("A plan with slug \"{}\" already exists on this site.", input.slug))
            } else {
                WordlessError::from(e)
            }
        })?;
    let id = meta.last_row_id.unwrap_or(0);
    get_plan(db, site_id, id)
        .await?
        .ok_or_else(|| not_found(&format!("Plan {id} not found after creation.")))
}

pub async fn get_plan(db: &dyn Db, site_id: i64, id: i64) -> Result<Option<Plan>, WordlessError> {
    let row = db
        .prepare("SELECT * FROM wl_membership_plans WHERE id = ? AND site_id = ? LIMIT 1")
        .bind(vec![Param::Integer(id), Param::Integer(site_id)])
        .first()
        .await?;
    Ok(row.as_ref().map(plan_from_row))
}

pub async fn get_plan_by_slug(
    db: &dyn Db,
    site_id: i64,
    slug: &str,
) -> Result<Option<Plan>, WordlessError> {
    let row = db
        .prepare("SELECT * FROM wl_membership_plans WHERE slug = ? AND site_id = ? LIMIT 1")
        .bind(vec![Param::Text(slug.to_string()), Param::Integer(site_id)])
        .first()
        .await?;
    Ok(row.as_ref().map(plan_from_row))
}

/// All plans for a site, active first, then by price. Inactive plans
/// are listed too (the owner still manages them); the public plans
/// page and the gate only ever offer active ones.
pub async fn list_plans(db: &dyn Db, site_id: i64) -> Result<Vec<Plan>, WordlessError> {
    let rows = db
        .prepare(
            "SELECT * FROM wl_membership_plans WHERE site_id = ? ORDER BY active DESC, price_minor ASC, name ASC",
        )
        .bind(vec![Param::Integer(site_id)])
        .all()
        .await?;
    Ok(rows.iter().map(plan_from_row).collect())
}

/// Update a plan's editable fields. Price/interval changes never
/// rewrite existing subscriptions — a member keeps the terms they
/// paid for until their current period ends.
pub async fn update_plan(
    db: &dyn Db,
    site_id: i64,
    id: i64,
    input: NewPlan,
    active: bool,
) -> Result<Plan, WordlessError> {
    validate(&input)?;
    let Some(_) = get_plan(db, site_id, id).await? else {
        return Err(not_found(&format!("Plan {id} not found.")));
    };
    let now = now_iso();
    db.prepare(
        "UPDATE wl_membership_plans SET name = ?, slug = ?, description = ?, price_minor = ?, currency = ?, interval = ?, duration_days = ?, active = ?, updated_at = ? WHERE id = ? AND site_id = ?",
    )
    .bind(vec![
        Param::Text(input.name.trim().to_string()),
        Param::Text(input.slug.clone()),
        Param::Text(input.description.clone()),
        Param::Integer(input.price_minor),
        Param::Text(if input.currency.is_empty() { "NGN".to_string() } else { input.currency.clone() }),
        Param::Text(input.interval.clone()),
        match input.duration_days {
            Some(d) => Param::Integer(d),
            None => Param::Null,
        },
        Param::Integer(if active { 1 } else { 0 }),
        Param::Text(now),
        Param::Integer(id),
        Param::Integer(site_id),
    ])
    .run()
    .await
    .map_err(|e| {
        let msg = e.to_string();
        if msg.contains("UNIQUE") {
            bad_request(&format!("A plan with slug \"{}\" already exists on this site.", input.slug))
        } else {
            WordlessError::from(e)
        }
    })?;
    get_plan(db, site_id, id)
        .await?
        .ok_or_else(|| not_found(&format!("Plan {id} not found after update.")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{block_on, TestDb};

    fn plan(name: &str, slug: &str, price: i64, interval: &str) -> NewPlan {
        NewPlan {
            name: name.to_string(),
            slug: slug.to_string(),
            description: String::new(),
            price_minor: price,
            currency: "NGN".to_string(),
            interval: interval.to_string(),
            duration_days: None,
        }
    }

    #[test]
    fn create_and_list_plans() {
        let db = TestDb::new();
        let p = block_on(create_plan(&db, 1, plan("Members", "members", 250_000, "monthly"))).unwrap();
        assert_eq!(p.price_minor, 250_000);
        assert!(p.active);
        let list = block_on(list_plans(&db, 1)).unwrap();
        assert_eq!(list.len(), 1);
        assert!(block_on(list_plans(&db, 2)).unwrap().is_empty());
    }

    #[test]
    fn duplicate_slug_is_400() {
        let db = TestDb::new();
        block_on(create_plan(&db, 1, plan("Members", "members", 250_000, "monthly"))).unwrap();
        let err = block_on(create_plan(&db, 1, plan("Members 2", "members", 500_000, "monthly")))
            .unwrap_err();
        assert_eq!(err.status, 400);
    }

    #[test]
    fn bad_inputs_are_400() {
        let db = TestDb::new();
        assert!(block_on(create_plan(&db, 1, plan("", "x", 0, "monthly"))).is_err());
        assert!(block_on(create_plan(&db, 1, plan("X", "Bad Slug", 0, "monthly"))).is_err());
        assert!(block_on(create_plan(&db, 1, plan("X", "x", -1, "monthly"))).is_err());
        assert!(block_on(create_plan(&db, 1, plan("X", "x", 0, "weekly"))).is_err());
        assert!(block_on(create_plan(
            &db,
            1,
            NewPlan { duration_days: Some(90), ..plan("X", "x", 0, "monthly") }
        ))
        .is_err());
        // One-time with an explicit duration is fine (90 days of access).
        assert!(block_on(create_plan(
            &db,
            1,
            NewPlan { duration_days: Some(90), ..plan("Course", "course", 50_000, "one_time") }
        ))
        .is_ok());
    }

    #[test]
    fn interval_days_are_fixed() {
        assert_eq!(interval_days("monthly", None), Some(30));
        assert_eq!(interval_days("yearly", None), Some(365));
        assert_eq!(interval_days("one_time", None), None);
        assert_eq!(interval_days("one_time", Some(90)), Some(90));
    }
}
