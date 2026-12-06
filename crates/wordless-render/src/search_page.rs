//! Designed search results (Azuranook round 2, workstream 3).
//!
//! The search page has two render paths, and this module serves the
//! one the theme system cannot: the **fallback body** (no block
//! theme, or a theme with no `search.html`). It builds the full
//! designed results section as HTML — search form, result count,
//! result cards (thumbnail, category, title, date, excerpt) with the
//! matching terms wrapped in `<mark>`, a designed empty state,
//! numbered pagination, server-side suggestion links, and the
//! products/courses sections from the same index.
//!
//! The themed path (`themes/azuranook/templates/search.html`) renders
//! its cards from the blocks, and takes its count from `ctx.title`
//! (see `results_heading`, wired in `render_search_page`). The
//! `wp:post-title` / `wp:post-excerpt` arms in `templates.rs` now
//! highlight the query terms with this module's `highlight_terms`
//! when `ctx.kind` is search, so the themed page highlights too —
//! the fallback body below is still the reference implementation
//! (and the only path with numbered pagination). The form markup in
//! `search_form_html` is mirrored in `search.html` and in
//! `parts/search-box.html` (there through the `{{site_name}}`
//! placeholder, here through the `site_name` argument) — keep the
//! three in sync.
//!
//! JavaScript: there is no per-theme script route. `/assets/` serves
//! media/font extensions only (`.js` 404s) and inline `<script>` is
//! stripped, so the only JS on a public page is the worker's
//! `/wl-client.js`, which already wires `#wl-search-q` +
//! `#wl-suggest` (datalist token suggestions from
//! `/api/search/suggest`). The fallback form therefore keeps those
//! exact ids, so live suggestions work today with no new script.
//! `themes/azuranook/assets/search.js` is the richer dropdown
//! (post titles, arrow keys, `/` shortcut) written to be
//! concatenated into `CLIENT_JS` by the integration pass — it is not
//! live until then. Nothing here depends on it.

use wordless_db::Db;
use wordless_kernel::error::WordlessError;

use crate::blocks::{escape_html, plain_text_excerpt};
use crate::templates::{
    encode_uri_component, first_image_in_html, short_excerpt, TemplatePostData,
};

use super::{format_date, format_relative_date};

/// Query tokens for highlighting: lowercase alphanumeric words,
/// longest first, deduplicated. Single letters are skipped — they
/// would mark half the page.
pub fn search_tokens(query: &str) -> Vec<String> {
    let mut tokens: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 2)
        .map(|t| t.to_lowercase())
        .collect();
    tokens.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
    tokens.dedup();
    tokens
}

/// Highlight the query terms inside plain text and return HTML.
///
/// Matching is case-insensitive and works on the raw text *before*
/// escaping, so a match can never land inside an HTML entity: each
/// segment is escaped separately and only the matched segments are
/// wrapped in `<mark>`. Char-indexed throughout — lowercasing can
/// change byte lengths, so byte offsets from the lowered copy must
/// never index the original.
pub fn highlight_terms(text: &str, query: &str) -> String {
    let tokens = search_tokens(query);
    if tokens.is_empty() {
        return escape_html(text);
    }
    let chars: Vec<char> = text.chars().collect();
    let lower: Vec<char> = text.to_lowercase().chars().collect();
    let token_chars: Vec<Vec<char>> = tokens.iter().map(|t| t.chars().collect()).collect();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for token in &token_chars {
        if token.is_empty() || token.len() > lower.len() {
            continue;
        }
        let mut start = 0;
        while start + token.len() <= lower.len() {
            if lower[start..start + token.len()] == token[..] {
                ranges.push((start, start + token.len()));
                start += token.len();
            } else {
                start += 1;
            }
        }
    }
    if ranges.is_empty() {
        return escape_html(text);
    }
    ranges.sort();
    // Merge overlaps (a short token inside a longer one).
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in ranges {
        if let Some(last) = merged.last_mut() {
            if s <= last.1 {
                last.1 = last.1.max(e);
                continue;
            }
        }
        merged.push((s, e));
    }
    let mut out = String::with_capacity(text.len() + merged.len() * 13);
    let mut pos = 0;
    for (s, e) in merged {
        let plain: String = chars[pos..s].iter().collect();
        out.push_str(&escape_html(&plain));
        let marked: String = chars[s..e].iter().collect();
        out.push_str("<mark>");
        out.push_str(&escape_html(&marked));
        out.push_str("</mark>");
        pos = e;
    }
    let tail: String = chars[pos..].iter().collect();
    out.push_str(&escape_html(&tail));
    out
}

/// Heading for the results page, including the count — also the
/// `ctx.title` the themed template renders through `wp:query-title`.
pub fn results_heading(query: &str, total: i64) -> String {
    format!(
        "{} result{} for \u{201c}{}\u{201d}",
        total,
        if total == 1 { "" } else { "s" },
        query
    )
}

/// The designed search form. `input_id` / `list_id` are the ids the
/// live-suggestion script looks for: the fallback page (no theme
/// header, so no other search box) uses `wl-search-q` /
/// `wl-suggest`, which `/wl-client.js` already wires; the themed
/// template uses `wl-search-q-main` / `wl-suggest-main` because the
/// header box owns `wl-search-q` there. The clear button is a
/// `type="reset"` — it clears the field with no JavaScript.
/// `site_name` is the configured site name (`blogname`): the label,
/// placeholder and aria-label all name the site, never a hard-coded
/// name — the themed templates carry the same wording through the
/// `{{site_name}}` placeholder, so keep the three in sync.
pub fn search_form_html(query: &str, input_id: &str, list_id: &str, site_name: &str) -> String {
    format!(
        "<form class=\"az-search-form\" role=\"search\" method=\"get\" action=\"/search\">\
        <div class=\"az-search-box\">\
        <svg class=\"az-search-box-icon\" viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" aria-hidden=\"true\"><path d=\"M15.5 14h-.79l-.28-.27a6.5 6.5 0 1 0-.7.7l.27.28v.79l5 4.99L20.49 19l-4.99-5zm-6 0A4.5 4.5 0 1 1 14 9.5 4.5 4.5 0 0 1 9.5 14z\" fill=\"currentColor\"/></svg>\
        <label class=\"az-search-box-label\" for=\"{input_id}\">Search {site_name}</label>\
        <input id=\"{input_id}\" name=\"q\" type=\"search\" value=\"{q}\" placeholder=\"Search {site_name}\u{2026}\" autocomplete=\"off\" list=\"{list_id}\" aria-controls=\"{list_id}\" aria-label=\"Search {site_name}\">\
        <datalist id=\"{list_id}\"></datalist>\
        <button class=\"az-search-clear\" type=\"reset\" aria-label=\"Clear search\">\u{d7}</button>\
        <button class=\"az-search-submit\" type=\"submit\" aria-label=\"Search\"><svg viewBox=\"0 0 24 24\" width=\"15\" height=\"15\" aria-hidden=\"true\"><path d=\"M15.5 14h-.79l-.28-.27a6.5 6.5 0 1 0-.7.7l.27.28v.79l5 4.99L20.49 19l-4.99-5zm-6 0A4.5 4.5 0 1 1 14 9.5 4.5 4.5 0 0 1 9.5 14z\" fill=\"currentColor\"/></svg><span>Search</span></button>\
        </div></form>",
        q = escape_html(query),
        site_name = escape_html(site_name),
        input_id = input_id,
        list_id = list_id,
    )
}

/// Numbered pagination: previous / page numbers with an ellipsis
/// window / next. Page 1 links without `page=`; later pages carry
/// `page=` first, then the encoded query (same order as the
/// prev/next `pagination()` helper in `pages.rs`).
pub fn numbered_pagination(current: i64, total_pages: i64, base: &str, query: &str) -> String {
    if total_pages <= 1 {
        return String::new();
    }
    let enc = encode_uri_component(query);
    let href = |page: i64| -> String {
        if page <= 1 {
            format!("{base}?q={enc}")
        } else {
            format!("{base}?page={page}&q={enc}")
        }
    };
    let mut pages: Vec<i64> = vec![1, total_pages, current - 1, current, current + 1];
    pages.retain(|p| *p >= 1 && *p <= total_pages);
    pages.sort();
    pages.dedup();
    let mut items = String::new();
    let mut prev: Option<i64> = None;
    for p in pages {
        if let Some(pp) = prev {
            if p > pp + 1 {
                items.push_str("<li class=\"az-page-ellipsis\" aria-hidden=\"true\">\u{2026}</li>");
            }
        }
        if p == current {
            items.push_str(&format!(
                "<li><span class=\"az-page-current\" aria-current=\"page\">{p}</span></li>"
            ));
        } else {
            items.push_str(&format!(
                "<li><a class=\"az-page-link\" href=\"{}\">{p}</a></li>",
                escape_html(&href(p))
            ));
        }
        prev = Some(p);
    }
    let prev_link = if current > 1 {
        format!(
            "<a class=\"az-page-prev\" href=\"{}\">&larr; Newer</a>",
            escape_html(&href(current - 1))
        )
    } else {
        "<span class=\"az-page-prev az-page-disabled\" aria-hidden=\"true\">&larr; Newer</span>"
            .to_string()
    };
    let next_link = if current < total_pages {
        format!(
            "<a class=\"az-page-next\" href=\"{}\">Older &rarr;</a>",
            escape_html(&href(current + 1))
        )
    } else {
        "<span class=\"az-page-next az-page-disabled\" aria-hidden=\"true\">Older &rarr;</span>"
            .to_string()
    };
    format!(
        "<nav class=\"az-pagination\" aria-label=\"Search results pages\">{prev_link}<ol>{items}</ol>{next_link}</nav>"
    )
}

/// One result card: thumbnail (featured image, else the first image
/// in the post body, else a reserved-space placeholder so the card
/// never shifts), first category chip, title, human date + relative
/// age (+ "Last updated" when the post was modified later), and a
/// short excerpt — title and excerpt with the query terms marked.
/// `first` loads the image eagerly (it is above the fold); the rest
/// are lazy.
fn result_card_html(post: &TemplatePostData, query: &str, first: bool) -> String {
    let image = post
        .featured_image_url
        .clone()
        .map(|url| {
            let alt = if post.featured_image_alt.trim().is_empty() {
                post.title.clone()
            } else {
                post.featured_image_alt.clone()
            };
            (url, alt)
        })
        .or_else(|| first_image_in_html(&post.content_html));
    let thumb = match image {
        Some((url, _alt)) => format!(
            "<a class=\"az-search-card-thumb\" href=\"{href}\" tabindex=\"-1\" aria-hidden=\"true\"><img src=\"{src}\" alt=\"\" loading=\"{loading}\"></a>",
            href = escape_html(&post.url),
            src = escape_html(&url),
            loading = if first { "eager" } else { "lazy" },
        ),
        None => format!(
            "<a class=\"az-search-card-thumb az-search-card-thumb--empty\" href=\"{href}\" tabindex=\"-1\" aria-hidden=\"true\"><svg viewBox=\"0 0 24 24\" width=\"44\" height=\"44\" aria-hidden=\"true\"><path d=\"M15.5 14h-.79l-.28-.27a6.5 6.5 0 1 0-.7.7l.27.28v.79l5 4.99L20.49 19l-4.99-5zm-6 0A4.5 4.5 0 1 1 14 9.5 4.5 4.5 0 0 1 9.5 14z\" fill=\"currentColor\"/></svg></a>",
            href = escape_html(&post.url),
        ),
    };
    let category = post
        .terms
        .iter()
        .find(|t| t.taxonomy == "category")
        .map(|t| {
            format!(
                "<div class=\"az-search-card-cat\"><a href=\"{}\">{}</a></div>",
                escape_html(&t.url),
                escape_html(&t.name)
            )
        })
        .unwrap_or_default();
    let mut meta = format!(
        "<time datetime=\"{}\">{}</time>",
        escape_html(&post.date),
        escape_html(&format_date(&post.date))
    );
    let rel = format_relative_date(&post.date);
    if !rel.is_empty() {
        meta.push_str(&format!(" <span class=\"az-search-card-age\">({rel})</span>"));
    }
    // "Last updated" when the post was modified on a different day
    // than it was published, as the live blog shows under each card.
    let published_day = post.date.get(..10).unwrap_or("");
    let modified_day = post.modified.get(..10).unwrap_or("");
    if !post.modified.is_empty() && !modified_day.is_empty() && modified_day != published_day {
        meta.push_str(&format!(
            " <span class=\"az-search-card-updated\">&middot; Last updated {}</span>",
            escape_html(&format_date(&post.modified))
        ));
    }
    let raw_excerpt = if post.excerpt.trim().is_empty() {
        plain_text_excerpt(&post.content_html, 200)
    } else if post.excerpt.contains('<') {
        plain_text_excerpt(&post.excerpt, 200)
    } else {
        post.excerpt.clone()
    };
    let excerpt = short_excerpt(&raw_excerpt);
    let excerpt_html = if excerpt.is_empty() {
        String::new()
    } else {
        format!(
            "<p class=\"az-search-card-excerpt\">{}</p>",
            highlight_terms(&excerpt, query)
        )
    };
    format!(
        "<article class=\"az-search-card\">{thumb}<div class=\"az-search-card-text\">{category}<h2 class=\"az-search-card-title\"><a href=\"{href}\">{title}</a></h2><div class=\"az-search-card-meta\">{meta}</div>{excerpt_html}</div></article>",
        thumb = thumb,
        category = category,
        href = escape_html(&post.url),
        title = highlight_terms(
            if post.title.is_empty() { "(untitled)" } else { &post.title },
            query
        ),
        meta = meta,
        excerpt_html = excerpt_html,
    )
}

/// "Related searches": token completions of the query's last word
/// from the index, rendered as links that run the completed query.
/// Nothing when the index has no completions (or the only
/// completion is the query itself).
async fn suggestion_links_html(
    db: &dyn Db,
    site_id: i64,
    query: &str,
) -> Result<String, WordlessError> {
    let words: Vec<&str> = query.split_whitespace().collect();
    let Some(last) = words.last() else {
        return Ok(String::new());
    };
    if last.chars().count() < 2 || last.chars().count() > 100 {
        return Ok(String::new());
    }
    let tokens = wordless_search::suggest(db, site_id, last, 6).await?;
    let head = &words[..words.len() - 1];
    let mut links: Vec<String> = Vec::new();
    for token in tokens {
        let mut full: Vec<&str> = head.to_vec();
        full.push(&token);
        let completed = full.join(" ");
        if completed.eq_ignore_ascii_case(query) {
            continue;
        }
        links.push(format!(
            "<a href=\"/search?q={}\">{}</a>",
            encode_uri_component(&completed),
            escape_html(&completed)
        ));
        if links.len() >= 5 {
            break;
        }
    }
    if links.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "<p class=\"az-search-suggest\">Related searches: {}</p>",
        links.join(" ")
    ))
}

/// The designed empty state: what the reader tried, what to try
/// instead, related searches when the index has any, and a way home.
async fn empty_state_html(db: &dyn Db, site_id: i64, query: &str) -> Result<String, WordlessError> {
    let suggestions = suggestion_links_html(db, site_id, query).await?;
    Ok(format!(
        "<div class=\"az-search-empty\" role=\"status\">\
        <svg class=\"az-search-empty-icon\" viewBox=\"0 0 24 24\" width=\"44\" height=\"44\" aria-hidden=\"true\"><path d=\"M15.5 14h-.79l-.28-.27a6.5 6.5 0 1 0-.7.7l.27.28v.79l5 4.99L20.49 19l-4.99-5zm-6 0A4.5 4.5 0 1 1 14 9.5 4.5 4.5 0 0 1 9.5 14z\" fill=\"currentColor\"/></svg>\
        <p class=\"az-search-empty-title\">No results for \u{201c}{q}\u{201d}.</p>\
        <p class=\"az-search-empty-help\">Try a different word, check the spelling, or search for a shorter part of it.</p>\
        {suggestions}\
        <p class=\"az-search-empty-home\"><a href=\"/\">Back to the homepage</a></p>\
        </div>",
        q = escape_html(query),
        suggestions = suggestions,
    ))
}

/// Products and courses from the same index, as their own sections
/// under the post results (kept from the previous fallback body).
async fn extra_sections_html(
    db: &dyn Db,
    site_id: i64,
    query: &str,
) -> Result<String, WordlessError> {
    if wordless_search::indexed_count(db, site_id).await? == 0 {
        return Ok(String::new());
    }
    let kinds = [
        wordless_search::KIND_PRODUCT,
        wordless_search::KIND_COURSE,
    ];
    let extra = match wordless_search::search(db, site_id, query, Some(&kinds), 1, 10).await {
        Ok(r) => r,
        Err(_) => return Ok(String::new()),
    };
    let mut products: Vec<&wordless_search::SearchHit> = Vec::new();
    let mut courses: Vec<&wordless_search::SearchHit> = Vec::new();
    for hit in &extra.results {
        if hit.entity_kind == wordless_search::KIND_PRODUCT {
            products.push(hit);
        } else if hit.entity_kind == wordless_search::KIND_COURSE {
            courses.push(hit);
        }
    }
    let mut out = String::new();
    for (heading, hits) in [("Products", products), ("Courses", courses)] {
        if hits.is_empty() {
            continue;
        }
        out.push_str(&format!("<h2 class=\"az-search-extra-heading\">{heading}</h2><ul class=\"az-search-extra\">"));
        for hit in hits {
            out.push_str(&format!(
                "<li><a href=\"{}\">{}</a><p>{}</p></li>",
                escape_html(&hit.url),
                escape_html(&hit.title),
                escape_html(&hit.excerpt)
            ));
        }
        out.push_str("</ul>");
    }
    Ok(out)
}

/// The full designed results section for the fallback body:
/// form, heading + count, cards (or the empty state), numbered
/// pagination, related searches, and products/courses.
pub async fn search_results_html(
    db: &dyn Db,
    site_id: i64,
    query: &str,
    page: i64,
    total: i64,
    total_pages: i64,
    posts: &[TemplatePostData],
) -> Result<String, WordlessError> {
    let (site_name, _) = super::site_info(db, site_id).await?;
    let mut body = String::new();
    body.push_str(&search_form_html(
        query,
        "wl-search-q",
        "wl-suggest",
        &site_name,
    ));
    body.push_str(&format!(
        "<h1 class=\"az-search-heading\">{}</h1>\n<p class=\"az-search-count\">{} result{}.</p>",
        escape_html(&results_heading(query, total)),
        total,
        if total == 1 { "" } else { "s" }
    ));
    if posts.is_empty() {
        body.push_str(&empty_state_html(db, site_id, query).await?);
    } else {
        body.push_str("<div class=\"az-search-list\">");
        for (i, post) in posts.iter().enumerate() {
            body.push_str(&result_card_html(post, query, i == 0));
        }
        body.push_str("</div>");
        body.push_str(&numbered_pagination(page, total_pages, "/search", query));
        let suggestions = suggestion_links_html(db, site_id, query).await?;
        if !suggestions.is_empty() {
            body.push_str(&suggestions);
        }
    }
    body.push_str(&extra_sections_html(db, site_id, query).await?);
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_marks_query_terms_case_insensitively() {
        let out = highlight_terms("Olamide appreciates Olamide for the career boost", "olamide");
        assert_eq!(
            out,
            "<mark>Olamide</mark> appreciates <mark>Olamide</mark> for the career boost"
        );
    }

    #[test]
    fn highlight_escapes_and_never_marks_inside_entities() {
        // "amp" is alphanumeric, but it must not match inside "&amp;".
        let out = highlight_terms("Fish & Chips", "amp");
        assert_eq!(out, "Fish &amp; Chips");
        assert!(!out.contains("<mark>"));
        // And a real match next to an entity still marks correctly.
        let out = highlight_terms("Fish & Chips are great", "chips");
        assert!(out.contains("<mark>Chips</mark>"), "{out}");
        assert!(out.contains("&amp;"), "{out}");
    }

    #[test]
    fn highlight_merges_overlapping_tokens() {
        let out = highlight_terms("cryptocurrency news", "crypto cryptocurrency");
        assert_eq!(out, "<mark>cryptocurrency</mark> news");
    }

    #[test]
    fn highlight_skips_single_letters_and_empty_queries() {
        assert_eq!(highlight_terms("A b c", "a"), "A b c");
        assert_eq!(highlight_terms("Hello", ""), "Hello");
        assert_eq!(highlight_terms("Hello", "!!!"), "Hello");
    }

    #[test]
    fn heading_carries_the_count() {
        assert_eq!(results_heading("wolves", 1), "1 result for \u{201c}wolves\u{201d}");
        assert_eq!(results_heading("wolves", 12), "12 results for \u{201c}wolves\u{201d}");
        assert_eq!(results_heading("zzz", 0), "0 results for \u{201c}zzz\u{201d}");
    }

    #[test]
    fn pagination_numbers_with_ellipsis_window() {
        let html = numbered_pagination(5, 12, "/search", "crypto");
        assert!(html.contains("aria-current=\"page\">5<"), "{html}");
        assert!(html.contains("/search?q=crypto"), "{html}");
        assert!(html.contains("/search?page=4&amp;q=crypto"), "{html}");
        assert!(html.contains("/search?page=12&amp;q=crypto"), "{html}");
        assert!(html.contains("az-page-ellipsis"), "{html}");
        assert!(html.contains("&larr; Newer"), "{html}");
        assert!(html.contains("Older &rarr;"), "{html}");
    }

    #[test]
    fn pagination_empty_on_a_single_page() {
        assert_eq!(numbered_pagination(1, 1, "/search", "x"), "");
        assert_eq!(numbered_pagination(1, 0, "/search", "x"), "");
    }

    #[test]
    fn form_uses_the_wired_ids_and_a_reset_clear() {
        let html = search_form_html("wolves", "wl-search-q", "wl-suggest", "Test Blog");
        assert!(html.contains("id=\"wl-search-q\""), "{html}");
        assert!(html.contains("list=\"wl-suggest\""), "{html}");
        assert!(html.contains("<datalist id=\"wl-suggest\">"), "{html}");
        assert!(html.contains("value=\"wolves\""), "{html}");
        assert!(html.contains("type=\"reset\""), "{html}");
        assert!(html.contains("role=\"search\""), "{html}");
        assert!(!html.contains("<script"), "{html}");
    }

    #[test]
    fn form_names_the_configured_site_not_a_hard_coded_one() {
        // Round 3 workstream 1: the fallback search form names the
        // site from `blogname`, exactly like the themed templates
        // do through the `{{site_name}}` placeholder.
        let html = search_form_html("wolves", "wl-search-q", "wl-suggest", "Test Blog");
        assert!(html.contains(">Search Test Blog</label>"), "{html}");
        assert!(
            html.contains("placeholder=\"Search Test Blog\u{2026}\""),
            "{html}"
        );
        assert!(html.contains("aria-label=\"Search Test Blog\""), "{html}");
        assert!(!html.contains("Azura Nook"), "{html}");
        assert!(!html.contains("Azuranook"), "{html}");
        assert!(!html.contains("Wordless"), "{html}");
    }
}
