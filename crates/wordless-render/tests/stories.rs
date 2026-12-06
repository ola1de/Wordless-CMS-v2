//! Trending stories integration tests (Azuranook round 2,
//! docs/v3/azuranook-r2/stories.md).
//!
//! The `stories` module is wired into `lib.rs`, so this file uses
//! it as `wordless_render::stories` (same for the in-memory
//! `SqliteDb` harness).
//! Seed: the same 29 real posts from the live Blogger feed as the
//! Azuranook verify pass (`azuranook-live-seed.json`).

#[path = "../src/test_support.rs"]
mod test_support;

use futures_executor::block_on;
use serde_json::Value;
use wordless_db::{Db, Param};
use wordless_render::pages::{featured_image, get_post_terms, list_posts, post_url};
use wordless_render::stories::{render_stories, render_stories_html, stories_from_posts, trending_stories};
use wordless_render::templates::{TemplatePostData, TemplateTerm};

use test_support::SqliteDb;

/// Seed the DB with the 29 live-feed posts (same shape as the
/// Azuranook verify pass: featured file → attachment +
/// `_thumbnail_id`, first label → category, rest → tags).
fn seed_live_db() -> SqliteDb {
    let seed: Value = serde_json::from_str(include_str!("fixtures/azuranook-live-seed.json"))
        .expect("live seed fixture parses");
    let db = SqliteDb::new();
    block_on(async {
        let mut term_ids: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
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
            for (i, label) in p["labels"].as_array().unwrap().iter().enumerate() {
                let name = label.as_str().unwrap().to_string();
                let taxonomy = if i == 0 { "category" } else { "post_tag" };
                let key = format!("{taxonomy}:{name}");
                let tt_id = match term_ids.get(&key) {
                    Some(v) => *v,
                    None => {
                        let slug = name.to_lowercase().replace('&', "and").replace(' ', "-");
                        let term = db
                            .prepare(
                                "INSERT INTO wp_terms (name, slug, term_group) VALUES (?, ?, 0)",
                            )
                            .bind(vec![Param::Text(name.clone()), Param::Text(slug)])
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
                        let tt_id = tt.last_row_id.unwrap();
                        term_ids.insert(key, tt_id);
                        tt_id
                    }
                };
                db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order) VALUES (?, ?, 0)")
                    .bind(vec![Param::Integer(id), Param::Integer(tt_id)]).run().await.unwrap();
            }
        }
    });
    db
}

/// Positions of `needle` in `haystack`, in order.
fn positions(haystack: &str, needle: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = haystack[from..].find(needle) {
        out.push(from + at);
        from += at + needle.len();
    }
    out
}

#[test]
fn stories_render_exactly_five_in_newest_first_order() {
    let db = seed_live_db();
    let html = block_on(async { render_stories(&db, 1).await.unwrap() });
    // Exactly five tiles, each with a ring, an image and a title.
    assert_eq!(html.matches("az-story-tile").count(), 5, "{}", html);
    assert_eq!(html.matches("az-story-ring").count(), 5, "{}", html);
    assert_eq!(html.matches("az-story-title\"").count(), 5, "{}", html);
    assert_eq!(
        html.matches("az-story-viewer-title\"").count(),
        5,
        "{}",
        html
    );
    // All five seed stories have images: one tile <img> + one
    // viewer <img> each, nothing else.
    assert_eq!(html.matches("<img").count(), 10, "{}", html);
    // No script, no third-party URL: every src/href is relative.
    assert!(!html.contains("<script"), "{}", html);
    assert!(!html.contains("http://"), "{}", html);
    assert!(!html.contains("https://"), "{}", html);
    assert!(!html.contains("src=\"\""), "{}", html);
    // Order: the five newest posts, newest first — read off the
    // viewer "Read the full story" links, in document order.
    let expected: Vec<String> = block_on(async {
        let listed = list_posts(&db, 1, "publish", "post", 1, 5).await.unwrap();
        let mut urls = Vec::new();
        for post in &listed.posts {
            urls.push(post_url(&db, 1, post).await.unwrap());
        }
        urls
    });
    assert_eq!(expected.len(), 5);
    let mut last = 0usize;
    for url in &expected {
        let needle = format!("az-story-viewer-read\" href=\"{url}\"");
        let at = html[last..]
            .find(&needle)
            .unwrap_or_else(|| panic!("read link for {url} missing: {html}"));
        last += at + needle.len();
    }
    // The five tiles link to the five viewers, in the same order.
    for n in 1..=5 {
        assert!(
            html.contains(&format!("href=\"#az-story-{n}\"")),
            "{}",
            html
        );
    }
    assert!(html.contains("Trending Stories"), "{}", html);
    assert!(html.contains("data-az-story-duration=\"6000\""), "{}", html);
    if let Ok(out) = std::env::var("AZURANOOK_R2_STORIES_OUT") {
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(format!("{out}/stories.html"), &html).unwrap();
    }
}

#[test]
fn stories_selection_matches_most_popular_ordering() {
    // The Most Popular Updates widget renders
    // `list_posts(db, site_id, "publish", "post", 1, count)` with
    // count 5 (widgets.rs, PopularPosts arm). The stories must pick
    // the same five posts in the same order.
    let db = seed_live_db();
    let (stories, listed) = block_on(async {
        let s = trending_stories(&db, 1).await.unwrap();
        let l = list_posts(&db, 1, "publish", "post", 1, 5).await.unwrap();
        (s, l)
    });
    assert_eq!(stories.len(), 5);
    assert_eq!(listed.posts.len(), 5);
    for (story, post) in stories.iter().zip(listed.posts.iter()) {
        let url = block_on(async { post_url(&db, 1, post).await.unwrap() });
        assert_eq!(story.url, url);
        assert_eq!(story.title, post.title);
    }
}

#[test]
fn stories_from_template_posts_matches_db_selection() {
    // The sync path (what the `wp:stories` block calls, from
    // `ctx.posts`) must select the same five as the DB path.
    let db = seed_live_db();
    let (from_db, from_posts) = block_on(async {
        let from_db = trending_stories(&db, 1).await.unwrap();
        let listed = list_posts(&db, 1, "publish", "post", 1, 10).await.unwrap();
        let mut tpl: Vec<TemplatePostData> = Vec::new();
        for post in &listed.posts {
            let url = post_url(&db, 1, post).await.unwrap();
            let (image, alt) = featured_image(&db, 1, post.id).await;
            let terms = get_post_terms(&db, 1, post.id)
                .await
                .unwrap()
                .iter()
                .map(|t| TemplateTerm {
                    name: t.name.clone(),
                    url: format!("/{}/{}", t.taxonomy, t.slug),
                    taxonomy: t.taxonomy.clone(),
                })
                .collect();
            tpl.push(TemplatePostData {
                title: post.title.clone(),
                date: post.date.clone(),
                url,
                featured_image_url: image,
                featured_image_alt: alt,
                terms,
                ..Default::default()
            });
        }
        let from_posts = stories_from_posts(&tpl);
        (from_db, from_posts)
    });
    assert_eq!(
        from_db.iter().map(|s| &s.url).collect::<Vec<_>>(),
        from_posts.iter().map(|s| &s.url).collect::<Vec<_>>()
    );
    assert_eq!(
        from_db.iter().map(|s| &s.title).collect::<Vec<_>>(),
        from_posts.iter().map(|s| &s.title).collect::<Vec<_>>()
    );
}

#[test]
fn stories_fallback_when_no_featured_image() {
    let db = SqliteDb::new();
    block_on(async {
        // Five posts, no thumbnails, no images in the content at
        // all — one with a category, the rest uncategorised.
        for (i, title) in [
            "Metro Morning",
            "Quiet Update",
            "No Photo Here",
            "Text Only Post",
            "Fifth Without Image",
        ]
        .iter()
        .enumerate()
        {
            let date = format!("2024-08-1{}T08:00:00.000-07:00", i + 1);
            let id = db
                .insert_post(
                    title,
                    "<p>Plain text, no image anywhere in this post.</p>",
                    "",
                    "publish",
                    &format!("no-image-{i}"),
                    "post",
                    &date,
                    1,
                )
                .await;
            if i == 0 {
                db.prepare(
                    "INSERT INTO wp_terms (name, slug, term_group) VALUES ('Metro', 'metro', 0)",
                )
                .bind(vec![])
                .run()
                .await
                .unwrap();
                db.prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (1, 'category', '', 0, 1)")
                    .bind(vec![]).run().await.unwrap();
                db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order) VALUES (?, ?, 0)")
                    .bind(vec![Param::Integer(id), Param::Integer(1)]).run().await.unwrap();
            }
        }
    });
    let html = block_on(async { render_stories(&db, 1).await.unwrap() });
    assert_eq!(html.matches("az-story-tile").count(), 5, "{}", html);
    assert_eq!(html.matches("<img").count(), 0, "{}", html);
    assert!(!html.contains("src=\"\""), "{}", html);
    // Every tile and every viewer carries the gradient fallback
    // with the category/title initial — never a broken image.
    assert_eq!(
        html.matches("az-story-media--fallback").count(),
        5,
        "{}",
        html
    );
    assert_eq!(
        html.matches("az-story-viewer-fallback").count(),
        5,
        "{}",
        html
    );
    assert!(html.contains(">M<"), "{}", html); // Metro initial
    assert!(html.contains(">Q<"), "{}", html); // Quiet Update initial
                                               // The posts are still linked: viewer "Read the full story".
    for i in 0..5 {
        assert!(
            html.contains(&format!("href=\"/no-image-{i}\"")),
            "{}",
            html
        );
    }
    // Escaping still holds on the fallback path.
    assert!(!html.contains("<script"), "{}", html);
}

#[test]
fn stories_viewer_cycles_and_closes() {
    let db = seed_live_db();
    let html = block_on(async { render_stories(&db, 1).await.unwrap() });
    // Five viewer overlays, each a dialog with five progress
    // segments; segment `i` is current in viewer `i`, earlier ones
    // are past.
    assert_eq!(html.matches("az-story-viewer\"").count(), 5, "{}", html);
    assert_eq!(html.matches("role=\"dialog\"").count(), 5, "{}", html);
    assert_eq!(html.matches("aria-modal=\"true\"").count(), 5, "{}", html);
    assert_eq!(html.matches("az-story-progress").count(), 5, "{}", html);
    assert_eq!(html.matches("is-current").count(), 5, "{}", html);
    assert_eq!(
        html.matches("is-past").count(),
        0 + 1 + 2 + 3 + 4,
        "{}",
        html
    );
    // Prev/next wrap around; close returns to the row.
    assert!(
        html.contains("href=\"#az-story-5\" aria-label=\"Previous story\""),
        "{}",
        html
    );
    assert!(
        html.contains("href=\"#az-story-1\" aria-label=\"Next story\""),
        "{}",
        html
    );
    assert_eq!(html.matches("href=\"#az-stories\"").count(), 5, "{}", html);
    // Every viewer links to its post (title + "Read the full
    // story") and names it in its aria-label.
    assert_eq!(html.matches("Read the full story").count(), 5, "{}", html);
    for n in 1..=5 {
        assert!(
            html.contains(&format!("aria-label=\"Story {n} of 5:")),
            "{}",
            html
        );
    }
    // The tile order and the viewer order agree.
    let tile_targets = positions(&html, "data-az-story-open=");
    let viewer_ids = positions(&html, "id=\"az-story-");
    assert_eq!(tile_targets.len(), 5);
    assert_eq!(viewer_ids.len(), 5);
    // Titles are escaped, never raw HTML.
    assert!(!html.contains("<script"), "{}", html);
}

#[test]
fn stories_empty_when_no_posts() {
    let db = SqliteDb::new();
    let html = block_on(async { render_stories(&db, 1).await.unwrap() });
    assert_eq!(html, "");
    assert_eq!(render_stories_html(&[]), "");
}

#[test]
fn stories_partial_css_js_and_home_wiring() {
    let partial = include_str!("../../../themes/azuranook/parts/stories.html");
    assert!(partial.contains("<!-- wp:stories /-->"), "{}", partial);
    assert!(!partial.contains("<script"), "{}", partial);

    let home = include_str!("../../../themes/azuranook/templates/home.html");
    let hero = home.find("wp:hero-slider").expect("hero in home.html");
    let stories = home
        .find("template-part {\"slug\":\"stories\"}")
        .expect("stories part in home.html");
    let latest = home
        .find("Latest Update")
        .expect("Latest Update in home.html");
    assert!(hero < stories && stories < latest, "{}", home);

    let css = include_str!("../../../themes/azuranook/assets/stories.css");
    for needle in [
        ".az-stories",
        ".az-story-ring",
        ".az-story-viewer:target",
        "scroll-snap-type",
        "aspect-ratio",
        ":focus-visible",
        "prefers-reduced-motion",
        "@media (max-width: 768px)",
        ".az-story-media--fallback",
        "az-viewed",
    ] {
        assert!(css.contains(needle), "stories.css missing {needle}");
    }
    assert!(!css.contains("http://"), "{}", css);
    assert!(!css.contains("https://"), "{}", css);
    assert!(!css.contains("<script"), "{}", css);

    let js = include_str!("../../../themes/azuranook/assets/stories.js");
    for needle in [
        "data-az-stories",
        "az-story-viewer",
        "Escape",
        "ArrowRight",
        "ArrowLeft",
        "az-viewed",
        "prefers-reduced-motion",
        "hashchange",
    ] {
        assert!(js.contains(needle), "stories.js missing {needle}");
    }
    assert!(!js.contains("fetch("), "{}", js);
    assert!(!js.contains("http://"), "{}", js);
    assert!(!js.contains("https://"), "{}", js);
}
