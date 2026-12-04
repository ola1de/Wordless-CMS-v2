//! Test-only in-memory SQLite `Db` + fake HTTP client.
//!
//! Mirrors the D1 schema subset this crate queries: `wp_options`,
//! `wl_mail_log` (migration 0008 + 0019 columns), `wl_mail_queue`
//! (migration 0019). Adapted from the `wordless-integrations`
//! test-support pattern.

use std::{cell::RefCell, sync::Mutex};

use async_trait::async_trait;
use rusqlite::{params_from_iter, Connection};
use serde_json::Value;
use wordless_db::{Db, DbError, Param, Row, RunMeta};
use wordless_kernel::http::{HttpClient, HttpError, HttpResponse};

/// Run an async block on the native test thread.
pub fn block_on<F: std::future::Future>(f: F) -> F::Output {
    futures_executor::block_on(f)
}

fn param_to_rusqlite(p: &Param) -> rusqlite::types::Value {
    match p {
        Param::Null => rusqlite::types::Value::Null,
        Param::Integer(n) => rusqlite::types::Value::Integer(*n),
        Param::Real(f) => rusqlite::types::Value::Real(*f),
        Param::Text(s) => rusqlite::types::Value::Text(s.clone()),
        Param::Blob(b) => rusqlite::types::Value::Blob(b.clone()),
    }
}

fn rusqlite_to_json(v: rusqlite::types::Value) -> Value {
    match v {
        rusqlite::types::Value::Null => Value::Null,
        rusqlite::types::Value::Integer(n) => Value::from(n),
        rusqlite::types::Value::Real(f) => serde_json::Number::from_f64(f)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        rusqlite::types::Value::Text(s) => Value::String(s),
        rusqlite::types::Value::Blob(_) => Value::Null,
    }
}

const SCHEMA: &str = "
CREATE TABLE wp_options (option_id INTEGER PRIMARY KEY AUTOINCREMENT, option_name TEXT NOT NULL DEFAULT '', option_value TEXT NOT NULL DEFAULT '', autoload TEXT NOT NULL DEFAULT 'yes');
CREATE UNIQUE INDEX idx_wp_options_option_name ON wp_options (option_name);
CREATE TABLE wl_mail_log (
  id INTEGER PRIMARY KEY AUTOINCREMENT, site_id INTEGER NOT NULL DEFAULT 1,
  provider TEXT NOT NULL DEFAULT 'mock', plugin_slug TEXT NOT NULL DEFAULT 'core',
  template_id TEXT NOT NULL DEFAULT '', to_email TEXT NOT NULL DEFAULT '',
  subject TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'logged', error TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL);
CREATE INDEX idx_wl_mail_log_created ON wl_mail_log (created_at DESC);
CREATE TABLE wl_mail_queue (
  id INTEGER PRIMARY KEY AUTOINCREMENT, site_id INTEGER NOT NULL DEFAULT 1,
  plugin_slug TEXT NOT NULL DEFAULT 'core', template_id TEXT NOT NULL DEFAULT '',
  to_email TEXT NOT NULL DEFAULT '', subject TEXT NOT NULL DEFAULT '',
  body_text TEXT NOT NULL DEFAULT '', body_html TEXT NOT NULL DEFAULT '',
  from_address TEXT NOT NULL DEFAULT '', provider TEXT NOT NULL DEFAULT 'mock',
  status TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'sent', 'failed', 'logged')),
  attempts INTEGER NOT NULL DEFAULT 0, next_retry_at TEXT NOT NULL DEFAULT '',
  last_error TEXT NOT NULL DEFAULT '', created_at TEXT NOT NULL, updated_at TEXT NOT NULL);
CREATE INDEX idx_wl_mail_queue_due ON wl_mail_queue (status, next_retry_at);
CREATE INDEX idx_wl_mail_queue_site ON wl_mail_queue (site_id, status, created_at);
";

pub struct SqliteDb {
    conn: Mutex<Connection>,
}

impl SqliteDb {
    pub fn new() -> Self {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        conn.execute_batch(SCHEMA).expect("schema");
        Self {
            conn: Mutex::new(conn),
        }
    }
}

#[async_trait(?Send)]
impl Db for SqliteDb {
    fn prepare(&self, sql: &str) -> wordless_db::Statement<'_> {
        wordless_db::Statement::new(self as &dyn Db, sql.to_string())
    }

    async fn query_all(&self, sql: &str, params: &[Param]) -> Result<Vec<Row>, DbError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(sql).map_err(|e| DbError::D1(e.to_string()))?;
        let cols: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
        let rows = stmt
            .query_map(
                params_from_iter(params.iter().map(param_to_rusqlite)),
                |row| {
                    let mut obj = serde_json::Map::new();
                    for (idx, col) in cols.iter().enumerate() {
                        let v: rusqlite::types::Value = row.get(idx)?;
                        obj.insert(col.clone(), rusqlite_to_json(v));
                    }
                    Ok(Value::Object(obj))
                },
            )
            .map_err(|e| DbError::D1(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| DbError::D1(e.to_string()))?);
        }
        Ok(out)
    }

    async fn query_one(&self, sql: &str, params: &[Param]) -> Result<Option<Row>, DbError> {
        let rows = self.query_all(sql, params).await?;
        Ok(rows.into_iter().next())
    }

    async fn exec(&self, sql: &str, params: &[Param]) -> Result<RunMeta, DbError> {
        let conn = self.conn.lock().unwrap();
        let changes = conn
            .execute(sql, params_from_iter(params.iter().map(param_to_rusqlite)))
            .map_err(|e| DbError::D1(e.to_string()))?;
        Ok(RunMeta {
            last_row_id: Some(conn.last_insert_rowid()),
            changes: changes as u64,
        })
    }

    async fn batch(&self, stmts: &[(String, Vec<Param>)]) -> Result<(), DbError> {
        for (sql, params) in stmts {
            self.exec(sql, params).await?;
        }
        Ok(())
    }
}

/// One recorded fake HTTP call.
#[derive(Debug, Clone)]
pub struct FakeHttpCall {
    pub url: String,
    pub bearer: String,
    pub body: Value,
}

/// A fake [`HttpClient`] for tests: returns a fixed status/body and
/// records every call.
pub struct FakeHttpClient {
    status: u16,
    body: String,
    calls: RefCell<Vec<FakeHttpCall>>,
}

impl FakeHttpClient {
    /// Always answers 200 with an empty body.
    pub fn ok() -> Self {
        Self {
            status: 200,
            body: String::new(),
            calls: RefCell::new(Vec::new()),
        }
    }

    /// Always answers with the given non-2xx status and body.
    pub fn failing(status: u16, body: &str) -> Self {
        Self {
            status,
            body: body.to_string(),
            calls: RefCell::new(Vec::new()),
        }
    }

    /// Number of calls made.
    pub fn calls(&self) -> usize {
        self.calls.borrow().len()
    }

    /// The most recent call, if any.
    pub fn last_request(&self) -> Option<FakeHttpCall> {
        self.calls.borrow().last().cloned()
    }
}

#[async_trait(?Send)]
impl HttpClient for FakeHttpClient {
    async fn post_json(
        &self,
        url: &str,
        bearer_token: &str,
        body: &Value,
    ) -> Result<HttpResponse, HttpError> {
        self.calls.borrow_mut().push(FakeHttpCall {
            url: url.to_string(),
            bearer: bearer_token.to_string(),
            body: body.clone(),
        });
        Ok(HttpResponse {
            status: self.status,
            body: self.body.clone(),
        })
    }
}
