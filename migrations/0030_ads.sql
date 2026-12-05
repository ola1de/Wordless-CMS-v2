-- WORDLESS v3 — 0030 Ads.
-- First-class Ads plugin (slug "ads"): AdSense, Media.net, Ezoic,
-- Adsterra, PropellerAds, generic pasted code and house ads. One row
-- per ad unit: a placement + a network + a slot. Settings live in
-- the `wordless_ads_settings` option (JSON), not here. House-ad
-- clicks are counted on this site (`house_clicks`); impressions and
-- network clicks are NOT stored anywhere — networks report those
-- themselves, and WORDLESS never invents numbers.
-- Additive only. Same DDL is embedded in plugins/ads/wordless.json
-- (activation runs the manifest migration; wrangler applies this file).

CREATE TABLE IF NOT EXISTS wl_ads_units (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  name TEXT NOT NULL DEFAULT '',
  placement TEXT NOT NULL DEFAULT 'sidebar',
  network TEXT NOT NULL DEFAULT 'adsense',
  slot TEXT NOT NULL DEFAULT '',
  format TEXT NOT NULL DEFAULT 'responsive',
  width INTEGER,
  height INTEGER,
  layout_key TEXT NOT NULL DEFAULT '',
  custom_code TEXT NOT NULL DEFAULT '',
  script_url TEXT NOT NULL DEFAULT '',
  house_image_url TEXT NOT NULL DEFAULT '',
  house_link_url TEXT NOT NULL DEFAULT '',
  house_alt TEXT NOT NULL DEFAULT '',
  after_paragraphs INTEGER,
  every_n INTEGER,
  show_on TEXT NOT NULL DEFAULT 'all',
  enabled INTEGER NOT NULL DEFAULT 1,
  house_clicks INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL DEFAULT '',
  updated_at TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_wl_ads_units_site_placement ON wl_ads_units (site_id, placement);
CREATE INDEX IF NOT EXISTS idx_wl_ads_units_site_enabled ON wl_ads_units (site_id, enabled);
