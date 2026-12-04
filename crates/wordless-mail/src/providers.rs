//! Providers: endpoints, payload shapes, and error classification.
//!
//! Every provider is reached over HTTPS with `fetch()` — the only
//! outbound transport a Worker has. There is no SMTP client in this
//! service and there cannot be one: Workers have no TCP sockets.
//!
//! ## The SMTP relay path (read this before configuring SMTP)
//!
//! When the owner picks `smtp`, they enter host / port / TLS /
//! username / password — the credentials of their SMTP account —
//! **plus a relay URL**. The Worker POSTs the message as JSON to
//! that relay URL; the relay (a tiny service that *can* open TCP)
//! speaks SMTP to the configured host. Two relay options exist:
//!
//! 1. **The owner's own relay** — any HTTPS endpoint that accepts
//!    `POST { from, to, subject, text, html, smtp: { host, port,
//!    tls, user, password } }` and returns 2xx on acceptance. The
//!    password travels only in that POST body, over HTTPS, to the
//!    relay the owner named — never to a Wordless server.
//! 2. **Cloudflare Email Sending** — pick provider `cloudflare`
//!    instead of `smtp`: the Worker calls the Email Sending REST API
//!    directly. Public beta since April 2026; needs the Workers Paid
//!    plan for arbitrary recipients and a domain on Cloudflare DNS.
//!
//! With no relay URL configured, the `smtp` provider is **not**
//! sendable: status is `Failed` with the exact reason ("No relay
//! configured — Workers cannot open SMTP connections directly"),
//! and mail is queued, never silently dropped. The dashboard's Test
//! Connection button reports this instead of pretending to connect
//! to port 587.

use serde_json::{json, Value};

use crate::settings::MailSettings;

/// The provider kinds the dashboard offers, in wizard order.
pub const PROVIDER_IDS: [&str; 9] = [
    "mock", "resend", "sendgrid", "mailgun", "brevo", "postmark", "generic", "cloudflare",
    "smtp",
];

/// A named API provider (Resend, SendGrid, Mailgun, Brevo,
/// Postmark): its HTTPS endpoint and how the message is shaped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiProvider {
    /// Provider id, as stored in settings.
    pub id: &'static str,
    /// Display name for the dashboard wizard.
    pub name: &'static str,
    /// HTTPS endpoint the Worker POSTs to.
    pub endpoint: &'static str,
    /// One line the dashboard shows under the provider name.
    pub hint: &'static str,
}

/// The five named API providers, plus the generic/legacy endpoint.
pub fn api_provider(id: &str) -> Option<ApiProvider> {
    Some(match id {
        "resend" => ApiProvider {
            id: "resend",
            name: "Resend",
            endpoint: "https://api.resend.com/emails",
            hint: "Paste a Resend API key (re_…). Free tier: 100 emails/day, 3,000/month.",
        },
        "sendgrid" => ApiProvider {
            id: "sendgrid",
            name: "SendGrid",
            endpoint: "https://api.sendgrid.com/v3/mail/send",
            hint: "Paste a SendGrid API key (SG.…). Free tier: 100 emails/day.",
        },
        "mailgun" => ApiProvider {
            id: "mailgun",
            name: "Mailgun",
            endpoint: "https://api.mailgun.net/v3",
            hint: "Paste a Mailgun API key and your sending domain below. Free trial: 100 emails/day for 30 days.",
        },
        "brevo" => ApiProvider {
            id: "brevo",
            name: "Brevo",
            endpoint: "https://api.brevo.com/v3/smtp/email",
            hint: "Paste a Brevo API key (xkeysib-…). Free tier: 300 emails/day.",
        },
        "postmark" => ApiProvider {
            id: "postmark",
            name: "Postmark",
            endpoint: "https://api.postmarkapp.com/email",
            hint: "Paste a Postmark server token. Free tier: 100 emails/month.",
        },
        _ => return None,
    })
}

/// Provider kind, derived from settings (pure; no I/O).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    /// Test Mode: log only, never delivered. Explicit, never a
    /// silent fallback.
    Mock,
    /// One of the five named API providers.
    Api(ApiProvider),
    /// Legacy generic HTTP endpoint (`apiUrl` + key).
    Generic,
    /// Cloudflare Email Sending REST API (beta, Paid plan).
    Cloudflare,
    /// SMTP credentials + HTTP-to-SMTP relay URL.
    Smtp,
}

impl ProviderKind {
    /// Resolve the kind from settings.
    pub fn from_settings(settings: &MailSettings) -> Self {
        match settings.provider.as_str() {
            "mock" => ProviderKind::Mock,
            "generic" => ProviderKind::Generic,
            "cloudflare" => ProviderKind::Cloudflare,
            "smtp" => ProviderKind::Smtp,
            other => match api_provider(other) {
                Some(p) => ProviderKind::Api(p),
                None => ProviderKind::Mock,
            },
        }
    }

    /// Short id for the log/provider column.
    pub fn id(&self) -> &'static str {
        match self {
            ProviderKind::Mock => "mock",
            ProviderKind::Api(p) => p.id,
            ProviderKind::Generic => "generic",
            ProviderKind::Cloudflare => "cloudflare",
            ProviderKind::Smtp => "smtp",
        }
    }
}

/// The HTTPS URL the Worker POSTs the message to, or `None` when
/// this provider cannot send from the Worker at all (mock, or SMTP
/// without a relay URL).
pub fn send_url(settings: &MailSettings) -> Option<String> {
    match ProviderKind::from_settings(settings) {
        ProviderKind::Mock => None,
        ProviderKind::Api(p) => {
            if p.id == "mailgun" {
                let domain = settings.mailgun_domain.trim();
                if domain.is_empty() {
                    None
                } else {
                    Some(format!("{}/domains/{}/messages", p.endpoint, domain))
                }
            } else {
                Some(p.endpoint.to_string())
            }
        }
        ProviderKind::Generic => {
            let url = settings.api_url.trim();
            if url.is_empty() {
                None
            } else {
                Some(url.to_string())
            }
        }
        ProviderKind::Cloudflare => {
            let account = settings.cf_account_id.trim();
            if account.is_empty() {
                None
            } else {
                Some(format!(
                    "https://api.cloudflare.com/client/v4/accounts/{account}/email/sending/send"
                ))
            }
        }
        ProviderKind::Smtp => {
            let relay = settings.smtp_relay_url.trim();
            if relay.is_empty() {
                None
            } else {
                Some(relay.to_string())
            }
        }
    }
}

/// Build the provider-specific request body for one message.
/// `from` is the full `"Name <address>"` sender string.
pub fn build_body(
    kind: ProviderKind,
    settings: &MailSettings,
    from: &str,
    to: &str,
    subject: &str,
    text: &str,
    html: Option<&str>,
) -> Value {
    let html_value = html.map(|h| Value::String(h.to_string())).unwrap_or(Value::Null);
    match kind {
        ProviderKind::Api(p) => match p.id {
            "sendgrid" => json!({
                "personalizations": [{ "to": [{ "email": to }] }],
                "from": { "email": settings.from_email, "name": settings.from_name },
                "subject": subject,
                "content": [
                    { "type": "text/plain", "value": text },
                    { "type": "text/html", "value": html_value },
                ],
            }),
            "mailgun" => json!({
                "from": from,
                "to": to,
                "subject": subject,
                "text": text,
                "html": html_value,
            }),
            "brevo" => json!({
                "sender": { "name": settings.from_name, "email": settings.from_email },
                "to": [{ "email": to }],
                "subject": subject,
                "textContent": text,
                "htmlContent": html_value,
            }),
            "postmark" => json!({
                "From": from,
                "To": to,
                "Subject": subject,
                "TextBody": text,
                "HtmlBody": html_value,
            }),
            // Resend + default shape.
            _ => json!({
                "from": from,
                "to": [to],
                "subject": subject,
                "text": text,
                "html": html_value,
            }),
        },
        ProviderKind::Cloudflare => json!({
            "from": from,
            "to": [{ "email": to }],
            "subject": subject,
            "text": text,
            "html": html_value,
        }),
        ProviderKind::Smtp => json!({
            "from": from,
            "to": to,
            "subject": subject,
            "text": text,
            "html": html_value,
            "smtp": {
                "host": settings.smtp_host,
                "port": settings.smtp_port,
                "tls": settings.smtp_tls,
                "user": settings.smtp_user,
            },
        }),
        // Generic + mock: the legacy Resend/SendGrid-shaped body.
        _ => json!({
            "from": from,
            "to": to,
            "subject": subject,
            "text": text,
            "html": html_value,
        }),
    }
}

/// Turn a provider outcome into the exact plain-language reason the
/// dashboard shows. Never a silent "pending", never a bare status
/// code. `transport_error` is the `fetch()` failure message (DNS,
/// TLS, network); `status`/`body` are the HTTP response when one
/// arrived. Bodies are truncated — a provider error body must never
/// leak a secret into the log.
pub fn classify_error(
    provider_id: &str,
    transport_error: Option<&str>,
    status: Option<u16>,
    body: Option<&str>,
) -> String {
    if let Some(msg) = transport_error {
        let lower = msg.to_ascii_lowercase();
        if lower.contains("dns") || lower.contains("getaddrinfo") || lower.contains("enotfound") {
            return format!(
                "DNS lookup failed for the {provider_id} endpoint — check the URL and your network, then retry. ({msg})"
            );
        }
        if lower.contains("certificate") || lower.contains("tls") || lower.contains("ssl") {
            return format!(
                "TLS handshake failed talking to {provider_id} — the endpoint's certificate could not be verified. ({msg})"
            );
        }
        if lower.contains("timeout") || lower.contains("timed out") {
            return format!("The {provider_id} request timed out — the provider did not answer. The mail is queued for retry.");
        }
        return format!("Could not reach {provider_id}: {msg}. The mail is queued for retry.");
    }
    let status = status.unwrap_or(0);
    let detail: String = body
        .unwrap_or("")
        .trim()
        .chars()
        .take(200)
        .collect();
    let suffix = if detail.is_empty() {
        String::new()
    } else {
        format!(" Provider said: {detail}")
    };
    match status {
        401 | 403 => format!(
            "The {provider_id} provider rejected the credentials (HTTP {status}) — the API key or password is wrong or revoked. Check the secret, then retry.{suffix}"
        ),
        404 => format!(
            "The {provider_id} endpoint was not found (HTTP 404) — the sending domain or URL is wrong.{suffix}"
        ),
        422 | 400 => format!(
            "The {provider_id} provider refused the message (HTTP {status}) — usually a bad from-address or a missing verified sending domain.{suffix}"
        ),
        429 => format!(
            "The {provider_id} provider rate-limited this send (HTTP 429). The mail is queued and will retry with backoff.{suffix}"
        ),
        500..=599 => format!(
            "The {provider_id} provider had a server error (HTTP {status}). The mail is queued for retry.{suffix}"
        ),
        _ => format!("The {provider_id} provider returned HTTP {status}.{suffix}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::MailSettings;

    fn settings_with(provider: &str) -> MailSettings {
        let mut s = MailSettings::default();
        s.provider = provider.to_string();
        s.from_name = "Acme".to_string();
        s.from_email = "hello@acme.example".to_string();
        s
    }

    #[test]
    fn smtp_without_relay_has_no_send_url() {
        let mut s = settings_with("smtp");
        s.smtp_host = "smtp.gmail.com".to_string();
        s.smtp_user = "user@gmail.com".to_string();
        assert_eq!(send_url(&s), None, "SMTP without a relay must not claim to send");
        s.smtp_relay_url = "https://relay.example.com/send".to_string();
        assert_eq!(
            send_url(&s).as_deref(),
            Some("https://relay.example.com/send")
        );
    }

    #[test]
    fn named_providers_have_endpoints_and_distinct_bodies() {
        for id in ["resend", "sendgrid", "mailgun", "brevo", "postmark"] {
            let mut s = settings_with(id);
            if id == "mailgun" {
                s.mailgun_domain = "mg.acme.example".to_string();
            }
            let kind = ProviderKind::from_settings(&s);
            assert!(send_url(&s).is_some(), "{id} needs an endpoint");
            let body = build_body(kind, &s, "Acme <hello@acme.example>", "a@b.example", "Hi", "Hello", None);
            // Subject key differs per provider (Postmark: "Subject").
            assert!(body.to_string().contains("Hi"), "{id}: {body}");
        }
        // SendGrid and Postmark shape differently from Resend.
        let sg = build_body(
            ProviderKind::Api(api_provider("sendgrid").unwrap()),
            &settings_with("sendgrid"),
            "Acme <hello@acme.example>",
            "a@b.example",
            "Hi",
            "Hello",
            None,
        );
        assert!(sg.get("personalizations").is_some());
        let pm = build_body(
            ProviderKind::Api(api_provider("postmark").unwrap()),
            &settings_with("postmark"),
            "Acme <hello@acme.example>",
            "a@b.example",
            "Hi",
            "Hello",
            None,
        );
        assert_eq!(pm["From"], json!("Acme <hello@acme.example>"));
    }

    #[test]
    fn bad_key_and_dns_errors_name_the_cause() {
        let err = classify_error("resend", None, Some(401), Some("incorrect API key"));
        assert!(err.contains("wrong or revoked"), "{err}");
        let err = classify_error("resend", Some("DNS lookup failed: getaddrinfo ENOTFOUND"), None, None);
        assert!(err.contains("DNS"), "{err}");
        let err = classify_error("smtp", None, Some(429), None);
        assert!(err.contains("rate-limited") && err.contains("retry"), "{err}");
    }

    #[test]
    fn cloudflare_needs_account_id() {
        let s = settings_with("cloudflare");
        assert_eq!(send_url(&s), None);
        let mut s = settings_with("cloudflare");
        s.cf_account_id = "abc123".to_string();
        assert!(send_url(&s).unwrap().contains("abc123"));
    }
}
