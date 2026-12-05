//! How a poll reaches a page: the placeholder every renderer emits,
//! and the shortcode that expands into it.
//!
//! A poll is data (question, options, counts) that lives in the
//! database, but content rendering is pure — `render_content` has
//! no database. So every surface renders the same small placeholder
//! first, and the site's client script (`/wl-client.js`) fills it
//! in: it fetches the poll, shows the vote form or the results, and
//! posts the vote without a page reload. When the plugin is inactive
//! (or the poll is gone, or the visitor is offline) the fetch fails
//! and the script swaps the placeholder for a plain note — the page
//! itself never breaks.
//!
//! The placeholder is deliberately boring: a `div` with the poll id
//! in a `data-poll-id` attribute and one honest line while it loads.
//! It carries no question text (that comes from the API, so an
//! edited question never leaves a stale copy in a cached page) and
//! no inline script (public pages carry no inline `<script>`).

use serde_json::Value;

/// The shortcode form: `[poll id="12"]` in any post or page.
pub const POLL_SHORTCODE: &str = "[poll id=\"...\"]";

/// The placeholder HTML for one poll. `poll_id` is a number, so
/// there is nothing to escape; anything else is refused by the
/// callers (a bad id renders nothing, never a broken block).
pub fn poll_placeholder_html(poll_id: i64) -> String {
    format!(
        "<div class=\"wl-poll\" data-wl-poll data-poll-id=\"{poll_id}\" role=\"group\" aria-label=\"Poll\">\
         <p class=\"wl-poll-note\">Poll loading — please wait a moment.</p></div>"
    )
}

/// The plain note shown when a poll cannot load (plugin inactive,
/// poll deleted, network down). Same words everywhere: the page
/// editor, the public page, and the client script.
pub const POLL_UNAVAILABLE_NOTE: &str = "This poll is not available right now.";

pub fn poll_unavailable_html() -> String {
    format!("<p class=\"wl-poll-note\">{POLL_UNAVAILABLE_NOTE}</p>")
}

/// Read a poll id out of a settings value: a JSON number, a numeric
/// string (`"12"` — what the Builder stores), or an object with a
/// `pollId` key (the Writer block attrs). Anything else is `None`.
pub fn poll_id_from_value(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64().filter(|id| *id > 0),
        Value::String(s) => s.trim().parse::<i64>().ok().filter(|id| *id > 0),
        Value::Object(map) => map.get("pollId").and_then(poll_id_from_value),
        _ => None,
    }
}

/// Expand `[poll id="12"]` shortcodes in stored content into the
/// placeholder. Runs before block parsing, so a shortcode on its own
/// line becomes a freeform block and renders as the placeholder.
/// A shortcode with no id, or a non-numeric id, is left untouched
/// (the author sees exactly what they typed, and the page never
/// breaks on a typo).
pub fn expand_poll_shortcodes(content: &str) -> String {
    if !content.contains("[poll") {
        return content.to_string();
    }
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(start) = rest.find("[poll") {
        let after = &rest[start + 5..];
        match scan_shortcode(after) {
            Some((id, consumed)) => {
                out.push_str(&rest[..start]);
                out.push_str(&poll_placeholder_html(id));
                rest = &after[consumed..];
            }
            None => {
                // Not a poll shortcode (or a broken one): keep the
                // text and move past `[poll` so we never loop.
                out.push_str(&rest[..start + 5]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Scan the text after `[poll` for ` id="12"]` (double or single
/// quotes) and return `(id, bytes_consumed_after_"[poll")`.
/// Accepts `id = "12"` with spaces around `=`; nothing else.
fn scan_shortcode(after: &str) -> Option<(i64, usize)> {
    let bytes = after.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if !after[i..].starts_with("id") {
        return None;
    }
    i += 2;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b'=' {
        return None;
    }
    i += 1;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || (bytes[i] != b'"' && bytes[i] != b'\'') {
        return None;
    }
    let quote = bytes[i];
    i += 1;
    let num_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == num_start {
        return None;
    }
    let id: i64 = after[num_start..i].parse().ok()?;
    if id <= 0 {
        return None;
    }
    if i >= bytes.len() || bytes[i] != quote {
        return None;
    }
    i += 1;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b']' {
        return None;
    }
    Some((id, i + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn placeholder_carries_the_id_and_a_plain_line() {
        let html = poll_placeholder_html(12);
        assert!(html.contains("data-poll-id=\"12\""));
        assert!(html.contains("data-wl-poll"));
        assert!(html.contains("Poll loading"));
        assert!(!html.contains("<script"));
    }

    #[test]
    fn shortcode_expands_and_bad_forms_stay_put() {
        let content = "Before\n[poll id=\"12\"]\nAfter";
        let out = expand_poll_shortcodes(content);
        assert!(out.contains("data-poll-id=\"12\""));
        assert!(out.contains("Before"));
        assert!(out.contains("After"));
        // Single quotes and spaces around `=` work too.
        assert!(expand_poll_shortcodes("[poll id='7']").contains("data-poll-id=\"7\""));
        assert!(expand_poll_shortcodes("[poll id = \"9\" ]").contains("data-poll-id=\"9\""));
        // Broken forms are left exactly as typed.
        assert_eq!(expand_poll_shortcodes("[poll]"), "[poll]");
        assert_eq!(expand_poll_shortcodes("[poll id=\"abc\"]"), "[poll id=\"abc\"]");
        assert_eq!(expand_poll_shortcodes("[poll id=12]"), "[poll id=12]");
        assert_eq!(expand_poll_shortcodes("[poll id=\"0\"]"), "[poll id=\"0\"]");
        assert_eq!(expand_poll_shortcodes("no shortcode here"), "no shortcode here");
        // Two shortcodes in one post both expand.
        let two = expand_poll_shortcodes("[poll id=\"1\"] and [poll id=\"2\"]");
        assert!(two.contains("data-poll-id=\"1\"") && two.contains("data-poll-id=\"2\""));
    }

    #[test]
    fn poll_id_reads_numbers_strings_and_attrs() {
        assert_eq!(poll_id_from_value(&json!(12)), Some(12));
        assert_eq!(poll_id_from_value(&json!("12")), Some(12));
        assert_eq!(poll_id_from_value(&json!({"pollId": 5})), Some(5));
        assert_eq!(poll_id_from_value(&json!({"pollId": "8"})), Some(8));
        assert_eq!(poll_id_from_value(&json!("abc")), None);
        assert_eq!(poll_id_from_value(&json!(0)), None);
        assert_eq!(poll_id_from_value(&json!(-3)), None);
        assert_eq!(poll_id_from_value(&json!(null)), None);
    }
}
