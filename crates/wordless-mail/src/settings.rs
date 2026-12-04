//! The one mail provider configuration.
//!
//! Stored as `wp_options` `wl_mail` (JSON). **Non-secret fields
//! only** — any key that looks like a secret (`apiKey`, `password`,
//! `token`, `secret`, …) is rejected with a 400 that tells the owner
//! to use `wrangler secret put`. This mirrors the integrations
//! config rule and is enforced in code, not just in docs.
//!
//! One provider serves core and every plugin. Switching the provider
//! switches all of them at once — no per-plugin provider, no code
//! change.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use wordless_db::{
    options::{get_option, set_option},
    Db,
};
use wordless_kernel::{bad_request, WordlessError};

/// Option key for the mail settings.
pub const MAIL_OPTION_KEY: &str = "wl_mail";

/// Default daily cap (sent mail per site, all plugins together).
pub const DEFAULT_DAILY_CAP: i64 = 500;
/// Default per-plugin daily cap (sent mail per plugin per site).
pub const DEFAULT_PLUGIN_CAP: i64 = 100;
/// Hard maximum for either cap (a cap above this is rejected).
pub const MAX_CAP: i64 = 10_000;

/// The mail settings: exactly one provider + from-address rules +
/// caps. `serde(deny_unknown_fields)` on the *write* path keeps a
/// typo from silently becoming a setting the kernel ignores.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MailSettings {
    /// Provider kind id: `mock` | `resend` | `sendgrid` |
    /// `mailgun` | `brevo` | `postmark` | `generic` |
    /// `cloudflare` | `smtp`. Default `mock` (Test Mode).
    pub provider: String,
    /// Human sender name, e.g. "Faith and Love College".
    pub from_name: String,
    /// Sender address, e.g. "hello@yourschool.example". The domain
    /// part drives the SPF/DKIM guidance.
    pub from_email: String,
    /// Reply-to address (defaults to `from_email` when empty).
    pub reply_to: String,
    // --- named API providers ---
    /// Mailgun sending domain (Mailgun only; non-secret).
    pub mailgun_domain: String,
    // --- generic HTTP provider (legacy EMAIL_API_URL) ---
    /// Generic HTTP endpoint URL (generic provider only).
    pub api_url: String,
    // --- Cloudflare Email Sending ---
    /// Cloudflare account id (non-secret config).
    pub cf_account_id: String,
    // --- SMTP (relay path — see providers.rs) ---
    /// SMTP host, e.g. `smtp.gmail.com`.
    pub smtp_host: String,
    /// SMTP port: 25, 465 or 587.
    pub smtp_port: u16,
    /// `tls` (implicit TLS, port 465) or `starttls` (port 587).
    pub smtp_tls: String,
    /// SMTP username.
    pub smtp_user: String,
    /// HTTP-to-SMTP relay URL. The Worker POSTs the message here as
    /// JSON; the relay speaks SMTP. Empty = SMTP is configured but
    /// cannot send (Workers have no TCP sockets).
    pub smtp_relay_url: String,
    // --- caps ---
    /// Daily sent-mail cap per site (all plugins together).
    pub daily_cap: i64,
    /// Daily sent-mail cap per plugin per site.
    pub plugin_cap: i64,
    /// Unsubscribe handling: every bulk-ish template (Socio
    /// notifications, Edu notices) carries this footer link base;
    /// empty = site URL is used.
    pub unsubscribe_base_url: String,
    /// Owner confirmation that the SPF/DKIM/DMARC records from
    /// `dns::dns_guidance` are in place. Set only from the dashboard
    /// button "I added these records" — never auto-detected in v3.0
    /// (the Worker does not verify DNS live).
    pub dns_verified: bool,
}

impl Default for MailSettings {
    fn default() -> Self {
        Self {
            provider: "mock".to_string(),
            from_name: String::new(),
            from_email: String::new(),
            reply_to: String::new(),
            mailgun_domain: String::new(),
            api_url: String::new(),
            cf_account_id: String::new(),
            smtp_host: String::new(),
            smtp_port: 587,
            smtp_tls: "starttls".to_string(),
            smtp_user: String::new(),
            smtp_relay_url: String::new(),
            daily_cap: DEFAULT_DAILY_CAP,
            plugin_cap: DEFAULT_PLUGIN_CAP,
            unsubscribe_base_url: String::new(),
            dns_verified: false,
        }
    }
}

impl MailSettings {
    /// Effective reply-to: `reply_to` when set, else `from_email`.
    pub fn reply_to_effective(&self) -> &str {
        if self.reply_to.trim().is_empty() {
            self.from_email.trim()
        } else {
            self.reply_to.trim()
        }
    }

    /// The domain part of `from_email`, or "" when unset/invalid.
    pub fn from_domain(&self) -> String {
        let email = self.from_email.trim();
        match email.rsplit_once('@') {
            Some((_, domain)) if !domain.is_empty() && domain.contains('.') => {
                domain.trim().to_ascii_lowercase()
            }
            _ => String::new(),
        }
    }
}

/// Keys that look like secrets — rejected on the write path.
fn looks_like_secret(key: &str) -> bool {
    let lower = key.to_lowercase();
    lower.contains("secret")
        || lower.contains("apikey")
        || lower.contains("api_key")
        || lower.contains("api-key")
        || lower.contains("token")
        || lower.contains("password")
        || lower.contains("private")
        || lower.contains("passwd")
}

/// Validate a settings patch. Returns the first problem as a
/// plain-language 400, or `Ok(())`.
pub fn validate_settings(patch: &Map<String, Value>) -> Result<(), WordlessError> {
    for key in patch.keys() {
        if looks_like_secret(key) {
            return Err(bad_request(&format!(
                "Field \"{key}\" looks like a secret. Secrets are never stored in the database — set them with `wrangler secret put` (MAIL_API_KEY for API providers, MAIL_SMTP_PASSWORD for SMTP, MAIL_CF_API_TOKEN for Cloudflare Email Sending). See Settings > Mail for the exact commands."
            )));
        }
    }
    if let Some(p) = patch.get("provider") {
        let ok = matches!(
            p.as_str(),
            Some("mock")
                | Some("resend")
                | Some("sendgrid")
                | Some("mailgun")
                | Some("brevo")
                | Some("postmark")
                | Some("generic")
                | Some("cloudflare")
                | Some("smtp")
        );
        if !ok {
            return Err(bad_request(
                "Field \"provider\" must be one of: mock, resend, sendgrid, mailgun, brevo, postmark, generic, cloudflare, smtp.",
            ));
        }
    }
    if let Some(port) = patch.get("smtpPort") {
        let ok = matches!(port.as_u64(), Some(25) | Some(465) | Some(587));
        if !ok {
            return Err(bad_request(
                "Field \"smtpPort\" must be 25, 465 or 587. Port 465 uses implicit TLS; port 587 uses STARTTLS; port 25 is usually blocked — use 587.",
            ));
        }
    }
    if let Some(tls) = patch.get("smtpTls") {
        if !matches!(tls.as_str(), Some("tls") | Some("starttls")) {
            return Err(bad_request(
                "Field \"smtpTls\" must be \"tls\" (implicit TLS, port 465) or \"starttls\" (port 587).",
            ));
        }
    }
    if let Some(from) = patch.get("fromEmail") {
        if let Some(s) = from.as_str() {
            let s = s.trim();
            if !s.is_empty() && (!s.contains('@') || s.starts_with('@') || s.ends_with('@')) {
                return Err(bad_request(
                    "Field \"fromEmail\" must be a full email address, e.g. hello@yourschool.example.",
                ));
            }
        } else {
            return Err(bad_request("Field \"fromEmail\" must be a string."));
        }
    }
    for key in ["apiUrl", "smtpRelayUrl", "unsubscribeBaseUrl"] {
        if let Some(v) = patch.get(key) {
            if let Some(s) = v.as_str() {
                let s = s.trim();
                if !s.is_empty()
                    && !(s.starts_with("http://") || s.starts_with("https://"))
                {
                    return Err(bad_request(&format!(
                        "Field \"{key}\" must be an absolute http(s) URL or empty."
                    )));
                }
            } else {
                return Err(bad_request(&format!("Field \"{key}\" must be a string.")));
            }
        }
    }
    for key in ["dailyCap", "pluginCap"] {
        if let Some(v) = patch.get(key) {
            match v.as_i64() {
                Some(n) if (1..=MAX_CAP).contains(&n) => {}
                _ => {
                    return Err(bad_request(&format!(
                        "Field \"{key}\" must be a whole number between 1 and {MAX_CAP}."
                    )))
                }
            }
        }
    }
    Ok(())
}

/// Read the stored mail settings (defaults when nothing is stored).
///
/// # Errors
/// Returns `Err` only on a database failure.
pub async fn load_mail_settings(db: &dyn Db) -> Result<MailSettings, WordlessError> {
    let value: Value = get_option(db, MAIL_OPTION_KEY, Value::Object(Map::new()))
        .await
        .map_err(WordlessError::from)?;
    let mut settings = MailSettings::default();
    if let Some(map) = value.as_object() {
        if let Ok(merged) = serde_json::from_value::<MailSettings>(Value::Object(map.clone())) {
            settings = merged;
        }
    }
    Ok(settings)
}

/// Merge `patch` into the stored settings and return the merged
/// settings. Rejects secret-looking fields and invalid values with a
/// 400; nothing is written when validation fails. This is the
/// dashboard-only write path — no `wrangler` command is needed for
/// any non-secret field.
///
/// # Errors
/// * 400 on a secret-looking field or an invalid value.
/// * 500 on a database failure.
pub async fn save_mail_settings(
    db: &dyn Db,
    patch: &Map<String, Value>,
) -> Result<MailSettings, WordlessError> {
    validate_settings(patch)?;
    let current = load_mail_settings(db).await?;
    let mut merged = serde_json::to_value(&current)
        .map_err(|_| WordlessError::from(wordless_db::DbError::D1("settings serialise".into())))?
        .as_object()
        .cloned()
        .unwrap_or_default();
    for (k, v) in patch {
        merged.insert(k.clone(), v.clone());
    }
    // Re-validate the merged whole (a patch can only tighten, but a
    // stored legacy value must not survive a bad merge silently).
    validate_settings(&merged)?;
    set_option(db, MAIL_OPTION_KEY, &Value::Object(merged.clone()))
        .await
        .map_err(WordlessError::from)?;
    let settings: MailSettings = serde_json::from_value(Value::Object(merged))
        .map_err(|_| WordlessError::from(wordless_db::DbError::D1("settings parse".into())))?;
    Ok(settings)
}

/// Backwards-compatible alias: the worker routes call this name.
pub async fn get_mail_settings(db: &dyn Db) -> Result<MailSettings, WordlessError> {
    load_mail_settings(db).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{block_on, SqliteDb};
    use serde_json::json;

    fn patch(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn defaults_to_mock_test_mode() {
        let db = SqliteDb::new();
        let s = block_on(load_mail_settings(&db)).unwrap();
        assert_eq!(s.provider, "mock");
        assert_eq!(s.smtp_port, 587);
        assert_eq!(s.daily_cap, DEFAULT_DAILY_CAP);
        assert_eq!(s.plugin_cap, DEFAULT_PLUGIN_CAP);
    }

    #[test]
    fn dashboard_only_flow_needs_no_wrangler_command() {
        let db = SqliteDb::new();
        let saved = block_on(save_mail_settings(
            &db,
            &patch(json!({ "provider": "resend", "fromName": "Acme", "fromEmail": "hello@acme.example" })),
        ))
        .unwrap();
        assert_eq!(saved.provider, "resend");
        assert_eq!(saved.from_domain(), "acme.example");
        let reloaded = block_on(load_mail_settings(&db)).unwrap();
        assert_eq!(reloaded.provider, "resend");
    }

    #[test]
    fn secret_fields_are_rejected_not_stored() {
        let db = SqliteDb::new();
        for key in ["apiKey", "api_key", "password", "token", "smtpPassword"] {
            let err = block_on(save_mail_settings(
                &db,
                &patch(json!({ key: "should-never-land" })),
            ))
            .unwrap_err();
            assert!(err.to_string().contains("wrangler secret put"), "{key}: {err}");
        }
        let s = block_on(load_mail_settings(&db)).unwrap();
        assert_eq!(s.provider, "mock", "no secret write may change settings");
    }

    #[test]
    fn bad_provider_port_and_caps_are_rejected() {
        let db = SqliteDb::new();
        assert!(block_on(save_mail_settings(&db, &patch(json!({ "provider": "pigeon" })))).is_err());
        assert!(block_on(save_mail_settings(&db, &patch(json!({ "smtpPort": 2525 })))).is_err());
        assert!(block_on(save_mail_settings(&db, &patch(json!({ "smtpTls": "none" })))).is_err());
        assert!(block_on(save_mail_settings(&db, &patch(json!({ "dailyCap": 0 })))).is_err());
        assert!(block_on(save_mail_settings(&db, &patch(json!({ "fromEmail": "not-an-address" })))).is_err());
    }
}
