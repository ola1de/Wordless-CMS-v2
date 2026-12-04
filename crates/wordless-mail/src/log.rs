//! Searchable mail log + queue reads for the dashboard.
//!
//! Two tables, one story: `wl_mail_log` is the append-only record
//! of every outcome (`logged` / `sent` / `failed`, plus the template
//! and plugin that sent it); `wl_mail_queue` is the working queue
//! (`queued` / `sent` / `failed`, with attempts and the next retry
//! time). Both carry `site_id`, so a multisite dashboard filters
//! per site. Searching is by recipient, subject, template, plugin
//! or status — never by secret (there are none in either table).

use serde::Serialize;
use serde_json::Value;
use wordless_db::{query_all, query_one, row::row_int, Db, Param, Row};
use wordless_kernel::WordlessError;

/// One `wl_mail_log` row (wire shape: camelCase).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailLogEntry {
    pub id: i64,
    pub site_id: i64,
    pub provider: String,
    pub plugin_slug: String,
    pub template_id: String,
    pub to_email: String,
    pub subject: String,
    pub body: String,
    pub status: String,
    pub error: String,
    pub created_at: String,
}

/// One page of the mail log.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MailLogPage {
    pub entries: Vec<MailLogEntry>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
    pub total_pages: i64,
}

/// One `wl_mail_queue` row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueEntry {
    pub id: i64,
    pub site_id: i64,
    pub plugin_slug: String,
    pub template_id: String,
    pub to_email: String,
    pub subject: String,
    pub provider: String,
    pub status: String,
    pub attempts: i64,
    pub next_retry_at: String,
    pub last_error: String,
    pub created_at: String,
}

/// One page of the queue.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuePage {
    pub entries: Vec<QueueEntry>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
    pub total_pages: i64,
}

fn row_str(r: &Row, key: &str) -> String {
    r.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

/// List the mail log, newest first. Filters: `q` matches recipient
/// / subject / template (substring), `status` is exact
/// (`logged`/`sent`/`failed`), `plugin` is exact, `site_id` is
/// exact when > 0. `page` ≥ 1, `per_page` 1..=100 (default 20).
///
/// # Errors
/// Returns `Err` only on a database failure.
pub async fn list_mail_log(
    db: &dyn Db,
    q: &str,
    status: &str,
    plugin: &str,
    site_id: i64,
    page: i64,
    per_page: i64,
) -> Result<MailLogPage, WordlessError> {
    let page = page.max(1);
    let per_page = per_page.clamp(1, 100);
    let offset = (page - 1) * per_page;
    let mut where_sql = String::from("WHERE 1=1");
    let mut params: Vec<Param> = Vec::new();
    if !q.trim().is_empty() {
        where_sql.push_str(" AND (to_email LIKE ? OR subject LIKE ? OR template_id LIKE ?)");
        let like = format!("%{}%", q.trim());
        params.push(Param::Text(like.clone()));
        params.push(Param::Text(like.clone()));
        params.push(Param::Text(like));
    }
    if !status.trim().is_empty() {
        where_sql.push_str(" AND status = ?");
        params.push(Param::Text(status.trim().to_string()));
    }
    if !plugin.trim().is_empty() {
        where_sql.push_str(" AND plugin_slug = ?");
        params.push(Param::Text(plugin.trim().to_string()));
    }
    if site_id > 0 {
        where_sql.push_str(" AND site_id = ?");
        params.push(Param::Integer(site_id));
    }
    let total_row: Option<Row> = query_one(
        db,
        &format!("SELECT COUNT(*) AS n FROM wl_mail_log {where_sql}"),
        &params,
    )
    .await
    .map_err(WordlessError::from)?;
    let total = total_row.as_ref().map(|r| row_int(r, "n")).unwrap_or(0);
    let mut list_params = params.clone();
    list_params.push(Param::Integer(per_page));
    list_params.push(Param::Integer(offset));
    let rows: Vec<Row> = query_all(
        db,
        &format!("SELECT * FROM wl_mail_log {where_sql} ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"),
        &list_params,
    )
    .await
    .map_err(WordlessError::from)?;
    let entries = rows
        .iter()
        .map(|r| MailLogEntry {
            id: row_int(r, "id"),
            site_id: row_int(r, "site_id"),
            provider: row_str(r, "provider"),
            plugin_slug: row_str(r, "plugin_slug"),
            template_id: row_str(r, "template_id"),
            to_email: row_str(r, "to_email"),
            subject: row_str(r, "subject"),
            body: row_str(r, "body"),
            status: row_str(r, "status"),
            error: row_str(r, "error"),
            created_at: row_str(r, "created_at"),
        })
        .collect();
    Ok(MailLogPage {
        entries,
        total,
        page,
        per_page,
        total_pages: ((total + per_page - 1) / per_page).max(1),
    })
}

/// List the queue, newest first, with the same filters as the log
/// (status here is `queued`/`sent`/`failed`).
///
/// # Errors
/// Returns `Err` only on a database failure.
pub async fn list_queue(
    db: &dyn Db,
    status: &str,
    plugin: &str,
    site_id: i64,
    page: i64,
    per_page: i64,
) -> Result<QueuePage, WordlessError> {
    let page = page.max(1);
    let per_page = per_page.clamp(1, 100);
    let offset = (page - 1) * per_page;
    let mut where_sql = String::from("WHERE 1=1");
    let mut params: Vec<Param> = Vec::new();
    if !status.trim().is_empty() {
        where_sql.push_str(" AND status = ?");
        params.push(Param::Text(status.trim().to_string()));
    }
    if !plugin.trim().is_empty() {
        where_sql.push_str(" AND plugin_slug = ?");
        params.push(Param::Text(plugin.trim().to_string()));
    }
    if site_id > 0 {
        where_sql.push_str(" AND site_id = ?");
        params.push(Param::Integer(site_id));
    }
    let total_row: Option<Row> = query_one(
        db,
        &format!("SELECT COUNT(*) AS n FROM wl_mail_queue {where_sql}"),
        &params,
    )
    .await
    .map_err(WordlessError::from)?;
    let total = total_row.as_ref().map(|r| row_int(r, "n")).unwrap_or(0);
    let mut list_params = params.clone();
    list_params.push(Param::Integer(per_page));
    list_params.push(Param::Integer(offset));
    let rows: Vec<Row> = query_all(
        db,
        &format!("SELECT * FROM wl_mail_queue {where_sql} ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"),
        &list_params,
    )
    .await
    .map_err(WordlessError::from)?;
    let entries = rows
        .iter()
        .map(|r| QueueEntry {
            id: row_int(r, "id"),
            site_id: row_int(r, "site_id"),
            plugin_slug: row_str(r, "plugin_slug"),
            template_id: row_str(r, "template_id"),
            to_email: row_str(r, "to_email"),
            subject: row_str(r, "subject"),
            provider: row_str(r, "provider"),
            status: row_str(r, "status"),
            attempts: row_int(r, "attempts"),
            next_retry_at: row_str(r, "next_retry_at"),
            last_error: row_str(r, "last_error"),
            created_at: row_str(r, "created_at"),
        })
        .collect();
    Ok(QueuePage {
        entries,
        total,
        page,
        per_page,
        total_pages: ((total + per_page - 1) / per_page).max(1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        service::{send_templated, SendRequest},
        test_support::{block_on, FakeHttpClient, SqliteDb},
    };

    #[test]
    fn log_is_searchable_by_recipient_status_and_plugin() {
        let db = SqliteDb::new();
        let fake = FakeHttpClient::ok();
        for (to, plugin) in [("ada@example.com", "edu"), ("bola@example.com", "market")] {
            let _ = block_on(send_templated(
                &db,
                &crate::MailSecrets::default(),
                &fake,
                &SendRequest {
                    site_id: 1,
                    plugin_slug: plugin.to_string(),
                    template_id: "core.new-user".to_string(),
                    to: to.to_string(),
                    data: [("name".to_string(), "Ada".to_string()), ("username".to_string(), "ada".to_string())]
                        .into_iter()
                        .collect(),
                    site_name: "Site".to_string(),
                    site_url: "https://site.example".to_string(),
                },
            ));
        }
        // Mock mode logs, never sends: both rows are "logged".
        let all = block_on(list_mail_log(&db, "", "", "", 0, 1, 20)).unwrap();
        assert_eq!(all.total, 2);
        let ada = block_on(list_mail_log(&db, "ada@", "", "", 0, 1, 20)).unwrap();
        assert_eq!(ada.total, 1);
        let edu = block_on(list_mail_log(&db, "", "", "edu", 0, 1, 20)).unwrap();
        assert_eq!(edu.total, 1);
        let sent = block_on(list_mail_log(&db, "", "sent", "", 0, 1, 20)).unwrap();
        assert_eq!(sent.total, 0);
        let queue = block_on(list_queue(&db, "logged", "", 0, 1, 20)).unwrap();
        assert_eq!(queue.total, 2, "mock mode records the mail as logged in the queue too");
    }
}
