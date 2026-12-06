//! Block-theme template engine (P2).
//!
//! Port of v1 `src/modules/themes/templates.ts` (template hierarchy,
//! stack-based tree parser, template-block renderer) plus the
//! pattern support from `src/modules/themes/patterns.ts` and the
//! allowlisted inline-PHP evaluator from
//! `src/modules/themes/pattern-php.ts`.
//!
//! Supported template blocks (v1): template-part, site-title,
//! site-tagline, navigation, query, post-template, post-title,
//! post-content, post-excerpt, post-date, post-terms, query-title,
//! query-pagination, search, group, columns, column, pattern, and
//! every content block `blocks.rs` already knows (paragraph, heading,
//! list, quote, image, code, separator, spacer). Post-page editorial
//! blocks: post-meta (byline, date, reading time, updated date,
//! comment count), post-author (author box), post-share (share links
//! with SVG marks), post-related (same-category keep-reading list),
//! post-navigation (older/newer), post-comments (the pre-rendered
//! comments section, re-shaped to the live blog's form order),
//! sidebar (the resolved layout's sidebar),
//! hero-slider (the home page's featured-image slider, built from
//! the site's own latest posts).
//! `post-featured-image` renders the post's assigned featured image
//! (`_thumbnail_id` → `/media/…`); with none assigned it falls back
//! to the first `<img>` in the post's content HTML, and only renders
//! nothing (one warning) when the post has no image at all.
//! `post-excerpt` never emits a full body: it truncates to a short
//! snippet (25 words / 160 chars, word-boundary, ellipsis).
//!
//! The theme's files are supplied as a `BTreeMap<path, content>`
//! (relative paths like `templates/home.html`, `parts/header.html`,
//! `patterns/foo.php`) by the coordinator, which loads them through
//! `wordless-themes` (`loadActiveTheme`). This crate does not read
//! R2 itself.
//!
//! Site-name placeholders in theme files: a template or part may
//! write `{{site_name}}` (or `{{site_year}}` for the current year)
//! wherever it would otherwise hard-code the site's name — search
//! box labels, the footer copyright, a widget caption carried in
//! the theme's default layout. `render_template_file` expands
//! both from the context (escaped, so a name holding markup stays
//! text) before the page is wrapped, so the shipped theme never
//! prints another site's name. The expansion runs on the rendered
//! output, so a literal `{{site_name}}` in a post body expands too
//! — that is the token doing what it says, not a leak. Theme
//! identity (the theme's own name, the replica's provenance in
//! `theme.json` / `style.css`) is not a placeholder: it names the
//! theme, not the site.
//!
//! Pattern PHP: a literal evaluator, not a PHP runtime — no variable
//! lookup, no function definition, no control flow, no file access,
//! no `eval`. Anything outside the allowlist makes the whole pattern
//! refuse (warning, renders nothing).

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::blocks::{escape_html, parse_blocks, render_block, Block};
use crate::pages::{format_date, format_relative_date};

/// Template kinds, in hierarchy order (v1 `TemplateKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TemplateKind {
    Home,
    Single,
    Page,
    Archive,
    Search,
    #[serde(rename = "404")]
    NotFound,
    Index,
    /// P4: a Market product page (`/shop/<slug>`). The theme's
    /// `product.html` renders it when present; otherwise the page
    /// template, then the index (contract 03 §3.3 — the plugin
    /// fallback step is wired in `finish_page` via
    /// `RenderOptions::plugin_fallback_template`, supplied by the
    /// worker; see docs/v3/INTEGRATION-COMPLETION.md).
    Product,
}

impl TemplateKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            TemplateKind::Home => "home",
            TemplateKind::Single => "single",
            TemplateKind::Page => "page",
            TemplateKind::Archive => "archive",
            TemplateKind::Search => "search",
            TemplateKind::NotFound => "404",
            TemplateKind::Index => "index",
            TemplateKind::Product => "product",
        }
    }
}

/// A link in a rendered menu (contract §7). `children` nest to any
/// depth for dropdowns; `mega` is present only on a top-level item
/// with a mega-menu panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateLink {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub children: Vec<TemplateLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mega: Option<TemplateMega>,
}

/// A mega-menu panel (contract §6): column count plus one optional
/// featured card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateMega {
    pub columns: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub featured: Option<TemplateFeatured>,
}

/// The featured card of a mega-menu panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateFeatured {
    pub title: String,
    pub url: String,
    /// `post` | `product` | `course`.
    pub kind: String,
}

impl TemplateLink {
    pub fn leaf(title: &str, url: &str) -> Self {
        Self {
            title: title.to_string(),
            url: url.to_string(),
            children: Vec::new(),
            mega: None,
        }
    }
}

/// One post as the template engine sees it. The `author_*`,
/// `modified`, `reading_minutes`, `related`, `prev` and `next` fields
/// are the post page's editorial furniture: byline, updated date,
/// reading time, keep-reading list and older/newer navigation.
/// They default to empty when the caller has no post row behind the
/// data (list cards built without terms, shop fallback posts).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplatePostData {
    pub title: String,
    pub date: String,
    pub excerpt: String,
    /// Already-rendered post content HTML (via `render_content`).
    pub content_html: String,
    pub url: String,
    pub comment_count: i64,
    pub terms: Vec<TemplateTerm>,
    /// Author display name (`""` when unknown).
    #[serde(default)]
    pub author: String,
    /// Author bio (`wp_usermeta` `description`, `""` when none).
    #[serde(default)]
    pub author_bio: String,
    /// Author archive URL (`/author/<nicename>`, `""` when unknown).
    #[serde(default)]
    pub author_url: String,
    /// Last-modified date (`post_modified`, `""` when unknown).
    #[serde(default)]
    pub modified: String,
    /// Featured-image URL (`/media/…`, `None` when no featured
    /// image is assigned) and its alt text — resolved by
    /// `to_template_post` from the `_thumbnail_id` postmeta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub featured_image_url: Option<String>,
    #[serde(default)]
    pub featured_image_alt: String,
    /// Whole-minute reading time (200 wpm); 0 when there is no text.
    #[serde(default)]
    pub reading_minutes: u32,
    /// Same-category posts to keep reading (title/url/date/excerpt).
    #[serde(default)]
    pub related: Vec<TemplatePostData>,
    /// The older post (by date), title + url only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev: Option<Box<TemplatePostData>>,
    /// The newer post (by date), title + url only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<Box<TemplatePostData>>,
}

impl Default for TemplatePostData {
    fn default() -> Self {
        Self {
            title: String::new(),
            date: String::new(),
            excerpt: String::new(),
            content_html: String::new(),
            url: String::new(),
            comment_count: 0,
            terms: Vec::new(),
            author: String::new(),
            author_bio: String::new(),
            author_url: String::new(),
            modified: String::new(),
            featured_image_url: None,
            featured_image_alt: String::new(),
            reading_minutes: 0,
            related: Vec::new(),
            prev: None,
            next: None,
        }
    }
}

impl TemplatePostData {
    /// A link-only neighbour (prev/next): title + url, nothing else.
    pub fn neighbour(title: &str, url: &str) -> Self {
        Self {
            title: title.to_string(),
            url: url.to_string(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateTerm {
    pub name: String,
    pub url: String,
    pub taxonomy: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateContext {
    pub site_name: String,
    pub description: String,
    pub nav: Vec<TemplateLink>,
    /// Menus for other locations (`mobile`, `footer`, `sidebar`, …),
    /// keyed by location. The header menu lives in `nav`; the mobile
    /// drawer falls back to `nav` when `mobile` is absent (contract
    /// §4.1). Populated by `finish_page`; empty in unit tests that
    /// build a context directly.
    pub nav_menus: std::collections::HashMap<String, Vec<TemplateLink>>,
    pub kind: TemplateKind,
    /// Page `<title>` text (without the site name suffix).
    pub title: String,
    pub post: Option<TemplatePostData>,
    /// Post ID for the rendered post (M7: SEO lookup); `None` for lists.
    pub post_id: Option<i64>,
    pub posts: Option<Vec<TemplatePostData>>,
    /// Absolute site URL (scheme + host, no trailing slash), for
    /// share links; `""` when the caller did not supply one, in which
    /// case `post-share` renders relative share URLs. The render
    /// paths fill this from `pages::resolve_site_url`: the site's
    /// configured `siteurl` when set, else the request's base URL,
    /// never the `http://localhost:8787` placeholder — so a share
    /// link always names the host the reader is actually on.
    pub site_url: String,
    /// Pre-rendered comments section for the single post, when the
    /// caller built one (`render_single`). A template that carries a
    /// `wp:post-comments` block renders this in place; otherwise
    /// `finish_page` appends it after the template output.
    pub comments_html: Option<String>,
    /// Pre-rendered sidebar sections for the resolved layout, when it
    /// declares a sidebar. A template's `wp:sidebar` block renders
    /// this; `None` when the layout has no sidebar.
    pub sidebar_html: Option<String>,
    pub page: i64,
    pub total_pages: i64,
    /// Base URL for pagination links (path + existing query, without `page=`).
    pub base_url: String,
    /// Search query, when kind is `search`.
    pub query: Option<String>,
    /// Archive heading, when kind is `archive`.
    pub archive_title: Option<String>,
    /// Persisted reader theme choice (Azuranook round 2, dark
    /// mode): the `wl-theme` cookie, via `RenderOptions.theme_dark`
    /// (`Some(true)` dark, `Some(false)` light, `None` no stored
    /// choice). The `dark-mode-toggle` block renders `checked`
    /// from it; `None` in unit tests that build a context
    /// directly.
    pub dark_mode: Option<bool>,
}

impl TemplateContext {
    pub fn new(
        site_name: &str,
        description: &str,
        nav: Vec<TemplateLink>,
        kind: TemplateKind,
    ) -> Self {
        Self {
            site_name: site_name.to_string(),
            description: description.to_string(),
            nav,
            nav_menus: std::collections::HashMap::new(),
            kind,
            title: String::new(),
            post: None,
            post_id: None,
            posts: None,
            site_url: String::new(),
            comments_html: None,
            sidebar_html: None,
            page: 1,
            total_pages: 1,
            base_url: "/".to_string(),
            query: None,
            archive_title: None,
            dark_mode: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateBlock {
    pub name: String,
    pub attrs: Value,
    /// Raw inner HTML between the open/close comments (leaf blocks).
    pub inner_html: String,
    pub children: Vec<TemplateBlock>,
    pub self_closing: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenderedTemplate {
    pub html: String,
    pub warnings: Vec<String>,
}

fn template_candidates(kind: TemplateKind) -> &'static [&'static str] {
    match kind {
        TemplateKind::Home => &["home.html", "index.html"],
        TemplateKind::Single => &["single.html", "singular.html", "index.html"],
        TemplateKind::Page => &["page.html", "singular.html", "index.html"],
        TemplateKind::Archive => &["archive.html", "index.html"],
        TemplateKind::Search => &["search.html", "archive.html", "index.html"],
        TemplateKind::NotFound => &["404.html", "index.html"],
        TemplateKind::Index => &["index.html"],
        TemplateKind::Product => &["product.html", "page.html", "index.html"],
    }
}

/// First template that exists for this kind, or `None` when none do.
/// Port of v1 `resolveTemplateName`.
pub fn resolve_template_name(kind: TemplateKind, available: &HashSet<String>) -> Option<String> {
    for name in template_candidates(kind) {
        if available.contains(*name) {
            return Some(name.to_string());
        }
    }
    None
}

fn parse_attrs(raw: Option<&str>) -> Value {
    let Some(raw) = raw else {
        return Value::Object(Default::default());
    };
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Object(_)) => {
            serde_json::from_str(raw).unwrap_or(Value::Object(Default::default()))
        }
        _ => Value::Object(Default::default()),
    }
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'
}

/// Scan one `<!-- wp:... -->` / `<!-- /wp:... -->` token.
/// Returns `(is_close, name, attrs_json, self_closing, token_end)`.
/// Mirrors v1 `TOKEN_RE`:
/// `<!--\s*(\/?)wp:([a-z0-9][a-z0-9-]*(?:\/[a-z0-9][a-z0-9-]*)?)\s*(\{[^>]*\})?\s*(\/?)-->`
fn scan_token(s: &str, start: usize) -> Option<(bool, String, Option<String>, bool, usize)> {
    let bytes = s.as_bytes();
    let mut i = start + 4;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let mut is_close = false;
    if i < bytes.len() && bytes[i] == b'/' {
        is_close = true;
        i += 1;
    }
    if !s[i..].starts_with("wp:") {
        return None;
    }
    i += 3;
    let name_start = i;
    while i < bytes.len() && is_name_char(bytes[i] as char) {
        i += 1;
    }
    if i == name_start {
        return None;
    }
    if i < bytes.len() && bytes[i] == b'/' {
        i += 1;
        let seg_start = i;
        while i < bytes.len() && is_name_char(bytes[i] as char) {
            i += 1;
        }
        if i == seg_start {
            return None;
        }
    }
    let name = s[name_start..i].to_string();
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let mut attrs: Option<String> = None;
    if i < bytes.len() && bytes[i] == b'{' {
        let (json, end) = scan_balanced_json(s, i)?;
        attrs = Some(json);
        i = end;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
    }
    let mut self_closing = false;
    if i < bytes.len() && bytes[i] == b'/' {
        self_closing = true;
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
    }
    if s[i..].starts_with("-->") {
        Some((is_close, name, attrs, self_closing, i + 3))
    } else {
        None
    }
}

fn scan_balanced_json(s: &str, start: usize) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some((s[start..=i].to_string(), i + 1));
            }
        } else if b == b'>' {
            return None;
        }
        i += 1;
    }
    None
}

/// Stack-based tree parser for block templates. Handles nesting
/// (group > paragraph, query > post-template) that the flat
/// post-content parser cannot. Unmatched closes are ignored;
/// unclosed opens keep the rest. Port of v1 `parseTemplateBlocks`.
///
/// Implementation: a stack of frames; a block is attached to its
/// parent when its close token arrives (or at end-of-input for
/// unclosed blocks). Raw text between tokens goes to the innermost
/// open block's `inner_html`, or becomes a `freeform` child at the
/// root — exactly like v1.
pub fn parse_template_blocks(html: &str) -> Vec<TemplateBlock> {
    // Frames: (block being built). The bottom frame is a pseudo-root
    // whose children are the result.
    let mut frames: Vec<TemplateBlock> = vec![TemplateBlock {
        name: String::new(),
        attrs: Value::Object(Default::default()),
        inner_html: String::new(),
        children: Vec::new(),
        self_closing: false,
    }];
    let mut last_index = 0usize;
    let mut i = 0usize;
    while let Some(rel) = html[i..].find("<!--") {
        let at = i + rel;
        let Some((is_close, name, attrs_raw, self_closing, token_end)) = scan_token(html, at)
        else {
            i = at + 4;
            continue;
        };
        let before = &html[last_index..at];
        if !before.trim().is_empty() {
            if frames.len() > 1 {
                frames.last_mut().unwrap().inner_html.push_str(before);
            } else {
                frames[0].children.push(TemplateBlock {
                    name: "freeform".to_string(),
                    attrs: Value::Object(Default::default()),
                    inner_html: before.to_string(),
                    children: Vec::new(),
                    self_closing: false,
                });
            }
        }
        last_index = token_end;
        i = token_end;
        if is_close {
            // Pop until the matching open block (tolerates a missing
            // open); every popped block is attached to its parent.
            while frames.len() > 1 {
                let popped = frames.pop().unwrap();
                let matched = popped.name == name;
                frames.last_mut().unwrap().children.push(popped);
                if matched {
                    break;
                }
            }
            continue;
        }
        let block = TemplateBlock {
            name,
            attrs: parse_attrs(attrs_raw.as_deref()),
            inner_html: String::new(),
            children: Vec::new(),
            self_closing,
        };
        if self_closing {
            frames.last_mut().unwrap().children.push(block);
        } else {
            frames.push(block);
        }
    }
    let tail = &html[last_index..];
    if !tail.trim().is_empty() {
        if frames.len() > 1 {
            frames.last_mut().unwrap().inner_html.push_str(tail);
        } else {
            frames[0].children.push(TemplateBlock {
                name: "freeform".to_string(),
                attrs: Value::Object(Default::default()),
                inner_html: tail.to_string(),
                children: Vec::new(),
                self_closing: false,
            });
        }
    }
    // Attach any still-open blocks to their parents, innermost first.
    while frames.len() > 1 {
        let block = frames.pop().unwrap();
        frames.last_mut().unwrap().children.push(block);
    }
    frames.pop().unwrap().children
}

fn pagination_html(ctx: &TemplateContext) -> String {
    if ctx.total_pages <= 1 {
        return String::new();
    }
    let sep = if ctx.base_url.contains('?') { "&" } else { "?" };
    let prev = if ctx.page > 1 {
        format!(
            "<a href=\"{}\">&larr; Newer</a>",
            escape_html(&format!("{}{}page={}", ctx.base_url, sep, ctx.page - 1))
        )
    } else {
        "<span></span>".to_string()
    };
    let next = if ctx.page < ctx.total_pages {
        format!(
            "<a href=\"{}\">Older &rarr;</a>",
            escape_html(&format!("{}{}page={}", ctx.base_url, sep, ctx.page + 1))
        )
    } else {
        "<span></span>".to_string()
    };
    format!("<nav class=\"pagination\" aria-label=\"Pagination\">{prev}{next}</nav>")
}

fn resolve_preset_vars(s: &str) -> String {
    // `var:preset|spacing|60` -> `var(--wp--preset--spacing--60)`;
    // `var:preset|custom|slug` -> `var(--wp--custom--slug)`.
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(idx) = rest.find("var:preset|") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + "var:preset|".len()..];
        let mut parts = after.splitn(3, '|');
        let kind = parts.next().unwrap_or("");
        let slug = parts.next().unwrap_or("");
        let tail = parts.next().unwrap_or("");
        // slug ends at the first char that is not [a-z0-9-].
        let slug_end = slug
            .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
            .unwrap_or(slug.len());
        let slug = &slug[..slug_end];
        if kind.is_empty() || slug.is_empty() {
            out.push_str("var:preset|");
            rest = after;
            continue;
        }
        if kind == "custom" {
            out.push_str(&format!("var(--wp--custom--{slug})"));
        } else {
            out.push_str(&format!("var(--wp--preset--{kind}--{slug})"));
        }
        // `tail` starts right after the slug; the remainder of `after`
        // after kind|slug is `tail` plus whatever followed the slug.
        let consumed = "var:preset|".len() + kind.len() + 1 + slug_end;
        let _ = tail;
        rest = &rest[idx + consumed..];
    }
    out.push_str(rest);
    out
}

fn inline_style_from_attrs(attrs: &Value) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(style) = attrs.get("style").and_then(|v| v.as_object()) {
        if let Some(spacing) = style.get("spacing").and_then(|v| v.as_object()) {
            for key in ["padding", "margin"] {
                match spacing.get(key) {
                    Some(Value::String(v)) => parts.push(format!("{key}: {v}")),
                    Some(Value::Object(obj)) => {
                        for side in ["top", "right", "bottom", "left"] {
                            if let Some(Value::String(v)) = obj.get(side) {
                                parts.push(format!("{key}-{side}: {v}"));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(ty) = style.get("typography").and_then(|v| v.as_object()) {
            if let Some(Value::String(v)) = ty.get("fontSize") {
                parts.push(format!("font-size: {v}"));
            }
            if let Some(Value::String(v)) = ty.get("lineHeight") {
                parts.push(format!("line-height: {v}"));
            }
        }
        if let Some(color) = style.get("color").and_then(|v| v.as_object()) {
            if let Some(Value::String(v)) = color.get("background") {
                parts.push(format!("background-color: {v}"));
            }
            if let Some(Value::String(v)) = color.get("text") {
                parts.push(format!("color: {v}"));
            }
        }
    }
    parts
        .iter()
        .map(|p| resolve_preset_vars(p))
        .collect::<Vec<_>>()
        .join("; ")
}

fn block_class(attrs: &Value, base: &str) -> String {
    let mut classes = vec![base.to_string()];
    let str_attr = |k: &str| attrs.get(k).and_then(|v| v.as_str()).unwrap_or("");
    if !str_attr("className").is_empty() {
        classes.push(str_attr("className").to_string());
    }
    if !str_attr("align").is_empty() {
        classes.push(format!("align{}", str_attr("align")));
    }
    if !str_attr("backgroundColor").is_empty() {
        classes.push(format!(
            "has-{}-background-color",
            str_attr("backgroundColor")
        ));
    }
    if !str_attr("textColor").is_empty() {
        classes.push(format!("has-{}-color", str_attr("textColor")));
    }
    if !str_attr("fontSize").is_empty() {
        classes.push(format!("has-{}-font-size", str_attr("fontSize")));
    }
    if !str_attr("fontFamily").is_empty() {
        classes.push(format!("has-{}-font-family", str_attr("fontFamily")));
    }
    classes.join(" ")
}

struct RenderState<'a> {
    files: &'a BTreeMap<String, String>,
    depth: usize,
    warnings: Vec<String>,
    active_patterns: HashSet<String>,
    asset_uri_warned: bool,
    /// `(post url, src)` of the featured image this render has
    /// actually emitted via `post-featured-image`. `post-content`
    /// strips the first body image only when it matches this —
    /// the lead photo must not render twice on a single post, but
    /// a template with no featured-image block must keep its
    /// body image. Scoped to the post url so a query loop never
    /// lets one post's figure strip another post's body.
    featured_image_rendered: Option<(String, String)>,
}

fn to_content_block(block: &TemplateBlock) -> Block {
    Block::new(
        &block.name,
        block.attrs.clone(),
        &block.inner_html,
        block.self_closing,
    )
}

/// Percent-encode one URI component (moved from `pages.rs`: the
/// share block needs it here, and the fallback single page keeps
/// using it through this crate).
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*'
            | b'\'' | b'(' | b')' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Share links for one page (moved from `pages.rs`, unchanged
/// targets): X, Facebook, WhatsApp, Telegram. Returns
/// `(label, url)` pairs.
pub fn share_links(page_url: &str, title: &str) -> Vec<(String, String)> {
    let url = encode_uri_component(page_url);
    let text = encode_uri_component(title);
    vec![
        (
            "X".to_string(),
            format!("https://twitter.com/intent/tweet?text={text}&url={url}"),
        ),
        (
            "Facebook".to_string(),
            format!("https://www.facebook.com/sharer/sharer.php?u={url}"),
        ),
        (
            "WhatsApp".to_string(),
            format!("https://wa.me/?text={text}%20{url}"),
        ),
        (
            "Telegram".to_string(),
            format!("https://t.me/share/url?url={url}&text={text}"),
        ),
    ]
}

/// Inline SVG mark for a share target. Proper SVG, never emoji: the
/// share row is UI, and the antialgorithm rule is no emoji as icons.
/// Each mark is a plain 16×16 glyph in `currentColor`, so the theme
/// colours it.
fn share_icon(label: &str) -> &'static str {
    match label {
        "X" => "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M18.9 1.15h3.68l-8.04 9.19L24 22.85h-7.41l-5.8-7.58-6.64 7.58H.47l8.6-9.83L0 1.15h7.59l5.24 6.93 6.07-6.93Zm-1.29 19.5h2.04L6.49 3.24H4.3l13.31 17.41Z\"/></svg>",
        "Facebook" => "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M24 12.07C24 5.4 18.63 0 12 0S0 5.4 0 12.07C0 18.1 4.39 23.09 10.13 24v-8.44H7.08v-3.49h3.05V9.41c0-3.02 1.79-4.7 4.53-4.7 1.31 0 2.68.24 2.68.24v2.97h-1.51c-1.49 0-1.96.93-1.96 1.89v2.26h3.33l-.53 3.49h-2.8V24C19.61 23.09 24 18.1 24 12.07Z\"/></svg>",
        "WhatsApp" => "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M17.47 14.38c-.3-.15-1.76-.87-2.03-.97-.27-.1-.47-.15-.67.15-.2.3-.77.97-.94 1.17-.17.2-.35.22-.64.07-.3-.15-1.26-.46-2.39-1.47-.88-.79-1.48-1.76-1.65-2.06-.17-.3-.02-.46.13-.6.13-.14.3-.35.44-.52.15-.17.2-.3.3-.5.1-.2.05-.37-.02-.52-.08-.15-.67-1.62-.92-2.22-.24-.58-.49-.5-.67-.51h-.57c-.2 0-.52.07-.8.37-.27.3-1.04 1.02-1.04 2.5 0 1.47 1.07 2.9 1.22 3.1.15.2 2.11 3.22 5.1 4.51.71.31 1.27.49 1.7.63.72.23 1.37.2 1.88.12.58-.09 1.76-.72 2.01-1.41.25-.7.25-1.29.17-1.41-.07-.13-.27-.2-.57-.35M12.05 21.79h-.01a9.87 9.87 0 0 1-5.03-1.38l-.36-.21-3.74.98 1-3.65-.24-.37a9.86 9.86 0 1 1 8.38 4.63M12.05 0C5.5 0 .16 5.34.16 11.9c0 2.1.55 4.14 1.59 5.95L.06 24l6.3-1.65a11.9 11.9 0 0 0 5.68 1.45h.01c6.55 0 11.89-5.34 11.89-11.9 0-3.18-1.24-6.16-3.48-8.41A11.82 11.82 0 0 0 12.05 0\"/></svg>",
        _ => "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M11.94 0A12 12 0 1 0 24 12 12 12 0 0 0 11.94 0Zm4.89 8.17-1.64 7.73c-.12.55-.45.68-.9.42l-2.5-1.84-1.2 1.16c-.13.13-.24.24-.5.24l.18-2.54 4.62-4.18c.2-.18-.04-.28-.31-.1l-5.72 3.6-2.46-.77c-.54-.17-.55-.54.11-.8l9.62-3.71c.45-.16.84.1.7.79Z\"/></svg>",
    }
}

/// The share row for one post: a labelled list of share links with
/// SVG marks. `site_url` is the absolute site URL; when it is empty
/// the post's relative URL is used as-is. `networks` keeps only the
/// named targets, in the order listed (`facebook`, `x`, `whatsapp`,
/// `telegram`); empty means all four, in the default order.
/// `compact` drops the "Share this post" heading (the top share row)
/// and renders icon-only circular buttons; `heading` (e.g. `"SHARE"`)
/// renders that word as a `<span class="az-share-heading">` before
/// the same icon-only buttons. `copy` adds the original's
/// copy-link button (`li.salin-url`, clipboard icon, mobile-only
/// like the template) plus the `#popup` the client script shows on
/// copy — the template's `salin-url` item in `bagikan1`.
fn post_share_html(
    post: &TemplatePostData,
    site_url: &str,
    networks: &[&str],
    compact: bool,
    heading: &str,
    copy: bool,
) -> String {
    let page_url = if site_url.is_empty() {
        post.url.clone()
    } else {
        format!("{}{}", site_url.trim_end_matches('/'), post.url)
    };
    let title = if post.title.is_empty() {
        "(untitled)"
    } else {
        &post.title
    };
    let wanted = |label: &str| -> bool {
        if networks.is_empty() {
            return true;
        }
        networks.iter().any(|n| {
            let n = n.to_ascii_lowercase();
            match label {
                "X" => n == "x" || n == "twitter",
                "Facebook" => n == "facebook",
                "WhatsApp" => n == "whatsapp",
                "Telegram" => n == "telegram",
                _ => false,
            }
        })
    };
    let mut all = share_links(&page_url, title);
    if !networks.is_empty() {
        // Keep the requested order, not the default one.
        let order = |label: &str| {
            networks
                .iter()
                .position(|n| {
                    let n = n.to_ascii_lowercase();
                    match label {
                        "X" => n == "x" || n == "twitter",
                        "Facebook" => n == "facebook",
                        "WhatsApp" => n == "whatsapp",
                        "Telegram" => n == "telegram",
                        _ => false,
                    }
                })
                .unwrap_or(usize::MAX)
        };
        all.sort_by_key(|(label, _)| order(label));
    }
    let icon_only = compact || !heading.is_empty();
    let mut links = all
        .into_iter()
        .filter(|(label, _)| wanted(label))
        .map(|(label, url)| {
            if icon_only {
                format!(
                    "<li><a class=\"wl-share-link wl-share-{}\" href=\"{}\" target=\"_blank\" rel=\"noreferrer\" aria-label=\"{}\">{}</a></li>",
                    label.to_ascii_lowercase(),
                    escape_html(&url),
                    escape_html(&label),
                    share_icon(&label)
                )
            } else {
                format!(
                    "<li><a class=\"wl-share-link wl-share-{}\" href=\"{}\" target=\"_blank\" rel=\"noreferrer\">{}{}</a></li>",
                    label.to_ascii_lowercase(),
                    escape_html(&url),
                    share_icon(&label),
                    escape_html(&label)
                )
            }
        })
        .collect::<Vec<_>>()
        .join("");
    if copy {
        // The template's `salin-url` item: a clipboard icon that
        // copies "title:\nurl" (CLIENT_JS) and shows #popup.
        links.push_str("<li class=\"salin-url\"><span><a class=\"wl-share-link wl-share-copy\" href=\"#\" title=\"Copy to clipboard\" aria-label=\"Copy link\"><svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2\"/><rect x=\"8\" y=\"2\" width=\"8\" height=\"4\" rx=\"1\" ry=\"1\"/></svg></a></span></li>");
    }
    let popup = if copy {
        "<div id=\"popup\" style=\"display: none;\">URL copied to clipboard!</div>"
    } else {
        ""
    };
    if !heading.is_empty() {
        format!(
            "<div class=\"wl-share wl-share--compact az-share\" data-wl-region=\"after-content\" aria-label=\"{}\"><span class=\"az-share-heading\">{}</span><ul>{links}</ul></div>{popup}",
            escape_html(heading),
            escape_html(heading)
        )
    } else if compact {
        format!(
            "<div class=\"wl-share wl-share--compact\" data-wl-region=\"after-content\" aria-label=\"Share this post\"><ul>{links}</ul></div>{popup}"
        )
    } else {
        format!(
            "<section class=\"wl-share\" data-wl-region=\"after-content\" aria-label=\"Share this post\"><h2>Share this post</h2><ul>{links}</ul></section>{popup}"
        )
    }
}

/// The "Last Updated" line for one post: empty when the post was
/// never modified after publishing (same calendar day), else the
/// live blog's line with the human modified date.
fn updated_line(post: &TemplatePostData) -> String {
    if post.modified.is_empty() {
        return String::new();
    }
    let published: String = post.date.chars().take(10).collect();
    let modified: String = post.modified.chars().take(10).collect();
    if modified == published {
        return String::new();
    }
    format!(
        "<span class=\"wl-post-updated\">Last Updated {}</span>",
        escape_html(&format_date(&post.modified))
    )
}

/// A genuinely short snippet for a post excerpt: at most 25 words
/// and 160 characters, cut at a word boundary, with an ellipsis when
/// anything was cut. A seed post whose `post_excerpt` IS its full
/// body used to print the whole body on the home page; the excerpt
/// block now never emits more than this. An empty excerpt stays
/// empty (the caller renders nothing), and a short excerpt comes
/// back unchanged (no ellipsis added).
pub(crate) fn short_excerpt(excerpt: &str) -> String {
    let text = excerpt.trim();
    if text.is_empty() {
        return String::new();
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= 25 && text.chars().count() <= 160 {
        return text.to_string();
    }
    let mut out = String::new();
    for (i, word) in words.iter().enumerate() {
        if i >= 25 {
            break;
        }
        let add = out.chars().count() + if out.is_empty() { 0 } else { 1 } + word.chars().count();
        if add > 160 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        // One very long first word: cut it at the char limit.
        out = text.chars().take(160).collect();
    }
    out.push('…');
    out
}

/// One attribute's value from a single HTML tag (`<img …>`):
/// double-quoted, single-quoted or bare. Case-insensitive name.
fn html_attr(tag: &str, name: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len()
            && (bytes[i].is_ascii_whitespace() || bytes[i] == b'<' || bytes[i] == b'/')
        {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && (bytes[i].is_ascii_alphanumeric()
                || bytes[i] == b'-'
                || bytes[i] == b'_'
                || bytes[i] == b':')
        {
            i += 1;
        }
        if i == name_start {
            // A stray char (e.g. `=`); skip it and keep scanning.
            i += 1;
            continue;
        }
        let attr_name = &tag[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        let value = if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            let value_start = i;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            let value = tag[value_start..i].to_string();
            i += 1;
            value
        } else {
            let value_start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                i += 1;
            }
            tag[value_start..i].to_string()
        };
        if attr_name.eq_ignore_ascii_case(name) {
            return Some(value);
        }
    }
    None
}

/// The first `<img>` in rendered HTML, as `(src, alt)`: the
/// featured-image fallback — a post with no `_thumbnail_id` still
/// shows the first image from its body, never a broken-image glyph
/// or an empty slide. `None` when the HTML holds no image with a
/// non-empty `src`.
pub fn first_image_in_html(html: &str) -> Option<(String, String)> {
    let bytes = html.as_bytes();
    let mut i = 0usize;
    while i + 4 <= bytes.len() {
        if bytes[i] == b'<'
            && html[i + 1..i + 4].eq_ignore_ascii_case("img")
            && matches!(
                bytes.get(i + 4),
                Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') | Some(b'/') | Some(b'>')
            )
        {
            let after = &html[i..];
            let Some(end) = after.find('>') else {
                return None;
            };
            let tag = &after[..end];
            if let Some(src) = html_attr(tag, "src") {
                if !src.trim().is_empty() {
                    let alt = html_attr(tag, "alt").unwrap_or_default();
                    return Some((src, alt));
                }
            }
            i += 4;
        } else {
            i += 1;
        }
    }
    None
}

/// A Blogger image-size path segment: `s2048`, `s1536`, or a
/// `w400-h225-p-k-no-nu` resize spec — `s`/`w`, digits first, then
/// only ASCII alphanumerics and `-`. A real directory name never
/// matches (it does not start `s`/`w` + digit).
fn is_blogger_size_segment(seg: &str) -> bool {
    let bytes = seg.as_bytes();
    bytes.len() >= 2
        && (bytes[0] == b's' || bytes[0] == b'w')
        && bytes[1].is_ascii_digit()
        && bytes
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || *c == b'-')
}

/// An image URL with Blogger size segments removed and any query /
/// fragment dropped, so `.../s2048/photo.jpg` and
/// `.../w400-h225-p-k-no-nu/photo.jpg` compare equal to each other
/// and to the size-less `.../photo.jpg`.
fn normalised_image_url(url: &str) -> String {
    let url = url.trim().split(['?', '#']).next().unwrap_or("");
    url.split('/')
        .filter(|seg| !is_blogger_size_segment(seg))
        .collect::<Vec<_>>()
        .join("/")
}

/// The same image? Exact match first, then the size-segment-free
/// form, then — only when at least one URL carries a Blogger size
/// segment — the filename after that segment: the local
/// `/media/az/img01_0.jpg` copy and the googleusercontent original
/// `.../s2048/img01_0.jpg` differ only there. The filename must
/// carry an extension, so a bare directory name never matches.
fn same_image_url(a: &str, b: &str) -> bool {
    let a = a.trim();
    let b = b.trim();
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    if normalised_image_url(a) == normalised_image_url(b) {
        return true;
    }
    let sized = a.split('/').any(is_blogger_size_segment)
        || b.split('/').any(is_blogger_size_segment);
    if !sized {
        return false;
    }
    let filename = |u: &str| {
        u.trim()
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string()
    };
    let (fa, fb) = (filename(a), filename(b));
    !fa.is_empty() && fa.contains('.') && fa == fb
}

/// Byte range of the first `<img ...>` tag in `html`, plus its
/// `src`. `None` when there is no image with a non-empty `src`.
fn first_img_tag(html: &str) -> Option<(usize, usize, String)> {
    let bytes = html.as_bytes();
    let mut i = 0usize;
    while i + 4 <= bytes.len() {
        if html.is_char_boundary(i)
            && bytes[i] == b'<'
            && html[i + 1..i + 4].eq_ignore_ascii_case("img")
            && matches!(
                bytes.get(i + 4),
                Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') | Some(b'/') | Some(b'>')
            )
        {
            let after = &html[i..];
            let Some(end) = after.find('>') else {
                return None;
            };
            let tag = &after[..end];
            if let Some(src) = html_attr(tag, "src") {
                if !src.trim().is_empty() {
                    return Some((i, i + end + 1, src));
                }
            }
            i += 4;
        } else {
            i += 1;
        }
    }
    None
}

/// Remove the FIRST `<img>` in `html`, but only when its `src` is
/// the same image as `featured_src` (see `same_image_url`). A
/// non-matching first image — or no image at all — leaves the body
/// untouched, and only the first image is ever touched. When the
/// image is the sole content of a wrapper (`<div class="separator">`,
/// `<a>`, `<p>`, `<figure>`, nested in that order), the empty
/// wrapper goes with it, so no hollow separator div is left behind;
/// a wrapper holding anything else keeps the image's tag removed
/// only. Returns the body unchanged when there is no featured
/// image to match against.
fn strip_first_matching_image(html: &str, featured_src: &str) -> String {
    let Some((mut start, mut end, src)) = first_img_tag(html) else {
        return html.to_string();
    };
    if !same_image_url(&src, featured_src) {
        return html.to_string();
    }
    // Expand outwards over wrappers that contain only this image.
    loop {
        let mut j = start;
        while j > 0 && html.as_bytes()[j - 1].is_ascii_whitespace() {
            j -= 1;
        }
        if j == 0 || html.as_bytes()[j - 1] != b'>' {
            break;
        }
        let Some(lt) = html[..j - 1].rfind('<') else {
            break;
        };
        let tag = &html[lt + 1..j - 1];
        if tag.starts_with('/') || tag.ends_with('/') {
            break;
        }
        let name = tag
            .split(|c: char| c.is_ascii_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        if !matches!(
            name.to_ascii_lowercase().as_str(),
            "a" | "div" | "p" | "figure"
        ) {
            break;
        }
        let mut k = end;
        while k < html.len() && html.as_bytes()[k].is_ascii_whitespace() {
            k += 1;
        }
        let close = format!("</{name}>");
        if html[k..].len() < close.len()
            || !html[k..k + close.len()].eq_ignore_ascii_case(&close)
        {
            break;
        }
        start = lt;
        end = k + close.len();
    }
    let mut out = String::with_capacity(html.len() - (end - start));
    out.push_str(&html[..start]);
    out.push_str(&html[end..]);
    out
}

/// A post's display image: its assigned featured image first, else
/// the first `<img>` in its rendered content. `(url, alt)` — the alt
/// falls back to the post title when neither source names one.
fn post_image(post: &TemplatePostData) -> Option<(String, String)> {
    if let Some(url) = &post.featured_image_url {
        let alt = if post.featured_image_alt.trim().is_empty() {
            post.title.clone()
        } else {
            post.featured_image_alt.clone()
        };
        return Some((url.clone(), alt));
    }
    first_image_in_html(&post.content_html).map(|(src, alt)| {
        let alt = if alt.trim().is_empty() {
            post.title.clone()
        } else {
            alt
        };
        (src, alt)
    })
}

/// Days from civil (Howard Hinnant's algorithm, as in
/// `pages::days_from_civil` — kept local because that one is
/// private): the day count for a `(year, month, day)`.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if month > 2 { month - 3 } else { month + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Weekday name for a stored ISO date ("Thursday").
/// 1970-01-01 was a Thursday, so the weekday is `(days + 4) % 7`
/// with 0 = Sunday. `None` when the date does not parse.
fn weekday_name(iso: &str) -> Option<&'static str> {
    let (year, month, day) = crate::pages::parse_iso_date(iso)?;
    let days = days_from_civil(year, month, day);
    Some(
        [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ][((days + 4).rem_euclid(7)) as usize],
    )
}

/// "Thursday, August 1, 2024" for an ISO date; `None` when the date
/// does not parse.
fn long_weekday_date(iso: &str) -> Option<String> {
    let weekday = weekday_name(iso)?;
    Some(format!("{weekday}, {}", format_date(iso)))
}

/// "August 01, 2024": month name, zero-padded day, year.
fn short_padded_date(iso: &str) -> Option<String> {
    let (year, month, day) = crate::pages::parse_iso_date(iso)?;
    Some(format!(
        "{} {:02}, {}",
        crate::pages::month_name(month),
        day,
        year
    ))
}

/// Add class `az-first-para` to the FIRST `<p>` of a rendered body
/// (the theme styles its `::first-letter` as the large blue drop
/// cap). A `<p>` that already has a class keeps it, with
/// `az-first-para` appended; any other attributes are untouched. A
/// body with no `<p>` comes back unchanged.
fn add_first_para_class(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let Some(at) = lower.find("<p") else {
        return html.to_string();
    };
    let after = &html[at..];
    let next = after.chars().nth(2);
    if !matches!(
        next,
        Some(' ') | Some('\t') | Some('\n') | Some('\r') | Some('>') | Some('/')
    ) {
        return html.to_string();
    }
    let Some(end) = after.find('>') else {
        return html.to_string();
    };
    let tag = &after[..end];
    let tag_lower = tag.to_ascii_lowercase();
    if let Some(class_at) = tag_lower.find("class=") {
        // The char before `class` must be whitespace, so a
        // `data-class` attribute never matches.
        let boundary = class_at == 0
            || tag.as_bytes()[class_at - 1].is_ascii_whitespace();
        if boundary {
            let quote_pos = class_at + "class=".len();
            let quote = tag.as_bytes().get(quote_pos).copied();
            if quote == Some(b'"') || quote == Some(b'\'') {
                let value_start = quote_pos + 1;
                let value_end = tag[value_start..]
                    .find(quote.unwrap() as char)
                    .map(|e| value_start + e);
                if let Some(value_end) = value_end {
                    let existing = &tag[value_start..value_end];
                    if existing.split_whitespace().any(|c| c == "az-first-para") {
                        return html.to_string();
                    }
                    // Insert before the closing quote: everything up
                    // to the value end, the new class, then the rest.
                    let mut out = String::with_capacity(html.len() + 14);
                    out.push_str(&html[..at]);
                    out.push_str(&tag[..value_end]);
                    out.push_str(" az-first-para");
                    out.push_str(&tag[value_end..]);
                    out.push_str(&html[at + end..]);
                    return out;
                }
            }
        }
    }
    // No class attribute: add one right after `<p`.
    let mut out = String::with_capacity(html.len() + 22);
    out.push_str(&html[..at]);
    out.push_str("<p class=\"az-first-para\"");
    out.push_str(&html[at + 2..]);
    out
}

/// Re-shape a pre-rendered comments section into the real blog's
/// form: heading "Comments", empty state "There are no comments
/// posted yet. Be the first one!", form heading "Post a new
/// comment", textarea FIRST then Name then Email, submit "Submit
/// Comment". `pages::comments_html` now emits this shape directly;
/// this stays as a safety net for older stored HTML. The comment
/// list itself is untouched. Anything that does not match the known
/// shape passes through unchanged, so a future `comments_html`
/// change degrades to the old form rather than a broken one.
fn restyle_comments_html(html: &str) -> String {
    let mut out = html.to_string();
    // Heading: `<h2>Comments (N)</h2>` -> `<h2>Comments</h2>`.
    if let Some(start) = out.find("<h2>Comments") {
        if let Some(end) = out[start..].find("</h2>") {
            out.replace_range(start..start + end + "</h2>".len(), "<h2>Comments</h2>");
        }
    }
    out = out.replace(
        "<p>No comments yet.</p>",
        "<p>There are no comments posted yet. Be the first one!</p>",
    );
    out = out.replace("<h3>Leave a reply</h3>", "<h3>Post a new comment</h3>");
    out = out.replace(">Post comment</button>", ">Submit Comment</button>");
    // Field order inside the form: Name, Email, Comment ->
    // Comment, Name, Email. The three chunks are cut at their
    // labels; the honeypot + submit stay at the end.
    if let Some(form_start) = out.find("<form") {
        if let Some(form_end_rel) = out[form_start..].find("</form>") {
            let form_end = form_start + form_end_rel;
            let form = &out[form_start..form_end];
            let author = form.find("<label for=\"comment-author\">");
            let email = form.find("<label for=\"comment-email\">");
            let comment = form.find("<label for=\"comment-content\">");
            if let (Some(a), Some(e), Some(c)) = (author, email, comment) {
                if a < e && e < c {
                    if let Some(c_end) = form[c..]
                        .find("</textarea>")
                        .map(|x| c + x + "</textarea>".len())
                    {
                        let new_form = format!(
                            "{}{}{}{}{}",
                            &form[..a],
                            &form[c..c_end],
                            &form[a..e],
                            &form[e..c],
                            &form[c_end..]
                        );
                        out.replace_range(form_start..form_end, &new_form);
                    }
                }
            }
        }
    }
    out
}

/// The byline + reading meta for one post. Only the parts the post
/// actually has are shown: author (linked when there is an author
/// archive), publish date (human, "August 13, 2024"), reading time,
/// updated date when it differs from the publish date ("Last Updated
/// …"), and the comment count when there is one. `relative` adds the
/// relative age in parentheses after the date ("2 years ago"), as the
/// live blog shows it. `fields` keeps only the named parts
/// (`author,date,reading,updated,comments` — empty means all); the
/// Azuranook single uses `author,date,updated,comments` so its
/// byline is the live "Admin + date" line, no reading time. The
/// separator is a middot in the markup, styled by the theme.
///
/// `format="long"` renders the Azuranook single's centred byline
/// instead: the author name (orange via the theme, "Admin" when the
/// post has no author) with an inline SVG person icon + verified
/// check, then the date as `Thursday, August 1, 2024 | August 01,
/// 2024` (weekday long date, pipe, zero-padded short date), wrapped
/// in `<p class="wp-block-post-meta az-byline">`. Any other format
/// (including empty) renders the default byline above.
fn post_meta_html(
    post: &TemplatePostData,
    relative: bool,
    fields: &[&str],
    format: &str,
) -> String {
    let show = |field: &str| fields.is_empty() || fields.contains(&field);
    if format == "long" {
        let mut parts: Vec<String> = Vec::new();
        if show("author") {
            let name = if post.author.is_empty() {
                "Admin".to_string()
            } else {
                post.author.clone()
            };
            parts.push(format!(
                "<span class=\"az-byline-admin\"><svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M12 12a4.5 4.5 0 1 0-4.5-4.5A4.5 4.5 0 0 0 12 12Zm0 2c-3 0-7.5 1.5-7.5 4.5V20h15v-1.5C19.5 15.5 15 14 12 14Z\"/></svg>{}<svg viewBox=\"0 0 24 24\" width=\"14\" height=\"14\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M12 2a10 10 0 1 0 10 10A10 10 0 0 0 12 2Zm-1.5 14.5-3.5-3.5 1.4-1.4 2.1 2.1 4.6-4.6 1.4 1.4Z\"/></svg></span>",
                escape_html(&name)
            ));
        }
        if show("date") && !post.date.is_empty() {
            let long = long_weekday_date(&post.date)
                .unwrap_or_else(|| format_date(&post.date));
            let short = short_padded_date(&post.date)
                .unwrap_or_else(|| format_date(&post.date));
            parts.push(format!(
                "<time class=\"wl-meta-date\" datetime=\"{}\">{} | {}</time>",
                escape_html(&post.date),
                escape_html(&long),
                escape_html(&short)
            ));
        }
        if parts.is_empty() {
            return String::new();
        }
        return format!(
            "<p class=\"wp-block-post-meta az-byline\">{}</p>",
            parts.join(" ")
        );
    }
    let mut parts: Vec<String> = Vec::new();
    if show("author") && !post.author.is_empty() {
        let name = escape_html(&post.author);
        let byline = if post.author_url.is_empty() {
            format!("<span class=\"wl-byline-author\">{name}</span>")
        } else {
            format!(
                "<a class=\"wl-byline-author\" href=\"{}\">{name}</a>",
                escape_html(&post.author_url)
            )
        };
        parts.push(format!("<span class=\"wl-meta-byline\">By {byline}</span>"));
    }
    if show("date") && !post.date.is_empty() {
        let mut text = format_date(&post.date);
        if relative {
            let rel = format_relative_date(&post.date);
            if !rel.is_empty() {
                text = format!("{text} ({rel})");
            }
        }
        parts.push(format!(
            "<time class=\"wl-meta-date\" datetime=\"{}\">{}</time>",
            escape_html(&post.date),
            escape_html(&text)
        ));
    }
    if show("reading") && post.reading_minutes > 0 {
        let mins = post.reading_minutes;
        let label = if mins == 1 {
            "1 min read".to_string()
        } else {
            format!("{mins} min read")
        };
        parts.push(format!("<span class=\"wl-meta-reading\">{label}</span>"));
    }
    if show("updated")
        && !post.modified.is_empty()
        && post.modified.chars().take(10).collect::<String>()
            != post.date.chars().take(10).collect::<String>()
    {
        parts.push(format!(
            "<span class=\"wl-meta-updated\">Last Updated <time datetime=\"{}\">{}</time></span>",
            escape_html(&post.modified),
            escape_html(&format_date(&post.modified))
        ));
    }
    if show("comments") && post.comment_count > 0 {
        let n = post.comment_count;
        let label = if n == 1 {
            "1 comment".to_string()
        } else {
            format!("{n} comments")
        };
        parts.push(format!(
            "<a class=\"wl-meta-comments\" href=\"#comments\">{label}</a>"
        ));
    }
    if parts.is_empty() {
        return String::new();
    }
    format!(
        "<p class=\"wp-block-post-meta\">{}</p>",
        parts.join(" <span class=\"wl-meta-sep\" aria-hidden=\"true\">·</span> ")
    )
}

/// The author box: name (linked when there is an author archive)
/// plus bio. Renders nothing when there is no author at all.
fn post_author_html(post: &TemplatePostData) -> String {
    if post.author.is_empty() {
        return String::new();
    }
    let name = escape_html(&post.author);
    let heading = if post.author_url.is_empty() {
        format!("<h2>Written by {name}</h2>")
    } else {
        format!(
            "<h2>Written by <a href=\"{}\">{name}</a></h2>",
            escape_html(&post.author_url)
        )
    };
    let bio = if post.author_bio.is_empty() {
        String::new()
    } else {
        format!("<p>{}</p>", escape_html(&post.author_bio))
    };
    format!(
        "<section class=\"wl-author-box\" data-wl-region=\"after-content\" aria-label=\"About the author\">{heading}{bio}</section>"
    )
}

/// The keep-reading list: same-category posts, newest first, at
/// most 6, never the current post and never the same post twice.
/// The heading comes from the block's `heading` attr when set, else
/// "Keep reading" — rendered exactly as passed, as an `<h3>`. Each
/// item carries a thumbnail when the post has an image (assigned
/// featured image, else the first image in its content), its title,
/// date and a short snippet (never a full body).
fn post_related_html(post: &TemplatePostData, heading: &str) -> String {
    let heading = if heading.is_empty() {
        "Keep reading"
    } else {
        heading
    };
    let mut seen: HashSet<&str> = HashSet::new();
    let mut items: Vec<String> = Vec::new();
    for r in &post.related {
        if r.url.is_empty() || r.url == post.url || !seen.insert(r.url.as_str()) {
            continue;
        }
        if items.len() >= 6 {
            break;
        }
        let thumb = match post_image(r) {
            Some((src, alt)) => format!(
                "<div class=\"item-thumbnail\"><a href=\"{}\"><img src=\"{}\" alt=\"{}\" loading=\"lazy\"></a></div>",
                escape_html(&r.url),
                escape_html(&src),
                escape_html(&alt),
            ),
            None => String::new(),
        };
        let date = if r.date.is_empty() {
            String::new()
        } else {
            format!(
                "<time datetime=\"{}\">{}</time>",
                escape_html(&r.date),
                escape_html(&format_date(&r.date))
            )
        };
        let excerpt = if r.excerpt.is_empty() {
            String::new()
        } else {
            let short = short_excerpt(&r.excerpt);
            if short.is_empty() {
                String::new()
            } else {
                format!("<p>{}</p>", escape_html(&short))
            }
        };
        items.push(format!(
            "<li>{thumb}<h3><a href=\"{}\">{}</a></h3>{date}{excerpt}</li>",
            escape_html(&r.url),
            escape_html(if r.title.is_empty() { "(untitled)" } else { &r.title })
        ));
    }
    if items.is_empty() {
        return String::new();
    }
    format!(
        "<section class=\"wl-related\" data-wl-region=\"after-content\" aria-label=\"Related posts\"><h3>{}</h3><ul>{}</ul></section>",
        escape_html(heading),
        items.join("")
    )
}

/// Older / newer post navigation. Each side renders only when that
/// neighbour exists; the labels name the direction, the link names
/// the post. `older_label` / `newer_label` override the defaults
/// ("Older post" / "Newer post") — the Azuranook single uses the
/// live blog's "Next Article" / "Previous Article" wording.
fn post_navigation_html(post: &TemplatePostData, older_label: &str, newer_label: &str) -> String {
    let older_label = if older_label.is_empty() {
        "Older post"
    } else {
        older_label
    };
    let newer_label = if newer_label.is_empty() {
        "Newer post"
    } else {
        newer_label
    };
    let older = post.prev.as_ref().map(|p| {
        format!(
            "<a class=\"wl-post-nav-older\" href=\"{}\" rel=\"prev\"><span class=\"wl-post-nav-label\">{}</span><span class=\"wl-post-nav-title\">{}</span></a>",
            escape_html(&p.url),
            escape_html(older_label),
            escape_html(if p.title.is_empty() { "(untitled)" } else { &p.title })
        )
    });
    let newer = post.next.as_ref().map(|p| {
        format!(
            "<a class=\"wl-post-nav-newer\" href=\"{}\" rel=\"next\"><span class=\"wl-post-nav-label\">{}</span><span class=\"wl-post-nav-title\">{}</span></a>",
            escape_html(&p.url),
            escape_html(newer_label),
            escape_html(if p.title.is_empty() { "(untitled)" } else { &p.title })
        )
    });
    if older.is_none() && newer.is_none() {
        return String::new();
    }
    format!(
        "<nav class=\"wl-post-nav\" aria-label=\"More posts\">{}{}</nav>",
        older.unwrap_or_default(),
        newer.unwrap_or_default()
    )
}

// ------------------------------------------------------------ menus
//
// One nav renderer for both render paths (contract §7): the block
// theme's `wp:navigation` block and the M2/layout fallback call this
// with the same tree, so a menu looks and behaves the same whichever
// path renders the page. Zero JavaScript: dropdowns open on
// `:hover`/`:focus-within`, the mobile drawer is a native `<details>`.

/// Render a menu tree as nested lists. `class` is the `<nav>` class
/// (`wp-block-navigation` on the theme path, `wl-nav` on the fallback
/// path). A top-level item with `mega` renders a panel instead of a
/// plain dropdown: its children fill `columns` columns, plus the
/// featured card when present.
pub(crate) fn render_nav_html(links: &[TemplateLink], class: &str, aria_label: &str) -> String {
    if links.is_empty() {
        return String::new();
    }
    let items = render_nav_items(links, true);
    format!(
        "<nav class=\"{}\" aria-label=\"{}\"><ul class=\"wl-nav-list\">{items}</ul></nav>",
        escape_html(class),
        escape_html(aria_label)
    )
}

/// Render a menu as a flat list (footer, sidebar, plugin slots —
/// contract §7.1: a footer is a sitemap, not a nav, so children
/// follow their parent flatly).
pub(crate) fn render_nav_flat_html(links: &[TemplateLink], class: &str, aria_label: &str) -> String {
    if links.is_empty() {
        return String::new();
    }
    fn flat(links: &[TemplateLink], out: &mut Vec<String>) {
        for link in links {
            out.push(format!(
                "<li><a href=\"{}\">{}</a></li>",
                escape_html(&link.url),
                escape_html(&link.title)
            ));
            flat(&link.children, out);
        }
    }
    let mut items = Vec::new();
    flat(links, &mut items);
    format!(
        "<nav class=\"{}\" aria-label=\"{}\"><ul class=\"wl-nav-list\">{}</ul></nav>",
        escape_html(class),
        escape_html(aria_label),
        items.join("")
    )
}

fn render_nav_items(links: &[TemplateLink], top_level: bool) -> String {
    let mut out = String::new();
    for link in links {
        let has_children = !link.children.is_empty();
        if let Some(mega) = &link.mega {
            if top_level {
                out.push_str(&render_mega_item(link, mega));
                continue;
            }
        }
        if has_children {
            out.push_str(&format!(
                "<li class=\"wl-has-children\"><a href=\"{}\" aria-haspopup=\"true\" aria-expanded=\"false\">{}</a><ul class=\"wl-submenu\">{}</ul></li>",
                escape_html(&link.url),
                escape_html(&link.title),
                render_nav_items(&link.children, false)
            ));
        } else {
            out.push_str(&format!(
                "<li><a href=\"{}\">{}</a></li>",
                escape_html(&link.url),
                escape_html(&link.title)
            ));
        }
    }
    out
}

fn render_mega_item(link: &TemplateLink, mega: &TemplateMega) -> String {
    let columns = wordless_kernel::menu::mega_columns(&link.children, mega.columns as usize);
    let mut cols_html = String::new();
    for column in columns {
        let items = render_nav_items(column, false);
        cols_html.push_str(&format!("<div class=\"wl-mega-column\"><ul>{items}</ul></div>"));
    }
    let featured_html = match &mega.featured {
        Some(f) => format!(
            "<a class=\"wl-mega-featured\" href=\"{}\"><span class=\"wl-mega-featured-kind\">{}</span><span class=\"wl-mega-featured-title\">{}</span></a>",
            escape_html(&f.url),
            escape_html(&f.kind),
            escape_html(&f.title)
        ),
        None => String::new(),
    };
    format!(
        "<li class=\"wl-has-children wl-mega\"><a href=\"{}\" aria-haspopup=\"true\" aria-expanded=\"false\">{}</a><div class=\"wl-mega-panel\"><div class=\"wl-mega-columns\">{cols_html}</div>{featured_html}</div></li>",
        escape_html(&link.url),
        escape_html(&link.title)
    )
}

/// The mobile menu as a real bottom sheet / drawer (contract §7.1):
/// a native `<details>` fixed to the bottom of the viewport on phone
/// widths, with the mobile location's menu (or the header menu when
/// no mobile menu is assigned — the caller passes the resolved list).
/// Nested items are nested `<details>`; everything works without JS
/// and is keyboard-operable through the `<summary>` toggles.
pub(crate) fn render_mobile_drawer_html(links: &[TemplateLink]) -> String {
    if links.is_empty() {
        return String::new();
    }
    fn drawer_items(links: &[TemplateLink]) -> String {
        let mut out = String::new();
        for link in links {
            if link.children.is_empty() {
                out.push_str(&format!(
                    "<li><a href=\"{}\">{}</a></li>",
                    escape_html(&link.url),
                    escape_html(&link.title)
                ));
            } else {
                out.push_str(&format!(
                    "<li><details class=\"wl-mobile-submenu\"><summary>{}</summary><ul>{}</ul></details></li>",
                    escape_html(&link.title),
                    drawer_items(&link.children)
                ));
            }
        }
        out
    }
    format!(
        "<details class=\"wl-mobile-nav\"><summary class=\"wl-mobile-nav-toggle\">Menu</summary><div class=\"wl-mobile-nav-sheet\"><ul class=\"wl-mobile-nav-list\">{}</ul></div></details>",
        drawer_items(links)
    )
}

fn render_blocks(
    blocks: &[TemplateBlock],
    ctx: &TemplateContext,
    state: &mut RenderState,
) -> String {
    blocks
        .iter()
        .map(|b| render_template_block(b, ctx, state))
        .collect::<Vec<_>>()
        .join("\n")
}

fn render_template_block(
    block: &TemplateBlock,
    ctx: &TemplateContext,
    state: &mut RenderState,
) -> String {
    let attrs = &block.attrs;
    let attr_str = |k: &str| attrs.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let attr_level = |default: i64| -> i64 {
        match attrs.get("level").and_then(|v| v.as_f64()) {
            Some(l) if (1.0..=6.0).contains(&l) => l.floor() as i64,
            _ => default,
        }
    };
    match block.name.as_str() {
        "freeform" => block.inner_html.clone(),
        "template-part" => {
            let slug = attr_str("slug");
            if slug.is_empty() {
                return String::new();
            }
            if state.depth >= 5 {
                state
                    .warnings
                    .push(format!("Template part \"{slug}\" skipped: nesting too deep."));
                return String::new();
            }
            let Some(part) = state.files.get(&format!("parts/{slug}.html")) else {
                state
                    .warnings
                    .push(format!("Template part \"{slug}\" not found in the theme."));
                return String::new();
            };
            let inner = parse_template_blocks(part);
            state.depth += 1;
            let out = render_blocks(&inner, ctx, state);
            state.depth -= 1;
            out
        }
        "site-title" => {
            let level = attr_level(1);
            format!(
                "<h{level} class=\"wp-block-site-title\"><a href=\"/\">{}</a></h{level}>",
                escape_html(&ctx.site_name)
            )
        }
        "site-tagline" => {
            if ctx.description.is_empty() {
                String::new()
            } else {
                format!(
                    "<p class=\"wp-block-site-tagline\">{}</p>",
                    escape_html(&ctx.description)
                )
            }
        }
        "navigation" => {
            // `{"location": "footer"}` (or `sidebar`, or a plugin
            // location) renders that location's menu; no location
            // means the header menu (contract §4). The header nav is
            // followed by the mobile drawer, which shows the mobile
            // menu or falls back to the header menu (contract §4.1).
            let location = {
                let l = attr_str("location");
                if l.is_empty() { "header" } else { l }
            };
            let links: &[TemplateLink] = if location == "header" {
                &ctx.nav
            } else {
                ctx.nav_menus.get(location).map(|v| v.as_slice()).unwrap_or(&[])
            };
            if location == "footer" || location == "sidebar" {
                return render_nav_flat_html(links, "wp-block-navigation wl-footer-nav", "Secondary");
            }
            if location != "header" {
                return render_nav_html(links, "wp-block-navigation", "Secondary");
            }
            if links.is_empty() {
                return String::new();
            }
            let mobile: &[TemplateLink] = ctx
                .nav_menus
                .get("mobile")
                .map(|v| v.as_slice())
                .filter(|v| !v.is_empty())
                .unwrap_or(links);
            format!(
                "{}{}",
                render_nav_html(links, "wp-block-navigation", "Primary"),
                render_mobile_drawer_html(mobile)
            )
        }
        "query" => {
            let posts = ctx.posts.clone().unwrap_or_default();
            let template = block.children.iter().find(|c| c.name == "post-template");
            let Some(template) = template else {
                return render_blocks(&block.children, ctx, state);
            };
            if posts.is_empty() {
                return "<p>No posts found.</p>".to_string();
            }
            let mut out = posts
                .iter()
                .map(|post| {
                    let mut post_ctx = ctx.clone();
                    post_ctx.post = Some(post.clone());
                    format!(
                        "<article class=\"post-card\">{}</article>",
                        render_blocks(&template.children, &post_ctx, state)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            // Any other children of the query block (e.g.
            // query-pagination) render once, after the post list.
            // Before this, they were silently dropped.
            let rest: Vec<TemplateBlock> = block
                .children
                .iter()
                .filter(|c| c.name != "post-template")
                .cloned()
                .collect();
            if !rest.is_empty() {
                out.push('\n');
                out.push_str(&render_blocks(&rest, ctx, state));
            }
            out
        }
        "post-template" => render_blocks(&block.children, ctx, state),
        "post-title" => {
            let Some(post) = &ctx.post else {
                return String::new();
            };
            let level = attr_level(1);
            // Search results (Azuranook round 2): on the search
            // page the query terms are wrapped in <mark> — matched
            // on the raw text before escaping, so a match can never
            // land inside an HTML entity (see
            // `search_page::highlight_terms`). Every other page
            // kind escapes plainly, as before.
            let title = if post.title.is_empty() {
                "(untitled)".to_string()
            } else {
                post.title.clone()
            };
            let text = match &ctx.query {
                Some(q) if ctx.kind == TemplateKind::Search => {
                    crate::pages::search_page::highlight_terms(&title, q)
                }
                _ => escape_html(&title),
            };
            let inner = if attrs.get("isLink").and_then(|v| v.as_bool()) == Some(true) {
                format!("<a href=\"{}\">{text}</a>", escape_html(&post.url))
            } else {
                text
            };
            format!("<h{level} class=\"wp-block-post-title\">{inner}</h{level}>")
        }
        "post-content" => {
            let Some(post) = &ctx.post else {
                return String::new();
            };
            let html = post.content_html.clone();
            if html.is_empty() {
                return String::new();
            }
            // The body wrapper is the hook themes style for measure
            // and line-height; without it every theme's body rules
            // target a class the renderer never emitted. The first
            // paragraph also carries `az-first-para` for the
            // Azuranook drop cap. When this render already emitted
            // the featured image for this post, the same photo is
            // stripped from the body first, so it renders once —
            // never twice. A template with no featured-image block
            // (every other theme's single) keeps its body image.
            let html = match &state.featured_image_rendered {
                Some((url, src)) if *url == post.url => {
                    strip_first_matching_image(&html, src)
                }
                _ => html,
            };
            format!(
                "<div class=\"wl-post-body\">{}</div>",
                add_first_para_class(&html)
            )
        }
        // Editorial furniture for the post page. Each renders nothing
        // when the post has nothing to show for it, so a theme can
        // list them all and a bare post still renders cleanly.
        "post-meta" => match &ctx.post {
            Some(post) => {
                // `{"relative":true}` adds "(2 years ago)" after the
                // date; `{"fields":"author,date,updated,comments"}`
                // keeps only those parts of the byline;
                // `{"format":"long"}` renders the Azuranook single's
                // centred "Admin + weekday date | short date" byline.
                let fields: Vec<&str> = attr_str("fields")
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();
                post_meta_html(
                    post,
                    attrs.get("relative").and_then(|v| v.as_bool()) == Some(true),
                    &fields,
                    attr_str("format"),
                )
            }
            None => String::new(),
        },
        "post-author" => match &ctx.post {
            Some(post) => post_author_html(post),
            None => String::new(),
        },
        "post-share" => match &ctx.post {
            Some(post) => {
                // `{"networks":"facebook,x,whatsapp"}` keeps only
                // those share targets, in that order (the Azuranook
                // single drops Telegram); `{"compact":true}` drops
                // the "Share this post" heading for the top share
                // row and renders icon-only circles;
                // `{"heading":"SHARE"}` renders that word before the
                // icon-only buttons. `{"copy":true}` adds the
                // template's copy-link button + #popup (second
                // share row only, mobile-only like the original).
                // No attrs means all four networks, headed, with
                // text labels.
                let networks: Vec<&str> = attr_str("networks")
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();
                let compact =
                    attrs.get("compact").and_then(|v| v.as_bool()) == Some(true);
                let copy = attrs.get("copy").and_then(|v| v.as_bool()) == Some(true);
                post_share_html(
                    post,
                    &ctx.site_url,
                    &networks,
                    compact,
                    attr_str("heading"),
                    copy,
                )
            }
            None => String::new(),
        },
        "post-related" => match &ctx.post {
            Some(post) => post_related_html(post, attr_str("heading")),
            None => String::new(),
        },
        "post-navigation" => match &ctx.post {
            Some(post) => post_navigation_html(
                post,
                attr_str("olderLabel"),
                attr_str("newerLabel"),
            ),
            None => String::new(),
        },
        // The pre-rendered comments section, re-shaped to the live
        // blog's form (textarea first, "Post a new comment",
        // "Submit Comment") — see `restyle_comments_html`. A page
        // with no comments HTML renders nothing here; `finish_page`
        // appends the section after the template instead.
        "post-comments" => ctx
            .comments_html
            .as_deref()
            .map(restyle_comments_html)
            .unwrap_or_default(),
        // The resolved layout's sidebar, when it declares one. The
        // content is the fallback shell's sidebar sections (menu,
        // recent posts, categories); `None` renders nothing.
        // `{"side":"left"}` marks the left region for themes whose
        // layout puts the sidebar on the left.
        "sidebar" => match &ctx.sidebar_html {
            Some(html) if !html.is_empty() => {
                let (region, class) = if attr_str("side") == "left" {
                    ("sidebar-left", "wl-sidebar wl-sidebar--left")
                } else {
                    ("sidebar-right", "wl-sidebar")
                };
                format!("<aside class=\"{class}\" data-wl-region=\"{region}\">{html}</aside>")
            }
            _ => String::new(),
        },
        "post-excerpt" => match &ctx.post {
            Some(post) if !post.excerpt.trim().is_empty() => {
                // Never a full body: a short snippet at most
                // (25 words / 160 chars, ellipsis when cut). On the
                // search page the query terms are wrapped in <mark>
                // (see the `post-title` arm above).
                let snippet = short_excerpt(&post.excerpt);
                let text = match &ctx.query {
                    Some(q) if ctx.kind == TemplateKind::Search => {
                        crate::pages::search_page::highlight_terms(&snippet, q)
                    }
                    _ => escape_html(&snippet),
                };
                format!("<p class=\"wp-block-post-excerpt\">{text}</p>")
            }
            _ => String::new(),
        },
        "post-date" => match &ctx.post {
            Some(post) => {
                // Human date ("August 13, 2024"), never ISO — plus
                // the "Last Updated" line when the post was modified
                // on a different day than it was published, as the
                // live blog shows under each home card.
                // `{"relative":true}` also appends the relative age
                // ("August 13, 2024 (2 years ago)"), as `post-meta`
                // does; without it the plain human date renders.
                let mut text = format_date(&post.date);
                if attrs.get("relative").and_then(|v| v.as_bool()) == Some(true) {
                    let rel = format_relative_date(&post.date);
                    if !rel.is_empty() {
                        text = format!("{text} ({rel})");
                    }
                }
                let date = format!(
                    "<time class=\"wp-block-post-date\" datetime=\"{}\">{}</time>",
                    escape_html(&post.date),
                    escape_html(&text)
                );
                format!("{date}{}", updated_line(post))
            }
            None => String::new(),
        },
        "post-terms" => {
            let Some(post) = &ctx.post else {
                return String::new();
            };
            let taxonomy = if attr_str("term").is_empty() { "category" } else { attr_str("term") };
            let separator = if attrs.get("separator").is_some() {
                attr_str("separator")
            } else {
                ", "
            };
            let limit: Option<usize> = match attrs.get("limit") {
                Some(Value::Number(n)) => n.as_u64().map(|v| v as usize),
                Some(Value::String(s)) => s.trim().parse().ok(),
                _ => None,
            };
            let terms: Vec<&TemplateTerm> =
                post.terms.iter().filter(|t| t.taxonomy == taxonomy).collect();
            let terms: Vec<&TemplateTerm> = match limit {
                Some(n) => terms.into_iter().take(n).collect(),
                None => terms,
            };
            if terms.is_empty() {
                return String::new();
            }
            let joined = terms
                .iter()
                .map(|t| format!("<a href=\"{}\">{}</a>", escape_html(&t.url), escape_html(&t.name)))
                .collect::<Vec<_>>()
                .join(&escape_html(separator));
            // `className` lets a theme ask for chips
            // (`{"className":"wl-term-chips"}`) without a second
            // block; absent, the plain term list renders as before.
            let class = {
                let extra = attr_str("className");
                if extra.is_empty() {
                    "wp-block-post-terms".to_string()
                } else {
                    format!("wp-block-post-terms {extra}")
                }
            };
            format!("<div class=\"{class}\">{joined}</div>")
        }
        "post-featured-image" => match &ctx.post {
            Some(post) => match post_image(post) {
                Some((url, alt)) => {
                    // Record the emitted figure so `post-content`
                    // can strip this same photo from the body.
                    state.featured_image_rendered =
                        Some((post.url.clone(), url.clone()));
                    format!(
                        "<figure class=\"wp-block-post-featured-image\"><img src=\"{}\" alt=\"{}\" loading=\"lazy\"></figure>",
                        escape_html(&url),
                        escape_html(&alt),
                    )
                }
                None => {
                    state.warnings.push(
                        "post-featured-image renders nothing: the post has no image (no featured image assigned, none in its content)."
                            .to_string(),
                    );
                    String::new()
                }
            },
            None => String::new(),
        },
        // The home page's hero slider: the site's own latest posts
        // with an image (assigned featured image, else the first
        // image in the post's content — a slide always carries an
        // `<img>`, never an empty dark box), five slides at most,
        // then a "More Updates" strip of up to five further
        // headlines — posts after the slider ones, distinct, never
        // repeating a slide. WORDLESS-native — no third-party
        // script, no carousel library: the track scroll-snaps and
        // the theme styles it. The source XML's "Slider" gadget is
        // an empty ad comment, so this is derived from the live
        // blog's behaviour, not the file (see 11 §3). Fewer than
        // two posts still render the hero with what exists; no
        // posts, or no post with any image, renders nothing — never
        // an empty track.
        "hero-slider" => {
            let posts = ctx.posts.clone().unwrap_or_default();
            let mut slides: Vec<(&TemplatePostData, String, String)> = Vec::new();
            let mut slide_urls: HashSet<&str> = HashSet::new();
            for post in &posts {
                if slides.len() >= 5 {
                    break;
                }
                if post.url.is_empty() || slide_urls.contains(post.url.as_str()) {
                    continue;
                }
                // A post with no image at all is not a slide — but
                // it stays eligible for the More Updates headlines
                // below, which need no image.
                if let Some((src, alt)) = post_image(post) {
                    slide_urls.insert(post.url.as_str());
                    slides.push((post, src, alt));
                }
            }
            if slides.is_empty() {
                return String::new();
            }
            let slides_html = slides
                .iter()
                .map(|(post, src, alt)| {
                    let cat = post
                        .terms
                        .iter()
                        .find(|t| t.taxonomy == "category")
                        .map(|t| {
                            format!(
                                "<span class=\"az-hero-cat\">{}</span>",
                                escape_html(&t.name)
                            )
                        })
                        .unwrap_or_default();
                    format!(
                        "<figure class=\"az-hero-slide\"><img src=\"{}\" alt=\"{}\" loading=\"lazy\"><figcaption>{cat}<h2><a href=\"{}\">{}</a></h2></figcaption></figure>",
                        escape_html(src),
                        escape_html(alt),
                        escape_html(&post.url),
                        escape_html(if post.title.is_empty() {
                            "(untitled)"
                        } else {
                            &post.title
                        }),
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            let dots = (1..=slides.len())
                .map(|n| {
                    format!(
                        "<button type=\"button\" aria-label=\"Go to slide {n}\"></button>"
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            let more: Vec<&TemplatePostData> = posts
                .iter()
                .filter(|p| !p.url.is_empty() && !slide_urls.contains(p.url.as_str()))
                .take(5)
                .collect();
            let more_html = if more.is_empty() {
                String::new()
            } else {
                let items = more
                    .iter()
                    .map(|p| {
                        format!(
                            "<li><a href=\"{}\">{}</a></li>",
                            escape_html(&p.url),
                            escape_html(if p.title.is_empty() {
                                "(untitled)"
                            } else {
                                &p.title
                            }),
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("");
                format!(
                    "<div class=\"az-more-updates\"><span class=\"az-more-label\">More Updates</span><ul>{items}</ul></div>"
                )
            };
            format!(
                "<section class=\"az-hero\"><div class=\"az-hero-badge\">LATEST UPDATES</div><div class=\"az-hero-track\">{slides_html}</div><div class=\"az-hero-dots\">{dots}</div><button type=\"button\" class=\"az-hero-prev\" aria-label=\"Previous slide\"><svg viewBox=\"0 0 24 24\" width=\"20\" height=\"20\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M15 18l-6-6 6-6\"/></svg></button><button type=\"button\" class=\"az-hero-next\" aria-label=\"Next slide\"><svg viewBox=\"0 0 24 24\" width=\"20\" height=\"20\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M9 6l6 6-6 6\"/></svg></button></section>{more_html}"
            )
        }
        // Trending Stories row (Azuranook round 2, workstream 5):
        // the five newest posts as circular tiles + a CSS `:target`
        // viewer. The block renderer is sync with no DB handle, so
        // it takes the sync path from `ctx.posts` (newest-first, as
        // `render_home` fills them) — the same five the DB path
        // selects. No posts renders nothing (no heading, no row).
        "stories" => {
            let posts = ctx.posts.clone().unwrap_or_default();
            crate::stories::render_stories_for_posts(&posts)
        }
        // Dark-mode toggle (Azuranook round 2, workstream 1): the
        // header's moon/sun checkbox, rendered here — not as
        // literal HTML in the part — so the server can render
        // `checked` from the persisted `wl-theme` choice
        // (`ctx.dark_mode`). Without it, a stored dark choice
        // (`body.Night`) would leave the box unchecked and the
        // first click would do nothing visible: the box would
        // check, `:has(:checked)` would apply dark over dark,
        // and the toggle would look dead. The icons, labels and
        // classes are byte-identical to the part's original
        // markup; only `checked` varies.
        "dark-mode-toggle" => {
            let checked = if ctx.dark_mode == Some(true) {
                " checked"
            } else {
                ""
            };
            format!(
                "<div class=\"modedark\"><input class=\"check\" id=\"modedark\" type=\"checkbox\"{checked} aria-label=\"Dark mode\"/><label class=\"iconmode\" for=\"modedark\" title=\"Dark mode\"><span class=\"az-sr-only\">Dark mode</span><span class=\"openmode\" aria-hidden=\"true\"><svg viewBox=\"0 0 24 24\"><path d=\"M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z\" fill=\"currentColor\"/></svg></span><span class=\"closemode\" aria-hidden=\"true\"><svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\"><circle cx=\"12\" cy=\"12\" r=\"4\" fill=\"currentColor\" stroke=\"none\"/><path d=\"M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41\"/></svg></span></label></div>"
            )
        }
        "query-title" => {
            let ty = attr_str("type");
            let text = if ty == "search" {
                match &ctx.query {
                    Some(q) => format!("Search results for “{q}”"),
                    None => ctx.title.clone(),
                }
            } else if ty == "archive" {
                ctx.archive_title.clone().unwrap_or_else(|| ctx.title.clone())
            } else {
                ctx.title.clone()
            };
            format!("<h1 class=\"wp-block-query-title\">{}</h1>", escape_html(&text))
        }
        "query-pagination" => pagination_html(ctx),
        "search" => format!(
            "<form role=\"search\" method=\"get\" action=\"/search\" class=\"wp-block-search\"><label>Search <input type=\"search\" name=\"q\" value=\"{}\"></label> <button type=\"submit\">Search</button></form>",
            escape_html(ctx.query.as_deref().unwrap_or(""))
        ),
        "pattern" => {
            let slug = attr_str("slug");
            if slug.is_empty() {
                state.warnings.push("Pattern block without a slug renders nothing.".to_string());
                return String::new();
            }
            if state.depth >= 5 {
                state
                    .warnings
                    .push(format!("Pattern \"{slug}\" skipped: nesting too deep."));
                return String::new();
            }
            if state.active_patterns.contains(slug) {
                state
                    .warnings
                    .push(format!("Pattern \"{slug}\" skipped: it references itself (cycle)."));
                return String::new();
            }
            let Some(found) = find_pattern_file(state.files, slug) else {
                state.warnings.push(format!(
                    "Pattern \"{slug}\" not found in the theme (patterns/{}.php).",
                    slug.split('/').next_back().unwrap_or("")
                ));
                return String::new();
            };
            let Some(html) = extract_pattern_html(&found) else {
                state.warnings.push(format!("Pattern \"{slug}\" is empty."));
                return String::new();
            };
            let (evaluated, used_asset_uri) = evaluate_pattern_php(&html);
            if used_asset_uri && !state.asset_uri_warned {
                state.asset_uri_warned = true;
                state.warnings.push(
                    "Theme asset URLs (get_template_directory_uri) are not served yet — image sources built from them are empty."
                        .to_string(),
                );
            }
            let Some(evaluated) = evaluated else {
                state.warnings.push(format!(
                    "Pattern \"{slug}\" not rendered: its file contains PHP outside the allowlisted i18n/escaping calls (never executed)."
                ));
                return String::new();
            };
            state.active_patterns.insert(slug.to_string());
            state.depth += 1;
            let inner = parse_template_blocks(&evaluated);
            let out = render_blocks(&inner, ctx, state);
            state.depth -= 1;
            state.active_patterns.remove(slug);
            out
        }
        "group" | "columns" | "column" => {
            let tag = {
                let t = attr_str("tagName");
                if !t.is_empty()
                    && t.chars().next().unwrap().is_ascii_lowercase()
                    && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                {
                    t.to_string()
                } else {
                    "div".to_string()
                }
            };
            let style = inline_style_from_attrs(attrs);
            let cls = block_class(attrs, &format!("wp-block-{}", block.name));
            let literal = strip_block_comments(&block.inner_html);
            let literal = strip_leading_tag(&literal, &tag);
            let literal = strip_trailing_tag(&literal, &tag);
            let mut inner = render_blocks(&block.children, ctx, state);
            if !literal.trim().is_empty() {
                inner.push_str(&literal);
            }
            format!(
                "<{tag} class=\"{}\"{}>{inner}</{tag}>",
                escape_html(&cls),
                if style.is_empty() {
                    String::new()
                } else {
                    format!(" style=\"{}\"", escape_html(&style))
                }
            )
        }
        _ => {
            if !block.children.is_empty() {
                let inner = render_blocks(&block.children, ctx, state);
                return render_block(&Block::new(&block.name, block.attrs.clone(), &inner, false));
            }
            let (blocks, _) = parse_blocks(&block.inner_html);
            if !blocks.is_empty() && block.inner_html.contains("<!--") {
                return blocks.iter().map(render_block).collect::<Vec<_>>().join("\n");
            }
            render_block(&to_content_block(block))
        }
    }
}

/// Remove `<!-- wp:... -->` / `<!-- /wp:... -->` comments only
/// (v1's group literal strips `/<!--\s*\/?wp:[^>]*-->/g` — other
/// HTML comments are kept).
fn strip_block_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("<!--") {
        let after = &rest[start + 4..];
        let trimmed = after.trim_start();
        let is_wp = trimmed.starts_with("wp:") || trimmed.starts_with("/wp:");
        match after.find("-->") {
            Some(end) if is_wp => {
                out.push_str(&rest[..start]);
                rest = &after[end + 3..];
            }
            Some(_) => {
                out.push_str(&rest[..start + 4]);
                rest = after;
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

fn strip_leading_tag(s: &str, tag: &str) -> String {
    let trimmed = s.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    let open = format!("<{tag}");
    if lower.starts_with(&open) {
        let after = &trimmed[open.len()..];
        let next = after.chars().next();
        if matches!(
            next,
            Some(' ') | Some('\t') | Some('\n') | Some('\r') | Some('>') | Some('/')
        ) {
            if let Some(gt) = after.find('>') {
                return after[gt + 1..].to_string();
            }
        }
    }
    s.to_string()
}

fn strip_trailing_tag(s: &str, tag: &str) -> String {
    let trimmed_end = s.trim_end();
    let close = format!("</{tag}>");
    if trimmed_end.to_ascii_lowercase().ends_with(&close) {
        let cut = trimmed_end.len() - close.len();
        return trimmed_end[..cut].to_string();
    }
    s.to_string()
}

/// Render a full template file into page body HTML.
/// `files` maps relative paths (`templates/*.html`, `parts/*.html`)
/// to content. Port of v1 `renderTemplateFile`.
pub fn render_template_file(
    name: &str,
    files: &BTreeMap<String, String>,
    ctx: &TemplateContext,
) -> RenderedTemplate {
    let Some(source) = files.get(&format!("templates/{name}")) else {
        return RenderedTemplate {
            html: String::new(),
            warnings: vec![format!("Template \"{name}\" not found in the theme.")],
        };
    };
    let mut state = RenderState {
        files,
        depth: 0,
        warnings: Vec::new(),
        active_patterns: HashSet::new(),
        asset_uri_warned: false,
        featured_image_rendered: None,
    };
    let blocks = parse_template_blocks(source);
    let html = render_blocks(&blocks, ctx, &mut state);
    // Site-name placeholders (see the module docs): theme files
    // write `{{site_name}}` / `{{site_year}}` where they would
    // otherwise hard-code a name, and the configured name wins.
    // Expanded after rendering so parts and patterns are covered
    // too; the name is escaped, so markup in a name stays text.
    let html = expand_site_placeholders(&html, ctx);
    RenderedTemplate {
        html,
        warnings: state.warnings,
    }
}

/// Expand `{{site_name}}` / `{{site_year}}` in rendered theme HTML
/// to the configured site name / current year. The replacement is
/// a plain (non-recursive) substitution on the rendered output, so
/// a site name that itself contains braces is never re-expanded.
pub fn expand_site_placeholders(html: &str, ctx: &TemplateContext) -> String {
    html.replace("{{site_name}}", &escape_html(&ctx.site_name))
        .replace("{{site_year}}", &crate::pages::current_year().to_string())
}

/// Wrap rendered template body in a full HTML document.
/// Port of v1 `themedDocument`.
///
/// `theme_dark` is the persisted reader theme choice (Azuranook
/// round 2, dark mode): `Some(true)` renders `class="Night"` on
/// `<body>` and `class="wl-theme-set"` on `<html>`; `Some(false)`
/// renders `wl-theme-set` only (the OS-preference rule in
/// `dark.css` stands down once a real choice is stored);
/// `None` renders neither class and the OS preference applies.
/// The classes are in the first HTML, so there is zero flash of
/// the wrong theme and no JavaScript is involved.
pub fn themed_document(
    title: &str,
    site_name: &str,
    description: &str,
    stylesheet_href: &str,
    body: &str,
    extra_body: Option<&str>,
    head_extra: Option<&str>,
    theme_dark: Option<bool>,
) -> String {
    let html_class = if theme_dark.is_some() {
        " class=\"wl-theme-set\""
    } else {
        ""
    };
    let body_class = if theme_dark == Some(true) {
        " class=\"Night\""
    } else {
        ""
    };
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"{html_class}>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{} — {}</title>\n<meta name=\"description\" content=\"{}\">\n{}\n<link rel=\"stylesheet\" href=\"{}\">\n</head>\n<body{body_class}>\n{}\n{}\n</body>\n</html>",
        escape_html(title),
        escape_html(site_name),
        escape_html(description),
        head_extra.unwrap_or(""),
        escape_html(stylesheet_href),
        body,
        extra_body.unwrap_or("")
    )
}

// ---------------------------------------------------------------- patterns
//
// Pattern resolution + the allowlisted inline-PHP evaluator live in
// `wordless-themes` (`patterns.rs`) — this crate uses its public
// functions and does not re-implement theme logic. The wrappers
// below only adapt shapes: the theme crate works over
// `Vec<(path, content)>` files and returns `Result`s, while the
// template renderer works over a `BTreeMap` and reports pattern
// problems as warnings (never a failed page).
//
// One deliberate adaptation: v1 `findPatternFile` throws for a slug
// with no usable name; here that becomes "not found" (warning).
// The observable page outcome is the same — v1's `finishPage`
// catches a theme error and falls back to the M2 layout, and a
// missing pattern renders nothing with a warning either way.

/// `twentytwentyfive/template-query-loop` → `template-query-loop.php`.
/// Returns `None` when the slug has no usable name.
pub fn pattern_file_name(slug: &str) -> Option<String> {
    wordless_themes::patterns::pattern_file_name(slug).ok()
}

/// Extract the block HTML from a pattern file's source: strip the
/// leading PHP header block and return the rest, which may still
/// contain inline PHP snippets (evaluated by
/// [`evaluate_pattern_php`]). Returns `None` when the remaining
/// content is empty.
pub fn extract_pattern_html(source: &str) -> Option<String> {
    wordless_themes::patterns::extract_pattern_html(source)
}

/// Find a pattern file in a theme's files map. Tries
/// `patterns/<name>.php` then `patterns/<name>.html`. Returns the
/// file's source.
pub fn find_pattern_file(files: &BTreeMap<String, String>, slug: &str) -> Option<String> {
    let flat: Vec<(String, String)> = files.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    match wordless_themes::patterns::find_pattern_file(&flat, slug) {
        Ok(Some((_path, source))) => Some(source),
        _ => None,
    }
}

/// Minimal `wp_kses_post`: keep allowlisted tags with allowlisted
/// attributes, drop everything else.
pub fn kses_post(html: &str) -> String {
    wordless_themes::patterns::kses_post(html)
}

/// Evaluate the inline PHP segments in pattern HTML and splice the
/// results in. Returns `(Some(rendered), asset_uri_used)` on success,
/// or `(None, asset_uri_used)` when any segment uses a construct
/// outside the allowlist — the caller refuses the whole pattern
/// (never a partial render, never an execution).
pub fn evaluate_pattern_php(html: &str) -> (Option<String>, bool) {
    let mut asset_uri_used = false;
    let out = wordless_themes::patterns::evaluate_pattern_php(html, &mut || {
        asset_uri_used = true;
    });
    (out, asset_uri_used)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ctx_home() -> TemplateContext {
        let mut ctx = TemplateContext::new(
            "Wordless",
            "A site",
            vec![TemplateLink::leaf("Home", "/")],
            TemplateKind::Home,
        );
        ctx.title = "Home".to_string();
        ctx.posts = Some(vec![TemplatePostData {
            title: "Hello".to_string(),
            date: "2026-11-19T00:00:00.000Z".to_string(),
            excerpt: "Intro.".to_string(),
            content_html: "<p>Body</p>".to_string(),
            url: "/hello".to_string(),
            comment_count: 0,
            terms: vec![],
            ..Default::default()
        }]);
        ctx.page = 1;
        ctx.total_pages = 1;
        ctx.base_url = "/".to_string();
        ctx
    }

    #[test]
    fn hierarchy_resolution_matches_v1() {
        let avail: HashSet<String> = ["index.html".to_string(), "single.html".to_string()]
            .into_iter()
            .collect();
        assert_eq!(
            resolve_template_name(TemplateKind::Home, &avail),
            Some("index.html".to_string())
        );
        assert_eq!(
            resolve_template_name(TemplateKind::Single, &avail),
            Some("single.html".to_string())
        );
        assert_eq!(
            resolve_template_name(TemplateKind::Page, &avail),
            Some("index.html".to_string())
        );
        assert_eq!(
            resolve_template_name(TemplateKind::Search, &avail),
            Some("index.html".to_string())
        );
        assert_eq!(
            resolve_template_name(TemplateKind::NotFound, &avail),
            Some("index.html".to_string())
        );
        let empty: HashSet<String> = HashSet::new();
        assert_eq!(resolve_template_name(TemplateKind::Home, &empty), None);
        let home: HashSet<String> = ["home.html".to_string()].into_iter().collect();
        assert_eq!(
            resolve_template_name(TemplateKind::Home, &home),
            Some("home.html".to_string())
        );
        // P4: a product page uses the theme's product template when
        // present, the page template when not, the index as the last
        // resort inside the theme.
        let with_product: HashSet<String> = ["product.html".to_string(), "page.html".to_string()]
            .into_iter()
            .collect();
        assert_eq!(
            resolve_template_name(TemplateKind::Product, &with_product),
            Some("product.html".to_string())
        );
        let no_product: HashSet<String> = ["page.html".to_string(), "index.html".to_string()]
            .into_iter()
            .collect();
        assert_eq!(
            resolve_template_name(TemplateKind::Product, &no_product),
            Some("page.html".to_string())
        );
        assert_eq!(
            resolve_template_name(TemplateKind::Product, &empty),
            None
        );
    }

    #[test]
    fn renders_default_theme_home_template() {
        // v1 default theme templates/home.html (templates.ts + default-theme.ts).
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "parts/header.html".to_string(),
            "<!-- wp:group {\"tagName\":\"header\",\"className\":\"site-header\"} -->\n<header class=\"wp-block-group site-header\">\n<!-- wp:site-title /-->\n<!-- wp:site-tagline /-->\n<!-- wp:navigation /-->\n</header>\n<!-- /wp:group -->".to_string(),
        );
        files.insert(
            "parts/footer.html".to_string(),
            "<!-- wp:group {\"tagName\":\"footer\",\"className\":\"site-footer\"} -->\n<footer class=\"wp-block-group site-footer\">\n<!-- wp:paragraph --><p>Powered by <a href=\"/admin\">Wordless</a></p><!-- /wp:paragraph -->\n</footer>\n<!-- /wp:group -->".to_string(),
        );
        files.insert(
            "templates/home.html".to_string(),
            "<!-- wp:template-part {\"slug\":\"header\"} /-->\n\n<!-- wp:group {\"tagName\":\"main\"} -->\n<main class=\"wp-block-group\">\n<!-- wp:query -->\n<!-- wp:post-template -->\n<!-- wp:post-title {\"level\":2,\"isLink\":true} /-->\n<!-- wp:post-date /-->\n<!-- wp:post-excerpt /-->\n<!-- /wp:post-template -->\n<!-- wp:query-pagination /-->\n<!-- /wp:query -->\n</main>\n<!-- /wp:group -->\n\n<!-- wp:template-part {\"slug\":\"footer\"} /-->".to_string(),
        );
        let rendered = render_template_file("home.html", &files, &ctx_home());
        assert!(rendered.warnings.is_empty(), "{:?}", rendered.warnings);
        assert!(
            rendered
                .html
                .contains("<h1 class=\"wp-block-site-title\"><a href=\"/\">Wordless</a></h1>"),
            "{}",
            rendered.html
        );
        assert!(
            rendered
                .html
                .contains("<h2 class=\"wp-block-post-title\"><a href=\"/hello\">Hello</a></h2>"),
            "{}",
            rendered.html
        );
        assert!(rendered.html.contains("<time class=\"wp-block-post-date\" datetime=\"2026-11-19T00:00:00.000Z\">November 19, 2026</time>"), "{}", rendered.html);
        assert!(
            rendered
                .html
                .contains("<p class=\"wp-block-post-excerpt\">Intro.</p>"),
            "{}",
            rendered.html
        );
        assert!(rendered.html.contains("Powered by"), "{}", rendered.html);
    }

    #[test]
    fn site_name_placeholders_expand_from_the_context_and_escape() {
        // Round 3 workstream 1: `{{site_name}}` / `{{site_year}}`
        // in a template (or part) expand to the configured name /
        // current year, escaped — a name holding markup stays text,
        // and a template with no token renders exactly as before.
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "parts/footer.html".to_string(),
            "<div class=\"copy-right\">Copyright &copy;{{site_year}} {{site_name}}</div>"
                .to_string(),
        );
        files.insert(
            "templates/index.html".to_string(),
            "<!-- wp:template-part {\"slug\":\"footer\"} /--><p>Search {{site_name}}</p>"
                .to_string(),
        );
        let mut ctx = ctx_home();
        ctx.site_name = "Test <Blog> & Friends".to_string();
        let rendered = render_template_file("index.html", &files, &ctx);
        assert!(
            rendered.html.contains(&format!(
                "Copyright &copy;{} Test &lt;Blog&gt; &amp; Friends",
                crate::pages::current_year()
            )),
            "{}",
            rendered.html
        );
        assert!(
            rendered
                .html
                .contains("<p>Search Test &lt;Blog&gt; &amp; Friends</p>"),
            "{}",
            rendered.html
        );
        assert!(
            !rendered.html.contains("{{site_name}}"),
            "{}",
            rendered.html
        );
        assert!(
            !rendered.html.contains("{{site_year}}"),
            "{}",
            rendered.html
        );
        assert!(!rendered.html.contains("<Blog>"), "{}", rendered.html);
    }

    #[test]
    fn renders_azuranook_home_and_single_templates() {
        // The Azuranook replica theme's own files, rendered end to
        // end: the home stream shows the label chip, title, human
        // date, Last Updated line and featured image in the
        // template's order — and no excerpt anywhere (the live blog
        // shows label + title + date only) — and the single post
        // shows label, title, byline (author + human date + relative
        // age), top share row + Comment pill, featured image, body,
        // category labels, share, Next Article, See also, a second
        // SHARE row, Related Updates and comments — the Blogger
        // `post` includable's structure as the live blog shows it,
        // rendered by the WORDLESS blocks. No author box: the live
        // blog has none here.
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        for (path, content) in wordless_themes::AZURANOOK_THEME_FILES {
            files.insert(path.to_string(), content.to_string());
        }
        let mut ctx = ctx_home();
        ctx.posts = Some(vec![TemplatePostData {
            title: "Olawande Ft Scarlex Swiss X BlaqPelz - Eksu Anthem".to_string(),
            date: "2024-08-13T05:35:00-07:00".to_string(),
            modified: "2024-08-19T08:27:33Z".to_string(),
            excerpt: "Olawande decides to stoke up the new month.".to_string(),
            content_html: "<p>Olawande decides to stoke up the new month.</p>".to_string(),
            url: "/2024/08/music-olawande-ft-scarlex-swiss-x.html".to_string(),
            comment_count: 3,
            terms: vec![
                TemplateTerm { name: "Entertainment".to_string(), url: "/search/label/Entertainment".to_string(), taxonomy: "category".to_string() },
                TemplateTerm { name: "Music".to_string(), url: "/search/label/Music".to_string(), taxonomy: "post_tag".to_string() },
            ],
            author: "Azura Nook".to_string(),
            featured_image_url: Some("/media/eksu-anthem.jpg".to_string()),
            featured_image_alt: "Eksu Anthem artwork".to_string(),
            ..Default::default()
        }]);
        ctx.page = 1;
        ctx.total_pages = 3;
        let home = render_template_file("home.html", &files, &ctx);
        // The fixture post has a featured image, so nothing in the
        // replica's home template warns.
        assert!(home.warnings.is_empty(), "{:?}", home.warnings);
        // No "Latest Updates" headline above the hero (the badge on
        // the hero photo replaces it); the one "Latest Update"
        // heading left is the feed heading below the hero.
        assert!(!home.html.contains("Latest <span>Updates</span>"), "{}", home.html);
        assert!(home.html.contains("Latest Update"), "{}", home.html);
        assert!(
            home.html.contains("<div class=\"wp-block-post-terms wl-term-chips\"><a href=\"/search/label/Entertainment\">Entertainment</a></div>"),
            "{}",
            home.html
        );
        assert!(
            home.html.contains("<h2 class=\"wp-block-post-title\"><a href=\"/2024/08/music-olawande-ft-scarlex-swiss-x.html\">Olawande Ft Scarlex Swiss X BlaqPelz - Eksu Anthem</a></h2>"),
            "{}",
            home.html
        );
        assert!(home.html.contains("2024-08-13"), "{}", home.html);
        assert!(home.html.contains("August 13, 2024"), "{}", home.html);
        assert!(
            home.html.contains("<span class=\"wl-post-updated\">Last Updated August 19, 2024</span>"),
            "{}",
            home.html
        );
        // No excerpt on the home stream: the live blog shows label +
        // title + date only.
        assert!(
            !home.html.contains("<p class=\"wp-block-post-excerpt\">"),
            "{}",
            home.html
        );
        assert!(home.html.contains("See More"), "{}", home.html);
        assert!(home.html.contains("class=\"pagination\""), "{}", home.html);
        assert!(home.html.contains("framebar"), "{}", home.html);
        assert!(home.html.contains("navbar-first"), "{}", home.html);
        // The hero slider (11 §2): the post's own featured image,
        // category and title as one slide — the new `az-hero`
        // contract (badge, track, dots, prev/next chevrons) with a
        // "More Updates" strip only when further posts exist (one
        // post here, so no strip, and never an empty track).
        assert!(home.html.contains("class=\"az-hero\""), "{}", home.html);
        assert!(
            home.html.contains("<div class=\"az-hero-badge\">LATEST UPDATES</div>"),
            "{}",
            home.html
        );
        assert!(home.html.contains("class=\"az-hero-slide\""), "{}", home.html);
        assert!(
            home.html.contains("<span class=\"az-hero-cat\">Entertainment</span>"),
            "{}",
            home.html
        );
        assert!(
            home.html.contains("<h2><a href=\"/2024/08/music-olawande-ft-scarlex-swiss-x.html\">Olawande Ft Scarlex Swiss X BlaqPelz - Eksu Anthem</a></h2>"),
            "{}",
            home.html
        );
        assert!(
            home.html.contains("<button type=\"button\" aria-label=\"Go to slide 1\"></button>"),
            "{}",
            home.html
        );
        assert!(
            home.html.contains("class=\"az-hero-prev\" aria-label=\"Previous slide\""),
            "{}",
            home.html
        );
        assert!(
            home.html.contains("class=\"az-hero-next\" aria-label=\"Next slide\""),
            "{}",
            home.html
        );
        assert!(!home.html.contains("az-more-updates"), "{}", home.html);
        assert!(
            home.html.contains("<img src=\"/media/eksu-anthem.jpg\" alt=\"Eksu Anthem artwork\""),
            "{}",
            home.html
        );

        // Single post: the same post as the page's own post, with a
        // newer and an older neighbour, a related post and comments.
        let mut post = ctx.posts.as_ref().unwrap()[0].clone();
        post.prev = Some(Box::new(TemplatePostData::neighbour(
            "Older story",
            "/older",
        )));
        post.next = Some(Box::new(TemplatePostData::neighbour(
            "Newer story",
            "/newer",
        )));
        post.related = vec![TemplatePostData::neighbour("Related story", "/related")];
        let mut single_ctx = ctx.clone();
        single_ctx.kind = TemplateKind::Single;
        single_ctx.post = Some(post);
        single_ctx.posts = None;
        single_ctx.comments_html = Some("<section class=\"comments\"><h4>Comments</h4></section>".to_string());
        single_ctx.site_url = "https://example.com".to_string();
        let single = render_template_file("single.html", &files, &single_ctx);
        assert!(single.warnings.is_empty(), "{:?}", single.warnings);
        assert!(
            single.html.contains("<h1 class=\"wp-block-post-title\">Olawande Ft Scarlex Swiss X BlaqPelz - Eksu Anthem</h1>"),
            "{}",
            single.html
        );
        assert!(single.html.contains("2024-08-13"), "{}", single.html);
        assert!(single.html.contains("August 13, 2024"), "{}", single.html);
        // Long-format byline: orange Admin (person + verified-check
        // icons) + weekday date | short date. The long format renders
        // author + date only: no relative age, no "By …" prefix and
        // no Last Updated line in the byline itself (the home cards
        // still carry Last Updated via post-date).
        assert!(
            single.html.contains("Tuesday, August 13, 2024 | August 13, 2024"),
            "{}",
            single.html
        );
        assert!(
            single.html.contains("class=\"wp-block-post-meta az-byline\""),
            "{}",
            single.html
        );
        assert!(single.html.contains("az-byline-admin"), "{}", single.html);
        assert!(!single.html.contains("(2 years ago)"), "{}", single.html);
        // Byline is the live "Admin + date" line; there is no author
        // box (the live blog has none here).
        assert!(!single.html.contains("Written by"), "{}", single.html);
        assert!(single.html.contains("<div class=\"wl-post-body\"><p class=\"az-first-para\">Olawande decides to stoke up the new month.</p></div>"), "{}", single.html);
        // Featured image, top share row (Facebook/X/WhatsApp only)
        // with the Comment pill, live navigation wording, See also.
        assert!(
            single.html.contains("<figure class=\"wp-block-post-featured-image\"><img src=\"/media/eksu-anthem.jpg\" alt=\"Eksu Anthem artwork\" loading=\"lazy\">"),
            "{}",
            single.html
        );
        assert!(single.html.contains("class=\"az-comment-pill\""), "{}", single.html);
        // Both share rows say SHARE, never "Share this post".
        assert!(!single.html.contains("Share this post"), "{}", single.html);
        assert!(single.html.contains("SHARE"), "{}", single.html);
        assert!(!single.html.contains("t.me"), "{}", single.html);
        assert!(single.html.contains("Next Article"), "{}", single.html);
        assert!(single.html.contains("Previous Article"), "{}", single.html);
        assert!(!single.html.contains("Older post"), "{}", single.html);
        assert!(!single.html.contains("Newer post"), "{}", single.html);
        assert!(single.html.contains("See also"), "{}", single.html);
        assert!(single.html.contains("Related Updates"), "{}", single.html);
        assert!(single.html.contains("Older story"), "{}", single.html);
        assert!(single.html.contains("Newer story"), "{}", single.html);
        assert!(single.html.contains("Related story"), "{}", single.html);
        assert!(single.html.contains("<section class=\"comments\">"), "{}", single.html);

        // Self-hosting audit (Dec 2026 rule): the rendered pages
        // request nothing from a third party — no external src, no
        // external url(), no <script>, no <iframe>. The share links
        // are plain <a href> links (fetched only if the reader
        // clicks them), and the stylesheet's only URLs are its
        // header comment (Theme URI, licence) — no fetched asset.
        for html in [&home.html, &single.html] {
            assert!(!html.contains("<script"), "{}", html);
            assert!(!html.contains("<iframe"), "{}", html);
            for needle in [
                "src=\"http://",
                "src=\"https://",
                "url(http://",
                "url(https://",
                "poster=\"http",
                "action=\"http",
            ] {
                assert!(!html.contains(needle), "{needle} in {html}");
            }
        }
        let css_body = wordless_themes::AZURANOOK_THEME_STYLE_CSS
            .splitn(2, "*/")
            .nth(1)
            .unwrap_or("");
        assert!(!css_body.contains("http://") && !css_body.contains("https://"));
        assert!(!css_body.contains("@import"));
        assert!(css_body.contains("url(/assets/fonts/montserrat-latin-400.woff2)"));
    }

    #[test]
    fn real_market_fallback_template_keeps_its_html_comment() {
        // Integration-pass probe: the Market fallback's only marker
        // distinguishing it from the default theme's page.html is
        // its HTML comment — the renderer must preserve it.
        let fallback = include_str!("../../../plugins/market/templates/product.html");
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "parts/header.html".to_string(),
            "<header><!-- wp:site-title /--></header>".to_string(),
        );
        files.insert("parts/footer.html".to_string(), "<p>Footer</p>".to_string());
        files.insert("templates/product.html".to_string(), fallback.to_string());
        let mut ctx = ctx_home();
        ctx.kind = TemplateKind::Product;
        let rendered = render_template_file("product.html", &files, &ctx);
        assert!(
            rendered.html.contains("Market fallback template"),
            "comment lost; html = {}",
            rendered.html
        );
    }

    #[test]
    fn template_parser_handles_nesting_and_missing_parts() {
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "templates/index.html".to_string(),
            "<!-- wp:template-part {\"slug\":\"nope\"} /--><!-- wp:group --><div><!-- wp:paragraph --><p>Hi</p><!-- /wp:paragraph --></div><!-- /wp:group --><!-- wp:query --><!-- wp:post-template --><!-- wp:post-title {\"level\":2} /--><!-- /wp:post-template --><!-- /wp:query -->".to_string(),
        );
        let rendered = render_template_file("index.html", &files, &ctx_home());
        assert!(rendered.html.contains("<p>Hi</p>"), "{}", rendered.html);
        assert!(
            rendered.warnings.iter().any(|w| w.contains("not found")),
            "{:?}",
            rendered.warnings
        );
        // Empty query renders the v1 "No posts found." line.
        let mut ctx = ctx_home();
        ctx.posts = Some(vec![]);
        let rendered = render_template_file("index.html", &files, &ctx);
        assert!(
            rendered.html.contains("No posts found."),
            "{}",
            rendered.html
        );
        // Missing template file warns.
        let rendered = render_template_file("single.html", &files, &ctx_home());
        assert!(rendered.html.is_empty());
        assert!(rendered.warnings.iter().any(|w| w.contains("not found")));
    }

    #[test]
    fn post_page_blocks_render_editorial_furniture() {
        // A full post: byline, date, reading time, updated date,
        // comment count, author box, share row, related list,
        // older/newer nav, comments in place, sidebar, and the
        // body wrapper the themes style for measure.
        let mut ctx = TemplateContext::new(
            "Wordless",
            "A site",
            vec![TemplateLink::leaf("Home", "/")],
            TemplateKind::Single,
        );
        ctx.site_url = "https://example.com".to_string();
        ctx.comments_html = Some("<section class=\"comments\" id=\"comments\">C</section>".to_string());
        ctx.sidebar_html = Some("<section><h2>Recent posts</h2></section>".to_string());
        ctx.post = Some(TemplatePostData {
            title: "A long read".to_string(),
            date: "2026-11-19T00:00:00.000Z".to_string(),
            excerpt: "Intro.".to_string(),
            content_html: "<p>Body</p>".to_string(),
            url: "/a-long-read".to_string(),
            comment_count: 3,
            terms: vec![TemplateTerm {
                name: "News".to_string(),
                url: "/category/news".to_string(),
                taxonomy: "category".to_string(),
            }],
            author: "Ada Lovelace".to_string(),
            author_bio: "Writes about computing.".to_string(),
            author_url: "/author/ada".to_string(),
            modified: "2026-11-20T00:00:00.000Z".to_string(),
            reading_minutes: 4,
            related: vec![TemplatePostData::neighbour("Second post", "/second-post")],
            prev: Some(Box::new(TemplatePostData::neighbour("First post", "/first-post"))),
            next: Some(Box::new(TemplatePostData::neighbour(
                "Third post",
                "/third-post",
            ))),
            ..Default::default()
        });
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "templates/single.html".to_string(),
            "<!-- wp:post-title {\"level\":1} /-->\n<!-- wp:post-meta /-->\n<!-- wp:post-content /-->\n<!-- wp:post-terms {\"term\":\"category\",\"className\":\"wl-term-chips\"} /-->\n<!-- wp:post-share /-->\n<!-- wp:post-author /-->\n<!-- wp:post-related /-->\n<!-- wp:post-navigation /-->\n<!-- wp:post-comments /-->\n<!-- wp:sidebar /-->".to_string(),
        );
        let rendered = render_template_file("single.html", &files, &ctx);
        assert!(rendered.warnings.is_empty(), "{:?}", rendered.warnings);
        let html = &rendered.html;
        // Byline: author linked, date, reading time, updated date,
        // comment count linking down to the comments.
        assert!(html.contains("<a class=\"wl-byline-author\" href=\"/author/ada\">Ada Lovelace</a>"), "{html}");
        assert!(html.contains("<time class=\"wl-meta-date\" datetime=\"2026-11-19T00:00:00.000Z\">November 19, 2026</time>"), "{html}");
        assert!(html.contains("4 min read"), "{html}");
        assert!(html.contains("Last Updated <time datetime=\"2026-11-20T00:00:00.000Z\">November 20, 2026</time>"), "{html}");
        assert!(html.contains("<a class=\"wl-meta-comments\" href=\"#comments\">3 comments</a>"), "{html}");
        // Body wrapper + first-paragraph drop-cap class + chips class.
        assert!(html.contains("<div class=\"wl-post-body\"><p class=\"az-first-para\">Body</p></div>"), "{html}");
        assert!(html.contains("<div class=\"wp-block-post-terms wl-term-chips\"><a href=\"/category/news\">News</a></div>"), "{html}");
        // Share row: SVG marks, absolute URLs, no emoji.
        assert!(html.contains("https://twitter.com/intent/tweet?text=A%20long%20read&amp;url=https%3A%2F%2Fexample.com%2Fa-long-read"), "{html}");
        assert!(html.contains("<svg"), "{html}");
        assert!(!html.contains("🔗"), "{html}");
        // Author box, related list, older/newer nav, comments, sidebar.
        assert!(html.contains("<h2>Written by <a href=\"/author/ada\">Ada Lovelace</a></h2>"), "{html}");
        assert!(html.contains("Writes about computing."), "{html}");
        assert!(html.contains("<h3>Keep reading</h3>"), "{html}");
        assert!(html.contains("<a href=\"/second-post\">Second post</a>"), "{html}");
        assert!(html.contains("<span class=\"wl-post-nav-label\">Older post</span>"), "{html}");
        assert!(html.contains("<a class=\"wl-post-nav-older\" href=\"/first-post\""), "{html}");
        assert!(html.contains("<a class=\"wl-post-nav-newer\" href=\"/third-post\""), "{html}");
        assert!(html.contains("<section class=\"comments\" id=\"comments\">C</section>"), "{html}");
        assert!(html.contains("<aside class=\"wl-sidebar\" data-wl-region=\"sidebar-right\">"), "{html}");
        // Left sidebar variant for themes whose layout puts it left.
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "templates/single.html".to_string(),
            "<!-- wp:sidebar {\"side\":\"left\"} /-->".to_string(),
        );
        let rendered = render_template_file("single.html", &files, &ctx);
        assert!(
            rendered.html.contains("<aside class=\"wl-sidebar wl-sidebar--left\" data-wl-region=\"sidebar-left\">"),
            "{}",
            rendered.html
        );
    }

    #[test]
    fn post_page_blocks_render_nothing_when_there_is_nothing_to_show() {
        // A bare post (no author, no related, no neighbours, no
        // comments, no sidebar) renders a clean page, never empty
        // sections or broken links.
        let mut ctx = TemplateContext::new(
            "Wordless",
            "A site",
            vec![TemplateLink::leaf("Home", "/")],
            TemplateKind::Single,
        );
        ctx.post = Some(TemplatePostData {
            title: "Bare".to_string(),
            date: "2026-11-19T00:00:00.000Z".to_string(),
            content_html: "<p>Body</p>".to_string(),
            url: "/bare".to_string(),
            ..Default::default()
        });
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "templates/single.html".to_string(),
            "<!-- wp:post-meta /-->\n<!-- wp:post-author /-->\n<!-- wp:post-related /-->\n<!-- wp:post-navigation /-->\n<!-- wp:post-comments /-->\n<!-- wp:sidebar /-->".to_string(),
        );
        let rendered = render_template_file("single.html", &files, &ctx);
        let html = &rendered.html;
        // Only the date shows in the meta line; everything else that
        // needs data stays out.
        assert!(html.contains("2026-11-19"), "{html}");
        assert!(!html.contains("wl-author-box"), "{html}");
        assert!(!html.contains("wl-related"), "{html}");
        assert!(!html.contains("wl-post-nav"), "{html}");
        assert!(!html.contains("wl-sidebar"), "{html}");
        assert!(!html.contains("min read"), "{html}");
        // Share still works: it only needs the title and URL.
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "templates/single.html".to_string(),
            "<!-- wp:post-share /-->".to_string(),
        );
        let rendered = render_template_file("single.html", &files, &ctx);
        assert!(rendered.html.contains("wa.me"), "{}", rendered.html);
    }

    fn render_one(template: &str, ctx: &TemplateContext) -> RenderedTemplate {
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert("templates/index.html".to_string(), template.to_string());
        render_template_file("index.html", &files, ctx)
    }

    fn sample_post(title: &str, url: &str) -> TemplatePostData {
        TemplatePostData {
            title: title.to_string(),
            url: url.to_string(),
            date: "2024-08-13T05:35:00-07:00".to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn excerpt_never_emits_a_full_body() {
        // (1): a seed post whose excerpt IS its full body used to
        // print the whole body on the home page. The excerpt block
        // now truncates to a short snippet; a short excerpt is
        // unchanged, and an empty one renders nothing.
        let long = "word ".repeat(40);
        let mut ctx = ctx_home();
        ctx.post = Some(TemplatePostData {
            excerpt: long.trim().to_string(),
            ..sample_post("Long", "/long")
        });
        let html = render_one("<!-- wp:post-excerpt /-->", &ctx).html;
        assert!(!html.contains(&"word ".repeat(40)), "{html}");
        assert!(html.contains('…'), "{html}");
        let snippet = html
            .trim_start_matches("<p class=\"wp-block-post-excerpt\">")
            .trim_end_matches("</p>");
        assert!(snippet.split_whitespace().count() <= 25, "{html}");
        // Short excerpt: unchanged, no ellipsis.
        ctx.post = Some(TemplatePostData {
            excerpt: "Intro.".to_string(),
            ..sample_post("Short", "/short")
        });
        assert_eq!(
            render_one("<!-- wp:post-excerpt /-->", &ctx).html,
            "<p class=\"wp-block-post-excerpt\">Intro.</p>"
        );
        // Empty excerpt: nothing.
        ctx.post = Some(sample_post("Empty", "/empty"));
        assert_eq!(render_one("<!-- wp:post-excerpt /-->", &ctx).html, "");
        // The 160-char cap bites before the 25-word cap for long words.
        let chunky = vec!["abcdefghij"; 20].join(" ");
        assert_eq!(short_excerpt(&chunky).chars().count() <= 161, true);
        assert!(short_excerpt(&chunky).ends_with('…'));
    }

    #[test]
    fn featured_image_falls_back_to_first_content_image() {
        // (2): no `_thumbnail_id`, but the body carries images — the
        // first one renders in the figure, at the block's position.
        let mut ctx = TemplateContext::new(
            "Wordless",
            "A site",
            vec![TemplateLink::leaf("Home", "/")],
            TemplateKind::Single,
        );
        ctx.post = Some(TemplatePostData {
            content_html: "<p>Intro</p><p><img src=\"/media/inline.jpg\" alt=\"Inline shot\"></p><img src=\"/media/second.jpg\">".to_string(),
            ..sample_post("With image", "/with-image")
        });
        let rendered = render_one("<!-- wp:post-featured-image /-->", &ctx);
        assert!(rendered.html.contains("<figure class=\"wp-block-post-featured-image\"><img src=\"/media/inline.jpg\" alt=\"Inline shot\" loading=\"lazy\">"), "{}", rendered.html);
        // An assigned featured image still wins over the body image.
        ctx.post = Some(TemplatePostData {
            featured_image_url: Some("/media/assigned.jpg".to_string()),
            featured_image_alt: "Assigned".to_string(),
            content_html: "<p><img src=\"/media/inline.jpg\"></p>".to_string(),
            ..sample_post("Assigned", "/assigned")
        });
        let rendered = render_one("<!-- wp:post-featured-image /-->", &ctx);
        assert!(rendered.html.contains("src=\"/media/assigned.jpg\""), "{}", rendered.html);
        assert!(!rendered.html.contains("inline.jpg"), "{}", rendered.html);
        // No image anywhere: nothing, with a warning.
        ctx.post = Some(TemplatePostData {
            content_html: "<p>No images here.</p>".to_string(),
            ..sample_post("Imageless", "/imageless")
        });
        let rendered = render_one("<!-- wp:post-featured-image /-->", &ctx);
        assert_eq!(rendered.html, "");
        assert!(
            rendered.warnings.iter().any(|w| w.contains("no image")),
            "{:?}",
            rendered.warnings
        );
        // `first_image_in_html`: single quotes, bare src, and a
        // `data-src` must never match as `src`.
        assert_eq!(
            first_image_in_html("<p><img data-src=\"/media/lazy.jpg\" src='/media/real.jpg' alt='Real'></p>"),
            Some(("/media/real.jpg".to_string(), "Real".to_string()))
        );
        assert_eq!(
            first_image_in_html("<p><img src=/media/bare.jpg></p>"),
            Some(("/media/bare.jpg".to_string(), String::new()))
        );
        assert_eq!(first_image_in_html("<p>Nothing here.</p>"), None);
    }

    #[test]
    fn post_featured_image_not_duplicated_in_body() {
        // Checklist item 2: on a single post the featured image
        // rendered once, at the top — the same photo must not repeat
        // as the first image of the body. The template below is the
        // Azuranook single's order: featured figure, then body.
        let single_template = "<!-- wp:post-featured-image /-->\n<!-- wp:post-content /-->";
        let mut ctx = TemplateContext::new(
            "Wordless",
            "A site",
            vec![TemplateLink::leaf("Home", "/")],
            TemplateKind::Single,
        );
        // (a) `_thumbnail_id` path: assigned featured image, body
        // starts with the same photo inside Blogger's separator
        // wrapper. The figure keeps it, the body loses the whole
        // wrapper, the drop cap still lands on the first paragraph.
        ctx.post = Some(TemplatePostData {
            featured_image_url: Some("/media/lead.jpg".to_string()),
            featured_image_alt: "Lead".to_string(),
            content_html: "<div class=\"separator\" style=\"clear: both; text-align: center;\"><a href=\"https://example.com/full.jpg\"><img src=\"/media/lead.jpg\"></a></div><p>First para.</p><p>Second.</p>".to_string(),
            ..sample_post("Assigned", "/assigned")
        });
        let html = render_one(single_template, &ctx).html;
        assert_eq!(html.matches("lead.jpg").count(), 1, "{html}");
        assert!(
            html.contains("<figure class=\"wp-block-post-featured-image\"><img src=\"/media/lead.jpg\""),
            "{html}"
        );
        assert!(!html.contains("separator"), "{html}");
        assert!(
            html.contains("<div class=\"wl-post-body\"><p class=\"az-first-para\">First para.</p>"),
            "{html}"
        );
        // (b) First-image-in-content fallback path: no featured
        // image assigned, so the figure IS the body's first image —
        // it must still appear exactly once, and a different second
        // image in the body stays.
        ctx.post = Some(TemplatePostData {
            content_html: "<p><img src=\"/media/first.jpg\" alt=\"First\"></p><p>Text.</p><img src=\"/media/second.jpg\">".to_string(),
            ..sample_post("Fallback", "/fallback")
        });
        let html = render_one(single_template, &ctx).html;
        assert_eq!(html.matches("first.jpg").count(), 1, "{html}");
        assert!(html.contains("src=\"/media/second.jpg\""), "{html}");
        assert!(
            html.contains("<p class=\"az-first-para\">Text.</p>"),
            "{html}"
        );
        // (c) A DIFFERENT first body image is never removed.
        ctx.post = Some(TemplatePostData {
            featured_image_url: Some("/media/assigned.jpg".to_string()),
            featured_image_alt: "Assigned".to_string(),
            content_html: "<p><img src=\"/media/other.jpg\"></p><p>Text.</p>".to_string(),
            ..sample_post("Different", "/different")
        });
        let html = render_one(single_template, &ctx).html;
        assert!(html.contains("src=\"/media/other.jpg\""), "{html}");
        assert_eq!(html.matches("assigned.jpg").count(), 1, "{html}");
        // (d) Blogger size variant: the body image differs from the
        // featured URL only by a size segment, so it is the same
        // photo and goes; the filename after the segment matches.
        ctx.post = Some(TemplatePostData {
            featured_image_url: Some(
                "https://blogger.googleusercontent.com/img/b/R29vZ2xl/AVvXsE/s2048/photo.jpg"
                    .to_string(),
            ),
            featured_image_alt: "Photo".to_string(),
            content_html: "<img src=\"https://blogger.googleusercontent.com/img/b/R29vZ2xl/AVvXsE/w400-h225-p-k-no-nu/photo.jpg\"><p>Text.</p>".to_string(),
            ..sample_post("Sized", "/sized")
        });
        let html = render_one(single_template, &ctx).html;
        assert_eq!(html.matches("photo.jpg").count(), 1, "{html}");
        // (e) No featured-image block in the template: the body
        // keeps its lead image — nothing is stripped blindly.
        ctx.post = Some(TemplatePostData {
            featured_image_url: Some("/media/lead.jpg".to_string()),
            featured_image_alt: "Lead".to_string(),
            content_html: "<p><img src=\"/media/lead.jpg\"></p><p>Text.</p>".to_string(),
            ..sample_post("No figure", "/no-figure")
        });
        let html = render_one("<!-- wp:post-content /-->", &ctx).html;
        assert!(html.contains("src=\"/media/lead.jpg\""), "{html}");
        // (f) No featured image assigned and no `_thumbnail_id`:
        // the fallback figure still renders the body's first image
        // once, so the body copy goes — the photo is not lost, it
        // is in the figure.
        ctx.post = Some(TemplatePostData {
            content_html: "<p><img src=\"/media/only.jpg\"></p><p>Text.</p>".to_string(),
            ..sample_post("Imageless featured", "/imageless-featured")
        });
        let html = render_one(single_template, &ctx).html;
        assert_eq!(html.matches("only.jpg").count(), 1, "{html}");
        assert!(
            html.contains("<figure class=\"wp-block-post-featured-image\"><img src=\"/media/only.jpg\""),
            "{html}"
        );
    }

    #[test]
    fn hero_slider_uses_content_images_and_more_updates() {
        // (3): slides come from the first 5 posts WITH an image
        // (featured or first-in-content); imageless posts skip the
        // slides but stay eligible for the More Updates strip, which
        // lists posts after the slider ones, never repeating a slide.
        let mut posts = vec![
            sample_post("Post One", "/one"),
            sample_post("Post Two", "/two"),
            sample_post("Post Three", "/three"),
            sample_post("Post Four", "/four"),
            sample_post("Post Five", "/five"),
            sample_post("Post Six", "/six"),
            sample_post("Post Seven", "/seven"),
        ];
        posts[0].featured_image_url = Some("/media/one.jpg".to_string());
        posts[1].content_html = "<p><img src=\"/media/two.jpg\" alt=\"Two\"></p>".to_string();
        posts[3].content_html = "<p><img src=\"/media/four.jpg\"></p>".to_string();
        posts[4].featured_image_url = Some("/media/five.jpg".to_string());
        posts[6].content_html = "<p><img src=\"/media/seven.jpg\"></p>".to_string();
        let mut ctx = ctx_home();
        ctx.posts = Some(posts);
        let html = render_one("<!-- wp:hero-slider /-->", &ctx).html;
        assert_eq!(html.matches("class=\"az-hero-slide\"").count(), 5, "{html}");
        // Every slide carries a real <img>; no empty dark box.
        assert_eq!(html.matches("<img src=\"/media/").count(), 5, "{html}");
        assert!(!html.contains("<img src=\"\""), "{html}");
        assert!(!html.contains("class=\"az-slider\""), "{html}");
        for n in 1..=5 {
            assert!(
                html.contains(&format!("aria-label=\"Go to slide {n}\"")),
                "{html}"
            );
        }
        assert!(html.contains("az-hero-prev"), "{html}");
        assert!(html.contains("az-hero-next"), "{html}");
        // More Updates: the two imageless posts, and only those.
        // (Slide titles also appear as image alt text when no alt
        // was supplied, so the no-repeat check uses the exact
        // headline markup, not a bare substring count.)
        assert!(html.contains("class=\"az-more-updates\""), "{html}");
        assert!(html.contains("<li><a href=\"/three\">Post Three</a></li>"), "{html}");
        assert!(html.contains("<li><a href=\"/six\">Post Six</a></li>"), "{html}");
        for (slug, title) in [
            ("one", "Post One"),
            ("two", "Post Two"),
            ("four", "Post Four"),
            ("five", "Post Five"),
            ("seven", "Post Seven"),
        ] {
            assert_eq!(
                html.matches(&format!("<h2><a href=\"/{slug}\">{title}</a></h2>"))
                    .count(),
                1,
                "{title} in {html}"
            );
            assert!(
                !html.contains(&format!("<li><a href=\"/{slug}\">{title}</a></li>")),
                "{title} repeated in More Updates: {html}"
            );
        }
        // One post: the hero still renders, with one slide and no strip.
        let mut ctx = ctx_home();
        ctx.posts = Some(vec![{
            let mut p = sample_post("Only", "/only");
            p.content_html = "<p><img src=\"/media/only.jpg\"></p>".to_string();
            p
        }]);
        let html = render_one("<!-- wp:hero-slider /-->", &ctx).html;
        assert_eq!(html.matches("class=\"az-hero-slide\"").count(), 1, "{html}");
        assert!(!html.contains("az-more-updates"), "{html}");
        // No posts, or no post with any image: nothing, never an
        // empty track.
        let mut ctx = ctx_home();
        ctx.posts = Some(vec![]);
        assert_eq!(render_one("<!-- wp:hero-slider /-->", &ctx).html, "");
        let mut ctx = ctx_home();
        ctx.posts = Some(vec![sample_post("Imageless", "/imageless")]);
        assert_eq!(render_one("<!-- wp:hero-slider /-->", &ctx).html, "");
    }

    #[test]
    fn post_date_relative_attr_and_post_meta_long_format() {
        // (9): `post-date {"relative":true}` appends the relative
        // age after the human date; without it the plain date renders.
        let mut ctx = ctx_home();
        ctx.post = Some(sample_post("Dated", "/dated"));
        let html = render_one("<!-- wp:post-date {\"relative\":true} /-->", &ctx).html;
        assert!(
            html.contains("August 13, 2024 (2 years ago)"),
            "{html}"
        );
        let html = render_one("<!-- wp:post-date /-->", &ctx).html;
        assert!(html.contains("August 13, 2024"), "{html}");
        assert!(!html.contains("years ago"), "{html}");
        // (13a): `post-meta {"format":"long"}` is the centred
        // Azuranook byline: Admin + person/verified SVGs, then the
        // weekday long date, pipe, zero-padded short date.
        let mut ctx = TemplateContext::new(
            "Wordless",
            "A site",
            vec![TemplateLink::leaf("Home", "/")],
            TemplateKind::Single,
        );
        ctx.post = Some(TemplatePostData {
            author: "Admin".to_string(),
            date: "2024-08-01T05:35:00-07:00".to_string(),
            ..sample_post("Byline", "/byline")
        });
        let html = render_one("<!-- wp:post-meta {\"format\":\"long\"} /-->", &ctx).html;
        assert!(html.contains("class=\"wp-block-post-meta az-byline\""), "{html}");
        assert!(html.contains("Admin"), "{html}");
        assert!(html.contains("<svg"), "{html}");
        assert!(
            html.contains("Thursday, August 1, 2024 | August 01, 2024"),
            "{html}"
        );
        // Default format is unchanged by the new attribute.
        let html = render_one("<!-- wp:post-meta /-->", &ctx).html;
        assert!(!html.contains("az-byline"), "{html}");
        assert!(html.contains("August 1, 2024"), "{html}");
    }

    #[test]
    fn post_share_heading_share_renders_icon_only_buttons() {
        // (13b): `heading="SHARE"` puts the SHARE word before
        // icon-only circular buttons; `compact` alone is icon-only
        // too; the default share row keeps its text labels.
        let mut ctx = TemplateContext::new(
            "Wordless",
            "A site",
            vec![TemplateLink::leaf("Home", "/")],
            TemplateKind::Single,
        );
        ctx.site_url = "https://example.com".to_string();
        ctx.post = Some(sample_post("Shared", "/shared"));
        let html = render_one(
            "<!-- wp:post-share {\"networks\":\"facebook,x,whatsapp\",\"compact\":true,\"heading\":\"SHARE\"} /-->",
            &ctx,
        )
        .html;
        assert!(
            html.contains("<span class=\"az-share-heading\">SHARE</span>"),
            "{html}"
        );
        assert!(html.contains("aria-label=\"Facebook\""), "{html}");
        assert!(!html.contains(">Facebook<"), "{html}");
        assert!(!html.contains(">X<"), "{html}");
        assert!(!html.contains("<h2>Share this post</h2>"), "{html}");
        let html = render_one(
            "<!-- wp:post-share {\"networks\":\"facebook,x,whatsapp\",\"compact\":true} /-->",
            &ctx,
        )
        .html;
        assert!(!html.contains(">Facebook<"), "{html}");
        assert!(html.contains("aria-label=\"WhatsApp\""), "{html}");
        let html = render_one("<!-- wp:post-share /-->", &ctx).html;
        assert!(html.contains("<h2>Share this post</h2>"), "{html}");
        assert!(html.contains(">Facebook<"), "{html}");
    }

    #[test]
    fn post_share_copy_adds_copy_link_button_and_popup() {
        // Round 3 audit: the template's second share row
        // (`bagikan1`) has a `salin-url` copy-link button plus the
        // `#popup` the script shows on copy. `{"copy":true}` adds
        // both; without it the row is unchanged.
        let mut ctx = TemplateContext::new(
            "Wordless",
            "A site",
            vec![TemplateLink::leaf("Home", "/")],
            TemplateKind::Single,
        );
        ctx.site_url = "https://example.com".to_string();
        ctx.post = Some(sample_post("Shared", "/shared"));
        let html = render_one(
            "<!-- wp:post-share {\"networks\":\"facebook,x,whatsapp\",\"compact\":true,\"heading\":\"SHARE\",\"copy\":true} /-->",
            &ctx,
        )
        .html;
        assert!(html.contains("<li class=\"salin-url\">"), "{html}");
        assert!(html.contains("aria-label=\"Copy link\""), "{html}");
        assert!(html.contains("title=\"Copy to clipboard\""), "{html}");
        assert!(
            html.contains("<div id=\"popup\" style=\"display: none;\">URL copied to clipboard!</div>"),
            "{html}"
        );
        // The copy item sits inside the same <ul> as the networks.
        assert!(
            html.find("<li class=\"salin-url\">").unwrap()
                > html.find("aria-label=\"WhatsApp\"").unwrap(),
            "{html}"
        );
        let html = render_one(
            "<!-- wp:post-share {\"networks\":\"facebook,x,whatsapp\",\"compact\":true,\"heading\":\"SHARE\"} /-->",
            &ctx,
        )
        .html;
        assert!(!html.contains("salin-url"), "{html}");
        assert!(!html.contains("id=\"popup\""), "{html}");
    }

    #[test]
    fn post_terms_limit_and_first_para_class() {
        // (15d): `limit="1"` renders only the first category (the
        // theme's breadcrumb); (13c): the first `<p>` of the body
        // carries `az-first-para`, and only the first.
        let mut ctx = TemplateContext::new(
            "Wordless",
            "A site",
            vec![TemplateLink::leaf("Home", "/")],
            TemplateKind::Single,
        );
        ctx.post = Some(TemplatePostData {
            terms: vec![
                TemplateTerm { name: "Sports".to_string(), url: "/category/sports".to_string(), taxonomy: "category".to_string() },
                TemplateTerm { name: "News".to_string(), url: "/category/news".to_string(), taxonomy: "category".to_string() },
            ],
            content_html: "<p class=\"intro\">One</p><p>Two</p>".to_string(),
            ..sample_post("Limited", "/limited")
        });
        let html = render_one(
            "<!-- wp:post-terms {\"term\":\"category\",\"limit\":1} /-->",
            &ctx,
        )
        .html;
        assert!(html.contains(">Sports</a>"), "{html}");
        assert!(!html.contains(">News</a>"), "{html}");
        let html = render_one("<!-- wp:post-content /-->", &ctx).html;
        assert!(
            html.contains("<p class=\"intro az-first-para\">One</p><p>Two</p>"),
            "{html}"
        );
    }

    #[test]
    fn post_related_renders_six_at_most_with_thumbnails() {
        // (15a): up to 6 same-category posts, distinct, never the
        // current post, heading exactly as passed (`<h3>`), thumbnail
        // from the featured image or the first content image, and no
        // full-body snippet.
        let mut related: Vec<TemplatePostData> = (1..=7)
            .map(|n| sample_post(&format!("Related {n}"), &format!("/related-{n}")))
            .collect();
        related[0].featured_image_url = Some("/media/r1.jpg".to_string());
        related[1].content_html =
            "<p><img src=\"/media/r2.jpg\"></p>".to_string();
        related[2].excerpt = "word ".repeat(40).trim().to_string();
        related[3] = sample_post("Related 2", "/related-2"); // duplicate URL
        related[4] = sample_post("Current post", "/current"); // the current post
        let mut ctx = TemplateContext::new(
            "Wordless",
            "A site",
            vec![TemplateLink::leaf("Home", "/")],
            TemplateKind::Single,
        );
        ctx.post = Some(TemplatePostData {
            related,
            ..sample_post("Current post", "/current")
        });
        let html = render_one(
            "<!-- wp:post-related {\"heading\":\"See also\"} /-->",
            &ctx,
        )
        .html;
        assert!(html.contains("<h3>See also</h3>"), "{html}");
        assert!(!html.contains("<h2>See also</h2>"), "{html}");
        assert_eq!(html.matches("<li>").count(), 5, "{html}");
        // "Related 2" also appears as the thumbnail alt text, so
        // the no-repeat check uses the exact title-link markup.
        assert_eq!(
            html.matches("<a href=\"/related-2\">Related 2</a>").count(),
            1,
            "{html}"
        );
        assert!(!html.contains(">Current post</a>"), "{html}");
        assert!(html.contains("src=\"/media/r1.jpg\""), "{html}");
        assert!(html.contains("src=\"/media/r2.jpg\""), "{html}");
        assert!(!html.contains(&"word ".repeat(40)), "{html}");
        assert!(html.contains('…'), "{html}");
    }

    #[test]
    fn post_comments_restyle_matches_the_live_blog_form() {
        // (15c): the pre-rendered comments section comes back with
        // the live blog's order — textarea first, then Name, then
        // Email — heading "Comments", empty state "There are no
        // comments posted yet. Be the first one!", form heading
        // "Post a new comment", submit "Submit Comment". The comment
        // list itself is untouched.
        let comments_html = "<section class=\"comments\" id=\"comments\">\n<h2>Comments (0)</h2>\n<p>No comments yet.</p>\n<h3>Leave a reply</h3>\n<form class=\"comment-form\" method=\"post\" action=\"/talk/comments\">\n  <label for=\"comment-author\">Name</label>\n  <input id=\"comment-author\" name=\"author\" required maxlength=\"100\">\n  <label for=\"comment-email\">Email (not published)</label>\n  <input id=\"comment-email\" name=\"author_email\" type=\"email\" maxlength=\"100\">\n  <label for=\"comment-content\">Comment</label>\n  <textarea id=\"comment-content\" name=\"content\" rows=\"5\" required maxlength=\"10000\"></textarea>\n  <input type=\"text\" name=\"website\" tabindex=\"-1\" autocomplete=\"off\" style=\"display:none\" aria-hidden=\"true\">\n  <button type=\"submit\">Post comment</button>\n</form>\n<p><small>Comments are moderated before they appear.</small></p>\n</section>";
        let mut ctx = TemplateContext::new(
            "Wordless",
            "A site",
            vec![TemplateLink::leaf("Home", "/")],
            TemplateKind::Single,
        );
        ctx.comments_html = Some(comments_html.to_string());
        let html = render_one("<!-- wp:post-comments /-->", &ctx).html;
        assert!(html.contains("<h2>Comments</h2>"), "{html}");
        assert!(!html.contains("Comments (0)"), "{html}");
        assert!(
            html.contains("There are no comments posted yet. Be the first one!"),
            "{html}"
        );
        assert!(html.contains("<h3>Post a new comment</h3>"), "{html}");
        assert!(html.contains(">Submit Comment</button>"), "{html}");
        let textarea = html.find("comment-content").unwrap();
        let name = html.find("comment-author").unwrap();
        let email = html.find("comment-email").unwrap();
        assert!(textarea < name && name < email, "{html}");
        // With an existing comment, the list survives the restyle.
        let with_comment = comments_html.replace(
            "<p>No comments yet.</p>",
            "<ol><li><div class=\"comment-meta\"><strong>Ada</strong></div><p>First!</p></li></ol>",
        );
        ctx.comments_html = Some(with_comment);
        let html = render_one("<!-- wp:post-comments /-->", &ctx).html;
        assert!(html.contains("First!"), "{html}");
        assert!(!html.contains("There are no comments posted yet"), "{html}");
    }

    #[test]
    fn pattern_php_evaluator_matches_v1_allowlist() {
        let (out, used) = evaluate_pattern_php("<?= esc_html__( 'Hello', 'theme' ) ?>");
        assert_eq!(out.as_deref(), Some("Hello"));
        assert!(!used);
        let (out, _) = evaluate_pattern_php("<?php echo __( 'Hi' ) . ' there'; ?>");
        assert_eq!(out.as_deref(), Some("Hi there"));
        let (out, _) = evaluate_pattern_php("<?php printf( '%s has %d wolves', 'Pack', 3 ); ?>");
        assert_eq!(out.as_deref(), Some("Pack has 3 wolves"));
        let (out, used) =
            evaluate_pattern_php("<img src=\"<?= get_template_directory_uri() ?>/x.png\">");
        assert_eq!(out.as_deref(), Some("<img src=\"/x.png\">"));
        assert!(used);
        // Outside the allowlist: whole pattern refuses.
        let (out, _) = evaluate_pattern_php("<?php include 'x.php'; ?>");
        assert_eq!(out, None);
        let (out, _) = evaluate_pattern_php("<?php echo $var; ?>");
        assert_eq!(out, None);
        // wp_kses_post keeps allowlisted tags, drops scripts whole.
        assert_eq!(
            kses_post("<p class=\"a\" onclick=\"x()\">Hi</p><script>alert(1)</script><unknown>kept</unknown>"),
            "<p class=\"a\">Hi</p>kept"
        );
        assert_eq!(
            pattern_file_name("twentytwentyfive/template-query-loop"),
            Some("template-query-loop.php".to_string())
        );
        assert_eq!(pattern_file_name(""), None);
        assert_eq!(
            extract_pattern_html(
                "<?php /* header */ ?>\n<!-- wp:paragraph --><p>x</p><!-- /wp:paragraph -->"
            ),
            Some("<!-- wp:paragraph --><p>x</p><!-- /wp:paragraph -->".to_string())
        );
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert(
            "patterns/foo.php".to_string(),
            "<?php // Title: Foo ?>\n<p>Foo</p>".to_string(),
        );
        assert_eq!(
            find_pattern_file(&files, "theme/foo"),
            Some("<?php // Title: Foo ?>\n<p>Foo</p>".to_string())
        );
        // Style preset vars + block classes.
        assert_eq!(
            inline_style_from_attrs(
                &json!({"style": {"spacing": {"padding": "var:preset|spacing|60"}, "color": {"background": "#fff"}}})
            ),
            "padding: var(--wp--preset--spacing--60); background-color: #fff"
        );
        assert_eq!(
            block_class(
                &json!({"className": "x", "align": "wide"}),
                "wp-block-group"
            ),
            "wp-block-group x alignwide"
        );
        // themedDocument shape.
        let doc = themed_document(
            "Hello",
            "Wordless",
            "Desc",
            "/theme.css?v=abc",
            "<p>x</p>",
            None,
            None,
            None,
        );
        assert!(doc.contains("<title>Hello — Wordless</title>"));
        assert!(doc.contains("<link rel=\"stylesheet\" href=\"/theme.css?v=abc\">"));
        // Persisted theme (Azuranook round 2, dark mode): a stored
        // dark choice renders `wl-theme-set` on <html> and `Night`
        // on <body>; a stored light choice renders `wl-theme-set`
        // only, so the OS-preference rule stands down; no stored
        // choice renders neither class.
        let dark = themed_document("T", "S", "D", "/theme.css", "<p>x</p>", None, None, Some(true));
        assert!(dark.contains("<html lang=\"en\" class=\"wl-theme-set\">"), "{dark}");
        assert!(dark.contains("<body class=\"Night\">"), "{dark}");
        let light = themed_document("T", "S", "D", "/theme.css", "<p>x</p>", None, None, Some(false));
        assert!(light.contains("<html lang=\"en\" class=\"wl-theme-set\">"), "{light}");
        assert!(light.contains("<body>\n<p>x</p>"), "{light}");
        assert!(!light.contains("Night"), "{light}");
        let unset = themed_document("T", "S", "D", "/theme.css", "<p>x</p>", None, None, None);
        assert!(unset.contains("<html lang=\"en\">\n<head>"), "{unset}");
        assert!(unset.contains("<body>\n<p>x</p>"), "{unset}");
    }
}
