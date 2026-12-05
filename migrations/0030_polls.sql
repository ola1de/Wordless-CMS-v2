-- WORDLESS v3 Package B — Polls plugin (the inbuilt Poll gadget).
--
-- Tables (all site-scoped, `site_id` per contract 02-plugin-manifest.md
-- §3.1; `wl_polls_*` prefix):
--   wl_polls_polls          — polls: question, status
--                        draft / published / closed, single vs
--                        multiple choice, allow changing a vote,
--                        results visibility always / after_vote /
--                        after_close, optional end date
--   wl_polls_options        — answer options in display order, with an
--                        optional image URL per option
--   wl_polls_votes          — one row per option a visitor picked.
--                        UNIQUE (site_id, poll_id, voter_key,
--                        option_id) is the double-vote guard: the
--                        database itself refuses a second vote for
--                        the same option. voter_key is
--                        user:<id> | cookie:<token> | ip:<hash> — the
--                        raw IP is never stored
--   wl_polls_results_cache  — cached results per poll, rewritten on
--                        every vote / close / option change, so a
--                        public read is one row, never a recount
--   wl_polls_rate_limits    — soft per-IP rate limit on voting
--                        (10 votes a minute per poll)
-- Additive only.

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
