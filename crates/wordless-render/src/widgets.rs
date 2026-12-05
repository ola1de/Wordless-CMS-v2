//! Server-side rendering of layout-document widgets into a theme's
//! `data-wl-widget-area` divs (docs/v3/11-azuranook-replica.md §5).
//!
//! The Layout editor works on a [`LayoutDocument`]; until now nothing
//! on the public site read it — the template's widget areas rendered
//! empty on a fresh activation. `finish_page` now fills them: the
//! site's saved document (`wl_layout_document` option) wins, else
//! the active theme's shipped default (azuranook's `layout.json`,
//! generated from the original Blogger XML by the importer, so the
//! sections, widgets and settings are the file's own).
//!
//! What renders, per widget kind (the kinds the Azuranook document
//! uses; anything else renders nothing, documented per kind):
//! - `header` — the logo image (`imageUrl`, already self-hosted to
//!   `/assets/…` by the import), else the site name as text.
//! - `labels` — the widget's `selectedLabelsList`, as links to the
//!   Blogger-style label archive `/search/label/<label>` (resolved
//!   by `resolve_path` to the matching category).
//! - `popular-posts` / `recent-posts` — the newest posts (the
//!   WORDLESS-native stand-in for "most read": there is no view
//!   count in the render path without the Analytics plugin), with
//!   thumbnails when assigned and `showThumbnails` is on, snippets
//!   when `showSnippets` is on.
//! - `link-list` — the editor `links` value ("title, url" per line).
//!   Font Awesome `<i class="fa fa-…">` marks in a title become
//!   inline SVG marks (Font Awesome itself is replaced, §7).
//! - `html` — a plain-text content renders as a section heading
//!   ("Educational", "Sponsored"); the two ticker gadgets
//!   (running-text, breaking-news) render as server-side recent-post
//!   lists in the same bars; anything else (ad placeholders, the
//!   Add-CSS gadget, script-bearing gadgets) renders nothing —
//!   scripts and raw CSS are never emitted into the page.
//! - `image` — the image, linked, with its caption as a heading.
//! - `text` — the text as a paragraph.
//! - `blog-posts` — skipped: the main post loop renders it.
//! - Everything else (`ad-slot`, `blogger-raw`, `search`, `menu`,
//!   `blog-archive`, `profile`, `featured-post`, `follow`, `stats`,
//!   `contact-form`) — nothing, for now.
//!
//! Each widget renders inside `<div id="<widget id>">` so the
//! original skin's `#Label1`, `#PopularPosts2`, … selectors apply.
//! Injection replaces the area div's inner content: the template's
//! own blocks inside an area (site-title, navigation) are the
//! fallback when no document exists, and the widgets win when one
//! does. The framebar's date slot (`today-date`) has no widget in
//! the file, so it is filled with today's date server-side.

use std::collections::HashMap;

use serde_json::Value;
use wordless_layouts::{LayoutDocument, WidgetInstance, WidgetKind};

use crate::blocks::escape_html;
use crate::pages::{featured_image, list_posts, post_url};
use crate::templates::encode_uri_component;
use wordless_db::Db;
use wordless_kernel::error::WordlessError;

/// Render every section of a layout document to its area HTML:
/// section id → the section's widgets rendered in order. Sections
/// whose widgets all render nothing map to an empty string (the
/// injector leaves those areas alone).
pub async fn render_widget_areas(
    db: &dyn Db,
    site_id: i64,
    doc: &LayoutDocument,
    site_name: &str,
) -> Result<HashMap<String, String>, WordlessError> {
    let mut out: HashMap<String, String> = HashMap::new();
    for section in &doc.sections {
        let mut html = String::new();
        for widget in &section.widgets {
            html.push_str(&render_widget(db, site_id, widget, &section.id, site_name).await?);
        }
        out.insert(section.id.clone(), html);
    }
    // The framebar's date slot has no widget in the file: fill it
    // with today's date ("Friday, December 5, 2026") so the slot is
    // not an empty bordered box on phones.
    if !out.contains_key("today-date") {
        out.insert("today-date".to_string(), crate::pages::today_human());
    }
    Ok(out)
}

/// Replace the inner content of every `<div … data-wl-widget-area>`
/// in `html` whose area has non-empty widget HTML. Areas with no
/// widgets (or no matching div) are left exactly as they are. The
/// match is by div nesting, not a regex, so an area holding nested
/// divs (footer columns) injects into the right close tag.
pub fn inject_widget_areas(html: &str, areas: &HashMap<String, String>) -> String {
    let mut out = html.to_string();
    // Longest area names first, so `sidebar-post-desk` is replaced
    // before any area whose name it contains (none today, but the
    // order is free and the rule is cheap).
    let mut names: Vec<&String> = areas.keys().collect();
    names.sort_by(|a, b| b.len().cmp(&a.len()));
    for name in names {
        let inner = &areas[name.as_str()];
        if inner.is_empty() {
            continue;
        }
        if let Some(replaced) = inject_one(&out, name, inner) {
            out = replaced;
        }
    }
    out
}

fn inject_one(html: &str, area: &str, inner: &str) -> Option<String> {
    let needle = format!("data-wl-widget-area=\"{area}\"");
    let attr_pos = html.find(&needle)?;
    // The opening tag carrying the attribute: the nearest '<'
    // before it that starts a tag (not a comment or close tag).
    // Widget areas are <div>s in most templates, but the Azuranook
    // navbars are <nav> elements — assuming <div> here replaced the
    // whole #top-container when it hit a <nav> (Dec 2026).
    let mut open_start = attr_pos;
    let tag: String;
    loop {
        open_start = html[..open_start].rfind('<')?;
        let after = &html[open_start + 1..];
        let first = after.chars().next()?;
        if first.is_ascii_alphabetic() {
            tag = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == ':')
                .collect();
            break;
        }
    }
    let open_end = html[open_start..].find('>')? + open_start;
    // A self-closing area element has no inner content to fill.
    if html[..open_end].trim_end().ends_with('/') {
        return None;
    }
    let content_start = open_end + 1;
    // Scan for the matching close tag, counting nested opens of the
    // same tag name (a nav inside a nav, a div inside a div).
    let close = format!("</{tag}");
    let open_pat = format!("<{tag}");
    let mut depth = 1usize;
    let mut i = content_start;
    while i < html.len() {
        if html[i..].starts_with(&close) {
            let after = html[i + close.len()..].chars().next();
            if matches!(
                after,
                Some('>') | Some(' ') | Some('\t') | Some('\n') | Some('\r')
            ) {
                depth -= 1;
                if depth == 0 {
                    let mut out = String::with_capacity(html.len() + inner.len());
                    out.push_str(&html[..content_start]);
                    out.push_str(inner);
                    out.push_str(&html[i..]);
                    return Some(out);
                }
            }
            i += 1;
        } else if html[i..].starts_with(&open_pat) {
            let after = html[i + open_pat.len()..].chars().next();
            if matches!(
                after,
                Some(' ') | Some('>') | Some('/') | Some('\t') | Some('\n') | Some('\r')
            ) {
                depth += 1;
            }
            i += 1;
        } else {
            i += 1;
        }
    }
    None
}

fn setting_str(settings: &Value, key: &str) -> String {
    settings
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn setting_usize(settings: &Value, key: &str, default: usize) -> usize {
    match settings.get(key) {
        Some(Value::Number(n)) => n.as_u64().map(|v| v as usize).unwrap_or(default),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(default),
        Some(Value::Bool(b)) => {
            if *b {
                1
            } else {
                0
            }
        }
        _ => default,
    }
}

fn setting_bool(settings: &Value, key: &str, default: bool) -> bool {
    match settings.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "true" => true,
            "false" => false,
            _ => default,
        },
        _ => default,
    }
}

/// One widget's HTML, wrapped in `<div id="<widget id>">` so the
/// original skin's id selectors apply. Empty string when the widget
/// renders nothing (ad placeholder, script gadget, unsupported kind).
async fn render_widget(
    db: &dyn Db,
    site_id: i64,
    widget: &WidgetInstance,
    section_id: &str,
    site_name: &str,
) -> Result<String, WordlessError> {
    let settings = &widget.settings;
    let title = widget.title.trim();
    let heading = if title.is_empty() {
        String::new()
    } else {
        format!("<h2>{}</h2>", escape_html(title))
    };
    let wrap = |inner: String| -> String {
        format!(
            "<div id=\"{}\" class=\"widget widget-{}\">{}</div>",
            escape_html(&widget.id),
            widget.kind.name(),
            inner
        )
    };
    let body = match widget.kind {
        WidgetKind::Header => {
            let image_url = setting_str(settings, "imageUrl");
            if image_url.is_empty() {
                format!("<h2>{}</h2>", escape_html(site_name))
            } else {
                let width = setting_usize(settings, "logoWidth", 0);
                let height = setting_usize(settings, "logoHeight", 0);
                let dims = if width > 0 && height > 0 {
                    format!(" width=\"{width}\" height=\"{height}\"")
                } else {
                    String::new()
                };
                format!(
                    "<a href=\"/\"><img src=\"{}\" alt=\"{}\" loading=\"lazy\"{dims}></a>",
                    escape_html(&image_url),
                    escape_html(site_name),
                )
            }
        }
        WidgetKind::Labels => {
            let list = setting_str(settings, "selectedLabelsList");
            let labels: Vec<&str> = list
                .split(',')
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            if labels.is_empty() {
                return Ok(String::new());
            }
            let items = labels
                .iter()
                .map(|label| {
                    format!(
                        "<li><a href=\"/search/label/{}\">{}</a></li>",
                        encode_uri_component(label),
                        escape_html(label)
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            format!("{heading}<ul>{items}</ul>")
        }
        WidgetKind::PopularPosts | WidgetKind::RecentPosts => {
            let count = setting_usize(settings, "count", 5).clamp(1, 20);
            let show_thumbs = setting_bool(settings, "showThumbnails", true);
            let show_snippets = setting_bool(settings, "showSnippets", false);
            let posts = list_posts(db, site_id, "publish", "post", 1, count as i64).await?;
            if posts.posts.is_empty() {
                return Ok(String::new());
            }
            let mut items = String::new();
            for post in &posts.posts {
                let url = post_url(db, site_id, post).await?;
                let (image, alt) = if show_thumbs {
                    featured_image(db, site_id, post.id).await
                } else {
                    (None, String::new())
                };
                let thumb = match image {
                    Some(src) => format!(
                        "<div class=\"item-thumbnail\"><a href=\"{}\"><img src=\"{}\" alt=\"{}\" loading=\"lazy\"></a></div>",
                        escape_html(&url),
                        escape_html(&src),
                        escape_html(&alt),
                    ),
                    None => String::new(),
                };
                let snippet = if show_snippets && !post.excerpt.is_empty() {
                    format!(
                        "<div class=\"item-snippet\">{}</div>",
                        escape_html(&post.excerpt)
                    )
                } else {
                    String::new()
                };
                items.push_str(&format!(
                    "<li>{thumb}<div class=\"item-title\"><a href=\"{}\">{}</a></div>{snippet}</li>",
                    escape_html(&url),
                    escape_html(if post.title.is_empty() {
                        "(untitled)"
                    } else {
                        &post.title
                    }),
                ));
            }
            format!("{heading}<ul>{items}</ul>")
        }
        WidgetKind::LinkList => {
            let links = setting_str(settings, "links");
            let items: Vec<String> = links
                .lines()
                .filter_map(|line| {
                    let line = line.trim();
                    if line.is_empty() {
                        return None;
                    }
                    // "title, url" — split at the last ", " so a
                    // title holding a comma survives.
                    let (title, url) = match line.rfind(", ") {
                        Some(at) => (&line[..at], line[at + 2..].trim()),
                        None => return None,
                    };
                    let (icon, text) = link_list_icon(title);
                    let label = if text.is_empty() {
                        icon_name(title).unwrap_or_default()
                    } else {
                        text.clone()
                    };
                    Some(format!(
                        "<li><a href=\"{}\"{}>{}{}</a></li>",
                        escape_html(url),
                        if label.is_empty() {
                            String::new()
                        } else {
                            format!(" aria-label=\"{}\"", escape_html(&label))
                        },
                        icon,
                        escape_html(&text),
                    ))
                })
                .collect();
            if items.is_empty() {
                return Ok(String::new());
            }
            format!("{heading}<ul>{}</ul>", items.join(""))
        }
        WidgetKind::Html => {
            let content = setting_str(settings, "content");
            let trimmed = content.trim();
            if trimmed.is_empty() || is_html_comment_only(trimmed) {
                // Ad placeholders ("<!-- Kode iklan … -->") and the
                // empty Slider gadget: nothing to show.
                return Ok(String::new());
            }
            if section_id == "running-text" || section_id == "breakingnews" {
                // The two ticker gadgets fetched the Blogger feed
                // with jQuery JSONP; WORDLESS renders the same bar
                // from its own latest posts instead.
                return Ok(render_ticker(db, site_id, widget, section_id).await?);
            }
            if !trimmed.contains('<') {
                // A plain word ("Educational", "Sponsored") is a
                // section heading, as the skin's `#HTML… h2` rules
                // expect.
                return Ok(wrap(format!("<h2>{}</h2>", escape_html(trimmed))));
            }
            // Anything else (the Add-CSS gadget, script-bearing
            // gadgets, arbitrary markup) is never emitted raw.
            return Ok(String::new());
        }
        WidgetKind::Image => {
            let image_url = setting_str(settings, "imageUrl");
            if image_url.is_empty() {
                return Ok(String::new());
            }
            let caption = setting_str(settings, "caption");
            let link = setting_str(settings, "linkUrl");
            let link = if link.is_empty() {
                setting_str(settings, "link")
            } else {
                link
            };
            let alt = if caption.is_empty() {
                widget.title.clone()
            } else {
                caption.clone()
            };
            let img = format!(
                "<img src=\"{}\" alt=\"{}\" loading=\"lazy\">",
                escape_html(&image_url),
                escape_html(&alt),
            );
            let img = if link.is_empty() {
                img
            } else {
                format!("<a href=\"{}\">{}</a>", escape_html(&link), img)
            };
            let caption_html = if caption.is_empty() {
                String::new()
            } else {
                format!("<h3>{}</h3>", escape_html(&caption))
            };
            format!("{img}{caption_html}")
        }
        WidgetKind::Text => {
            let text = setting_str(settings, "content");
            let text = if text.is_empty() {
                setting_str(settings, "text")
            } else {
                text
            };
            if text.trim().is_empty() {
                return Ok(String::new());
            }
            format!("<p>{}</p>", escape_html(text.trim()))
        }
        // The Blog widget is the main post loop, rendered by the
        // template — never inside an area. Ad slots stay empty
        // (WORDLESS serves no ads); BloggerRaw and the kinds with
        // no server-side rendering yet render nothing.
        _ => return Ok(String::new()),
    };
    Ok(wrap(body))
}

/// The ticker bar for one section: the latest post titles as links,
/// newest first (10 at most). `running-text` is the header's
/// notification bar; `breakingnews` is the fixed blue bar at the
/// bottom of the page, so it keeps the original `.runningtext` class
/// the skin pins there.
async fn render_ticker(
    db: &dyn Db,
    site_id: i64,
    widget: &WidgetInstance,
    section_id: &str,
) -> Result<String, WordlessError> {
    let posts = list_posts(db, site_id, "publish", "post", 1, 10).await?;
    if posts.posts.is_empty() {
        return Ok(String::new());
    }
    let mut links = Vec::new();
    for post in &posts.posts {
        let url = post_url(db, site_id, post).await?;
        links.push(format!(
            "<a href=\"{}\">{}</a>",
            escape_html(&url),
            escape_html(if post.title.is_empty() {
                "(untitled)"
            } else {
                &post.title
            }),
        ));
    }
    let joined = links.join("<span class=\"wl-ticker-sep\" aria-hidden=\"true\"> · </span>");
    if section_id == "breakingnews" {
        Ok(format!(
            "<div id=\"{}\" class=\"widget widget-html\"><div class=\"runningtext\">{joined}</div></div>",
            escape_html(&widget.id),
        ))
    } else {
        Ok(format!(
            "<div id=\"{}\" class=\"widget widget-html\"><div class=\"wl-running-text\">{joined}</div></div>",
            escape_html(&widget.id),
        ))
    }
}

/// `true` when the content is only HTML comments (ad placeholders).
fn is_html_comment_only(content: &str) -> bool {
    let mut rest = content.trim();
    while let Some(after) = rest.strip_prefix("<!--") {
        match after.find("-->") {
            Some(end) => rest = after[end + 3..].trim(),
            None => return false,
        }
    }
    rest.is_empty()
}

/// Split a LinkList title into its Font Awesome mark (as an inline
/// SVG) and its text: `<i class="fa fa-facebook"></i>Facebook` →
/// (svg, "Facebook"). A title with no `fa-` class renders with no
/// icon; the text is the tag-stripped title.
fn link_list_icon(title: &str) -> (String, String) {
    let network = title
        .split("fa-")
        .nth(1)
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '-').next())
        .unwrap_or("")
        .to_string();
    let text = strip_tags(title).trim().to_string();
    if network.is_empty() {
        return (String::new(), text);
    }
    let svg = social_icon(&network);
    if svg.is_empty() {
        return (String::new(), text);
    }
    (
        format!("<span class=\"fa fa-{network}\">{svg}</span>"),
        text,
    )
}

/// The network name from a LinkList title (`fa-facebook` → Facebook),
/// for the link's accessible name when the visible text is clipped
/// (the footer social circles show the icon only).
fn icon_name(title: &str) -> Option<String> {
    let network = title
        .split("fa-")
        .nth(1)
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_alphanumeric() && c != '-').next())?;
    let name = match network {
        "facebook" => "Facebook",
        "instagram" => "Instagram",
        "twitter" => "Twitter",
        "pinterest" => "Pinterest",
        "linkedin" => "LinkedIn",
        "play" | "youtube" => "YouTube",
        "whatsapp" => "WhatsApp",
        "tiktok" => "TikTok",
        other => return Some(other.to_string()),
    };
    Some(name.to_string())
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// Inline SVG mark for a social network, in `currentColor` (the
/// skin colours the footer circles per network). Facebook, X and
/// WhatsApp reuse the share-row glyphs; Instagram and YouTube are
/// drawn from primitives; Pinterest, LinkedIn and TikTok render as
/// lettermarks — Font Awesome is gone, and no icon font is fetched.
fn social_icon(network: &str) -> String {
    match network {
        "facebook" => "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M24 12.07C24 5.4 18.63 0 12 0S0 5.4 0 12.07C0 18.1 4.39 23.09 10.13 24v-8.44H7.08v-3.49h3.05V9.41c0-3.02 1.79-4.7 4.53-4.7 1.31 0 2.68.24 2.68.24v2.97h-1.51c-1.49 0-1.96.93-1.96 1.89v2.26h3.33l-.53 3.49h-2.8V24C19.61 23.09 24 18.1 24 12.07Z\"/></svg>".to_string(),
        "twitter" | "x" => "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M18.9 1.15h3.68l-8.04 9.19L24 22.85h-7.41l-5.8-7.58-6.64 7.58H.47l8.6-9.83L0 1.15h7.59l5.24 6.93 6.07-6.93Zm-1.29 19.5h2.04L6.49 3.24H4.3l13.31 17.41Z\"/></svg>".to_string(),
        "whatsapp" => "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M17.47 14.38c-.3-.15-1.76-.87-2.03-.97-.27-.1-.47-.15-.67.15-.2.3-.77.97-.94 1.17-.17.2-.35.22-.64.07-.3-.15-1.26-.46-2.39-1.47-.88-.79-1.48-1.76-1.65-2.06-.17-.3-.02-.46.13-.6.13-.14.3-.35.44-.52.15-.17.2-.3.3-.5.1-.2.05-.37-.02-.52-.08-.15-.67-1.62-.92-2.22-.24-.58-.49-.5-.67-.51h-.57c-.2 0-.52.07-.8.37-.27.3-1.04 1.02-1.04 2.5 0 1.47 1.07 2.9 1.22 3.1.15.2 2.11 3.22 5.1 4.51.71.31 1.27.49 1.7.63.72.23 1.37.2 1.88.12.58-.09 1.76-.72 2.01-1.41.25-.7.25-1.29.17-1.41-.07-.13-.27-.2-.57-.35M12.05 21.79h-.01a9.87 9.87 0 0 1-5.03-1.38l-.36-.21-3.74.98 1-3.65-.24-.37a9.86 9.86 0 1 1 8.38 4.63M12.05 0C5.5 0 .16 5.34.16 11.9c0 2.1.55 4.14 1.59 5.95L.06 24l6.3-1.65a11.9 11.9 0 0 0 5.68 1.45h.01c6.55 0 11.89-5.34 11.89-11.9 0-3.18-1.24-6.16-3.48-8.41A11.82 11.82 0 0 0 12.05 0\"/></svg>".to_string(),
        "instagram" => "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" aria-hidden=\"true\"><rect x=\"2\" y=\"2\" width=\"20\" height=\"20\" rx=\"5\"/><circle cx=\"12\" cy=\"12\" r=\"4\"/><circle cx=\"17.5\" cy=\"6.5\" r=\"1\" fill=\"currentColor\" stroke=\"none\"/></svg>".to_string(),
        "play" | "youtube" => "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"currentColor\" aria-hidden=\"true\"><path d=\"M23.5 6.2a3 3 0 0 0-2.1-2.1C19.5 3.5 12 3.5 12 3.5s-7.5 0-9.4.6A3 3 0 0 0 .5 6.2 31 31 0 0 0 0 12a31 31 0 0 0 .5 5.8 3 3 0 0 0 2.1 2.1c1.9.6 9.4.6 9.4.6s7.5 0 9.4-.6a3 3 0 0 0 2.1-2.1A31 31 0 0 0 24 12a31 31 0 0 0-.5-5.8ZM9.6 15.6V8.4L15.8 12l-6.2 3.6Z\"/></svg>".to_string(),
        "pinterest" => lettermark("P"),
        "linkedin" => lettermark("in"),
        "tiktok" => lettermark("♪"),
        _ => String::new(),
    }
}

/// A one- or two-letter mark inside the skin's coloured circle, for
/// networks with no vetted glyph path in the repo.
fn lettermark(text: &str) -> String {
    format!(
        "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" aria-hidden=\"true\"><text x=\"12\" y=\"17\" text-anchor=\"middle\" font-size=\"14\" font-weight=\"700\" fill=\"currentColor\" font-family=\"sans-serif\">{text}</text></svg>"
    )
}

