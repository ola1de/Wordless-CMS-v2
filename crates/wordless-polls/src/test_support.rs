//! Test-only in-memory SQLite `Db` (dev-dependency `rusqlite`).
//!
//! Mirrors the polls schema (migration `0030_polls.sql`) so the
//! vote-integrity tests run against the real constraints —
//! including the `UNIQUE (site_id, poll_id, voter_key, option_id)`
//! that refuses a double vote. Adapted from the
//! `wordless-toggles/src/test_support.rs` pattern.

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

/// The polls tables, exactly as migration `0030_polls.sql` creates
/// them. Keep in sync with that file.
pub const SCHEMA_POLLS: &str = "
CREATE TABLE IF NOT EXISTS wl_polls_polls (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  question TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'published', 'closed')),
  choice TEXT NOT NULL DEFAULT 'single' CHECK (choice IN ('single', 'multiple')),
  allow_change INTEGER NOT NULL DEFAULT 0,
  results_visibility TEXT NOT NULL DEFAULT 'after_vote' CHECK (results_visibility IN ('always', 'after_vote', 'after_close')),
  ends_at TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_polls_polls_site ON wl_polls_polls (site_id, status, created_at);
CREATE TABLE IF NOT EXISTS wl_polls_options (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  poll_id INTEGER NOT NULL,
  label TEXT NOT NULL DEFAULT '',
  image_url TEXT NOT NULL DEFAULT '',
  position INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_polls_options_poll ON wl_polls_options (site_id, poll_id, position);
CREATE TABLE IF NOT EXISTS wl_polls_votes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  poll_id INTEGER NOT NULL,
  option_id INTEGER NOT NULL,
  voter_key TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  UNIQUE (site_id, poll_id, voter_key, option_id)
);
CREATE INDEX IF NOT EXISTS idx_wl_polls_votes_poll ON wl_polls_votes (site_id, poll_id, option_id);
CREATE INDEX IF NOT EXISTS idx_wl_polls_votes_voter ON wl_polls_votes (site_id, poll_id, voter_key);
CREATE TABLE IF NOT EXISTS wl_polls_results_cache (
  site_id INTEGER NOT NULL DEFAULT 1,
  poll_id INTEGER NOT NULL,
  results_json TEXT NOT NULL DEFAULT '{}',
  computed_at TEXT NOT NULL,
  PRIMARY KEY (site_id, poll_id)
);
CREATE TABLE IF NOT EXISTS wl_polls_rate_limits (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  poll_id INTEGER NOT NULL,
  ip_hash TEXT NOT NULL DEFAULT '',
  window_start TEXT NOT NULL DEFAULT '',
  count INTEGER NOT NULL DEFAULT 0,
  UNIQUE (site_id, poll_id, ip_hash, window_start)
);
CREATE INDEX IF NOT EXISTS idx_wl_polls_rate_limits_window ON wl_polls_rate_limits (window_start);
";

pub struct SqliteDb {
    conn: Mutex<Connection>,
}

impl SqliteDb {
    pub fn new() -> Self {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        conn.execute_batch(SCHEMA_POLLS).expect("polls schema");
        Self {
            conn: Mutex::new(conn),
        }
    }

    /// Direct SQL for test setup (seeding rows the code under test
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
    use crate::identity::*;
    use crate::store::*;
    use crate::types::*;

    fn two_options() -> Vec<(String, String)> {
        vec![
            ("Tea".to_string(), String::new()),
            ("Coffee".to_string(), String::new()),
        ]
    }

    fn published_input() -> CreatePollInput {
        CreatePollInput {
            question: "Tea or coffee?".to_string(),
            description: String::new(),
            choice: Choice::Single,
            allow_change: false,
            results_visibility: ResultsVisibility::AfterVote,
            ends_at: String::new(),
            status: PollStatus::Published,
            options: two_options(),
        }
    }

    #[test]
    fn double_vote_blocked_and_unique_constraint_holds() {
        let db = SqliteDb::new();
        block_on(async {
            let poll = create_poll(&db, 1, &published_input()).await.unwrap();
            let (primary, keys) = voter_keys(None, Some("tok-1"), "10.0.0.1", poll.id);
            let first = cast_vote(&db, 1, poll.id, &primary, &keys, "iphash1", &[poll.options[0].id]).await.unwrap();
            assert_eq!(first.results.total_ballots, 1);
            assert!(!first.changed);
            // Same visitor, same poll, different option: refused.
            let err = cast_vote(&db, 1, poll.id, &primary, &keys, "iphash1", &[poll.options[1].id])
                .await
                .unwrap_err();
            assert_eq!(err.code, "already_voted");
            assert_eq!(err.status, 409);
            // The count did not move.
            let view = get_poll(&db, 1, poll.id).await.unwrap().unwrap();
            assert_eq!(view.total_ballots, 1);
            assert_eq!(view.options[0].votes, 1);
            assert_eq!(view.options[1].votes, 0);
            // A different visitor votes fine.
            let (primary2, keys2) = voter_keys(None, Some("tok-2"), "10.0.0.2", poll.id);
            cast_vote(&db, 1, poll.id, &primary2, &keys2, "iphash2", &[poll.options[1].id])
                .await
                .unwrap();
            let view = get_poll(&db, 1, poll.id).await.unwrap().unwrap();
            assert_eq!(view.total_ballots, 2);
        });
    }

    #[test]
    fn change_vote_moves_the_ballot_when_allowed() {
        let db = SqliteDb::new();
        block_on(async {
            let mut input = published_input();
            input.allow_change = true;
            let poll = create_poll(&db, 1, &input).await.unwrap();
            let (primary, keys) = voter_keys(Some(7), None, "10.0.0.1", poll.id);
            cast_vote(&db, 1, poll.id, &primary, &keys, "iphash1", &[poll.options[0].id])
                .await
                .unwrap();
            let second = cast_vote(&db, 1, poll.id, &primary, &keys, "iphash1", &[poll.options[1].id])
                .await
                .unwrap();
            assert!(second.changed);
            let view = get_poll(&db, 1, poll.id).await.unwrap().unwrap();
            assert_eq!(view.total_ballots, 1, "the ballot moved, it was not added twice");
            assert_eq!(view.options[0].votes, 0);
            assert_eq!(view.options[1].votes, 1);
        });
    }

    #[test]
    fn closed_poll_refuses_votes_and_draft_is_invisible() {
        let db = SqliteDb::new();
        block_on(async {
            // Ended yesterday.
            let mut input = published_input();
            input.ends_at = "2020-01-01".to_string();
            let poll = create_poll(&db, 1, &input).await.unwrap();
            assert!(poll.closed);
            let (primary, keys) = voter_keys(None, Some("tok"), "10.0.0.1", poll.id);
            let err = cast_vote(&db, 1, poll.id, &primary, &keys, "iphash1", &[poll.options[0].id])
                .await
                .unwrap_err();
            assert_eq!(err.code, "poll_closed");
            // A closed poll still shows its (empty) results publicly.
            let public = load_public_poll(&db, 1, poll.id, &keys).await.unwrap();
            assert!(public.results.is_some());
            // A draft is invisible to the public view.
            let mut draft = published_input();
            draft.status = PollStatus::Draft;
            let draft = create_poll(&db, 1, &draft).await.unwrap();
            let err = load_public_poll(&db, 1, draft.id, &keys).await.unwrap_err();
            assert_eq!(err.code, "not_found");
            let err = cast_vote(&db, 1, draft.id, &primary, &keys, "iphash1", &[draft.options[0].id])
                .await
                .unwrap_err();
            assert_eq!(err.code, "not_found");
        });
    }

    #[test]
    fn multiple_choice_takes_several_options_and_single_refuses_two() {
        let db = SqliteDb::new();
        block_on(async {
            let mut input = published_input();
            input.choice = Choice::Multiple;
            input.options = vec![
                ("A".to_string(), String::new()),
                ("B".to_string(), String::new()),
                ("C".to_string(), String::new()),
            ];
            let poll = create_poll(&db, 1, &input).await.unwrap();
            let (primary, keys) = voter_keys(None, Some("tok"), "10.0.0.1", poll.id);
            let out = cast_vote(
                &db,
                1,
                poll.id,
                &primary,
                &keys,
                "iphash1",
                &[poll.options[0].id, poll.options[2].id],
            )
            .await
            .unwrap();
            assert_eq!(out.results.total_ballots, 1);
            assert_eq!(out.results.total_votes, 2);
            // Single-choice poll refuses two options.
            let single = create_poll(&db, 1, &published_input()).await.unwrap();
            let (primary, keys) = voter_keys(None, Some("tok"), "10.0.0.1", single.id);
            let err = cast_vote(
                &db,
                1,
                single.id,
                &primary,
                &keys,
                "iphash1",
                &[single.options[0].id, single.options[1].id],
            )
            .await
            .unwrap_err();
            assert_eq!(err.code, "bad_request");
            // Unknown option id is refused.
            let err = cast_vote(&db, 1, single.id, &primary, &keys, "iphash1", &[9999])
                .await
                .unwrap_err();
            assert_eq!(err.code, "bad_request");
        });
    }

    #[test]
    fn results_visibility_rules_hold_for_each_visitor() {
        let db = SqliteDb::new();
        block_on(async {
            // "always": results before voting.
            let mut input = published_input();
            input.results_visibility = ResultsVisibility::Always;
            let always = create_poll(&db, 1, &input).await.unwrap();
            let (_, keys) = voter_keys(None, Some("tok"), "10.0.0.1", always.id);
            let public = load_public_poll(&db, 1, always.id, &keys).await.unwrap();
            assert!(public.results.is_some());
            // "after_vote": hidden until this visitor votes.
            let mut input = published_input();
            input.results_visibility = ResultsVisibility::AfterVote;
            let after = create_poll(&db, 1, &input).await.unwrap();
            let (primary2, keys2) = voter_keys(None, Some("tok"), "10.0.0.1", after.id);
            let before = load_public_poll(&db, 1, after.id, &keys2).await.unwrap();
            assert!(before.results.is_none());
            assert!(!before.has_voted);
            cast_vote(&db, 1, after.id, &primary2, &keys2, "iphash1", &[after.options[0].id])
                .await
                .unwrap();
            let voted = load_public_poll(&db, 1, after.id, &keys2).await.unwrap();
            assert!(voted.results.is_some());
            assert!(voted.has_voted);
            assert_eq!(voted.voted_options, vec![after.options[0].id]);
            // "after_close": hidden while open, shown when closed.
            let mut input = published_input();
            input.results_visibility = ResultsVisibility::AfterClose;
            let late = create_poll(&db, 1, &input).await.unwrap();
            let (_, keys3) = voter_keys(None, Some("tok"), "10.0.0.1", late.id);
            assert!(load_public_poll(&db, 1, late.id, &keys3).await.unwrap().results.is_none());
            close_poll(&db, 1, late.id).await.unwrap();
            assert!(load_public_poll(&db, 1, late.id, &keys3).await.unwrap().results.is_some());
            // Reopen refuses while the end date has passed.
            let mut ended = published_input();
            ended.ends_at = "2020-01-01".to_string();
            let ended = create_poll(&db, 1, &ended).await.unwrap();
            let err = reopen_poll(&db, 1, ended.id).await.unwrap_err();
            assert_eq!(err.code, "bad_request");
        });
    }

    #[test]
    fn vote_under_one_key_blocks_attempts_under_the_other_keys() {
        let db = SqliteDb::new();
        block_on(async {
            let poll = create_poll(&db, 1, &published_input()).await.unwrap();
            // First vote: no cookie, no account — recorded under the
            // IP key. The response sets a cookie for next time.
            let (ip_primary, ip_keys) = voter_keys(None, None, "10.0.0.1", poll.id);
            cast_vote(&db, 1, poll.id, &ip_primary, &ip_keys, "iphash1", &[poll.options[0].id])
                .await
                .unwrap();
            // Same browser, now with a cookie: the IP key still
            // matches, so the second vote is refused.
            let (cookie_primary, cookie_keys) =
                voter_keys(None, Some("fresh-cookie"), "10.0.0.1", poll.id);
            let err = cast_vote(&db, 1, poll.id, &cookie_primary, &cookie_keys, "iphash1", &[poll.options[1].id])
                .await
                .unwrap_err();
            assert_eq!(err.code, "already_voted");
            // Same visitor signs in afterwards: the cookie key still
            // matches, so the account cannot vote again either.
            let (user_primary, user_keys) =
                voter_keys(Some(7), Some("fresh-cookie"), "10.0.0.1", poll.id);
            let err = cast_vote(&db, 1, poll.id, &user_primary, &user_keys, "iphash1", &[poll.options[1].id])
                .await
                .unwrap_err();
            assert_eq!(err.code, "already_voted");
            // A genuinely different visitor (new cookie, new address)
            // votes fine.
            let (other_primary, other_keys) =
                voter_keys(None, Some("someone-else"), "10.0.0.9", poll.id);
            cast_vote(&db, 1, poll.id, &other_primary, &other_keys, "iphash9", &[poll.options[1].id])
                .await
                .unwrap();
            let view = get_poll(&db, 1, poll.id).await.unwrap().unwrap();
            assert_eq!(view.total_ballots, 2);
        });
    }

    #[test]
    fn cached_results_refresh_on_vote_and_option_replace_clears_votes() {
        let db = SqliteDb::new();
        block_on(async {
            let poll = create_poll(&db, 1, &published_input()).await.unwrap();
            // Cache row exists right after creation (zero votes).
            let row = db
                .query_one(
                    "SELECT results_json FROM wl_polls_results_cache WHERE site_id = 1 AND poll_id = ?",
                    &[Param::Integer(poll.id)],
                )
                .await
                .unwrap()
                .unwrap();
            assert!(row["results_json"].as_str().unwrap().contains("\"totalBallots\":0"));
            let (primary, keys) = voter_keys(None, Some("tok"), "10.0.0.1", poll.id);
            cast_vote(&db, 1, poll.id, &primary, &keys, "iphash1", &[poll.options[1].id])
                .await
                .unwrap();
            let row = db
                .query_one(
                    "SELECT results_json FROM wl_polls_results_cache WHERE site_id = 1 AND poll_id = ?",
                    &[Param::Integer(poll.id)],
                )
                .await
                .unwrap()
                .unwrap();
            assert!(row["results_json"].as_str().unwrap().contains("\"totalBallots\":1"));
            // Replacing the options clears the votes (old answers no
            // longer exist) and the cache follows.
            update_poll(
                &db,
                1,
                poll.id,
                &UpdatePollInput {
                    options: Some(vec![
                        ("Red".to_string(), String::new()),
                        ("Blue".to_string(), String::new()),
                    ]),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            let view = get_poll(&db, 1, poll.id).await.unwrap().unwrap();
            assert_eq!(view.total_ballots, 0);
            assert_eq!(view.options[0].label, "Red");
        });
    }
}
