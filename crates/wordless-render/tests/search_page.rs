//! Search redesign tests (Azuranook round 2, workstream 3).
//!
//! End-to-end through the public `render_search_page`: the index
//! path really returns matches, a nonsense term gets the designed
//! empty state, suggestions return index tokens, cards carry
//! thumbnail/category/title/date/excerpt with highlighted terms,
//! and pagination numbers across pages. The themed assertions use
//! the embedded Azuranook files (which `include_str!` the theme on
//! disk at compile time, so the redesigned `search.html` is what
//! renders) and write the rendered pages to
//! `AZURANOOK_VERIFY_OUT` for the screenshot pass, mirroring the
//! live-seed test in `pages.rs`.

#[path = "../src/test_support.rs"]
mod test_support;

use std::collections::BTreeMap;

use futures_executor::block_on;
use test_support::SqliteDb;
use wordless_db::{Db, Param};
use wordless_render::pages::{render_search_page, RenderOptions, ThemeView};
use wordless_search::{index_entity, suggest, KIND_COURSE, KIND_POST};

fn seeded_db() -> SqliteDb {
    let db = SqliteDb::new();
    block_on(async {
        db.set_option_raw("blogname", "\"Azura Nook\"").await;
        db.set_option_raw("siteurl", "\"http://localhost:8787\"")
            .await;
    });
    db
}

fn opts() -> RenderOptions {
    RenderOptions::default()
}

fn azuranook_opts() -> RenderOptions {
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    for (path, content) in wordless_themes::AZURANOOK_THEME_FILES {
        files.insert(path.to_string(), content.to_string());
    }
    files.insert(
        "theme.json".to_string(),
        wordless_themes::AZURANOOK_THEME_JSON.to_string(),
    );
    let layout = wordless_layouts::LayoutDocument::from_json(
        wordless_themes::AZURANOOK_DEFAULT_LAYOUT_JSON,
    )
    .unwrap();
    RenderOptions {
        theme: Some(ThemeView {
            kind: "block".to_string(),
            files,
            stylesheet_hash: "abc123".to_string(),
        }),
        layout_document: Some(layout),
        site_id: 1,
        ..RenderOptions::default()
    }
}

/// Insert a published post with terms (first label = category, rest
/// = tags) and, when `featured_file` is given, a `_thumbnail_id`
/// attachment exactly like the live-seed test does. Returns the id.
async fn seed_post(
    db: &SqliteDb,
    title: &str,
    content: &str,
    excerpt: &str,
    slug: &str,
    labels: &[&str],
    featured_file: Option<&str>,
) -> i64 {
    let date = "2024-08-01T00:00:00.000Z";
    let mut attachment = 0i64;
    if let Some(file) = featured_file {
        attachment = db
            .insert_post(file, "", "", "inherit", file, "attachment", date, 1)
            .await;
        db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_wp_attached_file', ?, 1)")
            .bind(vec![Param::Integer(attachment), Param::Text(format!("az/{file}"))]).run().await.unwrap();
        db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_wp_attachment_metadata', ?, 1)")
            .bind(vec![Param::Integer(attachment), Param::Text(format!("{{\"filename\":\"{file}\",\"size\":1000,\"alt\":\"{title}\",\"decorative\":false}}"))]).run().await.unwrap();
    }
    let id = db
        .insert_post(title, content, excerpt, "publish", slug, "post", date, 1)
        .await;
    if attachment != 0 {
        db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_thumbnail_id', ?, 1)")
            .bind(vec![Param::Integer(id), Param::Text(attachment.to_string())]).run().await.unwrap();
    }
    for (i, label) in labels.iter().enumerate() {
        let taxonomy = if i == 0 { "category" } else { "post_tag" };
        let slug = label.to_lowercase().replace(' ', "-");
        let term = db
            .prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES (?, ?, 0)")
            .bind(vec![Param::Text(label.to_string()), Param::Text(slug)])
            .run()
            .await
            .unwrap();
        let term_id = term.last_row_id.unwrap();
        let tt = db
            .prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (?, ?, '', 0, 1)")
            .bind(vec![Param::Integer(term_id), Param::Text(taxonomy.to_string())])
            .run()
            .await
            .unwrap();
        db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order) VALUES (?, ?, 0)")
            .bind(vec![Param::Integer(id), Param::Integer(tt.last_row_id.unwrap())]).run().await.unwrap();
    }
    id
}

async fn index_post(db: &SqliteDb, id: i64, title: &str, text: &str, url: &str) {
    index_entity(db, 1, KIND_POST, id, title, text, "", url, "2024-08-01T00:00:00.000Z")
        .await
        .unwrap();
}

#[test]
fn index_backed_search_returns_matches_with_highlighting() {
    let db = seeded_db();
    block_on(async {
        let wolf = seed_post(
            &db,
            "Wolf Guide",
            "<p>A guide about wolves in the wild.</p>",
            "A guide about wolves in the wild.",
            "wolf-guide",
            &["News"],
            Some("img01_0.jpg"),
        )
        .await;
        let pack = seed_post(
            &db,
            "Wolf Pack",
            "<p>The pack runs at dawn; wolves hunt together.</p>",
            "The pack runs at dawn.",
            "wolf-pack",
            &["Sports"],
            None,
        )
        .await;
        seed_post(
            &db,
            "Other",
            "<p>Nothing relevant here.</p>",
            "Nothing relevant.",
            "other",
            &["Tech"],
            None,
        )
        .await;
        index_post(&db, wolf, "Wolf Guide", "A guide about wolves in the wild.", "/wolf-guide").await;
        index_post(&db, pack, "Wolf Pack", "The pack runs at dawn; wolves hunt together.", "/wolf-pack").await;

        let page = render_search_page(&db, 1, "wolves", 1, &opts())
            .await
            .unwrap();
        let html = &page.html;
        assert!(html.contains("Wolf Guide"), "{html}");
        assert!(html.contains("Wolf Pack"), "{html}");
        assert!(!html.contains(">Other<"), "{html}");
        // The legacy count line is kept verbatim.
        assert!(html.contains("2 results."), "{html}");
        // The matching term is marked in the excerpt.
        assert!(html.contains("<mark>wolves</mark>"), "{html}");
        // Cards carry thumbnail, category, date, excerpt.
        assert!(html.contains("az-search-card"), "{html}");
        assert!(html.contains("/category/news"), "{html}");
        assert!(html.contains("August 1, 2024"), "{html}");
        assert!(html.contains("A guide about"), "{html}");
        // The designed form keeps the ids /wl-client.js wires, and
        // no inline script is ever emitted.
        assert!(html.contains("id=\"wl-search-q\""), "{html}");
        assert!(html.contains("<datalist id=\"wl-suggest\">"), "{html}");
        assert!(!html.contains("<script>"), "{html}");
    });
}

#[test]
fn search_falls_back_when_index_holds_only_other_kinds() {
    // Regression: the render `search_posts` used to decide the fallback
    // from the SITE-WIDE index count, so one stale course row in
    // `wl_search_index` on staging made it take the index path and
    // return 0 hits for post/page search — the HTML search page said
    // "0 results for osimhen" live while `/api/search` (kind-aware)
    // found the post. Index only a course row, then search for a
    // real post term: the LIKE fallback must run and find it.
    let db = seeded_db();
    block_on(async {
        seed_post(
            &db,
            "Wolf Guide",
            "<p>A guide about wolves in the wild.</p>",
            "A guide about wolves in the wild.",
            "wolf-guide",
            &["News"],
            None,
        )
        .await;
        index_entity(
            &db,
            1,
            KIND_COURSE,
            30,
            "Mathematics Basics",
            "Algebra and arithmetic for beginners.",
            "maths",
            "/school/courses/mathematics-basics",
            "2024-08-01T00:00:00.000Z",
        )
        .await
        .unwrap();

        let page = render_search_page(&db, 1, "wolves", 1, &opts())
            .await
            .unwrap();
        let html = &page.html;
        assert!(html.contains("Wolf Guide"), "{html}");
        assert!(html.contains("1 result for \u{201c}wolves\u{201d}"), "{html}");
        assert!(html.contains("1 result."), "{html}");
        assert!(!html.contains("0 results"), "{html}");
    });
}

#[test]
fn nonsense_term_renders_designed_empty_state() {
    let db = seeded_db();
    block_on(async {
        let page = render_search_page(&db, 1, "zzz-no-match", 1, &opts())
            .await
            .unwrap();
        let html = &page.html;
        assert!(html.contains("0 results."), "{html}");
        assert!(html.contains("az-search-empty"), "{html}");
        assert!(html.contains("role=\"status\""), "{html}");
        assert!(html.contains("Back to the homepage"), "{html}");
        assert!(!html.contains("<article class=\"az-search-card\""), "{html}");
    });
}

#[test]
fn suggestions_return_index_tokens() {
    let db = seeded_db();
    block_on(async {
        let id = seed_post(
            &db,
            "Wolf Guide",
            "<p>About wolves.</p>",
            "About wolves.",
            "wolf-guide",
            &["News"],
            None,
        )
        .await;
        index_post(&db, id, "Wolf Guide", "About wolves in the wild.", "/wolf-guide").await;
        let found = suggest(&db, 1, "wol", 8).await.unwrap();
        assert!(found.iter().any(|t| t == "wolves"), "{found:?}");
        let none = suggest(&db, 1, "zzz", 8).await.unwrap();
        assert!(none.is_empty(), "{none:?}");
    });
}

#[test]
fn pagination_numbers_across_pages() {
    let db = seeded_db();
    block_on(async {
        for n in 1..=12 {
            let title = format!("News item {n}");
            let slug = format!("news-item-{n}");
            let id = seed_post(
                &db,
                &title,
                "<p>Daily news roundup.</p>",
                "Daily news roundup.",
                &slug,
                &["News"],
                None,
            )
            .await;
            index_post(&db, id, &title, "Daily news roundup.", &format!("/{slug}")).await;
        }
        // Default posts_per_page is 10: page 1 holds ten cards and
        // a numbered link to page 2; page 2 holds the last two.
        let p1 = render_search_page(&db, 1, "news", 1, &opts())
            .await
            .unwrap();
        assert_eq!(
            p1.html.matches("<article class=\"az-search-card\"").count(),
            10,
            "{}",
            p1.html
        );
        assert!(p1.html.contains("az-pagination"), "{}", p1.html);
        assert!(
            p1.html.contains("/search?page=2&amp;q=news"),
            "{}",
            p1.html
        );
        assert!(p1.html.contains("12 results."), "{}", p1.html);
        let p2 = render_search_page(&db, 1, "news", 2, &opts())
            .await
            .unwrap();
        assert_eq!(
            p2.html.matches("<article class=\"az-search-card\"").count(),
            2,
            "{}",
            p2.html
        );
        assert!(p2.html.contains("aria-current=\"page\">2<"), "{}", p2.html);
    });
}

#[test]
fn themed_search_page_renders_redesigned_template() {
    let seed: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/azuranook-live-seed.json"))
            .expect("live seed fixture parses");
    let db = seeded_db();
    block_on(async {
        // Seed the 29 real posts (same shape as the live-seed test
        // in pages.rs) and index them, so the themed page searches
        // real titles and content.
        for p in seed["posts"].as_array().unwrap() {
            let title = p["title"].as_str().unwrap();
            let slug = p["slug"].as_str().unwrap();
            let labels: Vec<&str> = p["labels"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l.as_str().unwrap())
                .collect();
            let id = seed_post(
                &db,
                title,
                p["content_html"].as_str().unwrap(),
                p["excerpt"].as_str().unwrap(),
                slug,
                &labels,
                p["featured_file"].as_str(),
            )
            .await;
            index_post(
                &db,
                id,
                title,
                p["content_html"].as_str().unwrap(),
                &format!("/{slug}"),
            )
            .await;
        }
        let page = render_search_page(&db, 1, "Osimhen", 1, &azuranook_opts())
            .await
            .unwrap();
        let html = &page.html;
        assert_eq!(page.status, 200);
        // The redesigned template: its own form, its own section,
        // cards built from the blocks.
        assert!(html.contains("id=\"wl-search-q-main\""), "{html}");
        assert!(html.contains("az-search-results"), "{html}");
        assert!(html.contains("wp-block-post-featured-image"), "{html}");
        assert!(html.contains("wp-block-post-title"), "{html}");
        // The count travels through ctx.title into query-title.
        assert!(html.contains("results for"), "{html}");
        assert!(html.contains("Osimhen"), "{html}");
        // Themed <mark> highlighting (integration pass): the
        // matching term is wrapped in the card title — the
        // wp:post-title arm highlights on the search kind — while
        // the heading keeps the plain query text.
        assert!(html.contains("<mark>Osimhen</mark>"), "{html}");
        // A real matching card: category chip, human date, excerpt.
        assert!(html.contains("Sports"), "{html}");
        assert!(html.contains("2024"), "{html}");
        // No inline script; the only script src is /wl-client.js.
        assert!(!html.contains("<script>"), "{html}");
        assert_eq!(html.matches("<script src=").count(), 1, "{html}");
        // Empty themed search: the query's own "No posts found."
        // plus the hint block (CSS shows it only when empty).
        let empty = render_search_page(&db, 1, "zzz-no-match", 1, &azuranook_opts())
            .await
            .unwrap();
        assert!(empty.html.contains("No posts found."), "{}", empty.html);
        assert!(empty.html.contains("az-search-empty-hint"), "{}", empty.html);
        assert!(empty.html.contains("0 results for"), "{}", empty.html);

        if let Ok(out) = std::env::var("AZURANOOK_VERIFY_OUT") {
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(format!("{out}/search.html"), &page.html).unwrap();
            std::fs::write(format!("{out}/search-empty.html"), &empty.html).unwrap();
            let fallback = render_search_page(&db, 1, "Osimhen", 1, &opts())
                .await
                .unwrap();
            std::fs::write(format!("{out}/search-fallback.html"), &fallback.html).unwrap();
        }
    });
}
