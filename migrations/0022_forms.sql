-- WORDLESS v3 Package B, new-plugins builder #1 — Forms plugin.
--
-- Tables (all site-scoped, `site_id` per contract 02-plugin-manifest.md
-- §3.1; `wl_forms_*` prefix):
--   wl_forms_definitions               — form definitions; fields_json is an array of
--                            {key, label, type, required, options[]} —
--                            types: text, email, phone, textarea, select,
--                            checkbox, number, date
--   wl_forms_entries       — one row per submission; data_json is
--                            {key: value}; the honeypot field is never
--                            stored
--   wl_forms_challenges    — simple-challenge nonces (no paid captcha):
--                            GET /api/forms/:slug/challenge issues a
--                            nonce + an arithmetic question; the answer
--                            lives server-side only and expires in
--                            10 minutes
--   wl_forms_rate_limits   — per-form, per-hour submission counts keyed
--                            by a SHA-256-style hash of the caller IP
--                            (the raw IP is never stored)
-- Email notification goes only through the kernel mail service
-- (template forms.notification). Additive only.

CREATE TABLE IF NOT EXISTS wl_forms_definitions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  name TEXT NOT NULL DEFAULT '',
  slug TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  fields_json TEXT NOT NULL DEFAULT '[]',
  notification_email TEXT NOT NULL DEFAULT '',
  success_message TEXT NOT NULL DEFAULT 'Thank you — we have received your message.',
  status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'published')),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (site_id, slug)
);
CREATE INDEX IF NOT EXISTS idx_wl_forms_definitions_site ON wl_forms_definitions (site_id, status, created_at);

CREATE TABLE IF NOT EXISTS wl_forms_entries (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  form_id INTEGER NOT NULL,
  data_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_forms_entries_form ON wl_forms_entries (site_id, form_id, created_at);

CREATE TABLE IF NOT EXISTS wl_forms_challenges (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  form_id INTEGER NOT NULL,
  nonce TEXT NOT NULL DEFAULT '',
  answer TEXT NOT NULL DEFAULT '',
  expires_at TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  UNIQUE (nonce)
);
CREATE INDEX IF NOT EXISTS idx_wl_forms_challenges_expiry ON wl_forms_challenges (expires_at);

CREATE TABLE IF NOT EXISTS wl_forms_rate_limits (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  form_id INTEGER NOT NULL,
  ip_hash TEXT NOT NULL DEFAULT '',
  window_start TEXT NOT NULL DEFAULT '',
  count INTEGER NOT NULL DEFAULT 0,
  UNIQUE (site_id, form_id, ip_hash, window_start)
);
CREATE INDEX IF NOT EXISTS idx_wl_forms_rate_limits_window ON wl_forms_rate_limits (window_start);
