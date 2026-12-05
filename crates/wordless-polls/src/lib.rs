//! WORDLESS v3 — Polls plugin: the inbuilt Poll gadget.
//!
//! One question, a few answers, one vote per visitor, live results.
//! A poll can be dropped into a page, a post, or any widget area:
//! as a Builder element, a Writer block, a Layout gadget, or a
//! shortcode (`[poll id="12"]`). Every surface uses the same stable
//! type — `poll` — and the same settings shape: one field, `pollId`.
//!
//! # Vote integrity — what is enforced, plainly
//!
//! A vote is tied to visitor keys, stored in `wl_polls_votes` as
//! `voter_key`, with a `UNIQUE (site_id, poll_id, voter_key,
//! option_id)` constraint so the database itself refuses a second
//! vote for the same option. Three signals feed the keys, and the
//! vote check consults ALL of them — a visitor has voted when ANY
//! of their keys has a vote:
//!
//! 1. **Signed-in account** — `user:<id>`. A logged-in visitor votes
//!    once per account, even after clearing cookies or changing
//!    browser. This is the only signal that survives a cookie clear.
//! 2. **Browser cookie** — `cookie:<token>`. Anonymous visitors get a
//!    random 32-hex token in the `wl_poll_voter` cookie (HttpOnly,
//!    SameSite=Lax, one year). Clearing cookies lets them vote again
//!    on its own — which is why the IP key is checked alongside it.
//! 3. **IP hash** — `ip:<hash>`. The hash is FNV-1a over
//!    `poll_id + ":" + ip`, so the same address maps to a different
//!    key on every poll and the raw IP is never stored. People sharing
//!    one address (an office, a campus, a mobile network) share one
//!    vote when the earlier vote was recorded under the IP key —
//!    that is the honest limit of an IP check, and it is why the
//!    cookie comes first.
//!
//! The vote itself is recorded under the strongest key the request
//! carried (account, else cookie, else IP). The check consults all
//! three, so a vote recorded under one key still blocks a later
//! attempt that arrives with a different key (cookie issued after an
//! IP-keyed vote, account signed in after an anonymous vote).
//!
//! Nothing else is tracked: no fingerprinting, no third-party
//! request, no analytics. The cookie and the IP hash exist only to
//! keep one person to one vote.
//!
//! # Results
//!
//! Percentages are per option against total *ballots* (distinct
//! voters), so a multiple-choice poll's percentages can add up to
//! more than 100 — that is correct: each voter picked several
//! answers. A single-choice poll always adds up to 100. Results are
//! cached in `wl_polls_results_cache` and rewritten on every vote,
//! close, or option change, so reading results is one row, never a
//! recount — a poll on a busy page costs the page nothing extra.
//!
//! # When the plugin is off
//!
//! Every route is gated by the lifecycle (`require_plugin_active`):
//! an inactive Polls plugin answers 404 `plugin_inactive` before any
//! poll table is touched. A poll already sitting in a post or page
//! still renders — as a plain note ("This poll is not available
//! right now.") — never a broken block and never an error page.

pub mod identity;
pub mod render;
pub mod results;
pub mod store;
pub mod types;

#[cfg(test)]
mod test_support;

pub use identity::{
    cookie_value, fnv_hex, new_voter_token, voter_cookie_header, voter_key, voter_keys,
    VoterIdentity, VOTER_COOKIE,
};
pub use render::{
    expand_poll_shortcodes, poll_id_from_value, poll_placeholder_html, POLL_SHORTCODE,
};
pub use results::{compute_results, results_csv, OptionResult, PollResults};
pub use store::{
    cast_vote, close_poll, create_poll, delete_poll, get_poll, list_polls,
    load_public_poll, recompute_results_cache, reopen_poll, update_poll,
    CastVoteOutcome, CreatePollInput, PollView, PublicPoll, UpdatePollInput,
};
pub use types::{
    Choice, PollOption, PollStatus, ResultsVisibility, MAX_OPTIONS, MAX_QUESTION_LEN,
    MIN_OPTIONS,
};

/// The stable element / block / gadget type every surface uses.
pub const POLL_TYPE: &str = "poll";

/// The Builder widget settings schema for the `poll` element: one
/// field, `pollId`. The palette endpoint fills `options` with the
/// ids of the site's published polls at serve time (see
/// `routes_p11.rs`); the stored value is the poll id as a string,
/// and the renderers read it back with [`render::poll_id_from_value`].
pub const POLL_WIDGET_SCHEMA_JSON: &str = r#"[{"key":"pollId","label":"Poll (by number — see Polls)","kind":"select","options":[],"placeholder":"Choose a poll"}]"#;

/// The Builder widget registration for the `poll` element
/// (`wl_builder_widgets`): extension slug, type, label, icon
/// (must be in the admin icon set), description, schema.
pub const POLL_WIDGET_LABEL: &str = "Poll";
pub const POLL_WIDGET_ICON: &str = "chart";
pub const POLL_WIDGET_DESCRIPTION: &str =
    "Ask visitors one question and show live results. Pick a poll by its number.";
