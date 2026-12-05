//! New-plugins builder #2 route table — Membership, Analytics,
//! Notifications centre, editorial calendar.
//!
//! Registered from `routes::build_router` after the P12 table.
//! Every handler gates on plugin activation first (inactive =
//! zero code, zero queries): Membership and Analytics routes
// 404 through `require_plugin_active`; the Notifications centre
//! is a kernel service, so its routes are always live.
//!
//! Money is integer minor units (kobo) everywhere; the admin and
//! the paywall format to naira (`₦25,000`) at render time.

use serde_json::{json, Value};
use std::collections::HashMap;
use wordless_db::row::{row_int, row_text};
use wordless_db::{Db, Param};
use wordless_kernel::envelope::RouteResponse;
use wordless_kernel::error::{bad_request, internal_error, not_found, WordlessError};
use wordless_kernel::router::{read_json_body, RequestContext, RouteOptions, Router};
use wordless_kernel::time::{ms_from_iso, now_iso, now_ms};

use crate::context::Ctx;
use crate::routes::{body_str, ok, ok_json, opt_i64, opt_str, parse_id};
use crate::routes_p3::mail_secrets;

// ---------------------------------------------------------------------------
// Plugin gates (inactive = zero code, zero queries)
// ---------------------------------------------------------------------------

async fn require_membership(ctx: &Ctx) -> Result<(), WordlessError> {
    wordless_extensions::require_plugin_active(
        ctx.db.as_ref(),
        ctx.site_id,
        "membership",
        "Membership",
    )
    .await
}

async fn require_analytics(ctx: &Ctx) -> Result<(), WordlessError> {
    wordless_extensions::require_plugin_active(
        ctx.db.as_ref(),
        ctx.site_id,
        "analytics",
        "Analytics",
    )
    .await
}

async fn require_ads(ctx: &Ctx) -> Result<(), WordlessError> {
    wordless_extensions::require_plugin_active(ctx.db.as_ref(), ctx.site_id, "ads", "Ads").await
}

/// True when the named plugin is active on this site. Used by the
/// read paths (post gating, analytics recording) that must stay open
/// — not gated — when the plugin is inactive.
pub(crate) async fn plugin_active(db: &dyn Db, site_id: i64, slug: &str) -> bool {
    wordless_extensions::is_plugin_active(db, site_id, slug).await
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// The site's admin email (the `admin_email` option), or "" when it
/// is not set — the caller decides what "no admin email" means.
async fn admin_email(ctx: &Ctx) -> String {
    wordless_cms::options::get_option(ctx.db.as_ref(), "admin_email", String::new())
        .await
        .unwrap_or_default()
}

/// Format integer kobo as naira: `₦25,000`, `₦1,250,000`. Kobo only
/// when the amount genuinely has kobo (`₦25,000.50`). Never `$`,
/// never `NGN 25000`, never `N25,000` (01-design-tokens.md §7).
pub(crate) fn format_naira(minor: i64) -> String {
    let sign = if minor < 0 { "-" } else { "" };
    let abs = minor.unsigned_abs();
    let naira = abs / 100;
    let kobo = abs % 100;
    let grouped = {
        let s = naira.to_string();
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i) % 3 == 0 {
                out.push(',');
            }
            out.push(c);
        }
        out
    };
    if kobo == 0 {
        format!("{sign}₦{grouped}")
    } else {
        format!("{sign}₦{grouped}.{kobo:02}")
    }
}

/// Escape text for the small server-rendered HTML pages (plans page,
/// paywall). Values are plain text, never HTML.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A member's email by user id (for membership mail), or "" when the
/// user row is gone. Best-effort: a missing address never fails the
/// action that triggered the mail.
async fn member_email(db: &dyn Db, user_id: i64) -> String {
    wordless_auth::get_user_by_id(db, user_id)
        .await
        .ok()
        .flatten()
        .map(|u| u.email)
        .unwrap_or_default()
}

/// Send one membership mail through the kernel service.
/// Best-effort: a mail failure never fails the action that triggered
/// it (the mail is queued for retry and shown in Mail).
async fn send_membership_mail(
    ctx: &Ctx,
    template_id: &str,
    to: &str,
    data: HashMap<String, String>,
) {
    if to.trim().is_empty() || !to.contains('@') {
        return;
    }
    let (site_name, site_url) = wordless_mail::site_branding(ctx.db.as_ref()).await;
    let _ = wordless_mail::send_templated(
        ctx.db.as_ref(),
        &mail_secrets(ctx),
        &wordless_integrations::WorkerHttpClient,
        &wordless_mail::SendRequest {
            site_id: ctx.site_id,
            plugin_slug: "membership".to_string(),
            template_id: template_id.to_string(),
            to: to.to_string(),
            data,
            site_name,
            site_url,
        },
    )
    .await;
}

/// Best-effort notification into the centre. A failure never fails
/// the action that triggered it.
pub(crate) async fn notify_best_effort(
    ctx: &Ctx,
    kind: &str,
    title: &str,
    body: &str,
    link: &str,
    object_type: &str,
    object_id: i64,
) {
    let _ = wordless_notifications::notify(
        ctx.db.as_ref(),
        ctx.site_id,
        0,
        kind,
        title,
        body,
        link,
        object_type,
        object_id,
    )
    .await;
}

/// The member's currently-granting subscription (if any) plus its
/// plan, for `GET /api/membership/me` and the plans page.
async fn my_subscription(ctx: &Ctx, user_id: i64) -> Result<Value, WordlessError> {
    let now = now_iso();
    let Some(sub) = wordless_membership::active_subscription_for_user(
        ctx.db.as_ref(),
        ctx.site_id,
        user_id,
        None,
        &now,
    )
    .await?
    else {
        return Ok(Value::Null);
    };
    let plan = wordless_membership::get_plan(ctx.db.as_ref(), ctx.site_id, sub.plan_id).await?;
    let mut value = serde_json::to_value(&sub)
        .map_err(|e| WordlessError::new("internal_error", 500, &e.to_string()))?;
    if let Some(plan) = plan {
        value["plan"] = serde_json::to_value(&plan)
            .map_err(|e| WordlessError::new("internal_error", 500, &e.to_string()))?;
    }
    Ok(value)
}

// ---------------------------------------------------------------------------
// Ads (docs/v3/10-ads-contract.md §2, §7): settings, units, inventory,
// house-ad clicks. Inactive plugin = every route 404s (the gate).
// ---------------------------------------------------------------------------

/// Settings from a PUT body. Unknown fields are ignored; a missing
/// field keeps the stored value (the admin sends the whole form, but
/// a partial body must not wipe the publisher id).
fn ads_settings_input(
    body: &Value,
    existing: &wordless_ads::AdSettings,
) -> wordless_ads::AdSettings {
    let mut s = existing.clone();
    if let Some(v) = opt_str(body, "adsensePublisherId") {
        s.adsense_publisher_id = v;
    }
    if let Some(v) = body.get("autoAds").and_then(Value::as_bool) {
        s.auto_ads = v;
    }
    if let Some(v) = opt_str(body, "consentMode")
        .and_then(|m| wordless_ads::ConsentMode::parse(&m))
    {
        s.consent_mode = v;
    }
    if let Some(v) = opt_str(body, "medianetCustomerId") {
        s.medianet_customer_id = v;
    }
    if let Some(v) = opt_str(body, "ezoicScriptUrl") {
        s.ezoic_script_url = v;
    }
    if let Some(v) = opt_i64(body, "defaultInContentAfter") {
        s.default_in_content_after = v.max(1).min(20) as u32;
    }
    if let Some(v) = opt_i64(body, "defaultInFeedEvery") {
        s.default_in_feed_every = v.max(1).min(20) as u32;
    }
    s
}

/// One unit from a POST body (create) or a PUT body merged over the
/// stored unit (update — a toggle that sends only `{"enabled":
/// false}` must not wipe the slot).
fn ads_unit_input(body: &Value, existing: Option<&wordless_ads::AdUnit>) -> wordless_ads::store::AdUnitInput {
    let pick = |key: &str, current: &str| {
        opt_str(body, key).unwrap_or_else(|| current.to_string())
    };
    let pick_opt = |key: &str, current: Option<u32>| match body.get(key) {
        Some(Value::Null) => None,
        _ => opt_i64(body, key).map(|n| n.max(0) as u32).or(current),
    };
    let (placement, network, format) = match existing {
        Some(u) => (u.placement, u.network, u.format),
        None => (
            wordless_ads::Placement::Sidebar,
            wordless_ads::Network::Adsense,
            wordless_ads::AdFormat::Responsive,
        ),
    };
    wordless_ads::store::AdUnitInput {
        name: pick("name", existing.map(|u| u.name.as_str()).unwrap_or("")),
        placement: opt_str(body, "placement")
            .and_then(|p| wordless_ads::Placement::parse(&p))
            .unwrap_or(placement),
        network: opt_str(body, "network")
            .and_then(|n| wordless_ads::Network::parse(&n))
            .unwrap_or(network),
        slot: pick("slot", existing.map(|u| u.slot.as_str()).unwrap_or("")),
        format: opt_str(body, "format")
            .and_then(|f| wordless_ads::AdFormat::parse(&f))
            .unwrap_or(format),
        width: pick_opt("width", existing.and_then(|u| u.width)),
        height: pick_opt("height", existing.and_then(|u| u.height)),
        layout_key: pick(
            "layoutKey",
            existing.map(|u| u.layout_key.as_str()).unwrap_or(""),
        ),
        custom_code: pick(
            "customCode",
            existing.map(|u| u.custom_code.as_str()).unwrap_or(""),
        ),
        script_url: pick(
            "scriptUrl",
            existing.map(|u| u.script_url.as_str()).unwrap_or(""),
        ),
        house_image_url: pick(
            "houseImageUrl",
            existing.map(|u| u.house_image_url.as_str()).unwrap_or(""),
        ),
        house_link_url: pick(
            "houseLinkUrl",
            existing.map(|u| u.house_link_url.as_str()).unwrap_or(""),
        ),
        house_alt: pick(
            "houseAlt",
            existing.map(|u| u.house_alt.as_str()).unwrap_or(""),
        ),
        after_paragraphs: pick_opt(
            "afterParagraphs",
            existing.and_then(|u| u.after_paragraphs),
        ),
        every_n: pick_opt("everyN", existing.and_then(|u| u.every_n)),
        show_on: pick("showOn", existing.map(|u| u.show_on.as_str()).unwrap_or("all")),
        enabled: body
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| existing.map(|u| u.enabled).unwrap_or(true)),
    }
}

// ---------------------------------------------------------------------------
// Membership: plans
// ---------------------------------------------------------------------------

fn plan_input(body: &Value) -> Result<wordless_membership::NewPlan, WordlessError> {
    // Create: the slug defaults to the slugified name when the body
    // omits it (the admin form and the API both send name only).
    let name = body_str(body, "name");
    let slug = opt_str(body, "slug")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| wordless_commerce::validate::slugify(&name));
    Ok(wordless_membership::NewPlan {
        name,
        slug,
        description: opt_str(body, "description").unwrap_or_default(),
        price_minor: opt_i64(body, "priceMinor").unwrap_or(0),
        currency: opt_str(body, "currency").unwrap_or_else(|| "NGN".to_string()),
        interval: opt_str(body, "interval").unwrap_or_else(|| "monthly".to_string()),
        duration_days: opt_i64(body, "durationDays"),
    })
}

/// Update: a partial body merges over the stored plan — a toggle
/// that sends only `{"active": false}` must not wipe the name, and
/// renaming a plan must not silently change its slug (gates reference
/// the slug). An explicit non-empty `slug` in the body is honoured.
fn plan_update_input(
    body: &Value,
    existing: &wordless_membership::Plan,
) -> wordless_membership::NewPlan {
    let name = opt_str(body, "name")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| existing.name.clone());
    let slug = opt_str(body, "slug")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| existing.slug.clone());
    wordless_membership::NewPlan {
        name,
        slug,
        description: opt_str(body, "description").unwrap_or_else(|| existing.description.clone()),
        price_minor: opt_i64(body, "priceMinor").unwrap_or(existing.price_minor),
        currency: opt_str(body, "currency").unwrap_or_else(|| existing.currency.clone()),
        interval: opt_str(body, "interval").unwrap_or_else(|| existing.interval.clone()),
        duration_days: match body.get("durationDays") {
            Some(Value::Null) => None,
            _ => opt_i64(body, "durationDays").or(existing.duration_days),
        },
    }
}

// ---------------------------------------------------------------------------
// Membership: gating (used by routes.rs too)
// ---------------------------------------------------------------------------

/// The gate decision for one post, for the API single-post handler
/// and the public renderer. Inactive plugin = no gate (open).
/// `user_id` is the reader, or `None` for anonymous; `bypass` is
/// true when the reader can edit posts (owner / editor preview).
pub(crate) async fn gate_for_post(
    ctx: &Ctx,
    post_id: i64,
    user_id: Option<i64>,
    bypass: bool,
) -> wordless_membership::GateDecision {
    if !plugin_active(ctx.db.as_ref(), ctx.site_id, "membership").await {
        return wordless_membership::GateDecision::Open;
    }
    wordless_membership::check_access(
        ctx.db.as_ref(),
        ctx.site_id,
        post_id,
        user_id,
        bypass,
        &now_iso(),
    )
    .await
    .unwrap_or(wordless_membership::GateDecision::Open)
}

/// Attach the stored gate (`membershipGate`, absent when open) to a
/// post JSON value, so Writer Studio can show the post's setting
/// without a second call. Inactive plugin = no field.
pub(crate) async fn attach_membership_gate(ctx: &Ctx, mut value: Value, post_id: i64) -> Value {
    if !plugin_active(ctx.db.as_ref(), ctx.site_id, "membership").await {
        return value;
    }
    if let Ok(Some(gate)) =
        wordless_membership::get_gate(ctx.db.as_ref(), ctx.site_id, post_id).await
    {
        value["membershipGate"] = Value::String(gate);
    }
    value
}

/// Apply a `membershipGate` instruction from a post create/update
/// body: absent = no change, null = clear the gate, `"members"` or
/// a plan slug = gate the post. An unknown plan slug is a 400 — a
/// typo must not silently gate a post behind a plan that does not
/// exist. Inactive plugin = the field is refused (400), so a gate
/// can never be set on a site where Membership is off.
pub(crate) async fn apply_membership_gate(
    ctx: &Ctx,
    post_id: i64,
    body: &Value,
) -> Result<(), WordlessError> {
    let Some(raw) = body.get("membershipGate") else {
        return Ok(());
    };
    if !plugin_active(ctx.db.as_ref(), ctx.site_id, "membership").await {
        return Err(bad_request(
            "Membership is not active on this site, so a post cannot be gated to members.",
        ));
    }
    match raw {
        Value::Null => {
            wordless_membership::set_gate(ctx.db.as_ref(), ctx.site_id, post_id, None).await?;
        }
        Value::String(gate) => {
            let gate = gate.trim();
            if gate.is_empty() {
                wordless_membership::set_gate(ctx.db.as_ref(), ctx.site_id, post_id, None).await?;
            } else if gate != "members" {
                let plan = wordless_membership::get_plan_by_slug(ctx.db.as_ref(), ctx.site_id, gate).await?;
                match plan {
                    Some(p) if p.active => {}
                    Some(_) => {
                        return Err(bad_request(&format!(
                            "Plan \"{gate}\" is not active, so it cannot gate a post."
                        )));
                    }
                    None => {
                        return Err(bad_request(&format!(
                            "No membership plan with slug \"{gate}\" exists on this site."
                        )));
                    }
                }
                wordless_membership::set_gate(ctx.db.as_ref(), ctx.site_id, post_id, Some(gate)).await?;
            } else {
                wordless_membership::set_gate(ctx.db.as_ref(), ctx.site_id, post_id, Some(gate)).await?;
            }
        }
        _ => {
            return Err(bad_request(
                "Field \"membershipGate\" must be \"members\", a plan slug, or null to clear the gate.",
            ));
        }
    }
    Ok(())
}

/// The paywall body shown in place of a gated post's content on the
/// public site: the excerpt as a teaser, then the plan and price.
/// The full content never leaves the server for a non-member.
pub(crate) fn paywall_content(
    excerpt: &str,
    decision: &wordless_membership::GateDecision,
) -> String {
    let (plan_name, price_minor) = match decision {
        wordless_membership::GateDecision::Paywall {
            plan_name,
            price_minor,
            ..
        } => (plan_name.clone(), *price_minor),
        wordless_membership::GateDecision::Open => ("Members".to_string(), 0),
    };
    let teaser = if excerpt.trim().is_empty() {
        "This post is for members.".to_string()
    } else {
        excerpt.trim().to_string()
    };
    format!(
        "<p>{}</p>\n<p><strong>This post is for members.</strong> Join {} for {} to read the full post.</p>\n<p><a href=\"/membership/plans\">See membership plans</a></p>",
        esc(&teaser),
        esc(&plan_name),
        esc(&format_naira(price_minor))
    )
}

// ---------------------------------------------------------------------------
// Analytics: server-side recording (called from the worker entry)
// ---------------------------------------------------------------------------

/// Record one public page view, best-effort: only while Analytics
/// is active on the site, only for a 200 HTML public GET, never for
/// API/admin/logged-in traffic (the entry decides that). A recording
/// failure never breaks the response. Cached hits are not
/// re-recorded (the entry returns them before routing), so the
/// dashboard counts rendered pages, not cache hits — the dashboard
/// says so.
pub(crate) async fn maybe_record_view(ctx: &Ctx, status: u16, content_type: &str) {
    if ctx.method != "GET"
        || status != 200
        || !content_type.contains("text/html")
        || ctx.path.starts_with("/api/")
        || ctx.path.starts_with("/admin")
        || ctx.user().is_some()
    {
        return;
    }
    if !plugin_active(ctx.db.as_ref(), ctx.site_id, "analytics").await {
        return;
    }
    let now = now_iso();
    let day = now[..10.min(now.len())].to_string();
    let referrer = ctx.header("referer").map(|s| s.to_string());
    let host = ctx
        .headers
        .get("host")
        .cloned()
        .unwrap_or_default();
    let _ = wordless_analytics::record_view(
        ctx.db.as_ref(),
        ctx.site_id,
        &ctx.path,
        None,
        referrer.as_deref(),
        &host,
        &day,
        &now,
    )
    .await;
}

// ---------------------------------------------------------------------------
// Editorial calendar
// ---------------------------------------------------------------------------

/// `GET /api/posts/calendar?from=YYYY-MM-DD&to=YYYY-MM-DD`
/// (default: 30 days back to 60 days ahead). One row per post in the
/// window, with the derived status: a draft with a future `publishAt`
/// reads as `scheduled` (the stored status stays `draft` — the P4
/// decision in `wordless-cms/src/scheduling.rs` — but the editor
/// needs to see it as scheduled). A scheduled post is placed on its
/// `publishAt` date; everything else on its `post_date`.
async fn calendar(ctx: &Ctx) -> Result<Value, WordlessError> {
    let today = now_iso()[..10].to_string();
    let from = ctx
        .query("from")
        .map(|s| s.to_string())
        .unwrap_or_else(|| wordless_analytics::summary::shift_day(&today, -30));
    let to = ctx
        .query("to")
        .map(|s| s.to_string())
        .unwrap_or_else(|| wordless_analytics::summary::shift_day(&today, 60));
    let now = now_ms();
    // Posts in the window by post_date, plus every draft carrying a
    // schedule in the window (its post_date may be outside it).
    let rows = ctx
        .db
        .prepare(
            "SELECT DISTINCT p.ID AS id, p.post_title AS title, p.post_name AS slug, p.post_status AS status, \
             substr(p.post_date, 1, 10) AS date, \
             (SELECT meta_value FROM wp_postmeta WHERE post_id = p.ID AND meta_key = '_wl_publish_at' AND site_id = p.site_id LIMIT 1) AS publish_at, \
             (SELECT meta_value FROM wp_postmeta WHERE post_id = p.ID AND meta_key = '_wl_membership' AND site_id = p.site_id LIMIT 1) AS membership_gate \
             FROM wp_posts p \
             WHERE p.site_id = ? AND p.post_type = 'post' AND p.post_status <> 'trash' \
             AND (substr(p.post_date, 1, 10) BETWEEN ? AND ? \
               OR EXISTS (SELECT 1 FROM wp_postmeta pm WHERE pm.post_id = p.ID AND pm.meta_key = '_wl_publish_at' AND pm.site_id = p.site_id AND substr(pm.meta_value, 1, 10) BETWEEN ? AND ?)) \
             ORDER BY date ASC, p.ID ASC LIMIT 500",
        )
        .bind(vec![
            Param::Integer(ctx.site_id),
            Param::Text(from.clone()),
            Param::Text(to.clone()),
            Param::Text(from),
            Param::Text(to),
        ])
        .all()
        .await?;
    let mut items = Vec::new();
    for row in &rows {
        let stored_status = row_text(row, "status");
        let publish_at = match row.get("publish_at") {
            Some(Value::String(s)) if !s.trim().is_empty() => Some(s.clone()),
            _ => None,
        };
        let scheduled = stored_status == "draft"
            && publish_at
                .as_deref()
                .and_then(|s| ms_from_iso(s.trim()))
                .map(|ms| ms > now)
                .unwrap_or(false);
        let status = if scheduled {
            "scheduled".to_string()
        } else {
            stored_status
        };
        let date = if scheduled {
            publish_at.clone().unwrap_or_default()[..10].to_string()
        } else {
            row_text(row, "date")
        };
        let gate = match row.get("membership_gate") {
            Some(Value::String(s)) if !s.trim().is_empty() => Some(s.clone()),
            _ => None,
        };
        items.push(json!({
            "id": row_int(row, "id"),
            "title": row_text(row, "title"),
            "slug": row_text(row, "slug"),
            "status": status,
            "date": date,
            "publishAt": publish_at,
            "membershipGate": gate,
        }));
    }
    Ok(json!({ "items": items }))
}

// ---------------------------------------------------------------------------
// Route registration
// ---------------------------------------------------------------------------

/// Register every new-plugins builder #2 route on the router built
/// by `routes.rs`.
pub fn register_np_routes(router: &mut Router<Ctx>) {
    // ------------------------------------------------------- membership: plans
    router.get(
        "/api/membership/plans",
        |ctx| {
            Box::pin(async move {
                require_membership(ctx).await?;
                ok(
                    wordless_membership::list_plans(ctx.db.as_ref(), ctx.site_id).await?,
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    router.post(
        "/api/membership/plans",
        |ctx| {
            Box::pin(async move {
                require_membership(ctx).await?;
                let body = read_json_body(ctx)?;
                ok(
                    wordless_membership::create_plan(
                        ctx.db.as_ref(),
                        ctx.site_id,
                        plan_input(&body)?,
                    )
                    .await?,
                    201,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    router.get(
        "/api/membership/plans/:id",
        |ctx| {
            Box::pin(async move {
                require_membership(ctx).await?;
                let id = parse_id(ctx, "id", "plan id")?;
                let plan = wordless_membership::get_plan(ctx.db.as_ref(), ctx.site_id, id).await?;
                match plan {
                    Some(p) => ok(p, 200),
                    None => Err(not_found(&format!("Plan {id} not found."))),
                }
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    router.put(
        "/api/membership/plans/:id",
        |ctx| {
            Box::pin(async move {
                require_membership(ctx).await?;
                let id = parse_id(ctx, "id", "plan id")?;
                let body = read_json_body(ctx)?;
                let active = body
                    .get("active")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let existing = wordless_membership::get_plan(ctx.db.as_ref(), ctx.site_id, id)
                    .await?
                    .ok_or_else(|| not_found(&format!("Plan {id} not found.")))?;
                ok(
                    wordless_membership::update_plan(
                        ctx.db.as_ref(),
                        ctx.site_id,
                        id,
                        plan_update_input(&body, &existing),
                        active,
                    )
                    .await?,
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    // ------------------------------------------------- membership: subscriptions
    router.get(
        "/api/membership/subscriptions",
        |ctx| {
            Box::pin(async move {
                require_membership(ctx).await?;
                let now = now_iso();
                let subs =
                    wordless_membership::list_subscriptions(ctx.db.as_ref(), ctx.site_id, 100)
                        .await?;
                let active = wordless_membership::count_active_members(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &now,
                )
                .await?;
                ok_json(
                    json!({ "subscriptions": subs, "activeMembers": active }),
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    router.post(
        "/api/membership/subscriptions/:id/cancel",
        |ctx| {
            Box::pin(async move {
                require_membership(ctx).await?;
                let id = parse_id(ctx, "id", "subscription id")?;
                let sub = wordless_membership::cancel_subscription(ctx.db.as_ref(), ctx.site_id, id)
                    .await?;
                // Tell the member their membership ended (best-effort).
                let to = member_email(ctx.db.as_ref(), sub.user_id).await;
                if !to.is_empty() {
                    let plan = wordless_membership::get_plan(ctx.db.as_ref(), ctx.site_id, sub.plan_id)
                        .await
                        .ok()
                        .flatten();
                    let mut data = HashMap::new();
                    data.insert("name".to_string(), to.clone());
                    data.insert(
                        "plan_name".to_string(),
                        plan.map(|p| p.name).unwrap_or_else(|| "Membership".to_string()),
                    );
                    send_membership_mail(ctx, "membership.subscription-ended", &to, data).await;
                }
                ok(sub, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    // ------------------------------------------------------- membership: subscribe
    router.post(
        "/api/membership/subscribe",
        |ctx| {
            Box::pin(async move {
                require_membership(ctx).await?;
                let user = ctx.user().cloned().ok_or_else(|| {
                    WordlessError::new("unauthorized", 401, "Sign in to join.")
                })?;
                let body = read_json_body(ctx)?;
                let plan_id = opt_i64(&body, "planId")
                    .ok_or_else(|| bad_request("Field \"planId\" must be a plan id."))?;
                let plan = wordless_membership::get_plan(ctx.db.as_ref(), ctx.site_id, plan_id)
                    .await?
                    .ok_or_else(|| not_found(&format!("Plan {plan_id} not found.")))?;
                if !plan.active {
                    return Err(bad_request(&format!(
                        "Plan \"{}\" is not active.",
                        plan.name
                    )));
                }
                // Free plan: no checkout, no provider — active at once.
                let reference = format!(
                    "memb-{}",
                    wordless_commerce::ids::new_uuid_v4()?
                );
                let sub = wordless_membership::create_pending_subscription(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    user.id,
                    plan.id,
                    "free",
                    &reference,
                )
                .await?;
                if plan.price_minor == 0 {
                    let activated = wordless_membership::activate_by_reference(
                        ctx.db.as_ref(),
                        ctx.site_id,
                        &reference,
                        now_ms(),
                    )
                    .await?
                    .ok_or_else(|| {
                        internal_error("Free subscription could not be activated.")
                    })?;
                    notify_best_effort(
                        ctx,
                        wordless_notifications::KIND_NEW_SUBSCRIPTION,
                        &format!("New member: {} joined {}", user.display_name, plan.name),
                        &format!("{} joined the {} plan (free).", user.display_name, plan.name),
                        "/admin/#/membership",
                        "subscription",
                        activated.id,
                    )
                    .await;
                    return ok_json(
                        json!({ "activated": true, "subscription": activated }),
                        200,
                    );
                }
                // Paid plan: resolve the selected provider (server-side)
                // and start a checkout. The subscription stays pending
                // until the provider's verified webhook proves payment
                // — the browser is never trusted for payment status.
                let resolved = wordless_commerce::payments::resolve_payment_provider(
                    ctx.db.as_ref(),
                    &ctx.payment_secrets,
                )
                .await?;
                let gateway = wordless_gateways::gateway_for(
                    &resolved.provider_id,
                    &ctx.payment_secrets,
                )
                .ok_or_else(|| {
                    internal_error(&format!(
                        "Payment provider \"{}\" is not available.",
                        resolved.provider_id
                    ))
                })?;
                let base =
                    wordless_render::feeds::site_url(ctx.db.as_ref(), ctx.site_id).await?;
                let checkout = gateway
                    .create_checkout(&wordless_commerce::payments::PaymentCheckoutInput {
                        order_id: reference.clone(),
                        customer_name: user.display_name.clone(),
                        customer_email: user.email.clone(),
                        total_minor: plan.price_minor,
                        currency: plan.currency.clone(),
                        site_url: base.clone(),
                        success_url: format!(
                            "{base}/membership/plans?subscribed=1&reference={reference}"
                        ),
                        cancel_url: format!("{base}/membership/plans?cancelled=1"),
                    })
                    .await?;
                ok_json(
                    json!({
                        "activated": false,
                        "subscriptionId": sub.id,
                        "reference": reference,
                        "provider": resolved.provider_id,
                        "checkoutUrl": checkout.checkout_url,
                        "amountMinor": plan.price_minor,
                    }),
                    201,
                )
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("read"),
        },
    );

    // ------------------------------------------------------- membership: me
    router.get(
        "/api/membership/me",
        |ctx| {
            Box::pin(async move {
                require_membership(ctx).await?;
                let user = ctx.user().cloned().ok_or_else(|| {
                    WordlessError::new("unauthorized", 401, "Sign in to see your membership.")
                })?;
                ok_json(
                    json!({ "subscription": my_subscription(ctx, user.id).await? }),
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("read"),
        },
    );

    // ------------------------------------------------------- membership: gate
    router.get(
        "/api/membership/gate/:postId",
        |ctx| {
            Box::pin(async move {
                require_membership(ctx).await?;
                let post_id = parse_id(ctx, "postId", "post id")?;
                let gate =
                    wordless_membership::get_gate(ctx.db.as_ref(), ctx.site_id, post_id).await?;
                let plans =
                    wordless_membership::list_plans(ctx.db.as_ref(), ctx.site_id).await?;
                ok_json(json!({ "postId": post_id, "gate": gate, "plans": plans }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    // ------------------------------------------------------- membership: webhook
    router.post(
        "/api/membership/webhooks/:provider",
        |ctx| {
            Box::pin(async move {
                require_membership(ctx).await?;
                let provider = ctx.param("provider").unwrap_or("").to_string();
                let raw_body = String::from_utf8_lossy(ctx.body()).into_owned();
                let headers: Vec<(&str, &str)> = ctx
                    .headers
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                let result = wordless_commerce::payments::verify_webhook(
                    &provider,
                    &ctx.payment_secrets,
                    &raw_body,
                    &headers,
                    (now_ms() / 1000) as i64,
                )?;
                if !result.valid {
                    return Err(WordlessError::new(
                        "webhook_rejected",
                        401,
                        &result.detail,
                    ));
                }
                if !result.paid {
                    return ok_json(
                        json!({ "received": true, "paid": false, "detail": result.detail }),
                        200,
                    );
                }
                let Some(reference) = result.reference.clone() else {
                    return ok_json(
                        json!({ "received": true, "paid": true, "activated": false, "detail": "The webhook carries no payment reference." }),
                        200,
                    );
                };
                let activated = wordless_membership::activate_by_reference(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &reference,
                    now_ms(),
                )
                .await?;
                let Some(sub) = activated else {
                    return ok_json(
                        json!({ "received": true, "paid": true, "activated": false, "detail": "No pending subscription matches this reference." }),
                        200,
                    );
                };
                // Paid and matched: receipt + welcome mail (best-effort)
                // and one inbox notification for the owner.
                let plan = wordless_membership::get_plan(ctx.db.as_ref(), ctx.site_id, sub.plan_id)
                    .await?
                    .ok_or_else(|| internal_error("Activated subscription has no plan."))?;
                let to = member_email(ctx.db.as_ref(), sub.user_id).await;
                let member_name = wordless_auth::get_user_by_id(ctx.db.as_ref(), sub.user_id)
                    .await
                    .ok()
                    .flatten()
                    .map(|u| u.display_name)
                    .unwrap_or_else(|| format!("Member {}", sub.user_id));
                let amount = format_naira(plan.price_minor);
                let mut receipt = HashMap::new();
                receipt.insert("name".to_string(), member_name.clone());
                receipt.insert("plan_name".to_string(), plan.name.clone());
                receipt.insert("amount".to_string(), amount);
                receipt.insert("reference".to_string(), reference.clone());
                send_membership_mail(ctx, "membership.payment-received", &to, receipt).await;
                let mut welcome = HashMap::new();
                welcome.insert("name".to_string(), member_name.clone());
                welcome.insert("plan_name".to_string(), plan.name.clone());
                welcome.insert(
                    "ends_at".to_string(),
                    sub.ends_at.clone().unwrap_or_else(|| "never".to_string()),
                );
                send_membership_mail(ctx, "membership.welcome", &to, welcome).await;
                notify_best_effort(
                    ctx,
                    wordless_notifications::KIND_NEW_SUBSCRIPTION,
                    &format!("New member: {member_name} joined {}", plan.name),
                    &format!(
                        "{} joined the {} plan ({}). Reference: {reference}.",
                        member_name,
                        plan.name,
                        format_naira(plan.price_minor)
                    ),
                    "/admin/#/membership",
                    "subscription",
                    sub.id,
                )
                .await;
                ok_json(
                    json!({ "received": true, "paid": true, "activated": true, "subscriptionId": sub.id }),
                    200,
                )
            })
        },
        RouteOptions::default(),
    );

    // ------------------------------------------------------- membership: plans page
    router.get(
        "/membership/plans",
        |ctx| {
            Box::pin(async move {
                require_membership(ctx).await?;
                let plans =
                    wordless_membership::list_plans(ctx.db.as_ref(), ctx.site_id).await?;
                let active: Vec<&wordless_membership::Plan> =
                    plans.iter().filter(|p| p.active).collect();
                let (site_name, _site_url) =
                    wordless_mail::site_branding(ctx.db.as_ref()).await;
                let my = match ctx.user() {
                    Some(u) => my_subscription(ctx, u.id).await?,
                    None => Value::Null,
                };
                let mut cards = String::new();
                for plan in &active {
                    let interval = match plan.interval.as_str() {
                        "monthly" => "per month",
                        "yearly" => "per year",
                        "one_time" => "one time",
                        _ => "",
                    };
                    cards.push_str(&format!(
                        "<section style=\"border:1px solid #D1D5DB;border-radius:8px;padding:16px;margin:16px 0;\"><h2 style=\"font-size:20px;margin:0 0 8px;\">{}</h2><p style=\"color:#374151;\">{}</p><p style=\"font-size:24px;font-weight:600;margin:8px 0;\">{} <span style=\"font-size:14px;font-weight:400;color:#6B7280;\">{}</span></p><button data-plan=\"{}\" style=\"background:#1D4ED8;color:#FFFFFF;border:none;border-radius:8px;padding:12px 16px;font-size:16px;cursor:pointer;\">Join {}</button></section>",
                        esc(&plan.name),
                        esc(&plan.description),
                        esc(&format_naira(plan.price_minor)),
                        interval,
                        plan.id,
                        esc(&plan.name),
                    ));
                }
                if cards.is_empty() {
                    cards.push_str("<p>No membership plans are available yet. Check back soon.</p>");
                }
                let mine = if my.is_null() {
                    "<p><a href=\"/admin\">Sign in</a> to see your membership.</p>".to_string()
                } else {
                    let plan_name = my
                        .get("plan")
                        .and_then(|p| p.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or("Membership");
                    let ends = my
                        .get("endsAt")
                        .and_then(Value::as_str)
                        .unwrap_or("never");
                    format!(
                        "<p>Your membership: <strong>{}</strong> (ends {}).</p>",
                        esc(plan_name),
                        esc(ends)
                    )
                };
                let notice = if ctx.query("subscribed").is_some() {
                    "<p style=\"background:#DBEAFE;padding:12px;border-radius:8px;\">Payment received — your membership is being activated. Refresh this page in a moment.</p>"
                } else if ctx.query("cancelled").is_some() {
                    "<p style=\"background:#FEE2E2;padding:12px;border-radius:8px;\">Payment cancelled — no charge was made.</p>"
                } else {
                    ""
                };
                let html = format!(
                    "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>Membership — {}</title></head><body style=\"font-family:-apple-system,'Segoe UI',Roboto,Arial,sans-serif;max-width:720px;margin:0 auto;padding:16px;color:#111827;background:#F9FAFB;\"><h1 style=\"font-size:32px;\">Membership</h1>{}{}<div id=\"plans\">{}</div><script>document.querySelectorAll('button[data-plan]').forEach(function(b){{b.addEventListener('click',function(){{b.disabled=true;b.textContent='Starting checkout…';fetch('/api/membership/subscribe',{{method:'POST',headers:{{'Content-Type':'application/json'}},body:JSON.stringify({{planId:Number(b.dataset.plan)}})}}).then(function(r){{return r.json();}}).then(function(j){{if(j.checkoutUrl){{window.location.href=j.checkoutUrl;}}else if(j.activated){{window.location.reload();}}else{{b.disabled=false;b.textContent='Try again';alert((j.message||'Could not start checkout.'));}}}}).catch(function(){{b.disabled=false;b.textContent='Try again';}});}});}});</script></body></html>",
                    esc(&site_name),
                    notice,
                    mine,
                    cards,
                );
                Ok(RouteResponse::html(html, 200))
            })
        },
        RouteOptions::default(),
    );

    // ------------------------------------------------------- analytics
    router.get(
        "/api/analytics/summary",
        |ctx| {
            Box::pin(async move {
                require_analytics(ctx).await?;
                let days = ctx
                    .query("days")
                    .and_then(|d| d.parse::<i64>().ok())
                    .unwrap_or(30);
                let today = now_iso()[..10].to_string();
                ok(
                    wordless_analytics::summary(ctx.db.as_ref(), ctx.site_id, days, &today)
                        .await?,
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    // ------------------------------------------------------- ads
    // Settings: the publisher id is pasted once here; units only
    // carry their slot id (docs/v3/10-ads-contract.md §2, §7).
    router.get(
        "/api/ads/settings",
        |ctx| {
            Box::pin(async move {
                require_ads(ctx).await?;
                ok(
                    wordless_ads::settings::load_settings(ctx.db.as_ref()).await?,
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    router.put(
        "/api/ads/settings",
        |ctx| {
            Box::pin(async move {
                require_ads(ctx).await?;
                let body = read_json_body(ctx)?;
                let existing = wordless_ads::settings::load_settings(ctx.db.as_ref()).await?;
                let next = ads_settings_input(&body, &existing);
                wordless_ads::settings::save_settings(ctx.db.as_ref(), &next).await?;
                ok(next, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    router.get(
        "/api/ads/units",
        |ctx| {
            Box::pin(async move {
                require_ads(ctx).await?;
                ok(
                    wordless_ads::store::list_units(ctx.db.as_ref(), ctx.site_id).await?,
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    router.post(
        "/api/ads/units",
        |ctx| {
            Box::pin(async move {
                require_ads(ctx).await?;
                let body = read_json_body(ctx)?;
                let settings = wordless_ads::settings::load_settings(ctx.db.as_ref()).await?;
                let input = ads_unit_input(&body, None);
                ok(
                    wordless_ads::store::create_unit(
                        ctx.db.as_ref(),
                        ctx.site_id,
                        &input,
                        &settings,
                    )
                    .await?,
                    201,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    router.get(
        "/api/ads/units/:id",
        |ctx| {
            Box::pin(async move {
                require_ads(ctx).await?;
                let id = parse_id(ctx, "id", "ad unit id")?;
                let unit = wordless_ads::store::get_unit(ctx.db.as_ref(), ctx.site_id, id).await?;
                match unit {
                    Some(u) => ok(u, 200),
                    None => Err(not_found(&format!("Ad unit {id} not found."))),
                }
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    router.put(
        "/api/ads/units/:id",
        |ctx| {
            Box::pin(async move {
                require_ads(ctx).await?;
                let id = parse_id(ctx, "id", "ad unit id")?;
                let body = read_json_body(ctx)?;
                let settings = wordless_ads::settings::load_settings(ctx.db.as_ref()).await?;
                let existing = wordless_ads::store::get_unit(ctx.db.as_ref(), ctx.site_id, id)
                    .await?
                    .ok_or_else(|| not_found(&format!("Ad unit {id} not found.")))?;
                let input = ads_unit_input(&body, Some(&existing));
                let updated = wordless_ads::store::update_unit(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    id,
                    &input,
                    &settings,
                )
                .await?
                .ok_or_else(|| not_found(&format!("Ad unit {id} not found.")))?;
                ok(updated, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    router.delete(
        "/api/ads/units/:id",
        |ctx| {
            Box::pin(async move {
                require_ads(ctx).await?;
                let id = parse_id(ctx, "id", "ad unit id")?;
                let deleted =
                    wordless_ads::store::delete_unit(ctx.db.as_ref(), ctx.site_id, id).await?;
                if deleted {
                    ok_json(json!({ "deleted": true }), 200)
                } else {
                    Err(not_found(&format!("Ad unit {id} not found.")))
                }
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    // Placement inventory: every placement with its units and the
    // honest reporting note per unit — networks report nothing here,
    // so the inventory says so instead of inventing numbers.
    router.get(
        "/api/ads/inventory",
        |ctx| {
            Box::pin(async move {
                require_ads(ctx).await?;
                ok(
                    wordless_ads::store::inventory(ctx.db.as_ref(), ctx.site_id).await?,
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    // House-ad click: count one real click, then send the reader to
    // the unit's own stored link — never to a caller-supplied URL
    // (that would turn the endpoint into an open redirect).
    router.get(
        "/api/ads/click",
        |ctx| {
            Box::pin(async move {
                let unit_id = ctx
                    .query("unit")
                    .and_then(|q| q.parse::<i64>().ok())
                    .unwrap_or(0);
                let unit = wordless_ads::store::get_unit(ctx.db.as_ref(), ctx.site_id, unit_id)
                    .await?
                    .ok_or_else(|| not_found("Ad unit not found."))?;
                if unit.network != wordless_ads::Network::House {
                    return Err(not_found("Ad unit not found."));
                }
                // In strict consent mode, clicks are not counted until
                // the visitor has accepted (counting is still
                // measuring); the link itself still works.
                let settings = wordless_ads::settings::load_settings(ctx.db.as_ref()).await?;
                let consent = wordless_ads::ConsentState::from_cookie_header(
                    ctx.header("cookie"),
                );
                let count = settings.consent_mode != wordless_ads::ConsentMode::Strict
                    || consent == wordless_ads::ConsentState::Granted;
                if count {
                    let _ = wordless_ads::store::record_house_click(
                        ctx.db.as_ref(),
                        ctx.site_id,
                        unit.id,
                    )
                    .await;
                }
                let target = unit.house_link_url.trim().to_string();
                if target.is_empty() {
                    return Err(not_found("Ad unit not found."));
                }
                Ok(RouteResponse::empty(302).with_header("Location", &target))
            })
        },
        RouteOptions {
            require_auth: false,
            capability: None,
        },
    );

    // ------------------------------------------------------- notifications centre
    router.get(
        "/api/notifications",
        |ctx| {
            Box::pin(async move {
                let user = ctx.user().cloned().ok_or_else(|| {
                    WordlessError::new("unauthorized", 401, "Sign in to read notifications.")
                })?;
                let unread_only = ctx.query("unread").map(|v| v == "1" || v == "true").unwrap_or(false);
                let items = wordless_notifications::list_notifications(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    user.id,
                    unread_only,
                    100,
                )
                .await?;
                let unread =
                    wordless_notifications::unread_count(ctx.db.as_ref(), ctx.site_id, user.id)
                        .await?;
                ok_json(json!({ "notifications": items, "unread": unread }), 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    router.post(
        "/api/notifications/:id/read",
        |ctx| {
            Box::pin(async move {
                let user = ctx.user().cloned().ok_or_else(|| {
                    WordlessError::new("unauthorized", 401, "Sign in to read notifications.")
                })?;
                let id = parse_id(ctx, "id", "notification id")?;
                let marked = wordless_notifications::mark_read(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    user.id,
                    id,
                )
                .await?;
                ok_json(json!({ "read": marked }), 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    router.post(
        "/api/notifications/read-all",
        |ctx| {
            Box::pin(async move {
                let user = ctx.user().cloned().ok_or_else(|| {
                    WordlessError::new("unauthorized", 401, "Sign in to read notifications.")
                })?;
                let marked = wordless_notifications::mark_all_read(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    user.id,
                )
                .await?;
                ok_json(json!({ "markedRead": marked }), 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    router.post(
        "/api/notifications/digest",
        |ctx| {
            Box::pin(async move {
                let email = admin_email(ctx).await;
                if email.trim().is_empty() || !email.contains('@') {
                    return Err(bad_request(
                        "No admin email is set (Settings → General → admin email), so the digest has nowhere to go.",
                    ));
                }
                let (site_name, site_url) =
                    wordless_mail::site_branding(ctx.db.as_ref()).await;
                let outcome = wordless_notifications::queue_digest(
                    ctx.db.as_ref(),
                    &mail_secrets(ctx),
                    &wordless_integrations::WorkerHttpClient,
                    ctx.site_id,
                    &email,
                    &site_name,
                    &site_url,
                )
                .await?;
                match outcome {
                    Some(o) => ok_json(
                        json!({ "sent": true, "items": o.items, "queued": o.mail.queued, "delivered": o.mail.delivered }),
                        200,
                    ),
                    None => ok_json(
                        json!({ "sent": false, "reason": "No unread notifications to digest." }),
                        200,
                    ),
                }
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    // On-demand failed-mail sweep (same job the 5-minute cron trigger
    // runs in lib.rs — the Mail kernel's POST /api/mail/retry-due is
    // the precedent for an on-demand twin). A failed mail row is
    // notified once (`notified` flag), so calling this twice does not
    // duplicate the inbox item.
    router.post(
        "/api/notifications/sweep-failed-mail",
        |ctx| {
            Box::pin(async move {
                let notified =
                    wordless_notifications::notify_failed_mail_all(ctx.db.as_ref()).await?;
                ok_json(json!({ "notified": notified }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    // ------------------------------------------------------- editorial calendar
    router.get(
        "/api/posts/calendar",
        |ctx| {
            Box::pin(async move {
                ok_json(calendar(ctx).await?, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn naira_formats_match_the_contract() {
        assert_eq!(format_naira(250_000), "₦2,500");
        assert_eq!(format_naira(25_000), "₦250");
        assert_eq!(format_naira(1_250_000), "₦12,500");
        assert_eq!(format_naira(2_500_050), "₦25,000.50");
        assert_eq!(format_naira(0), "₦0");
        assert_eq!(format_naira(100), "₦1");
    }

    #[test]
    fn paywall_content_never_leaks_the_body() {
        let decision = wordless_membership::GateDecision::Paywall {
            plan_slug: Some("members".to_string()),
            plan_name: "Members".to_string(),
            price_minor: 250_000,
        };
        let html = paywall_content("A short teaser.", &decision);
        assert!(html.contains("A short teaser."));
        assert!(html.contains("₦2,500"));
        assert!(html.contains("/membership/plans"));
        assert!(!html.contains("SECRET-BODY"));
    }

    #[test]
    fn plan_create_derives_slug_from_name_when_omitted() {
        let input = plan_input(&json!({"name": "Premium", "priceMinor": 250000})).unwrap();
        assert_eq!(input.slug, "premium");
        let input = plan_input(&json!({"name": "Gold Tier", "slug": "gold", "priceMinor": 0})).unwrap();
        assert_eq!(input.slug, "gold");
    }

    #[test]
    fn plan_update_merges_partial_body_over_stored_plan() {
        let existing = wordless_membership::Plan {
            id: 1,
            site_id: 1,
            name: "Premium".to_string(),
            slug: "premium".to_string(),
            description: "Full access.".to_string(),
            price_minor: 250000,
            currency: "NGN".to_string(),
            interval: "monthly".to_string(),
            duration_days: Some(30),
            active: true,
            created_at: String::new(),
            updated_at: String::new(),
        };
        // An activate/deactivate toggle sends only `active` — the
        // name and slug must survive it unchanged.
        let input = plan_update_input(&json!({}), &existing);
        assert_eq!(input.name, "Premium");
        assert_eq!(input.slug, "premium");
        assert_eq!(input.price_minor, 250000);
        // Renaming keeps the slug (gates reference it).
        let input = plan_update_input(&json!({"name": "Premium Plus"}), &existing);
        assert_eq!(input.name, "Premium Plus");
        assert_eq!(input.slug, "premium");
    }
}
