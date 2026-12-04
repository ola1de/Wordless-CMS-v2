//! Notification channels (Kernel 3) — one interface for Mail, SMS
//! and WhatsApp, so the Edu/Market/Socio plugins notify through a
//! channel, never through a provider.
//!
//! This is the **interface + the Mail implementation**. Mail is the
//! only channel that sends today: `MailChannel` delegates to the
//! existing kernel mail service (`send_templated`), with its caps,
//! queue and log. SMS (Termii) and WhatsApp are **designed here,
//! built later** (P5, see `docs/v3/P5-ROADMAP.md`): their channel
//! structs exist, they describe their own configuration honestly,
//! and `send` returns `channel_not_available` naming the missing
//! piece — they never pretend to send, and no code path can mistake
//! a designed channel for a live one.
//!
//! The rule for every plugin: call `send_notification(channel,
//! envelope)`, never a provider API. A plugin that needs a new
//! channel adds a struct implementing `NotificationChannel` and one
//! registry line — it never touches Mail, Termii or WhatsApp code.
//!
//! An envelope carries a template id, not rendered text: each
//! channel renders the template for its own medium (Mail renders
//! subject + text + HTML; SMS renders the text body only, truncated
//! to the provider limit; WhatsApp renders the text body as a
//! template message). The template list is the kernel's 17 shared
//! templates (`templates.rs`); a channel that cannot render a
//! template fails loudly with the template id named.

use std::collections::HashMap;

use async_trait::async_trait;
use serde::Serialize;
use wordless_db::Db;
use wordless_kernel::error::WordlessError;

use crate::secrets::MailSecrets;
use crate::service::{send_templated, SendRequest};
use crate::settings::load_mail_settings;
use crate::templates::render_template;

/// A channel-agnostic notification: who it is for, which template
/// it uses, and the template variables. `to` is an email address for
/// Mail, a phone number in international format (`+2348031234567`)
/// for SMS/WhatsApp.
#[derive(Debug, Clone)]
pub struct NotificationEnvelope {
    pub site_id: i64,
    pub plugin_slug: String,
    pub template_id: String,
    pub to: String,
    pub data: HashMap<String, String>,
    pub site_name: String,
}

impl NotificationEnvelope {
    pub fn new(
        site_id: i64,
        plugin_slug: impl Into<String>,
        template_id: impl Into<String>,
        to: impl Into<String>,
        site_name: impl Into<String>,
    ) -> Self {
        Self {
            site_id,
            plugin_slug: plugin_slug.into(),
            template_id: template_id.into(),
            to: to.into(),
            data: HashMap::new(),
            site_name: site_name.into(),
        }
    }

    pub fn var(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.data.insert(key.into(), value.into());
        self
    }
}

/// What a channel did with one envelope.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelReceipt {
    pub channel: String,
    pub status: String,
    pub detail: String,
}

/// Whether a channel can send right now. `NotBuilt` is the honest
/// state for a designed-but-unbuilt channel; `NotConfigured` is a
/// built channel with no provider/secret yet.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelStatus {
    pub id: String,
    pub name: String,
    pub state: String,
    pub detail: String,
}

/// Runtime inputs a channel send needs. Mail is the only channel
/// that reads `mail` today; SMS/WhatsApp will read their own
/// provider config from the same struct when they are built (P5).
pub struct ChannelCtx<'a> {
    pub db: &'a dyn Db,
    pub mail_secrets: Option<&'a MailSecrets>,
    pub http: Option<&'a dyn HttpClient>,
}

/// The outbound HTTP client a provider call needs. Re-exported here
/// so channel implementors do not reach into `service.rs`.
pub use wordless_kernel::http::HttpClient;

/// One notification channel. Implementors never see another
/// channel's provider, key or config.
#[async_trait(?Send)]
pub trait NotificationChannel {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    /// Live status for the dashboard. Must never claim a channel is
    /// ready when it cannot send.
    async fn status(&self, ctx: &ChannelCtx<'_>) -> ChannelStatus;
    /// Send one envelope. A failure is a `WordlessError`, never a
    /// silent drop — the caller queues or reports it.
    async fn send(
        &self,
        ctx: &ChannelCtx<'_>,
        envelope: &NotificationEnvelope,
    ) -> Result<ChannelReceipt, WordlessError>;
}

fn not_available(id: &str, detail: &str) -> WordlessError {
    WordlessError::new("channel_not_available", 503, &format!("{id}: {detail}"))
}

// ---------------------------------------------------------------- mail

/// The Mail channel: the kernel mail service behind the channel
/// interface. One configured provider serves every plugin; caps,
/// queue, retry and log are the mail service's, unchanged.
pub struct MailChannel;

#[async_trait(?Send)]
impl NotificationChannel for MailChannel {
    fn id(&self) -> &'static str {
        "mail"
    }

    fn display_name(&self) -> &'static str {
        "Email"
    }

    async fn status(&self, ctx: &ChannelCtx<'_>) -> ChannelStatus {
        let settings = load_mail_settings(ctx.db).await;
        match settings {
            Ok(s) => ChannelStatus {
                id: self.id().to_string(),
                name: self.display_name().to_string(),
                state: "available".to_string(),
                detail: format!("Provider: {}.", s.provider),
            },
            Err(e) => ChannelStatus {
                id: self.id().to_string(),
                name: self.display_name().to_string(),
                state: "not_configured".to_string(),
                detail: format!("Mail settings could not be read: {}.", e.message),
            },
        }
    }

    async fn send(
        &self,
        ctx: &ChannelCtx<'_>,
        envelope: &NotificationEnvelope,
    ) -> Result<ChannelReceipt, WordlessError> {
        let Some(secrets) = ctx.mail_secrets else {
            return Err(not_available(
                "mail",
                "Mail secrets are not available to this request. Set them with wrangler secret put (see Settings > Mail).",
            ));
        };
        let Some(http) = ctx.http else {
            return Err(not_available(
                "mail",
                "No HTTP client is available to this request.",
            ));
        };
        let outcome = send_templated(
            ctx.db,
            secrets,
            http,
            &SendRequest {
                site_id: envelope.site_id,
                plugin_slug: envelope.plugin_slug.clone(),
                template_id: envelope.template_id.clone(),
                to: envelope.to.clone(),
                data: envelope.data.clone(),
                site_name: envelope.site_name.clone(),
                site_url: String::new(),
            },
        )
        .await?;
        let (status, detail) = if outcome.delivered {
            ("sent".to_string(), format!("Accepted by {}.", outcome.provider))
        } else if outcome.queued {
            (
                "queued".to_string(),
                format!(
                    "Queued for retry ({}).",
                    outcome.error.as_deref().unwrap_or("send failed")
                ),
            )
        } else {
            (
                "failed".to_string(),
                outcome.error.unwrap_or_else(|| "Send failed.".to_string()),
            )
        };
        Ok(ChannelReceipt {
            channel: self.id().to_string(),
            status,
            detail,
        })
    }
}

// ---------------------------------------------------------------- SMS

/// SMS via Termii — **designed, not built** (P5). The design, kept
/// with the code so the build cannot drift from it:
/// provider Termii (`https://api.ng.termii.com/api/sms/send`,
/// `api_key` + `to` + `from` + `sms` + `type: plain` +
/// `channel: generic`), sender id from settings, body = the
/// template's rendered text (160-char segments; longer bodies send
/// as concatenated SMS and are charged per segment — the UI must say
/// so before sending). Config: `SMS_TERMII_API_KEY` secret,
/// `sms_sender_id` setting. Until P5 builds it, `send` refuses
/// honestly and `status` says `not_built`.
pub struct SmsChannel;

#[async_trait(?Send)]
impl NotificationChannel for SmsChannel {
    fn id(&self) -> &'static str {
        "sms"
    }

    fn display_name(&self) -> &'static str {
        "SMS (Termii)"
    }

    async fn status(&self, _ctx: &ChannelCtx<'_>) -> ChannelStatus {
        ChannelStatus {
            id: self.id().to_string(),
            name: self.display_name().to_string(),
            state: "not_built".to_string(),
            detail: "SMS via Termii is designed (P5) and not built yet. No SMS is sent.".to_string(),
        }
    }

    async fn send(
        &self,
        _ctx: &ChannelCtx<'_>,
        _envelope: &NotificationEnvelope,
    ) -> Result<ChannelReceipt, WordlessError> {
        Err(not_available(
            "sms",
            "SMS via Termii is designed (P5) and not built yet. No SMS was sent.",
        ))
    }
}

// ---------------------------------------------------------------- WhatsApp

/// WhatsApp notifications — **designed, not built** (P5). The
/// design: WhatsApp Business Cloud API
/// (`https://graph.facebook.com/v21.0/<phone-number-id>/messages`,
/// template messages only — WhatsApp forbids free-form marketing
/// text outside the 24-hour window, so each mail template used here
/// needs an approved WhatsApp template of the same name). Config:
/// `WHATSAPP_TOKEN` + `WHATSAPP_PHONE_NUMBER_ID` secrets. Until P5
/// builds it, `send` refuses honestly and `status` says `not_built`.
pub struct WhatsAppChannel;

#[async_trait(?Send)]
impl NotificationChannel for WhatsAppChannel {
    fn id(&self) -> &'static str {
        "whatsapp"
    }

    fn display_name(&self) -> &'static str {
        "WhatsApp"
    }

    async fn status(&self, _ctx: &ChannelCtx<'_>) -> ChannelStatus {
        ChannelStatus {
            id: self.id().to_string(),
            name: self.display_name().to_string(),
            state: "not_built".to_string(),
            detail: "WhatsApp notifications are designed (P5) and not built yet. No message is sent.".to_string(),
        }
    }

    async fn send(
        &self,
        _ctx: &ChannelCtx<'_>,
        _envelope: &NotificationEnvelope,
    ) -> Result<ChannelReceipt, WordlessError> {
        Err(not_available(
            "whatsapp",
            "WhatsApp notifications are designed (P5) and not built yet. No message was sent.",
        ))
    }
}

// ---------------------------------------------------------------- registry

/// All channels, in dashboard order: the live one first, then the
/// designed ones (so the UI can show what is coming without offering
/// it as if it worked).
pub fn channels() -> Vec<Box<dyn NotificationChannel>> {
    vec![
        Box::new(MailChannel),
        Box::new(SmsChannel),
        Box::new(WhatsAppChannel),
    ]
}

/// Look one channel up by id. Unknown ids are a 400, mirroring the
/// provider registry.
pub fn channel_by_id(id: &str) -> Result<Box<dyn NotificationChannel>, WordlessError> {
    match id {
        "mail" => Ok(Box::new(MailChannel)),
        "sms" => Ok(Box::new(SmsChannel)),
        "whatsapp" => Ok(Box::new(WhatsAppChannel)),
        other => Err(WordlessError::new(
            "bad_request",
            400,
            &format!("Unknown notification channel \"{other}\" (mail, sms, whatsapp)."),
        )),
    }
}

/// Dashboard status for every channel.
pub async fn channel_statuses(
    ctx: &ChannelCtx<'_>,
) -> Result<Vec<ChannelStatus>, WordlessError> {
    let mut out = Vec::new();
    for channel in channels() {
        out.push(channel.status(ctx).await);
    }
    Ok(out)
}

/// Render a template's text body for a non-mail channel (SMS /
/// WhatsApp). Fails loudly on an unknown template or a missing
/// variable — a notification is never sent half-rendered.
pub fn render_text_body(
    template_id: &str,
    data: &HashMap<String, String>,
    site_name: &str,
    site_url: &str,
) -> Result<String, WordlessError> {
    let template = crate::templates::find_template(template_id).ok_or_else(|| {
        WordlessError::new(
            "bad_request",
            400,
            &format!("Unknown mail template \"{template_id}\"."),
        )
    })?;
    let rendered = render_template(template, data.clone(), site_name, site_url).map_err(|e| {
        WordlessError::new("bad_request", 400, &format!("Template \"{template_id}\" could not be rendered: {e}"))
    })?;
    Ok(rendered.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_lists_mail_first_then_designed() {
        let ids: Vec<&str> = channels().iter().map(|c| c.id()).collect();
        assert_eq!(ids, vec!["mail", "sms", "whatsapp"]);
        assert!(channel_by_id("mail").is_ok());
        assert!(channel_by_id("pigeon").is_err());
    }

    #[test]
    fn envelope_builder_shapes() {
        let env = NotificationEnvelope::new(1, "edu", "edu.fee-receipt", "+2348031234567", "My School")
            .var("student_name", "Ada");
        assert_eq!(env.to, "+2348031234567");
        assert_eq!(env.data.get("student_name").unwrap(), "Ada");
    }

    #[test]
    fn render_text_body_needs_a_real_template() {
        let mut data = HashMap::new();
        for (k, v) in [
            ("payer_name", "Ada"),
            ("amount", "₦25,000"),
            ("fee_name", "Tuition"),
            ("student_name", "Ada"),
            ("class_name", "JSS 1"),
            ("reference", "REF-1"),
        ] {
            data.insert(k.to_string(), v.to_string());
        }
        let body = render_text_body("edu.fee-receipt", &data, "My School", "https://example.test")
            .unwrap();
        assert!(body.contains("₦25,000"));
        assert!(render_text_body("nope.nope", &data, "My School", "https://example.test").is_err());
        // A missing variable fails loudly, never half-rendered.
        assert!(render_text_body("edu.fee-receipt", &HashMap::new(), "My School", "https://example.test").is_err());
    }
}
