//! Recording one view (`wl_analytics_views`, migration 0025).
//!
//! What is stored: the path (query string stripped), the post id
//! when the worker knows it, the referrer **host only** (never the
//! full referrer URL — it can carry search terms and tokens), and
//! the day. What is never stored: IP address, user-agent, cookie,
//! fingerprint. A view is one row; aggregation happens on read.

use wordless_db::{Db, Param};
use wordless_kernel::error::WordlessError;

/// The host part of a `Referer` header value, lowercased, or `""`
/// when there is none / it is not a URL / it is the site itself
/// (internal navigation is not a referrer). The full URL is never
/// kept: it can carry query strings with search terms or tokens.
pub fn extract_referrer_host(referrer: Option<&str>, own_host: &str) -> String {
    let Some(raw) = referrer.map(str::trim).filter(|s| !s.is_empty()) else {
        return String::new();
    };
    let without_scheme = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))
        .unwrap_or(raw);
    let host = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split('@')
        .next_back()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    // A host is letters, digits, dots and hyphens only — anything
    // else is not a referrer host, it is junk (or an injection
    // attempt), and is dropped rather than stored.
    if host.is_empty()
        || host == own_host.to_ascii_lowercase()
        || !host
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
    {
        return String::new();
    }
    host
}

/// Record one public page view. Best-effort by design: the caller
/// (the worker entry) swallows the error — analytics must never
/// break a public page. `day` is `YYYY-MM-DD` (UTC) and `now_iso`
/// the full UTC ISO time; both come from the caller so tests control
/// the clock. Paths longer than 512 chars are truncated (a path is
/// a path, not a log line).
pub async fn record_view(
    db: &dyn Db,
    site_id: i64,
    path: &str,
    post_id: Option<i64>,
    referrer: Option<&str>,
    own_host: &str,
    day: &str,
    now_iso: &str,
) -> Result<(), WordlessError> {
    let clean_path = path.split(['?', '#']).next().unwrap_or(path);
    let clean_path = if clean_path.is_empty() { "/" } else { clean_path };
    let clean_path: String = clean_path.chars().take(512).collect();
    let host = extract_referrer_host(referrer, own_host);
    db.prepare(
        "INSERT INTO wl_analytics_views (site_id, path, post_id, referrer_host, day, created_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(vec![
        Param::Integer(site_id),
        Param::Text(clean_path),
        match post_id {
            Some(id) => Param::Integer(id),
            None => Param::Null,
        },
        Param::Text(host),
        Param::Text(day.to_string()),
        Param::Text(now_iso.to_string()),
    ])
    .run()
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{block_on, count_views, TestDb};

    #[test]
    fn referrer_host_keeps_host_only() {
        assert_eq!(
            extract_referrer_host(Some("https://www.google.com/search?q=wordless"), "example.com"),
            "www.google.com"
        );
        assert_eq!(
            extract_referrer_host(Some("https://example.com/some/post"), "example.com"),
            ""
        );
        assert_eq!(extract_referrer_host(None, "example.com"), "");
        assert_eq!(extract_referrer_host(Some("not a url"), "example.com"), "");
        assert_eq!(
            extract_referrer_host(Some("https://sub.example.com:8080/x"), "example.com"),
            "sub.example.com"
        );
    }

    #[test]
    fn record_strips_query_and_stores_day() {
        let db = TestDb::new();
        block_on(record_view(
            &db, 1, "/hello-world?utm_source=x", Some(9),
            Some("https://t.co/abc"), "mysite.com",
            "2026-12-04", "2026-12-04T13:00:00.000Z",
        ))
        .unwrap();
        assert_eq!(block_on(count_views(&db, 1)).unwrap(), 1);
        let row = block_on(db.query_one(
            "SELECT path, post_id, referrer_host, day FROM wl_analytics_views LIMIT 1", &[],
        ))
        .unwrap()
        .unwrap();
        assert_eq!(row.get("path").unwrap().as_str().unwrap(), "/hello-world");
        assert_eq!(row.get("post_id").unwrap().as_i64().unwrap(), 9);
        assert_eq!(row.get("referrer_host").unwrap().as_str().unwrap(), "t.co");
        assert_eq!(row.get("day").unwrap().as_str().unwrap(), "2026-12-04");
    }
}
