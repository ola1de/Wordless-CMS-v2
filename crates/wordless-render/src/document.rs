//! WORDLESS v3 document renderer (P1).
//!
//! Renders a v3 document (`04-document-model.md` §1–§3: `{ "version": 3,
//! "blocks": [...] }`) to public HTML. This is the **product** renderer;
//! the golden harness (`tests/golden/render.mjs`) is the test oracle and
//! this module must produce byte-identical output for the same fixture
//! documents — the golden-oracle test in this file compares the two.
//!
//! Detection: a stored `post_content` is a v3 document when it parses as
//! a JSON object whose `version` is exactly `3`. Anything else (v2
//! block-comment HTML, classic HTML, JSON with another version) goes
//! through the legacy [`crate::blocks::render_content`] path, unchanged.
//! A document with `version > 3` is refused at the save boundary
//! (`wordless-cms::document::validate_document`); the renderer never
//! sees one, but if it did it would still take the legacy path rather
//! than guess.
//!
//! Rendering is a pure function of the document + a media resolver
//! (attachment id → public URL). Unknown block types — including the
//! P1 `"raw"` preservation block, which holds v2 unknown-block HTML in
//! `attrs.html` — render as nothing, never dropped from storage
//! (04 §2.1). A block whose media cannot be resolved also renders as
//! nothing (defence in depth: an invalid document is refused at save,
//! so this only fires for media deleted after the save).

use serde_json::Value;

/// `true` when `content` is a v3 document (JSON object, `version: 3`).
pub fn is_v3_document(content: &str) -> bool {
    let trimmed = content.trim_start();
    if !trimmed.starts_with('{') {
        return false;
    }
    match serde_json::from_str::<Value>(trimmed) {
        Ok(Value::Object(map)) => map.get("version").and_then(Value::as_i64) == Some(3),
        _ => false,
    }
}

/// Escape text for HTML interpolation (same five entities as the
/// golden oracle's `escapeHtml`).
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Apply one inline-marker pass over `s`, in the oracle's order within
/// the pass: find the next opening marker, then the next closing marker
/// of the same kind, and wrap the middle. Unmatched markers render
/// literally (04 §2.3). The replacement text is not rescanned within
/// the same pass (same as a global regex replace).
fn marker_pass(s: &str, open: char, close: char, tag: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find(open) {
        let after_open = start + open.len_utf8();
        match rest[after_open..].find(close) {
            Some(rel_end) => {
                let inner = &rest[after_open..after_open + rel_end];
                if inner.is_empty() {
                    // Empty markers (e.g. `**`) are literal: emit the
                    // opener and keep scanning after it.
                    out.push_str(&rest[..after_open]);
                    rest = &rest[after_open..];
                } else {
                    out.push_str(&rest[..start]);
                    out.push_str(&format!("<{tag}>{inner}</{tag}>"));
                    rest = &rest[after_open + rel_end + close.len_utf8()..];
                }
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// Link pass: `[label](url)` where the URL is `https://…`, `http://…`
/// or site-relative starting with `/` (no spaces, no `)`). The label
/// comes from already-escaped text, so it is emitted as-is.
fn link_pass(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let Some(close_bracket) = rest[open + 1..].find(']') else {
            break;
        };
        let label_end = open + 1 + close_bracket;
        let after_label = &rest[label_end + 1..];
        if !after_label.starts_with('(') {
            // Not a link: emit through the `[` and keep scanning.
            out.push_str(&rest[..open + 1]);
            rest = &rest[open + 1..];
            continue;
        }
        let Some(close_paren) = after_label[1..].find(')') else {
            break;
        };
        let url = &after_label[1..1 + close_paren];
        let url_ok = !url.contains(char::is_whitespace)
            && (url.starts_with("https://") || url.starts_with("http://") || url.starts_with('/'));
        if url_ok {
            let label = &rest[open + 1..label_end];
            out.push_str(&rest[..open]);
            out.push_str(&format!("<a href=\"{}\">{label}</a>", escape_html(url)));
            rest = &after_label[1 + close_paren + 1..];
        } else {
            out.push_str(&rest[..open + 1]);
            rest = &rest[open + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// Inline formatting (04 §2.3), in the oracle's order: links, code,
/// bold (`*…*`), italic (`_…_`). Runs on escaped text so a marker can
/// never inject HTML.
pub fn render_inline(text: &str) -> String {
    let escaped = escape_html(text);
    let linked = link_pass(&escaped);
    let coded = marker_pass(&linked, '`', '`', "code");
    let bold = marker_pass(&coded, '*', '*', "strong");
    marker_pass(&bold, '_', '_', "em")
}

fn attrs<'a>(block: &'a Value) -> &'a serde_json::Map<String, Value> {
    block
        .get("attrs")
        .and_then(Value::as_object)
        .map(|m| m as &serde_json::Map<String, Value>)
        .unwrap_or_else(|| {
            // Never reached for a validated document (attrs is always
            // an object); the empty static keeps the renderer total.
            static EMPTY: std::sync::OnceLock<serde_json::Map<String, Value>> =
                std::sync::OnceLock::new();
            EMPTY.get_or_init(serde_json::Map::new)
        })
}

fn attr_str<'a>(block: &'a Value, key: &str) -> &'a str {
    attrs(block)
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn attr_i64(block: &Value, key: &str) -> Option<i64> {
    attrs(block).get(key).and_then(Value::as_i64)
}

fn attr_bool(block: &Value, key: &str) -> bool {
    attrs(block)
        .get(key)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn content_str<'a>(block: &'a Value) -> &'a str {
    block.get("content").and_then(Value::as_str).unwrap_or("")
}

/// Render one block. `media_url` maps an attachment id to its public
/// URL; `None` means the media is gone and the block renders as
/// nothing. Mirrors `renderBlock` in `tests/golden/render.mjs`.
pub fn render_block(block: &Value, media_url: &dyn Fn(i64) -> Option<String>) -> String {
    let block_type = block.get("type").and_then(Value::as_str).unwrap_or("");
    match block_type {
        "paragraph" => {
            let content = content_str(block);
            if content.is_empty() {
                return String::new();
            }
            let align = attr_str(block, "align");
            if !align.is_empty() && align != "left" {
                format!("<p style=\"text-align:{}\">{}</p>", escape_html(align), render_inline(content))
            } else {
                format!("<p>{}</p>", render_inline(content))
            }
        }
        "heading" => {
            let level = attr_i64(block, "level").unwrap_or(2);
            let tag = match level {
                1 => "h1",
                3 => "h3",
                _ => "h2",
            };
            format!("<{tag}>{}</{tag}>", escape_html(content_str(block)), tag = tag)
        }
        "image" => {
            let Some(media_id) = attr_i64(block, "mediaId") else {
                return String::new();
            };
            let Some(src) = media_url(media_id) else {
                return String::new();
            };
            let alt = if attr_bool(block, "decorative") {
                String::new()
            } else {
                escape_html(attr_str(block, "alt"))
            };
            let img = format!(
                "<img src=\"{}\" alt=\"{}\" loading=\"lazy\" decoding=\"async\">",
                escape_html(&src),
                alt
            );
            let fig = match attr_str(block, "link") {
                "" => img,
                link => format!("<a href=\"{}\">{img}</a>", escape_html(link)),
            };
            let caption = content_str(block);
            let cap = if caption.is_empty() {
                String::new()
            } else {
                format!("<figcaption>{}</figcaption>", escape_html(caption))
            };
            format!("<figure>{fig}{cap}</figure>")
        }
        "gallery" => {
            let Some(ids) = attrs(block).get("mediaIds").and_then(Value::as_array) else {
                return String::new();
            };
            let columns = attr_i64(block, "columns").unwrap_or(3);
            let imgs: Vec<String> = ids
                .iter()
                .filter_map(|v| v.as_i64())
                .filter_map(|id| media_url(id))
                .map(|src| {
                    format!(
                        "<img src=\"{}\" alt=\"\" loading=\"lazy\" decoding=\"async\">",
                        escape_html(&src)
                    )
                })
                .collect();
            if imgs.is_empty() {
                return String::new();
            }
            format!(
                "<figure class=\"wl-gallery\" style=\"--wl-gallery-columns:{}\">{}</figure>",
                columns,
                imgs.join("")
            )
        }
        "table" => {
            let Some(rows) = attrs(block).get("rows").and_then(Value::as_array) else {
                return String::new();
            };
            let has_header = attr_bool(block, "hasHeader");
            let mut out = String::from("<table>");
            for (i, row) in rows.iter().enumerate() {
                let Some(cells) = row.as_array() else {
                    continue;
                };
                out.push_str("<tr>");
                for cell in cells {
                    let text = cell.as_str().unwrap_or("");
                    if has_header && i == 0 {
                        out.push_str(&format!("<th>{}</th>", escape_html(text)));
                    } else {
                        out.push_str(&format!("<td>{}</td>", escape_html(text)));
                    }
                }
                out.push_str("</tr>");
            }
            out.push_str("</table>");
            out
        }
        "embed" => {
            // Self-hosting rule (2026-12-05): an embedded video never
            // loads a third-party player on page view. The render is
            // a local card naming the host with a plain link out —
            // no `<iframe>`, no request to YouTube/Vimeo/Dailymotion
            // until the reader chooses to open it. Mirrors the
            // `embed` case in `tests/golden/render.mjs`.
            let provider = attr_str(block, "provider");
            let url = attr_str(block, "url");
            if url.is_empty() {
                return String::new();
            }
            let label = match provider {
                "youtube" => "YouTube",
                "vimeo" => "Vimeo",
                "dailymotion" => "Dailymotion",
                "" => "the original site",
                other => other,
            };
            format!(
                "<div class=\"wl-embed\" data-wl-embed-provider=\"{}\"><p class=\"wl-embed-note\">This video lives on {}. Nothing loads from there until you open it.</p><p><a href=\"{}\" rel=\"noopener\">Watch on {}</a></p></div>",
                escape_html(&provider),
                escape_html(label),
                escape_html(&url),
                escape_html(label)
            )
        }
        "quote" => {
            let cite = attr_str(block, "cite");
            let cite_html = if cite.is_empty() {
                String::new()
            } else {
                format!("<cite>{}</cite>", escape_html(cite))
            };
            format!(
                "<blockquote><p>{}</p>{}</blockquote>",
                render_inline(content_str(block)),
                cite_html
            )
        }
        "list" => {
            let Some(items) = attrs(block).get("items").and_then(Value::as_array) else {
                return String::new();
            };
            let tag = if attr_bool(block, "ordered") { "ol" } else { "ul" };
            let items_html: Vec<String> = items
                .iter()
                .map(|it| format!("<li>{}</li>", render_inline(it.as_str().unwrap_or(""))))
                .collect();
            format!("<{tag}>{}</{tag}>", items_html.join(""))
        }
        "code" => {
            let language = attr_str(block, "language");
            let lang = if language.is_empty() {
                String::new()
            } else {
                format!(" data-language=\"{}\"", escape_html(language))
            };
            format!(
                "<pre><code{}>{}</code></pre>",
                lang,
                escape_html(content_str(block))
            )
        }
        // Unknown types and the "raw" preservation block render as
        // nothing (04 §2.1) — they are never deleted from storage.
        _ => String::new(),
    }
}

/// Render a whole v3 document to HTML: blocks joined with `"\n"`,
/// empty renders dropped. Mirrors `renderDocumentHtml` in the oracle.
pub fn render_document(doc: &Value, media_url: &dyn Fn(i64) -> Option<String>) -> String {
    let Some(blocks) = doc.get("blocks").and_then(Value::as_array) else {
        return String::new();
    };
    blocks
        .iter()
        .map(|b| render_block(b, media_url))
        .filter(|html| !html.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    /// The oracle's media resolver for fixtures: `/media/<id>.jpg`.
    fn fixture_media(id: i64) -> Option<String> {
        Some(format!("/media/{id}.jpg"))
    }

    #[test]
    fn detects_v3_documents_only() {
        assert!(is_v3_document("{\"version\": 3, \"blocks\": []}"));
        assert!(is_v3_document("  \n{\"version\":3,\"blocks\":[]}"));
        assert!(!is_v3_document("{\"version\": 2, \"blocks\": []}"));
        assert!(!is_v3_document("{\"version\": 4, \"blocks\": []}"));
        assert!(!is_v3_document("<!-- wp:paragraph --><p>Hi</p><!-- /wp:paragraph -->"));
        assert!(!is_v3_document("<p>classic</p>"));
        assert!(!is_v3_document("not json"));
        assert!(!is_v3_document(""));
        assert!(!is_v3_document("[{\"version\": 3}]"));
    }

    #[test]
    fn inline_markers_match_the_oracle() {
        assert_eq!(render_inline("plain"), "plain");
        assert_eq!(render_inline("a *bold* b"), "a <strong>bold</strong> b");
        assert_eq!(render_inline("a _it_ b"), "a <em>it</em> b");
        assert_eq!(render_inline("a `code` b"), "a <code>code</code> b");
        assert_eq!(
            render_inline("[label](https://example.com/x)"),
            "<a href=\"https://example.com/x\">label</a>"
        );
        assert_eq!(
            render_inline("[home](/about)"),
            "<a href=\"/about\">home</a>"
        );
        // Unmatched markers render literally.
        assert_eq!(render_inline("a * b"), "a * b");
        assert_eq!(render_inline("a _ b"), "a _ b");
        // Raw HTML is escaped, never injected.
        assert_eq!(
            render_inline("<script>alert(1)</script>"),
            "&lt;script&gt;alert(1)&lt;/script&gt;"
        );
        // A forbidden scheme is not linked by the inline pass (the
        // validator rejects it at save; the renderer stays safe anyway).
        assert_eq!(
            render_inline("[x](javascript:alert(1))"),
            "[x](javascript:alert(1))"
        );
    }

    #[test]
    fn blocks_match_the_oracle() {
        let doc: Value = serde_json::json!({
            "version": 3,
            "blocks": [
                { "id": "b01", "type": "paragraph", "attrs": {}, "content": "Hello *world*." },
                { "id": "b02", "type": "paragraph", "attrs": { "align": "center" }, "content": "Centred." },
                { "id": "b03", "type": "paragraph", "attrs": {}, "content": "" },
                { "id": "b04", "type": "heading", "attrs": { "level": 2 }, "content": "Section" },
                { "id": "b05", "type": "quote", "attrs": { "cite": "Baddo" }, "content": "Quoted _words_." },
                { "id": "b06", "type": "list", "attrs": { "ordered": false, "items": ["One", "Two *bold*"] }, "content": "" },
                { "id": "b07", "type": "code", "attrs": { "language": "rust" }, "content": "fn main() {}" },
                { "id": "b08", "type": "table", "attrs": { "hasHeader": true, "rows": [["Subject", "Score"], ["Maths", "92"]] }, "content": "" },
                { "id": "b09", "type": "embed", "attrs": { "provider": "youtube", "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ" }, "content": "" },
                { "id": "b10", "type": "image", "attrs": { "mediaId": 42, "alt": "Students", "size": "large" }, "content": "Caption" },
                { "id": "b11", "type": "gallery", "attrs": { "mediaIds": [42, 43], "columns": 2 }, "content": "" },
                { "id": "b12", "type": "separator", "attrs": {}, "content": "" },
                { "id": "b13", "type": "raw", "attrs": { "html": "<!-- wp:foo --><p>x</p><!-- /wp:foo -->" }, "content": "" }
            ]
        });
        let html = render_document(&doc, &fixture_media);
        let expected = [
            "<p>Hello <strong>world</strong>.</p>",
            "<p style=\"text-align:center\">Centred.</p>",
            "<h2>Section</h2>",
            "<blockquote><p>Quoted <em>words</em>.</p><cite>Baddo</cite></blockquote>",
            "<ul><li>One</li><li>Two <strong>bold</strong></li></ul>",
            "<pre><code data-language=\"rust\">fn main() {}</code></pre>",
            "<table><tr><th>Subject</th><th>Score</th></tr><tr><td>Maths</td><td>92</td></tr></table>",
            "<div class=\"wl-embed\" data-wl-embed-provider=\"youtube\"><p class=\"wl-embed-note\">This video lives on YouTube. Nothing loads from there until you open it.</p><p><a href=\"https://www.youtube.com/watch?v=dQw4w9WgXcQ\" rel=\"noopener\">Watch on YouTube</a></p></div>",
            "<figure><img src=\"/media/42.jpg\" alt=\"Students\" loading=\"lazy\" decoding=\"async\"><figcaption>Caption</figcaption></figure>",
            "<figure class=\"wl-gallery\" style=\"--wl-gallery-columns:2\"><img src=\"/media/42.jpg\" alt=\"\" loading=\"lazy\" decoding=\"async\"><img src=\"/media/43.jpg\" alt=\"\" loading=\"lazy\" decoding=\"async\"></figure>",
        ]
        .join("\n");
        assert_eq!(html, expected);
    }

    #[test]
    fn missing_media_renders_as_nothing() {
        let doc: Value = serde_json::json!({
            "version": 3,
            "blocks": [
                { "id": "b01", "type": "image", "attrs": { "mediaId": 99, "alt": "Gone" }, "content": "" }
            ]
        });
        let none = |_: i64| None;
        assert_eq!(render_document(&doc, &none), "");
    }

    /// Golden oracle: the Rust renderer must produce the same HTML as
    /// the Node reference renderer for every golden fixture's first
    /// document. Expected outputs live in
    /// `tests/golden/snapshots/<site>-document-rendered.html`, generated
    /// from `tests/golden/render.mjs` (see
    /// `tests/golden/snapshots/CHANGES.md`).
    #[test]
    fn golden_fixture_documents_render_like_the_oracle() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/golden");
        for site in ["blog", "school", "shop", "portfolio"] {
            let fixture: Value = serde_json::from_str(
                &fs::read_to_string(root.join("fixtures").join(format!("{site}.json")))
                    .unwrap_or_else(|e| panic!("read {site} fixture: {e}")),
            )
            .unwrap_or_else(|e| panic!("parse {site} fixture: {e}"));
            let doc = &fixture["documents"][0];
            let actual = render_document(doc, &fixture_media);
            let expected = fs::read_to_string(
                root.join("snapshots").join(format!("{site}-document-rendered.html")),
            )
            .unwrap_or_else(|e| panic!("read {site} rendered snapshot: {e}"));
            assert_eq!(
                actual,
                expected.trim_end_matches('\n'),
                "{site}: Rust document render differs from the golden oracle"
            );
        }
    }
}
