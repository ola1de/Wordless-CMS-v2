//! Category / label archive page helpers (Azuranook round 2).
//!
//! The archive page is rendered by `render_term_archive`
//! (`pages.rs`), which hands the theme template three pieces of
//! category data:
//!
//! * the term name — `ctx.archive_title`, rendered by the template's
//!   `wp:query-title` block as the page `<h1>`;
//! * the header meta line — `ctx.description`, rendered by the
//!   template's `wp:site-tagline` block under the heading. The
//!   engine exposes no other text channel an archive template can
//!   read, so the description and the post count travel together in
//!   this one line (`category_header_subline`). That reuse is scoped
//!   to the archive template only: the Azuranook header/footer parts
//!   never render `site-tagline`, so the value cannot leak into the
//!   page chrome, and the unthemed fallback body (below) renders the
//!   description and the count as separate elements. If the engine
//!   ever gains a dedicated archive-description / archive-count
//!   context field, this composition should move there and the
//!   template should read the fields separately.
//! * the posts themselves — `ctx.posts`, rendered by `wp:query`.
//!
//! An empty category renders a designed empty state, never another
//! category's posts: the renderer only ever lists posts joined to
//! this term (`list_posts_by_term`), and both the themed template
//! (CSS-dressed "No posts found." + browse link) and the fallback
//! body (`category_empty_state_html`) carry that, with no post data
//! in them at all.
//!
//! Template selection (`archive_render_opts`): layout resolution
//! prefers the resolved layout's template, and both the Azuranook
//! theme and the kernel defaults put the `archive` kind under a
//! home layout whose template is `home.html` — so a theme that
//! ships `archive.html` would never render it, and every category
//! page would look like the home page. `render_term_archive` passes
//! its options through `archive_render_opts` first, which injects a
//! dedicated archive layout into a copy of the theme's `theme.json`
//! when the theme ships the template but no layout points the
//! archive kind at it. The stored theme is never touched.

use crate::document::escape_html;
use crate::pages::{RenderOptions, Term, ThemeView};

/// Render options for a term archive: make the theme's
/// `archive.html` template actually get selected for the page.
///
/// When the theme ships `templates/archive.html` but no layout
/// points the `archive` kind at it (the Azuranook theme and the
/// kernel defaults both file `archive` under a `home.html` layout),
/// inject a dedicated archive layout into a COPY of the theme's
/// `theme.json` and unclaim `archive` from the layout that held it.
/// The injected layout mirrors the unclaimed layout's regions,
/// grid, breakpoints and width, so the page keeps the theme's
/// columns and sidebar; it is named `archive` and points at
/// `archive.html`. Themes that already declare an archive layout,
/// themes without `archive.html`, and unthemed renders are returned
/// unchanged. A layout left with no kinds is dropped (the parser
/// rejects empty-kinds layouts), and the stored theme.json is never
/// written — the mutation exists only in the returned options.
pub fn archive_render_opts(opts: &RenderOptions) -> RenderOptions {
    let Some(theme) = &opts.theme else {
        return opts.clone();
    };
    if !theme.files.contains_key("templates/archive.html") {
        return opts.clone();
    }
    let Some(theme_json_str) = theme.files.get("theme.json") else {
        return opts.clone();
    };
    let Ok(mut theme_json) = serde_json::from_str::<serde_json::Value>(theme_json_str) else {
        return opts.clone();
    };
    let Some(layouts) = theme_json
        .get_mut("wordless")
        .and_then(|w| w.get_mut("layouts"))
        .and_then(|l| l.as_array_mut())
    else {
        return opts.clone();
    };
    // Already covered: some layout points the archive kind at the
    // archive template. Nothing to do.
    let covered = layouts.iter().any(|l| {
        l.get("template").and_then(|t| t.as_str()) == Some("archive.html")
            && l.get("kinds")
                .and_then(|k| k.as_array())
                .map(|k| k.iter().any(|k| k.as_str() == Some("archive")))
                .unwrap_or(false)
    });
    if covered {
        return opts.clone();
    }
    // Unclaim "archive" from whichever layout holds it (usually the
    // home layout), mirroring the first such layout for the injected
    // one.
    let mut mirror: Option<serde_json::Value> = None;
    let mut i = 0;
    while i < layouts.len() {
        let claims_archive = layouts[i]
            .get("kinds")
            .and_then(|k| k.as_array())
            .map(|k| k.iter().any(|k| k.as_str() == Some("archive")))
            .unwrap_or(false);
        if !claims_archive {
            i += 1;
            continue;
        }
        if mirror.is_none() {
            mirror = Some(layouts[i].clone());
        }
        let mut drop_layout = false;
        if let Some(kinds) = layouts[i].get_mut("kinds").and_then(|k| k.as_array_mut()) {
            kinds.retain(|k| k.as_str() != Some("archive"));
            drop_layout = kinds.is_empty();
        }
        if drop_layout {
            layouts.remove(i);
            continue;
        }
        i += 1;
    }
    let mut archive = mirror.unwrap_or_else(|| {
        serde_json::json!({
            "regions": ["header", "content", "sidebar-right", "footer"],
            "width": "wide",
        })
    });
    if let Some(obj) = archive.as_object_mut() {
        obj.insert(
            "slug".to_string(),
            serde_json::Value::String("archive".to_string()),
        );
        obj.insert(
            "name".to_string(),
            serde_json::Value::String("Archive".to_string()),
        );
        obj.insert(
            "kinds".to_string(),
            serde_json::Value::Array(vec![serde_json::Value::String("archive".to_string())]),
        );
        obj.insert(
            "template".to_string(),
            serde_json::Value::String("archive.html".to_string()),
        );
    }
    layouts.push(archive);
    let mut files = theme.files.clone();
    files.insert(
        "theme.json".to_string(),
        serde_json::to_string(&theme_json).unwrap_or_else(|_| theme_json_str.clone()),
    );
    let mut out = opts.clone();
    out.theme = Some(ThemeView {
        kind: theme.kind.clone(),
        files,
        stylesheet_hash: theme.stylesheet_hash.clone(),
    });
    out
}

/// "No posts yet" / "1 post" / "N posts" for a term total.
///
/// `total` is the authoritative count from `list_posts_by_term`
/// (the term row's stored `count` can go stale, so it is not used).
pub fn category_post_count_text(total: i64) -> String {
    match total {
        0 => "No posts yet".to_string(),
        1 => "1 post".to_string(),
        n => format!("{n} posts"),
    }
}

/// The header meta line for the themed template: the term
/// description when one exists, always followed by the post count.
///
/// * `"Tech news and gadgets · 11 posts"` — description + count.
/// * `"11 posts"` — no description, count only.
/// * `"Funding news · No posts yet"` — description, empty category.
pub fn category_header_subline(term: &Term, total: i64) -> String {
    let count = category_post_count_text(total);
    let description = term.description.trim();
    if description.is_empty() {
        count
    } else {
        format!("{description} · {count}")
    }
}

/// The header block for the unthemed fallback body: the same data
/// as the themed header, as full markup with the description and
/// the count as separate elements.
///
/// The `<h1>` keeps the long-standing `"{Kind}: {name}"` wording
/// ("Category: News") the unthemed path has always rendered.
pub fn category_fallback_header(kind: &str, term: &Term, total: i64) -> String {
    let mut out = format!(
        "<header class=\"az-cat-header\"><h1>{}: {}</h1>",
        escape_html(kind),
        escape_html(&term.name)
    );
    if !term.description.trim().is_empty() {
        out.push_str(&format!(
            "<p class=\"az-cat-description\">{}</p>",
            escape_html(term.description.trim())
        ));
    }
    out.push_str(&format!(
        "<p class=\"az-cat-count\">{}</p></header>",
        escape_html(&category_post_count_text(total))
    ));
    out
}

/// Designed empty state for the unthemed fallback body: an icon,
/// a heading naming the category, one plain sentence, and links to
/// the latest stories and home. It contains no post data, so no
/// other category's posts can leak through it.
pub fn category_empty_state_html(term: &Term) -> String {
    format!(
        "<section class=\"az-cat-empty\" aria-label=\"No posts in this category\">\
        <svg viewBox=\"0 0 24 24\" width=\"44\" height=\"44\" fill=\"none\" stroke=\"#21409A\" stroke-width=\"2\" stroke-linecap=\"round\" aria-hidden=\"true\"><circle cx=\"11\" cy=\"11\" r=\"7\"/><path d=\"M21 21l-4.3-4.3\"/></svg>\
        <h2>No posts in {} yet</h2>\
        <p>There are no stories filed under {} yet. New posts will appear here as soon as they are published.</p>\
        <p><a href=\"/search?max-results=20\">Browse the latest stories &rarr;</a> &middot; <a href=\"/\">Back to home</a></p>\
        </section>",
        escape_html(&term.name),
        escape_html(&term.name)
    )
}
