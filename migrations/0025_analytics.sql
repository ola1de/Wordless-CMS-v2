-- WORDLESS v3 — 0025 Analytics (new-plugins builder #2).
-- First-class Analytics plugin (slug "analytics"), privacy-first:
-- page views + referrer host only. No cookies, no third-party
-- script, no IP address, no user-agent stored — the public site
-- makes NO external request for analytics; views are recorded
-- server-side by the worker when it renders a public page, only
-- while the plugin is active on that site. One row per view; the
-- dashboard aggregates (totals, daily series, top paths/posts/
-- products, top referrers) on read. Per-site on multisite
-- (site_id on every row).
-- Additive only. Same DDL is embedded in plugins/analytics/wordless.json
-- (activation runs the manifest migration; wrangler applies this file).

CREATE TABLE IF NOT EXISTS wl_analytics_views (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  path TEXT NOT NULL,
  post_id INTEGER,
  referrer_host TEXT NOT NULL DEFAULT '',
  day TEXT NOT NULL,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_analytics_views_site_day ON wl_analytics_views (site_id, day);
CREATE INDEX IF NOT EXISTS idx_wl_analytics_views_path ON wl_analytics_views (site_id, path, day);
