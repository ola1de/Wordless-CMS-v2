//! Azuranook dark mode (round 2) — integration tests.
//!
//! The toggle is theme markup + CSS, so the tests assert what the
//! shipped theme actually renders and ships, through the real
//! render path (home, single, search, category archive) with a
//! small seeded DB:
//!   * the toggle is present, visible and accessible on every page
//!     kind, with sun/moon SVG icons and no JavaScript;
//!   * the persisted-choice hooks exist (`body.Night` for the
//!     server-set cookie class, `body:has(#modedark:checked)` for
//!     the toggle, `prefers-color-scheme` for first visit);
//!   * `assets/dark.css` covers the surfaces on all four page kinds
//!     and carries the AA-checked palette with no third-party URL.
//!
//! This file carries its own minimal rusqlite `Db` because
//! `wordless-render`'s `test_support` is crate-private; the schema
//! and helpers mirror it (same tables, same `insert_post`).
//! Local only: `cargo test -p wordless-render --test dark_mode`.

use std::collections::BTreeMap;
use std::sync::Mutex;

use async_trait::async_trait;
use futures_executor::block_on;
use rusqlite::{params_from_iter, Connection};
use serde_json::Value;
use wordless_db::{Db, DbError, Param, Row, RunMeta};
use wordless_render::pages::{
    get_post_by_id, render_home, render_search_page, render_single, render_term_archive,
    RenderOptions, Term, ThemeView,
};

const DARK_CSS: &str = include_str!("../../../themes/azuranook/assets/dark.css");
const STYLE_CSS: &str = include_str!("../../../themes/azuranook/style.css");
const HEADER_HTML: &str = include_str!("../../../themes/azuranook/parts/header.html");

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

const P12_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS wl_sites (id INTEGER PRIMARY KEY AUTOINCREMENT, slug TEXT NOT NULL DEFAULT '', domain TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'public', created_at TEXT NOT NULL DEFAULT '', updated_at TEXT NOT NULL DEFAULT '');
CREATE UNIQUE INDEX IF NOT EXISTS idx_wl_sites_slug ON wl_sites (slug);
INSERT OR IGNORE INTO wl_sites (id, slug, domain, title, status, created_at, updated_at) VALUES (1, '', '', 'Main Site', 'public', '', '');
CREATE TABLE IF NOT EXISTS wl_site_options (site_id INTEGER NOT NULL, option_name TEXT NOT NULL, option_value TEXT NOT NULL DEFAULT '', PRIMARY KEY (site_id, option_name));
";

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

struct SqliteDb {
    conn: Mutex<Connection>,
}

impl SqliteDb {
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

    async fn insert_post(
        &self,
        title: &str,
        content: &str,
        excerpt: &str,
        slug: &str,
        date: &str,
    ) -> i64 {
        let meta = self
            .prepare(
                "INSERT INTO wp_posts (post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt, post_status, post_name, post_modified, post_modified_gmt, post_parent, post_type, post_mime_type, comment_status) VALUES (?, ?, ?, ?, ?, ?, 'publish', ?, ?, ?, 0, 'post', '', 'open')",
            )
            .bind(vec![
                Param::Integer(1),
                Param::Text(date.to_string()),
                Param::Text(date.to_string()),
                Param::Text(content.to_string()),
                Param::Text(title.to_string()),
                Param::Text(excerpt.to_string()),
                Param::Text(slug.to_string()),
                Param::Text(date.to_string()),
                Param::Text(date.to_string()),
            ])
            .run()
            .await
            .expect("insert post");
        meta.last_row_id.expect("post id")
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
}

#[async_trait(?Send)]
impl Db for SqliteDb {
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

/// Render options carrying the shipped Azuranook theme files and its
/// default layout, mirroring the `azuranook_opts` helper in
/// `crates/wordless-render/src/pages.rs` tests.
fn azuranook_opts() -> RenderOptions {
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
        ..RenderOptions::default()
    }
}

/// Two News posts + one Entertainment post, the first News post with
/// an approved comment, so home, single (with comments), search and
/// the News category archive all render.
async fn seeded_db() -> (SqliteDb, i64, i64) {
    let db = SqliteDb::new();
    db.set_option_raw("blogname", "\"Azura Nook\"").await;
    let first = db
        .insert_post(
            "Adekunle Gold appreciates Olamide for career boost",
            "<p>Body text about the career boost.</p>",
            "Excerpt.",
            "adekunle-gold-appreciates-olamide-for-career-boost",
            "2024-08-01T00:00:00.000Z",
        )
        .await;
    let _second = db
        .insert_post(
            "Transfer: Osimhen's agent denies Chelsea loan move reports",
            "<p>Body text about the transfer.</p>",
            "Excerpt.",
            "transfer-osimhen-agent-denies-chelsea-loan-move",
            "2024-08-02T00:00:00.000Z",
        )
        .await;
    let _third = db
        .insert_post(
            "[Music] Olawande Ft Scarlex Swiss X BlaqPelz - Eksu Anthem",
            "<p>Body text about the anthem.</p>",
            "Excerpt.",
            "olawande-ft-scarlex-swiss-x-blaqpelz-eksu-anthem",
            "2024-08-13T00:00:00.000Z",
        )
        .await;
    // Terms: News (category, first two posts), Entertainment (third).
    let term = db
        .prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES ('News', 'news', 0)")
        .bind(vec![])
        .run()
        .await
        .unwrap();
    let news_term_id = term.last_row_id.unwrap();
    let tt = db
        .prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (?, 'category', '', 0, 2)")
        .bind(vec![Param::Integer(news_term_id)])
        .run()
        .await
        .unwrap();
    let news_tt_id = tt.last_row_id.unwrap();
    let term2 = db
        .prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES ('Entertainment', 'entertainment', 0)")
        .bind(vec![])
        .run()
        .await
        .unwrap();
    let ent_term_id = term2.last_row_id.unwrap();
    let tt2 = db
        .prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (?, 'category', '', 0, 1)")
        .bind(vec![Param::Integer(ent_term_id)])
        .run()
        .await
        .unwrap();
    let ent_tt_id = tt2.last_row_id.unwrap();
    for id in [first, _second] {
        db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order) VALUES (?, ?, 0)")
            .bind(vec![Param::Integer(id), Param::Integer(news_tt_id)])
            .run()
            .await
            .unwrap();
    }
    db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order) VALUES (?, ?, 0)")
        .bind(vec![Param::Integer(_third), Param::Integer(ent_tt_id)])
        .run()
        .await
        .unwrap();
    // One approved comment on the single, so the comments block and
    // its form render (dark styles must cover them).
    db.prepare("INSERT INTO wp_comments (comment_post_ID, comment_author, comment_content, comment_approved, comment_date, comment_parent, site_id) VALUES (?, 'Bo', 'First!', '1', '2024-08-01T01:00:00.000Z', 0, 1)")
        .bind(vec![Param::Integer(first)])
        .run()
        .await
        .unwrap();
    db.prepare("UPDATE wp_posts SET comment_count = 1 WHERE ID = ?")
        .bind(vec![Param::Integer(first)])
        .run()
        .await
        .unwrap();
    (db, first, news_tt_id)
}

fn news_term(tt_id: i64) -> Term {
    Term {
        id: 1,
        term_taxonomy_id: tt_id,
        name: "News".to_string(),
        slug: "news".to_string(),
        taxonomy: "category".to_string(),
        description: String::new(),
        parent_id: 0,
        count: 2,
    }
}

/// The toggle markup itself: one checkbox, one label, sun + moon
/// SVG icons, a screen-reader name, no emoji, no script.
fn assert_toggle_markup(html: &str, page: &str) {
    assert!(
        html.contains("id=\"modedark\""),
        "{page}: toggle checkbox missing"
    );
    assert_eq!(
        html.matches("id=\"modedark\"").count(),
        1,
        "{page}: toggle must appear exactly once"
    );
    assert!(
        html.contains("aria-label=\"Dark mode\""),
        "{page}: toggle has no accessible name"
    );
    assert!(
        html.contains("for=\"modedark\""),
        "{page}: toggle label is not wired to the checkbox"
    );
    assert!(
        html.contains("class=\"az-sr-only\""),
        "{page}: toggle has no screen-reader text"
    );
    // Moon (shows in light mode) and sun (shows in dark mode):
    // the Feather moon crescent and the sun circle + rays.
    assert!(
        html.contains("M21 12.79A9 9 0 1 1 11.21 3"),
        "{page}: moon icon missing"
    );
    assert!(
        html.contains("cx=\"12\" cy=\"12\" r=\"4\""),
        "{page}: sun icon missing"
    );
    // Script-free toggle: no inline <script> anywhere on the page.
    // The one external script the shell itself emits (/wl-client.js,
    // the PWA client script) is allowed — it is not the toggle.
    assert!(
        !html.contains("<script>"),
        "{page}: the toggle must stay script-free (renderer strips scripts)"
    );
    assert_eq!(
        html.matches("<script src=").count(),
        1,
        "{page}: exactly one external client script is expected"
    );
}

#[test]
fn toggle_present_visible_and_accessible_on_every_page_kind() {
    block_on(async {
        let (db, single_id, news_tt_id) = seeded_db().await;
        let opts = azuranook_opts();
        let home = render_home(&db, 1, 1, &opts).await.unwrap();
        assert_eq!(home.status, 200);
        assert_toggle_markup(&home.html, "home");
        let post = get_post_by_id(&db, 1, single_id).await.unwrap().unwrap();
        let single = render_single(&db, 1, &post, &opts).await.unwrap();
        assert_eq!(single.status, 200);
        assert_toggle_markup(&single.html, "single");
        assert!(
            single.html.contains("comment-form") || single.html.contains("First!"),
            "single: comments block did not render, {}",
            single.html.len()
        );
        let search = render_search_page(&db, 1, "Olamide", 1, &opts)
            .await
            .unwrap();
        assert_eq!(search.status, 200);
        assert_toggle_markup(&search.html, "search");
        let archive = render_term_archive(&db, 1, &news_term(news_tt_id), 1, &opts)
            .await
            .unwrap();
        assert_eq!(archive.status, 200);
        assert_toggle_markup(&archive.html, "category");
        // The toggle is un-hidden by dark.css (style.css hides it):
        // the file that ships the toggle must carry the override,
        // and must not re-hide the wrapper itself.
        assert!(
            DARK_CSS.contains(".modedark { display: inline-flex"),
            "dark.css must un-hide the toggle wrapper"
        );
        assert!(
            !DARK_CSS.contains(".modedark { display: none"),
            "dark.css must not hide the toggle wrapper"
        );
        // The checkbox stays keyboard-focusable: visually hidden,
        // never display:none.
        assert!(
            DARK_CSS.contains(".modedark .check { position: absolute;"),
            "dark.css must visually hide (not remove) the checkbox"
        );
        assert!(
            DARK_CSS.contains("#modedark:focus-visible ~ .iconmode"),
            "dark.css must give the toggle a visible focus ring"
        );
    });
}

#[test]
fn persisted_choice_and_os_preference_hooks_exist() {
    // The toggle works this page load through :has(); the persisted
    // choice works across loads through the server-set Night class
    // (cookie -> body.Night, integration follow-up); first visit
    // follows the OS through prefers-color-scheme, scoped so it
    // stops applying once a choice is stored (wl-theme-set).
    for needle in [
        "body.Night",
        "body:has(#modedark:checked)",
        "@media (prefers-color-scheme: dark)",
        "html:not(.wl-theme-set)",
        "color-scheme: dark",
    ] {
        assert!(
            DARK_CSS.contains(needle),
            "dark.css is missing the dark-context hook: {needle}"
        );
    }
    // The existing Night block in style.css is intact and still the
    // selector the server-set class keys off.
    assert!(
        STYLE_CSS.contains(":is(body.Night, body:has(#modedark:checked))"),
        "style.css Night block must stay intact"
    );
    assert!(
        HEADER_HTML.contains("<!-- wp:dark-mode-toggle /-->"),
        "header part must carry the dark-mode-toggle block (the block renders the #modedark checkbox, with `checked` from the stored choice)"
    );
    // The cookie wiring has landed (integration pass): a stored
    // dark choice renders `wl-theme-set` + `Night` + a checked
    // toggle in the first HTML; a stored light choice renders
    // `wl-theme-set` with an unchecked toggle; no stored choice
    // renders neither class (OS preference applies).
    assert_eq!(
        wordless_render::pages::theme_dark_from_cookie(None),
        None,
        "no cookie header means no stored choice"
    );
    assert_eq!(
        wordless_render::pages::theme_dark_from_cookie(Some(
            "wl_consent=granted; wl-theme=dark"
        )),
        Some(true),
        "wl-theme=dark parses"
    );
    assert_eq!(
        wordless_render::pages::theme_dark_from_cookie(Some("wl-theme=light; other=x")),
        Some(false),
        "wl-theme=light parses"
    );
    assert_eq!(
        wordless_render::pages::theme_dark_from_cookie(Some("wl-theme=bogus")),
        None,
        "an unknown wl-theme value means no stored choice"
    );
    block_on(async {
        let (db, _, _) = seeded_db().await;
        let mut dark = azuranook_opts();
        dark.theme_dark = Some(true);
        let home = render_home(&db, 1, 1, &dark).await.unwrap();
        assert!(
            home.html.contains("<html lang=\"en\" class=\"wl-theme-set\">"),
            "stored dark: <html> must carry wl-theme-set, {}",
            &home.html[..200]
        );
        assert!(
            home.html.contains("<body class=\"Night\">"),
            "stored dark: <body> must carry Night"
        );
        assert!(
            home.html.contains("id=\"modedark\" type=\"checkbox\" checked"),
            "stored dark: the toggle must render checked"
        );
        let mut light = azuranook_opts();
        light.theme_dark = Some(false);
        let home = render_home(&db, 1, 1, &light).await.unwrap();
        assert!(
            home.html.contains("<html lang=\"en\" class=\"wl-theme-set\">"),
            "stored light: <html> must carry wl-theme-set"
        );
        assert!(
            !home.html.contains("<body class=\"Night\">"),
            "stored light: <body> must not carry Night"
        );
        assert!(
            !home.html.contains("id=\"modedark\" type=\"checkbox\" checked"),
            "stored light: the toggle must render unchecked"
        );
        let home = render_home(&db, 1, 1, &azuranook_opts()).await.unwrap();
        assert!(
            home.html.contains("<html lang=\"en\">\n<head>"),
            "no stored choice: <html> must carry no theme class"
        );
        assert!(
            !home.html.contains("wl-theme-set"),
            "no stored choice: wl-theme-set must not appear"
        );
        assert!(
            !home.html.contains("<body class=\"Night\">"),
            "no stored choice: <body> must not carry Night"
        );
    });
    // Pages link the one served stylesheet — the wiring point that
    // carries dark.css once concatenated (see the dark.css header).
    block_on(async {
        let (db, _, _) = seeded_db().await;
        let home = render_home(&db, 1, 1, &azuranook_opts()).await.unwrap();
        assert!(
            home.html.contains("/theme.css?v="),
            "home must link /theme.css, the stylesheet dark.css ships in"
        );
    });
}

#[test]
fn dark_styles_cover_home_single_search_and_category_surfaces() {
    // One selector per surface the four page kinds render. If a
    // selector is missing here, that surface stays light in dark
    // mode — the test names the gap instead of letting it through.
    for needle in [
        // header / nav / ticker
        "#framebar",
        "#Home a",
        ".az-search",
        "#navbar-second",
        "#running-text",
        // hero + stream
        ".az-more-updates",
        ".az-slide-label a",
        ".post-outer",
        "article.post-card",
        ".post-thumbnail",
        ".wp-block-post-title a",
        "#more-news a",
        // sidebar
        ".widget h2",
        "#Label1",
        "#PopularPosts2",
        ".index-topik",
        ".az-cat-section",
        ".az-tag-list",
        // single
        ".wl-post-body",
        ".post-body",
        ".az-comment-pill",
        "#post-labels-bawah a",
        "#author-item",
        "#related-posts",
        "#related-updates",
        ".wl-post-nav-title",
        ".az-float-notif",
        ".breadcrumbs",
        // comments + search form
        ".comment-form",
        "form.az-search-form",
        // footer / ticker / toc / mobile menu
        ".wl-running-text",
        ".runningtext",
        "#footer1 #LinkList3",
        ".copy-right",
        ".toc-sidebar",
        "#menu-mobile",
    ] {
        assert!(
            DARK_CSS.contains(needle),
            "dark.css does not cover the surface: {needle}"
        );
    }
    // The AA-checked palette this layer standardises on (see the
    // dark.css header for the measured ratios).
    for hex in ["#7fb0e6", "#a7b6c2", "#ff8a5c", "#e9ebee", "#15202b", "#253341", "#FFD200"] {
        assert!(DARK_CSS.contains(hex), "dark.css is missing palette colour {hex}");
    }
    // Zero third-party requests: no URLs at all in the dark layer.
    assert!(!DARK_CSS.contains("http://"), "dark.css must not fetch http:// URLs");
    assert!(!DARK_CSS.contains("https://"), "dark.css must not fetch https:// URLs");
    assert!(!DARK_CSS.contains("url("), "dark.css must not reference external files");
    // No emoji as icons, in the CSS or the toggle markup.
    for emoji in ["🌙", "☀", "🌚", "🌞", "🔆"] {
        assert!(!DARK_CSS.contains(emoji), "dark.css must not use emoji {emoji}");
        assert!(!HEADER_HTML.contains(emoji), "header toggle must not use emoji {emoji}");
    }
    // Light-mode fidelity (CDP catch, round 2): variables whose
    // light value differs per rule must NOT be set on :root, or
    // they would paint light mode with a dark/shared value (the
    // second navbar went dark in light mode when --az-panel-2 sat
    // on :root). They live only in the dark contexts; light mode
    // gets each rule's own exact fallback instead.
    let root_start = DARK_CSS.find(":root {").expect("dark.css has a :root block");
    let root_end = DARK_CSS[root_start..]
        .find('}')
        .expect(":root block closes")
        + root_start;
    let root_block = &DARK_CSS[root_start..root_end];
    for var in [
        "--az-panel:",
        "--az-panel-2:",
        "--az-border:",
        "--az-ink:",
        "--az-muted:",
        "--az-link:",
        "--az-title:",
    ] {
        assert!(
            !root_block.contains(var),
            ":root must not define {var} (its light value varies per rule)"
        );
    }
}


/// Live-seed render: the 29 real posts from the live Blogger feed
/// (`tests/fixtures/azuranook-live-seed.json`), rendered through the
/// real home + single path with the shipped default layout, written
/// to `$AZ_DARK_VERIFY_OUT` (home.html / single.html) for the CDP
/// visual pass at 1920px and true 390px. Mirrors the
/// `azuranook_live_seed_renders_home_and_single` lib test, which is
/// the reference for this fixture — this copy exists so the dark
/// visual pass does not depend on lib-test code while a sibling
/// workstream has it mid-edit.
#[test]
fn live_seed_renders_home_and_single_for_visual_check() {
    block_on(async {
        let seed: serde_json::Value = serde_json::from_str(include_str!(
            "fixtures/azuranook-live-seed.json"
        ))
        .expect("live seed fixture parses");
        let db = SqliteDb::new();
        db.set_option_raw("blogname", "\"Azura Nook\"").await;
        let mut term_ids: std::collections::HashMap<String, i64> =
            std::collections::HashMap::new();
        let mut single_id = 0i64;
        let single_slug = seed["single_slug"].as_str().unwrap();
        for p in seed["posts"].as_array().unwrap() {
            let title = p["title"].as_str().unwrap();
            let slug = p["slug"].as_str().unwrap();
            let date = p["published"].as_str().unwrap();
            let mut attachment = 0i64;
            if let Some(file) = p["featured_file"].as_str() {
                attachment = db
                    .insert_post(file, "", "", file, date)
                    .await;
                // Attachment rows are posts too in this harness; fix
                // the type the way the lib test's insert does.
                db.prepare("UPDATE wp_posts SET post_type = 'attachment', post_status = 'inherit' WHERE ID = ?")
                    .bind(vec![Param::Integer(attachment)])
                    .run()
                    .await
                    .unwrap();
                db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_wp_attached_file', ?, 1)")
                    .bind(vec![Param::Integer(attachment), Param::Text(format!("az/{file}"))]).run().await.unwrap();
                db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_wp_attachment_metadata', ?, 1)")
                    .bind(vec![Param::Integer(attachment), Param::Text(format!("{{\"filename\":\"{file}\",\"size\":1000,\"alt\":\"{}\",\"decorative\":false}}", title.replace('"', "")))]).run().await.unwrap();
            }
            let id = db
                .insert_post(
                    title,
                    p["content_html"].as_str().unwrap(),
                    p["excerpt"].as_str().unwrap(),
                    slug,
                    date,
                )
                .await;
            if slug == single_slug {
                single_id = id;
            }
            if attachment != 0 {
                db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_thumbnail_id', ?, 1)")
                    .bind(vec![Param::Integer(id), Param::Text(attachment.to_string())]).run().await.unwrap();
            }
            db.prepare("UPDATE wp_posts SET post_modified = ?, post_modified_gmt = ? WHERE ID = ?")
                .bind(vec![Param::Text(p["updated"].as_str().unwrap().to_string()), Param::Text(p["updated"].as_str().unwrap().to_string()), Param::Integer(id)]).run().await.unwrap();
            for (i, label) in p["labels"].as_array().unwrap().iter().enumerate() {
                let name = label.as_str().unwrap().to_string();
                let taxonomy = if i == 0 { "category" } else { "post_tag" };
                let key = format!("{taxonomy}:{name}");
                let tt_id = match term_ids.get(&key) {
                    Some(v) => *v,
                    None => {
                        let slug = name
                            .to_lowercase()
                            .replace('&', "and")
                            .replace(' ', "-");
                        let term = db.prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES (?, ?, 0)")
                            .bind(vec![Param::Text(name.clone()), Param::Text(slug)]).run().await.unwrap();
                        let term_id = term.last_row_id.unwrap();
                        let tt = db.prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (?, ?, '', 0, 1)")
                            .bind(vec![Param::Integer(term_id), Param::Text(taxonomy.to_string())]).run().await.unwrap();
                        let tt_id = tt.last_row_id.unwrap();
                        term_ids.insert(key, tt_id);
                        tt_id
                    }
                };
                db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order) VALUES (?, ?, 0)")
                    .bind(vec![Param::Integer(id), Param::Integer(tt_id)]).run().await.unwrap();
            }
        }
        assert!(single_id > 0, "single post not seeded");
        let opts = azuranook_opts();
        let home = render_home(&db, 1, 1, &opts).await.unwrap();
        assert_eq!(home.status, 200);
        assert_toggle_markup(&home.html, "live-seed home");
        let post = get_post_by_id(&db, 1, single_id).await.unwrap().unwrap();
        let single = render_single(&db, 1, &post, &opts).await.unwrap();
        assert_eq!(single.status, 200);
        assert_toggle_markup(&single.html, "live-seed single");
        assert!(
            single.html.contains("Thursday, August 1, 2024"),
            "live-seed single is the 1 Aug 2024 post"
        );
        assert!(single.html.contains("Related Updates"));
        // Search + category archive, same seed: the dark layer must
        // cover them too, and the toggle must be on them as well.
        let search = render_search_page(&db, 1, "Olamide", 1, &opts)
            .await
            .unwrap();
        assert_eq!(search.status, 200);
        assert_toggle_markup(&search.html, "live-seed search");
        let news_tt = term_ids["category:News"];
        let archive = render_term_archive(
            &db,
            1,
            &Term {
                id: 1,
                term_taxonomy_id: news_tt,
                name: "News".to_string(),
                slug: "news".to_string(),
                taxonomy: "category".to_string(),
                description: String::new(),
                parent_id: 0,
                count: 1,
            },
            1,
            &opts,
        )
        .await
        .unwrap();
        assert_eq!(archive.status, 200);
        assert_toggle_markup(&archive.html, "live-seed category");
        if let Ok(out) = std::env::var("AZ_DARK_VERIFY_OUT") {
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(format!("{out}/home.html"), &home.html).unwrap();
            std::fs::write(format!("{out}/single.html"), &single.html).unwrap();
            std::fs::write(format!("{out}/search.html"), &search.html).unwrap();
            std::fs::write(format!("{out}/category.html"), &archive.html).unwrap();
            // Stored-choice variants (integration pass): the same
            // home with a dark cookie and a light cookie, so the
            // CDP pass can verify the first-HTML classes + checked
            // toggle with no JavaScript involved.
            let mut dark = azuranook_opts();
            dark.theme_dark = Some(true);
            let home_dark = render_home(&db, 1, 1, &dark).await.unwrap();
            std::fs::write(format!("{out}/home-dark.html"), &home_dark.html).unwrap();
            let mut light = azuranook_opts();
            light.theme_dark = Some(false);
            let home_light = render_home(&db, 1, 1, &light).await.unwrap();
            std::fs::write(format!("{out}/home-light.html"), &home_light.html).unwrap();
        }
    });
}
