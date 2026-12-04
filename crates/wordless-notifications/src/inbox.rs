//! The inbox itself (`wl_kernel_notifications`, migration 0026).

use serde::Serialize;
use wordless_db::row::{row_int, row_opt_text, row_text};
use wordless_db::{Db, Param, Row};
use wordless_kernel::error::WordlessError;
use wordless_kernel::time::now_iso;

/// A comment arrived awaiting moderation.
pub const KIND_COMMENT_MODERATION: &str = "comment_moderation";
/// An order was paid.
pub const KIND_NEW_ORDER: &str = "new_order";
/// A membership payment was verified.
pub const KIND_NEW_SUBSCRIPTION: &str = "new_subscription";
/// A mail failed all retries.
pub const KIND_FAILED_MAIL: &str = "failed_mail";
/// A plugin was activated or updated to a new version.
pub const KIND_PLUGIN_UPDATE: &str = "plugin_update";

/// The five kinds the centre knows. Anything else is refused at
/// write time — a typo in a call site must not invent a kind the
/// dashboard cannot label.
pub const KINDS: [&str; 5] = [
    KIND_COMMENT_MODERATION,
    KIND_NEW_ORDER,
    KIND_NEW_SUBSCRIPTION,
    KIND_FAILED_MAIL,
    KIND_PLUGIN_UPDATE,
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub id: i64,
    pub site_id: i64,
    pub user_id: i64,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub link: String,
    pub object_type: String,
    pub object_id: i64,
    pub read_at: Option<String>,
    pub digest_sent_at: Option<String>,
    pub created_at: String,
}

fn notification_from_row(row: &Row) -> Notification {
    Notification {
        id: row_int(row, "id"),
        site_id: row_int(row, "site_id"),
        user_id: row_int(row, "user_id"),
        kind: row_text(row, "kind"),
        title: row_text(row, "title"),
        body: row_text(row, "body"),
        link: row_text(row, "link"),
        object_type: row_text(row, "object_type"),
        object_id: row_int(row, "object_id"),
        read_at: row_opt_text(row, "read_at"),
        digest_sent_at: row_opt_text(row, "digest_sent_at"),
        created_at: row_text(row, "created_at"),
    }
}

/// Create one notification. `user_id = 0` broadcasts to every admin;
/// a real user id addresses one person. Unknown kinds are refused
/// (400) — the call site must use a real kind. `link` is a dashboard
/// hash path (e.g. `/admin/#/comments`) or empty.
pub async fn notify(
    db: &dyn Db,
    site_id: i64,
    user_id: i64,
    kind: &str,
    title: &str,
    body: &str,
    link: &str,
    object_type: &str,
    object_id: i64,
) -> Result<Notification, WordlessError> {
    if !KINDS.contains(&kind) {
        return Err(WordlessError::new(
            "internal_error",
            400,
            &format!("Unknown notification kind \"{kind}\"."),
        ));
    }
    if title.trim().is_empty() {
        return Err(WordlessError::new(
            "internal_error",
            400,
            "A notification needs a title.",
        ));
    }
    let now = now_iso();
    let meta = db
        .prepare(
            "INSERT INTO wl_kernel_notifications (site_id, user_id, kind, title, body, link, object_type, object_id, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Integer(user_id),
            Param::Text(kind.to_string()),
            Param::Text(title.trim().to_string()),
            Param::Text(body.to_string()),
            Param::Text(link.to_string()),
            Param::Text(object_type.to_string()),
            Param::Integer(object_id),
            Param::Text(now),
        ])
        .run()
        .await?;
    let id = meta.last_row_id.unwrap_or(0);
    let row = db
        .prepare("SELECT * FROM wl_kernel_notifications WHERE id = ? LIMIT 1")
        .bind(vec![Param::Integer(id)])
        .first()
        .await?;
    Ok(row
        .as_ref()
        .map(notification_from_row)
        .expect("notification just inserted"))
}

/// The inbox for one user: broadcast rows (user_id 0) plus rows
/// addressed to them, newest first. `unread_only` filters to
/// `read_at IS NULL`.
pub async fn list_notifications(
    db: &dyn Db,
    site_id: i64,
    user_id: i64,
    unread_only: bool,
    limit: i64,
) -> Result<Vec<Notification>, WordlessError> {
    let sql = if unread_only {
        "SELECT * FROM wl_kernel_notifications WHERE site_id = ? AND (user_id = 0 OR user_id = ?) AND read_at IS NULL ORDER BY created_at DESC, id DESC LIMIT ?"
    } else {
        "SELECT * FROM wl_kernel_notifications WHERE site_id = ? AND (user_id = 0 OR user_id = ?) ORDER BY created_at DESC, id DESC LIMIT ?"
    };
    let rows = db
        .prepare(sql)
        .bind(vec![
            Param::Integer(site_id),
            Param::Integer(user_id),
            Param::Integer(limit),
        ])
        .all()
        .await?;
    Ok(rows.iter().map(notification_from_row).collect())
}

/// Unread count for the inbox badge (broadcast + addressed rows).
pub async fn unread_count(db: &dyn Db, site_id: i64, user_id: i64) -> Result<i64, WordlessError> {
    let row = db
        .prepare(
            "SELECT COUNT(*) AS total FROM wl_kernel_notifications WHERE site_id = ? AND (user_id = 0 OR user_id = ?) AND read_at IS NULL",
        )
        .bind(vec![Param::Integer(site_id), Param::Integer(user_id)])
        .first()
        .await?;
    Ok(row.as_ref().map(|r| row_int(r, "total")).unwrap_or(0))
}

/// Mark one notification read. Only the addressed user (or any
/// admin, for a broadcast row) may mark it — a user cannot mark
/// another user's row read.
pub async fn mark_read(
    db: &dyn Db,
    site_id: i64,
    user_id: i64,
    id: i64,
) -> Result<bool, WordlessError> {
    let now = now_iso();
    let meta = db
        .prepare(
            "UPDATE wl_kernel_notifications SET read_at = ? WHERE id = ? AND site_id = ? AND (user_id = 0 OR user_id = ?) AND read_at IS NULL",
        )
        .bind(vec![
            Param::Text(now),
            Param::Integer(id),
            Param::Integer(site_id),
            Param::Integer(user_id),
        ])
        .run()
        .await?;
    Ok(meta.changes > 0)
}

/// Mark the whole inbox read for one user.
pub async fn mark_all_read(db: &dyn Db, site_id: i64, user_id: i64) -> Result<i64, WordlessError> {
    let now = now_iso();
    let meta = db
        .prepare(
            "UPDATE wl_kernel_notifications SET read_at = ? WHERE site_id = ? AND (user_id = 0 OR user_id = ?) AND read_at IS NULL",
        )
        .bind(vec![
            Param::Text(now),
            Param::Integer(site_id),
            Param::Integer(user_id),
        ])
        .run()
        .await?;
    Ok(meta.changes as i64)
}

/// Notify once per failed mail queue row, for every site that has
/// one. Called by the scheduled sweep after it drains retries (same
/// trigger — no new cron). Returns how many notifications were
/// created across all sites.
pub async fn notify_failed_mail_all(db: &dyn Db) -> Result<i64, WordlessError> {
    let rows = db
        .prepare(
            "SELECT DISTINCT site_id FROM wl_mail_queue WHERE status = 'failed' AND notified = 0",
        )
        .bind(vec![])
        .all()
        .await?;
    let mut total = 0i64;
    for row in &rows {
        total += notify_failed_mail(db, row_int(row, "site_id")).await?;
    }
    Ok(total)
}

/// Notify once per failed mail queue row. Called by the scheduled
/// sweep after it drains retries (same trigger — no new cron). Rows
/// already notified (`notified = 1`) are skipped, so a mail that
/// stays failed does not re-notify every 5 minutes. Returns how many
/// notifications were created.
pub async fn notify_failed_mail(db: &dyn Db, site_id: i64) -> Result<i64, WordlessError> {
    let rows = db
        .prepare(
            "SELECT id, template_id, to_email, last_error FROM wl_mail_queue WHERE site_id = ? AND status = 'failed' AND notified = 0 ORDER BY created_at ASC LIMIT 50",
        )
        .bind(vec![Param::Integer(site_id)])
        .all()
        .await?;
    let mut created = 0i64;
    for row in &rows {
        let queue_id = row_int(row, "id");
        let template_id = row_text(row, "template_id");
        let to_email = row_text(row, "to_email");
        let error = row_text(row, "last_error");
        let title = if template_id.is_empty() {
            format!("Mail to {to_email} failed")
        } else {
            format!("Mail failed: {template_id}")
        };
        let body = if error.is_empty() {
            format!("A mail to {to_email} failed after all retries.")
        } else {
            format!("A mail to {to_email} failed after all retries: {error}")
        };
        notify(
            db,
            site_id,
            0,
            KIND_FAILED_MAIL,
            &title,
            &body,
            "/admin/#/mail",
            "mail_queue",
            queue_id,
        )
        .await?;
        db.prepare("UPDATE wl_mail_queue SET notified = 1 WHERE id = ?")
            .bind(vec![Param::Integer(queue_id)])
            .run()
            .await?;
        created += 1;
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{block_on, TestDb};

    #[test]
    fn inbox_lists_broadcast_plus_own_rows_only() {
        let db = TestDb::new();
        block_on(notify(&db, 1, 0, KIND_NEW_ORDER, "Order paid", "Order 12 paid.", "/admin/#/commerce", "order", 12)).unwrap();
        block_on(notify(&db, 1, 7, KIND_COMMENT_MODERATION, "Comment waiting", "A comment waits.", "/admin/#/comments", "comment", 3)).unwrap();
        block_on(notify(&db, 1, 9, KIND_NEW_ORDER, "Other user", "Not for 7.", "/admin/#/commerce", "order", 13)).unwrap();
        let mine = block_on(list_notifications(&db, 1, 7, false, 50)).unwrap();
        assert_eq!(mine.len(), 2);
        assert_eq!(block_on(unread_count(&db, 1, 7)).unwrap(), 2);
        assert_eq!(block_on(unread_count(&db, 1, 9)).unwrap(), 2);
        // Site 2 sees nothing.
        assert!(block_on(list_notifications(&db, 2, 7, false, 50)).unwrap().is_empty());
    }

    #[test]
    fn mark_read_only_marks_own_or_broadcast() {
        let db = TestDb::new();
        let other = block_on(notify(&db, 1, 9, KIND_NEW_ORDER, "Other", "", "", "order", 1)).unwrap();
        assert!(!block_on(mark_read(&db, 1, 7, other.id)).unwrap());
        assert_eq!(block_on(unread_count(&db, 1, 9)).unwrap(), 1);
        assert!(block_on(mark_read(&db, 1, 9, other.id)).unwrap());
        assert_eq!(block_on(unread_count(&db, 1, 9)).unwrap(), 0);
        // Second mark is a no-op (already read).
        assert!(!block_on(mark_read(&db, 1, 9, other.id)).unwrap());
    }

    #[test]
    fn mark_all_read_marks_everything_unread() {
        let db = TestDb::new();
        block_on(notify(&db, 1, 0, KIND_NEW_ORDER, "A", "", "", "order", 1)).unwrap();
        block_on(notify(&db, 1, 0, KIND_NEW_ORDER, "B", "", "", "order", 2)).unwrap();
        assert_eq!(block_on(mark_all_read(&db, 1, 7)).unwrap(), 2);
        assert_eq!(block_on(unread_count(&db, 1, 7)).unwrap(), 0);
    }

    #[test]
    fn unknown_kind_is_refused() {
        let db = TestDb::new();
        let err = block_on(notify(&db, 1, 0, "surprise", "T", "", "", "", 0)).unwrap_err();
        assert_eq!(err.status, 400);
    }

    #[test]
    fn failed_mail_notifies_once_per_row() {
        let db = TestDb::new();
        block_on(db.exec(
            "INSERT INTO wl_mail_queue (site_id, plugin_slug, template_id, to_email, subject, body_text, body_html, from_address, provider, status, attempts, next_retry_at, last_error, created_at, updated_at, notified) VALUES (1, 'market', 'market.order-confirmation', 'a@example.com', 'S', 'B', '', 'noreply@example.com', 'resend', 'failed', 5, '', '401 wrong key', '2026-12-04T10:00:00.000Z', '2026-12-04T10:00:00.000Z', 0)",
            &[],
        ))
        .unwrap();
        assert_eq!(block_on(notify_failed_mail(&db, 1)).unwrap(), 1);
        assert_eq!(block_on(notify_failed_mail(&db, 1)).unwrap(), 0);
        let list = block_on(list_notifications(&db, 1, 7, false, 10)).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].kind, KIND_FAILED_MAIL);
        assert!(list[0].body.contains("401 wrong key"));
        assert_eq!(list[0].link, "/admin/#/mail");
    }
}
