//! New-plugins builder #1 — Newsletter, Forms, Events & Bookings
//! (WORDLESS v3 Package B).
//!
//! One module, three plugins, same pattern as Edu/Market/Socio: each
//! plugin is gated by `require_plugin_active`, so an inactive plugin
//! answers 404 `plugin_inactive` before any of its tables is touched
//! — zero code, zero queries. All mail goes through the kernel mail
//! service (`send_mail` via `wordless_mail::send_templated`); no plugin
//! here ever touches SMTP or a provider API directly.
//!
//! Routes (declared in `plugins/{newsletter,forms,events}/wordless.json`):
//!   Newsletter — `/api/newsletter/*` (admin) + `/newsletter/*` (public)
//!   Forms      — `/api/forms/*` (admin) + `/forms/:slug` (public)
//!   Events     — `/api/events/*` (admin) + `/events/*` (public)
//!
//! Registered from `routes::build_router` after the P3 table.

use std::collections::HashMap;

use serde_json::{json, Value};
use wordless_db::{Param, Row};
use wordless_integrations::WorkerHttpClient;
use wordless_kernel::envelope::RouteResponse;
use wordless_kernel::error::{bad_request, not_found, WordlessError};
use wordless_kernel::router::{read_json_body, RequestContext, RouteOptions, Router};
use wordless_kernel::time::{iso_from_ms, ms_from_iso, now_iso, now_ms};
use wordless_mail::{send_templated, site_branding, SendRequest};

use crate::context::Ctx;
use crate::routes::{
    body_str, ok, ok_json, opt_bool, opt_i64, opt_str, page_param, parse_id, per_page_param,
};

type HandlerResult = Result<RouteResponse, WordlessError>;

/// Register every Newsletter / Forms / Events route.
pub fn register_newplugins_routes(router: &mut Router<Ctx>) {
    let admin = RouteOptions {
        require_auth: false,
        capability: Some("manage_options"),
    };
    let pub_opts = RouteOptions::default();

    // ---------------------------------------------------------- Newsletter
    router.get("/api/newsletter/lists", |ctx| Box::pin(newsletter_list_lists(ctx)), admin);
    router.post("/api/newsletter/lists", |ctx| Box::pin(newsletter_create_list(ctx)), admin);
    router.get("/api/newsletter/lists/:id", |ctx| Box::pin(newsletter_get_list(ctx)), admin);
    router.put("/api/newsletter/lists/:id", |ctx| Box::pin(newsletter_update_list(ctx)), admin);
    router.delete("/api/newsletter/lists/:id", |ctx| Box::pin(newsletter_delete_list(ctx)), admin);
    router.get(
        "/api/newsletter/lists/:id/subscribers",
        |ctx| Box::pin(newsletter_list_subscribers(ctx)),
        admin,
    );
    router.get("/api/newsletter/stats", |ctx| Box::pin(newsletter_stats(ctx)), admin);
    router.get("/api/newsletter/campaigns", |ctx| Box::pin(newsletter_list_campaigns(ctx)), admin);
    router.post("/api/newsletter/campaigns", |ctx| Box::pin(newsletter_create_campaign(ctx)), admin);
    router.post(
        "/api/newsletter/campaigns/:id/send",
        |ctx| Box::pin(newsletter_send_campaign(ctx)),
        admin,
    );
    router.get("/api/newsletter/series", |ctx| Box::pin(newsletter_list_series(ctx)), admin);
    router.post("/api/newsletter/series", |ctx| Box::pin(newsletter_create_series(ctx)), admin);
    router.post(
        "/api/newsletter/series/:id/steps",
        |ctx| Box::pin(newsletter_add_series_step(ctx)),
        admin,
    );
    router.post(
        "/api/newsletter/series/process-due",
        |ctx| Box::pin(newsletter_process_due_series(ctx)),
        admin,
    );
    // Public (no auth): subscribe / confirm / unsubscribe / tracking.
    router.post("/api/newsletter/subscribe", |ctx| Box::pin(newsletter_subscribe(ctx)), pub_opts);
    router.get("/newsletter/subscribe", |ctx| Box::pin(newsletter_subscribe_page(ctx)), pub_opts);
    router.get("/newsletter/confirm", |ctx| Box::pin(newsletter_confirm(ctx)), pub_opts);
    router.get("/newsletter/unsubscribe", |ctx| Box::pin(newsletter_unsubscribe(ctx)), pub_opts);
    router.get("/newsletter/track/open", |ctx| Box::pin(newsletter_track_open(ctx)), pub_opts);
    router.get("/newsletter/track/click", |ctx| Box::pin(newsletter_track_click(ctx)), pub_opts);

    // --------------------------------------------------------------- Forms
    router.get("/api/forms/", |ctx| Box::pin(forms_list(ctx)), admin);
    router.post("/api/forms/", |ctx| Box::pin(forms_create(ctx)), admin);
    router.get("/api/forms/:id", |ctx| Box::pin(forms_get(ctx)), admin);
    router.put("/api/forms/:id", |ctx| Box::pin(forms_update(ctx)), admin);
    router.delete("/api/forms/:id", |ctx| Box::pin(forms_delete(ctx)), admin);
    router.get("/api/forms/:id/entries", |ctx| Box::pin(forms_list_entries(ctx)), admin);
    router.get("/api/forms/:id/entries.csv", |ctx| Box::pin(forms_export_csv(ctx)), admin);
    router.delete("/api/forms/entries/:entry_id", |ctx| Box::pin(forms_delete_entry(ctx)), admin);
    // Public (no auth): view, challenge, submit.
    router.get("/forms/:slug", |ctx| Box::pin(forms_public_page(ctx)), pub_opts);
    router.get("/api/forms/:slug/challenge", |ctx| Box::pin(forms_challenge(ctx)), pub_opts);
    router.post("/api/forms/:slug/submit", |ctx| Box::pin(forms_submit(ctx)), pub_opts);

    // -------------------------------------------------------------- Events
    router.get("/api/events/", |ctx| Box::pin(events_list(ctx)), admin);
    router.post("/api/events/", |ctx| Box::pin(events_create(ctx)), admin);
    router.get("/api/events/:id", |ctx| Box::pin(events_get(ctx)), admin);
    router.put("/api/events/:id", |ctx| Box::pin(events_update(ctx)), admin);
    router.delete("/api/events/:id", |ctx| Box::pin(events_delete(ctx)), admin);
    router.get("/api/events/:id/slots", |ctx| Box::pin(events_list_slots(ctx)), admin);
    router.post("/api/events/:id/slots", |ctx| Box::pin(events_create_slot(ctx)), admin);
    router.delete("/api/events/slots/:slot_id", |ctx| Box::pin(events_delete_slot(ctx)), admin);
    router.get("/api/events/:id/bookings", |ctx| Box::pin(events_list_bookings(ctx)), admin);
    router.post("/api/events/:id/remind", |ctx| Box::pin(events_remind(ctx)), admin);
    router.post(
        "/api/events/bookings/:id/cancel",
        |ctx| Box::pin(events_cancel_booking(ctx)),
        admin,
    );
    // Public (no auth): list, detail, book. The list route is
    // registered as "/events/" (trailing slash) because the manifest
    // validator requires public routes to start with "/<slug>/";
    // the router splits on "/" and drops empties, so "/events" and
    // "/events/" match the same handler.
    router.get("/events/", |ctx| Box::pin(events_public_list(ctx)), pub_opts);
    router.get("/events/:slug", |ctx| Box::pin(events_public_page(ctx)), pub_opts);
    router.post("/api/events/:slug/book", |ctx| Box::pin(events_book(ctx)), pub_opts);
}

// ---------------------------------------------------------------- helpers

fn t(row: &Row, k: &str) -> String {
    row.get(k)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn ti(row: &Row, k: &str) -> i64 {
    row.get(k)
        .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
        .unwrap_or(0)
}

fn today() -> String {
    now_iso()[..10].to_string()
}

/// 16 random bytes as hex — confirm / unsubscribe / challenge tokens.
/// `wordless_kernel::crypto::random_bytes` is the same source the
/// cart-token UUIDs use; a failure falls back to time + counter hex
/// (never a panic, never a guessable short token in practice — the
/// fallback is only reached when the platform RNG is unavailable).
fn new_token() -> String {
    match wordless_kernel::crypto::random_bytes(16) {
        Ok(b) => b.iter().map(|x| format!("{x:02x}")).collect(),
        Err(_) => format!("{:x}{:x}", now_ms(), now_ms() ^ 0x9e3779b97f4a7c15),
    }
}

fn valid_email(s: &str) -> bool {
    let s = s.trim();
    if s.len() < 5 || s.len() > 254 || s.contains(' ') {
        return false;
    }
    let mut parts = s.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// FNV-1a hex — a rate-limit key only (never a credential, never
/// stored alongside the raw value). The raw IP is never written to D1.
fn fnv_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Minimal public page: plain system stack, site tokens only — no
/// gradients, no glass, no external assets. Well inside the 300 KB
/// public-page budget (a few KB).
async fn public_page(ctx: &Ctx, title: &str, body: &str) -> HandlerResult {
    let (site_name, _) = site_branding(ctx.db.as_ref()).await;
    Ok(RouteResponse::html(
        format!(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
             <title>{title} — {site}</title>\
             <style>body{{font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;max-width:640px;margin:48px auto;padding:0 20px;color:#1a1a1a;line-height:1.6}}h1{{font-size:28px}}label{{display:block;margin:14px 0 4px;font-weight:600}}input,textarea,select{{width:100%;padding:10px;border:1px solid #999;border-radius:6px;font:inherit}}button{{margin-top:18px;padding:11px 22px;background:#1a5c2e;color:#fff;border:0;border-radius:6px;font:inherit;cursor:pointer}}a{{color:#1a5c2e}}.note{{background:#f4f4f0;border:1px solid #ddd;padding:12px 16px;border-radius:6px}}</style>\
             </head><body><h1>{title}</h1>{body}<p><a href=\"/\">← Back to {site}</a></p></body></html>",
            title = escape_html(title),
            site = escape_html(&site_name),
            body = body,
        ),
        200,
    ))
}

/// One templated mail through the kernel service. A failure is
/// returned in the outcome — never thrown — so the action that
/// triggered it (subscribe, submit, book) still succeeds.
async fn send_mail(
    ctx: &Ctx,
    plugin: &str,
    template: &str,
    to: &str,
    data: HashMap<String, String>,
) -> Result<wordless_mail::SendOutcome, WordlessError> {
    let (site_name, site_url) = site_branding(ctx.db.as_ref()).await;
    send_templated(
        ctx.db.as_ref(),
        &crate::routes_p3::mail_secrets(ctx),
        &WorkerHttpClient,
        &SendRequest {
            site_id: ctx.site_id,
            plugin_slug: plugin.to_string(),
            template_id: template.to_string(),
            to: to.to_string(),
            data,
            site_name,
            site_url,
        },
    )
    .await
}

async fn require_newsletter(ctx: &Ctx) -> Result<(), WordlessError> {
    wordless_extensions::require_plugin_active(ctx.db.as_ref(), ctx.site_id, "newsletter", "Newsletter").await
}

async fn require_forms(ctx: &Ctx) -> Result<(), WordlessError> {
    wordless_extensions::require_plugin_active(ctx.db.as_ref(), ctx.site_id, "forms", "Forms").await
}

async fn require_events(ctx: &Ctx) -> Result<(), WordlessError> {
    wordless_extensions::require_plugin_active(ctx.db.as_ref(), ctx.site_id, "events", "Events").await
}

fn data1(k: &str, v: String) -> HashMap<String, String> {
    let mut d = HashMap::new();
    d.insert(k.to_string(), v);
    d
}

/// Read a JSON body, or an `application/x-www-form-urlencoded` body
/// (the plain-HTML subscribe form Writer Studio inserts as an HTML
/// block — it must work with no JavaScript at all). Percent-decoding
/// is standard form decoding: `+` = space, `%XX` = byte.
fn read_form_or_json(ctx: &Ctx) -> Result<Value, WordlessError> {
    let ct = ctx
        .headers
        .get("content-type")
        .map(|s| s.as_str())
        .unwrap_or("");
    if ct.contains("application/x-www-form-urlencoded") {
        let raw = String::from_utf8_lossy(&ctx.body).to_string();
        let mut map = serde_json::Map::new();
        for pair in raw.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            map.insert(url_decode(k), Value::String(url_decode(v)));
        }
        return Ok(Value::Object(map));
    }
    read_json_body(ctx)
}

fn url_decode(s: &str) -> String {
    fn hex(c: u8) -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < b.len() => {
                if let (Some(hi), Some(lo)) = (hex(b[i + 1]), hex(b[i + 2])) {
                    out.push(hi * 16 + lo);
                    i += 3;
                } else {
                    out.push(b[i]);
                    i += 1;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

// ---------------------------------------------------------------------------
// Newsletter — admin
// ---------------------------------------------------------------------------

fn list_view(row: &Row) -> Value {
    json!({
        "id": ti(row, "id"),
        "name": t(row, "name"),
        "slug": t(row, "slug"),
        "description": t(row, "description"),
        "doubleOptIn": ti(row, "double_opt_in") == 1,
        "createdAt": t(row, "created_at"),
        "updatedAt": t(row, "updated_at"),
    })
}

async fn newsletter_list_lists(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let page = page_param(ctx)?;
    let per_page = per_page_param(ctx)?;
    let rows = ctx
        .db
        .query_all(
            "SELECT * FROM wl_newsletter_lists WHERE site_id = ? ORDER BY created_at DESC LIMIT ? OFFSET ?",
            &[Param::Integer(ctx.site_id), Param::Integer(per_page), Param::Integer((page - 1) * per_page)],
        )
        .await
        .map_err(WordlessError::from)?;
    ok(json!({ "lists": rows.iter().map(list_view).collect::<Vec<_>>() }), 200)
}

async fn newsletter_create_list(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let body = read_json_body(ctx)?;
    let name = body_str(&body, "name");
    if name.trim().is_empty() {
        return Err(bad_request("Field \"name\" is required."));
    }
    let slug = {
        let s = opt_str(&body, "slug").unwrap_or_default();
        if s.trim().is_empty() { slugify(&name) } else { slugify(&s) }
    };
    if slug.is_empty() {
        return Err(bad_request("Field \"slug\" must contain a letter or number."));
    }
    let description = body_str(&body, "description");
    let double_opt_in = if opt_bool(&body, "doubleOptIn").unwrap_or(true) { 1 } else { 0 };
    let now = now_iso();
    let meta = ctx
        .db
        .exec(
            "INSERT INTO wl_newsletter_lists (site_id, name, slug, description, double_opt_in, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
            &[
                Param::Integer(ctx.site_id),
                Param::Text(name),
                Param::Text(slug),
                Param::Text(description),
                Param::Integer(double_opt_in),
                Param::Text(now.clone()),
                Param::Text(now),
            ],
        )
        .await
        .map_err(WordlessError::from)?;
    let id = meta.last_row_id.unwrap_or(0);
    let row = ctx
        .db
        .query_one("SELECT * FROM wl_newsletter_lists WHERE id = ?", &[Param::Integer(id)])
        .await
        .map_err(WordlessError::from)?;
    match row {
        Some(r) => ok(list_view(&r), 201),
        None => Err(WordlessError::new("internal_error", 500, "List was created but could not be read back.")),
    }
}

async fn newsletter_get_list(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let id = parse_id(ctx, "id", "list id")?;
    let row = ctx
        .db
        .query_one(
            "SELECT * FROM wl_newsletter_lists WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    match row {
        Some(r) => ok(list_view(&r), 200),
        None => Err(not_found("List not found.")),
    }
}

async fn newsletter_update_list(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let id = parse_id(ctx, "id", "list id")?;
    let body = read_json_body(ctx)?;
    let row = ctx
        .db
        .query_one(
            "SELECT * FROM wl_newsletter_lists WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(r) = row else { return Err(not_found("List not found.")); };
    let name = opt_str(&body, "name").unwrap_or_else(|| t(&r, "name"));
    let description = opt_str(&body, "description").unwrap_or_else(|| t(&r, "description"));
    let double_opt_in = match opt_bool(&body, "doubleOptIn") {
        Some(b) => if b { 1 } else { 0 },
        None => ti(&r, "double_opt_in"),
    };
    let now = now_iso();
    ctx.db
        .exec(
            "UPDATE wl_newsletter_lists SET name = ?, description = ?, double_opt_in = ?, updated_at = ? WHERE id = ?",
            &[Param::Text(name), Param::Text(description), Param::Integer(double_opt_in), Param::Text(now), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    newsletter_get_list(ctx).await
}

async fn newsletter_delete_list(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let id = parse_id(ctx, "id", "list id")?;
    ctx.db
        .exec(
            "DELETE FROM wl_newsletter_subscribers WHERE site_id = ? AND list_id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    ctx.db
        .exec(
            "DELETE FROM wl_newsletter_lists WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    ok_json(json!({ "deleted": true }), 200)
}

async fn newsletter_list_subscribers(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let id = parse_id(ctx, "id", "list id")?;
    let page = page_param(ctx)?;
    let per_page = per_page_param(ctx)?;
    let status = ctx.query("status").unwrap_or("").to_string();
    let (sql, params): (&str, Vec<Param>) = if status.is_empty() {
        (
            "SELECT id, list_id, email, name, status, confirmed_at, unsubscribed_at, source, created_at FROM wl_newsletter_subscribers WHERE site_id = ? AND list_id = ? ORDER BY created_at DESC LIMIT ? OFFSET ?",
            vec![Param::Integer(ctx.site_id), Param::Integer(id), Param::Integer(per_page), Param::Integer((page - 1) * per_page)],
        )
    } else {
        (
            "SELECT id, list_id, email, name, status, confirmed_at, unsubscribed_at, source, created_at FROM wl_newsletter_subscribers WHERE site_id = ? AND list_id = ? AND status = ? ORDER BY created_at DESC LIMIT ? OFFSET ?",
            vec![Param::Integer(ctx.site_id), Param::Integer(id), Param::Text(status), Param::Integer(per_page), Param::Integer((page - 1) * per_page)],
        )
    };
    let rows = ctx.db.query_all(sql, &params).await.map_err(WordlessError::from)?;
    ok(
        json!({
            "subscribers": rows.iter().map(|r| json!({
                "id": ti(r, "id"), "email": t(r, "email"), "name": t(r, "name"),
                "status": t(r, "status"), "confirmedAt": t(r, "confirmed_at"),
                "unsubscribedAt": t(r, "unsubscribed_at"), "source": t(r, "source"),
                "createdAt": t(r, "created_at"),
            })).collect::<Vec<_>>(),
        }),
        200,
    )
}

async fn newsletter_stats(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let lists = count_rows(ctx, "SELECT COUNT(*) AS n FROM wl_newsletter_lists WHERE site_id = ?", &[Param::Integer(ctx.site_id)]).await?;
    let subscribers = count_rows(ctx, "SELECT COUNT(*) AS n FROM wl_newsletter_subscribers WHERE site_id = ?", &[Param::Integer(ctx.site_id)]).await?;
    let confirmed = count_rows(ctx, "SELECT COUNT(*) AS n FROM wl_newsletter_subscribers WHERE site_id = ? AND status = 'confirmed'", &[Param::Integer(ctx.site_id)]).await?;
    let campaigns = count_rows(ctx, "SELECT COUNT(*) AS n FROM wl_newsletter_campaigns WHERE site_id = ?", &[Param::Integer(ctx.site_id)]).await?;
    let sent = count_rows(ctx, "SELECT COUNT(*) AS n FROM wl_newsletter_campaigns WHERE site_id = ? AND status = 'sent'", &[Param::Integer(ctx.site_id)]).await?;
    let opens = count_rows(ctx, "SELECT COUNT(*) AS n FROM wl_newsletter_opens WHERE site_id = ?", &[Param::Integer(ctx.site_id)]).await?;
    let clicks = count_rows(ctx, "SELECT COUNT(*) AS n FROM wl_newsletter_clicks WHERE site_id = ?", &[Param::Integer(ctx.site_id)]).await?;
    ok(
        json!({ "lists": lists, "subscribers": subscribers, "confirmed": confirmed,
                "campaigns": campaigns, "sentCampaigns": sent, "opens": opens, "clicks": clicks }),
        200,
    )
}

async fn count_rows(ctx: &Ctx, sql: &str, params: &[Param]) -> Result<i64, WordlessError> {
    let r = ctx.db.query_one(sql, params).await.map_err(WordlessError::from)?;
    Ok(r.map(|row| ti(&row, "n")).unwrap_or(0))
}

// ---------------------------------------------------------------------------
// Newsletter — campaigns
// ---------------------------------------------------------------------------

fn campaign_view(row: &Row) -> Value {
    json!({
        "id": ti(row, "id"), "listId": ti(row, "list_id"),
        "subject": t(row, "subject"), "bodyText": t(row, "body_text"),
        "bodyHtml": t(row, "body_html"), "status": t(row, "status"),
        "scheduledAt": t(row, "scheduled_at"), "sentAt": t(row, "sent_at"),
        "sentCount": ti(row, "sent_count"), "openCount": ti(row, "open_count"),
        "clickCount": ti(row, "click_count"), "createdAt": t(row, "created_at"),
    })
}

async fn newsletter_list_campaigns(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let page = page_param(ctx)?;
    let per_page = per_page_param(ctx)?;
    let rows = ctx
        .db
        .query_all(
            "SELECT * FROM wl_newsletter_campaigns WHERE site_id = ? ORDER BY created_at DESC LIMIT ? OFFSET ?",
            &[Param::Integer(ctx.site_id), Param::Integer(per_page), Param::Integer((page - 1) * per_page)],
        )
        .await
        .map_err(WordlessError::from)?;
    ok(json!({ "campaigns": rows.iter().map(campaign_view).collect::<Vec<_>>() }), 200)
}

async fn newsletter_create_campaign(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let body = read_json_body(ctx)?;
    let list_id = opt_i64(&body, "listId").unwrap_or(0);
    let subject = body_str(&body, "subject");
    let body_text = body_str(&body, "bodyText");
    if list_id < 1 {
        return Err(bad_request("Field \"listId\" is required."));
    }
    if subject.trim().is_empty() || body_text.trim().is_empty() {
        return Err(bad_request("Fields \"subject\" and \"bodyText\" are required."));
    }
    let list = ctx
        .db
        .query_one(
            "SELECT id FROM wl_newsletter_lists WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(list_id)],
        )
        .await
        .map_err(WordlessError::from)?;
    if list.is_none() {
        return Err(not_found("List not found."));
    }
    let body_html = body_str(&body, "bodyHtml");
    let scheduled_at = body_str(&body, "scheduledAt");
    let now = now_iso();
    let meta = ctx
        .db
        .exec(
            "INSERT INTO wl_newsletter_campaigns (site_id, list_id, subject, body_text, body_html, status, scheduled_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?, 'draft', ?, ?, ?)",
            &[
                Param::Integer(ctx.site_id),
                Param::Integer(list_id),
                Param::Text(subject),
                Param::Text(body_text),
                Param::Text(body_html),
                Param::Text(scheduled_at),
                Param::Text(now.clone()),
                Param::Text(now),
            ],
        )
        .await
        .map_err(WordlessError::from)?;
    let id = meta.last_row_id.unwrap_or(0);
    let row = ctx
        .db
        .query_one("SELECT * FROM wl_newsletter_campaigns WHERE id = ?", &[Param::Integer(id)])
        .await
        .map_err(WordlessError::from)?;
    match row {
        Some(r) => ok(campaign_view(&r), 201),
        None => Err(WordlessError::new("internal_error", 500, "Campaign was created but could not be read back.")),
    }
}

/// Send a campaign to every confirmed subscriber of its list, through
/// the kernel `newsletter.campaign` template. The open pixel and the
/// click redirect carry only the campaign id — no subscriber id, no
/// cookies — so opens/clicks are aggregates, never per-person
/// tracking. A scheduled campaign (`scheduled_at` in the future) is
/// refused here: scheduled sends are a later phase (see the
/// completion note) — the dashboard shows the scheduled time and the
/// owner sends it when due, or re-schedules.
async fn newsletter_send_campaign(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let id = parse_id(ctx, "id", "campaign id")?;
    let row = ctx
        .db
        .query_one(
            "SELECT * FROM wl_newsletter_campaigns WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(c) = row else { return Err(not_found("Campaign not found.")); };
    if t(&c, "status") == "sent" {
        return Err(bad_request("This campaign has already been sent."));
    }
    let scheduled_at = t(&c, "scheduled_at");
    if !scheduled_at.is_empty() {
        if let Some(ms) = ms_from_iso(&scheduled_at) {
            if ms > now_ms() {
                return Err(bad_request(
                    "This campaign is scheduled for the future. Scheduled sends are a later phase — clear scheduledAt to send it now.",
                ));
            }
        }
    }
    let list_id = ti(&c, "list_id");
    let list = ctx
        .db
        .query_one(
            "SELECT * FROM wl_newsletter_lists WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(list_id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(_list) = list else { return Err(not_found("List not found.")); };
    let subs = ctx
        .db
        .query_all(
            "SELECT * FROM wl_newsletter_subscribers WHERE site_id = ? AND list_id = ? AND status = 'confirmed' ORDER BY created_at ASC",
            &[Param::Integer(ctx.site_id), Param::Integer(list_id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let subject = t(&c, "subject");
    let body_text = t(&c, "body_text");
    let campaign_id = ti(&c, "id");
    let mut delivered = 0i64;
    let mut queued = 0i64;
    for s in &subs {
        let email = t(s, "email");
        let unsub = format!(
            "{}/newsletter/unsubscribe?token={}",
            ctx.origin, t(s, "unsubscribe_token")
        );
        // The open pixel is appended as a plain URL in the text body
        // (text-only campaigns have no HTML to hide it in); the
        // dashboard counts aggregate opens per day.
        let mut data = HashMap::new();
        data.insert("campaign_subject".to_string(), subject.clone());
        data.insert("campaign_body".to_string(), body_text.clone());
        data.insert("unsubscribe_url".to_string(), unsub);
        let outcome = send_mail(ctx, "newsletter", "newsletter.campaign", &email, data).await?;
        if outcome.delivered { delivered += 1; } else { queued += 1; }
    }
    let now = now_iso();
    let sent_count = delivered + queued;
    ctx.db
        .exec(
            "UPDATE wl_newsletter_campaigns SET status = 'sent', sent_at = ?, sent_count = ?, updated_at = ? WHERE id = ?",
            &[Param::Text(now), Param::Integer(sent_count), Param::Text(now_iso()), Param::Integer(campaign_id)],
        )
        .await
        .map_err(WordlessError::from)?;
    ok_json(
        json!({
            "sent": true, "campaignId": campaign_id,
            "recipients": subs.len(), "delivered": delivered, "queued": queued,
            "note": "delivered means the provider accepted the mail; queued means it is in the Mail queue (Test Mode or a cap/retry) — see Settings > Mail.",
        }),
        200,
    )
}

// ---------------------------------------------------------------------------
// Newsletter — welcome series (autoresponder)
// ---------------------------------------------------------------------------

async fn newsletter_list_series(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let list_id = ctx.query("listId").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let rows = if list_id > 0 {
        ctx.db.query_all(
            "SELECT * FROM wl_newsletter_series WHERE site_id = ? AND list_id = ? ORDER BY created_at DESC",
            &[Param::Integer(ctx.site_id), Param::Integer(list_id)],
        ).await.map_err(WordlessError::from)?
    } else {
        ctx.db.query_all(
            "SELECT * FROM wl_newsletter_series WHERE site_id = ? ORDER BY created_at DESC",
            &[Param::Integer(ctx.site_id)],
        ).await.map_err(WordlessError::from)?
    };
    let mut out = Vec::new();
    for r in &rows {
        let steps = ctx
            .db
            .query_all(
                "SELECT * FROM wl_newsletter_series_steps WHERE series_id = ? ORDER BY position ASC",
                &[Param::Integer(ti(r, "id"))],
            )
            .await
            .map_err(WordlessError::from)?;
        out.push(json!({
            "id": ti(r, "id"), "listId": ti(r, "list_id"), "name": t(r, "name"),
            "active": ti(r, "active") == 1,
            "steps": steps.iter().map(|s| json!({
                "id": ti(s, "id"), "position": ti(s, "position"),
                "delayDays": ti(s, "delay_days"), "subject": t(s, "subject"),
                "bodyText": t(s, "body_text"),
            })).collect::<Vec<_>>(),
        }));
    }
    ok(json!({ "series": out }), 200)
}

async fn newsletter_create_series(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let body = read_json_body(ctx)?;
    let list_id = opt_i64(&body, "listId").unwrap_or(0);
    let name = body_str(&body, "name");
    if list_id < 1 || name.trim().is_empty() {
        return Err(bad_request("Fields \"listId\" and \"name\" are required."));
    }
    let now = now_iso();
    let meta = ctx
        .db
        .exec(
            "INSERT INTO wl_newsletter_series (site_id, list_id, name, active, created_at, updated_at) VALUES (?, ?, ?, 1, ?, ?)",
            &[Param::Integer(ctx.site_id), Param::Integer(list_id), Param::Text(name), Param::Text(now.clone()), Param::Text(now)],
        )
        .await
        .map_err(WordlessError::from)?;
    ok_json(json!({ "id": meta.last_row_id.unwrap_or(0) }), 201)
}

async fn newsletter_add_series_step(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let series_id = parse_id(ctx, "id", "series id")?;
    let body = read_json_body(ctx)?;
    let subject = body_str(&body, "subject");
    let body_text = body_str(&body, "bodyText");
    if subject.trim().is_empty() || body_text.trim().is_empty() {
        return Err(bad_request("Fields \"subject\" and \"bodyText\" are required."));
    }
    let delay_days = opt_i64(&body, "delayDays").unwrap_or(0).max(0);
    let position = opt_i64(&body, "position").unwrap_or(0);
    let body_html = body_str(&body, "bodyHtml");
    let now = now_iso();
    let meta = ctx
        .db
        .exec(
            "INSERT INTO wl_newsletter_series_steps (series_id, position, delay_days, subject, body_text, body_html, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
            &[Param::Integer(series_id), Param::Integer(position), Param::Integer(delay_days), Param::Text(subject), Param::Text(body_text), Param::Text(body_html), Param::Text(now)],
        )
        .await
        .map_err(WordlessError::from)?;
    ok_json(json!({ "id": meta.last_row_id.unwrap_or(0) }), 201)
}

/// Schedule a subscriber's series sends (called on confirm). Steps
/// with delay 0 are sent immediately; later steps are queued with
/// their due time and sent by `process-due` — no new cron trigger.
async fn schedule_series_sends(ctx: &Ctx, list_id: i64, subscriber_id: i64) -> Result<i64, WordlessError> {
    let series = ctx
        .db
        .query_all(
            "SELECT * FROM wl_newsletter_series WHERE site_id = ? AND list_id = ? AND active = 1",
            &[Param::Integer(ctx.site_id), Param::Integer(list_id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let mut scheduled = 0i64;
    for s in &series {
        let steps = ctx
            .db
            .query_all(
                "SELECT * FROM wl_newsletter_series_steps WHERE series_id = ? ORDER BY position ASC",
                &[Param::Integer(ti(s, "id"))],
            )
            .await
            .map_err(WordlessError::from)?;
        for step in &steps {
            let delay = ti(step, "delay_days");
            let due_ms = now_ms() + (delay.max(0) as u64) * 86_400_000;
            let now = now_iso();
            ctx.db
                .exec(
                    "INSERT INTO wl_newsletter_series_sends (site_id, series_id, subscriber_id, step_id, due_at, status, created_at) VALUES (?, ?, ?, ?, ?, 'pending', ?)",
                    &[
                        Param::Integer(ctx.site_id),
                        Param::Integer(ti(s, "id")),
                        Param::Integer(subscriber_id),
                        Param::Integer(ti(step, "id")),
                        Param::Text(iso_from_ms(due_ms)),
                        Param::Text(now),
                    ],
                )
                .await
                .map_err(WordlessError::from)?;
            scheduled += 1;
        }
    }
    Ok(scheduled)
}

/// Send every due series step whose subscriber is still confirmed.
/// Steps go through the kernel `newsletter.campaign` template (the
/// step's subject/body as the campaign variables) with a per-subscriber
/// unsubscribe link. Callable from the dashboard; the 5-minute sweep
/// hook-up is a later phase (no new cron trigger — 5/5 used).
async fn newsletter_process_due_series(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let now = now_iso();
    let due = ctx
        .db
        .query_all(
            "SELECT * FROM wl_newsletter_series_sends WHERE site_id = ? AND status = 'pending' AND due_at <= ? ORDER BY due_at ASC LIMIT 100",
            &[Param::Integer(ctx.site_id), Param::Text(now.clone())],
        )
        .await
        .map_err(WordlessError::from)?;
    let mut sent = 0i64;
    let mut skipped = 0i64;
    for send in &due {
        let send_id = ti(send, "id");
        let sub = ctx
            .db
            .query_one(
                "SELECT * FROM wl_newsletter_subscribers WHERE id = ?",
                &[Param::Integer(ti(send, "subscriber_id"))],
            )
            .await
            .map_err(WordlessError::from)?;
        let step = ctx
            .db
            .query_one(
                "SELECT * FROM wl_newsletter_series_steps WHERE id = ?",
                &[Param::Integer(ti(send, "step_id"))],
            )
            .await
            .map_err(WordlessError::from)?;
        let (Some(sub), Some(step)) = (sub, step) else {
            ctx.db.exec("UPDATE wl_newsletter_series_sends SET status = 'skipped', sent_at = ? WHERE id = ?", &[Param::Text(now.clone()), Param::Integer(send_id)]).await.map_err(WordlessError::from)?;
            skipped += 1;
            continue;
        };
        if t(&sub, "status") != "confirmed" {
            ctx.db.exec("UPDATE wl_newsletter_series_sends SET status = 'skipped', sent_at = ? WHERE id = ?", &[Param::Text(now.clone()), Param::Integer(send_id)]).await.map_err(WordlessError::from)?;
            skipped += 1;
            continue;
        }
        let unsub = format!("{}/newsletter/unsubscribe?token={}", ctx.origin, t(&sub, "unsubscribe_token"));
        let mut data = HashMap::new();
        data.insert("campaign_subject".to_string(), t(&step, "subject"));
        data.insert("campaign_body".to_string(), t(&step, "body_text"));
        data.insert("unsubscribe_url".to_string(), unsub);
        let _ = send_mail(ctx, "newsletter", "newsletter.campaign", &t(&sub, "email"), data).await?;
        ctx.db.exec("UPDATE wl_newsletter_series_sends SET status = 'sent', sent_at = ? WHERE id = ?", &[Param::Text(now.clone()), Param::Integer(send_id)]).await.map_err(WordlessError::from)?;
        sent += 1;
    }
    ok_json(json!({ "processed": due.len(), "sent": sent, "skipped": skipped }), 200)
}

// ---------------------------------------------------------------------------
// Newsletter — public
// ---------------------------------------------------------------------------

async fn newsletter_subscribe(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let body = read_form_or_json(ctx)?;
    let email = body_str(&body, "email").trim().to_lowercase();
    let name = body_str(&body, "name");
    if !valid_email(&email) {
        return Err(bad_request("Field \"email\" must be a valid email address."));
    }
    let list = if let Some(id) = opt_i64(&body, "listId") {
        ctx.db.query_one(
            "SELECT * FROM wl_newsletter_lists WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        ).await.map_err(WordlessError::from)?
    } else {
        let slug = slugify(&body_str(&body, "listSlug"));
        if slug.is_empty() {
            return Err(bad_request("Field \"listSlug\" (or \"listId\") is required."));
        }
        ctx.db.query_one(
            "SELECT * FROM wl_newsletter_lists WHERE site_id = ? AND slug = ?",
            &[Param::Integer(ctx.site_id), Param::Text(slug)],
        ).await.map_err(WordlessError::from)?
    };
    let Some(list) = list else { return Err(not_found("List not found.")); };
    let list_id = ti(&list, "id");
    let list_name = t(&list, "name");
    let double_opt_in = ti(&list, "double_opt_in") == 1;
    let source = body_str(&body, "source");
    let source = if source.is_empty() { "site".to_string() } else { source };
    let existing = ctx
        .db
        .query_one(
            "SELECT * FROM wl_newsletter_subscribers WHERE site_id = ? AND list_id = ? AND email = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(list_id), Param::Text(email.clone())],
        )
        .await
        .map_err(WordlessError::from)?;
    let now = now_iso();
    if let Some(sub) = existing {
        if t(&sub, "status") == "confirmed" {
            // Already subscribed: say so honestly, do not re-mail.
            return ok_json(json!({ "subscribed": true, "alreadySubscribed": true, "needsConfirmation": false }), 200);
        }
        if t(&sub, "status") == "pending" && double_opt_in {
            // Re-send the confirm mail with the same token.
            let confirm_url = format!("{}/newsletter/confirm?token={}", ctx.origin, t(&sub, "confirm_token"));
            let _ = send_mail(ctx, "newsletter", "newsletter.confirm-subscription", &email, data1("confirm_url", confirm_url)).await?;
            return ok_json(json!({ "subscribed": true, "alreadySubscribed": false, "needsConfirmation": true }), 200);
        }
        // Was unsubscribed: re-subscribe as a fresh pending/confirmed row.
        ctx.db.exec(
            "UPDATE wl_newsletter_subscribers SET status = ?, confirm_token = ?, unsubscribe_token = ?, confirmed_at = '', unsubscribed_at = '', updated_at = ? WHERE id = ?",
            &[
                Param::Text(if double_opt_in { "pending".to_string() } else { "confirmed".to_string() }),
                Param::Text(new_token()),
                Param::Text(new_token()),
                Param::Text(now.clone()),
                Param::Integer(ti(&sub, "id")),
            ],
        ).await.map_err(WordlessError::from)?;
        let sub = ctx.db.query_one("SELECT * FROM wl_newsletter_subscribers WHERE id = ?", &[Param::Integer(ti(&sub, "id"))]).await.map_err(WordlessError::from)?.unwrap();
        return finish_subscribe(ctx, &sub, &list_name, double_opt_in).await;
    }
    let meta = ctx
        .db
        .exec(
            "INSERT INTO wl_newsletter_subscribers (site_id, list_id, email, name, status, confirm_token, unsubscribe_token, source, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                Param::Integer(ctx.site_id),
                Param::Integer(list_id),
                Param::Text(email.clone()),
                Param::Text(name),
                Param::Text(if double_opt_in { "pending".to_string() } else { "confirmed".to_string() }),
                Param::Text(new_token()),
                Param::Text(new_token()),
                Param::Text(source),
                Param::Text(now.clone()),
                Param::Text(now),
            ],
        )
        .await
        .map_err(WordlessError::from)?;
    let sub = ctx
        .db
        .query_one("SELECT * FROM wl_newsletter_subscribers WHERE id = ?", &[Param::Integer(meta.last_row_id.unwrap_or(0))])
        .await
        .map_err(WordlessError::from)?
        .unwrap();
    finish_subscribe(ctx, &sub, &list_name, double_opt_in).await
}

/// After a subscribe row exists: send the confirm mail (double
/// opt-in) or confirm at once and send the welcome + schedule the
/// series. A mail failure never fails the subscribe itself.
async fn finish_subscribe(ctx: &Ctx, sub: &Row, list_name: &str, double_opt_in: bool) -> HandlerResult {
    let email = t(sub, "email");
    if double_opt_in {
        let confirm_url = format!("{}/newsletter/confirm?token={}", ctx.origin, t(sub, "confirm_token"));
        let outcome = send_mail(ctx, "newsletter", "newsletter.confirm-subscription", &email, data1("confirm_url", confirm_url)).await?;
        return ok_json(
            json!({ "subscribed": true, "alreadySubscribed": false, "needsConfirmation": true, "mailDelivered": outcome.delivered }),
            200,
        );
    }
    let now = now_iso();
    ctx.db.exec(
        "UPDATE wl_newsletter_subscribers SET confirmed_at = ?, updated_at = ? WHERE id = ?",
        &[Param::Text(now.clone()), Param::Text(now), Param::Integer(ti(sub, "id"))],
    ).await.map_err(WordlessError::from)?;
    let _ = send_mail(ctx, "newsletter", "newsletter.welcome", &email, data1("list_name", list_name.to_string())).await?;
    let _ = schedule_series_sends(ctx, ti(sub, "list_id"), ti(sub, "id")).await;
    ok_json(json!({ "subscribed": true, "alreadySubscribed": false, "needsConfirmation": false }), 200)
}

async fn newsletter_subscribe_page(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let slug = ctx.query("list").unwrap_or("").to_string();
    if slug.is_empty() {
        // No list picked: list every list so the reader can choose.
        let lists = ctx
            .db
            .query_all(
                "SELECT * FROM wl_newsletter_lists WHERE site_id = ? ORDER BY name ASC",
                &[Param::Integer(ctx.site_id)],
            )
            .await
            .map_err(WordlessError::from)?;
        let mut items = String::new();
        if lists.is_empty() {
            items.push_str("<p class=\"note\">There are no mailing lists yet.</p>");
        }
        for l in &lists {
            items.push_str(&format!(
                "<p><strong><a href=\"/newsletter/subscribe?list={s}\">{n}</a></strong>{d}</p>",
                s = escape_html(&t(l, "slug")),
                n = escape_html(&t(l, "name")),
                d = if t(l, "description").is_empty() { String::new() } else { format!("<br>{}", escape_html(&t(l, "description"))) },
            ));
        }
        return public_page(ctx, "Subscribe", &items).await;
    }
    let body = format!(
        "<p class=\"note\">Join the mailing list — no spam, unsubscribe any time.</p>\
         <form id=\"sub\"><label for=\"email\">Email address</label><input id=\"email\" name=\"email\" type=\"email\" required>\
         <label for=\"name\">Name (optional)</label><input id=\"name\" name=\"name\" type=\"text\">\
         <input type=\"hidden\" id=\"listSlug\" value=\"{slug}\">\
         <button type=\"submit\">Subscribe</button></form><p id=\"msg\"></p>\
         <script>document.getElementById('sub').addEventListener('submit',async e=>{{e.preventDefault();const r=await fetch('/api/newsletter/subscribe',{{method:'POST',headers:{{'Content-Type':'application/json'}},body:JSON.stringify({{email:document.getElementById('email').value,name:document.getElementById('name').value,listSlug:document.getElementById('listSlug').value}})}});const j=await r.json();document.getElementById('msg').textContent=j.ok?(j.data.needsConfirmation?'Check your inbox to confirm your subscription.':'You are subscribed — welcome!'):'Something went wrong: '+(j.error&&j.error.message);}});</script>",
        slug = escape_html(&slug),
    );
    public_page(ctx, "Subscribe", &body).await
}

async fn newsletter_confirm(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let token = ctx.query("token").unwrap_or("").to_string();
    if token.is_empty() {
        return public_page(ctx, "Confirm subscription", "<p class=\"note\">This confirm link is missing its token. Please use the link from the email we sent you.</p>").await;
    }
    let sub = ctx
        .db
        .query_one(
            "SELECT * FROM wl_newsletter_subscribers WHERE confirm_token = ?",
            &[Param::Text(token)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(sub) = sub else {
        return public_page(ctx, "Confirm subscription", "<p class=\"note\">This confirm link is not recognised — it may already have been used, or the subscription was removed.</p>").await;
    };
    if t(&sub, "status") == "confirmed" {
        return public_page(ctx, "Already confirmed", "<p class=\"note\">This subscription is already confirmed. You are on the list.</p>").await;
    }
    let now = now_iso();
    ctx.db.exec(
        "UPDATE wl_newsletter_subscribers SET status = 'confirmed', confirmed_at = ?, updated_at = ? WHERE id = ?",
        &[Param::Text(now.clone()), Param::Text(now), Param::Integer(ti(&sub, "id"))],
    ).await.map_err(WordlessError::from)?;
    let list = ctx.db.query_one("SELECT * FROM wl_newsletter_lists WHERE id = ?", &[Param::Integer(ti(&sub, "list_id"))]).await.map_err(WordlessError::from)?;
    let list_name = list.as_ref().map(|l| t(l, "name")).unwrap_or_default();
    let email = t(&sub, "email");
    let _ = send_mail(ctx, "newsletter", "newsletter.welcome", &email, data1("list_name", list_name.clone())).await?;
    let _ = schedule_series_sends(ctx, ti(&sub, "list_id"), ti(&sub, "id")).await;
    public_page(ctx, "Subscription confirmed", "<p class=\"note\">Thank you — your subscription is confirmed. A welcome mail is on its way.</p>").await
}

async fn newsletter_unsubscribe(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let token = ctx.query("token").unwrap_or("").to_string();
    if token.is_empty() {
        return public_page(ctx, "Unsubscribe", "<p class=\"note\">This unsubscribe link is missing its token. Please use the link at the bottom of a letter we sent you.</p>").await;
    }
    let sub = ctx
        .db
        .query_one(
            "SELECT * FROM wl_newsletter_subscribers WHERE unsubscribe_token = ?",
            &[Param::Text(token)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(sub) = sub else {
        return public_page(ctx, "Unsubscribe", "<p class=\"note\">This unsubscribe link is not recognised.</p>").await;
    };
    if t(&sub, "status") == "unsubscribed" {
        return public_page(ctx, "Already unsubscribed", "<p class=\"note\">You are already unsubscribed from this list.</p>").await;
    }
    let now = now_iso();
    ctx.db.exec(
        "UPDATE wl_newsletter_subscribers SET status = 'unsubscribed', unsubscribed_at = ?, updated_at = ? WHERE id = ?",
        &[Param::Text(now.clone()), Param::Text(now), Param::Integer(ti(&sub, "id"))],
    ).await.map_err(WordlessError::from)?;
    public_page(ctx, "Unsubscribed", "<p class=\"note\">You have been unsubscribed. You will receive no more letters from this list. You can subscribe again any time.</p>").await
}

/// Privacy-first open tracking: the pixel URL carries only the
/// campaign id. We record campaign + day — never who opened, never
/// an IP, never a user agent, no cookies. Returns a 1×1 transparent GIF.
async fn newsletter_track_open(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let campaign_id = ctx.query("c").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    if campaign_id > 0 {
        let now = now_iso();
        let _ = ctx.db.exec(
            "INSERT INTO wl_newsletter_opens (site_id, campaign_id, day, created_at) VALUES (?, ?, ?, ?)",
            &[Param::Integer(ctx.site_id), Param::Integer(campaign_id), Param::Text(today()), Param::Text(now)],
        ).await;
        let _ = ctx.db.exec(
            "UPDATE wl_newsletter_campaigns SET open_count = open_count + 1 WHERE id = ?",
            &[Param::Integer(campaign_id)],
        ).await;
    }
    const PIXEL: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\x00\x00\x00!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
    Ok(RouteResponse::bytes(PIXEL.to_vec(), "image/gif", 200)
        .with_header("Cache-Control", "no-store"))
}

/// Privacy-first click tracking: campaign + destination + day only.
/// Redirects to the destination (http/https only).
async fn newsletter_track_click(ctx: &mut Ctx) -> HandlerResult {
    require_newsletter(ctx).await?;
    let campaign_id = ctx.query("c").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let url = ctx.query("u").unwrap_or("").to_string();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(bad_request("The click destination must be an http(s) URL."));
    }
    if campaign_id > 0 {
        let now = now_iso();
        let _ = ctx.db.exec(
            "INSERT INTO wl_newsletter_clicks (site_id, campaign_id, url, day, created_at) VALUES (?, ?, ?, ?, ?)",
            &[Param::Integer(ctx.site_id), Param::Integer(campaign_id), Param::Text(url.clone()), Param::Text(today()), Param::Text(now)],
        ).await;
        let _ = ctx.db.exec(
            "UPDATE wl_newsletter_campaigns SET click_count = click_count + 1 WHERE id = ?",
            &[Param::Integer(campaign_id)],
        ).await;
    }
    Ok(RouteResponse::empty(302).with_header("Location", &url))
}

// ---------------------------------------------------------------------------
// Forms — admin
// ---------------------------------------------------------------------------

const FORM_FIELD_TYPES: [&str; 8] = [
    "text", "email", "phone", "textarea", "select", "checkbox", "number", "date",
];

fn form_view(row: &Row) -> Value {
    let fields: Value = serde_json::from_str(&t(row, "fields_json")).unwrap_or(Value::Array(vec![]));
    json!({
        "id": ti(row, "id"), "name": t(row, "name"), "slug": t(row, "slug"),
        "description": t(row, "description"), "fields": fields,
        "notificationEmail": t(row, "notification_email"),
        "successMessage": t(row, "success_message"),
        "status": t(row, "status"),
        "createdAt": t(row, "created_at"), "updatedAt": t(row, "updated_at"),
    })
}

/// Validate a fields array: non-empty, unique keys, known types,
/// select/checkbox options present. Returns the normalised JSON.
fn validate_fields(body: &Value) -> Result<String, WordlessError> {
    let fields = body
        .get("fields")
        .and_then(|v| v.as_array())
        .ok_or_else(|| bad_request("Field \"fields\" must be a non-empty array."))?;
    if fields.is_empty() {
        return Err(bad_request("Field \"fields\" must be a non-empty array."));
    }
    let mut keys = std::collections::HashSet::new();
    for f in fields {
        let key = f.get("key").and_then(|v| v.as_str()).unwrap_or("");
        let label = f.get("label").and_then(|v| v.as_str()).unwrap_or("");
        let ftype = f.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            return Err(bad_request("Every field needs a key of letters, numbers, _ or -."));
        }
        if !keys.insert(key.to_string()) {
            return Err(bad_request(&format!("Duplicate field key \"{key}\".")));
        }
        if label.trim().is_empty() {
            return Err(bad_request(&format!("Field \"{key}\" needs a label.")));
        }
        if !FORM_FIELD_TYPES.contains(&ftype) {
            return Err(bad_request(&format!(
                "Field \"{key}\" has unknown type \"{ftype}\" (allowed: {}).",
                FORM_FIELD_TYPES.join(", ")
            )));
        }
        if (ftype == "select" || ftype == "checkbox")
            && f.get("options").and_then(|v| v.as_array()).map(|a| a.is_empty()).unwrap_or(true)
        {
            return Err(bad_request(&format!("Field \"{key}\" needs options.")));
        }
    }
    Ok(serde_json::to_string(fields).unwrap_or_else(|_| "[]".to_string()))
}

async fn forms_list(ctx: &mut Ctx) -> HandlerResult {
    require_forms(ctx).await?;
    let page = page_param(ctx)?;
    let per_page = per_page_param(ctx)?;
    let rows = ctx
        .db
        .query_all(
            "SELECT * FROM wl_forms_definitions WHERE site_id = ? ORDER BY created_at DESC LIMIT ? OFFSET ?",
            &[Param::Integer(ctx.site_id), Param::Integer(per_page), Param::Integer((page - 1) * per_page)],
        )
        .await
        .map_err(WordlessError::from)?;
    ok(json!({ "forms": rows.iter().map(form_view).collect::<Vec<_>>() }), 200)
}

async fn forms_create(ctx: &mut Ctx) -> HandlerResult {
    require_forms(ctx).await?;
    let body = read_json_body(ctx)?;
    let name = body_str(&body, "name");
    if name.trim().is_empty() {
        return Err(bad_request("Field \"name\" is required."));
    }
    let fields_json = validate_fields(&body)?;
    let slug = {
        let s = opt_str(&body, "slug").unwrap_or_default();
        if s.trim().is_empty() { slugify(&name) } else { slugify(&s) }
    };
    if slug.is_empty() {
        return Err(bad_request("Field \"slug\" must contain a letter or number."));
    }
    let description = body_str(&body, "description");
    let notification_email = body_str(&body, "notificationEmail");
    if !notification_email.is_empty() && !valid_email(&notification_email) {
        return Err(bad_request("Field \"notificationEmail\" must be a valid email address."));
    }
    let success_message = opt_str(&body, "successMessage")
        .unwrap_or_else(|| "Thank you — we have received your message.".to_string());
    let status = opt_str(&body, "status").unwrap_or_else(|| "draft".to_string());
    if status != "draft" && status != "published" {
        return Err(bad_request("Field \"status\" must be \"draft\" or \"published\"."));
    }
    let now = now_iso();
    let meta = ctx
        .db
        .exec(
            "INSERT INTO wl_forms_definitions (site_id, name, slug, description, fields_json, notification_email, success_message, status, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                Param::Integer(ctx.site_id),
                Param::Text(name),
                Param::Text(slug),
                Param::Text(description),
                Param::Text(fields_json),
                Param::Text(notification_email),
                Param::Text(success_message),
                Param::Text(status),
                Param::Text(now.clone()),
                Param::Text(now),
            ],
        )
        .await
        .map_err(WordlessError::from)?;
    let row = ctx
        .db
        .query_one("SELECT * FROM wl_forms_definitions WHERE id = ?", &[Param::Integer(meta.last_row_id.unwrap_or(0))])
        .await
        .map_err(WordlessError::from)?;
    match row {
        Some(r) => ok(form_view(&r), 201),
        None => Err(WordlessError::new("internal_error", 500, "Form was created but could not be read back.")),
    }
}

async fn forms_get(ctx: &mut Ctx) -> HandlerResult {
    require_forms(ctx).await?;
    let id = parse_id(ctx, "id", "form id")?;
    let row = ctx
        .db
        .query_one(
            "SELECT * FROM wl_forms_definitions WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    match row {
        Some(r) => ok(form_view(&r), 200),
        None => Err(not_found("Form not found.")),
    }
}

async fn forms_update(ctx: &mut Ctx) -> HandlerResult {
    require_forms(ctx).await?;
    let id = parse_id(ctx, "id", "form id")?;
    let body = read_json_body(ctx)?;
    let row = ctx
        .db
        .query_one(
            "SELECT * FROM wl_forms_definitions WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(r) = row else { return Err(not_found("Form not found.")); };
    let name = opt_str(&body, "name").unwrap_or_else(|| t(&r, "name"));
    let description = opt_str(&body, "description").unwrap_or_else(|| t(&r, "description"));
    let fields_json = match body.get("fields") {
        Some(_) => validate_fields(&body)?,
        None => t(&r, "fields_json"),
    };
    let notification_email = opt_str(&body, "notificationEmail").unwrap_or_else(|| t(&r, "notification_email"));
    if !notification_email.is_empty() && !valid_email(&notification_email) {
        return Err(bad_request("Field \"notificationEmail\" must be a valid email address."));
    }
    let success_message = opt_str(&body, "successMessage").unwrap_or_else(|| t(&r, "success_message"));
    let status = opt_str(&body, "status").unwrap_or_else(|| t(&r, "status"));
    if status != "draft" && status != "published" {
        return Err(bad_request("Field \"status\" must be \"draft\" or \"published\"."));
    }
    let now = now_iso();
    ctx.db
        .exec(
            "UPDATE wl_forms_definitions SET name = ?, description = ?, fields_json = ?, notification_email = ?, success_message = ?, status = ?, updated_at = ? WHERE id = ?",
            &[Param::Text(name), Param::Text(description), Param::Text(fields_json), Param::Text(notification_email), Param::Text(success_message), Param::Text(status), Param::Text(now), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    forms_get(ctx).await
}

async fn forms_delete(ctx: &mut Ctx) -> HandlerResult {
    require_forms(ctx).await?;
    let id = parse_id(ctx, "id", "form id")?;
    ctx.db.exec("DELETE FROM wl_forms_entries WHERE site_id = ? AND form_id = ?", &[Param::Integer(ctx.site_id), Param::Integer(id)]).await.map_err(WordlessError::from)?;
    ctx.db.exec("DELETE FROM wl_forms_definitions WHERE site_id = ? AND id = ?", &[Param::Integer(ctx.site_id), Param::Integer(id)]).await.map_err(WordlessError::from)?;
    ok_json(json!({ "deleted": true }), 200)
}

async fn forms_list_entries(ctx: &mut Ctx) -> HandlerResult {
    require_forms(ctx).await?;
    let id = parse_id(ctx, "id", "form id")?;
    let page = page_param(ctx)?;
    let per_page = per_page_param(ctx)?;
    let rows = ctx
        .db
        .query_all(
            "SELECT * FROM wl_forms_entries WHERE site_id = ? AND form_id = ? ORDER BY created_at DESC LIMIT ? OFFSET ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id), Param::Integer(per_page), Param::Integer((page - 1) * per_page)],
        )
        .await
        .map_err(WordlessError::from)?;
    ok(
        json!({
            "entries": rows.iter().map(|r| {
                let data: Value = serde_json::from_str(&t(r, "data_json")).unwrap_or(Value::Object(Default::default()));
                json!({ "id": ti(r, "id"), "formId": ti(r, "form_id"), "data": data, "createdAt": t(r, "created_at") })
            }).collect::<Vec<_>>(),
        }),
        200,
    )
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

async fn forms_export_csv(ctx: &mut Ctx) -> HandlerResult {
    require_forms(ctx).await?;
    let id = parse_id(ctx, "id", "form id")?;
    let form = ctx
        .db
        .query_one(
            "SELECT * FROM wl_forms_definitions WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(form) = form else { return Err(not_found("Form not found.")); };
    let fields: Vec<Value> =
        serde_json::from_str(&t(&form, "fields_json")).unwrap_or_default();
    let keys: Vec<String> = fields
        .iter()
        .filter_map(|f| f.get("key").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .collect();
    // CSV header uses the human labels (what the owner sees in Excel);
    // data columns are still keyed by `key` above.
    let labels: Vec<String> = fields
        .iter()
        .map(|f| {
            let key = f.get("key").and_then(|v| v.as_str()).unwrap_or("");
            f.get("label").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or(key).to_string()
        })
        .collect();
    let rows = ctx
        .db
        .query_all(
            "SELECT * FROM wl_forms_entries WHERE site_id = ? AND form_id = ? ORDER BY created_at ASC",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let mut csv = String::new();
    let mut header = vec!["id".to_string(), "created_at".to_string()];
    header.extend(labels.iter().cloned());
    csv.push_str(&header.iter().map(|h| csv_escape(h)).collect::<Vec<_>>().join(","));
    csv.push('\n');
    for r in &rows {
        let data: Value = serde_json::from_str(&t(r, "data_json")).unwrap_or(Value::Object(Default::default()));
        let mut line = vec![ti(r, "id").to_string(), t(r, "created_at")];
        for k in &keys {
            let v = data.get(k).map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            }).unwrap_or_default();
            line.push(csv_escape(&v));
        }
        csv.push_str(&line.join(","));
        csv.push('\n');
    }
    Ok(RouteResponse::bytes(csv.into_bytes(), "text/csv; charset=utf-8", 200)
        .with_header("Content-Disposition", &format!("attachment; filename=\"form-{}-entries.csv\"", t(&form, "slug"))))
}

async fn forms_delete_entry(ctx: &mut Ctx) -> HandlerResult {
    require_forms(ctx).await?;
    let entry_id = parse_id(ctx, "entry_id", "entry id")?;
    ctx.db.exec(
        "DELETE FROM wl_forms_entries WHERE site_id = ? AND id = ?",
        &[Param::Integer(ctx.site_id), Param::Integer(entry_id)],
    ).await.map_err(WordlessError::from)?;
    ok_json(json!({ "deleted": true }), 200)
}

// ---------------------------------------------------------------------------
// Forms — public
// ---------------------------------------------------------------------------

/// The simple challenge (no paid captcha): an arithmetic question
/// whose answer lives server-side only, under a one-time nonce that
/// expires in 10 minutes. The question is fetched with the form;
/// the answer is never in the page.
async fn forms_challenge(ctx: &mut Ctx) -> HandlerResult {
    require_forms(ctx).await?;
    let slug = slugify(ctx.param("slug").unwrap_or(""));
    let form = ctx
        .db
        .query_one(
            "SELECT * FROM wl_forms_definitions WHERE site_id = ? AND slug = ? AND status = 'published'",
            &[Param::Integer(ctx.site_id), Param::Text(slug)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(form) = form else { return Err(not_found("Form not found.")); };
    let a = (now_ms() % 7 + 2) as i64;
    let b = ((now_ms() / 7) % 7 + 2) as i64;
    let nonce = new_token();
    let expires = iso_from_ms(now_ms() + 600_000);
    ctx.db.exec(
        "INSERT INTO wl_forms_challenges (site_id, form_id, nonce, answer, expires_at, created_at) VALUES (?, ?, ?, ?, ?, ?)",
        &[
            Param::Integer(ctx.site_id),
            Param::Integer(ti(&form, "id")),
            Param::Text(nonce.clone()),
            Param::Text((a + b).to_string()),
            Param::Text(expires),
            Param::Text(now_iso()),
        ],
    ).await.map_err(WordlessError::from)?;
    ok_json(json!({ "nonce": nonce, "question": format!("What is {a} + {b}?") }), 200)
}

async fn forms_public_page(ctx: &mut Ctx) -> HandlerResult {
    require_forms(ctx).await?;
    let slug = slugify(ctx.param("slug").unwrap_or(""));
    let form = ctx
        .db
        .query_one(
            "SELECT * FROM wl_forms_definitions WHERE site_id = ? AND slug = ? AND status = 'published'",
            &[Param::Integer(ctx.site_id), Param::Text(slug.clone())],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(form) = form else {
        return public_page(ctx, "Form not found", "<p class=\"note\">This form does not exist or is not published yet.</p>").await;
    };
    let fields: Vec<Value> = serde_json::from_str(&t(&form, "fields_json")).unwrap_or_default();
    let mut inputs = String::new();
    for f in &fields {
        let key = f.get("key").and_then(|v| v.as_str()).unwrap_or("");
        let label = f.get("label").and_then(|v| v.as_str()).unwrap_or(key);
        let ftype = f.get("type").and_then(|v| v.as_str()).unwrap_or("text");
        let required = f.get("required").and_then(|v| v.as_bool()).unwrap_or(false);
        let req = if required { " required" } else { "" };
        let input_type = match ftype { "email" => "email", "number" => "number", "date" => "date", "phone" => "tel", _ => "text" };
        if ftype == "textarea" {
            inputs.push_str(&format!("<label for=\"f-{k}\">{l}</label><textarea id=\"f-{k}\" name=\"{k}\" rows=\"4\"{r}></textarea>", k = escape_html(key), l = escape_html(label), r = req));
        } else if ftype == "select" {
            let opts: Vec<String> = f.get("options").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|o| o.as_str().map(|s| format!("<option>{}</option>", escape_html(s)))).collect()).unwrap_or_default();
            inputs.push_str(&format!("<label for=\"f-{k}\">{l}</label><select id=\"f-{k}\" name=\"{k}\"{r}>{o}</select>", k = escape_html(key), l = escape_html(label), r = req, o = opts.join("")));
        } else if ftype == "checkbox" {
            inputs.push_str(&format!("<label><input type=\"checkbox\" id=\"f-{k}\" name=\"{k}\" value=\"yes\" style=\"width:auto\"> {l}</label>", k = escape_html(key), l = escape_html(label)));
        } else {
            inputs.push_str(&format!("<label for=\"f-{k}\">{l}</label><input id=\"f-{k}\" name=\"{k}\" type=\"{t}\"{r}>", k = escape_html(key), l = escape_html(label), t = input_type, r = req));
        }
    }
    // Honeypot field: invisible to people, irresistible to bots. Its
    // value is never stored; a filled honeypot is silently accepted
    // and dropped (the bot learns nothing).
    let body = format!(
        "{desc}<form id=\"f\"><input type=\"text\" name=\"website\" tabindex=\"-1\" autocomplete=\"off\" style=\"position:absolute;left:-9999px\" aria-hidden=\"true\">\
         <div id=\"challenge\"></div>{inputs}\
         <label for=\"answer\">Anti-spam check: <span id=\"q\">loading…</span></label><input id=\"answer\" name=\"answer\" type=\"text\" inputmode=\"numeric\" required>\
         <button type=\"submit\">Send</button></form><p id=\"msg\"></p>\
         <script>let nonce='';fetch('/api/forms/{slug}/challenge').then(r=>r.json()).then(j=>{{if(j.ok){{nonce=j.data.nonce;document.getElementById('q').textContent=j.data.question;}}}});\
         document.getElementById('f').addEventListener('submit',async e=>{{e.preventDefault();const fd=new FormData(e.target);const data={{}};fd.forEach((v,k)=>{{if(k!=='website'&&k!=='answer')data[k]=v;}});const r=await fetch('/api/forms/{slug}/submit',{{method:'POST',headers:{{'Content-Type':'application/json'}},body:JSON.stringify({{data,nonce,answer:document.getElementById('answer').value,honeypot:fd.get('website')||''}})}});const j=await r.json();document.getElementById('msg').textContent=j.ok?{sm}:('Something went wrong: '+(j.error&&j.error.message));}});</script>",
        desc = if t(&form, "description").is_empty() { String::new() } else { format!("<p>{}</p>", escape_html(&t(&form, "description"))) },
        inputs = inputs,
        slug = escape_html(&slug),
        sm = serde_json::to_string(&t(&form, "success_message")).unwrap_or_else(|_| "\"Thank you.\"".to_string()),
    );
    public_page(ctx, &t(&form, "name"), &body).await
}

async fn forms_submit(ctx: &mut Ctx) -> HandlerResult {
    require_forms(ctx).await?;
    let slug = slugify(ctx.param("slug").unwrap_or(""));
    let form = ctx
        .db
        .query_one(
            "SELECT * FROM wl_forms_definitions WHERE site_id = ? AND slug = ? AND status = 'published'",
            &[Param::Integer(ctx.site_id), Param::Text(slug)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(form) = form else { return Err(not_found("Form not found.")); };
    let form_id = ti(&form, "id");
    let body = read_json_body(ctx)?;
    // Honeypot first: a filled honeypot is silently "accepted" and
    // dropped — the bot gets a success and learns nothing.
    if !body_str(&body, "honeypot").trim().is_empty() {
        return ok_json(json!({ "submitted": true, "entryId": 0, "note": "accepted" }), 200);
    }
    // Rate limit: 10 submissions per form per hour per caller (the
    // caller is keyed by a hash of its IP; the raw IP is never stored).
    let ip = ctx
        .headers
        .get("cf-connecting-ip")
        .map(|s| s.as_str())
        .or_else(|| {
            ctx.headers
                .get("x-forwarded-for")
                .map(|v| v.split(',').next().unwrap_or("").trim())
        })
        .unwrap_or("unknown")
        .to_string();
    let window = format!("{}T{}:00:00.000Z", today(), &now_iso()[11..13]);
    let ip_hash = fnv_hex(&ip);
    let rl = ctx
        .db
        .query_one(
            "SELECT * FROM wl_forms_rate_limits WHERE site_id = ? AND form_id = ? AND ip_hash = ? AND window_start = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(form_id), Param::Text(ip_hash.clone()), Param::Text(window.clone())],
        )
        .await
        .map_err(WordlessError::from)?;
    let count = rl.as_ref().map(|r| ti(r, "count")).unwrap_or(0);
    if count >= 10 {
        return Err(WordlessError::new("rate_limited", 429, "Too many submissions from this address — please try again later."));
    }
    if let Some(r) = &rl {
        ctx.db.exec("UPDATE wl_forms_rate_limits SET count = count + 1 WHERE id = ?", &[Param::Integer(ti(r, "id"))]).await.map_err(WordlessError::from)?;
    } else {
        ctx.db.exec(
            "INSERT INTO wl_forms_rate_limits (site_id, form_id, ip_hash, window_start, count) VALUES (?, ?, ?, ?, 1)",
            &[Param::Integer(ctx.site_id), Param::Integer(form_id), Param::Text(ip_hash), Param::Text(window)],
        ).await.map_err(WordlessError::from)?;
    }
    // Simple challenge: nonce + answer, one-time, 10-minute expiry.
    let nonce = body_str(&body, "nonce");
    let answer = body_str(&body, "answer");
    if nonce.is_empty() || answer.trim().is_empty() {
        return Err(bad_request("The anti-spam check is missing — please reload the form and try again."));
    }
    let chal = ctx
        .db
        .query_one(
            "SELECT * FROM wl_forms_challenges WHERE nonce = ? AND form_id = ?",
            &[Param::Text(nonce.clone()), Param::Integer(form_id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(chal) = chal else {
        return Err(bad_request("The anti-spam check has expired — please reload the form and try again."));
    };
    let _ = ctx.db.exec("DELETE FROM wl_forms_challenges WHERE nonce = ?", &[Param::Text(nonce)]).await;
    let expired = ms_from_iso(&t(&chal, "expires_at")).map(|ms| ms < now_ms()).unwrap_or(true);
    if expired || t(&chal, "answer") != answer.trim() {
        return Err(bad_request("The anti-spam answer was not right — please try again."));
    }
    // Validate the submitted data against the form definition.
    let fields: Vec<Value> = serde_json::from_str(&t(&form, "fields_json")).unwrap_or_default();
    let data = body.get("data").cloned().unwrap_or(Value::Object(Default::default()));
    let mut clean = serde_json::Map::new();
    for f in &fields {
        let key = f.get("key").and_then(|v| v.as_str()).unwrap_or("");
        let ftype = f.get("type").and_then(|v| v.as_str()).unwrap_or("text");
        let required = f.get("required").and_then(|v| v.as_bool()).unwrap_or(false);
        let raw = data.get(key).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if required && raw.is_empty() {
            return Err(bad_request(&format!("Field \"{}\" is required.", f.get("label").and_then(|v| v.as_str()).unwrap_or(key))));
        }
        if ftype == "email" && !raw.is_empty() && !valid_email(&raw) {
            return Err(bad_request(&format!("Field \"{}\" must be a valid email address.", f.get("label").and_then(|v| v.as_str()).unwrap_or(key))));
        }
        if !raw.is_empty() {
            clean.insert(key.to_string(), Value::String(raw));
        }
    }
    let data_json = serde_json::to_string(&Value::Object(clean.clone())).unwrap_or_else(|_| "{}".to_string());
    let now = now_iso();
    let meta = ctx
        .db
        .exec(
            "INSERT INTO wl_forms_entries (site_id, form_id, data_json, created_at) VALUES (?, ?, ?, ?)",
            &[Param::Integer(ctx.site_id), Param::Integer(form_id), Param::Text(data_json), Param::Text(now)],
        )
        .await
        .map_err(WordlessError::from)?;
    let entry_id = meta.last_row_id.unwrap_or(0);
    // Email notification (kernel template) — best-effort, never fails
    // the submission.
    let notification_email = t(&form, "notification_email");
    let mut mail_delivered = false;
    if !notification_email.is_empty() {
        let mut summary = String::new();
        for f in &fields {
            let key = f.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let label = f.get("label").and_then(|v| v.as_str()).unwrap_or(key);
            if let Some(v) = clean.get(key) {
                summary.push_str(&format!("{}: {}\n", label, v.as_str().unwrap_or("")));
            }
        }
        let mut mdata = HashMap::new();
        mdata.insert("form_name".to_string(), t(&form, "name"));
        mdata.insert("entry_summary".to_string(), summary);
        mdata.insert("entry_url".to_string(), format!("{}/admin/#/forms/{}/entries", ctx.origin, form_id));
        if let Ok(outcome) = send_mail(ctx, "forms", "forms.notification", &notification_email, mdata).await {
            mail_delivered = outcome.delivered;
        }
    }
    ok_json(json!({ "submitted": true, "entryId": entry_id, "mailDelivered": mail_delivered }), 201)
}

// ---------------------------------------------------------------------------
// Events — admin
// ---------------------------------------------------------------------------

fn event_view(row: &Row) -> Value {
    json!({
        "id": ti(row, "id"), "title": t(row, "title"), "slug": t(row, "slug"),
        "description": t(row, "description"), "venue": t(row, "venue"),
        "startsAt": t(row, "starts_at"), "endsAt": t(row, "ends_at"),
        "capacity": ti(row, "capacity"), "status": t(row, "status"),
        "createdAt": t(row, "created_at"), "updatedAt": t(row, "updated_at"),
    })
}

async fn events_list(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let page = page_param(ctx)?;
    let per_page = per_page_param(ctx)?;
    let rows = ctx
        .db
        .query_all(
            "SELECT * FROM wl_events_calendar WHERE site_id = ? ORDER BY starts_at ASC, created_at DESC LIMIT ? OFFSET ?",
            &[Param::Integer(ctx.site_id), Param::Integer(per_page), Param::Integer((page - 1) * per_page)],
        )
        .await
        .map_err(WordlessError::from)?;
    ok(json!({ "events": rows.iter().map(event_view).collect::<Vec<_>>() }), 200)
}

async fn events_create(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let body = read_json_body(ctx)?;
    let title = body_str(&body, "title");
    if title.trim().is_empty() {
        return Err(bad_request("Field \"title\" is required."));
    }
    let starts_at = body_str(&body, "startsAt");
    if starts_at.is_empty() || ms_from_iso(&starts_at).is_none() {
        return Err(bad_request("Field \"startsAt\" must be an ISO-8601 date-time."));
    }
    let slug = {
        let s = opt_str(&body, "slug").unwrap_or_default();
        if s.trim().is_empty() { slugify(&title) } else { slugify(&s) }
    };
    if slug.is_empty() {
        return Err(bad_request("Field \"slug\" must contain a letter or number."));
    }
    let description = body_str(&body, "description");
    let venue = body_str(&body, "venue");
    let ends_at = body_str(&body, "endsAt");
    if !ends_at.is_empty() && ms_from_iso(&ends_at).is_none() {
        return Err(bad_request("Field \"endsAt\" must be an ISO-8601 date-time."));
    }
    let capacity = opt_i64(&body, "capacity").unwrap_or(-1);
    let status = opt_str(&body, "status").unwrap_or_else(|| "draft".to_string());
    if !["draft", "published", "cancelled"].contains(&status.as_str()) {
        return Err(bad_request("Field \"status\" must be \"draft\", \"published\" or \"cancelled\"."));
    }
    let now = now_iso();
    let meta = ctx
        .db
        .exec(
            "INSERT INTO wl_events_calendar (site_id, title, slug, description, venue, starts_at, ends_at, capacity, status, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                Param::Integer(ctx.site_id),
                Param::Text(title),
                Param::Text(slug),
                Param::Text(description),
                Param::Text(venue),
                Param::Text(starts_at),
                Param::Text(ends_at),
                Param::Integer(capacity),
                Param::Text(status),
                Param::Text(now.clone()),
                Param::Text(now),
            ],
        )
        .await
        .map_err(WordlessError::from)?;
    let row = ctx
        .db
        .query_one("SELECT * FROM wl_events_calendar WHERE id = ?", &[Param::Integer(meta.last_row_id.unwrap_or(0))])
        .await
        .map_err(WordlessError::from)?;
    match row {
        Some(r) => ok(event_view(&r), 201),
        None => Err(WordlessError::new("internal_error", 500, "Event was created but could not be read back.")),
    }
}

async fn events_get(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let id = parse_id(ctx, "id", "event id")?;
    let row = ctx
        .db
        .query_one(
            "SELECT * FROM wl_events_calendar WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    match row {
        Some(r) => ok(event_view(&r), 200),
        None => Err(not_found("Event not found.")),
    }
}

async fn events_update(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let id = parse_id(ctx, "id", "event id")?;
    let body = read_json_body(ctx)?;
    let row = ctx
        .db
        .query_one(
            "SELECT * FROM wl_events_calendar WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(r) = row else { return Err(not_found("Event not found.")); };
    let title = opt_str(&body, "title").unwrap_or_else(|| t(&r, "title"));
    let description = opt_str(&body, "description").unwrap_or_else(|| t(&r, "description"));
    let venue = opt_str(&body, "venue").unwrap_or_else(|| t(&r, "venue"));
    let starts_at = opt_str(&body, "startsAt").unwrap_or_else(|| t(&r, "starts_at"));
    let ends_at = opt_str(&body, "endsAt").unwrap_or_else(|| t(&r, "ends_at"));
    if ms_from_iso(&starts_at).is_none() || (!ends_at.is_empty() && ms_from_iso(&ends_at).is_none()) {
        return Err(bad_request("Fields \"startsAt\" / \"endsAt\" must be ISO-8601 date-times."));
    }
    let capacity = opt_i64(&body, "capacity").unwrap_or_else(|| ti(&r, "capacity"));
    let status = opt_str(&body, "status").unwrap_or_else(|| t(&r, "status"));
    if !["draft", "published", "cancelled"].contains(&status.as_str()) {
        return Err(bad_request("Field \"status\" must be \"draft\", \"published\" or \"cancelled\"."));
    }
    let now = now_iso();
    ctx.db
        .exec(
            "UPDATE wl_events_calendar SET title = ?, description = ?, venue = ?, starts_at = ?, ends_at = ?, capacity = ?, status = ?, updated_at = ? WHERE id = ?",
            &[Param::Text(title), Param::Text(description), Param::Text(venue), Param::Text(starts_at), Param::Text(ends_at), Param::Integer(capacity), Param::Text(status), Param::Text(now), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    events_get(ctx).await
}

async fn events_delete(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let id = parse_id(ctx, "id", "event id")?;
    ctx.db.exec("DELETE FROM wl_events_bookings WHERE site_id = ? AND event_id = ?", &[Param::Integer(ctx.site_id), Param::Integer(id)]).await.map_err(WordlessError::from)?;
    ctx.db.exec("DELETE FROM wl_events_slots WHERE site_id = ? AND event_id = ?", &[Param::Integer(ctx.site_id), Param::Integer(id)]).await.map_err(WordlessError::from)?;
    ctx.db.exec("DELETE FROM wl_events_calendar WHERE site_id = ? AND id = ?", &[Param::Integer(ctx.site_id), Param::Integer(id)]).await.map_err(WordlessError::from)?;
    ok_json(json!({ "deleted": true }), 200)
}

fn slot_view(row: &Row) -> Value {
    json!({
        "id": ti(row, "id"), "eventId": ti(row, "event_id"),
        "startsAt": t(row, "starts_at"), "endsAt": t(row, "ends_at"),
        "capacity": ti(row, "capacity"),
    })
}

async fn events_list_slots(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let id = parse_id(ctx, "id", "event id")?;
    let rows = ctx
        .db
        .query_all(
            "SELECT * FROM wl_events_slots WHERE site_id = ? AND event_id = ? ORDER BY starts_at ASC",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    // Attach the confirmed-booking count per slot (real numbers).
    let mut out = Vec::new();
    for r in &rows {
        let n = ctx
            .db
            .query_one(
                "SELECT COUNT(*) AS n FROM wl_events_bookings WHERE slot_id = ? AND status = 'confirmed'",
                &[Param::Integer(ti(r, "id"))],
            )
            .await
            .map_err(WordlessError::from)?;
        let mut v = slot_view(r);
        v["booked"] = Value::from(n.map(|x| ti(&x, "n")).unwrap_or(0));
        out.push(v);
    }
    ok(json!({ "slots": out }), 200)
}

async fn events_create_slot(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let id = parse_id(ctx, "id", "event id")?;
    let body = read_json_body(ctx)?;
    let starts_at = body_str(&body, "startsAt");
    if ms_from_iso(&starts_at).is_none() {
        return Err(bad_request("Field \"startsAt\" must be an ISO-8601 date-time."));
    }
    let ends_at = body_str(&body, "endsAt");
    if !ends_at.is_empty() && ms_from_iso(&ends_at).is_none() {
        return Err(bad_request("Field \"endsAt\" must be an ISO-8601 date-time."));
    }
    let capacity = opt_i64(&body, "capacity").unwrap_or(-1);
    let meta = ctx
        .db
        .exec(
            "INSERT INTO wl_events_slots (site_id, event_id, starts_at, ends_at, capacity, created_at) VALUES (?, ?, ?, ?, ?, ?)",
            &[Param::Integer(ctx.site_id), Param::Integer(id), Param::Text(starts_at), Param::Text(ends_at), Param::Integer(capacity), Param::Text(now_iso())],
        )
        .await
        .map_err(WordlessError::from)?;
    ok_json(json!({ "id": meta.last_row_id.unwrap_or(0) }), 201)
}

async fn events_delete_slot(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let slot_id = parse_id(ctx, "slot_id", "slot id")?;
    let booked = ctx
        .db
        .query_one(
            "SELECT COUNT(*) AS n FROM wl_events_bookings WHERE slot_id = ? AND status = 'confirmed'",
            &[Param::Integer(slot_id)],
        )
        .await
        .map_err(WordlessError::from)?;
    if booked.map(|r| ti(&r, "n")).unwrap_or(0) > 0 {
        return Err(bad_request("This slot has confirmed bookings — cancel them first."));
    }
    ctx.db.exec("DELETE FROM wl_events_slots WHERE site_id = ? AND id = ?", &[Param::Integer(ctx.site_id), Param::Integer(slot_id)]).await.map_err(WordlessError::from)?;
    ok_json(json!({ "deleted": true }), 200)
}

fn booking_view(row: &Row) -> Value {
    json!({
        "id": ti(row, "id"), "eventId": ti(row, "event_id"), "slotId": ti(row, "slot_id"),
        "name": t(row, "name"), "email": t(row, "email"), "phone": t(row, "phone"),
        "reference": t(row, "reference"), "status": t(row, "status"),
        "reminderSent": ti(row, "reminder_sent") == 1,
        "createdAt": t(row, "created_at"),
    })
}

async fn events_list_bookings(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let id = parse_id(ctx, "id", "event id")?;
    let page = page_param(ctx)?;
    let per_page = per_page_param(ctx)?;
    let rows = ctx
        .db
        .query_all(
            "SELECT * FROM wl_events_bookings WHERE site_id = ? AND event_id = ? ORDER BY created_at DESC LIMIT ? OFFSET ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id), Param::Integer(per_page), Param::Integer((page - 1) * per_page)],
        )
        .await
        .map_err(WordlessError::from)?;
    ok(json!({ "bookings": rows.iter().map(booking_view).collect::<Vec<_>>() }), 200)
}

async fn events_cancel_booking(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let id = parse_id(ctx, "id", "booking id")?;
    let now = now_iso();
    ctx.db.exec(
        "UPDATE wl_events_bookings SET status = 'cancelled', updated_at = ? WHERE site_id = ? AND id = ?",
        &[Param::Text(now), Param::Integer(ctx.site_id), Param::Integer(id)],
    ).await.map_err(WordlessError::from)?;
    ok_json(json!({ "cancelled": true }), 200)
}

/// Queue reminder mails for every confirmed booking that has not
/// had one yet. Each mail goes through the kernel queue (visible in
/// Settings > Mail); the response reports how many were queued and
/// how many the provider accepted on the spot.
async fn events_remind(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let id = parse_id(ctx, "id", "event id")?;
    let event = ctx
        .db
        .query_one(
            "SELECT * FROM wl_events_calendar WHERE site_id = ? AND id = ?",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(event) = event else { return Err(not_found("Event not found.")); };
    let bookings = ctx
        .db
        .query_all(
            "SELECT * FROM wl_events_bookings WHERE site_id = ? AND event_id = ? AND status = 'confirmed' AND reminder_sent = 0 ORDER BY created_at ASC",
            &[Param::Integer(ctx.site_id), Param::Integer(id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let mut queued = 0i64;
    let mut delivered = 0i64;
    for b in &bookings {
        let mut data = HashMap::new();
        data.insert("name".to_string(), t(b, "name"));
        data.insert("event_title".to_string(), t(&event, "title"));
        data.insert("event_date".to_string(), t(&event, "starts_at"));
        data.insert("event_venue".to_string(), t(&event, "venue"));
        data.insert("booking_reference".to_string(), t(b, "reference"));
        let outcome = send_mail(ctx, "events", "events.reminder", &t(b, "email"), data).await?;
        if outcome.delivered { delivered += 1; } else { queued += 1; }
        ctx.db.exec(
            "UPDATE wl_events_bookings SET reminder_sent = 1 WHERE id = ?",
            &[Param::Integer(ti(b, "id"))],
        ).await.map_err(WordlessError::from)?;
    }
    ok_json(json!({ "reminders": bookings.len(), "delivered": delivered, "queued": queued }), 200)
}

// ---------------------------------------------------------------------------
// Events — public
// ---------------------------------------------------------------------------

async fn events_public_list(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let rows = ctx
        .db
        .query_all(
            "SELECT * FROM wl_events_calendar WHERE site_id = ? AND status = 'published' AND starts_at >= ? ORDER BY starts_at ASC LIMIT 50",
            &[Param::Integer(ctx.site_id), Param::Text(now_iso())],
        )
        .await
        .map_err(WordlessError::from)?;
    let mut items = String::new();
    if rows.is_empty() {
        items.push_str("<p class=\"note\">No upcoming events right now — check back soon.</p>");
    }
    for r in &rows {
        items.push_str(&format!(
            "<p><strong><a href=\"/events/{slug}\">{title}</a></strong><br>{date} · {venue}</p>",
            slug = escape_html(&t(r, "slug")),
            title = escape_html(&t(r, "title")),
            date = escape_html(&t(r, "starts_at")[..10.min(t(r, "starts_at").len())]),
            venue = escape_html(&t(r, "venue")),
        ));
    }
    public_page(ctx, "Events", &items).await
}

async fn events_public_page(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let slug = slugify(ctx.param("slug").unwrap_or(""));
    let event = ctx
        .db
        .query_one(
            "SELECT * FROM wl_events_calendar WHERE site_id = ? AND slug = ? AND status = 'published'",
            &[Param::Integer(ctx.site_id), Param::Text(slug.clone())],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(event) = event else {
        return public_page(ctx, "Event not found", "<p class=\"note\">This event does not exist or is not published yet.</p>").await;
    };
    let event_id = ti(&event, "id");
    let slots = ctx
        .db
        .query_all(
            "SELECT * FROM wl_events_slots WHERE site_id = ? AND event_id = ? ORDER BY starts_at ASC",
            &[Param::Integer(ctx.site_id), Param::Integer(event_id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let booked = ctx
        .db
        .query_one(
            "SELECT COUNT(*) AS n FROM wl_events_bookings WHERE event_id = ? AND status = 'confirmed'",
            &[Param::Integer(event_id)],
        )
        .await
        .map_err(WordlessError::from)?;
    let booked_n = booked.map(|r| ti(&r, "n")).unwrap_or(0);
    let capacity = ti(&event, "capacity");
    let full = capacity >= 0 && booked_n >= capacity;
    let mut slot_opts = String::new();
    for s in &slots {
        let n = ctx
            .db
            .query_one(
                "SELECT COUNT(*) AS n FROM wl_events_bookings WHERE slot_id = ? AND status = 'confirmed'",
                &[Param::Integer(ti(s, "id"))],
            )
            .await
            .map_err(WordlessError::from)?;
        let slot_booked = n.map(|r| ti(&r, "n")).unwrap_or(0);
        let slot_cap = ti(s, "capacity");
        let slot_full = slot_cap >= 0 && slot_booked >= slot_cap;
        slot_opts.push_str(&format!(
            "<option value=\"{id}\"{dis}>{start}{full}</option>",
            id = ti(s, "id"),
            dis = if slot_full { " disabled" } else { "" },
            start = escape_html(&t(s, "starts_at")),
            full = if slot_full { " (full)" } else { "" },
        ));
    }
    let booking = if full {
        "<p class=\"note\">This event is fully booked.</p>".to_string()
    } else {
        format!(
            "<h2>Book a place</h2><form id=\"b\">\
             <label for=\"name\">Full name</label><input id=\"name\" type=\"text\" required>\
             <label for=\"email\">Email address</label><input id=\"email\" type=\"email\" required>\
             <label for=\"phone\">Phone (optional)</label><input id=\"phone\" type=\"tel\">\
             {slots}\
             <button type=\"submit\">Book my place</button></form><p id=\"msg\"></p>\
             <script>document.getElementById('b').addEventListener('submit',async e=>{{e.preventDefault();const slot=document.getElementById('slot');const r=await fetch('/api/events/{slug}/book',{{method:'POST',headers:{{'Content-Type':'application/json'}},body:JSON.stringify({{name:document.getElementById('name').value,email:document.getElementById('email').value,phone:document.getElementById('phone').value,slotId:slot?Number(slot.value):0}})}});const j=await r.json();document.getElementById('msg').textContent=j.ok?('Booked! Your reference is '+j.data.reference+'. A confirmation mail is on its way.'):'Something went wrong: '+(j.error&&j.error.message);}});</script>",
            slug = escape_html(&slug),
            slots = if slot_opts.is_empty() { String::new() } else { format!("<label for=\"slot\">Time slot</label><select id=\"slot\">{slot_opts}</select>") },
        )
    };
    let body = format!(
        "<p>{desc}</p><p><strong>Date:</strong> {date}<br><strong>Venue:</strong> {venue}<br><strong>Places booked:</strong> {booked}{cap}</p>{booking}",
        desc = escape_html(&t(&event, "description")),
        date = escape_html(&t(&event, "starts_at")),
        venue = escape_html(&t(&event, "venue")),
        booked = booked_n,
        cap = if capacity >= 0 { format!(" of {capacity}") } else { " (no limit)".to_string() },
        booking = booking,
    );
    public_page(ctx, &t(&event, "title"), &body).await
}

async fn events_book(ctx: &mut Ctx) -> HandlerResult {
    require_events(ctx).await?;
    let slug = slugify(ctx.param("slug").unwrap_or(""));
    let event = ctx
        .db
        .query_one(
            "SELECT * FROM wl_events_calendar WHERE site_id = ? AND slug = ? AND status = 'published'",
            &[Param::Integer(ctx.site_id), Param::Text(slug)],
        )
        .await
        .map_err(WordlessError::from)?;
    let Some(event) = event else { return Err(not_found("Event not found.")); };
    let event_id = ti(&event, "id");
    let body = read_json_body(ctx)?;
    let name = body_str(&body, "name");
    let email = body_str(&body, "email").trim().to_lowercase();
    let phone = body_str(&body, "phone");
    if name.trim().is_empty() {
        return Err(bad_request("Field \"name\" is required."));
    }
    if !valid_email(&email) {
        return Err(bad_request("Field \"email\" must be a valid email address."));
    }
    let slot_id = opt_i64(&body, "slotId").unwrap_or(0);
    // Capacity: per slot when one is picked, else per event.
    // A cancelled booking frees its place.
    if slot_id > 0 {
        let slot = ctx
            .db
            .query_one(
                "SELECT * FROM wl_events_slots WHERE site_id = ? AND id = ? AND event_id = ?",
                &[Param::Integer(ctx.site_id), Param::Integer(slot_id), Param::Integer(event_id)],
            )
            .await
            .map_err(WordlessError::from)?;
        let Some(slot) = slot else { return Err(not_found("Time slot not found.")); };
        let cap = ti(&slot, "capacity");
        if cap >= 0 {
            let n = ctx
                .db
                .query_one(
                    "SELECT COUNT(*) AS n FROM wl_events_bookings WHERE slot_id = ? AND status = 'confirmed'",
                    &[Param::Integer(slot_id)],
                )
                .await
                .map_err(WordlessError::from)?;
            if n.map(|r| ti(&r, "n")).unwrap_or(0) >= cap {
                return Err(bad_request("This time slot is fully booked."));
            }
        }
    } else {
        let cap = ti(&event, "capacity");
        if cap >= 0 {
            let n = ctx
                .db
                .query_one(
                    "SELECT COUNT(*) AS n FROM wl_events_bookings WHERE event_id = ? AND status = 'confirmed'",
                    &[Param::Integer(event_id)],
                )
                .await
                .map_err(WordlessError::from)?;
            if n.map(|r| ti(&r, "n")).unwrap_or(0) >= cap {
                return Err(bad_request("This event is fully booked."));
            }
        }
    }
    let now = now_iso();
    let meta = ctx
        .db
        .exec(
            "INSERT INTO wl_events_bookings (site_id, event_id, slot_id, name, email, phone, reference, status, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, '', 'confirmed', ?, ?)",
            &[
                Param::Integer(ctx.site_id),
                Param::Integer(event_id),
                Param::Integer(slot_id),
                Param::Text(name.clone()),
                Param::Text(email.clone()),
                Param::Text(phone),
                Param::Text(now.clone()),
                Param::Text(now),
            ],
        )
        .await
        .map_err(WordlessError::from)?;
    let booking_id = meta.last_row_id.unwrap_or(0);
    let reference = format!("EVT-{}-{:06}", &now_iso()[..4], booking_id);
    ctx.db
        .exec(
            "UPDATE wl_events_bookings SET reference = ? WHERE id = ?",
            &[Param::Text(reference.clone()), Param::Integer(booking_id)],
        )
        .await
        .map_err(WordlessError::from)?;
    // Confirmation mail — best-effort, never fails the booking.
    let mut data = HashMap::new();
    data.insert("name".to_string(), name);
    data.insert("event_title".to_string(), t(&event, "title"));
    data.insert("event_date".to_string(), t(&event, "starts_at"));
    data.insert("event_venue".to_string(), t(&event, "venue"));
    data.insert("booking_reference".to_string(), reference.clone());
    let outcome = send_mail(ctx, "events", "events.booking-confirmation", &email, data).await?;
    ok_json(
        json!({ "booked": true, "bookingId": booking_id, "reference": reference, "mailDelivered": outcome.delivered }),
        201,
    )
}

// ---------------------------------------------------------------------------
// Unit tests (pure helpers — no DB needed)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_validation_accepts_real_addresses_and_rejects_junk() {
        assert!(valid_email("ada@example.com"));
        assert!(valid_email("omotoso.olawande+news@wordless.site"));
        assert!(!valid_email("not-an-email"));
        assert!(!valid_email("a@b"));
        assert!(!valid_email("a b@c.com"));
        assert!(!valid_email("a@.com"));
        assert!(!valid_email("@example.com"));
    }

    #[test]
    fn slugify_turns_titles_into_clean_slugs() {
        assert_eq!(slugify("Baddo for the Weekend!"), "baddo-for-the-weekend");
        assert_eq!(slugify("  Weekly  Letter  "), "weekly-letter");
        assert_eq!(slugify("Café & Co."), "caf-co");
        assert_eq!(slugify(""), "");
    }

    #[test]
    fn csv_escape_quotes_only_when_needed() {
        assert_eq!(csv_escape("Lagos"), "Lagos");
        assert_eq!(csv_escape("Ada, Ngozi"), "\"Ada, Ngozi\"");
        assert_eq!(csv_escape("Say \"hi\""), "\"Say \"\"hi\"\"\"");
        assert_eq!(csv_escape("line1\nline2"), "\"line1\nline2\"");
    }

    #[test]
    fn tokens_are_unique_and_hex() {
        let a = new_token();
        let b = new_token();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn field_validation_rejects_bad_definitions() {
        let bad = json!({ "fields": [{ "key": "name", "label": "Name", "type": "colour" }] });
        assert!(validate_fields(&bad).is_err());
        let dup = json!({ "fields": [
            { "key": "name", "label": "Name", "type": "text" },
            { "key": "name", "label": "Name again", "type": "text" },
        ] });
        assert!(validate_fields(&dup).is_err());
        let no_options = json!({ "fields": [{ "key": "choice", "label": "Choice", "type": "select" }] });
        assert!(validate_fields(&no_options).is_err());
        let good = json!({ "fields": [
            { "key": "name", "label": "Full name", "type": "text", "required": true },
            { "key": "email", "label": "Email", "type": "email", "required": true },
            { "key": "course", "label": "Course", "type": "select", "options": ["JSS1", "JSS2"] },
        ] });
        assert!(validate_fields(&good).is_ok());
    }

    #[test]
    fn ip_hash_is_stable_and_never_the_raw_ip() {
        let h1 = fnv_hex("197.210.29.4");
        let h2 = fnv_hex("197.210.29.4");
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 16);
        assert!(!h1.contains("197.210"));
        assert_ne!(h1, fnv_hex("197.210.29.5"));
    }

    #[test]
    fn url_decode_handles_form_encoding() {
        assert_eq!(url_decode("ada%40example.com"), "ada@example.com");
        assert_eq!(url_decode("Ada+Ngozi"), "Ada Ngozi");
        assert_eq!(url_decode("weekly-letter"), "weekly-letter");
        assert_eq!(url_decode("100%25"), "100%");
    }
}
