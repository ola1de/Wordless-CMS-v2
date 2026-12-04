//! The kernel mail service: send, queue, retry, caps, status.
//!
//! The one rule everything here obeys: **a failed send never fails
//! the action that triggered it.** `send_templated` and `send_raw`
//! return an outcome, never an error, for mail problems — the mail
//! is queued with its exact error and the caller carries on. Only a
//! database failure propagates as `Err`.
//!
//! Flow for one mail:
//!
//! 1. Render the template (missing variable → queued with the error,
//!    never sent half-rendered).
//! 2. Check the caps (daily cap, then per-plugin cap) — a cap hit
//!    queues the mail with the exact reason, it does not drop it.
//! 3. Enqueue in `wl_mail_queue` and attempt an immediate send.
//! 4. On success: queue `sent`, log `sent`. On failure: queue stays
//!    `queued` with `attempts + 1`, `next_retry_at` per the backoff
//!    schedule, `last_error` the exact reason; log `failed`.
//! 5. Mock (Test Mode) is terminal: queue `logged`, log `logged`,
//!    never presented as sent.
//!
//! Retries ride the existing 5-minute scheduled-post sweep (no new
//! cron trigger — the account is at 5/5) and the dashboard's
//! on-demand retry. Backoff: 5, 15, 60, 240, 1440 minutes; after 5
//! attempts the mail is `failed` and stays visible in Mail.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;
use wordless_db::{
    exec_run,
    options::get_option,
    query_all, query_one,
    row::row_int,
    Db, Param, Row,
};
use wordless_kernel::{http::HttpClient, time::now_iso, WordlessError};

use crate::{
    dns::dns_guidance,
    providers::{build_body, classify_error, send_url, ProviderKind},
    secrets::MailSecrets,
    settings::{load_mail_settings, MailSettings},
    templates::{find_template, render_template},
};

/// Backoff in minutes after each failed attempt (attempt 1 → 5 min,
/// …, attempt 5 → 1440 min). After 5 attempts the mail is `failed`.
pub const BACKOFF_MINUTES: [i64; 5] = [5, 15, 60, 240, 1440];

/// Toggles (docs/v3/06-toggles-contract.md §7): the reason a mail is
/// queued instead of sent while the Mail switch is off. The mail is
/// never dropped; switching Mail back on lets the next retry sweep
/// deliver it.
pub const MAIL_OFF_REASON: &str =
    "Mail is switched off in Settings > Toggles — this mail is queued and will send when Mail is switched back on.";
/// Maximum attempts before a queued mail is marked `failed`.
pub const MAX_ATTEMPTS: i64 = 5;
/// Maximum mails `process_due` attempts in one run (free-tier
/// friendly: one sweep must stay small).
pub const RETRY_BATCH: i64 = 50;

/// What the caller asked to send.
#[derive(Debug, Clone)]
pub struct SendRequest {
    /// Multisite site id (1 = main site).
    pub site_id: i64,
    /// Plugin slug (`core`, `edu`, `market`, `socio`, …).
    pub plugin_slug: String,
    /// Template id, e.g. `edu.admission-letter`.
    pub template_id: String,
    /// Recipient address.
    pub to: String,
    /// Template variables.
    pub data: HashMap<String, String>,
    /// Site display name (branding).
    pub site_name: String,
    /// Site URL (branding).
    pub site_url: String,
}

/// Outcome of a send attempt. `queued == true` means the mail is in
/// `wl_mail_queue` and visible in the dashboard — it is never lost.
/// `delivered == true` only when the provider accepted it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendOutcome {
    pub delivered: bool,
    pub queued: bool,
    pub queue_id: Option<i64>,
    pub provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Outcome of one queue row after `process_due` / `retry_queued`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueOutcome {
    pub attempted: i64,
    pub sent: i64,
    pub failed: i64,
    pub still_queued: i64,
}

/// Live status for the Settings > Mail screen. `status` is one of
/// `connected` (a send actually succeeded with this provider),
/// `ready` (configured + secret present, no successful send yet —
/// press Test), `test_mode` (mock: log only), `failed` (configured
/// but something is wrong — `reason` names it), `not_configured`
/// (nothing set up yet). Never a silent "pending".
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailStatus {
    pub provider: String,
    pub status: String,
    pub reason: String,
    pub from_email: String,
    pub from_domain: String,
    pub dns_verified: bool,
    pub secret_set: bool,
    pub secret_name: String,
    pub daily_cap: i64,
    pub sent_today: i64,
    pub queued: i64,
    pub failed: i64,
    pub last_sent_at: Option<String>,
}

// ---------------------------------------------------------------- time

/// Add `minutes` to an ISO-8601 UTC timestamp (`…T…:…:…Z`). Small
/// civil-date arithmetic — no date crate is pulled in for this.
fn add_minutes_iso(now: &str, minutes: i64) -> String {
    let parse = |s: &str| -> i64 { s.parse().unwrap_or(0) };
    if now.len() < 19 {
        return now.to_string();
    }
    let (year, month, day) = (parse(&now[0..4]), parse(&now[5..7]), parse(&now[8..10]));
    let (hour, min, sec) = (parse(&now[11..13]), parse(&now[14..16]), parse(&now[17..19]));
    let days_from_civil = |y: i64, m: i64, d: i64| -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    };
    let civil_from_days = |z: i64| -> (i64, i64, i64) {
        let z = z + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        (if m <= 2 { y + 1 } else { y }, m, d)
    };
    let total_minutes = days_from_civil(year, month, day) * 1440 + hour * 60 + min + minutes;
    let days = total_minutes.div_euclid(1440);
    let mins = total_minutes.rem_euclid(1440);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", mins / 60, mins % 60, sec)
}

// ---------------------------------------------------------------- helpers

/// Site branding for template rendering: (display name, site URL),
/// from the `blogname` / `siteurl` options.
pub async fn site_branding(db: &dyn Db) -> (String, String) {
    let name: String = get_option(db, "blogname", "Wordless".to_string())
        .await
        .unwrap_or_else(|_| "Wordless".to_string());
    let url: String = get_option(db, "siteurl", String::new())
        .await
        .unwrap_or_default();
    (name, url)
}

/// The sender address: the configured `from_email`, else
/// `noreply@<site host>`, else `noreply@localhost`.
pub async fn mail_from(db: &dyn Db, settings: &MailSettings) -> String {
    let from = settings.from_email.trim();
    if !from.is_empty() {
        return from.to_string();
    }
    let (_, url) = site_branding(db).await;
    let host = url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    if host.is_empty() {
        "noreply@localhost".to_string()
    } else {
        format!("noreply@{host}")
    }
}

/// Full `"Name <address>"` sender string for provider payloads.
fn from_header(settings: &MailSettings, from: &str) -> String {
    let name = settings.from_name.trim();
    if name.is_empty() {
        from.to_string()
    } else {
        format!("{name} <{from}>")
    }
}

/// Which secret env var the configured provider needs, for the exact
/// "not set" error and the dashboard's secret status.
fn required_secret(settings: &MailSettings) -> (&'static str, bool) {
    match ProviderKind::from_settings(settings) {
        ProviderKind::Mock => ("", false),
        ProviderKind::Api(_) | ProviderKind::Generic => ("MAIL_API_KEY", true),
        ProviderKind::Cloudflare => ("MAIL_CF_API_TOKEN", true),
        ProviderKind::Smtp => ("MAIL_SMTP_PASSWORD", true),
    }
}

fn secret_present(settings: &MailSettings, secrets: &MailSecrets) -> bool {
    match ProviderKind::from_settings(settings) {
        ProviderKind::Mock => true,
        ProviderKind::Api(_) | ProviderKind::Generic => secrets.api_key_present(),
        ProviderKind::Cloudflare => secrets.cf_api_token_present(),
        ProviderKind::Smtp => secrets.smtp_password_present(),
    }
}

fn secret_value<'a>(settings: &MailSettings, secrets: &'a MailSecrets) -> Option<&'a str> {
    match ProviderKind::from_settings(settings) {
        ProviderKind::Api(_) | ProviderKind::Generic => secrets.api_key.as_deref(),
        ProviderKind::Cloudflare => secrets.cf_api_token.as_deref(),
        ProviderKind::Smtp => secrets.smtp_password.as_deref(),
        ProviderKind::Mock => None,
    }
}

/// Count of `sent` log rows for this site today (UTC date).
async fn sent_today(db: &dyn Db, site_id: i64, plugin: Option<&str>, today: &str) -> i64 {
    let (sql, params): (String, Vec<Param>) = match plugin {
        Some(p) => (
            "SELECT COUNT(*) AS n FROM wl_mail_log WHERE status = 'sent' AND site_id = ? AND plugin_slug = ? AND substr(created_at, 1, 10) = ?".to_string(),
            vec![Param::Integer(site_id), Param::Text(p.to_string()), Param::Text(today.to_string())],
        ),
        None => (
            "SELECT COUNT(*) AS n FROM wl_mail_log WHERE status = 'sent' AND site_id = ? AND substr(created_at, 1, 10) = ?".to_string(),
            vec![Param::Integer(site_id), Param::Text(today.to_string())],
        ),
    };
    query_one(db, &sql, &params)
        .await
        .ok()
        .flatten()
        .map(|r| row_int(&r, "n"))
        .unwrap_or(0)
}

async fn record_log(
    db: &dyn Db,
    site_id: i64,
    provider: &str,
    plugin: &str,
    template_id: &str,
    to: &str,
    subject: &str,
    text: &str,
    status: &str,
    error: &str,
) -> Result<(), WordlessError> {
    let body: String = text.chars().take(10_000).collect();
    exec_run(
        db,
        "INSERT INTO wl_mail_log (site_id, provider, plugin_slug, template_id, to_email, subject, body, status, error, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            Param::Text(provider.to_string()),
            Param::Text(plugin.to_string()),
            Param::Text(template_id.to_string()),
            Param::Text(to.to_string()),
            Param::Text(subject.to_string()),
            Param::Text(body),
            Param::Text(status.to_string()),
            Param::Text(error.chars().take(500).collect()),
            Param::Text(now_iso()),
        ],
    )
    .await
    .map_err(WordlessError::from)?;
    Ok(())
}

async fn enqueue(
    db: &dyn Db,
    site_id: i64,
    plugin: &str,
    template_id: &str,
    to: &str,
    subject: &str,
    text: &str,
    html: Option<&str>,
    from: &str,
    provider: &str,
    status: &str,
    last_error: &str,
    next_retry_at: &str,
) -> Result<i64, WordlessError> {
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_mail_queue (site_id, plugin_slug, template_id, to_email, subject, body_text, body_html, from_address, provider, status, attempts, next_retry_at, last_error, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            Param::Text(plugin.to_string()),
            Param::Text(template_id.to_string()),
            Param::Text(to.to_string()),
            Param::Text(subject.to_string()),
            Param::Text(text.chars().take(10_000).collect()),
            Param::Text(html.unwrap_or("").chars().take(20_000).collect()),
            Param::Text(from.to_string()),
            Param::Text(provider.to_string()),
            Param::Text(status.to_string()),
            Param::Text(next_retry_at.to_string()),
            Param::Text(last_error.chars().take(500).collect()),
            Param::Text(now.clone()),
            Param::Text(now),
        ],
    )
    .await
    .map_err(WordlessError::from)?;
    Ok(meta.last_row_id.unwrap_or(0))
}

async fn mark_queue(
    db: &dyn Db,
    id: i64,
    status: &str,
    attempts: i64,
    next_retry_at: &str,
    last_error: &str,
) -> Result<(), WordlessError> {
    exec_run(
        db,
        "UPDATE wl_mail_queue SET status = ?, attempts = ?, next_retry_at = ?, last_error = ?, updated_at = ? WHERE id = ?",
        &[
            Param::Text(status.to_string()),
            Param::Integer(attempts),
            Param::Text(next_retry_at.to_string()),
            Param::Text(last_error.chars().take(500).collect()),
            Param::Text(now_iso()),
            Param::Integer(id),
        ],
    )
    .await
    .map_err(WordlessError::from)?;
    Ok(())
}

/// The pre-flight failure for a provider that cannot send right
/// now, or `None` when a send may be attempted. This is where the
/// dashboard gets its exact "Failed: …" reason from.
fn preflight(settings: &MailSettings, secrets: &MailSecrets) -> Option<String> {
    match ProviderKind::from_settings(settings) {
        ProviderKind::Mock => None,
        ProviderKind::Api(p) => {
            if p.id == "mailgun" && settings.mailgun_domain.trim().is_empty() {
                return Some(
                    "Mailgun needs a sending domain — set it in Settings > Mail, then retry.".to_string(),
                );
            }
            if !secrets.api_key_present() {
                return Some(
                    "No API key is set for this provider. Set it with `wrangler secret put MAIL_API_KEY` (or in the Cloudflare dashboard), then retry. The key is never stored in the database.".to_string(),
                );
            }
            None
        }
        ProviderKind::Generic => {
            if settings.api_url.trim().is_empty() {
                return Some(
                    "No generic endpoint is configured — set the API URL in Settings > Mail, then retry.".to_string(),
                );
            }
            if !secrets.api_key_present() {
                return Some(
                    "No API key is set. Set it with `wrangler secret put MAIL_API_KEY` (the legacy EMAIL_API_KEY also works), then retry.".to_string(),
                );
            }
            None
        }
        ProviderKind::Cloudflare => {
            if settings.cf_account_id.trim().is_empty() {
                return Some(
                    "Cloudflare Email Sending needs your account id — set it in Settings > Mail, then retry.".to_string(),
                );
            }
            if !secrets.cf_api_token_present() {
                return Some(
                    "No Cloudflare API token is set. Set it with `wrangler secret put MAIL_CF_API_TOKEN`, then retry. Email Sending is in public beta and needs the Workers Paid plan for arbitrary recipients.".to_string(),
                );
            }
            None
        }
        ProviderKind::Smtp => {
            if settings.smtp_host.trim().is_empty() || settings.smtp_user.trim().is_empty() {
                return Some(
                    "SMTP needs a host and a username — set them in Settings > Mail, then retry.".to_string(),
                );
            }
            if settings.smtp_relay_url.trim().is_empty() {
                return Some(
                    "No SMTP relay is configured. Workers cannot open SMTP connections directly (no TCP sockets), so the Worker sends through an HTTP-to-SMTP relay: paste your relay URL in Settings > Mail, or switch to an API provider (Resend, SendGrid, …) which needs no relay.".to_string(),
                );
            }
            if !secrets.smtp_password_present() {
                return Some(
                    "No SMTP password is set. Set it with `wrangler secret put MAIL_SMTP_PASSWORD`, then retry.".to_string(),
                );
            }
            None
        }
    }
}

/// Attempt one HTTP send for an already-enqueued row. Returns
/// `(delivered, error)`. Never throws for a mail failure.
async fn attempt_http(
    http: &dyn HttpClient,
    settings: &MailSettings,
    secrets: &MailSecrets,
    from: &str,
    to: &str,
    subject: &str,
    text: &str,
    html: Option<&str>,
) -> (bool, Option<String>) {
    let kind = ProviderKind::from_settings(settings);
    let Some(url) = send_url(settings) else {
        return (
            false,
            Some(
                "No send endpoint is configured for this provider — check the provider settings, then retry."
                    .to_string(),
            ),
        );
    };
    let Some(key) = secret_value(settings, secrets) else {
        return (false, Some("No secret is set for this provider.".to_string()));
    };
    // The SMTP relay also receives the password: the relay needs it
    // to authenticate to the SMTP host. It travels only in this HTTPS
    // POST body to the relay URL the owner named.
    let mut body = build_body(kind, settings, &from_header(settings, from), to, subject, text, html);
    if matches!(kind, ProviderKind::Smtp) {
        if let Some(obj) = body.as_object_mut() {
            if let Some(smtp) = obj.get_mut("smtp").and_then(|v| v.as_object_mut()) {
                smtp.insert(
                    "password".to_string(),
                    Value::String(key.to_string()),
                );
            }
        }
    }
    match http.post_json(&url, key, &body).await {
        Ok(res) if res.is_ok() => (true, None),
        Ok(res) => (
            false,
            Some(classify_error(kind.id(), None, Some(res.status), Some(&res.body))),
        ),
        Err(e) => (
            false,
            Some(classify_error(kind.id(), Some(&e.0), None, None)),
        ),
    }
}

/// Attempt delivery for queue row `id`, updating the queue and log.
/// Returns `(delivered, error)`.
async fn attempt_queue_row(
    db: &dyn Db,
    http: &dyn HttpClient,
    settings: &MailSettings,
    secrets: &MailSecrets,
    row: &Row,
) -> (bool, Option<String>) {
    let id = row_int(row, "id");
    let attempts = row_int(row, "attempts");
    let to = row.get("to_email").and_then(Value::as_str).unwrap_or("").to_string();
    let subject = row.get("subject").and_then(Value::as_str).unwrap_or("").to_string();
    let text = row.get("body_text").and_then(Value::as_str).unwrap_or("").to_string();
    let html = row.get("body_html").and_then(Value::as_str).unwrap_or("");
    let html = if html.is_empty() { None } else { Some(html) };
    let from = row.get("from_address").and_then(Value::as_str).unwrap_or("").to_string();
    let site_id = row_int(row, "site_id");
    let plugin = row.get("plugin_slug").and_then(Value::as_str).unwrap_or("core").to_string();
    let template_id = row.get("template_id").and_then(Value::as_str).unwrap_or("").to_string();
    let provider = ProviderKind::from_settings(settings).id().to_string();
    let now = now_iso();

    if matches!(ProviderKind::from_settings(settings), ProviderKind::Mock) {
        let _ = mark_queue(db, id, "logged", attempts, "", "Test Mode — logged, not delivered.").await;
        let _ = record_log(db, site_id, "mock", &plugin, &template_id, &to, &subject, &text, "logged", "").await;
        return (false, Some("Test Mode — the message was logged, not delivered.".to_string()));
    }
    if let Some(reason) = preflight(settings, secrets) {
        let next = add_minutes_iso(&now, BACKOFF_MINUTES[(attempts as usize).min(4)]);
        let _ = mark_queue(db, id, "queued", attempts + 1, &next, &reason).await;
        let _ = record_log(db, site_id, &provider, &plugin, &template_id, &to, &subject, &text, "failed", &reason).await;
        return (false, Some(reason));
    }
    let (delivered, error) = attempt_http(http, settings, secrets, &from, &to, &subject, &text, html).await;
    if delivered {
        let _ = mark_queue(db, id, "sent", attempts + 1, "", "").await;
        let _ = record_log(db, site_id, &provider, &plugin, &template_id, &to, &subject, &text, "sent", "").await;
        (true, None)
    } else {
        let reason = error.clone().unwrap_or_else(|| "Send failed.".to_string());
        let next_attempts = attempts + 1;
        if next_attempts >= MAX_ATTEMPTS {
            let _ = mark_queue(db, id, "failed", next_attempts, "", &reason).await;
        } else {
            let next = add_minutes_iso(&now, BACKOFF_MINUTES[((next_attempts - 1) as usize).min(4)]);
            let _ = mark_queue(db, id, "queued", next_attempts, &next, &reason).await;
        }
        let _ = record_log(db, site_id, &provider, &plugin, &template_id, &to, &subject, &text, "failed", &reason).await;
        (false, Some(reason))
    }
}

// ---------------------------------------------------------------- public API

/// Send one templated mail through the kernel service. The mail is
/// always queued (visible in Mail); delivery is attempted
/// immediately. A mail failure is returned in the outcome, never
/// thrown — the action that triggered it must not fail.
///
/// Unknown template → the mail is queued with that error (the
/// caller learns the template id is wrong from the outcome, and the
/// dashboard shows it).
pub async fn send_templated(
    db: &dyn Db,
    secrets: &MailSecrets,
    http: &dyn HttpClient,
    req: &SendRequest,
) -> Result<SendOutcome, WordlessError> {
    let settings = load_mail_settings(db).await?;
    let provider = ProviderKind::from_settings(&settings).id().to_string();
    let from = mail_from(db, &settings).await;
    let now = now_iso();
    let today = &now[..10.min(now.len())];

    let Some(template) = find_template(&req.template_id) else {
        let reason = format!(
            "Unknown mail template \"{}\" — check the plugin manifest's mailTemplates (see docs/v3/02-plugin-manifest.md §11).",
            req.template_id
        );
        let qid = enqueue(db, req.site_id, &req.plugin_slug, &req.template_id, &req.to, "", "", None, &from, &provider, "failed", &reason, "").await?;
        return Ok(SendOutcome { delivered: false, queued: true, queue_id: Some(qid), provider, error: Some(reason) });
    };
    let rendered = match render_template(template, req.data.clone(), &req.site_name, &req.site_url) {
        Ok(r) => r,
        Err(reason) => {
            let qid = enqueue(db, req.site_id, &req.plugin_slug, &req.template_id, &req.to, "", "", None, &from, &provider, "failed", &reason, "").await?;
            return Ok(SendOutcome { delivered: false, queued: true, queue_id: Some(qid), provider, error: Some(reason) });
        }
    };

    // Caps: daily first, then per-plugin. A cap hit queues the mail
    // with the exact reason — it is not dropped and it does not fail
    // the triggering action.
    let sent = sent_today(db, req.site_id, None, today).await;
    if sent >= settings.daily_cap {
        let reason = format!(
            "Daily mail cap reached ({}/{} sent today for this site). The mail is queued and will send after the cap resets.",
            sent, settings.daily_cap
        );
        let next = add_minutes_iso(&now, 60);
        let qid = enqueue(db, req.site_id, &req.plugin_slug, &req.template_id, &req.to, &rendered.subject, &rendered.text, rendered.html.as_deref(), &from, &provider, "queued", &reason, &next).await?;
        return Ok(SendOutcome { delivered: false, queued: true, queue_id: Some(qid), provider, error: Some(reason) });
    }
    let plugin_sent = sent_today(db, req.site_id, Some(&req.plugin_slug), today).await;
    if plugin_sent >= settings.plugin_cap {
        let reason = format!(
            "Per-plugin daily cap reached for \"{}\" ({}/{} sent today). The mail is queued and will send after the cap resets.",
            req.plugin_slug, plugin_sent, settings.plugin_cap
        );
        let next = add_minutes_iso(&now, 60);
        let qid = enqueue(db, req.site_id, &req.plugin_slug, &req.template_id, &req.to, &rendered.subject, &rendered.text, rendered.html.as_deref(), &from, &provider, "queued", &reason, &next).await?;
        return Ok(SendOutcome { delivered: false, queued: true, queue_id: Some(qid), provider, error: Some(reason) });
    }

    // Toggles (contract 06 §7): Mail switched off queues the mail
    // instead of sending — never sent, never dropped. The rendered
    // subject/text are kept, so the queued mail is complete and the
    // retry sweep can deliver it when Mail is switched back on.
    if !wordless_toggles::mail_enabled(db, req.site_id).await {
        let reason = MAIL_OFF_REASON.to_string();
        let qid = enqueue(db, req.site_id, &req.plugin_slug, &req.template_id, &req.to, &rendered.subject, &rendered.text, rendered.html.as_deref(), &from, &provider, "queued", &reason, &now).await?;
        return Ok(SendOutcome { delivered: false, queued: true, queue_id: Some(qid), provider, error: Some(reason) });
    }
    let qid = enqueue(db, req.site_id, &req.plugin_slug, &req.template_id, &req.to, &rendered.subject, &rendered.text, rendered.html.as_deref(), &from, &provider, "queued", "", &now).await?;
    let row = query_one(db, "SELECT * FROM wl_mail_queue WHERE id = ? LIMIT 1", &[Param::Integer(qid)])
        .await
        .map_err(WordlessError::from)?;
    let Some(row) = row else {
        return Ok(SendOutcome { delivered: false, queued: true, queue_id: Some(qid), provider, error: Some("Mail was queued but could not be read back for sending.".to_string()) });
    };
    let (delivered, error) = attempt_queue_row(db, http, &settings, secrets, &row).await;
    Ok(SendOutcome { delivered, queued: true, queue_id: Some(qid), provider, error })
}

/// Send one untemplated mail (subject + text supplied by the
/// caller). Same queue / caps / retry behaviour as
/// [`send_templated`]; `template_id` is "" and the plugin is
/// `core`.
pub async fn send_raw(
    db: &dyn Db,
    secrets: &MailSecrets,
    http: &dyn HttpClient,
    site_id: i64,
    to: &str,
    subject: &str,
    text: &str,
    html: Option<&str>,
) -> Result<SendOutcome, WordlessError> {
    let settings = load_mail_settings(db).await?;
    let provider = ProviderKind::from_settings(&settings).id().to_string();
    let from = mail_from(db, &settings).await;
    let now = now_iso();
    // Toggles (contract 06 §7): Mail switched off queues, never sends.
    if !wordless_toggles::mail_enabled(db, site_id).await {
        let reason = MAIL_OFF_REASON.to_string();
        let qid = enqueue(db, site_id, "core", "", to, subject, text, html, &from, &provider, "queued", &reason, &now).await?;
        return Ok(SendOutcome { delivered: false, queued: true, queue_id: Some(qid), provider, error: Some(reason) });
    }
    let qid = enqueue(db, site_id, "core", "", to, subject, text, html, &from, &provider, "queued", "", &now).await?;
    let row = query_one(db, "SELECT * FROM wl_mail_queue WHERE id = ? LIMIT 1", &[Param::Integer(qid)])
        .await
        .map_err(WordlessError::from)?;
    let Some(row) = row else {
        return Ok(SendOutcome { delivered: false, queued: true, queue_id: Some(qid), provider, error: Some("Mail was queued but could not be read back for sending.".to_string()) });
    };
    let (delivered, error) = attempt_queue_row(db, http, &settings, secrets, &row).await;
    Ok(SendOutcome { delivered, queued: true, queue_id: Some(qid), provider, error })
}

/// Send a test mail to `to` through the configured provider. The
/// result is the live status the dashboard shows: `delivered` +
/// `Connected`, or `Failed` with the exact reason.
pub async fn send_test(
    db: &dyn Db,
    secrets: &MailSecrets,
    http: &dyn HttpClient,
    site_id: i64,
    to: &str,
) -> Result<SendOutcome, WordlessError> {
    let (site_name, site_url) = site_branding(db).await;
    let text = format!(
        "This is a test email from {site_name} ({site_url}).\n\nIf you received this, the mail provider is connected and Wordless can send mail from this site.\n\n— Wordless Mail"
    );
    send_raw(db, secrets, http, site_id, to, "Wordless test email", &text, None).await
}

/// Retry every due queued mail (next_retry_at <= now, attempts <
/// 5), oldest first. Called by the existing 5-minute scheduled-post
/// sweep and by the dashboard's on-demand retry — no new cron
/// trigger is added.
pub async fn process_due(
    db: &dyn Db,
    secrets: &MailSecrets,
    http: &dyn HttpClient,
    now: &str,
) -> Result<QueueOutcome, WordlessError> {
    let settings = load_mail_settings(db).await?;
    let rows: Vec<Row> = query_all(
        db,
        "SELECT * FROM wl_mail_queue WHERE status = 'queued' AND next_retry_at <= ? AND attempts < ? ORDER BY created_at ASC LIMIT ?",
        &[Param::Text(now.to_string()), Param::Integer(MAX_ATTEMPTS), Param::Integer(RETRY_BATCH)],
    )
    .await
    .map_err(WordlessError::from)?;
    let mut out = QueueOutcome { attempted: 0, sent: 0, failed: 0, still_queued: 0 };
    for row in &rows {
        // Toggles (contract 06 §7): Mail switched off on a row's site
        // means the sweep leaves that row alone — no attempt, no
        // backoff consumed — so it delivers when Mail is switched on.
        if !wordless_toggles::mail_enabled(db, row_int(row, "site_id")).await {
            out.still_queued += 1;
            continue;
        }
        out.attempted += 1;
        let (delivered, _) = attempt_queue_row(db, http, &settings, secrets, row).await;
        if delivered {
            out.sent += 1;
        } else {
            let status = row.get("status").and_then(Value::as_str).unwrap_or("queued");
            let _ = status;
            // Re-read: failed (max attempts) vs still queued.
            let fresh = query_one(db, "SELECT status FROM wl_mail_queue WHERE id = ? LIMIT 1", &[Param::Integer(row_int(row, "id"))])
                .await
                .map_err(WordlessError::from)?;
            match fresh.as_ref().and_then(|r: &Row| r.get("status")).and_then(Value::as_str) {
                Some("failed") => out.failed += 1,
                _ => out.still_queued += 1,
            }
        }
    }
    Ok(out)
}

/// Retry one queued mail now (dashboard "Retry" button): resets its
/// next-retry time and attempts a send immediately.
pub async fn retry_queued(
    db: &dyn Db,
    secrets: &MailSecrets,
    http: &dyn HttpClient,
    queue_id: i64,
) -> Result<SendOutcome, WordlessError> {
    let settings = load_mail_settings(db).await?;
    let provider = ProviderKind::from_settings(&settings).id().to_string();
    let row: Option<Row> = query_one(db, "SELECT * FROM wl_mail_queue WHERE id = ? LIMIT 1", &[Param::Integer(queue_id)])
        .await
        .map_err(WordlessError::from)?;
    let Some(row) = row else {
        return Ok(SendOutcome {
            delivered: false,
            queued: false,
            queue_id: None,
            provider,
            error: Some(format!("No queued mail with id {queue_id}.")),
        });
    };
    // Toggles (contract 06 §7): a manual retry while Mail is off
    // must not send — the mail stays queued with the reason.
    if !wordless_toggles::mail_enabled(db, row_int(&row, "site_id")).await {
        return Ok(SendOutcome {
            delivered: false,
            queued: true,
            queue_id: Some(queue_id),
            provider,
            error: Some(MAIL_OFF_REASON.to_string()),
        });
    }
    let status = row.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "sent" || status == "logged" {
        return Ok(SendOutcome {
            delivered: status == "sent",
            queued: true,
            queue_id: Some(queue_id),
            provider,
            error: Some(format!("Mail {queue_id} already finished ({status}) — nothing to retry.")),
        });
    }
    let (delivered, error) = attempt_queue_row(db, http, &settings, secrets, &row).await;
    Ok(SendOutcome { delivered, queued: true, queue_id: Some(queue_id), provider, error })
}

/// Live status for Settings > Mail. `connected` requires a real
/// successful send on record with this provider — configuration
/// alone is only `ready`.
pub async fn mail_status(db: &dyn Db, secrets: &MailSecrets, site_id: i64) -> Result<MailStatus, WordlessError> {
    let settings = load_mail_settings(db).await?;
    let kind = ProviderKind::from_settings(&settings);
    let now = now_iso();
    let today = &now[..10.min(now.len())];
    let sent = sent_today(db, site_id, None, today).await;
    let queued_row: Option<Row> = query_one(db, "SELECT COUNT(*) AS n FROM wl_mail_queue WHERE status = 'queued' AND site_id = ?", &[Param::Integer(site_id)])
        .await.map_err(WordlessError::from)?;
    let failed_row: Option<Row> = query_one(db, "SELECT COUNT(*) AS n FROM wl_mail_queue WHERE status = 'failed' AND site_id = ?", &[Param::Integer(site_id)])
        .await.map_err(WordlessError::from)?;
    let last_sent: Option<Row> = query_one(
        db,
        "SELECT created_at FROM wl_mail_log WHERE status = 'sent' AND provider = ? ORDER BY created_at DESC, id DESC LIMIT 1",
        &[Param::Text(kind.id().to_string())],
    )
    .await.map_err(WordlessError::from)?;
    let last_sent_at = last_sent.as_ref().and_then(|r| r.get("created_at")).and_then(Value::as_str).map(|s| s.to_string());
    let (secret_name, needs_secret) = required_secret(&settings);
    let secret_set = !needs_secret || secret_present(&settings, secrets);
    let guidance = dns_guidance(&settings, settings.dns_verified);

    let (status, reason) = if matches!(kind, ProviderKind::Mock) {
        ("test_mode".to_string(), "Test Mode — messages are logged in Mail, never delivered. Pick a provider to send real mail.".to_string())
    } else if let Some(problem) = preflight(&settings, secrets) {
        ("failed".to_string(), problem)
    } else if last_sent_at.is_some() {
        ("connected".to_string(), format!("Connected — the {} provider has sent mail from this site.", kind.id()))
    } else {
        ("ready".to_string(), "Configured and ready — press “Send test email” to verify delivery before relying on it.".to_string())
    };
    Ok(MailStatus {
        provider: kind.id().to_string(),
        status,
        reason,
        from_email: settings.from_email.clone(),
        from_domain: guidance.domain,
        dns_verified: settings.dns_verified,
        secret_set,
        secret_name: secret_name.to_string(),
        daily_cap: settings.daily_cap,
        sent_today: sent,
        queued: queued_row.as_ref().map(|r| row_int(r, "n")).unwrap_or(0),
        failed: failed_row.as_ref().map(|r| row_int(r, "n")).unwrap_or(0),
        last_sent_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        settings::save_mail_settings,
        test_support::{block_on, FakeHttpClient, SqliteDb},
    };
    use serde_json::json;

    fn req(template_id: &str, plugin: &str) -> SendRequest {
        let mut data = HashMap::new();
        match template_id {
            "edu.admission-letter" => {
                for (k, v) in [
                    ("student_name", "Ada Okafor"),
                    ("class_name", "JSS 1A"),
                    ("session", "2026/2027"),
                    ("admission_number", "FLC/2026/0142"),
                    ("deadline", "12 December 2026"),
                ] {
                    data.insert(k.to_string(), v.to_string());
                }
            }
            "market.order-confirmation" => {
                for (k, v) in [("customer_name", "Ada"), ("order_id", "ORD-1"), ("amount", "₦25,000")] {
                    data.insert(k.to_string(), v.to_string());
                }
            }
            "socio.new-message" => {
                for (k, v) in [("name", "Ada"), ("from_name", "Bola"), ("message_excerpt", "Hello!")] {
                    data.insert(k.to_string(), v.to_string());
                }
            }
            _ => {}
        }
        SendRequest {
            site_id: 1,
            plugin_slug: plugin.to_string(),
            template_id: template_id.to_string(),
            to: "ada@example.com".to_string(),
            data,
            site_name: "Faith and Love College".to_string(),
            site_url: "https://faithandlove.example".to_string(),
        }
    }

    fn configure_resend(db: &SqliteDb) {
        block_on(save_mail_settings(
            db,
            &json!({ "provider": "resend", "fromEmail": "hello@faithandlove.example" })
                .as_object()
                .unwrap()
                .clone(),
        ))
        .unwrap();
    }

    #[test]
    fn mock_mode_logs_and_never_claims_delivery() {
        let db = SqliteDb::new();
        let fake = FakeHttpClient::ok();
        let out = block_on(send_templated(&db, &MailSecrets::default(), &fake, &req("edu.admission-letter", "edu"))).unwrap();
        assert!(!out.delivered);
        assert!(out.queued);
        assert_eq!(fake.calls(), 0, "mock must never call HTTP");
        assert!(out.error.unwrap().contains("logged, not delivered"));
        let status = block_on(mail_status(&db, &MailSecrets::default(), 1)).unwrap();
        assert_eq!(status.status, "test_mode");
    }

    #[test]
    fn resend_sends_edu_market_and_socio_through_the_one_provider() {
        let db = SqliteDb::new();
        configure_resend(&db);
        let secrets = MailSecrets { api_key: Some("re_test".to_string()), ..Default::default() };
        let fake = FakeHttpClient::ok();
        for (template, plugin) in [
            ("edu.admission-letter", "edu"),
            ("market.order-confirmation", "market"),
            ("socio.new-message", "socio"),
        ] {
            let out = block_on(send_templated(&db, &secrets, &fake, &req(template, plugin))).unwrap();
            assert!(out.delivered, "{template}: {:?}", out.error);
            assert_eq!(out.provider, "resend");
        }
        assert_eq!(fake.calls(), 3);
        assert_eq!(fake.last_request().unwrap().url, "https://api.resend.com/emails");
        let status = block_on(mail_status(&db, &secrets, 1)).unwrap();
        assert_eq!(status.status, "connected");
        assert_eq!(status.sent_today, 3);
    }

    #[test]
    fn switching_provider_switches_all_plugins_with_no_code_change() {
        let db = SqliteDb::new();
        configure_resend(&db);
        let secrets = MailSecrets { api_key: Some("re_test".to_string()), ..Default::default() };
        let fake = FakeHttpClient::ok();
        let out = block_on(send_templated(&db, &secrets, &fake, &req("edu.admission-letter", "edu"))).unwrap();
        assert_eq!(out.provider, "resend");
        // Switch provider in settings only.
        block_on(save_mail_settings(&db, &json!({ "provider": "sendgrid" }).as_object().unwrap().clone())).unwrap();
        let out = block_on(send_templated(&db, &secrets, &fake, &req("market.order-confirmation", "market"))).unwrap();
        assert!(out.delivered);
        assert_eq!(out.provider, "sendgrid");
        assert_eq!(fake.last_request().unwrap().url, "https://api.sendgrid.com/v3/mail/send");
        // And back to mock: logged, never sent.
        block_on(save_mail_settings(&db, &json!({ "provider": "mock" }).as_object().unwrap().clone())).unwrap();
        let out = block_on(send_templated(&db, &secrets, &fake, &req("socio.new-message", "socio"))).unwrap();
        assert!(!out.delivered);
        assert_eq!(out.provider, "mock");
    }

    #[test]
    fn bad_api_key_fails_clearly_and_queues_for_retry_not_lost() {
        let db = SqliteDb::new();
        configure_resend(&db);
        let secrets = MailSecrets { api_key: Some("re_wrong".to_string()), ..Default::default() };
        let fake = FakeHttpClient::failing(401, "incorrect API key");
        let out = block_on(send_templated(&db, &secrets, &fake, &req("edu.admission-letter", "edu"))).unwrap();
        assert!(!out.delivered);
        let err = out.error.unwrap();
        assert!(err.contains("wrong or revoked"), "{err}");
        let qid = out.queue_id.unwrap();
        // The mail is queued, not lost: retry it with a good key.
        let good = MailSecrets { api_key: Some("re_good".to_string()), ..Default::default() };
        let ok_fake = FakeHttpClient::ok();
        let retried = block_on(retry_queued(&db, &good, &ok_fake, qid)).unwrap();
        assert!(retried.delivered, "{:?}", retried.error);
        assert_eq!(ok_fake.calls(), 1);
    }

    #[test]
    fn smtp_without_relay_fails_with_the_exact_honest_reason() {
        let db = SqliteDb::new();
        block_on(save_mail_settings(
            &db,
            &json!({ "provider": "smtp", "smtpHost": "smtp.gmail.com", "smtpPort": 587, "smtpUser": "user@gmail.com", "fromEmail": "user@gmail.com" })
                .as_object().unwrap().clone(),
        ))
        .unwrap();
        let secrets = MailSecrets { smtp_password: Some("hunter2".to_string()), ..Default::default() };
        let fake = FakeHttpClient::ok();
        let out = block_on(send_templated(&db, &secrets, &fake, &req("market.order-confirmation", "market"))).unwrap();
        assert!(!out.delivered);
        let err = out.error.unwrap();
        assert!(err.contains("cannot open SMTP connections directly"), "{err}");
        assert_eq!(fake.calls(), 0, "no relay means no HTTP call is even attempted");
        let status = block_on(mail_status(&db, &secrets, 1)).unwrap();
        assert_eq!(status.status, "failed");
    }

    #[test]
    fn missing_secret_fails_with_the_exact_command() {
        let db = SqliteDb::new();
        configure_resend(&db);
        let fake = FakeHttpClient::ok();
        let out = block_on(send_templated(&db, &MailSecrets::default(), &fake, &req("edu.admission-letter", "edu"))).unwrap();
        assert!(!out.delivered);
        assert!(out.error.unwrap().contains("wrangler secret put MAIL_API_KEY"));
        assert_eq!(fake.calls(), 0);
    }

    #[test]
    fn daily_cap_queues_instead_of_dropping() {
        let db = SqliteDb::new();
        block_on(save_mail_settings(
            &db,
            &json!({ "provider": "resend", "fromEmail": "hello@site.example", "dailyCap": 1 })
                .as_object().unwrap().clone(),
        ))
        .unwrap();
        let secrets = MailSecrets { api_key: Some("re_test".to_string()), ..Default::default() };
        let fake = FakeHttpClient::ok();
        let first = block_on(send_templated(&db, &secrets, &fake, &req("market.order-confirmation", "market"))).unwrap();
        assert!(first.delivered);
        let second = block_on(send_templated(&db, &secrets, &fake, &req("edu.admission-letter", "edu"))).unwrap();
        assert!(!second.delivered);
        assert!(second.error.as_ref().unwrap().contains("Daily mail cap reached"), "{:?}", second.error);
        assert_eq!(fake.calls(), 1, "the capped mail made no HTTP call");
    }

    #[test]
    fn retry_backoff_and_max_attempts() {
        let db = SqliteDb::new();
        configure_resend(&db);
        let secrets = MailSecrets { api_key: Some("re_test".to_string()), ..Default::default() };
        let failing = FakeHttpClient::failing(500, "provider exploded");
        let out = block_on(send_templated(&db, &secrets, &failing, &req("market.order-confirmation", "market"))).unwrap();
        assert!(!out.delivered);
        // process_due before the backoff time: nothing attempted.
        let now = now_iso();
        let outcome = block_on(process_due(&db, &secrets, &failing, &now)).unwrap();
        assert_eq!(outcome.attempted, 0, "backoff must hold the mail until its retry time");
        // Far future: retries happen; after 5 attempts total the mail is failed.
        let far = add_minutes_iso(&now, 60 * 24 * 30);
        for _ in 0..6 {
            let _ = block_on(process_due(&db, &secrets, &failing, &far)).unwrap();
        }
        let outcome = block_on(process_due(&db, &secrets, &failing, &far)).unwrap();
        assert_eq!(outcome.attempted, 0, "a failed mail is not retried forever");
    }

    #[test]
    fn add_minutes_iso_rolls_over_midnight_and_month() {
        assert_eq!(add_minutes_iso("2026-12-04T23:58:00Z", 5), "2026-12-05T00:03:00Z");
        assert_eq!(add_minutes_iso("2026-12-31T23:00:00Z", 120), "2027-01-01T01:00:00Z");
        assert_eq!(add_minutes_iso("2026-02-28T12:00:00Z", 1440), "2026-03-01T12:00:00Z");
    }

    /// Toggles (contract 06 §7): Mail switched off queues the mail
    /// instead of sending — no HTTP call, no attempt consumed — and
    /// switching it back on lets the next sweep deliver it.
    #[test]
    fn mail_off_queues_and_switching_back_on_delivers() {
        let db = SqliteDb::new();
        configure_resend(&db);
        let secrets = MailSecrets { api_key: Some("re_test".to_string()), ..Default::default() };
        let fake = FakeHttpClient::ok();
        let mail_def = wordless_toggles::find("mail").unwrap();
        // Mail off: the send is queued with the reason, never attempted.
        block_on(wordless_toggles::set_toggle(&db, 1, mail_def, false, "site", 1)).unwrap();
        let out = block_on(send_templated(&db, &secrets, &fake, &req("market.order-confirmation", "market"))).unwrap();
        assert!(!out.delivered);
        assert!(out.queued);
        assert!(out.error.as_ref().unwrap().contains("Mail is switched off"), "{:?}", out.error);
        assert_eq!(fake.calls(), 0, "mail-off must make no HTTP call");
        let qid = out.queue_id.unwrap();
        // The retry sweep skips it while Mail is off: no attempt, and
        // the attempts count does not move.
        let now = now_iso();
        let outcome = block_on(process_due(&db, &secrets, &fake, &now)).unwrap();
        assert_eq!(outcome.attempted, 0);
        assert_eq!(outcome.still_queued, 1);
        assert_eq!(fake.calls(), 0);
        // A manual retry while Mail is off also refuses to send.
        let retry = block_on(retry_queued(&db, &secrets, &fake, qid)).unwrap();
        assert!(!retry.delivered);
        assert!(retry.error.as_ref().unwrap().contains("Mail is switched off"));
        assert_eq!(fake.calls(), 0);
        // Mail back on: the same sweep delivers the queued mail.
        block_on(wordless_toggles::set_toggle(&db, 1, mail_def, true, "site", 1)).unwrap();
        let outcome = block_on(process_due(&db, &secrets, &fake, &now)).unwrap();
        assert_eq!(outcome.attempted, 1);
        assert_eq!(outcome.sent, 1);
        assert_eq!(fake.calls(), 1);
    }
}
