//! Test-only in-memory SQLite `Db`.
//!
//! Mirrors the D1 schema subset this crate queries: `wp_options`,
//! `wl_site_options`, `wl_extension_instances` (status only),
//! `wl_audit_log`. Adapted from the `wordless-mail` test-support
//! pattern.

use std::sync::Mutex;

use async_trait::async_trait;
use rusqlite::{params_from_iter, Connection};
use serde_json::Value;
use wordless_db::{Db, DbError, Param, Row, RunMeta};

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
        rusqlite::types::Value::Real(f) => {
            serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
        }
        rusqlite::types::Value::Text(s) => Value::String(s),
        rusqlite::types::Value::Blob(_) => Value::Null,
    }
}

const SCHEMA: &str = "
CREATE TABLE wp_options (option_id INTEGER PRIMARY KEY AUTOINCREMENT, option_name TEXT NOT NULL DEFAULT '', option_value TEXT NOT NULL DEFAULT '', autoload TEXT NOT NULL DEFAULT 'yes');
CREATE UNIQUE INDEX idx_wp_options_option_name ON wp_options (option_name);
CREATE TABLE wl_site_options (site_id INTEGER NOT NULL, option_name TEXT NOT NULL, option_value TEXT NOT NULL, PRIMARY KEY (site_id, option_name));
CREATE TABLE wl_extension_instances (site_id INTEGER NOT NULL, slug TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'inactive', PRIMARY KEY (site_id, slug));
CREATE TABLE wl_audit_log (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER, action TEXT NOT NULL, object_type TEXT, object_id TEXT, details TEXT, ip_hash TEXT, created_at TEXT NOT NULL);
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

    /// Direct SQL for test setup (seeding rows the crate under test
    /// does not write itself).
    pub fn exec_seed(&self, sql: &str) {
        self.conn
            .lock()
            .unwrap()
            .execute_batch(sql)
            .expect("test seed sql");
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
        let cols: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
        let mut rows = stmt
            .query(params_from_iter(params.iter().map(param_to_rusqlite)))
            .map_err(|e| DbError::D1(e.to_string()))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(|e| DbError::D1(e.to_string()))? {
            let mut map = serde_json::Map::new();
            for (i, col) in cols.iter().enumerate() {
                let v: rusqlite::types::Value =
                    row.get(i).map_err(|e| DbError::D1(e.to_string()))?;
                map.insert(col.clone(), rusqlite_to_json(v));
            }
            out.push(Value::Object(map));
        }
        Ok(out)
    }

    async fn query_one(&self, sql: &str, params: &[Param]) -> Result<Option<Row>, DbError> {
        let mut rows = self.query_all(sql, params).await?;
        Ok(rows.pop())
    }

    async fn exec(&self, sql: &str, params: &[Param]) -> Result<RunMeta, DbError> {
        let conn = self.conn.lock().unwrap();
        let changes = conn
            .execute(sql, params_from_iter(params.iter().map(param_to_rusqlite)))
            .map_err(|e| DbError::D1(e.to_string()))?;
        Ok(RunMeta {
            changes: changes as u64,
            last_row_id: Some(conn.last_insert_rowid()),
        })
    }

    async fn batch(&self, stmts: &[(String, Vec<Param>)]) -> Result<(), DbError> {
        for (sql, params) in stmts {
            self.exec(sql, params).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::{find, grouped, REGISTRY};
    use crate::state::{get_toggle_state, is_enabled, is_plugin_enabled, latest_toggle_changes, reset_toggle, set_toggle, view_toggle, DependencyStatus};
    use std::collections::HashMap;

    fn seeded() -> SqliteDb {
        let db = SqliteDb::new();
        // Site 2 exists as a row the multisite tests would have; the
        // toggles crate only needs the options tables.
        db.exec_seed("INSERT INTO wl_extension_instances (site_id, slug, status) VALUES (1, 'market', 'active'), (1, 'seo', 'inactive'), (2, 'market', 'inactive');");
        db
    }

    #[test]
    fn registry_has_no_duplicate_ids_and_known_groups() {
        let mut seen = HashMap::new();
        for t in REGISTRY {
            assert!(seen.insert(t.id, true).is_none(), "duplicate toggle id {}", t.id);
            assert!(crate::registry::GROUPS.contains(&t.group), "unknown group {} for {}", t.group, t.id);
            assert!(!t.name.is_empty() && !t.description.is_empty() && !t.effect.is_empty());
        }
        assert_eq!(REGISTRY.len(), 18, "catalogue size changed — update the golden fixture too");
    }

    #[test]
    fn registry_matches_golden_fixture() {
        let fixture = std::fs::read_to_string(format!(
            "{}/../../tests/golden/fixtures/toggles.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .expect("golden fixture tests/golden/fixtures/toggles.json must exist");
        let parsed: serde_json::Value =
            serde_json::from_str(&fixture).expect("fixture must be valid JSON");
        let rows = parsed["toggles"].as_array().expect("fixture.toggles must be an array");
        assert_eq!(rows.len(), REGISTRY.len(), "fixture and registry disagree on toggle count");
        for (row, def) in rows.iter().zip(REGISTRY.iter()) {
            assert_eq!(row["id"].as_str().unwrap(), def.id, "fixture order must match registry order");
            assert_eq!(row["default"].as_bool().unwrap(), def.default, "default mismatch for {}", def.id);
            assert_eq!(row["group"].as_str().unwrap(), def.group, "group mismatch for {}", def.id);
            assert_eq!(row["kind"].as_str().unwrap(), match def.kind {
                crate::ToggleKind::Core => "core",
                crate::ToggleKind::Plugin => "plugin",
                crate::ToggleKind::Delegated => "delegated",
            }, "kind mismatch for {}", def.id);
        }
    }

    #[test]
    fn defaults_apply_when_nothing_is_stored() {
        let db = seeded();
        block_on(async {
            assert!(is_enabled(&db, 1, "comments_posts").await);
            assert!(!is_enabled(&db, 1, "maintenance").await);
            assert!(is_enabled(&db, 1, "mail").await);
            assert!(!is_enabled(&db, 1, "registration").await);
            // Plugin toggles are resolved through the lifecycle, not
            // the toggles store — is_enabled stays false for them.
            assert!(is_plugin_enabled(&db, 1, "market").await);
            assert!(!is_plugin_enabled(&db, 1, "seo").await);
            assert!(is_plugin_enabled(&db, 1, "writer").await);
            assert!(!is_enabled(&db, 1, "no_such_toggle").await);
        });
    }

    #[test]
    fn site_value_beats_network_default_beats_catalogue_default() {
        let db = seeded();
        block_on(async {
            let def = find("maintenance").unwrap();
            // Nothing stored: catalogue default (off), source Default.
            let s = get_toggle_state(&db, 2, def).await;
            assert!(!s.enabled && s.source == crate::ToggleSource::Default);
            // Network default on: site 2 inherits it.
            set_toggle(&db, 1, def, true, "network", 7).await.unwrap();
            let s = get_toggle_state(&db, 2, def).await;
            assert!(s.enabled && s.source == crate::ToggleSource::Network);
            assert_eq!(s.changed_by, Some(7));
            // Site override off: the site wins over the network.
            set_toggle(&db, 2, def, false, "site", 9).await.unwrap();
            let s = get_toggle_state(&db, 2, def).await;
            assert!(!s.enabled && s.source == crate::ToggleSource::Site);
            assert_eq!(s.changed_by, Some(9));
            assert!(s.changed_at.is_some());
            // Reset: back to the network default.
            assert!(reset_toggle(&db, 2, def).await.unwrap());
            let s = get_toggle_state(&db, 2, def).await;
            assert!(s.enabled && s.source == crate::ToggleSource::Network);
            // Reset again: nothing to remove.
            assert!(!reset_toggle(&db, 2, def).await.unwrap());
            // Site 1: its site value is the wp_options row.
            set_toggle(&db, 1, def, false, "site", 3).await.unwrap();
            let s = get_toggle_state(&db, 1, def).await;
            assert!(!s.enabled && s.source == crate::ToggleSource::Site);
        });
    }

    #[test]
    fn set_toggle_rejects_a_bad_scope() {
        let db = seeded();
        block_on(async {
            let def = find("mail").unwrap();
            let err = set_toggle(&db, 1, def, false, "everywhere", 1).await.unwrap_err();
            assert_eq!(err.code, "toggle_scope_invalid");
        });
    }

    #[test]
    fn reset_rejects_plugin_and_delegated_toggles() {
        let db = seeded();
        block_on(async {
            let err = reset_toggle(&db, 1, find("plugin_market").unwrap()).await.unwrap_err();
            assert_eq!(err.code, "toggle_reset_unsupported");
            let err = reset_toggle(&db, 1, find("login_back_link").unwrap()).await.unwrap_err();
            assert_eq!(err.code, "toggle_reset_unsupported");
        });
    }

    #[test]
    fn dependencies_evaluate_live() {
        let db = seeded();
        block_on(async {
            let deps = DependencyStatus::default();
            let v = view_toggle(&db, 1, find("comment_notifications").unwrap(), &deps, false, &[]).await;
            assert!(!v.available);
            assert!(v.unavailable_reason.unwrap().contains("Mail configured"));
            let deps = DependencyStatus { mail_configured: true, ..Default::default() };
            let v = view_toggle(&db, 1, find("comment_notifications").unwrap(), &deps, false, &[]).await;
            assert!(v.available);
            assert!(v.unavailable_reason.is_none());
            let v = view_toggle(&db, 1, find("analytics").unwrap(), &deps, false, &[]).await;
            assert!(!v.available);
            assert!(v.unavailable_reason.unwrap().contains("analytics provider"));
            // Writer is locked whatever the dependencies say.
            let v = view_toggle(&db, 1, find("plugin_writer").unwrap(), &deps, true, &[]).await;
            assert!(!v.available);
            assert!(v.unavailable_reason.unwrap().contains("cannot be switched off"));
            assert!(v.enabled);
        });
    }

    #[test]
    fn delegated_toggles_read_the_owning_option() {
        let db = seeded();
        block_on(async {
            // Defaults: social off, back-link on.
            assert!(!is_enabled(&db, 1, "login_social_buttons").await);
            assert!(is_enabled(&db, 1, "login_back_link").await);
            // The owning option, written the way the Login Customiser
            // writes it (JSON boolean), is what the toggle reads.
            crate::state::set_delegated_toggle(&db, 1, find("login_social_buttons").unwrap(), true).await.unwrap();
            assert!(is_enabled(&db, 1, "login_social_buttons").await);
            // Site 2 overrides, site 1 keeps its value.
            crate::state::set_delegated_toggle(&db, 2, find("login_back_link").unwrap(), false).await.unwrap();
            assert!(!is_enabled(&db, 2, "login_back_link").await);
            assert!(is_enabled(&db, 1, "login_back_link").await);
        });
    }

    #[test]
    fn latest_toggle_changes_reads_the_audit_log() {
        let db = seeded();
        db.exec_seed("INSERT INTO wl_audit_log (user_id, action, object_type, object_id, details, created_at) VALUES (7, 'toggle.change', 'toggle', 'mail', 'Mail sending: on → off (site override)', '2026-12-04T10:00:00Z'), (9, 'toggle.change', 'toggle', 'mail', 'Mail sending: off → on (site override)', '2026-12-04T11:00:00Z'), (7, 'post.create', 'post', '12', '', '2026-12-04T12:00:00Z');");
        block_on(async {
            let changes = latest_toggle_changes(&db).await;
            assert_eq!(changes.len(), 1);
            assert_eq!(changes[0].0, "mail");
            assert_eq!(changes[0].1, 9);
            assert_eq!(changes[0].2, "2026-12-04T11:00:00Z");
        });
    }

    #[test]
    fn grouped_covers_every_toggle_once() {
        let groups = grouped();
        let total: usize = groups.iter().map(|(_, ts)| ts.len()).sum();
        assert_eq!(total, REGISTRY.len());
        assert!(groups.iter().any(|(g, _)| *g == "Appearance"));
        assert!(groups.iter().any(|(g, _)| *g == "Plugins"));
    }
}
