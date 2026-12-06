//! Azuranook round 2, workstream 2 — header + footer finish, site
//! title + share base URL.
//!
//! What this file pins (docs/v3/azuranook-r2/header-footer.md):
//! - the rendered document head uses the site's configured title
//!   (`blogname`), never a hardcoded platform name;
//! - share links use the configured base URL, falling back to the
//!   request's host when `siteurl` is still the localhost
//!   placeholder, and never point at localhost;
//! - the header renders every element the live blog's header has
//!   (framebar, logo, both navbars, ticker, the slide-in drawer
//!   with quick links + mobile search + side-mobile widgets) and
//!   the footer renders every element the live blog's footer has
//!   (columns, 5 social links, 3 Services links, copyright) with
//!   no platform-name leakage.
//!
//! The harness is a minimal in-memory SQLite `Db` (same shape as
//! the crate's `#[cfg(test)] test_support::SqliteDb`, which
//! integration tests cannot see): schema subset + `wp_options`
//! seeding, `rusqlite` from dev-dependencies.

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use futures_executor::block_on;
use rusqlite::{params_from_iter, Connection};
use serde_json::Value;
use wordless_db::{Db, DbError, Param, Row, RunMeta};
use wordless_render::pages::{
    current_year, get_post_by_id, render_home, render_single, resolve_site_url_from,
    RenderOptions, ThemeView,
};
use wordless_render::templates::themed_document;

const SCHEMA: &str = "
CREATE TABLE wp_posts (
  ID INTEGER PRIMARY KEY AUTOINCREMENT, post_author INTEGER NOT NULL DEFAULT 0,
  post_date TEXT, post_date_gmt TEXT, post_content TEXT NOT NULL DEFAULT '', post_title TEXT NOT NULL DEFAULT '', post_excerpt TEXT NOT NULL DEFAULT '', post_status TEXT NOT NULL DEFAULT 'publish', comment_status TEXT NOT NULL DEFAULT 'open', ping_status TEXT NOT NULL DEFAULT 'open', post_password TEXT NOT NULL DEFAULT '', post_name TEXT NOT NULL DEFAULT '', post_modified TEXT, post_modified_gmt TEXT, post_content_filtered TEXT NOT NULL DEFAULT '', post_parent INTEGER NOT NULL DEFAULT 0, post_type TEXT NOT NULL DEFAULT 'post', post_mime_type TEXT NOT NULL DEFAULT '', comment_count INTEGER NOT NULL DEFAULT 0, site_id INTEGER NOT NULL DEFAULT 1);
CREATE TABLE wp_postmeta (meta_id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL DEFAULT 0, meta_key TEXT, meta_value TEXT, site_id INTEGER NOT NULL DEFAULT 1);
CREATE TABLE wp_users (ID INTEGER PRIMARY KEY AUTOINCREMENT, user_login TEXT NOT NULL DEFAULT '', user_pass TEXT NOT NULL DEFAULT '', user_nicename TEXT NOT NULL DEFAULT '', user_email TEXT NOT NULL DEFAULT '', user_url TEXT NOT NULL DEFAULT '', user_registered TEXT NOT NULL DEFAULT '', user_activation_key TEXT NOT NULL DEFAULT '', user_status INTEGER NOT NULL DEFAULT 0, display_name TEXT NOT NULL DEFAULT '');
CREATE TABLE wp_terms (term_id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL DEFAULT '', slug TEXT NOT NULL DEFAULT '', term_group INTEGER NOT NULL DEFAULT 0, site_id INTEGER NOT NULL DEFAULT 1);
CREATE TABLE wp_term_taxonomy (term_taxonomy_id INTEGER PRIMARY KEY AUTOINCREMENT, term_id INTEGER NOT NULL DEFAULT 0, taxonomy TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '', parent INTEGER NOT NULL DEFAULT 0, count INTEGER NOT NULL DEFAULT 0, site_id INTEGER NOT NULL DEFAULT 1);
CREATE TABLE wp_term_relationships (object_id INTEGER NOT NULL DEFAULT 0, term_taxonomy_id INTEGER NOT NULL DEFAULT 0, term_order INTEGER NOT NULL DEFAULT 0, site_id INTEGER NOT NULL DEFAULT 1, PRIMARY KEY (object_id, term_taxonomy_id));
CREATE TABLE wp_comments (comment_ID INTEGER PRIMARY KEY AUTOINCREMENT, comment_post_ID INTEGER NOT NULL DEFAULT 0, comment_author TEXT NOT NULL DEFAULT '', comment_author_email TEXT NOT NULL DEFAULT '', comment_author_url TEXT NOT NULL DEFAULT '', comment_author_IP TEXT NOT NULL DEFAULT '', comment_date TEXT NOT NULL DEFAULT '', comment_date_gmt TEXT NOT NULL DEFAULT '', comment_content TEXT NOT NULL DEFAULT '', comment_karma INTEGER NOT NULL DEFAULT 0, comment_approved TEXT NOT NULL DEFAULT '1', comment_agent TEXT NOT NULL DEFAULT '', comment_type TEXT NOT NULL DEFAULT 'comment', comment_parent INTEGER NOT NULL DEFAULT 0, user_id INTEGER NOT NULL DEFAULT 0, site_id INTEGER NOT NULL DEFAULT 1);
CREATE TABLE wp_options (option_id INTEGER PRIMARY KEY AUTOINCREMENT, option_name TEXT NOT NULL DEFAULT '', option_value TEXT NOT NULL DEFAULT '', autoload TEXT NOT NULL DEFAULT 'yes');
CREATE UNIQUE INDEX idx_wp_options_option_name ON wp_options (option_name);
CREATE TABLE wl_redirects (id INTEGER PRIMARY KEY AUTOINCREMENT, old_path TEXT NOT NULL, new_path TEXT NOT NULL, post_id INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, site_id INTEGER NOT NULL DEFAULT 1);
CREATE UNIQUE INDEX idx_wl_redirects_site_old ON wl_redirects (site_id, old_path);
CREATE TABLE wl_404_log (site_id INTEGER NOT NULL DEFAULT 1, path TEXT NOT NULL, count INTEGER NOT NULL DEFAULT 1, referrer TEXT NOT NULL DEFAULT '', first_seen TEXT NOT NULL, last_seen TEXT NOT NULL, PRIMARY KEY (site_id, path));
";

const P12_SCHEMA: &str = "\nCREATE TABLE IF NOT EXISTS wl_sites (id INTEGER PRIMARY KEY AUTOINCREMENT, slug TEXT NOT NULL DEFAULT '', domain TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'public', created_at TEXT NOT NULL DEFAULT '', updated_at TEXT NOT NULL DEFAULT '');\nCREATE UNIQUE INDEX IF NOT EXISTS idx_wl_sites_slug ON wl_sites (slug);\nINSERT OR IGNORE INTO wl_sites (id, slug, domain, title, status, created_at, updated_at) VALUES (1, '', '', 'Main Site', 'public', '', '');\nCREATE TABLE IF NOT EXISTS wl_site_options (site_id INTEGER NOT NULL, option_name TEXT NOT NULL, option_value TEXT NOT NULL DEFAULT '', PRIMARY KEY (site_id, option_name));\n";

fn param_to_rusqlite(p: &Param) -> rusqlite::types::Value {
    match p {
        Param::Null => rusqlite::types::Value::Null,
        Param::Integer(n) => rusqlite::types::Value::Integer(*n),
        Param::Real(f) => rusqlite::types::Value::Real(*f),
        Param::Text(s) => rusqlite::types::Value::Text(s.clone()),
        Param::Blob(b) => rusqlite::types::Value::Blob(b.clone()),
    }
}

fn rusqlite_to_json(v: rusqlite::types::Value) -> Value {
    match v {
        rusqlite::types::Value::Null => Value::Null,
        rusqlite::types::Value::Integer(n) => Value::from(n),
        rusqlite::types::Value::Real(f) => {
            serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
        }
        rusqlite::types::Value::Text(s) => Value::String(s),
        rusqlite::types::Value::Blob(_) => Value::Null,
    }
}

struct TestDb {
    conn: Mutex<Connection>,
}

impl TestDb {
    fn new() -> Self {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        conn.execute_batch(SCHEMA).expect("schema");
        conn.execute_batch(P12_SCHEMA).expect("p12 schema");
        conn.execute_batch(include_str!("../../../migrations/0027_kernel3.sql"))
            .expect("migration 0027");
        Self {
            conn: Mutex::new(conn),
        }
    }

    async fn set_option_raw(&self, name: &str, json_value: &str) {
        self.prepare(
            "INSERT INTO wp_options (option_name, option_value, autoload) VALUES (?, ?, 'yes') ON CONFLICT(option_name) DO UPDATE SET option_value = excluded.option_value",
        )
        .bind(vec![
            Param::Text(name.to_string()),
            Param::Text(json_value.to_string()),
        ])
        .run()
        .await
        .expect("set option");
    }

    async fn insert_post(&self, title: &str, slug: &str, date: &str) -> i64 {
        let meta = self
            .prepare(
                "INSERT INTO wp_posts (post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt, post_status, post_name, post_modified, post_modified_gmt, post_parent, post_type, post_mime_type, comment_status) VALUES (1, ?, ?, ?, ?, '', 'publish', ?, ?, ?, 0, 'post', '', 'open')",
            )
            .bind(vec![
                Param::Text(date.to_string()),
                Param::Text(date.to_string()),
                Param::Text(format!("<p>{title} body.</p>")),
                Param::Text(title.to_string()),
                Param::Text(slug.to_string()),
                Param::Text(date.to_string()),
                Param::Text(date.to_string()),
            ])
            .run()
            .await
            .expect("insert post");
        meta.last_row_id.expect("post id")
    }
}

#[async_trait(?Send)]
impl Db for TestDb {
    fn prepare(&self, sql: &str) -> wordless_db::Statement<'_> {
        wordless_db::Statement::new(self as &dyn Db, sql.to_string())
    }

    async fn query_all(&self, sql: &str, params: &[Param]) -> Result<Vec<Row>, DbError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(sql).map_err(|e| DbError::D1(e.to_string()))?;
        let cols: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
        let rows = stmt
            .query_map(
                params_from_iter(params.iter().map(param_to_rusqlite)),
                |row| {
                    let mut obj = serde_json::Map::new();
                    for (idx, col) in cols.iter().enumerate() {
                        let v: rusqlite::types::Value = row.get(idx)?;
                        obj.insert(col.clone(), rusqlite_to_json(v));
                    }
                    Ok(Value::Object(obj))
                },
            )
            .map_err(|e| DbError::D1(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| DbError::D1(e.to_string()))?);
        }
        Ok(out)
    }

    async fn query_one(&self, sql: &str, params: &[Param]) -> Result<Option<Row>, DbError> {
        let rows = self.query_all(sql, params).await?;
        Ok(rows.into_iter().next())
    }

    async fn exec(&self, sql: &str, params: &[Param]) -> Result<RunMeta, DbError> {
        let conn = self.conn.lock().unwrap();
        let changes = conn
            .execute(sql, params_from_iter(params.iter().map(param_to_rusqlite)))
            .map_err(|e| DbError::D1(e.to_string()))?;
        Ok(RunMeta {
            last_row_id: Some(conn.last_insert_rowid()),
            changes: changes as u64,
        })
    }

    async fn batch(&self, stmts: &[(String, Vec<Param>)]) -> Result<(), DbError> {
        for (sql, params) in stmts {
            self.exec(sql, params).await?;
        }
        Ok(())
    }
}

/// Render options with the Azuranook theme active and the shipped
/// default layout, mirroring the crate's own `azuranook_opts`
/// helper. `request_base_url` is the request origin the worker
/// would pass (`Ctx.origin`).
fn azuranook_opts(request_base_url: Option<&str>) -> RenderOptions {
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    for (path, content) in wordless_themes::AZURANOOK_THEME_FILES {
        files.insert(path.to_string(), content.to_string());
    }
    files.insert(
        "theme.json".to_string(),
        wordless_themes::AZURANOOK_THEME_JSON.to_string(),
    );
    let doc = wordless_layouts::LayoutDocument::from_json(
        wordless_themes::AZURANOOK_DEFAULT_LAYOUT_JSON,
    )
    .unwrap();
    RenderOptions {
        theme: Some(ThemeView {
            kind: "block".to_string(),
            files,
            stylesheet_hash: "abc123".to_string(),
        }),
        layout_document: Some(doc),
        site_id: 1,
        request_base_url: request_base_url.map(|s| s.to_string()),
        ..RenderOptions::default()
    }
}

/// One published post, blogname + siteurl set as given.
fn seeded_db(blogname: &str, siteurl: &str) -> (TestDb, i64) {
    let db = TestDb::new();
    let post_id = block_on(async {
        db.set_option_raw("blogname", &format!("\"{blogname}\"")).await;
        db.set_option_raw("siteurl", &format!("\"{siteurl}\"")).await;
        db.insert_post(
            "Adekunle Gold appreciates Olamide for career boost",
            "adekunle-gold-appreciates-olamide-for-career-boost",
            "2024-08-01T18:45:00.000Z",
        )
        .await
    });
    (db, post_id)
}

// ------------------------------------------------------------ site title

#[test]
fn themed_document_uses_the_configured_site_name() {
    let doc = themed_document(
        "Home",
        "Azura Nook",
        "Stay updated on tech, fashion, education, health, and more.",
        "/theme.css",
        "<main>Hi</main>",
        None,
        None,
        None,
    );
    assert!(doc.contains("<title>Home — Azura Nook</title>"), "{doc}");
    assert!(!doc.contains("Wordless"), "{doc}");
}

#[test]
fn render_home_uses_the_configured_site_name_not_the_platform_name() {
    let (db, _post_id) = seeded_db("Azura Nook", "https://staging.example.com");
    let home = block_on(render_home(&db, 1, 1, &azuranook_opts(None))).unwrap();
    assert_eq!(home.status, 200);
    assert!(
        home.html.contains("<title>Home — Azura Nook</title>"),
        "{}",
        home.html
    );
    // The Header widget's logo alt is the site name, not the platform.
    assert!(home.html.contains("alt=\"Azura Nook\""), "{}", home.html);
    assert!(!home.html.contains("Wordless"), "{}", home.html);
}

// ------------------------------------------------------------ share base URL

#[test]
fn resolve_site_url_from_prefers_the_configured_url() {
    assert_eq!(
        resolve_site_url_from(
            "https://staging.example.com/",
            Some("https://request.example.com")
        ),
        "https://staging.example.com"
    );
}

#[test]
fn resolve_site_url_from_falls_back_to_the_request_host_for_the_placeholder() {
    assert_eq!(
        resolve_site_url_from(
            "http://localhost:8787",
            Some("https://azuranook-staging.example.com")
        ),
        "https://azuranook-staging.example.com"
    );
    // A trailing slash on the placeholder is still the placeholder.
    assert_eq!(
        resolve_site_url_from(
            "http://localhost:8787/",
            Some("https://azuranook-staging.example.com")
        ),
        "https://azuranook-staging.example.com"
    );
}

#[test]
fn resolve_site_url_from_is_empty_when_nothing_is_configured() {
    assert_eq!(resolve_site_url_from("http://localhost:8787", None), "");
    assert_eq!(resolve_site_url_from("", None), "");
}

#[test]
fn render_single_share_links_use_the_configured_base_url() {
    let (db, post_id) = seeded_db("Azura Nook", "https://staging.example.com");
    let single = block_on(async {
        let post = get_post_by_id(&db, 1, post_id).await.unwrap().unwrap();
        render_single(&db, 1, &post, &azuranook_opts(None)).await.unwrap()
    });
    assert_eq!(single.status, 200);
    // Both the themed post-share row and the fallback share section
    // name the configured host (percent-encoded in the intent URLs).
    assert!(single.html.contains("staging.example.com"), "{}", single.html);
    assert!(!single.html.contains("localhost"), "{}", single.html);
}

#[test]
fn render_single_share_links_use_the_request_host_when_siteurl_is_the_placeholder() {
    let (db, post_id) = seeded_db("Azura Nook", "http://localhost:8787");
    let single = block_on(async {
        let post = get_post_by_id(&db, 1, post_id).await.unwrap().unwrap();
        render_single(
            &db,
            1,
            &post,
            &azuranook_opts(Some("https://azuranook-staging.example.com")),
        )
        .await
        .unwrap()
    });
    assert_eq!(single.status, 200);
    assert!(
        single.html.contains("azuranook-staging.example.com"),
        "{}",
        single.html
    );
    assert!(!single.html.contains("localhost"), "{}", single.html);
}

// ------------------------------------------------------------ header + footer

#[test]
fn header_and_footer_render_every_expected_element() {
    let (db, _post_id) = seeded_db("Azura Nook", "https://staging.example.com");
    let home = block_on(render_home(&db, 1, 1, &azuranook_opts(None))).unwrap();
    assert_eq!(home.status, 200);
    let html = &home.html;

    // The drawer stylesheet is linked from the header part.
    assert!(
        html.contains("<link rel=\"stylesheet\" href=\"/assets/header-footer.css\">"),
        "{html}"
    );
    // Schema.org microdata, as in the original template.
    assert!(html.contains("itemtype=\"https://schema.org/WPHeader\""), "{html}");
    assert!(html.contains("itemtype=\"https://schema.org/WPFooter\""), "{html}");

    // Framebar: hamburger toggle, red HOME, today's date filled.
    assert!(html.contains("id=\"az-menu-toggle\""), "{html}");
    assert!(html.contains("aria-label=\"Open menu\""), "{html}");
    assert!(html.contains("<div id=\"Home\">"), "{html}");
    assert!(!html.contains("data-wl-widget-area=\"today-date\"></div>"), "{html}");

    // Both navbars and the ticker pill.
    assert!(html.contains("id=\"navbar-first\""), "{html}");
    assert!(html.contains("id=\"navbar-second\""), "{html}");
    assert!(html.contains("az-ticker-pill"), "{html}");

    // The slide-in drawer: quick links, mobile search, side-mobile.
    assert!(html.contains("id=\"css-menu\""), "{html}");
    assert!(html.contains("id=\"cssmenu\""), "{html}");
    assert!(html.contains("aria-label=\"Close menu\""), "{html}");
    assert!(html.contains("class=\"linkcepat\""), "{html}");
    assert!(html.contains("href=\"/search?max-results=20\""), "{html}");
    assert!(html.contains("href=\"#populer\""), "{html}");
    assert!(html.contains("id=\"pencarian-mobile\""), "{html}");
    assert!(html.contains("Type keyword &amp; Enter"), "{html}");
    assert!(html.contains("id=\"side-mobile\""), "{html}");
    // side-mobile widgets: the Service links (LinkList2).
    assert!(html.contains("About Us"), "{html}");
    assert!(html.contains("Privacy Policy"), "{html}");
    assert!(html.contains("Terms and Conditions"), "{html}");

    // Logo: image with reserved space, site-name alt.
    assert!(html.contains("/assets/images/azura-nook-header.png"), "{html}");
    assert!(html.contains("width=\"550\" height=\"98\""), "{html}");

    // Footer: logo caption, 5 social links, 3 Services links.
    assert!(html.contains("Azura Nook | Eyes in the Sky"), "{html}");
    for social in [
        "facebook.com/Azuranook",
        "instagram.com/Azuranook",
        "pinterest.com/Azuranook",
        "twitter.com/Azuranook",
        "youtube.com/Azuranook",
    ] {
        assert!(html.contains(social), "{html}");
    }
    for service in [
        "/p/about-us.html",
        "/p/privacy-policy.html",
        "/p/terms-and-conditions.html",
    ] {
        assert!(html.contains(service), "{html}");
    }
    // Copyright: the configured site name + current year (round 3
    // workstream 1) — no longer the hard-coded "My Azura Nook"
    // literal the replica used to ship.
    assert!(
        html.contains(&format!("Copyright &copy;{} Azura Nook", current_year())),
        "{html}"
    );
    assert!(!html.contains("My Azura Nook"), "{html}");
    // No footer2: the original template has only footer1 + footer3.
    assert!(!html.contains("id=\"footer2\""), "{html}");
    assert!(!html.contains("Wordless"), "{html}");
}

#[test]
fn header_footer_css_covers_the_drawer_and_stays_self_hosted() {
    let css = include_str!("../../../themes/azuranook/assets/header-footer.css");
    // Drawer behaviour + polish.
    for needle in [
        "#css-menu",
        ".az-menu-check:checked ~ #css-menu",
        ".linkcepat",
        "#pencarian-mobile",
        ":focus-visible",
        "prefers-reduced-motion",
        // shownum stopgap (doc 11 §10): Service list clamped to 3.
        "#cssmenu #LinkList2 ul li:nth-child(n+4)",
        // Mobile footer (5 Dec verify open observation).
        "#footer1 h3",
        "#footer3 h2",
    ] {
        assert!(css.contains(needle), "missing {needle} in header-footer.css");
    }
    // Self-hosting rule: no third-party URL may appear.
    assert!(!css.contains("http://"), "{css}");
    assert!(!css.contains("https://"), "{css}");
}
