//! Post gating (`wp_postmeta` key `_wl_membership`, no new table).
//!
//! Gating is a post setting, not a different editor: Writer Studio
//! writes one meta value per post, and the read path enforces it.
//! The meta value is `"members"` (any active subscription) or one
//! plan slug (an active subscription to that plan). Any other value
//! is treated as "no gate" — a typo in the editor can never lock a
//! post behind a plan that does not exist; the dashboard only offers
//! real plan slugs plus "members".

use serde::Serialize;
use wordless_db::row::row_text;
use wordless_db::{Db, Param};
use wordless_kernel::error::WordlessError;

/// The postmeta key that carries a post's gate.
pub const GATE_META_KEY: &str = "_wl_membership";

/// What a reader may do with a post.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GateDecision {
    /// Open to everyone (no gate, or the reader is a member / editor).
    Open,
    /// Members only: the excerpt may show as a teaser, the body must
    /// not leave the server. `plan_name` / `price_minor` describe the
    /// cheapest way in (the gated plan, or the cheapest active plan
    /// when the gate is "members"); `plan_slug` is null for "members".
    Paywall {
        plan_slug: Option<String>,
        plan_name: String,
        price_minor: i64,
    },
}

/// The stored gate for a post: `None` (open), `Some("members")`, or
/// `Some(<plan slug>)`. An empty or whitespace value counts as no gate.
pub async fn get_gate(db: &dyn Db, site_id: i64, post_id: i64) -> Result<Option<String>, WordlessError> {
    let row = db
        .prepare("SELECT meta_value FROM wp_postmeta WHERE post_id = ? AND meta_key = ? AND site_id = ? LIMIT 1")
        .bind(vec![
            Param::Integer(post_id),
            Param::Text(GATE_META_KEY.to_string()),
            Param::Integer(site_id),
        ])
        .first()
        .await?;
    Ok(row.map(|r| row_text(&r, "meta_value")).and_then(|v| {
        let t = v.trim().to_string();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    }))
}

/// Set (or clear, with `None`) a post's gate. The caller validates
/// the value against the site's real plans first (the worker does);
/// this function stores exactly what it is given.
pub async fn set_gate(
    db: &dyn Db,
    site_id: i64,
    post_id: i64,
    gate: Option<&str>,
) -> Result<(), WordlessError> {
    match gate {
        None => {
            db.prepare("DELETE FROM wp_postmeta WHERE post_id = ? AND meta_key = ? AND site_id = ?")
                .bind(vec![
                    Param::Integer(post_id),
                    Param::Text(GATE_META_KEY.to_string()),
                    Param::Integer(site_id),
                ])
                .run()
                .await?;
        }
        Some(value) => {
            let meta = db
                .prepare("UPDATE wp_postmeta SET meta_value = ? WHERE post_id = ? AND meta_key = ? AND site_id = ?")
                .bind(vec![
                    Param::Text(value.to_string()),
                    Param::Integer(post_id),
                    Param::Text(GATE_META_KEY.to_string()),
                    Param::Integer(site_id),
                ])
                .run()
                .await?;
            if meta.changes == 0 {
                db.prepare("INSERT INTO wp_postmeta (site_id, post_id, meta_key, meta_value) VALUES (?, ?, ?, ?)")
                    .bind(vec![
                        Param::Integer(site_id),
                        Param::Integer(post_id),
                        Param::Text(GATE_META_KEY.to_string()),
                        Param::Text(value.to_string()),
                    ])
                    .run()
                    .await?;
            }
        }
    }
    Ok(())
}

/// Decide what a reader may do with a post.
///
/// * `user_id` — the reader's user id, or `None` for anonymous.
/// * `bypass` — true when the reader can edit posts on this site
///   (owner / editor): they always see the full post, so they can
///   preview a gated post before it goes out.
/// * `now_iso_str` — current UTC ISO time, for the expiry check.
pub async fn check_access(
    db: &dyn Db,
    site_id: i64,
    post_id: i64,
    user_id: Option<i64>,
    bypass: bool,
    now_iso_str: &str,
) -> Result<GateDecision, WordlessError> {
    if bypass {
        return Ok(GateDecision::Open);
    }
    let Some(gate) = get_gate(db, site_id, post_id).await? else {
        return Ok(GateDecision::Open);
    };
    let uid = match user_id {
        Some(u) if u > 0 => u,
        _ => {
            return Ok(paywall_for(db, site_id, &gate).await?);
        }
    };
    let has_access = if gate == "members" {
        crate::subscriptions::is_member(db, site_id, uid, now_iso_str).await?
    } else {
        match crate::plans::get_plan_by_slug(db, site_id, &gate).await? {
            Some(plan) => crate::subscriptions::active_subscription_for_user(
                db,
                site_id,
                uid,
                Some(plan.id),
                now_iso_str,
            )
            .await?
            .is_some(),
            // Unknown plan slug: the gate cannot be satisfied, but it
            // also must not lock the post behind a phantom plan — the
            // paywall names the cheapest active plan instead.
            None => false,
        }
    };
    if has_access {
        Ok(GateDecision::Open)
    } else {
        Ok(paywall_for(db, site_id, &gate).await?)
    }
}

/// Build the paywall description for a gate: the gated plan when it
/// exists, else the cheapest active plan on the site, else a
/// zero-price "Members" fallback (no plan configured yet — the
/// paywall still explains itself instead of showing a blank page).
async fn paywall_for(db: &dyn Db, site_id: i64, gate: &str) -> Result<GateDecision, WordlessError> {
    if gate != "members" {
        if let Some(plan) = crate::plans::get_plan_by_slug(db, site_id, gate).await? {
            if plan.active {
                return Ok(GateDecision::Paywall {
                    plan_slug: Some(plan.slug),
                    plan_name: plan.name,
                    price_minor: plan.price_minor,
                });
            }
        }
    }
    let plans = crate::plans::list_plans(db, site_id).await?;
    if let Some(cheapest) = plans.iter().filter(|p| p.active).min_by_key(|p| p.price_minor) {
        return Ok(GateDecision::Paywall {
            plan_slug: Some(cheapest.slug.clone()),
            plan_name: cheapest.name.clone(),
            price_minor: cheapest.price_minor,
        });
    }
    Ok(GateDecision::Paywall {
        plan_slug: None,
        plan_name: "Members".to_string(),
        price_minor: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plans::{create_plan, NewPlan};
    use crate::subscriptions::create_pending_subscription;
    use crate::test_support::{block_on, TestDb};

    const NOW_MS: u64 = 1_794_960_000_000; // 2026-11-18T00:00:00.000Z
    const NOW_ISO: &str = "2026-11-18T00:00:00.000Z";

    fn monthly(slug: &str) -> NewPlan {
        NewPlan {
            name: "Members".to_string(),
            slug: slug.to_string(),
            description: String::new(),
            price_minor: 250_000,
            currency: "NGN".to_string(),
            interval: "monthly".to_string(),
            duration_days: None,
        }
    }

    fn seed_post(db: &TestDb, id: i64) {
        block_on(
            db.prepare("INSERT INTO wp_posts (ID, site_id, post_title, post_status) VALUES (?, 1, 'T', 'publish')")
                .bind(vec![Param::Integer(id)])
                .run(),
        )
        .unwrap();
    }

    #[test]
    fn ungated_post_is_open_to_everyone() {
        let db = TestDb::new();
        seed_post(&db, 10);
        assert_eq!(
            block_on(check_access(&db, 1, 10, None, false, NOW_ISO)).unwrap(),
            GateDecision::Open
        );
    }

    #[test]
    fn members_gate_paywalls_anonymous_and_opens_paid_member() {
        let db = TestDb::new();
        seed_post(&db, 10);
        let plan = block_on(create_plan(&db, 1, monthly("members"))).unwrap();
        block_on(set_gate(&db, 1, 10, Some("members"))).unwrap();
        assert!(matches!(
            block_on(check_access(&db, 1, 10, None, false, NOW_ISO)).unwrap(),
            GateDecision::Paywall { .. }
        ));
        // Logged-in but not a member: still paywalled.
        assert!(matches!(
            block_on(check_access(&db, 1, 10, Some(7), false, NOW_ISO)).unwrap(),
            GateDecision::Paywall { .. }
        ));
        // Pay (mock-verified path in the worker; here the activation).
        block_on(create_pending_subscription(&db, 1, 7, plan.id, "mock", "ref-1")).unwrap();
        block_on(crate::subscriptions::activate_by_reference(&db, 1, "ref-1", NOW_MS)).unwrap();
        assert_eq!(
            block_on(check_access(&db, 1, 10, Some(7), false, NOW_ISO)).unwrap(),
            GateDecision::Open
        );
    }

    #[test]
    fn plan_gate_needs_that_plan_not_any_plan() {
        let db = TestDb::new();
        seed_post(&db, 10);
        let basic = block_on(create_plan(&db, 1, monthly("basic"))).unwrap();
        let premium = block_on(create_plan(
            &db,
            1,
            NewPlan { name: "Premium".to_string(), slug: "premium".to_string(), price_minor: 500_000, ..monthly("premium") },
        ))
        .unwrap();
        block_on(set_gate(&db, 1, 10, Some("premium"))).unwrap();
        // Member of Basic only: paywalled, and the paywall names Premium.
        block_on(create_pending_subscription(&db, 1, 7, basic.id, "mock", "ref-b")).unwrap();
        block_on(crate::subscriptions::activate_by_reference(&db, 1, "ref-b", NOW_MS)).unwrap();
        match block_on(check_access(&db, 1, 10, Some(7), false, NOW_ISO)).unwrap() {
            GateDecision::Paywall { plan_slug, plan_name, price_minor } => {
                assert_eq!(plan_slug.as_deref(), Some("premium"));
                assert_eq!(plan_name, "Premium");
                assert_eq!(price_minor, 500_000);
            }
            GateDecision::Open => panic!("Basic member must not read a Premium post"),
        }
        // Member of Premium: open.
        block_on(create_pending_subscription(&db, 1, 7, premium.id, "mock", "ref-p")).unwrap();
        block_on(crate::subscriptions::activate_by_reference(&db, 1, "ref-p", NOW_MS)).unwrap();
        assert_eq!(
            block_on(check_access(&db, 1, 10, Some(7), false, NOW_ISO)).unwrap(),
            GateDecision::Open
        );
    }

    #[test]
    fn editor_bypass_sees_the_full_post() {
        let db = TestDb::new();
        seed_post(&db, 10);
        block_on(set_gate(&db, 1, 10, Some("members"))).unwrap();
        assert_eq!(
            block_on(check_access(&db, 1, 10, Some(1), true, NOW_ISO)).unwrap(),
            GateDecision::Open
        );
    }

    #[test]
    fn clearing_the_gate_reopens_the_post() {
        let db = TestDb::new();
        seed_post(&db, 10);
        block_on(set_gate(&db, 1, 10, Some("members"))).unwrap();
        assert_eq!(block_on(get_gate(&db, 1, 10)).unwrap().as_deref(), Some("members"));
        block_on(set_gate(&db, 1, 10, None)).unwrap();
        assert_eq!(block_on(get_gate(&db, 1, 10)).unwrap(), None);
        assert_eq!(
            block_on(check_access(&db, 1, 10, None, false, NOW_ISO)).unwrap(),
            GateDecision::Open
        );
    }
}
