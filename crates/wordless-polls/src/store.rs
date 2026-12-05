//! Poll storage: create / read / update / delete, voting, and the
//! cached results. Every function here takes `&dyn Db` and is
//! site-scoped (`site_id` on every query).
//!
//! Two guarantees live here, not in the routes:
//!
//! - **One vote per visitor.** `wl_polls_votes` carries
//!   `UNIQUE (site_id, poll_id, voter_key, option_id)`, and
//!   `cast_vote` checks first and maps a constraint failure to
//!   `already_voted`. A race between the check and the insert still
//!   cannot double-vote — the database refuses the second row.
//! - **Cached results.** `recompute_results_cache` rewrites the one
//!   cached row after every vote, close, reopen, and option change.
//!   Public reads never recount; they read the cached row.
//!
//! A vote also writes a per-IP rate-limit row (10 votes a minute per
//! poll). The limit is a soft guard against scripts, not the
//! integrity guarantee — the unique constraint is.

use serde::{Deserialize, Serialize};
use wordless_db::{
    row::{row_int, row_text},
    Db, Param, Row,
};
use wordless_kernel::{
    error::{bad_request, not_found, WordlessError},
    time::{now_iso, now_ms},
};

use crate::results::{compute_results, PollResults};
use crate::types::{
    validate_ends_at, validate_poll_fields, Choice, PollOption, PollStatus,
    ResultsVisibility,
};

/// Votes allowed per IP, per poll, per minute (soft rate limit).
pub const VOTE_RATE_LIMIT_PER_MINUTE: i64 = 10;

/// A poll with its options, as the admin sees it (counts included).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollView {
    pub id: i64,
    pub question: String,
    pub description: String,
    pub status: String,
    pub choice: String,
    pub allow_change: bool,
    pub results_visibility: String,
    pub ends_at: String,
    pub closed: bool,
    pub options: Vec<PollOptionView>,
    pub total_ballots: i64,
    pub total_votes: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// One option with its current count (admin view).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollOptionView {
    pub id: i64,
    pub label: String,
    pub image_url: String,
    pub position: i64,
    pub votes: i64,
}

/// What a visitor sees: the question, the options (no counts
/// unless the visibility rules allow results), and whether they
/// have already voted.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicPoll {
    pub id: i64,
    pub question: String,
    pub description: String,
    pub choice: String,
    pub allow_change: bool,
    pub results_visibility: String,
    pub ends_at: String,
    pub closed: bool,
    pub options: Vec<PublicOption>,
    /// `None` when the visibility rules hide results from this
    /// visitor right now.
    pub results: Option<PollResults>,
    pub has_voted: bool,
    pub voted_options: Vec<i64>,
    pub total_ballots: i64,
}

/// One option as a visitor sees it (no counts — those live in
/// `results` when visible).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicOption {
    pub id: i64,
    pub label: String,
    pub image_url: String,
}

#[derive(Debug, Clone, Default)]
pub struct CreatePollInput {
    pub question: String,
    pub description: String,
    pub choice: Choice,
    pub allow_change: bool,
    pub results_visibility: ResultsVisibility,
    pub ends_at: String,
    pub status: PollStatus,
    /// `(label, image_url)` in display order.
    pub options: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdatePollInput {
    pub question: Option<String>,
    pub description: Option<String>,
    pub choice: Option<Choice>,
    pub allow_change: Option<bool>,
    pub results_visibility: Option<ResultsVisibility>,
    pub ends_at: Option<String>,
    pub status: Option<PollStatus>,
    /// When `Some`, the option list is replaced wholesale (old
    /// options — and their votes — are removed first).
    pub options: Option<Vec<(String, String)>>,
}

#[derive(Debug, Clone)]
pub struct CastVoteOutcome {
    pub poll_id: i64,
    pub results: PollResults,
    /// True when this vote replaced an earlier one (change allowed).
    pub changed: bool,
}

fn t(row: &Row, k: &str) -> String {
    row_text(row, k)
}

fn ti(row: &Row, k: &str) -> i64 {
    row_int(row, k)
}

/// A poll is closed when its status says so, or when its end date
/// has passed. A bare date (`2027-02-15`) means the end of that day,
/// not the start of it.
pub fn poll_is_closed(status: &str, ends_at: &str) -> bool {
    if status == "closed" {
        return true;
    }
    if ends_at.is_empty() {
        return false;
    }
    let effective_end = if ends_at.len() == 10 {
        format!("{ends_at}T23:59:59Z")
    } else {
        ends_at.to_string()
    };
    now_iso() >= effective_end
}

async fn load_options(
    db: &dyn Db,
    site_id: i64,
    poll_id: i64,
) -> Result<Vec<PollOption>, WordlessError> {
    let rows = db
        .query_all(
            "SELECT * FROM wl_polls_options WHERE site_id = ? AND poll_id = ? ORDER BY position ASC, id ASC",
            &[Param::Integer(site_id), Param::Integer(poll_id)],
        )
        .await?;
    Ok(rows
        .iter()
        .map(|r| PollOption {
            id: ti(r, "id"),
            label: t(r, "label"),
            image_url: t(r, "image_url"),
            position: ti(r, "position"),
        })
        .collect())
}

async fn count_votes(
    db: &dyn Db,
    site_id: i64,
    poll_id: i64,
) -> Result<(Vec<(i64, i64)>, i64), WordlessError> {
    let rows = db
        .query_all(
            "SELECT option_id, COUNT(*) AS c FROM wl_polls_votes WHERE site_id = ? AND poll_id = ? GROUP BY option_id",
            &[Param::Integer(site_id), Param::Integer(poll_id)],
        )
        .await?;
    let counts: Vec<(i64, i64)> = rows.iter().map(|r| (ti(r, "option_id"), ti(r, "c"))).collect();
    let ballots = db
        .query_one(
            "SELECT COUNT(DISTINCT voter_key) AS b FROM wl_polls_votes WHERE site_id = ? AND poll_id = ?",
            &[Param::Integer(site_id), Param::Integer(poll_id)],
        )
        .await?
        .map(|r| ti(&r, "b"))
        .unwrap_or(0);
    Ok((counts, ballots))
}

async fn poll_view(
    db: &dyn Db,
    site_id: i64,
    row: &Row,
) -> Result<PollView, WordlessError> {
    let id = ti(row, "id");
    let options = load_options(db, site_id, id).await?;
    let (counts, total_ballots) = count_votes(db, site_id, id).await?;
    let mut total_votes: i64 = 0;
    let views: Vec<PollOptionView> = options
        .iter()
        .map(|o| {
            let votes = counts
                .iter()
                .find(|(oid, _)| *oid == o.id)
                .map(|(_, c)| *c)
                .unwrap_or(0);
            total_votes += votes;
            PollOptionView {
                id: o.id,
                label: o.label.clone(),
                image_url: o.image_url.clone(),
                position: o.position,
                votes,
            }
        })
        .collect();
    let status = t(row, "status");
    Ok(PollView {
        id,
        question: t(row, "question"),
        description: t(row, "description"),
        status: status.clone(),
        choice: t(row, "choice"),
        allow_change: ti(row, "allow_change") == 1,
        results_visibility: t(row, "results_visibility"),
        ends_at: t(row, "ends_at"),
        closed: poll_is_closed(&status, &t(row, "ends_at")),
        options: views,
        total_ballots,
        total_votes,
        created_at: t(row, "created_at"),
        updated_at: t(row, "updated_at"),
    })
}

pub async fn create_poll(
    db: &dyn Db,
    site_id: i64,
    input: &CreatePollInput,
) -> Result<PollView, WordlessError> {
    let (question, description, options) =
        validate_poll_fields(&input.question, &input.description, &input.options)?;
    let ends_at = validate_ends_at(&input.ends_at)?;
    let now = now_iso();
    let meta = db
        .exec(
            "INSERT INTO wl_polls_polls (site_id, question, description, status, choice, allow_change, results_visibility, ends_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                Param::Integer(site_id),
                Param::Text(question),
                Param::Text(description),
                Param::Text(input.status.as_str().to_string()),
                Param::Text(input.choice.as_str().to_string()),
                Param::Integer(if input.allow_change { 1 } else { 0 }),
                Param::Text(input.results_visibility.as_str().to_string()),
                Param::Text(ends_at),
                Param::Text(now.clone()),
                Param::Text(now),
            ],
        )
        .await?;
    let id = meta.last_row_id.unwrap_or(0);
    insert_options(db, site_id, id, &options).await?;
    recompute_results_cache(db, site_id, id).await?;
    let row = db
        .query_one(
            "SELECT * FROM wl_polls_polls WHERE site_id = ? AND id = ?",
            &[Param::Integer(site_id), Param::Integer(id)],
        )
        .await?
        .ok_or_else(|| WordlessError::new("internal_error", 500, "Poll was created but could not be read back."))?;
    poll_view(db, site_id, &row).await
}

async fn insert_options(
    db: &dyn Db,
    site_id: i64,
    poll_id: i64,
    options: &[(String, String)],
) -> Result<(), WordlessError> {
    let now = now_iso();
    for (pos, (label, image_url)) in options.iter().enumerate() {
        db.exec(
            "INSERT INTO wl_polls_options (site_id, poll_id, label, image_url, position, created_at) VALUES (?, ?, ?, ?, ?, ?)",
            &[
                Param::Integer(site_id),
                Param::Integer(poll_id),
                Param::Text(label.clone()),
                Param::Text(image_url.clone()),
                Param::Integer(pos as i64),
                Param::Text(now.clone()),
            ],
        )
        .await?;
    }
    Ok(())
}

pub async fn get_poll(
    db: &dyn Db,
    site_id: i64,
    id: i64,
) -> Result<Option<PollView>, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_polls_polls WHERE site_id = ? AND id = ?",
            &[Param::Integer(site_id), Param::Integer(id)],
        )
        .await?;
    match row {
        Some(r) => Ok(Some(poll_view(db, site_id, &r).await?)),
        None => Ok(None),
    }
}

pub async fn list_polls(db: &dyn Db, site_id: i64) -> Result<Vec<PollView>, WordlessError> {
    let rows = db
        .query_all(
            "SELECT * FROM wl_polls_polls WHERE site_id = ? ORDER BY created_at DESC, id DESC",
            &[Param::Integer(site_id)],
        )
        .await?;
    let mut out = Vec::new();
    for r in &rows {
        out.push(poll_view(db, site_id, r).await?);
    }
    Ok(out)
}

pub async fn update_poll(
    db: &dyn Db,
    site_id: i64,
    id: i64,
    input: &UpdatePollInput,
) -> Result<PollView, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_polls_polls WHERE site_id = ? AND id = ?",
            &[Param::Integer(site_id), Param::Integer(id)],
        )
        .await?
        .ok_or_else(|| not_found("Poll not found."))?;
    let question = match &input.question {
        Some(q) => {
            let (clean, _, _) = validate_poll_fields(
                q,
                &t(&row, "description"),
                &[("x".to_string(), String::new()), ("y".to_string(), String::new())],
            )?;
            clean
        }
        None => t(&row, "question"),
    };
    let description = match &input.description {
        Some(d) => {
            let (_, clean, _) = validate_poll_fields(
                &t(&row, "question"),
                d,
                &[("x".to_string(), String::new()), ("y".to_string(), String::new())],
            )?;
            clean
        }
        None => t(&row, "description"),
    };
    let ends_at = match &input.ends_at {
        Some(e) => validate_ends_at(e)?,
        None => t(&row, "ends_at"),
    };
    let choice = input
        .choice
        .map(|c| c.as_str().to_string())
        .unwrap_or_else(|| t(&row, "choice"));
    let allow_change = input
        .allow_change
        .map(|b| if b { 1 } else { 0 })
        .unwrap_or_else(|| ti(&row, "allow_change"));
    let visibility = input
        .results_visibility
        .map(|v| v.as_str().to_string())
        .unwrap_or_else(|| t(&row, "results_visibility"));
    let status = input
        .status
        .map(|s| s.as_str().to_string())
        .unwrap_or_else(|| t(&row, "status"));
    // A choice change from multiple to single while votes exist would
    // leave ballots with several options: refuse it plainly.
    if choice == "single" && t(&row, "choice") == "multiple" {
        let (_, ballots) = count_votes(db, site_id, id).await?;
        if ballots > 0 {
            return Err(bad_request(
                "This poll already has votes — it cannot switch from multiple choice to single choice.",
            ));
        }
    }
    let now = now_iso();
    db.exec(
        "UPDATE wl_polls_polls SET question = ?, description = ?, choice = ?, allow_change = ?, results_visibility = ?, ends_at = ?, status = ?, updated_at = ? WHERE site_id = ? AND id = ?",
        &[
            Param::Text(question),
            Param::Text(description),
            Param::Text(choice),
            Param::Integer(allow_change),
            Param::Text(visibility),
            Param::Text(ends_at),
            Param::Text(status),
            Param::Text(now),
            Param::Integer(site_id),
            Param::Integer(id),
        ],
    )
    .await?;
    if let Some(options) = &input.options {
        let (_, _, cleaned) = validate_poll_fields(&t(&row, "question"), "", options)?;
        // Replacing the options removes their votes: the old answers
        // no longer exist. The admin is told this on the Polls page.
        db.exec(
            "DELETE FROM wl_polls_votes WHERE site_id = ? AND poll_id = ?",
            &[Param::Integer(site_id), Param::Integer(id)],
        )
        .await?;
        db.exec(
            "DELETE FROM wl_polls_options WHERE site_id = ? AND poll_id = ?",
            &[Param::Integer(site_id), Param::Integer(id)],
        )
        .await?;
        insert_options(db, site_id, id, &cleaned).await?;
    }
    recompute_results_cache(db, site_id, id).await?;
    let row = db
        .query_one(
            "SELECT * FROM wl_polls_polls WHERE site_id = ? AND id = ?",
            &[Param::Integer(site_id), Param::Integer(id)],
        )
        .await?
        .ok_or_else(|| not_found("Poll not found."))?;
    poll_view(db, site_id, &row).await
}

pub async fn delete_poll(db: &dyn Db, site_id: i64, id: i64) -> Result<(), WordlessError> {
    db.exec(
        "DELETE FROM wl_polls_votes WHERE site_id = ? AND poll_id = ?",
        &[Param::Integer(site_id), Param::Integer(id)],
    )
    .await?;
    db.exec(
        "DELETE FROM wl_polls_options WHERE site_id = ? AND poll_id = ?",
        &[Param::Integer(site_id), Param::Integer(id)],
    )
    .await?;
    db.exec(
        "DELETE FROM wl_polls_results_cache WHERE site_id = ? AND poll_id = ?",
        &[Param::Integer(site_id), Param::Integer(id)],
    )
    .await?;
    db.exec(
        "DELETE FROM wl_polls_polls WHERE site_id = ? AND id = ?",
        &[Param::Integer(site_id), Param::Integer(id)],
    )
    .await?;
    Ok(())
}

pub async fn close_poll(db: &dyn Db, site_id: i64, id: i64) -> Result<PollView, WordlessError> {
    update_poll(
        db,
        site_id,
        id,
        &UpdatePollInput {
            status: Some(PollStatus::Closed),
            ..Default::default()
        },
    )
    .await
}

pub async fn reopen_poll(db: &dyn Db, site_id: i64, id: i64) -> Result<PollView, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_polls_polls WHERE site_id = ? AND id = ?",
            &[Param::Integer(site_id), Param::Integer(id)],
        )
        .await?
        .ok_or_else(|| not_found("Poll not found."))?;
    if poll_is_closed("published", &t(&row, "ends_at")) {
        return Err(bad_request(
            "This poll's end date has passed — extend the end date before reopening it.",
        ));
    }
    update_poll(
        db,
        site_id,
        id,
        &UpdatePollInput {
            status: Some(PollStatus::Published),
            ..Default::default()
        },
    )
    .await
}

/// Recompute the cached results for one poll from the votes table.
/// Called after every vote, close, reopen, and option change — never
/// on read, so a busy poll never recounts on the public page.
pub async fn recompute_results_cache(
    db: &dyn Db,
    site_id: i64,
    poll_id: i64,
) -> Result<PollResults, WordlessError> {
    let options = load_options(db, site_id, poll_id).await?;
    let (counts, total_ballots) = count_votes(db, site_id, poll_id).await?;
    let results = compute_results(
        &options
            .iter()
            .map(|o| (o.id, o.label.clone(), o.image_url.clone()))
            .collect::<Vec<_>>(),
        &counts,
        total_ballots,
    );
    let json = serde_json::to_string(&results).unwrap_or_else(|_| "{}".to_string());
    db.exec(
        "INSERT INTO wl_polls_results_cache (site_id, poll_id, results_json, computed_at) VALUES (?, ?, ?, ?) \
         ON CONFLICT(site_id, poll_id) DO UPDATE SET results_json = excluded.results_json, computed_at = excluded.computed_at",
        &[
            Param::Integer(site_id),
            Param::Integer(poll_id),
            Param::Text(json),
            Param::Text(now_iso()),
        ],
    )
    .await?;
    Ok(results)
}

async fn cached_results(
    db: &dyn Db,
    site_id: i64,
    poll_id: i64,
) -> Result<PollResults, WordlessError> {
    let row = db
        .query_one(
            "SELECT results_json FROM wl_polls_results_cache WHERE site_id = ? AND poll_id = ?",
            &[Param::Integer(site_id), Param::Integer(poll_id)],
        )
        .await?;
    match row {
        Some(r) => Ok(serde_json::from_str(&t(&r, "results_json"))
            .unwrap_or(PollResults {
                options: vec![],
                total_ballots: 0,
                total_votes: 0,
            })),
        // No cache row yet (an old poll, or a cache cleared by hand):
        // recompute once and cache it.
        None => recompute_results_cache(db, site_id, poll_id).await,
    }
}

async fn voted_options_for_keys(
    db: &dyn Db,
    site_id: i64,
    poll_id: i64,
    keys: &[String],
) -> Result<(Vec<i64>, Vec<String>), WordlessError> {
    if keys.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let placeholders = keys.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT option_id, voter_key FROM wl_polls_votes WHERE site_id = ? AND poll_id = ? AND voter_key IN ({placeholders}) ORDER BY option_id ASC"
    );
    let mut params = vec![Param::Integer(site_id), Param::Integer(poll_id)];
    params.extend(keys.iter().map(|k| Param::Text(k.clone())));
    let rows = db.query_all(&sql, &params).await?;
    let mut options: Vec<i64> = Vec::new();
    let mut matched: Vec<String> = Vec::new();
    for r in &rows {
        let oid = ti(r, "option_id");
        if !options.contains(&oid) {
            options.push(oid);
        }
        let key = t(r, "voter_key");
        if !matched.contains(&key) {
            matched.push(key);
        }
    }
    Ok((options, matched))
}

/// The public view of a published poll. Drafts are invisible here
/// (404, same as a missing poll — a draft's question is not public).
/// Results are included only when the visibility rules allow this
/// visitor to see them right now. `keys` are the visitor's keys
/// (account, cookie, IP — strongest first); a vote under ANY of
/// them counts as having voted.
pub async fn load_public_poll(
    db: &dyn Db,
    site_id: i64,
    poll_id: i64,
    keys: &[String],
) -> Result<PublicPoll, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_polls_polls WHERE site_id = ? AND id = ? AND status != 'draft'",
            &[Param::Integer(site_id), Param::Integer(poll_id)],
        )
        .await?
        .ok_or_else(|| not_found("Poll not found."))?;
    let status = t(&row, "status");
    let ends_at = t(&row, "ends_at");
    let closed = poll_is_closed(&status, &ends_at);
    let visibility = t(&row, "results_visibility");
    let options = load_options(db, site_id, poll_id).await?;
    let (voted, _) = voted_options_for_keys(db, site_id, poll_id, keys).await?;
    let has_voted = !voted.is_empty();
    let show_results = closed
        || visibility == "always"
        || (visibility == "after_vote" && has_voted)
        || (visibility == "after_close" && closed);
    let (results, total_ballots) = if show_results {
        let r = cached_results(db, site_id, poll_id).await?;
        let total = r.total_ballots;
        (Some(r), total)
    } else {
        (None, count_votes(db, site_id, poll_id).await?.1)
    };
    Ok(PublicPoll {
        id: poll_id,
        question: t(&row, "question"),
        description: t(&row, "description"),
        choice: t(&row, "choice"),
        allow_change: ti(&row, "allow_change") == 1,
        results_visibility: visibility,
        ends_at,
        closed,
        options: options
            .into_iter()
            .map(|o| PublicOption {
                id: o.id,
                label: o.label,
                image_url: o.image_url,
            })
            .collect(),
        results,
        has_voted,
        voted_options: voted,
        total_ballots,
    })
}

/// Check the soft rate limit: at most
/// [`VOTE_RATE_LIMIT_PER_MINUTE`] votes a minute from one IP hash
/// on one poll. Returns `true` when the vote may proceed.
async fn rate_limit_allows(
    db: &dyn Db,
    site_id: i64,
    poll_id: i64,
    ip_hash: &str,
) -> Result<bool, WordlessError> {
    let window = (now_ms() / 60_000).to_string();
    let row = db
        .query_one(
            "SELECT count FROM wl_polls_rate_limits WHERE site_id = ? AND poll_id = ? AND ip_hash = ? AND window_start = ?",
            &[
                Param::Integer(site_id),
                Param::Integer(poll_id),
                Param::Text(ip_hash.to_string()),
                Param::Text(window.clone()),
            ],
        )
        .await?;
    let count = row.as_ref().map(|r| ti(r, "count")).unwrap_or(0);
    if count >= VOTE_RATE_LIMIT_PER_MINUTE {
        return Ok(false);
    }
    db.exec(
        "INSERT INTO wl_polls_rate_limits (site_id, poll_id, ip_hash, window_start, count) VALUES (?, ?, ?, ?, 1) \
         ON CONFLICT(site_id, poll_id, ip_hash, window_start) DO UPDATE SET count = count + 1",
        &[
            Param::Integer(site_id),
            Param::Integer(poll_id),
            Param::Text(ip_hash.to_string()),
            Param::Text(window),
        ],
    )
    .await?;
    Ok(true)
}

/// Cast a vote. `primary_key` is the key the vote is recorded
/// under (strongest signal: account, else cookie, else IP);
/// `all_keys` is every key the visitor carries — the vote is
/// refused when ANY of them already voted, so a vote recorded under
/// one key still blocks a later attempt that arrives with a
/// different key (a cookie issued after an IP-keyed vote, an account
/// signed in after an anonymous vote). Errors, in plain words:
/// - `poll_not_found` (404) — no such poll, or a draft.
/// - `poll_closed` (400) — voting is over.
/// - `invalid_options` (400) — empty, unknown, duplicated, or (for
///   single choice) more than one option.
/// - `already_voted` (409) — this visitor already voted and the poll
///   does not allow changing a vote. The response still carries the
///   current results so the page can show them.
/// - `rate_limited` (429) — too many votes too fast from one address.
///
/// When the poll allows changing a vote, the old vote is replaced
/// (the ballot moves, it is not added twice).
pub async fn cast_vote(
    db: &dyn Db,
    site_id: i64,
    poll_id: i64,
    primary_key: &str,
    all_keys: &[String],
    ip_hash: &str,
    option_ids: &[i64],
) -> Result<CastVoteOutcome, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_polls_polls WHERE site_id = ? AND id = ? AND status != 'draft'",
            &[Param::Integer(site_id), Param::Integer(poll_id)],
        )
        .await?
        .ok_or_else(|| not_found("Poll not found."))?;
    let status = t(&row, "status");
    if poll_is_closed(&status, &t(&row, "ends_at")) {
        return Err(WordlessError::new(
            "poll_closed",
            400,
            "Voting on this poll is over.",
        ));
    }
    let choice = t(&row, "choice");
    let allow_change = ti(&row, "allow_change") == 1;
    if option_ids.is_empty() {
        return Err(bad_request("Choose at least one option to vote."));
    }
    if choice == "single" && option_ids.len() != 1 {
        return Err(bad_request("This poll takes one answer — pick one option."));
    }
    let options = load_options(db, site_id, poll_id).await?;
    let valid: Vec<i64> = options.iter().map(|o| o.id).collect();
    let mut seen: Vec<i64> = Vec::new();
    for id in option_ids {
        if !valid.contains(id) {
            return Err(bad_request("One of the chosen options does not belong to this poll."));
        }
        if seen.contains(id) {
            return Err(bad_request("Pick each option only once."));
        }
        seen.push(*id);
    }
    if !rate_limit_allows(db, site_id, poll_id, ip_hash).await? {
        return Err(WordlessError::new(
            "rate_limited",
            429,
            "Too many votes too fast — please wait a minute and try again.",
        ));
    }
    let (existing, matched_keys) =
        voted_options_for_keys(db, site_id, poll_id, all_keys).await?;
    if !existing.is_empty() && !allow_change {
        return Err(WordlessError::new(
            "already_voted",
            409,
            "You have already voted on this poll.",
        ));
    }
    let changed = !existing.is_empty();
    if changed {
        // Remove the old ballot wherever it was recorded (it may sit
        // under a different key than today's strongest one).
        let placeholders = matched_keys.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "DELETE FROM wl_polls_votes WHERE site_id = ? AND poll_id = ? AND voter_key IN ({placeholders})"
        );
        let mut params = vec![Param::Integer(site_id), Param::Integer(poll_id)];
        params.extend(matched_keys.iter().map(|k| Param::Text(k.clone())));
        db.exec(&sql, &params).await?;
    }
    let now = now_iso();
    for id in option_ids {
        let inserted = db
            .exec(
                "INSERT INTO wl_polls_votes (site_id, poll_id, option_id, voter_key, created_at) VALUES (?, ?, ?, ?, ?)",
                &[
                    Param::Integer(site_id),
                    Param::Integer(poll_id),
                    Param::Integer(*id),
                    Param::Text(primary_key.to_string()),
                    Param::Text(now.clone()),
                ],
            )
            .await;
        if let Err(e) = inserted {
            // A race with another vote from the same visitor: the
            // unique constraint refused the second row. That is a
            // double vote, not a server error.
            if e.to_string().contains("UNIQUE constraint failed") {
                return Err(WordlessError::new(
                    "already_voted",
                    409,
                    "You have already voted on this poll.",
                ));
            }
            return Err(e.into());
        }
    }
    let results = recompute_results_cache(db, site_id, poll_id).await?;
    Ok(CastVoteOutcome {
        poll_id,
        results,
        changed,
    })
}
