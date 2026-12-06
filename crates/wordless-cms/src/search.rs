//! Search service (Kernel 3) — the LIKE search replaced by the
//! maintained token index in `wordless-search` (migration
//! `0027_kernel3.sql`: `wl_search_index` + `wl_search_tokens`).
//!
//! A search is a set of exact-token lookups (plus a prefix range
//! scan only when a token has no exact match) on the
//! `(site_id, token)` index — the content tables are never scanned.
//! Title matches rank first (weight 3), then tags (2), then body (1).
//!
//! The LIKE fallback below is NOT a second search engine: it runs
//! only when the index holds zero rows for the site (a site created
//! before migration 0027 whose index has never been built), and the
//! response says so (`fallbackUsed: true`) so the state is visible,
//! never silent. `POST /api/search/rebuild` builds the index and the
//! fallback stops being used. New and edited posts are indexed on
//! save (`index_post`, called from `posts.rs`), so a rebuilt site
//! never falls back.

use serde::Serialize;
use wordless_db::{Db, Param, Row};
use wordless_kernel::error::{bad_request, WordlessError};

use crate::common::{count_total, page_of, per_page_of, total_pages};
use crate::posts::{row_to_post, Post};

#[derive(Debug, Clone, Default)]
pub struct SearchOptions {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub post_type: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub query: String,
    pub posts: Vec<Post>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
    pub total_pages: i64,
    /// True only when the legacy LIKE fallback ran because the index
    /// holds no rows for this site yet. Never true after a rebuild.
    pub fallback_used: bool,
}

/// Escape LIKE wildcards so a query matches literally (fallback only).
pub fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Index (or re-index) one post/page after a save. Best-effort by
/// design: the index is rebuildable, so an index write must never
/// fail a post save — callers ignore the error. Only published posts
/// and pages are searchable; anything else is removed from the index.
pub async fn index_post(db: &dyn Db, post: &Post) -> Result<(), WordlessError> {
    if post.status.as_str() != "publish"
        || (post.post_type != "post" && post.post_type != "page")
    {
        return wordless_search::remove_entity(db, post.site_id, &post.post_type, post.id).await;
    }
    let tags = post_tags(db, post.site_id, post.id).await?;
    let url = format!("/{}", post.slug);
    let text = if post.excerpt.is_empty() {
        post.content.clone()
    } else {
        format!("{}\n{}", post.excerpt, post.content)
    };
    let updated_at = if post.modified.is_empty() {
        post.date.clone()
    } else {
        post.modified.clone()
    };
    wordless_search::index_entity(
        db,
        post.site_id,
        &post.post_type,
        post.id,
        &post.title,
        &text,
        &tags,
        &url,
        &updated_at,
    )
    .await
}

/// Tag names for one post, space separated (index input only).
async fn post_tags(db: &dyn Db, _site_id: i64, post_id: i64) -> Result<String, WordlessError> {
    let rows: Vec<Row> = db
        .prepare(
            "SELECT t.name AS name FROM wp_terms t
              JOIN wp_term_taxonomy tt ON tt.term_id = t.term_id AND tt.taxonomy = 'post_tag'
              JOIN wp_term_relationships tr ON tr.term_taxonomy_id = tt.term_taxonomy_id
             WHERE tr.object_id = ?",
        )
        .bind(vec![Param::Integer(post_id)])
        .all()
        .await?;
    Ok(rows
        .iter()
        .map(|r| wordless_db::row::row_text(r, "name"))
        .collect::<Vec<_>>()
        .join(" "))
}

/// Rebuild the post/page half of the index for one site: indexes
/// every published post and page, removes everything else. Returns
/// the number of entities indexed. Products/courses are rebuilt by
/// their own crates' rebuild helpers; the worker's
/// `POST /api/search/rebuild` runs all three.
pub async fn rebuild_post_index(db: &dyn Db, site_id: i64) -> Result<i64, WordlessError> {
    let rows: Vec<Row> = db
        .prepare(
            "SELECT * FROM wp_posts
              WHERE site_id = ? AND post_type IN ('post', 'page')
              ORDER BY ID ASC",
        )
        .bind(vec![Param::Integer(site_id)])
        .all()
        .await?;
    let mut indexed = 0i64;
    for row in &rows {
        let post = row_to_post(row);
        index_post(db, &post).await?;
        if post.status.as_str() == "publish" {
            indexed += 1;
        }
    }
    Ok(indexed)
}

async fn search_posts_like(
    db: &dyn Db,
    site_id: i64,
    query: &str,
    opts: &SearchOptions,
) -> Result<SearchResult, WordlessError> {
    let q = query.trim().to_string();
    let page = page_of(opts.page);
    let per_page = per_page_of(opts.per_page);
    let like = format!("%{}%", escape_like(&q));
    let type_filter = if opts.post_type.is_some() {
        " AND post_type = ?"
    } else {
        ""
    };
    let mut type_params: Vec<Param> = Vec::new();
    if let Some(t) = &opts.post_type {
        type_params.push(Param::Text(t.to_lowercase()));
    }
    let where_clause = format!(
        "WHERE site_id = ? AND post_status = 'publish' AND post_type IN ('post', 'page'){type_filter} AND (post_title LIKE ? ESCAPE '\\' OR post_content LIKE ? ESCAPE '\\')"
    );
    let mut count_params = vec![Param::Integer(site_id)];
    count_params.extend(type_params.clone());
    count_params.push(Param::Text(like.clone()));
    count_params.push(Param::Text(like.clone()));
    let count_row: Option<Row> = db
        .prepare(&format!(
            "SELECT COUNT(*) AS total FROM wp_posts {where_clause}"
        ))
        .bind(count_params)
        .first()
        .await?;
    let total = count_total(&count_row);
    let total_pages = total_pages(total, per_page);
    let mut row_params = vec![Param::Integer(site_id)];
    row_params.extend(type_params);
    row_params.push(Param::Text(like.clone()));
    row_params.push(Param::Text(like.clone()));
    row_params.push(Param::Text(like));
    row_params.push(Param::Integer(per_page));
    row_params.push(Param::Integer((page - 1) * per_page));
    let rows: Vec<Row> = db
        .prepare(&format!(
            "SELECT * FROM wp_posts {where_clause}
              ORDER BY CASE WHEN post_title LIKE ? ESCAPE '\\' THEN 0 ELSE 1 END,
                       post_date DESC, ID DESC
              LIMIT ? OFFSET ?"
        ))
        .bind(row_params)
        .all()
        .await?;
    Ok(SearchResult {
        query: q,
        posts: rows.iter().map(row_to_post).collect(),
        total,
        page,
        per_page,
        total_pages,
        fallback_used: true,
    })
}

pub async fn search_posts(
    db: &dyn Db,
    site_id: i64,
    query: &str,
    opts: SearchOptions,
) -> Result<SearchResult, WordlessError> {
    let q = query.trim().to_string();
    if q.is_empty() || q.len() > 200 {
        return Err(bad_request(
            "Query parameter \"q\" is required and must be 1–200 characters.",
        ));
    }
    let page = page_of(opts.page);
    let per_page = per_page_of(opts.per_page);
    // Which kinds this search covers (post + page by default, or the
    // single kind the caller asked for). The fallback decision is
    // kind-aware: an index that holds only course rows (one stale
    // row on staging, 6 Dec 2026) must not be treated as "indexed"
    // for post/page search, or every query honestly returns 0 hits
    // while the LIKE scan would have found the post.
    let kinds: Vec<&str> = match opts.post_type.as_deref() {
        Some("post") => vec![wordless_search::KIND_POST],
        Some("page") => vec![wordless_search::KIND_PAGE],
        _ => vec![wordless_search::KIND_POST, wordless_search::KIND_PAGE],
    };
    // No index rows for these kinds yet: the honest path is the
    // legacy LIKE scan, flagged as such, until the owner rebuilds
    // the index.
    if wordless_search::indexed_count_for_kinds(db, site_id, &kinds).await? == 0 {
        return search_posts_like(db, site_id, &q, &opts).await;
    }
    let hits = wordless_search::search(db, site_id, &q, Some(&kinds), page, per_page).await?;
    let mut posts = Vec::new();
    for hit in &hits.results {
        let row: Option<Row> = db
            .prepare(
                "SELECT * FROM wp_posts WHERE ID = ? AND site_id = ? AND post_status = 'publish' LIMIT 1",
            )
            .bind(vec![Param::Integer(hit.entity_id), Param::Integer(site_id)])
            .first()
            .await?;
        if let Some(row) = row {
            posts.push(row_to_post(&row));
        }
    }
    // A hit whose row vanished (deleted after indexing) is skipped;
    // the total still counts indexed hits, so the count can exceed the
    // returned rows by at most the number of stale rows — the rebuild
    // and the on-save remove keep that at zero in practice.
    Ok(SearchResult {
        query: q,
        posts,
        total: hits.total,
        page: hits.page,
        per_page: hits.per_page,
        total_pages: hits.total_pages,
        fallback_used: false,
    })
}

/// Title suggestions for search-as-you-type when the token index
/// holds nothing for this prefix — the same honest-fallback shape as
/// `search_posts_like`: distinct published post/page titles
/// containing the prefix, newest first. Used only when the token
/// suggest comes back empty, so a site whose index was never rebuilt
/// still suggests real titles instead of nothing.
pub async fn suggest_post_titles(
    db: &dyn Db,
    site_id: i64,
    prefix: &str,
    limit: i64,
) -> Result<Vec<String>, WordlessError> {
    let p = prefix.trim().to_lowercase();
    if p.is_empty() {
        return Ok(Vec::new());
    }
    let like = format!("%{}%", escape_like(&p));
    let rows: Vec<Row> = db
        .prepare(
            "SELECT DISTINCT post_title FROM wp_posts \
              WHERE site_id = ? AND post_status = 'publish' \
              AND post_type IN ('post', 'page') \
              AND LOWER(post_title) LIKE ? ESCAPE '\\' \
              ORDER BY post_date DESC, ID DESC LIMIT ?",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(like),
            Param::Integer(limit.clamp(1, 20)),
        ])
        .all()
        .await?;
    Ok(rows
        .iter()
        .map(|r| wordless_db::row::row_text(r, "post_title"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_like_shapes() {
        assert_eq!(escape_like("100%_x\\y"), "100\\%\\_x\\\\y");
        assert_eq!(escape_like("plain"), "plain");
    }
}
