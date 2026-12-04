//! Outbound HTTP client trait (platform-neutral).
//!
//! Cloudflare Workers have no raw TCP sockets, so the only outbound
//! transport the kernel can offer plugins and kernel services is
//! `fetch()` — one JSON POST with a Bearer <redacted> This trait is the
//! single definition of that surface: `wordless-mail` (the kernel mail
//! service) and `wordless-integrations` (the generic HTTP email
//! provider) both talk to it, and the Worker entry injects the real
//! `worker::Fetch` implementation (`WorkerHttpClient`, in
//! `wordless-integrations`). Native targets inject a fake.
//!
//! Honest limit (carried over from `wordless-integrations`): v1's
//! email provider used a 10 s abort timeout. This trait does not
//! reproduce that timeout — the Workers platform bounds fetch duration
//! itself, and no timer API is wired here yet.

use async_trait::async_trait;
use serde_json::Value;

/// One HTTP response: status code plus the full body as text.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

impl HttpResponse {
    /// True for 2xx statuses.
    pub fn is_ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// A transport failure (DNS, TLS, network, invalid URL, …) — as a
/// plain message, never a secret. Non-2xx HTTP statuses are NOT
/// errors here: they come back as [`HttpResponse`] so the caller can
/// record the outcome (mail records `failed` in the log).
#[derive(Debug, Clone)]
pub struct HttpError(pub String);

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HttpError {}

/// Minimal outbound HTTP surface: one JSON POST with a Bearer <redacted> `?Send` like the `Db` trait (the Workers runtime is single-threaded).
#[async_trait(?Send)]
pub trait HttpClient {
    /// POST `body` as JSON to `url` with
    /// `Authorization: Bearer <bearer_token>` and
    /// `Content-Type: application/json`.
    async fn post_json(
        &self,
        url: &str,
        bearer_token: &str,
        body: &Value,
    ) -> Result<HttpResponse, HttpError>;
}
