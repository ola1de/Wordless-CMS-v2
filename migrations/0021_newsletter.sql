-- WORDLESS v3 Package B, new-plugins builder #1 — Newsletter plugin.
--
-- Tables (all site-scoped, `site_id` per contract 02-plugin-manifest.md
-- §3.1; `wl_newsletter_*` prefix):
--   wl_newsletter_lists          — mailing lists (double opt-in on by default)
--   wl_newsletter_subscribers   — one row per (list, email); status
--                                  pending -> confirmed -> unsubscribed
--   wl_newsletter_campaigns     — one send per list, with counts
--   wl_newsletter_opens         — privacy-first open tracking: campaign +
--                                  day only. No subscriber id, no IP, no
--                                  user agent, no cookies. The tracking
--                                  pixel carries only a campaign token.
--   wl_newsletter_clicks        — same, per destination URL + day.
--   wl_newsletter_series        — autoresponder welcome series per list
--   wl_newsletter_series_steps  — steps of a series (delay in days)
--   wl_newsletter_series_sends  — pending/sent step sends per subscriber;
--                                  due steps are sent by
--                                  POST /api/newsletter/series/process-due
--                                  (no new cron trigger — 5/5 used).
-- Mail goes only through the kernel mail service (templates
-- newsletter.confirm-subscription, newsletter.welcome,
-- newsletter.campaign). Additive only.

CREATE TABLE IF NOT EXISTS wl_newsletter_lists (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  name TEXT NOT NULL DEFAULT '',
  slug TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  double_opt_in INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (site_id, slug)
);
CREATE INDEX IF NOT EXISTS idx_wl_newsletter_lists_site ON wl_newsletter_lists (site_id, created_at);

CREATE TABLE IF NOT EXISTS wl_newsletter_subscribers (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  list_id INTEGER NOT NULL,
  email TEXT NOT NULL DEFAULT '',
  name TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'confirmed', 'unsubscribed')),
  confirm_token TEXT NOT NULL DEFAULT '',
  unsubscribe_token TEXT NOT NULL DEFAULT '',
  confirmed_at TEXT NOT NULL DEFAULT '',
  unsubscribed_at TEXT NOT NULL DEFAULT '',
  source TEXT NOT NULL DEFAULT 'site',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (site_id, list_id, email)
);
CREATE INDEX IF NOT EXISTS idx_wl_newsletter_subscribers_list ON wl_newsletter_subscribers (site_id, list_id, status, created_at);
CREATE INDEX IF NOT EXISTS idx_wl_newsletter_subscribers_confirm ON wl_newsletter_subscribers (confirm_token);
CREATE INDEX IF NOT EXISTS idx_wl_newsletter_subscribers_unsub ON wl_newsletter_subscribers (unsubscribe_token);

CREATE TABLE IF NOT EXISTS wl_newsletter_campaigns (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  list_id INTEGER NOT NULL,
  subject TEXT NOT NULL DEFAULT '',
  body_text TEXT NOT NULL DEFAULT '',
  body_html TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'sending', 'sent')),
  scheduled_at TEXT NOT NULL DEFAULT '',
  sent_at TEXT NOT NULL DEFAULT '',
  sent_count INTEGER NOT NULL DEFAULT 0,
  open_count INTEGER NOT NULL DEFAULT 0,
  click_count INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_newsletter_campaigns_list ON wl_newsletter_campaigns (site_id, list_id, created_at);

CREATE TABLE IF NOT EXISTS wl_newsletter_opens (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  campaign_id INTEGER NOT NULL,
  day TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_newsletter_opens_campaign ON wl_newsletter_opens (campaign_id, day);

CREATE TABLE IF NOT EXISTS wl_newsletter_clicks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  campaign_id INTEGER NOT NULL,
  url TEXT NOT NULL DEFAULT '',
  day TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_newsletter_clicks_campaign ON wl_newsletter_clicks (campaign_id, day);

CREATE TABLE IF NOT EXISTS wl_newsletter_series (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  list_id INTEGER NOT NULL,
  name TEXT NOT NULL DEFAULT '',
  active INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_newsletter_series_list ON wl_newsletter_series (site_id, list_id);

CREATE TABLE IF NOT EXISTS wl_newsletter_series_steps (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  series_id INTEGER NOT NULL,
  position INTEGER NOT NULL DEFAULT 0,
  delay_days INTEGER NOT NULL DEFAULT 0,
  subject TEXT NOT NULL DEFAULT '',
  body_text TEXT NOT NULL DEFAULT '',
  body_html TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_newsletter_series_steps_series ON wl_newsletter_series_steps (series_id, position);

CREATE TABLE IF NOT EXISTS wl_newsletter_series_sends (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  series_id INTEGER NOT NULL,
  subscriber_id INTEGER NOT NULL,
  step_id INTEGER NOT NULL,
  due_at TEXT NOT NULL DEFAULT '',
  sent_at TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'sent', 'skipped')),
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_newsletter_series_sends_due ON wl_newsletter_series_sends (site_id, status, due_at);
