-- WORDLESS v3 — Kernel 3 (Package B): indexed search + entity revisions.
--
-- 0027_kernel3.sql — additive only, no new cron trigger, no paid feature.
--
-- * wl_search_index  — one row per searchable entity (post, page,
--   product, course). The searchable text lives here, not in the
--   content tables, so search never scans wp_posts / wl_products /
--   wl_courses.
-- * wl_search_tokens — inverted index: one row per (token, entity)
--   with a field weight (title 3, tag 2, body 1). Lookups are exact
--   token matches or prefix range scans on the (site_id, token) index
--   — never a full-table scan. Tokens are maintained by the kernel
--   whenever an entity is created/updated, and rebuilt on demand
--   (POST /api/search/rebuild).
-- * wl_entity_revisions — generic revision snapshots for entities
--   that are NOT wp_posts rows (products, courses). Posts/pages keep
--   the existing wp_posts revision rows (crates/wordless-cms
--   revisions.rs); this table gives products/courses the same
--   who-changed-what-and-when history, restorable through one API.
--   A snapshot is the entity's full JSON at that moment, never a diff.

CREATE TABLE IF NOT EXISTS wl_search_index (
    site_id     INTEGER NOT NULL DEFAULT 1,
    entity_kind TEXT    NOT NULL, -- 'post' | 'page' | 'product' | 'course'
    entity_id   INTEGER NOT NULL,
    title       TEXT    NOT NULL DEFAULT '',
    text        TEXT    NOT NULL DEFAULT '',
    tags        TEXT    NOT NULL DEFAULT '',
    url         TEXT    NOT NULL DEFAULT '',
    updated_at  TEXT    NOT NULL DEFAULT '',
    PRIMARY KEY (site_id, entity_kind, entity_id)
);

CREATE TABLE IF NOT EXISTS wl_search_tokens (
    site_id     INTEGER NOT NULL DEFAULT 1,
    token       TEXT    NOT NULL,
    entity_kind TEXT    NOT NULL,
    entity_id   INTEGER NOT NULL,
    weight      INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (site_id, token, entity_kind, entity_id)
);
CREATE INDEX IF NOT EXISTS idx_search_tokens_entity
    ON wl_search_tokens (site_id, entity_kind, entity_id);
CREATE INDEX IF NOT EXISTS idx_search_index_updated
    ON wl_search_index (site_id, updated_at DESC);

CREATE TABLE IF NOT EXISTS wl_entity_revisions (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    site_id       INTEGER NOT NULL DEFAULT 1,
    entity_kind   TEXT    NOT NULL, -- 'product' | 'course'
    entity_id     INTEGER NOT NULL,
    author_id     INTEGER NOT NULL DEFAULT 0,
    label         TEXT    NOT NULL DEFAULT '',
    snapshot_json TEXT    NOT NULL DEFAULT '{}',
    created_at    TEXT    NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_entity_revisions_lookup
    ON wl_entity_revisions (site_id, entity_kind, entity_id, created_at DESC, id DESC);
