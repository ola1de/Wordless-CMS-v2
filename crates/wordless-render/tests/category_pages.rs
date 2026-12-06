//! Azuranook category pages (round 2, workstream 4).
//!
//! The live-seed fixture (29 real posts from the Blogger feed)
//! renders through the real `render_term_archive` path with the
//! shipped Azuranook theme + default layout:
//!
//! * a populated category renders its posts, thumbnails and meta
//!   (orange label, relative date), the first item featured;
//! * pagination is present and correct (Entertainment has 11 posts,
//!   10 per page);
//! * an empty category renders a designed empty state and no other
//!   category's posts leak in — on the themed path and on the
//!   unthemed fallback;
//! * the category stylesheet is linked and self-contained (zero
//!   third-party requests).
//!
//! Run with `AZURANOOK_CAT_VERIFY_OUT=<dir>` to write the rendered
//! pages out for screenshot comparison (mirrors the round-1
//! `AZURANOOK_VERIFY_OUT` harness).

#[path = "../src/test_support.rs"]
mod test_support;

use std::collections::{BTreeMap, HashMap};

use futures_executor::block_on;
use test_support::SqliteDb;
use wordless_db::{Db, Param};
use wordless_layouts::LayoutDocument;
use wordless_render::pages::{
    get_term_by_taxonomy_id, render_term_archive, RenderOptions, ThemeView,
};

const SEED: &str = include_str!("fixtures/azuranook-live-seed.json");
const CATEGORY_CSS: &str = include_str!("../../../themes/azuranook/assets/category.css");

/// The Azuranook replica theme's files as a themed `RenderOptions`,
/// with an optional layout document (the shipped default, or a
/// saved one). Mirrors the `azuranook_opts` helper in the crate's
/// own unit tests.
fn azuranook_opts(layout: Option<LayoutDocument>) -> RenderOptions {
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    for (path, content) in wordless_themes::AZURANOOK_THEME_FILES {
        files.insert(path.to_string(), content.to_string());
    }
    files.insert(
        "theme.json".to_string(),
        wordless_themes::AZURANOOK_THEME_JSON.to_string(),
    );
    RenderOptions {
        theme: Some(ThemeView {
            kind: "block".to_string(),
            files,
            stylesheet_hash: "abc123".to_string(),
        }),
        layout_document: layout,
        site_id: 1,
        ..RenderOptions::default()
    }
}

/// Seed the 29 live-seed posts (featured image via `_thumbnail_id`,
/// first label as the category) plus an empty "Scholarships"
/// category with a description, and a description on News.
/// Returns the db and a category-name → term_taxonomy_id map.
async fn seed_live_db() -> (SqliteDb, HashMap<String, i64>) {
    let seed: serde_json::Value = serde_json::from_str(SEED).expect("live seed fixture parses");
    let db = SqliteDb::new();
    db.set_option_raw("blogname", "\"Azura Nook\"").await;
    let mut term_ids: HashMap<String, i64> = HashMap::new();
    for p in seed["posts"].as_array().unwrap() {
        let title = p["title"].as_str().unwrap();
        let slug = p["slug"].as_str().unwrap();
        let date = p["published"].as_str().unwrap();
        let mut attachment = 0i64;
        if let Some(file) = p["featured_file"].as_str() {
            attachment = db
                .insert_post(file, "", "", "inherit", file, "attachment", date, 1)
                .await;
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
                "publish",
                slug,
                "post",
                date,
                1,
            )
            .await;
        if attachment != 0 {
            db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_thumbnail_id', ?, 1)")
                .bind(vec![Param::Integer(id), Param::Text(attachment.to_string())]).run().await.unwrap();
        }
        db.prepare("UPDATE wp_posts SET post_modified = ?, post_modified_gmt = ? WHERE ID = ?")
            .bind(vec![
                Param::Text(p["updated"].as_str().unwrap().to_string()),
                Param::Text(p["updated"].as_str().unwrap().to_string()),
                Param::Integer(id),
            ])
            .run()
            .await
            .unwrap();
        for (i, label) in p["labels"].as_array().unwrap().iter().enumerate() {
            let name = label.as_str().unwrap().to_string();
            let taxonomy = if i == 0 { "category" } else { "post_tag" };
            let key = format!("{taxonomy}:{name}");
            let tt_id = match term_ids.get(&key) {
                Some(v) => *v,
                None => {
                    let slug = name.to_lowercase().replace('&', "and").replace(' ', "-");
                    let term = db
                        .prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES (?, ?, 0)")
                        .bind(vec![Param::Text(name.clone()), Param::Text(slug)])
                        .run()
                        .await
                        .unwrap();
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
    // Empty category with a description: the round-1 known
    // limitation (heading-only) becomes the designed empty state.
    let term = db
        .prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES ('Scholarships', 'scholarships', 0)")
        .bind(vec![]).run().await.unwrap();
    let term_id = term.last_row_id.unwrap();
    let tt = db
        .prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (?, 'category', 'Funding opportunities for Nigerian students.', 0, 0)")
        .bind(vec![Param::Integer(term_id)]).run().await.unwrap();
    term_ids.insert("category:Scholarships".to_string(), tt.last_row_id.unwrap());
    // A description on a populated category, for the header line.
    let news_tt = term_ids["category:News"];
    db.prepare("UPDATE wp_term_taxonomy SET description = 'Nigerian and world news.' WHERE term_taxonomy_id = ?")
        .bind(vec![Param::Integer(news_tt)]).run().await.unwrap();
    (db, term_ids)
}

fn layout_doc() -> LayoutDocument {
    LayoutDocument::from_json(wordless_themes::AZURANOOK_DEFAULT_LAYOUT_JSON).unwrap()
}

fn dump(name: &str, html: &str) {
    if let Ok(dir) = std::env::var("AZURANOOK_CAT_VERIFY_OUT") {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(format!("{dir}/{name}"), html);
    }
}

/// The category list itself (`<div class="az-cat-list">…</div>`),
/// without the page chrome. "No other category's posts leak in"
/// is a property of this list: the sidebar's Trending / Most
/// Popular / breaking-news widgets are site-wide by design (the
/// same as on the home page) and do legitimately name other
/// categories' posts.
fn cat_list(html: &str) -> &str {
    let start = html.find("<div class=\"az-cat-list\">").unwrap_or(0);
    let end = html[start..]
        .find("<p class=\"az-cat-empty-cta\">")
        .map(|i| start + i)
        .unwrap_or(html.len());
    &html[start..end]
}

#[test]
fn category_page_renders_posts_thumbnails_meta_and_featured_first() {
    block_on(async {
        let (db, terms) = seed_live_db().await;
        let doc = layout_doc();
        let term = get_term_by_taxonomy_id(&db, 1, terms["category:Entertainment"])
            .await
            .unwrap()
            .unwrap();
        let page = render_term_archive(&db, 1, &term, 1, &azuranook_opts(Some(doc)))
            .await
            .unwrap();
        assert_eq!(page.status, 200);
        let html = &page.html;
        dump("entertainment-p1.html", html);
        // The themed template (not the fallback): category stylesheet
        // linked, designed header, term name as the <h1>.
        assert!(
            html.contains("<link rel=\"stylesheet\" href=\"/assets/category.css\">"),
            "{html}"
        );
        assert!(html.contains("class=\"az-cat-header\""), "{html}");
        assert!(
            html.contains("<h1 class=\"wp-block-query-title\">Entertainment</h1>"),
            "{html}"
        );
        // Header meta line: no description in the seed, so the count.
        assert!(html.contains("11 posts"), "{html}");
        // Orange category label on the cards.
        assert!(
            html.contains("<div class=\"wp-block-post-terms wl-term-chips\"><a href=\"/category/entertainment\">Entertainment</a></div>"),
            "{html}"
        );
        // Human date + relative age, thumbnails + short excerpts.
        assert!(html.contains("August 13, 2024"), "{html}");
        assert!(html.contains(" ago)"), "{html}");
        let list = cat_list(html);
        assert_eq!(
            list.matches("<figure class=\"wp-block-post-featured-image\">")
                .count(),
            10,
            "{list}"
        );
        assert!(list.contains("wp-block-post-excerpt"), "{list}");
        // Featured first item: the newest post is the first card.
        let first_card = list
            .find("<article class=\"post-card\">")
            .expect("first card");
        let first_title = list.find("Eksu Anthem").expect("newest title");
        assert!(first_card < first_title, "{list}");
        let second_card = list[first_card + 1..]
            .find("<article class=\"post-card\">")
            .map(|i| i + first_card + 1)
            .expect("second card");
        assert!(first_title < second_card, "{list}");
        assert_eq!(
            list.matches("<article class=\"post-card\">").count(),
            10,
            "{list}"
        );
        // Sidebar is the homepage's (sidebar-desk + sidebar), not
        // the bare "widgets" area the old template named.
        assert!(
            html.contains("data-wl-widget-area=\"sidebar-desk\""),
            "{html}"
        );
        assert!(html.contains("data-wl-widget-area=\"sidebar\""), "{html}");
        assert!(!html.contains("data-wl-widget-area=\"widgets\""), "{html}");
        // No other category's posts leak into the list.
        assert!(
            !list.contains("US election: Obama endorses Kamala Harris"),
            "{list}"
        );
        assert!(
            !list.contains("Fireboy in tears after performing with Ed Sheeran"),
            "{list}"
        );
        // No third-party asset requests: images are local /media/.
        assert!(!html.contains("src=\"http"), "{html}");
        assert!(!html.contains("@import"), "{html}");
    });
}

#[test]
fn category_pagination_is_present_and_correct() {
    block_on(async {
        let (db, terms) = seed_live_db().await;
        let doc = layout_doc();
        let term = get_term_by_taxonomy_id(&db, 1, terms["category:Entertainment"])
            .await
            .unwrap()
            .unwrap();
        let p1 = render_term_archive(&db, 1, &term, 1, &azuranook_opts(Some(doc.clone())))
            .await
            .unwrap();
        let p2 = render_term_archive(&db, 1, &term, 2, &azuranook_opts(Some(doc)))
            .await
            .unwrap();
        assert_eq!(p1.status, 200);
        assert_eq!(p2.status, 200);
        dump("entertainment-p2.html", &p2.html);
        let list1 = cat_list(&p1.html);
        let list2 = cat_list(&p2.html);
        // Page 1: 10 cards, an Older link to page 2, no page 3.
        assert_eq!(
            list1.matches("<article class=\"post-card\">").count(),
            10,
            "{list1}"
        );
        assert!(
            p1.html.contains("href=\"/category/entertainment?page=2\""),
            "{}",
            p1.html
        );
        assert!(p1.html.contains("Older"), "{}", p1.html);
        assert!(list1.contains("Eksu Anthem"), "{list1}");
        assert!(!list1.contains("Fireboy in tears"), "{list1}");
        // Page 2: the 11th (oldest) post only, a Newer link back.
        assert_eq!(
            list2.matches("<article class=\"post-card\">").count(),
            1,
            "{list2}"
        );
        assert!(
            p2.html.contains("href=\"/category/entertainment?page=1\""),
            "{}",
            p2.html
        );
        assert!(p2.html.contains("Newer"), "{}", p2.html);
        assert!(!p2.html.contains("page=3"), "{}", p2.html);
        assert!(list2.contains("Fireboy in tears"), "{list2}");
        assert!(!list2.contains("Eksu Anthem"), "{list2}");
    });
}

#[test]
fn category_header_shows_description_and_count_when_available() {
    block_on(async {
        let (db, terms) = seed_live_db().await;
        let doc = layout_doc();
        let term = get_term_by_taxonomy_id(&db, 1, terms["category:News"])
            .await
            .unwrap()
            .unwrap();
        let page = render_term_archive(&db, 1, &term, 1, &azuranook_opts(Some(doc)))
            .await
            .unwrap();
        assert_eq!(page.status, 200);
        dump("news-p1.html", &page.html);
        assert!(
            page.html
                .contains("<h1 class=\"wp-block-query-title\">News</h1>"),
            "{}",
            page.html
        );
        assert!(
            page.html.contains("Nigerian and world news."),
            "{}",
            page.html
        );
        assert!(page.html.contains("7 posts"), "{}", page.html);
    });
}

#[test]
fn empty_category_renders_designed_empty_state_without_leaks() {
    block_on(async {
        let (db, terms) = seed_live_db().await;
        let doc = layout_doc();
        let term = get_term_by_taxonomy_id(&db, 1, terms["category:Scholarships"])
            .await
            .unwrap()
            .unwrap();
        let page = render_term_archive(&db, 1, &term, 1, &azuranook_opts(Some(doc)))
            .await
            .unwrap();
        assert_eq!(page.status, 200);
        let html = &page.html;
        dump("scholarships.html", html);
        assert!(
            html.contains("<h1 class=\"wp-block-query-title\">Scholarships</h1>"),
            "{html}"
        );
        // Description + count in the header meta line.
        assert!(
            html.contains("Funding opportunities for Nigerian students."),
            "{html}"
        );
        assert!(html.contains("No posts yet"), "{html}");
        // The engine's empty paragraph (dressed by category.css) and
        // the browse link that only shows on an empty category.
        assert!(html.contains("No posts found."), "{html}");
        assert!(html.contains("Browse the latest stories"), "{html}");
        // No cards, no pagination, and no post from any other
        // category leaks into the list.
        let list = cat_list(html);
        assert_eq!(
            list.matches("<article class=\"post-card\">").count(),
            0,
            "{list}"
        );
        assert!(!html.contains("class=\"pagination\""), "{html}");
        for title in [
            "Eksu Anthem",
            "US election: Obama endorses Kamala Harris",
            "Adekunle Gold appreciates Olamide for career boost",
        ] {
            assert!(!list.contains(title), "{list}");
        }
        // The unthemed fallback renders the same designed empty
        // state (full markup, no posts either).
        let plain = render_term_archive(&db, 1, &term, 1, &RenderOptions::default())
            .await
            .unwrap();
        assert_eq!(plain.status, 200);
        assert!(
            plain.html.contains("Category: Scholarships"),
            "{}",
            plain.html
        );
        assert!(plain.html.contains("az-cat-empty"), "{}", plain.html);
        assert!(
            plain.html.contains("No posts in Scholarships yet"),
            "{}",
            plain.html
        );
        assert!(
            plain.html.contains("Browse the latest stories"),
            "{}",
            plain.html
        );
        assert!(!plain.html.contains("Eksu Anthem"), "{}", plain.html);
    });
}

#[test]
fn category_stylesheet_is_self_contained() {
    // Zero third-party requests: no remote url() fetch and no
    // @import. (The inline SVG data URI carries the
    // `xmlns='http://www.w3.org/2000/svg'` namespace identifier —
    // a string, never fetched — so the check targets url(http…),
    // not the bare substring.)
    assert!(!CATEGORY_CSS.contains("url(http"), "{CATEGORY_CSS}");
    assert!(!CATEGORY_CSS.contains("url(\"http"), "{CATEGORY_CSS}");
    assert!(!CATEGORY_CSS.contains("url('http"), "{CATEGORY_CSS}");
    assert!(!CATEGORY_CSS.contains("@import"), "{CATEGORY_CSS}");
    assert!(
        CATEGORY_CSS.contains("data:image/svg+xml"),
        "{CATEGORY_CSS}"
    );
    for selector in [
        ".az-cat-header",
        ".az-cat-list > p",
        ".az-cat-empty-cta",
        ":focus-visible",
        "aspect-ratio",
        "@media (max-width: 768px)",
    ] {
        assert!(
            CATEGORY_CSS.contains(selector),
            "category.css missing {selector}"
        );
    }
}
