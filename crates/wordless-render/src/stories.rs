//! Trending stories (Azuranook round 2, docs/v3/azuranook-r2/stories.md).
//!
//! A Facebook-stories-style row of the site's trending posts: exactly
//! five circular tiles on the homepage, below the hero and above the
//! Latest Updates list, each tile carrying the post's featured image
//! inside a gradient ring plus its category label and title. Tapping
//! a tile opens a full-screen story viewer that steps through the
//! five, with progress segments, prev/next, a close button and a link
//! to the post. The viewer works with no JavaScript at all (CSS
//! `:target`); `themes/azuranook/assets/stories.js` is the progressive
//! enhancement for `/wl-client.js` (auto-advance with pause,
//! keyboard, animated progress) and the page is complete without it.
//!
//! "Trending" is the same logic the Most Popular Updates widget uses
//! (`widgets::PopularPosts`): the newest published posts, newest
//! first — `list_posts(…, 1, 5)`. There is no view count in the
//! render path without the Analytics plugin, so this is the honest
//! stand-in, stated on the tin; no view counts are invented.
//!
//! Two entry points, because the template renderer is synchronous and
//! has no database handle (`templates::render_template_block` only
//! sees `TemplateContext`):
//! - `render_stories(db, site_id)` — async, queries the DB directly.
//!   The selection helper for tests and for any future caller.
//! - `render_stories_for_posts(posts)` — sync, renders from the
//!   page's already-loaded `ctx.posts` (newest-first, as `render_home`
//!   fills them). This is the one the `wp:stories` block arm calls
//!   (integration pass: `templates.rs`), mirroring `hero-slider`.
//! Both select the same five posts in the same order.
//!
//! The module is wired into `lib.rs` (`pub mod stories`), so its
//! imports are plain `crate::…` paths; the integration tests use
//! the library module directly.

use std::collections::HashSet;

use wordless_db::Db;
use wordless_kernel::error::WordlessError;
use crate::blocks::escape_html;
use crate::pages::{
    featured_image, format_date, get_post_terms, list_posts, post_url, Post,
};
use crate::templates::{TemplatePostData, TemplateTerm};

/// How many stories the row shows. Exactly five, like the hero's
/// five slides and the top Trending widget's five items.
pub const STORY_COUNT: usize = 5;

/// Auto-advance interval (ms) the viewer JS uses. The server emits
/// it as a `data-` attribute so the markup and the script agree.
pub const STORY_AUTO_ADVANCE_MS: u64 = 6000;

/// One trending story: everything the row and the viewer need.
/// `image` is `None` only when the post has no image at all (no
/// featured image assigned, none in its content) — the tile and the
/// viewer then render the gradient fallback, never an `<img>`.
#[derive(Debug, Clone, PartialEq)]
pub struct StoryPost {
    /// Public post URL (`/slug`, relative).
    pub url: String,
    /// Post title (`"(untitled)"` when empty, like the hero).
    pub title: String,
    /// First category name, when the post has one.
    pub category: Option<String>,
    /// Category archive URL, when there is a category.
    pub category_url: Option<String>,
    /// Human publish date (`"August 13, 2024"`), `""` when unknown.
    pub date: String,
    /// Featured-image URL (`/media/…`), or the first image in the
    /// post's content. `None` means no image anywhere.
    pub image: Option<String>,
    /// Alt text for the image (attachment alt, else the title).
    pub image_alt: String,
}

fn display_title(title: &str) -> String {
    if title.trim().is_empty() {
        "(untitled)".to_string()
    } else {
        title.to_string()
    }
}

/// First category term of a post, if any (the label the tile and the
/// viewer show, orange, above the title — the theme's label-chip
/// colour, `#EF662F`).
fn first_category(terms: &[TemplateTerm]) -> Option<&TemplateTerm> {
    terms.iter().find(|t| t.taxonomy == "category")
}

/// Build a `StoryPost` from one template post (the sync path — the
/// data `render_home` already loaded into `ctx.posts`).
fn story_from_template_post(post: &TemplatePostData) -> StoryPost {
    let category = first_category(&post.terms);
    StoryPost {
        url: post.url.clone(),
        title: display_title(&post.title),
        category: category.map(|t| t.name.clone()),
        category_url: category.map(|t| t.url.clone()),
        date: format_date(&post.date),
        image: post.featured_image_url.clone(),
        image_alt: if post.featured_image_alt.is_empty() {
            display_title(&post.title)
        } else {
            post.featured_image_alt.clone()
        },
    }
}

/// Build a `StoryPost` from one DB post (the async path).
async fn story_from_post(
    db: &dyn Db,
    site_id: i64,
    post: &Post,
) -> Result<StoryPost, WordlessError> {
    let url = post_url(db, site_id, post).await?;
    let (image, alt) = featured_image(db, site_id, post.id).await;
    let terms = get_post_terms(db, site_id, post.id).await?;
    let category = terms.iter().find(|t| t.taxonomy == "category");
    Ok(StoryPost {
        url,
        title: display_title(&post.title),
        category: category.map(|t| t.name.clone()),
        category_url: category.map(|t| {
            if t.taxonomy == "category" {
                format!("/category/{}", t.slug)
            } else {
                format!("/{}/{}", t.taxonomy, t.slug)
            }
        }),
        date: format_date(&post.date),
        image,
        image_alt: if alt.is_empty() {
            display_title(&post.title)
        } else {
            alt
        },
    })
}

/// Select the trending stories from the DB: the newest published
/// posts, newest first — the exact query the Most Popular Updates
/// widget runs (`list_posts(db, site_id, "publish", "post", 1, 5)`).
/// Fewer than five published posts renders fewer stories, never
/// duplicates and never filler; no posts renders an empty vec (the
/// caller then renders nothing).
pub async fn trending_stories(db: &dyn Db, site_id: i64) -> Result<Vec<StoryPost>, WordlessError> {
    let result = list_posts(db, site_id, "publish", "post", 1, STORY_COUNT as i64).await?;
    let mut stories = Vec::with_capacity(result.posts.len());
    for post in &result.posts {
        stories.push(story_from_post(db, site_id, post).await?);
    }
    Ok(stories)
}

/// Select the trending stories from the page's already-loaded posts
/// (the sync path for the `wp:stories` block). Same rule as the DB
/// path: the first five, in the order given (newest first from
/// `render_home`), skipping empty URLs and duplicates.
pub fn stories_from_posts(posts: &[TemplatePostData]) -> Vec<StoryPost> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut stories = Vec::with_capacity(STORY_COUNT);
    for post in posts {
        if stories.len() >= STORY_COUNT {
            break;
        }
        if post.url.is_empty() || !seen.insert(post.url.as_str()) {
            continue;
        }
        stories.push(story_from_template_post(post));
    }
    stories
}

/// The fallback letter for a story with no image: the first letter
/// of its category, else of its title — white on the blue gradient,
/// the same gradient the navbars use (`#21409A → #007CBD`).
fn fallback_letter(story: &StoryPost) -> char {
    story
        .category
        .as_deref()
        .or(Some(story.title.as_str()))
        .unwrap_or("A")
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('A')
}

/// The media for one story, inside its gradient ring: the featured
/// image when there is one, else the gradient fallback disc. Never
/// an `<img>` without a real `src`, so a missing image can never
/// render a broken-image glyph.
fn story_media_html(story: &StoryPost, eager: bool) -> String {
    let inner = match &story.image {
        Some(src) => format!(
            "<span class=\"az-story-media\"><img src=\"{}\" alt=\"{}\" loading=\"{}\" decoding=\"async\"></span>",
            escape_html(src),
            escape_html(&story.image_alt),
            if eager { "eager" } else { "lazy" },
        ),
        None => format!(
            "<span class=\"az-story-media az-story-media--fallback\"><span class=\"az-story-fallback\" aria-hidden=\"true\">{}</span></span>",
            escape_html(&fallback_letter(story).to_string()),
        ),
    };
    format!("<span class=\"az-story-ring\">{inner}</span>")
}

fn story_label_html(story: &StoryPost, linked: bool) -> String {
    // The tile is itself a link, so its label is plain text (a link
    // inside a link is invalid HTML); the viewer's label links to
    // the category archive.
    match (&story.category, &story.category_url) {
        (Some(name), Some(url)) if linked => format!(
            "<span class=\"az-story-label\"><a href=\"{}\">{}</a></span>",
            escape_html(url),
            escape_html(name),
        ),
        (Some(name), _) => format!(
            "<span class=\"az-story-label\">{}</span>",
            escape_html(name)
        ),
        _ => String::new(),
    }
}

/// One viewer overlay (the full-screen story view for story `index`,
/// 0-based, of `total`). Pure CSS `:target` show/hide: the overlay
/// is hidden until the URL hash names its id, so it works with no
/// JavaScript. Prev/next wrap around (story 1's prev is story 5);
/// close returns to the row (`#az-stories`). The media itself is a
/// link to the next story (tap to advance); the post itself is one
/// tap away on "Read the full story".
fn story_viewer_html(story: &StoryPost, index: usize, total: usize) -> String {
    let n = index + 1;
    let prev = if index == 0 { total } else { index };
    let next = if index + 1 >= total { 1 } else { index + 2 };
    let segments: String = (0..total)
        .map(|i| {
            let class = if i < index {
                " class=\"is-past\""
            } else if i == index {
                " class=\"is-current\" aria-current=\"true\""
            } else {
                ""
            };
            format!("<li{class}><span></span></li>")
        })
        .collect();
    let media = match &story.image {
        Some(src) => format!(
            "<img src=\"{}\" alt=\"{}\" loading=\"lazy\" decoding=\"async\">",
            escape_html(src),
            escape_html(&story.image_alt),
        ),
        None => format!(
            "<span class=\"az-story-viewer-fallback\" aria-hidden=\"true\">{}</span>",
            escape_html(&fallback_letter(story).to_string()),
        ),
    };
    format!(
        "<div class=\"az-story-viewer\" id=\"az-story-{n}\" role=\"dialog\" aria-modal=\"true\" aria-label=\"Story {n} of {total}: {title}\" data-az-story-viewer=\"{index}\">\
        <div class=\"az-story-viewer-card\">\
        <div class=\"az-story-viewer-stage\">\
        <ol class=\"az-story-progress\" aria-label=\"Story {n} of {total}\">{segments}</ol>\
        <a class=\"az-story-viewer-media\" href=\"#az-story-{next}\" aria-label=\"Next story\">{media}</a>\
        <a class=\"az-story-viewer-close\" href=\"#az-stories\" aria-label=\"Close story viewer\"><svg viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" aria-hidden=\"true\"><path d=\"M18 6 6 18M6 6l12 12\"/></svg></a>\
        <a class=\"az-story-viewer-prev\" href=\"#az-story-{prev}\" aria-label=\"Previous story\"><svg viewBox=\"0 0 24 24\" width=\"20\" height=\"20\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M15 18l-6-6 6-6\"/></svg></a>\
        <a class=\"az-story-viewer-next\" href=\"#az-story-{next}\" aria-label=\"Next story\"><svg viewBox=\"0 0 24 24\" width=\"20\" height=\"20\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M9 6l6 6-6 6\"/></svg></a>\
        </div>\
        <div class=\"az-story-viewer-body\">\
        {label}\
        <h3 class=\"az-story-viewer-title\"><a href=\"{url}\">{title}</a></h3>\
        {date}\
        <a class=\"az-story-viewer-read\" href=\"{url}\">Read the full story <svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M5 12h14M13 6l6 6-6 6\"/></svg></a>\
        </div>\
        </div></div>",
        n = n,
        total = total,
        title = escape_html(&story.title),
        segments = segments,
        media = media,
        label = story_label_html(story, true),
        url = escape_html(&story.url),
        date = if story.date.is_empty() {
            String::new()
        } else {
            format!(
                "<p class=\"az-story-viewer-date\">{}</p>",
                escape_html(&story.date)
            )
        },
        prev = prev,
        next = next,
        index = index,
    )
}

/// Render the stories row + viewer for already-selected stories.
/// Empty input renders nothing (no heading, no empty row) — a site
/// with no published posts shows no stories section at all.
pub fn render_stories_html(stories: &[StoryPost]) -> String {
    if stories.is_empty() {
        return String::new();
    }
    let total = stories.len();
    let tiles: String = stories
        .iter()
        .enumerate()
        .map(|(i, story)| {
            let n = i + 1;
            let category = story.category.as_deref().unwrap_or("");
            format!(
                "<li class=\"az-story\"><a class=\"az-story-tile\" href=\"#az-story-{n}\" data-az-story-open=\"{i}\" aria-label=\"Story {n} of {total}: {title}{cat}\">{media}{label}<span class=\"az-story-title\">{title}</span></a></li>",
                n = n,
                total = total,
                i = i,
                title = escape_html(&story.title),
                cat = if category.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", escape_html(category))
                },
                media = story_media_html(story, i == 0),
                label = story_label_html(story, false),
            )
        })
        .collect();
    let viewers: String = stories
        .iter()
        .enumerate()
        .map(|(i, story)| story_viewer_html(story, i, total))
        .collect();
    format!(
        "<section class=\"az-stories\" id=\"az-stories\" data-az-stories data-az-story-duration=\"{duration}\" aria-label=\"Trending stories\">\
        <div class=\"az-stories-head\"><h2 class=\"az-stories-title\">Trending Stories</h2><p class=\"az-stories-hint\">Tap a story to open it</p></div>\
        <ul class=\"az-stories-row\">{tiles}</ul>\
        {viewers}\
        </section>",
        duration = STORY_AUTO_ADVANCE_MS,
        tiles = tiles,
        viewers = viewers,
    )
}

/// Render the stories row from the DB (async path).
pub async fn render_stories(db: &dyn Db, site_id: i64) -> Result<String, WordlessError> {
    let stories = trending_stories(db, site_id).await?;
    Ok(render_stories_html(&stories))
}

/// Render the stories row from the page's already-loaded posts (the
/// sync path the `wp:stories` block calls).
pub fn render_stories_for_posts(posts: &[TemplatePostData]) -> String {
    render_stories_html(&stories_from_posts(posts))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template_post(
        url: &str,
        title: &str,
        image: Option<&str>,
        category: Option<&str>,
    ) -> TemplatePostData {
        let mut post = TemplatePostData {
            title: title.to_string(),
            date: "2024-08-13T05:35:00.000-07:00".to_string(),
            url: url.to_string(),
            ..Default::default()
        };
        post.featured_image_url = image.map(|s| s.to_string());
        if let Some(cat) = category {
            post.terms.push(TemplateTerm {
                name: cat.to_string(),
                url: format!("/category/{}", cat.to_lowercase()),
                taxonomy: "category".to_string(),
            });
        }
        post
    }

    #[test]
    fn stories_from_posts_takes_five_newest_skips_empty_and_dupes() {
        let posts = vec![
            template_post("/a", "A", Some("/media/a.jpg"), Some("News")),
            template_post("", "No URL", Some("/media/x.jpg"), None),
            template_post("/b", "B", None, Some("Tech")),
            template_post("/a", "A again", Some("/media/a.jpg"), None),
            template_post("/c", "C", Some("/media/c.jpg"), None),
            template_post("/d", "D", Some("/media/d.jpg"), None),
            template_post("/e", "E", Some("/media/e.jpg"), None),
            template_post("/f", "F", Some("/media/f.jpg"), None),
        ];
        let stories = stories_from_posts(&posts);
        assert_eq!(stories.len(), 5);
        assert_eq!(
            stories.iter().map(|s| s.url.as_str()).collect::<Vec<_>>(),
            vec!["/a", "/b", "/c", "/d", "/e"]
        );
        assert_eq!(stories[0].category.as_deref(), Some("News"));
        assert_eq!(stories[0].image.as_deref(), Some("/media/a.jpg"));
        // B has no image: the story still renders, imageless.
        assert_eq!(stories[1].image, None);
        assert_eq!(stories[1].category.as_deref(), Some("Tech"));
    }

    #[test]
    fn render_stories_html_is_empty_without_stories() {
        assert_eq!(render_stories_html(&[]), "");
    }

    #[test]
    fn render_stories_html_never_emits_a_broken_image() {
        let stories = vec![StoryPost {
            url: "/no-image".to_string(),
            title: "No Image Post".to_string(),
            category: Some("Metro".to_string()),
            category_url: Some("/category/metro".to_string()),
            date: "August 13, 2024".to_string(),
            image: None,
            image_alt: String::new(),
        }];
        let html = render_stories_html(&stories);
        assert!(!html.contains("<img"), "{}", html);
        assert!(!html.contains("src=\"\""), "{}", html);
        assert!(html.contains("az-story-media--fallback"), "{}", html);
        assert!(html.contains(">M<"), "{}", html);
        assert!(html.contains("id=\"az-story-1\""), "{}", html);
        assert!(html.contains("href=\"/no-image\""), "{}", html);
    }
}
