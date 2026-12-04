//! Kernel mail service — WORDLESS v3, Package B (Mail).
//!
//! Mail is a **kernel service**, not per-plugin code. Plugins never
//! talk to SMTP or to a provider API directly: they declare the
//! `mail.send` capability and the templates they use in their
//! manifest (`docs/v3/02-plugin-manifest.md` §5.4 / §11), then call
//! [`service::send_templated`] with `(template, to, data)`. One
//! provider, configured once in Settings > Mail, serves core and
//! every plugin, with the same from-address rules, rate limits and
//! unsubscribe handling.
//!
//! # The honest SMTP position
//!
//! Cloudflare Workers run in V8 isolates with **no raw TCP sockets**,
//! so direct SMTP from the Worker is not possible — no library, no
//! `nodejs_compat` shim, no workaround changes that; a shim only
//! moves the failure from build time to connect time. The SMTP path
//! in this service is therefore a **relay path**: the owner enters
//! their SMTP host/port/TLS/credentials, and the Worker sends through
//! an HTTP-to-SMTP relay (`relay_url`) — either the owner's own tiny
//! relay, or Cloudflare Email Sending (public beta since April 2026),
//! which exposes an HTTPS REST endpoint and a Workers `send_email`
//! binding. With no relay configured, the SMTP provider reports
//! `Failed` with the exact reason and never pretends to send. The
//! recommended production path is a named HTTP API provider
//! (Resend, SendGrid, Mailgun, Brevo, Postmark), which the Worker
//! calls with `fetch()` directly.
//!
//! # Secrets
//!
//! Secrets (API keys, SMTP passwords, Cloudflare API tokens) live
//! **only** in Worker secrets (`wrangler secret put MAIL_API_KEY` /
//! `MAIL_SMTP_PASSWORD` / `MAIL_CF_API_TOKEN`), read at request time
//! through [`MailSecrets`]. They are never stored in D1, never
//! returned by any API, never logged. The dashboard can only report
//! *whether* a secret is set. Whether the dashboard should ever be
//! able to provision a secret itself is an **open decision** recorded
//! in `docs/v3/MAIL-COMPLETION.md` — v3.0 does not pretend it works.
//!
//! # Queue, retries, caps — no new cron trigger
//!
//! The account is at 5/5 free cron triggers, so mail adds none.
//! Retries ride (a) the existing 5-minute scheduled-post sweep in
//! the main Worker, which also drains due mail (`process_due`), and
//! (b) an on-demand `POST /api/mail/retry-due` from the dashboard.
//! A failed send never fails the action that triggered it: the mail
//! is queued with its error and shown in Mail, not as a broken
//! checkout/admission/comment.
//!
//! # Modules
//!
//! * [`settings`] — the one provider configuration (non-secret fields
//!   only, stored in `wp_options` `wl_mail`).
//! * [`providers`] — provider kinds, endpoints, payload shapes, and
//!   error classification (wrong key, wrong port, DNS, …).
//! * [`templates`] — the 17 shared templates (Core / Edu / Market /
//!   Socio) with variables, branding, and plain-text fallback.
//! * [`service`] — `send_templated`, the queue, retry with backoff,
//!   caps, test send, and the live status.
//! * [`log`] — searchable queue + log reads for the dashboard.
//! * [`dns`] — SPF/DKIM/DMARC guidance for the from-domain.
//! * [`secrets`] — [`MailSecrets`], presence-only secret handling.

pub mod dns;
pub mod log;
pub mod providers;
pub mod secrets;
pub mod service;
pub mod settings;
pub mod templates;
/// Kernel 3: one notification-channel interface for Mail, SMS
/// (Termii, designed) and WhatsApp (designed).
pub mod channel;

#[cfg(test)]
mod test_support;

pub use dns::{dns_guidance, DnsGuidance, DnsRecord};
pub use log::{list_mail_log, list_queue, MailLogEntry, MailLogPage, QueueEntry, QueuePage};
pub use providers::{classify_error, ApiProvider, ProviderKind};
pub use secrets::MailSecrets;
pub use service::{
    mail_status, process_due, retry_queued, send_raw, send_templated, send_test, site_branding,
    MailStatus, QueueOutcome, SendOutcome, SendRequest,
};
pub use settings::{
    get_mail_settings, load_mail_settings, save_mail_settings, MailSettings, MAIL_OPTION_KEY,
};
pub use templates::{render_template, template_ids, MailTemplate, ALL_TEMPLATES};
