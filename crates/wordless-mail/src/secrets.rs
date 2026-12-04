//! Mail secrets — presence only, never values.
//!
//! Secrets live only in Worker secrets (set with
//! `wrangler secret put …` or in the Cloudflare dashboard by an
//! operator). They are read at request time into this struct, used
//! for one provider call, and never written to D1, never returned by
//! any API, never logged. Every status surface reports only
//! `*_set: bool`.
//!
//! Which secret each provider needs:
//!
//! | Provider | Secret env var | Notes |
//! |---|---|---|
//! | Resend / SendGrid / Mailgun / Brevo / Postmark / generic HTTP | `MAIL_API_KEY` (falls back to legacy `EMAIL_API_KEY`) | One key for the one configured provider. |
//! | SMTP (relay path) | `MAIL_SMTP_PASSWORD` | The SMTP password; the relay authenticates to the SMTP host with it. |
//! | Cloudflare Email Sending | `MAIL_CF_API_TOKEN` | Scoped Cloudflare API token (Email Sending). Account id is non-secret config. |

/// Secrets available to the mail service for this request. All
/// fields are `None`/empty when not set.
#[derive(Debug, Clone, Default)]
pub struct MailSecrets {
    /// `MAIL_API_KEY`, falling back to legacy `EMAIL_API_KEY`.
    pub api_key: Option<String>,
    /// `MAIL_SMTP_PASSWORD`.
    pub smtp_password: Option<String>,
    /// `MAIL_CF_API_TOKEN` (Cloudflare Email Sending).
    pub cf_api_token: Option<String>,
}

impl MailSecrets {
    /// True when the value is present and non-empty.
    pub fn has(value: &Option<String>) -> bool {
        value.as_deref().map(|s| !s.is_empty()).unwrap_or(false)
    }

    /// The API key for the named HTTP providers (Resend, SendGrid,
    /// Mailgun, Brevo, Postmark, generic).
    pub fn api_key_present(&self) -> bool {
        Self::has(&self.api_key)
    }

    /// The SMTP password for the relay path.
    pub fn smtp_password_present(&self) -> bool {
        Self::has(&self.smtp_password)
    }

    /// The Cloudflare API token for Email Sending.
    pub fn cf_api_token_present(&self) -> bool {
        Self::has(&self.cf_api_token)
    }
}
