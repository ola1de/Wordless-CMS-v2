//! WORDLESS v3 document validation (P1).
//!
//! Enforces `04-document-model.md` §1–§2 and §7 at the save boundary:
//! a `post_content` that parses as a JSON object with a `version`
//! field is a document and must validate as one; anything else is v2
//! block-comment HTML or classic HTML and passes through untouched.
//! A document is never half-saved: the first failure rejects the
//! whole save, naming the block id and the rule (the error `code` is
//! the contract error code, e.g. `block_second_h1`).
//!
//! Rules summary (contract §7):
//! - `version` 3 → full validation; `version` > 3 →
//!   `document_version_unknown`; `version` 1/2 → read through the v2
//!   parser (no v3 validation — a v2 document is never silently
//!   rewritten).
//! - The P1 `"raw"` preservation block (`{ "type": "raw", "attrs":
//!   { "html": "…" }, "content": "" }`) is the one type outside §2.2:
//!   it holds v2 unknown-block HTML verbatim across the v2 → v3
//!   cutover (see `P1-COMPLETION.md`), renders as nothing (04 §2.1),
//!   and is never created by the editor. Anything else unknown fails
//!   with `block_unknown_type`.

use serde_json::Value;
use wordless_db::Db;
use wordless_kernel::error::WordlessError;

use crate::posts::find_post_by_id;

const MAX_DOCUMENT_CHARS: usize = 1_000_000;
const MAX_BLOCKS: usize = 10_000;
const MAX_BLOCK_CONTENT_CHARS: usize = 100_000;

/// `true` when `content` parses as a JSON object carrying a `version`
/// field — i.e. it claims to be a document, not v2 HTML.
fn document_version(content: &str) -> Option<i64> {
    let trimmed = content.trim_start();
    if !trimmed.starts_with('{') {
        return None;
    }
    match serde_json::from_str::<Value>(trimmed) {
        Ok(Value::Object(map)) => map.get("version").and_then(Value::as_i64),
        _ => None,
    }
}

fn err(code: &str, message: String) -> WordlessError {
    WordlessError::new(code, 400, &message)
}

fn block_err(code: &str, block_id: &str, message: &str) -> WordlessError {
    err(code, format!("Block {block_id}: {message}"))
}

fn is_valid_block_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn has_inline_markers(text: &str) -> bool {
    // A heading must contain no inline formatting markers (04 §2.2).
    // `*`, `_`, backtick, or a `[label](url)` link start.
    text.contains('*') || text.contains('_') || text.contains('`') || text.contains('[')
}

/// Every `[label](url)` in `text` must use an allowed scheme
/// (`https://`, `http://`, or site-relative `/`). `javascript:` and
/// `data:` fail the save (04 §2.3).
fn check_link_schemes(text: &str, block_id: &str) -> Result<(), WordlessError> {
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open + 1..].find(']') else {
            return Ok(());
        };
        let after = &rest[open + 1 + close + 1..];
        if let Some(paren) = after.strip_prefix('(') {
            if let Some(end) = paren.find(')') {
                let url = &paren[..end];
                if url.starts_with("javascript:") || url.starts_with("data:") {
                    return Err(block_err(
                        "block_link_forbidden_scheme",
                        block_id,
                        &format!("link URL uses a forbidden scheme: {url}"),
                    ));
                }
                rest = &paren[end + 1..];
                continue;
            }
        }
        rest = &rest[open + 1..];
    }
    Ok(())
}

async fn validate_media_exists(
    db: &dyn Db,
    site_id: i64,
    id: i64,
    block_id: &str,
) -> Result<(), WordlessError> {
    match find_post_by_id(db, site_id, id).await {
        Ok(Some(p)) if p.post_type == "attachment" => Ok(()),
        Ok(_) => Err(block_err(
            "block_image_unknown_media",
            block_id,
            &format!("media id {id} does not reference an existing media attachment"),
        )),
        Err(e) => Err(e),
    }
}

fn allowed_attrs(block_id: &str, attrs: &serde_json::Map<String, Value>, allowed: &[&str]) -> Result<(), WordlessError> {
    for key in attrs.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(block_err(
                "block_unknown_field",
                block_id,
                &format!("unknown attribute \"{key}\""),
            ));
        }
    }
    Ok(())
}

fn attr_str<'a>(attrs: &'a serde_json::Map<String, Value>, key: &str) -> Option<&'a str> {
    attrs.get(key).and_then(Value::as_str)
}

fn attr_enum(
    block_id: &str,
    attrs: &serde_json::Map<String, Value>,
    key: &str,
    allowed: &[&str],
    code: &str,
) -> Result<(), WordlessError> {
    if let Some(value) = attr_str(attrs, key) {
        if !allowed.contains(&value) {
            return Err(block_err(
                code,
                block_id,
                &format!("\"{key}\" must be one of {}", allowed.join(", ")),
            ));
        }
    }
    Ok(())
}

/// Validate a v3 document's blocks. `content` is the raw stored
/// `post_content`; non-documents pass through unchanged.
pub async fn validate_document(
    db: &dyn Db,
    site_id: i64,
    content: &str,
) -> Result<(), WordlessError> {
    let Some(version) = document_version(content) else {
        return Ok(());
    };
    if version > 3 {
        return Err(err(
            "document_version_unknown",
            format!("Document version {version} is newer than this version of Wordless (3). It is offered read-only as its stored HTML."),
        ));
    }
    if version < 3 {
        // v2 document: read through the v2 block-comment parser, never
        // silently rewritten (04 §1.1).
        return Ok(());
    }
    if content.chars().count() > MAX_DOCUMENT_CHARS {
        return Err(err(
            "document_too_large",
            format!("Document is over the {MAX_DOCUMENT_CHARS}-character limit."),
        ));
    }
    let doc: Value = serde_json::from_str(content.trim_start())
        .map_err(|_| err("document_too_large", "Document JSON does not parse.".to_string()))?;
    let Some(blocks) = doc.get("blocks").and_then(Value::as_array) else {
        return Err(err(
            "block_unknown_field",
            "Document must have a \"blocks\" array.".to_string(),
        ));
    };
    if blocks.len() > MAX_BLOCKS {
        return Err(err(
            "document_too_large",
            format!("Document has more than {MAX_BLOCKS} blocks."),
        ));
    }
    let mut seen_ids: Vec<String> = Vec::new();
    let mut h1_seen = false;
    for (index, block) in blocks.iter().enumerate() {
        let Some(obj) = block.as_object() else {
            return Err(err("block_unknown_field", format!("Block {index} is not an object.")));
        };
        for key in obj.keys() {
            if !["id", "type", "attrs", "content"].contains(&key.as_str()) {
                return Err(err(
                    "block_unknown_field",
                    format!("Block {index} has unknown field \"{key}\"."),
                ));
            }
        }
        let Some(id) = obj.get("id").and_then(Value::as_str) else {
            return Err(err("block_unknown_field", format!("Block {index} has no string \"id\".")));
        };
        if !is_valid_block_id(id) {
            return Err(block_err(
                "block_unknown_field",
                id,
                "\"id\" must be 1–40 characters of [A-Za-z0-9_-].",
            ));
        }
        if seen_ids.contains(&id.to_string()) {
            return Err(err(
                "document_duplicate_block_id",
                format!("Two blocks share id \"{id}\"."),
            ));
        }
        seen_ids.push(id.to_string());
        let Some(block_type) = obj.get("type").and_then(Value::as_str) else {
            return Err(block_err("block_unknown_field", id, "block has no string \"type\""));
        };
        let Some(attrs) = obj.get("attrs").and_then(Value::as_object) else {
            return Err(block_err("block_unknown_field", id, "block has no \"attrs\" object"));
        };
        let Some(content) = obj.get("content").and_then(Value::as_str) else {
            return Err(block_err("block_unknown_field", id, "block has no string \"content\""));
        };
        if content.chars().count() > MAX_BLOCK_CONTENT_CHARS {
            return Err(block_err(
                "document_too_large",
                id,
                &format!("block content is over the {MAX_BLOCK_CONTENT_CHARS}-character limit"),
            ));
        }
        validate_block(db, site_id, id, block_type, attrs, content, index, &mut h1_seen).await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn validate_block(
    db: &dyn Db,
    site_id: i64,
    id: &str,
    block_type: &str,
    attrs: &serde_json::Map<String, Value>,
    content: &str,
    index: usize,
    h1_seen: &mut bool,
) -> Result<(), WordlessError> {
    match block_type {
        "paragraph" => {
            allowed_attrs(id, attrs, &["align"])?;
            attr_enum(id, attrs, "align", &["left", "center", "right", "justify"], "block_unknown_field")?;
            check_link_schemes(content, id)?;
        }
        "heading" => {
            allowed_attrs(id, attrs, &["level"])?;
            let level = attrs.get("level").and_then(Value::as_i64).unwrap_or(-1);
            if ![1, 2, 3].contains(&level) {
                return Err(block_err("block_unknown_field", id, "\"level\" must be 1, 2, or 3"));
            }
            let trimmed = content.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 200 {
                return Err(block_err(
                    "block_unknown_field",
                    id,
                    "heading content must be 1–200 characters",
                ));
            }
            if has_inline_markers(content) {
                return Err(block_err(
                    "block_heading_no_inline",
                    id,
                    "headings cannot contain inline formatting markers",
                ));
            }
            if level == 1 {
                if *h1_seen || index != 0 {
                    return Err(block_err(
                        "block_second_h1",
                        id,
                        "there can be at most one H1, as the first block",
                    ));
                }
                *h1_seen = true;
            }
        }
        "image" => {
            allowed_attrs(id, attrs, &["mediaId", "alt", "size", "align", "link", "decorative"])?;
            let Some(media_id) = attrs.get("mediaId").and_then(Value::as_i64) else {
                return Err(block_err("block_unknown_field", id, "\"mediaId\" is required"));
            };
            validate_media_exists(db, site_id, media_id, id).await?;
            let alt = attr_str(attrs, "alt").unwrap_or("");
            if alt.chars().count() > 200 {
                return Err(block_err("block_unknown_field", id, "\"alt\" must be 0–200 characters"));
            }
            let decorative = attrs.get("decorative").and_then(Value::as_bool).unwrap_or(false);
            if alt.is_empty() && !decorative {
                return Err(block_err(
                    "block_image_alt_missing",
                    id,
                    "an image needs alt text, or \"decorative\": true when it is decorative",
                ));
            }
            attr_enum(id, attrs, "size", &["thumbnail", "medium", "large", "full"], "block_unknown_field")?;
            attr_enum(id, attrs, "align", &["left", "center", "right", "full"], "block_unknown_field")?;
            if let Some(link) = attrs.get("link") {
                if !link.is_null() {
                    let Some(link) = link.as_str() else {
                        return Err(block_err("block_unknown_field", id, "\"link\" must be a URL or null"));
                    };
                    if !(link.starts_with("https://") || link.starts_with('/')) {
                        return Err(block_err(
                            "block_unknown_field",
                            id,
                            "\"link\" must be an https:// URL or a site-relative path",
                        ));
                    }
                }
            }
            if content.chars().count() > 200 {
                return Err(block_err("block_unknown_field", id, "caption must be 0–200 characters"));
            }
        }
        "gallery" => {
            allowed_attrs(id, attrs, &["mediaIds", "columns"])?;
            if !content.is_empty() {
                return Err(block_err("block_unknown_field", id, "a gallery has no caption field"));
            }
            let Some(ids) = attrs.get("mediaIds").and_then(Value::as_array) else {
                return Err(block_err("block_unknown_field", id, "\"mediaIds\" is required"));
            };
            if ids.len() < 2 {
                return Err(block_err(
                    "block_gallery_min_two",
                    id,
                    "a gallery needs at least 2 images (use an image block for one)",
                ));
            }
            if ids.len() > 20 {
                return Err(block_err("block_unknown_field", id, "a gallery holds at most 20 images"));
            }
            let mut seen: Vec<i64> = Vec::new();
            for v in ids {
                let Some(media_id) = v.as_i64() else {
                    return Err(block_err("block_unknown_field", id, "\"mediaIds\" must be integers"));
                };
                if seen.contains(&media_id) {
                    return Err(block_err(
                        "block_gallery_duplicate",
                        id,
                        &format!("media id {media_id} appears twice in the gallery"),
                    ));
                }
                seen.push(media_id);
                validate_media_exists(db, site_id, media_id, id).await?;
            }
            if let Some(columns) = attrs.get("columns").and_then(Value::as_i64) {
                if ![2, 3, 4].contains(&columns) {
                    return Err(block_err("block_unknown_field", id, "\"columns\" must be 2, 3, or 4"));
                }
            }
        }
        "table" => {
            allowed_attrs(id, attrs, &["hasHeader", "rows"])?;
            if !content.is_empty() {
                return Err(block_err("block_unknown_field", id, "table data lives in \"rows\", not content"));
            }
            let Some(rows) = attrs.get("rows").and_then(Value::as_array) else {
                return Err(block_err("block_unknown_field", id, "\"rows\" is required"));
            };
            if rows.is_empty() || rows.len() > 200 {
                return Err(block_err("block_unknown_field", id, "\"rows\" must hold 1–200 rows"));
            }
            let mut width: Option<usize> = None;
            for row in rows {
                let Some(cells) = row.as_array() else {
                    return Err(block_err("block_table_ragged", id, "every row must be an array of cells"));
                };
                if cells.is_empty() || cells.len() > 12 {
                    return Err(block_err("block_table_ragged", id, "every row must hold 1–12 cells"));
                }
                match width {
                    None => width = Some(cells.len()),
                    Some(w) if w != cells.len() => {
                        return Err(block_err(
                            "block_table_ragged",
                            id,
                            "every row must have the same number of cells",
                        ));
                    }
                    _ => {}
                }
                for cell in cells {
                    let Some(text) = cell.as_str() else {
                        return Err(block_err("block_table_ragged", id, "table cells must be strings"));
                    };
                    if text.chars().count() > 500 {
                        return Err(block_err("block_table_ragged", id, "a table cell holds at most 500 characters"));
                    }
                }
            }
        }
        "embed" => {
            allowed_attrs(id, attrs, &["provider", "url"])?;
            if !content.is_empty() {
                return Err(block_err("block_unknown_field", id, "an embed has no content field"));
            }
            let provider = attr_str(attrs, "provider").unwrap_or("");
            if !["youtube", "vimeo", "dailymotion"].contains(&provider) {
                return Err(block_err(
                    "block_embed_provider",
                    id,
                    "\"provider\" must be youtube, vimeo, or dailymotion",
                ));
            }
            let url = attr_str(attrs, "url").unwrap_or("");
            if !url.starts_with("https://") {
                return Err(block_err("block_embed_url", id, "\"url\" must be an https:// URL"));
            }
            let host_ok = match provider {
                "youtube" => url.contains("youtube.com") || url.contains("youtu.be"),
                "vimeo" => url.contains("vimeo.com"),
                "dailymotion" => url.contains("dailymotion.com"),
                _ => false,
            };
            if !host_ok {
                return Err(block_err(
                    "block_embed_url",
                    id,
                    &format!("\"url\" host does not match provider \"{provider}\""),
                ));
            }
        }
        "quote" => {
            allowed_attrs(id, attrs, &["cite"])?;
            if content.is_empty() || content.chars().count() > 5_000 {
                return Err(block_err(
                    "block_unknown_field",
                    id,
                    "quote content must be 1–5,000 characters",
                ));
            }
            if let Some(cite) = attr_str(attrs, "cite") {
                if cite.chars().count() > 200 {
                    return Err(block_err("block_unknown_field", id, "\"cite\" must be 0–200 characters"));
                }
            }
        }
        "list" => {
            allowed_attrs(id, attrs, &["ordered", "items"])?;
            if !content.is_empty() {
                return Err(block_err("block_unknown_field", id, "list items live in \"items\", not content"));
            }
            let Some(items) = attrs.get("items").and_then(Value::as_array) else {
                return Err(block_err("block_unknown_field", id, "\"items\" is required"));
            };
            if items.is_empty() || items.len() > 500 {
                return Err(block_err("block_unknown_field", id, "\"items\" must hold 1–500 items"));
            }
            for item in items {
                let Some(text) = item.as_str() else {
                    return Err(block_err(
                        "block_list_no_nesting",
                        id,
                        "list items must be strings (no nested lists in v3.0)",
                    ));
                };
                if text.chars().count() > 500 {
                    return Err(block_err(
                        "block_unknown_field",
                        id,
                        "a list item holds at most 500 characters",
                    ));
                }
                check_link_schemes(text, id)?;
            }
        }
        "code" => {
            allowed_attrs(id, attrs, &["language"])?;
            if content.is_empty() || content.chars().count() > 50_000 {
                return Err(block_err(
                    "block_unknown_field",
                    id,
                    "code content must be 1–50,000 characters",
                ));
            }
            if let Some(language) = attr_str(attrs, "language") {
                let ok = language.len() <= 20
                    && language
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+#-".contains(c));
                if !ok {
                    return Err(block_err(
                        "block_unknown_field",
                        id,
                        "\"language\" must match ^[a-z0-9+#-]{0,20}$",
                    ));
                }
            }
        }
        // P1 preservation block: v2 unknown-block HTML kept verbatim
        // across the cutover. Never created by the editor, renders as
        // nothing, never dropped (04 §2.1). Ratified as a contract
        // block in P2 (04 §2.2 "raw").
        "raw" => {
            allowed_attrs(id, attrs, &["html"])?;
            if !content.is_empty() {
                return Err(block_err("block_unknown_field", id, "a raw block keeps its HTML in attrs.html"));
            }
            match attrs.get("html") {
                Some(Value::String(html)) if html.chars().count() <= MAX_BLOCK_CONTENT_CHARS => {}
                Some(Value::String(_)) => {
                    return Err(block_err(
                        "document_too_large",
                        id,
                        &format!("a raw block's attrs.html is over the {MAX_BLOCK_CONTENT_CHARS}-character limit"),
                    ));
                }
                _ => {
                    return Err(block_err(
                        "block_unknown_field",
                        id,
                        "a raw block needs \"html\" in attrs",
                    ));
                }
            }
        }
        other => {
            return Err(block_err(
                "block_unknown_type",
                id,
                &format!("unknown block type \"{other}\""),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_db::TestDb;
    use futures_executor::block_on;

    fn run<T>(f: impl std::future::Future<Output = T>) -> T {
        block_on(f)
    }

    fn valid_doc() -> String {
        serde_json::json!({
            "version": 3,
            "blocks": [
                { "id": "b01", "type": "paragraph", "attrs": {}, "content": "Hello *world*." },
                { "id": "b02", "type": "heading", "attrs": { "level": 2 }, "content": "Section" },
                { "id": "b03", "type": "quote", "attrs": { "cite": "Baddo" }, "content": "Quoted." },
                { "id": "b04", "type": "list", "attrs": { "ordered": false, "items": ["One", "Two"] }, "content": "" }
            ]
        })
        .to_string()
    }

    #[test]
    fn non_documents_pass_through() {
        let db = TestDb::new();
        for content in [
            "<!-- wp:paragraph --><p>Hi</p><!-- /wp:paragraph -->",
            "<p>classic</p>",
            "",
            "{\"version\": 2, \"blocks\": []}",
            "{\"not\": \"a document\"}",
        ] {
            assert!(run(validate_document(&db, 1, content)).is_ok(), "{content}");
        }
    }

    #[test]
    fn valid_v3_document_passes() {
        let db = TestDb::new();
        assert!(run(validate_document(&db, 1, &valid_doc())).is_ok());
    }

    #[test]
    fn unknown_version_fails_with_contract_code() {
        let db = TestDb::new();
        let err = run(validate_document(&db, 1, "{\"version\": 4, \"blocks\": []}")).unwrap_err();
        assert_eq!(err.code, "document_version_unknown");
    }

    #[test]
    fn duplicate_ids_and_second_h1_fail() {
        let db = TestDb::new();
        let dup = serde_json::json!({
            "version": 3,
            "blocks": [
                { "id": "b01", "type": "paragraph", "attrs": {}, "content": "a" },
                { "id": "b01", "type": "paragraph", "attrs": {}, "content": "b" }
            ]
        })
        .to_string();
        assert_eq!(
            run(validate_document(&db, 1, &dup)).unwrap_err().code,
            "document_duplicate_block_id"
        );
        let two_h1 = serde_json::json!({
            "version": 3,
            "blocks": [
                { "id": "b01", "type": "heading", "attrs": { "level": 1 }, "content": "Title" },
                { "id": "b02", "type": "heading", "attrs": { "level": 1 }, "content": "Again" }
            ]
        })
        .to_string();
        assert_eq!(
            run(validate_document(&db, 1, &two_h1)).unwrap_err().code,
            "block_second_h1"
        );
    }

    #[test]
    fn heading_inline_markers_and_forbidden_links_fail() {
        let db = TestDb::new();
        let bad_heading = serde_json::json!({
            "version": 3,
            "blocks": [
                { "id": "b01", "type": "heading", "attrs": { "level": 2 }, "content": "A *bold* heading" }
            ]
        })
        .to_string();
        assert_eq!(
            run(validate_document(&db, 1, &bad_heading)).unwrap_err().code,
            "block_heading_no_inline"
        );
        let bad_link = serde_json::json!({
            "version": 3,
            "blocks": [
                { "id": "b01", "type": "paragraph", "attrs": {}, "content": "Click [x](javascript:alert(1))" }
            ]
        })
        .to_string();
        assert_eq!(
            run(validate_document(&db, 1, &bad_link)).unwrap_err().code,
            "block_link_forbidden_scheme"
        );
    }

    #[test]
    fn unknown_type_field_and_ragged_table_fail() {
        let db = TestDb::new();
        let unknown = serde_json::json!({
            "version": 3,
            "blocks": [{ "id": "b01", "type": "button", "attrs": {}, "content": "" }]
        })
        .to_string();
        assert_eq!(
            run(validate_document(&db, 1, &unknown)).unwrap_err().code,
            "block_unknown_type"
        );
        let extra = serde_json::json!({
            "version": 3,
            "blocks": [{ "id": "b01", "type": "paragraph", "attrs": {}, "content": "", "extra": 1 }]
        })
        .to_string();
        assert_eq!(
            run(validate_document(&db, 1, &extra)).unwrap_err().code,
            "block_unknown_field"
        );
        let ragged = serde_json::json!({
            "version": 3,
            "blocks": [{ "id": "b01", "type": "table", "attrs": { "rows": [["a", "b"], ["c"]] }, "content": "" }]
        })
        .to_string();
        assert_eq!(
            run(validate_document(&db, 1, &ragged)).unwrap_err().code,
            "block_table_ragged"
        );
    }

    #[test]
    fn raw_preservation_block_passes_but_is_never_created_by_validation() {
        let db = TestDb::new();
        let raw = serde_json::json!({
            "version": 3,
            "blocks": [
                { "id": "b01", "type": "paragraph", "attrs": {}, "content": "Kept." },
                { "id": "b02", "type": "raw", "attrs": { "html": "<!-- wp:foo --><p>x</p><!-- /wp:foo -->" }, "content": "" }
            ]
        })
        .to_string();
        assert!(run(validate_document(&db, 1, &raw)).is_ok());
    }

    #[test]
    fn image_block_needs_existing_media_and_alt() {
        let db = TestDb::new();
        let missing = serde_json::json!({
            "version": 3,
            "blocks": [{ "id": "b01", "type": "image", "attrs": { "mediaId": 4242, "alt": "x" }, "content": "" }]
        })
        .to_string();
        assert_eq!(
            run(validate_document(&db, 1, &missing)).unwrap_err().code,
            "block_image_unknown_media"
        );
        // A real attachment id, so the media check passes and the alt
        // rule is the one that fires.
        let media = run(crate::posts::create_post(
            &db,
            1,
            crate::posts::CreatePostInput {
                title: "pic.png".to_string(),
                author_id: 1,
                post_type: Some("attachment".to_string()),
                mime_type: Some("image/png".to_string()),
                ..Default::default()
            },
        ))
        .unwrap();
        let no_alt = serde_json::json!({
            "version": 3,
            "blocks": [{ "id": "b01", "type": "image", "attrs": { "mediaId": media.id, "alt": "" }, "content": "" }]
        })
        .to_string();
        assert_eq!(
            run(validate_document(&db, 1, &no_alt)).unwrap_err().code,
            "block_image_alt_missing"
        );
        let decorative_ok = serde_json::json!({
            "version": 3,
            "blocks": [{ "id": "b01", "type": "image", "attrs": { "mediaId": media.id, "alt": "", "decorative": true }, "content": "" }]
        })
        .to_string();
        assert!(run(validate_document(&db, 1, &decorative_ok)).is_ok());
    }

    #[test]
    fn create_post_rejects_invalid_document_and_accepts_valid_one() {
        use crate::posts::{create_post, CreatePostInput};
        let db = TestDb::new();
        let bad = serde_json::json!({
            "version": 3,
            "blocks": [{ "id": "b01", "type": "heading", "attrs": { "level": 1 }, "content": "T" },
                       { "id": "b02", "type": "heading", "attrs": { "level": 1 }, "content": "T2" }]
        })
        .to_string();
        let err = run(create_post(
            &db,
            1,
            CreatePostInput {
                title: "Bad doc".to_string(),
                content: Some(bad),
                author_id: 1,
                ..Default::default()
            },
        ))
        .unwrap_err();
        assert_eq!(err.code, "block_second_h1");
        let ok_post = run(create_post(
            &db,
            1,
            CreatePostInput {
                title: "Good doc".to_string(),
                content: Some(valid_doc()),
                author_id: 1,
                ..Default::default()
            },
        ))
        .unwrap();
        assert_eq!(ok_post.title, "Good doc");
        // v2 block-comment HTML still saves unchanged (no v3 validation).
        let legacy = run(create_post(
            &db,
            1,
            CreatePostInput {
                title: "Legacy".to_string(),
                content: Some("<!-- wp:paragraph --><p>Hi</p><!-- /wp:paragraph -->".to_string()),
                author_id: 1,
                ..Default::default()
            },
        ))
        .unwrap();
        assert!(legacy.content.contains("wp:paragraph"));
    }

    #[test]
    fn embed_provider_and_gallery_rules() {
        let db = TestDb::new();
        let bad_provider = serde_json::json!({
            "version": 3,
            "blocks": [{ "id": "b01", "type": "embed", "attrs": { "provider": "tiktok", "url": "https://www.tiktok.com/@x/video/1" }, "content": "" }]
        })
        .to_string();
        assert_eq!(
            run(validate_document(&db, 1, &bad_provider)).unwrap_err().code,
            "block_embed_provider"
        );
        let one_image_gallery = serde_json::json!({
            "version": 3,
            "blocks": [{ "id": "b01", "type": "gallery", "attrs": { "mediaIds": [1] }, "content": "" }]
        })
        .to_string();
        assert_eq!(
            run(validate_document(&db, 1, &one_image_gallery)).unwrap_err().code,
            "block_gallery_min_two"
        );
    }
}
