//! Dashboard aggregates (read side of `wl_analytics_views`).
//!
//! All numbers come from the stored rows — nothing is invented.
//! Titles are resolved from the data at read time: a post path
//! (`/<slug>`) resolves to the post title, a product path
//! (`/shop/<slug>`) to the product name, `/` to "Home". A path that
//! resolves to nothing shows as the path itself, never as a made-up
//! title.

use serde::Serialize;
use wordless_db::row::{row_int, row_text};
use wordless_db::{Db, Param};
use wordless_kernel::error::WordlessError;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopPath {
    pub path: String,
    pub title: String,
    pub views: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopReferrer {
    pub host: String,
    pub views: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyPoint {
    pub day: String,
    pub views: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Views in the requested range (inclusive of `from_day`).
    pub total_views: i64,
    /// Views today (the `today` the caller passed in).
    pub views_today: i64,
    /// The requested range in days (clamped to 1–90), echoed so the
    /// dashboard can label the period without re-deriving it.
    pub days: i64,
    /// One point per day in the range, oldest first, including
    /// zero-view days (a gap in the chart is a real zero, not
    /// missing data).
    pub daily: Vec<DailyPoint>,
    /// Most-viewed paths, with resolved titles.
    pub top_paths: Vec<TopPath>,
    /// Most-viewed posts (paths that resolve to a post), by views.
    pub top_posts: Vec<TopPath>,
    /// Most-viewed products (paths under `/shop/`), by views.
    pub top_products: Vec<TopPath>,
    /// Where readers came from (referrer host only), direct traffic
    /// excluded — it is not a referrer.
    pub top_referrers: Vec<TopReferrer>,
}

/// Resolve a display title for a path: post title, product name,
/// "Home", or the path itself. Best-effort — a failed lookup falls
/// back to the path, never to an error.
async fn resolve_title(db: &dyn Db, site_id: i64, path: &str) -> String {
    if path == "/" {
        return "Home".to_string();
    }
    let slug = path.trim_matches('/').split('/').next_back().unwrap_or("");
    if slug.is_empty() {
        return path.to_string();
    }
    if path.starts_with("/shop/") {
        if let Ok(Some(row)) = db
            .prepare("SELECT name FROM wl_products WHERE slug = ? LIMIT 1")
            .bind(vec![Param::Text(slug.to_string())])
            .first()
            .await
        {
            let name = row_text(&row, "name");
            if !name.is_empty() {
                return name;
            }
        }
        return path.to_string();
    }
    if let Ok(Some(row)) = db
        .prepare("SELECT post_title FROM wp_posts WHERE post_name = ? AND post_status = 'publish' AND site_id = ? LIMIT 1")
        .bind(vec![Param::Text(slug.to_string()), Param::Integer(site_id)])
        .first()
        .await
    {
        let title = row_text(&row, "post_title");
        if !title.is_empty() {
            return title;
        }
    }
    path.to_string()
}

/// Summarise a site's views for the `days` ending on `today`
/// (`YYYY-MM-DD`, UTC). `days` is clamped to 1–90.
pub async fn summary(db: &dyn Db, site_id: i64, days: i64, today: &str) -> Result<Summary, WordlessError> {
    let days = days.clamp(1, 90);
    // Day arithmetic in SQL would need date functions; the range is
    // small (<= 90 days), so filter on the stored `day` text with a
    // lower bound computed from `today` in Rust. `today` is trusted
    // (the worker passes the real date); a malformed value yields an
    // empty range, never a crash.
    let from_day = shift_day(today, -(days - 1));
    let total_views = count_views(db, site_id, Some(&from_day), None).await?;
    let views_today = count_views(db, site_id, Some(today), Some(today)).await?;

    // Daily series, oldest first, zero-filled.
    let mut daily = Vec::new();
    let mut counts: Vec<(String, i64)> = Vec::new();
    let rows = db
        .prepare("SELECT day, COUNT(*) AS views FROM wl_analytics_views WHERE site_id = ? AND day >= ? AND day <= ? GROUP BY day ORDER BY day ASC")
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(from_day.clone()),
            Param::Text(today.to_string()),
        ])
        .all()
        .await?;
    for r in &rows {
        counts.push((row_text(r, "day"), row_int(r, "views")));
    }
    for i in 0..days {
        let day = shift_day(today, -(days - 1 - i));
        let views = counts.iter().find(|(d, _)| *d == day).map(|(_, v)| *v).unwrap_or(0);
        daily.push(DailyPoint { day, views });
    }

    // Top paths.
    let rows = db
        .prepare("SELECT path, COUNT(*) AS views FROM wl_analytics_views WHERE site_id = ? AND day >= ? AND day <= ? GROUP BY path ORDER BY views DESC, path ASC LIMIT 10")
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(from_day.clone()),
            Param::Text(today.to_string()),
        ])
        .all()
        .await?;
    let mut top_paths = Vec::new();
    for r in &rows {
        let path = row_text(r, "path");
        let views = row_int(r, "views");
        let title = resolve_title(db, site_id, &path).await;
        top_paths.push(TopPath { path, title, views });
    }
    let top_posts: Vec<TopPath> = top_paths
        .iter()
        .filter(|p| p.path != "/" && !p.path.starts_with("/shop/") && p.title != p.path)
        .cloned()
        .take(5)
        .collect();
    let top_products: Vec<TopPath> = top_paths
        .iter()
        .filter(|p| p.path.starts_with("/shop/"))
        .cloned()
        .take(5)
        .collect();

    // Top referrers (direct traffic — empty host — excluded).
    let rows = db
        .prepare("SELECT referrer_host, COUNT(*) AS views FROM wl_analytics_views WHERE site_id = ? AND day >= ? AND day <= ? AND referrer_host <> '' GROUP BY referrer_host ORDER BY views DESC, referrer_host ASC LIMIT 10")
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(from_day),
            Param::Text(today.to_string()),
        ])
        .all()
        .await?;
    let top_referrers = rows
        .iter()
        .map(|r| TopReferrer {
            host: row_text(r, "referrer_host"),
            views: row_int(r, "views"),
        })
        .collect();

    Ok(Summary {
        total_views,
        views_today,
        days,
        daily,
        top_paths,
        top_posts,
        top_products,
        top_referrers,
    })
}

async fn count_views(
    db: &dyn Db,
    site_id: i64,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<i64, WordlessError> {
    let (sql, params) = match (from, to) {
        (Some(f), Some(t)) => (
            "SELECT COUNT(*) AS total FROM wl_analytics_views WHERE site_id = ? AND day >= ? AND day <= ?",
            vec![Param::Integer(site_id), Param::Text(f.to_string()), Param::Text(t.to_string())],
        ),
        (Some(f), None) => (
            "SELECT COUNT(*) AS total FROM wl_analytics_views WHERE site_id = ? AND day >= ?",
            vec![Param::Integer(site_id), Param::Text(f.to_string())],
        ),
        _ => (
            "SELECT COUNT(*) AS total FROM wl_analytics_views WHERE site_id = ?",
            vec![Param::Integer(site_id)],
        ),
    };
    let row = db.prepare(sql).bind(params).first().await?;
    Ok(row.as_ref().map(|r| row_int(r, "total")).unwrap_or(0))
}

/// Shift a `YYYY-MM-DD` date by `delta` days (civil-date arithmetic
/// without a date library — the same approach as the kernel's time
/// helpers). Out-of-range input returns the input unchanged.
pub fn shift_day(day: &str, delta: i64) -> String {
    let parts: Vec<&str> = day.split('-').collect();
    if parts.len() != 3 {
        return day.to_string();
    }
    let (Ok(y), Ok(m), Ok(d)) = (
        parts[0].parse::<i64>(),
        parts[1].parse::<i64>(),
        parts[2].parse::<i64>(),
    ) else {
        return day.to_string();
    };
    let days = days_from_civil(y, m, d) + delta;
    let (y2, m2, d2) = civil_from_days(days);
    format!("{y2:04}-{m2:02}-{d2:02}")
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::record_view;
    use crate::test_support::{block_on, TestDb};

    fn seed(db: &TestDb) {
        // 3 views of /hello-world (2 from Google, 1 direct), 2 of
        // /shop/amala (1 from Facebook), 1 of / (direct), across
        // 3 Dec and 4 Dec 2026.
        block_on(db.exec(
            "INSERT INTO wp_posts (ID, site_id, post_title, post_name, post_status) VALUES (9, 1, 'Hello World', 'hello-world', 'publish')",
            &[],
        ))
        .unwrap();
        block_on(db.exec(
            "INSERT INTO wl_products (id, site_id, name, slug) VALUES (4, 1, 'Amala Pot', 'amala')",
            &[],
        ))
        .unwrap();
        let views = [
            ("/hello-world", Some(9), Some("https://www.google.com/search?q=x"), "2026-12-03"),
            ("/hello-world", Some(9), Some("https://www.google.com/"), "2026-12-04"),
            ("/hello-world", Some(9), None, "2026-12-04"),
            ("/shop/amala", None, Some("https://facebook.com/x"), "2026-12-04"),
            ("/shop/amala", None, None, "2026-12-04"),
            ("/", None, None, "2026-12-04"),
        ];
        for (path, post_id, referrer, day) in views {
            block_on(record_view(
                db, 1, path, post_id, referrer, "mysite.com", day,
                &format!("{day}T10:00:00.000Z"),
            ))
            .unwrap();
        }
    }

    #[test]
    fn summary_counts_and_resolves_titles() {
        let db = TestDb::new();
        seed(&db);
        let s = block_on(summary(&db, 1, 7, "2026-12-04")).unwrap();
        assert_eq!(s.total_views, 6);
        assert_eq!(s.views_today, 5);
        assert_eq!(s.daily.len(), 7);
        assert_eq!(s.daily.iter().find(|d| d.day == "2026-12-03").unwrap().views, 1);
        assert_eq!(s.daily.iter().find(|d| d.day == "2026-12-04").unwrap().views, 5);
        assert_eq!(s.daily.iter().find(|d| d.day == "2026-12-01").unwrap().views, 0);
        assert_eq!(s.top_paths[0].path, "/hello-world");
        assert_eq!(s.top_paths[0].title, "Hello World");
        assert_eq!(s.top_paths[0].views, 3);
        assert_eq!(s.top_posts.len(), 1);
        assert_eq!(s.top_posts[0].title, "Hello World");
        assert_eq!(s.top_products.len(), 1);
        assert_eq!(s.top_products[0].title, "Amala Pot");
        assert_eq!(s.top_referrers[0].host, "www.google.com");
        assert_eq!(s.top_referrers[0].views, 2);
        assert_eq!(s.top_referrers[1].host, "facebook.com");
    }

    #[test]
    fn empty_site_is_all_zeros_not_an_error() {
        let db = TestDb::new();
        let s = block_on(summary(&db, 1, 7, "2026-12-04")).unwrap();
        assert_eq!(s.total_views, 0);
        assert!(s.top_paths.is_empty());
        assert!(s.top_referrers.is_empty());
        assert_eq!(s.daily.len(), 7);
    }

    #[test]
    fn shift_day_crosses_months() {
        assert_eq!(shift_day("2026-12-04", -3), "2026-12-01");
        assert_eq!(shift_day("2026-12-01", -1), "2026-11-30");
        assert_eq!(shift_day("2026-01-01", -1), "2025-12-31");
        assert_eq!(shift_day("garbage", 5), "garbage");
    }
}
