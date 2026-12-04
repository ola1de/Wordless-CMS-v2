-- WORDLESS v3 Mail (Package B) — kernel mail service.
--
-- 1. wl_mail_queue: the central queue. One row per mail, per site.
--    Statuses: 'queued' (waiting / retrying), 'sent', 'failed'
--    (5 attempts exhausted — stays visible in Mail), 'logged'
--    (Test Mode: recorded, never delivered). A failed send never
--    fails the action that triggered it; the row stays here with its
--    exact error and its next retry time.
-- 2. wl_mail_log gains the columns the dashboard filters on:
--    site_id, plugin_slug, template_id, error. Additive only
--    (ALTER TABLE ADD COLUMN); the 0008 CHECK on status
--    ('logged'/'sent'/'failed') is unchanged — the queue carries
--    'queued', the log carries outcomes.
-- Secrets are NEVER stored here: provider keys live only in Worker
-- secrets (MAIL_API_KEY / MAIL_SMTP_PASSWORD / MAIL_CF_API_TOKEN).
-- Additive only.

CREATE TABLE IF NOT EXISTS wl_mail_queue (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  plugin_slug TEXT NOT NULL DEFAULT 'core',
  template_id TEXT NOT NULL DEFAULT '',
  to_email TEXT NOT NULL DEFAULT '',
  subject TEXT NOT NULL DEFAULT '',
  body_text TEXT NOT NULL DEFAULT '',
  body_html TEXT NOT NULL DEFAULT '',
  from_address TEXT NOT NULL DEFAULT '',
  provider TEXT NOT NULL DEFAULT 'mock',
  status TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'sent', 'failed', 'logged')),
  attempts INTEGER NOT NULL DEFAULT 0,
  next_retry_at TEXT NOT NULL DEFAULT '',
  last_error TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_mail_queue_due ON wl_mail_queue (status, next_retry_at);
CREATE INDEX IF NOT EXISTS idx_wl_mail_queue_site ON wl_mail_queue (site_id, status, created_at);

ALTER TABLE wl_mail_log ADD COLUMN site_id INTEGER NOT NULL DEFAULT 1;
ALTER TABLE wl_mail_log ADD COLUMN plugin_slug TEXT NOT NULL DEFAULT 'core';
ALTER TABLE wl_mail_log ADD COLUMN template_id TEXT NOT NULL DEFAULT '';
ALTER TABLE wl_mail_log ADD COLUMN error TEXT NOT NULL DEFAULT '';
CREATE INDEX IF NOT EXISTS idx_wl_mail_log_site_status ON wl_mail_log (site_id, status, created_at);
CREATE INDEX IF NOT EXISTS idx_wl_mail_log_plugin ON wl_mail_log (plugin_slug, created_at);
