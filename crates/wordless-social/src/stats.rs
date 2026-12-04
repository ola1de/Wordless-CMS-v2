//! Community dashboard stats (P4): the real numbers behind the
//! `community` dashboard widget — members, visible activity posts,
//! groups and direct messages. Counts only; no rows are returned, so
//! the widget can render without another query. Hidden activity items
//! are excluded (moderation hides them everywhere, including here);
//! hidden groups are counted (an admin sees them, and the count is a
//! site total, not a directory listing).

use serde::Serialize;
use wordless_db::row::row_int;
use wordless_db::Db;
use wordless_kernel::error::WordlessError;

/// The numbers the `community` dashboard widget renders.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityStats {
    /// Profiles in `wl_social_profiles` (one per member who joined).
    pub members: i64,
    /// Activity items with status `visible` (hidden/deleted excluded).
    pub posts: i64,
    /// Groups, all visibilities (site total for admins).
    pub groups: i64,
    /// Direct messages sent, all threads.
    pub messages: i64,
}

async fn count(db: &dyn Db, sql: &str) -> Result<i64, WordlessError> {
    let row = db
        .query_one(sql, &[])
        .await?
        .ok_or_else(|| WordlessError::new("internal_error", 500, "COUNT query returned no row."))?;
    Ok(row_int(&row, "c"))
}

/// Real community numbers for the dashboard widget. Every count is a
/// single `COUNT(*)` — no rows, no per-member data.
pub async fn community_dashboard_stats(db: &dyn Db) -> Result<CommunityStats, WordlessError> {
    Ok(CommunityStats {
        members: count(db, "SELECT COUNT(*) AS c FROM wl_social_profiles").await?,
        posts: count(
            db,
            "SELECT COUNT(*) AS c FROM wl_activity_items WHERE status = 'visible'",
        )
        .await?,
        groups: count(db, "SELECT COUNT(*) AS c FROM wl_groups").await?,
        messages: count(db, "SELECT COUNT(*) AS c FROM wl_messages").await?,
    })
}
