//! Subscriptions (`wl_membership_subscriptions`, migration 0024).
//!
//! A subscription is `pending` from checkout until a verified
//! provider webhook proves the payment; only then does it become
//! `active`. Activation is idempotent — a provider that redelivers
//! its webhook does not extend the member's period twice. Expiry is
//! decided on read (`ends_at` in the past = not a member), so no
//! sweep and no new cron trigger are needed.

use serde::Serialize;
use wordless_db::row::{row_int, row_opt_text, row_text};
use wordless_db::{Db, Param, Row};
use wordless_kernel::error::{bad_request, not_found, WordlessError};
use wordless_kernel::time::{iso_from_ms, ms_from_iso, now_iso};

use crate::plans::{get_plan, interval_days};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: i64,
    pub site_id: i64,
    pub user_id: i64,
    pub plan_id: i64,
    pub provider: String,
    pub reference: String,
    pub status: String,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// A subscription with the member's display name/email and plan name
/// for the dashboard members list. `member_name` / `member_email` are
/// empty when the user row is gone — the subscription itself is the
/// record, never the user row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionWithUser {
    #[serde(flatten)]
    pub subscription: Subscription,
    pub plan_name: String,
    pub plan_slug: String,
    pub member_name: String,
    pub member_email: String,
}

fn subscription_from_row(row: &Row) -> Subscription {
    Subscription {
        id: row_int(row, "id"),
        site_id: row_int(row, "site_id"),
        user_id: row_int(row, "user_id"),
        plan_id: row_int(row, "plan_id"),
        provider: row_text(row, "provider"),
        reference: row_text(row, "reference"),
        status: row_text(row, "status"),
        starts_at: row_opt_text(row, "starts_at"),
        ends_at: row_opt_text(row, "ends_at"),
        created_at: row_text(row, "created_at"),
        updated_at: row_text(row, "updated_at"),
    }
}

/// One pending subscription per checkout. The reference is the
/// provider's transaction reference (Paystack reference, Flutterwave
/// tx_ref, Stripe session id, mock reference) and is what the webhook
/// matches on — never anything the browser claims.
pub async fn create_pending_subscription(
    db: &dyn Db,
    site_id: i64,
    user_id: i64,
    plan_id: i64,
    provider: &str,
    reference: &str,
) -> Result<Subscription, WordlessError> {
    if user_id <= 0 {
        return Err(bad_request("A subscription needs a logged-in member (user id)."));
    }
    let Some(plan) = get_plan(db, site_id, plan_id).await? else {
        return Err(not_found(&format!("Plan {plan_id} not found.")));
    };
    if !plan.active {
        return Err(bad_request(&format!("Plan \"{}\" is not active.", plan.name)));
    }
    if reference.trim().is_empty() {
        return Err(bad_request("A subscription needs a payment reference."));
    }
    let now = now_iso();
    let meta = db
        .prepare(
            "INSERT INTO wl_membership_subscriptions (site_id, user_id, plan_id, provider, reference, status, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, 'pending', ?, ?)",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Integer(user_id),
            Param::Integer(plan_id),
            Param::Text(provider.to_string()),
            Param::Text(reference.to_string()),
            Param::Text(now.clone()),
            Param::Text(now),
        ])
        .run()
        .await
        .map_err(|e| {
            let msg = e.to_string();
            if msg.contains("UNIQUE") {
                bad_request(&format!("A subscription with reference \"{reference}\" already exists."))
            } else {
                WordlessError::from(e)
            }
        })?;
    let id = meta.last_row_id.unwrap_or(0);
    get_subscription(db, site_id, id)
        .await?
        .ok_or_else(|| not_found(&format!("Subscription {id} not found after creation.")))
}

pub async fn get_subscription(
    db: &dyn Db,
    site_id: i64,
    id: i64,
) -> Result<Option<Subscription>, WordlessError> {
    let row = db
        .prepare("SELECT * FROM wl_membership_subscriptions WHERE id = ? AND site_id = ? LIMIT 1")
        .bind(vec![Param::Integer(id), Param::Integer(site_id)])
        .first()
        .await?;
    Ok(row.as_ref().map(subscription_from_row))
}

pub async fn get_subscription_by_reference(
    db: &dyn Db,
    site_id: i64,
    reference: &str,
) -> Result<Option<Subscription>, WordlessError> {
    let row = db
        .prepare("SELECT * FROM wl_membership_subscriptions WHERE reference = ? AND site_id = ? LIMIT 1")
        .bind(vec![Param::Text(reference.to_string()), Param::Integer(site_id)])
        .first()
        .await?;
    Ok(row.as_ref().map(subscription_from_row))
}

/// Activate the pending subscription that matches a verified
/// webhook's reference. Returns `Ok(None)` when no pending
/// subscription matches (the webhook is not for a membership
/// checkout — the caller logs it, never activates anything).
/// Idempotent: an already-active subscription with the same
/// reference is returned unchanged, so a redelivered webhook never
/// extends the period twice. `now_ms` is passed in so tests control
/// the clock; the worker passes the real time.
pub async fn activate_by_reference(
    db: &dyn Db,
    site_id: i64,
    reference: &str,
    now_ms: u64,
) -> Result<Option<Subscription>, WordlessError> {
    let Some(sub) = get_subscription_by_reference(db, site_id, reference).await? else {
        return Ok(None);
    };
    if sub.status == "active" {
        return Ok(Some(sub));
    }
    if sub.status != "pending" {
        return Ok(None);
    }
    let Some(plan) = get_plan(db, site_id, sub.plan_id).await? else {
        return Ok(None);
    };
    let starts_at = iso_from_ms(now_ms);
    let ends_at = interval_days(&plan.interval, plan.duration_days)
        .map(|days| iso_from_ms(now_ms + (days as u64) * 86_400_000));
    let now = now_iso();
    db.prepare(
        "UPDATE wl_membership_subscriptions SET status = 'active', starts_at = ?, ends_at = ?, updated_at = ? WHERE id = ? AND site_id = ? AND status = 'pending'",
    )
    .bind(vec![
        Param::Text(starts_at),
        match &ends_at {
            Some(e) => Param::Text(e.clone()),
            None => Param::Null,
        },
        Param::Text(now),
        Param::Integer(sub.id),
        Param::Integer(site_id),
    ])
    .run()
    .await?;
    get_subscription(db, site_id, sub.id).await
}

/// Cancel a subscription. The member loses access at once — a
/// cancelled row never grants access, even inside its old period.
/// (No prorated refund is computed here; refunds stay a manual
/// owner action, like the Market refund flow.)
pub async fn cancel_subscription(
    db: &dyn Db,
    site_id: i64,
    id: i64,
) -> Result<Subscription, WordlessError> {
    let Some(sub) = get_subscription(db, site_id, id).await? else {
        return Err(not_found(&format!("Subscription {id} not found.")));
    };
    if sub.status == "cancelled" {
        return Ok(sub);
    }
    let now = now_iso();
    db.prepare("UPDATE wl_membership_subscriptions SET status = 'cancelled', updated_at = ? WHERE id = ? AND site_id = ?")
        .bind(vec![Param::Text(now), Param::Integer(id), Param::Integer(site_id)])
        .run()
        .await?;
    get_subscription(db, site_id, id)
        .await?
        .ok_or_else(|| not_found(&format!("Subscription {id} not found after cancel.")))
}

/// The member's currently-granting subscription: `active` and not
/// past its `ends_at` (a null `ends_at` is lifetime). `plan_id`
/// narrows to one plan; `None` accepts any plan. `now_iso_str` is
/// the current UTC ISO time (the caller supplies it so tests control
/// the clock).
pub async fn active_subscription_for_user(
    db: &dyn Db,
    site_id: i64,
    user_id: i64,
    plan_id: Option<i64>,
    now_iso_str: &str,
) -> Result<Option<Subscription>, WordlessError> {
    let (sql, params) = match plan_id {
        Some(pid) => (
            "SELECT * FROM wl_membership_subscriptions WHERE site_id = ? AND user_id = ? AND plan_id = ? AND status = 'active' AND (ends_at IS NULL OR ends_at > ?) ORDER BY ends_at DESC LIMIT 1",
            vec![Param::Integer(site_id), Param::Integer(user_id), Param::Integer(pid), Param::Text(now_iso_str.to_string())],
        ),
        None => (
            "SELECT * FROM wl_membership_subscriptions WHERE site_id = ? AND user_id = ? AND status = 'active' AND (ends_at IS NULL OR ends_at > ?) ORDER BY ends_at DESC LIMIT 1",
            vec![Param::Integer(site_id), Param::Integer(user_id), Param::Text(now_iso_str.to_string())],
        ),
    };
    let row = db.prepare(sql).bind(params).first().await?;
    Ok(row.as_ref().map(subscription_from_row))
}

/// True when the user holds any currently-granting subscription.
pub async fn is_member(db: &dyn Db, site_id: i64, user_id: i64, now_iso_str: &str) -> Result<bool, WordlessError> {
    Ok(active_subscription_for_user(db, site_id, user_id, None, now_iso_str)
        .await?
        .is_some())
}

/// Number of members with a currently-granting subscription (the
/// dashboard stat — a real number from the data, never a placeholder).
pub async fn count_active_members(db: &dyn Db, site_id: i64, now_iso_str: &str) -> Result<i64, WordlessError> {
    let row = db
        .prepare(
            "SELECT COUNT(DISTINCT user_id) AS total FROM wl_membership_subscriptions WHERE site_id = ? AND status = 'active' AND (ends_at IS NULL OR ends_at > ?)",
        )
        .bind(vec![Param::Integer(site_id), Param::Text(now_iso_str.to_string())])
        .first()
        .await?;
    Ok(row.as_ref().map(|r| row_int(r, "total")).unwrap_or(0))
}

/// Subscriptions for the dashboard members list, newest first, with
/// plan + member names joined (best-effort: a missing user row still
/// lists the subscription, with an empty name).
pub async fn list_subscriptions(
    db: &dyn Db,
    site_id: i64,
    limit: i64,
) -> Result<Vec<SubscriptionWithUser>, WordlessError> {
    let rows = db
        .prepare(
            "SELECT s.*, p.name AS plan_name, p.slug AS plan_slug, COALESCE(u.display_name, '') AS user_name, COALESCE(u.user_email, '') AS user_email \
             FROM wl_membership_subscriptions s \
             LEFT JOIN wl_membership_plans p ON p.id = s.plan_id \
             LEFT JOIN wp_users u ON u.ID = s.user_id \
             WHERE s.site_id = ? ORDER BY s.created_at DESC LIMIT ?",
        )
        .bind(vec![Param::Integer(site_id), Param::Integer(limit)])
        .all()
        .await?;
    Ok(rows
        .iter()
        .map(|r| SubscriptionWithUser {
            subscription: subscription_from_row(r),
            plan_name: row_text(r, "plan_name"),
            plan_slug: row_text(r, "plan_slug"),
            member_name: row_text(r, "user_name"),
            member_email: row_text(r, "user_email"),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plans::{create_plan, NewPlan};
    use crate::test_support::{block_on, TestDb};

    const NOW_MS: u64 = 1_794_960_000_000; // 2026-11-18T00:00:00.000Z, fixed for tests
    const NOW_ISO: &str = "2026-11-18T00:00:00.000Z";

    fn monthly() -> NewPlan {
        NewPlan {
            name: "Members".to_string(),
            slug: "members".to_string(),
            description: String::new(),
            price_minor: 250_000,
            currency: "NGN".to_string(),
            interval: "monthly".to_string(),
            duration_days: None,
        }
    }

    #[test]
    fn pending_then_verified_active_with_30_day_end() {
        let db = TestDb::new();
        let plan = block_on(create_plan(&db, 1, monthly())).unwrap();
        let sub = block_on(create_pending_subscription(&db, 1, 7, plan.id, "mock", "ref-1")).unwrap();
        assert_eq!(sub.status, "pending");
        assert!(block_on(is_member(&db, 1, 7, NOW_ISO)).unwrap() == false);
        let active = block_on(activate_by_reference(&db, 1, "ref-1", NOW_MS))
            .unwrap()
            .unwrap();
        assert_eq!(active.status, "active");
        assert_eq!(active.starts_at.as_deref(), Some("2026-11-18T00:00:00.000Z"));
        // Monthly = 30 days: ends 18 Dec 2026.
        assert_eq!(active.ends_at.as_deref(), Some("2026-12-18T00:00:00.000Z"));
        assert!(block_on(is_member(&db, 1, 7, NOW_ISO)).unwrap());
        assert_eq!(block_on(count_active_members(&db, 1, NOW_ISO)).unwrap(), 1);
    }

    #[test]
    fn activation_is_idempotent_on_redelivery() {
        let db = TestDb::new();
        let plan = block_on(create_plan(&db, 1, monthly())).unwrap();
        block_on(create_pending_subscription(&db, 1, 7, plan.id, "mock", "ref-1")).unwrap();
        let first = block_on(activate_by_reference(&db, 1, "ref-1", NOW_MS)).unwrap().unwrap();
        let second = block_on(activate_by_reference(&db, 1, "ref-1", NOW_MS + 86_400_000))
            .unwrap()
            .unwrap();
        assert_eq!(first.ends_at, second.ends_at);
        assert_eq!(first.starts_at, second.starts_at);
    }

    #[test]
    fn unknown_reference_activates_nothing() {
        let db = TestDb::new();
        assert!(block_on(activate_by_reference(&db, 1, "nope", NOW_MS)).unwrap().is_none());
    }

    #[test]
    fn expired_subscription_grants_nothing() {
        let db = TestDb::new();
        let plan = block_on(create_plan(&db, 1, monthly())).unwrap();
        block_on(create_pending_subscription(&db, 1, 7, plan.id, "mock", "ref-1")).unwrap();
        block_on(activate_by_reference(&db, 1, "ref-1", NOW_MS)).unwrap();
        // After 18 Dec 2026 the member is no longer a member.
        assert!(!block_on(is_member(&db, 1, 7, "2026-12-19T00:00:00.000Z")).unwrap());
        assert_eq!(block_on(count_active_members(&db, 1, "2026-12-19T00:00:00.000Z")).unwrap(), 0);
    }

    #[test]
    fn cancel_removes_access_at_once() {
        let db = TestDb::new();
        let plan = block_on(create_plan(&db, 1, monthly())).unwrap();
        let sub = block_on(create_pending_subscription(&db, 1, 7, plan.id, "mock", "ref-1")).unwrap();
        block_on(activate_by_reference(&db, 1, "ref-1", NOW_MS)).unwrap();
        assert!(block_on(is_member(&db, 1, 7, NOW_ISO)).unwrap());
        block_on(cancel_subscription(&db, 1, sub.id)).unwrap();
        assert!(!block_on(is_member(&db, 1, 7, NOW_ISO)).unwrap());
    }

    #[test]
    fn lifetime_one_time_plan_has_no_end() {
        let db = TestDb::new();
        let plan = block_on(create_plan(
            &db,
            1,
            NewPlan { interval: "one_time".to_string(), ..monthly() },
        ))
        .unwrap();
        block_on(create_pending_subscription(&db, 1, 7, plan.id, "mock", "ref-9")).unwrap();
        let active = block_on(activate_by_reference(&db, 1, "ref-9", NOW_MS)).unwrap().unwrap();
        assert_eq!(active.ends_at, None);
        assert!(block_on(is_member(&db, 1, 7, "2031-01-01T00:00:00.000Z")).unwrap());
    }

    #[test]
    fn ms_from_iso_round_trip_used_for_ends() {
        // Sanity: the end date above is exactly now + 30 days.
        let start = ms_from_iso("2026-11-18T00:00:00.000Z").unwrap();
        assert_eq!(iso_from_ms(start + 30 * 86_400_000), "2026-12-18T00:00:00.000Z");
    }
}
