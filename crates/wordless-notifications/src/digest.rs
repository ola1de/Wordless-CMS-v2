//! Email digest via the kernel Mail service.
//!
//! One mail (`core.notification-digest`) listing every unread
//! notification that has not been digested yet. The digest is sent
//! to the site admin address the caller resolves (the worker reads
//! the `admin_email` option, same as the comment notification).
//! Items are marked `digest_sent_at` only once the mail is in the
//! Mail queue — a send that fails before queueing leaves the items
//! for the next digest, so nothing is silently lost.

use serde::Serialize;
use std::collections::HashMap;
use wordless_db::{Db, Param};
use wordless_kernel::error::WordlessError;
use wordless_kernel::http::HttpClient;
use wordless_kernel::time::now_iso;
use wordless_mail::{MailSecrets, SendOutcome, SendRequest};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigestOutcome {
    /// How many unread items the digest listed.
    pub items: i64,
    /// The Mail outcome (delivered / queued / error).
    pub mail: SendOutcome,
}

/// Queue the digest mail for this site's unread, never-digested
/// notifications. Returns `Ok(None)` when there is nothing unread
/// to digest — no empty mail is ever sent. The caller supplies the
/// admin address, site name and site URL (branding); the mail goes
/// through the kernel service with the `core` plugin slug, so the
/// per-plugin cap that applies is core's.
pub async fn queue_digest(
    db: &dyn Db,
    secrets: &MailSecrets,
    http: &dyn HttpClient,
    site_id: i64,
    to: &str,
    site_name: &str,
    site_url: &str,
) -> Result<Option<DigestOutcome>, WordlessError> {
    let rows = db
        .prepare(
            "SELECT id, kind, title, link, created_at FROM wl_kernel_notifications WHERE site_id = ? AND read_at IS NULL AND digest_sent_at IS NULL ORDER BY created_at DESC, id DESC LIMIT 50",
        )
        .bind(vec![Param::Integer(site_id)])
        .all()
        .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut lines = String::new();
    let mut ids: Vec<i64> = Vec::new();
    for row in &rows {
        use wordless_db::row::{row_int, row_text};
        let id = row_int(row, "id");
        let kind = row_text(row, "kind");
        let title = row_text(row, "title");
        let link = row_text(row, "link");
        let created = row_text(row, "created_at");
        ids.push(id);
        if link.is_empty() {
            lines.push_str(&format!("- [{kind}] {title} ({created})\n"));
        } else {
            lines.push_str(&format!("- [{kind}] {title} ({created}) — {link}\n"));
        }
    }
    let mut data = HashMap::new();
    data.insert("unread_count".to_string(), ids.len().to_string());
    data.insert("digest_lines".to_string(), lines);
    data.insert("dashboard_url".to_string(), format!("{site_url}/admin/#/notifications"));
    let outcome = wordless_mail::send_templated(
        db,
        secrets,
        http,
        &SendRequest {
            site_id,
            plugin_slug: "core".to_string(),
            template_id: "core.notification-digest".to_string(),
            to: to.to_string(),
            data,
            site_name: site_name.to_string(),
            site_url: site_url.to_string(),
        },
    )
    .await?;
    // The mail is in the queue (queued=true on every successful
    // send_templated call, delivered or not) — mark the items
    // digested so the next digest does not repeat them. A failed
    // send (Err) never reaches here, so nothing is lost.
    let now = now_iso();
    for id in &ids {
        db.prepare("UPDATE wl_kernel_notifications SET digest_sent_at = ? WHERE id = ?")
            .bind(vec![Param::Text(now.clone()), Param::Integer(*id)])
            .run()
            .await?;
    }
    Ok(Some(DigestOutcome {
        items: ids.len() as i64,
        mail: outcome,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox::{notify, KIND_FAILED_MAIL, KIND_NEW_ORDER};
    use crate::test_support::{block_on, FakeHttpClient, TestDb};
    use wordless_mail::MailSecrets;

    fn secrets() -> MailSecrets {
        MailSecrets {
            api_key: None,
            smtp_password: None,
            cf_api_token: None,
        }
    }

    #[test]
    fn digest_queues_mail_and_marks_items() {
        let db = TestDb::new();
        block_on(notify(&db, 1, 0, KIND_NEW_ORDER, "Order paid", "Order 12.", "/admin/#/commerce", "order", 12)).unwrap();
        block_on(notify(&db, 1, 0, KIND_FAILED_MAIL, "Mail failed", "401.", "/admin/#/mail", "mail_queue", 1)).unwrap();
        let http = FakeHttpClient::ok();
        let out = block_on(queue_digest(
            &db,
            &secrets(),
            &http,
            1,
            "admin@example.com",
            "Test Site",
            "https://example.com",
        ))
        .unwrap()
        .unwrap();
        assert_eq!(out.items, 2);
        assert!(out.mail.queued);
        // Second digest: nothing left to send.
        assert!(block_on(queue_digest(&db, &secrets(), &http, 1, "admin@example.com", "Test Site", "https://example.com"))
            .unwrap()
            .is_none());
        // The mail body carried both items (mock mode logs it).
        let log = block_on(db.query_one(
            "SELECT body FROM wl_mail_log WHERE template_id = 'core.notification-digest' LIMIT 1", &[],
        ))
        .unwrap()
        .unwrap();
        let body = log.get("body").unwrap().as_str().unwrap().to_string();
        assert!(body.contains("Order paid"));
        assert!(body.contains("Mail failed"));
    }

    #[test]
    fn empty_inbox_sends_nothing() {
        let db = TestDb::new();
        let http = FakeHttpClient::ok();
        assert!(block_on(queue_digest(&db, &secrets(), &http, 1, "a@example.com", "S", "https://example.com"))
            .unwrap()
            .is_none());
        assert_eq!(http.calls(), 0);
    }
}
