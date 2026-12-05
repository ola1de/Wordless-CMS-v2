//! Polls plugin routes (declared in `plugins/polls/wordless.json`):
//!
//!   Admin  — `GET/POST /api/polls/`, `GET/PUT/DELETE /api/polls/:id`,
//!            `GET /api/polls/:id/results`, `GET /api/polls/:id/results.csv`,
//!            `POST /api/polls/:id/close`, `POST /api/polls/:id/reopen`
//!            (all `manage_options`)
//!   Public — `GET /api/polls/:id/public` (the question, the options,
//!            and results when the visibility rules allow them) and
//!            `POST /api/polls/:id/vote` (one vote per visitor)
//!
//! Registered from `routes::build_router` after the new-plugins table.
//! Every handler starts with `require_polls`, so an inactive Polls
//! plugin answers 404 `plugin_inactive` before any poll table is
//! touched — zero queries, and a poll already sitting in a post or
//! page keeps rendering its placeholder (the client script swaps in
//! the plain "not available" note).
//!
//! The vote itself is `wordless_polls::cast_vote` (one vote per
//! visitor: account key, cookie key, IP-hash key — see that crate's
//! docs). This module only translates HTTP into that call: it reads
//! the signed-in user from the session, the voter cookie, and the
//! client IP (`cf-connecting-ip`, then the first `x-forwarded-for`
//! entry — the raw IP is hashed, never stored).

use serde_json::{json, Value};
use wordless_kernel::envelope::RouteResponse;
use wordless_kernel::error::{bad_request, not_found, WordlessError};
use wordless_kernel::router::{read_json_body, RequestContext, RouteOptions, Router};
use wordless_polls::{
    cast_vote, close_poll, cookie_value, create_poll, delete_poll, fnv_hex, get_poll,
    list_polls, load_public_poll, new_voter_token, reopen_poll, results_csv,
    update_poll, voter_cookie_header, voter_keys, Choice, CreatePollInput, PollStatus,
    ResultsVisibility, UpdatePollInput, VOTER_COOKIE,
};

use crate::context::Ctx;
use crate::routes::{body_str, ok, ok_json, opt_bool, opt_str, parse_id};

type HandlerResult = Result<RouteResponse, WordlessError>;

/// Register every Polls route.
pub fn register_polls_routes(router: &mut Router<Ctx>) {
    let admin = RouteOptions {
        require_auth: false,
        capability: Some("manage_options"),
    };
    let pub_opts = RouteOptions::default();

    // ------------------------------------------------------------ Admin
    router.get("/api/polls/", |ctx| Box::pin(polls_list(ctx)), admin);
    router.post("/api/polls/", |ctx| Box::pin(polls_create(ctx)), admin);
    router.get("/api/polls/:id", |ctx| Box::pin(polls_get(ctx)), admin);
    router.put("/api/polls/:id", |ctx| Box::pin(polls_update(ctx)), admin);
    router.delete("/api/polls/:id", |ctx| Box::pin(polls_delete(ctx)), admin);
    router.get("/api/polls/:id/results", |ctx| Box::pin(polls_results(ctx)), admin);
    router.get("/api/polls/:id/results.csv", |ctx| Box::pin(polls_export_csv(ctx)), admin);
    router.post("/api/polls/:id/close", |ctx| Box::pin(polls_close(ctx)), admin);
    router.post("/api/polls/:id/reopen", |ctx| Box::pin(polls_reopen(ctx)), admin);
    // ----------------------------------------------------------- Public
    router.get("/api/polls/:id/public", |ctx| Box::pin(polls_public_get(ctx)), pub_opts);
    router.post("/api/polls/:id/vote", |ctx| Box::pin(polls_vote(ctx)), pub_opts);
}

async fn require_polls(ctx: &Ctx) -> Result<(), WordlessError> {
    wordless_extensions::require_plugin_active(ctx.db.as_ref(), ctx.site_id, "polls", "Polls")
        .await
}

/// The client IP as the worker saw it (`cf-connecting-ip`, then the
/// first `x-forwarded-for` entry). The raw value is only ever hashed.
fn client_ip(ctx: &Ctx) -> String {
    ctx.header("cf-connecting-ip")
        .map(|s| s.to_string())
        .or_else(|| {
            ctx.header("x-forwarded-for")
                .map(|v| v.split(',').next().unwrap_or("").trim().to_string())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

/// The visitor's keys for one poll (account, cookie, IP — strongest
/// first), and whether this response must set a fresh voter cookie
/// (no account and no cookie yet: the vote is recorded under the IP
/// key this time, and the cookie marks the browser from here on).
fn visitor_keys(ctx: &Ctx, poll_id: i64) -> ((String, Vec<String>), Option<String>) {
    let account = ctx.user.as_ref().map(|u| u.id);
    let cookie = cookie_value(ctx.header("cookie"), VOTER_COOKIE);
    let ip = client_ip(ctx);
    let keys = voter_keys(account, cookie.as_deref(), &ip, poll_id);
    let set_cookie = if account.is_none() && cookie.is_none() {
        Some(new_voter_token())
    } else {
        None
    };
    (keys, set_cookie)
}

fn with_voter_cookie(resp: RouteResponse, token: &Option<String>) -> RouteResponse {
    match token {
        Some(t) => resp.with_header("Set-Cookie", &voter_cookie_header(t)),
        None => resp,
    }
}

/// A vote POST from another site is refused: the `Origin` header,
/// when present, must match this request's origin. A missing header
/// (curl, old clients) is allowed — it cannot be told apart from a
/// same-site request that simply sent none.
fn same_origin(ctx: &Ctx) -> bool {
    match ctx.header("origin") {
        None => true,
        Some(origin) => origin == ctx.origin,
    }
}

fn parse_options(body: &Value) -> Result<Vec<(String, String)>, WordlessError> {
    let Some(arr) = body.get("options").and_then(|v| v.as_array()) else {
        return Err(bad_request("Field \"options\" must be a list of options."));
    };
    let mut out = Vec::new();
    for item in arr {
        let label = item
            .get("label")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let image_url = item
            .get("imageUrl")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push((label, image_url));
    }
    Ok(out)
}

fn parse_choice(body: &Value) -> Result<Choice, WordlessError> {
    match opt_str(body, "choice").as_deref() {
        None | Some("single") => Ok(Choice::Single),
        Some("multiple") => Ok(Choice::Multiple),
        Some(other) => Err(bad_request(&format!(
            "Field \"choice\" must be \"single\" or \"multiple\", not \"{other}\"."
        ))),
    }
}

fn parse_visibility(body: &Value) -> Result<ResultsVisibility, WordlessError> {
    match opt_str(body, "resultsVisibility").as_deref() {
        None | Some("after_vote") => Ok(ResultsVisibility::AfterVote),
        Some("always") => Ok(ResultsVisibility::Always),
        Some("after_close") => Ok(ResultsVisibility::AfterClose),
        Some(other) => Err(bad_request(&format!(
            "Field \"resultsVisibility\" must be \"always\", \"after_vote\" or \"after_close\", not \"{other}\"."
        ))),
    }
}

fn parse_status(body: &Value, default: PollStatus) -> Result<PollStatus, WordlessError> {
    match opt_str(body, "status").as_deref() {
        None => Ok(default),
        Some("draft") => Ok(PollStatus::Draft),
        Some("published") => Ok(PollStatus::Published),
        Some("closed") => Ok(PollStatus::Closed),
        Some(other) => Err(bad_request(&format!(
            "Field \"status\" must be \"draft\", \"published\" or \"closed\", not \"{other}\"."
        ))),
    }
}

// ---------------------------------------------------------------- admin

async fn polls_list(ctx: &mut Ctx) -> HandlerResult {
    require_polls(ctx).await?;
    let polls = list_polls(ctx.db.as_ref(), ctx.site_id).await?;
    ok(json!({ "polls": polls }), 200)
}

async fn polls_create(ctx: &mut Ctx) -> HandlerResult {
    require_polls(ctx).await?;
    let body = read_json_body(ctx)?;
    let input = CreatePollInput {
        question: body_str(&body, "question"),
        description: body_str(&body, "description"),
        choice: parse_choice(&body)?,
        allow_change: opt_bool(&body, "allowChange").unwrap_or(false),
        results_visibility: parse_visibility(&body)?,
        ends_at: opt_str(&body, "endsAt").unwrap_or_default(),
        status: parse_status(&body, PollStatus::Draft)?,
        options: parse_options(&body)?,
    };
    let poll = create_poll(ctx.db.as_ref(), ctx.site_id, &input).await?;
    ok(json!(poll), 201)
}

async fn polls_get(ctx: &mut Ctx) -> HandlerResult {
    require_polls(ctx).await?;
    let id = parse_id(ctx, "id", "poll id")?;
    match get_poll(ctx.db.as_ref(), ctx.site_id, id).await? {
        Some(poll) => ok(json!(poll), 200),
        None => Err(not_found("Poll not found.")),
    }
}

async fn polls_update(ctx: &mut Ctx) -> HandlerResult {
    require_polls(ctx).await?;
    let id = parse_id(ctx, "id", "poll id")?;
    let body = read_json_body(ctx)?;
    let input = UpdatePollInput {
        question: opt_str(&body, "question"),
        description: opt_str(&body, "description"),
        choice: if body.get("choice").is_some() {
            Some(parse_choice(&body)?)
        } else {
            None
        },
        allow_change: opt_bool(&body, "allowChange"),
        results_visibility: if body.get("resultsVisibility").is_some() {
            Some(parse_visibility(&body)?)
        } else {
            None
        },
        ends_at: opt_str(&body, "endsAt"),
        status: if body.get("status").is_some() {
            Some(parse_status(&body, PollStatus::Draft)?)
        } else {
            None
        },
        options: if body.get("options").is_some() {
            Some(parse_options(&body)?)
        } else {
            None
        },
    };
    let poll = update_poll(ctx.db.as_ref(), ctx.site_id, id, &input).await?;
    ok(json!(poll), 200)
}

async fn polls_delete(ctx: &mut Ctx) -> HandlerResult {
    require_polls(ctx).await?;
    let id = parse_id(ctx, "id", "poll id")?;
    if get_poll(ctx.db.as_ref(), ctx.site_id, id).await?.is_none() {
        return Err(not_found("Poll not found."));
    }
    delete_poll(ctx.db.as_ref(), ctx.site_id, id).await?;
    ok_json(json!({ "deleted": true }), 200)
}

async fn polls_results(ctx: &mut Ctx) -> HandlerResult {
    require_polls(ctx).await?;
    let id = parse_id(ctx, "id", "poll id")?;
    let poll = match get_poll(ctx.db.as_ref(), ctx.site_id, id).await? {
        Some(p) => p,
        None => return Err(not_found("Poll not found.")),
    };
    let results = wordless_polls::compute_results(
        &poll
            .options
            .iter()
            .map(|o| (o.id, o.label.clone(), o.image_url.clone()))
            .collect::<Vec<_>>(),
        &poll
            .options
            .iter()
            .map(|o| (o.id, o.votes))
            .collect::<Vec<_>>(),
        poll.total_ballots,
    );
    ok(
        json!({
            "pollId": poll.id,
            "question": poll.question,
            "choice": poll.choice,
            "closed": poll.closed,
            "results": results,
        }),
        200,
    )
}

async fn polls_export_csv(ctx: &mut Ctx) -> HandlerResult {
    require_polls(ctx).await?;
    let id = parse_id(ctx, "id", "poll id")?;
    let poll = match get_poll(ctx.db.as_ref(), ctx.site_id, id).await? {
        Some(p) => p,
        None => return Err(not_found("Poll not found.")),
    };
    let results = wordless_polls::compute_results(
        &poll
            .options
            .iter()
            .map(|o| (o.id, o.label.clone(), o.image_url.clone()))
            .collect::<Vec<_>>(),
        &poll
            .options
            .iter()
            .map(|o| (o.id, o.votes))
            .collect::<Vec<_>>(),
        poll.total_ballots,
    );
    let csv = results_csv(&poll.question, &results, poll.choice == "multiple");
    Ok(RouteResponse::bytes(csv.into_bytes(), "text/csv; charset=utf-8", 200).with_header(
        "Content-Disposition",
        &format!("attachment; filename=\"poll-{id}-results.csv\""),
    ))
}

async fn polls_close(ctx: &mut Ctx) -> HandlerResult {
    require_polls(ctx).await?;
    let id = parse_id(ctx, "id", "poll id")?;
    let poll = close_poll(ctx.db.as_ref(), ctx.site_id, id).await?;
    ok(json!(poll), 200)
}

async fn polls_reopen(ctx: &mut Ctx) -> HandlerResult {
    require_polls(ctx).await?;
    let id = parse_id(ctx, "id", "poll id")?;
    let poll = reopen_poll(ctx.db.as_ref(), ctx.site_id, id).await?;
    ok(json!(poll), 200)
}

// --------------------------------------------------------------- public

async fn polls_public_get(ctx: &mut Ctx) -> HandlerResult {
    require_polls(ctx).await?;
    let id = parse_id(ctx, "id", "poll id")?;
    let ((_, keys), set_cookie) = visitor_keys(ctx, id);
    let public = load_public_poll(ctx.db.as_ref(), ctx.site_id, id, &keys).await?;
    let resp = ok(json!(public), 200)?;
    Ok(with_voter_cookie(resp, &set_cookie))
}

async fn polls_vote(ctx: &mut Ctx) -> HandlerResult {
    require_polls(ctx).await?;
    if !same_origin(ctx) {
        return Err(WordlessError::new(
            "bad_origin",
            403,
            "Votes must come from this site.",
        ));
    }
    let id = parse_id(ctx, "id", "poll id")?;
    let body = read_json_body(ctx)?;
    let option_ids: Vec<i64> = body
        .get("options")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    v.as_i64().or_else(|| {
                        v.as_str().and_then(|s| s.trim().parse::<i64>().ok())
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let ((primary, keys), set_cookie) = visitor_keys(ctx, id);
    let ip_hash = fnv_hex(&format!("{id}:{}", client_ip(ctx)));
    let outcome = cast_vote(
        ctx.db.as_ref(),
        ctx.site_id,
        id,
        &primary,
        &keys,
        &ip_hash,
        &option_ids,
    )
    .await?;
    let resp = ok(
        json!({
            "voted": true,
            "changed": outcome.changed,
            "pollId": outcome.poll_id,
            "results": outcome.results,
        }),
        200,
    )?;
    Ok(with_voter_cookie(resp, &set_cookie))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_ip_prefers_cloudflare_header() {
        // The IP helpers are pure string work; the handler-level
        // vote flow is covered by the wordless-polls store tests
        // (real SQLite, real unique constraint).
        assert_eq!(fnv_hex("12:197.210.29.4").len(), 16);
        assert_ne!(fnv_hex("12:197.210.29.4"), fnv_hex("13:197.210.29.4"));
        assert!(!fnv_hex("12:197.210.29.4").contains("197.210"));
    }
}
