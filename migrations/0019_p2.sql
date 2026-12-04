-- WORDLESS v3 P2 — Kernel split + Domains.
--
-- 1. wl_extension_instances becomes the v3 activation store
--    (02-plugin-manifest.md §6): per-site rows, v3 lifecycle
--    statuses, manifest + migration + template records. The P6
--    runtime registry keeps working on top of it: status 'active'
--    with runtime_disabled = 0 is the old 'loaded'; runtime_disabled
--    = 1 is the old 'disabled' kill switch (see
--    crates/wordless-extensions/src/registry.rs).
--
--    Rebuild (SQLite cannot ALTER a PK or a CHECK): new table, copy,
--    drop, rename — the 0018 pattern. Existing rows move to site 1;
--    a 'loaded' row becomes 'active', a 'disabled' row becomes
--    'active' + runtime_disabled = 1 (its hooks stay off).
--
-- 2. Seed the five first-party plugin rows for the main site as
--    ACTIVE. This preserves v2 behaviour exactly: School, Store,
--    Community, Writer and SEO are all on until the owner switches
--    one off in Plugins. A site created after P2 gets no rows, so
--    its suites are hidden until the owner activates them there —
--    that is the strict per-site rule (01-design-tokens.md §9).
--
-- 3. wl_domains: Settings > Domains (proposal p. 10). One row per
--    subdomain or custom domain, per site. 'redirect' rows keep an
--    old subdomain answering with a 301 for 90 days after a rename.

CREATE TABLE wl_extension_instances_new (
  site_id INTEGER NOT NULL DEFAULT 1,
  slug TEXT NOT NULL,
  version TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'inactive' CHECK (status IN ('inactive', 'activating', 'active', 'deactivating', 'failed', 'removed', 'loaded', 'disabled')),
  permissions_json TEXT NOT NULL DEFAULT '[]',
  script_key TEXT NOT NULL DEFAULT '',
  host_token_hash TEXT NOT NULL DEFAULT '',
  token_epoch INTEGER NOT NULL DEFAULT 0,
  dev_url TEXT,
  manifest_json TEXT NOT NULL DEFAULT '',
  migrations_applied_json TEXT NOT NULL DEFAULT '[]',
  templates_json TEXT NOT NULL DEFAULT '',
  failure_reason TEXT,
  runtime_disabled INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (site_id, slug)
);
INSERT INTO wl_extension_instances_new (site_id, slug, version, status, permissions_json, script_key, host_token_hash, token_epoch, dev_url, manifest_json, migrations_applied_json, templates_json, failure_reason, runtime_disabled, created_at, updated_at)
  SELECT 1, slug, version,
    CASE WHEN status = 'loaded' THEN 'active' WHEN status = 'disabled' THEN 'active' ELSE status END,
    permissions_json, script_key, host_token_hash, token_epoch, dev_url, '', '[]', '', NULL,
    CASE WHEN status = 'disabled' THEN 1 ELSE 0 END,
    created_at, updated_at FROM wl_extension_instances;
DROP TABLE wl_extension_instances;
ALTER TABLE wl_extension_instances_new RENAME TO wl_extension_instances;
CREATE INDEX IF NOT EXISTS idx_wl_extension_instances_site ON wl_extension_instances (site_id, status);

INSERT OR IGNORE INTO wl_extension_instances (site_id, slug, version, status, permissions_json, created_at, updated_at)
VALUES
  (1, 'writer', '1.0.0', 'active', '[]', '2026-12-04T00:00:00Z', '2026-12-04T00:00:00Z'),
  (1, 'edu', '1.0.0', 'active', '[]', '2026-12-04T00:00:00Z', '2026-12-04T00:00:00Z'),
  (1, 'market', '1.0.0', 'active', '[]', '2026-12-04T00:00:00Z', '2026-12-04T00:00:00Z'),
  (1, 'socio', '1.0.0', 'active', '[]', '2026-12-04T00:00:00Z', '2026-12-04T00:00:00Z'),
  (1, 'seo', '1.0.0', 'active', '[]', '2026-12-04T00:00:00Z', '2026-12-04T00:00:00Z');

-- ------------------------------------------------------------- domains
-- kind: 'subdomain' (label.wordless.site) | 'custom' (owner's domain).
-- status: 'active' (routes to the site) | 'pending_verification'
-- (custom domain: DNS record not yet found) | 'dns_verified' (the
-- DNS record is right, but the platform mapping that makes the
-- domain actually serve is not enabled — see P2 note: Cloudflare
-- for SaaS is a paid, undecided step) | 'failed' (DNS answered with
-- a different record — dns_found names it) | 'redirect' (old
-- subdomain after a rename; redirect_to + redirect_until apply).
-- dns_expected is the single record the owner must add; dns_found is
-- what the last verification actually saw; check_error records a
-- verification attempt that could not reach DNS at all.
CREATE TABLE IF NOT EXISTS wl_domains (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('subdomain', 'custom')),
  hostname TEXT NOT NULL UNIQUE,
  status TEXT NOT NULL DEFAULT 'pending_verification' CHECK (status IN ('active', 'pending_verification', 'dns_verified', 'failed', 'redirect')),
  redirect_to TEXT,
  redirect_until TEXT,
  dns_expected TEXT,
  dns_found TEXT,
  last_checked_at TEXT,
  check_error TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_domains_site ON wl_domains (site_id, status);
CREATE INDEX IF NOT EXISTS idx_wl_domains_redirect ON wl_domains (status, redirect_until);
