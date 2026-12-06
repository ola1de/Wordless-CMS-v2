//! Indexed search (Kernel 3) — replaces the LIKE search in
//! `wordless-cms::search` and `wordless-render::pages::search_posts`.
//!
//! Mechanism (migration `0027_kernel3.sql`):
//!
//! * `wl_search_index` — one row per searchable entity (post, page,
//!   product, course) holding its title, body text, tags and URL.
//! * `wl_search_tokens` — inverted index: one row per (token, entity)
//!   with a field weight (title 3, tag 2, body 1). A search is a set
//!   of exact-token lookups (`token = ?`) plus, only when a token has
//!   no exact match, a prefix range scan (`token LIKE 'prefix%'`) —
//!   both served by the `(site_id, token, ...)` primary-key index.
//!   The content tables (`wp_posts`, `wl_products`, `wl_courses`) are
//!   never scanned.
//!
//! Maintenance: `index_entity` is called whenever an entity is
//! created or updated (posts in `wordless-cms`, products in
//! `wordless-commerce`, courses in `wordless-school`); `remove_entity`
//! on delete. `rebuild` re-indexes everything — run once after the
//! migration lands, and from `POST /api/search/rebuild`.
//!
//! Honest limit: this is a token index, not a ranking engine. It
//! finds words and prefixes in titles, body text and tags; it does
//! not do stemming, typo tolerance, or relevance tuning beyond field
//! weight. A query with no indexed token returns no results, even if
//! a LIKE scan would have matched a substring inside a longer word
//! (use the prefix fallback, which covers word starts).

use serde::Serialize;
use wordless_db::row::{row_int, row_text};
use wordless_db::{Db, Param, Row};
use wordless_kernel::error::{bad_request, WordlessError};

#[cfg(test)]
mod test_support;

/// Field weights: a title match outranks a tag match, which outranks
/// a body match. Kept small and documented — this is the whole
/// ranking model.
pub const WEIGHT_TITLE: i64 = 3;
pub const WEIGHT_TAG: i64 = 2;
pub const WEIGHT_BODY: i64 = 1;

/// Entity kinds held in the index. `post` and `page` are both
/// `wp_posts` rows; `product` is `wl_products`; `course` is
/// `wl_courses`.
pub const KIND_POST: &str = "post";
pub const KIND_PAGE: &str = "page";
pub const KIND_PRODUCT: &str = "product";
pub const KIND_COURSE: &str = "course";

/// Words that carry no search value on their own. Dropping them keeps
/// the token table small and stops "the" matching every page.
const STOPWORDS: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "by", "for", "from", "has", "have", "in", "is",
    "it", "its", "of", "on", "or", "that", "the", "this", "to", "was", "we", "with",
];

/// Split text into lowercase search tokens: ASCII alphanumerics,
/// length 2–40, stopwords dropped, duplicates removed, order kept.
/// Non-ASCII letters are kept as-is (a token is a run of alphanumeric
/// characters; splitting on anything else keeps e.g. Yoruba words
/// with diacritics intact as single tokens where possible).
pub fn tokenize(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let push = |current: &mut String, out: &mut Vec<String>| {
        if current.len() >= 2 && current.len() <= 40 && !STOPWORDS.contains(&current.as_str()) {
            if !out.contains(current) {
                out.push(current.clone());
            }
        }
        current.clear();
    };
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                current.push(lc);
            }
        } else {
            push(&mut current, &mut out);
        }
    }
    push(&mut current, &mut out);
    out
}

fn tokens_with_weight(text: &str, weight: i64) -> Vec<(String, i64)> {
    tokenize(text).into_iter().map(|t| (t, weight)).collect()
}

/// Strip v3 document JSON / HTML down to plain searchable text.
/// Block-comment HTML and JSON punctuation are treated as separators
/// by the tokenizer already; this only removes the most common markup
/// noise (tags) so a `<p>` never becomes a token.
pub fn plain_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

/// One ranked search hit.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub entity_kind: String,
    pub entity_id: i64,
    pub title: String,
    pub url: String,
    pub score: i64,
    /// Short excerpt from the indexed text around the first query
    /// token, or the start of the text when no token is inside it.
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub query: String,
    pub results: Vec<SearchHit>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
    pub total_pages: i64,
}

/// Index (or re-index) one entity: upsert the index row, then replace
/// its token rows. Tags are space/comma separated words.
pub async fn index_entity(
    db: &dyn Db,
    site_id: i64,
    kind: &str,
    entity_id: i64,
    title: &str,
    text: &str,
    tags: &str,
    url: &str,
    updated_at: &str,
) -> Result<(), WordlessError> {
    let title = title.trim();
    let text = plain_text(text);
    let text = text.trim();
    db.prepare(
        "INSERT INTO wl_search_index (site_id, entity_kind, entity_id, title, text, tags, url, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (site_id, entity_kind, entity_id) DO UPDATE SET
           title = excluded.title, text = excluded.text, tags = excluded.tags,
           url = excluded.url, updated_at = excluded.updated_at",
    )
    .bind(vec![
        Param::Integer(site_id),
        Param::Text(kind.to_string()),
        Param::Integer(entity_id),
        Param::Text(title.to_string()),
        Param::Text(text.to_string()),
        Param::Text(tags.to_string()),
        Param::Text(url.to_string()),
        Param::Text(updated_at.to_string()),
    ])
    .run()
    .await?;
    db.prepare(
        "DELETE FROM wl_search_tokens WHERE site_id = ? AND entity_kind = ? AND entity_id = ?",
    )
    .bind(vec![
        Param::Integer(site_id),
        Param::Text(kind.to_string()),
        Param::Integer(entity_id),
    ])
    .run()
    .await?;
    // One row per (token, entity) at the highest weight the token
    // earns in any field.
    let mut best: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for (token, weight) in tokens_with_weight(title, WEIGHT_TITLE)
        .into_iter()
        .chain(tokens_with_weight(&tags.replace(',', " "), WEIGHT_TAG))
        .chain(tokens_with_weight(&text, WEIGHT_BODY))
    {
        let entry = best.entry(token).or_insert(0);
        if weight > *entry {
            *entry = weight;
        }
    }
    for (token, weight) in best {
        db.prepare(
            "INSERT OR IGNORE INTO wl_search_tokens (site_id, token, entity_kind, entity_id, weight)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(token),
            Param::Text(kind.to_string()),
            Param::Integer(entity_id),
            Param::Integer(weight),
        ])
        .run()
        .await?;
    }
    Ok(())
}

/// Drop an entity from the index (on delete).
pub async fn remove_entity(
    db: &dyn Db,
    site_id: i64,
    kind: &str,
    entity_id: i64,
) -> Result<(), WordlessError> {
    for sql in [
        "DELETE FROM wl_search_tokens WHERE site_id = ? AND entity_kind = ? AND entity_id = ?",
        "DELETE FROM wl_search_index WHERE site_id = ? AND entity_kind = ? AND entity_id = ?",
    ] {
        db.prepare(sql)
            .bind(vec![
                Param::Integer(site_id),
                Param::Text(kind.to_string()),
                Param::Integer(entity_id),
            ])
            .run()
            .await?;
    }
    Ok(())
}

/// How many entities are indexed for a site. Zero means the index has
/// never been built here — callers use this to decide whether the
/// legacy LIKE fallback (searching the content tables directly) is
/// still the honest path for this site.
pub async fn indexed_count(db: &dyn Db, site_id: i64) -> Result<i64, WordlessError> {
    let row: Option<Row> = db
        .prepare("SELECT COUNT(*) AS n FROM wl_search_index WHERE site_id = ?")
        .bind(vec![Param::Integer(site_id)])
        .first()
        .await?;
    Ok(row.as_ref().map(|r| row_int(r, "n")).unwrap_or(0))
}

/// Rows indexed for the given entity kinds only. A site whose index
/// holds nothing but courses (or products) must not be treated as
/// "indexed" for post/page search: the kind-aware count is what
/// decides whether the legacy LIKE fallback runs.
pub async fn indexed_count_for_kinds(
    db: &dyn Db,
    site_id: i64,
    kinds: &[&str],
) -> Result<i64, WordlessError> {
    if kinds.is_empty() {
        return Ok(0);
    }
    let placeholders = std::iter::repeat("?")
        .take(kinds.len())
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT COUNT(*) AS n FROM wl_search_index WHERE site_id = ? AND entity_kind IN ({placeholders})"
    );
    let mut params = vec![Param::Integer(site_id)];
    params.extend(kinds.iter().map(|k| Param::Text((*k).to_string())));
    let row: Option<Row> = db.prepare(&sql).bind(params).first().await?;
    Ok(row.as_ref().map(|r| row_int(r, "n")).unwrap_or(0))
}

fn excerpt_for(text: &str, tokens: &[String]) -> String {
    let lower = text.to_lowercase();
    let mut start = 0usize;
    for token in tokens {
        if let Some(pos) = lower.find(token.as_str()) {
            start = pos.saturating_sub(40);
            break;
        }
    }
    let mut excerpt: String = text.chars().skip(start).take(160).collect();
    if start > 0 {
        excerpt = format!("…{excerpt}");
    }
    if text.chars().count() > start + 160 {
        excerpt.push('…');
    }
    excerpt.trim().to_string()
}

/// Search the index. `kinds` restricts the entity kinds returned
/// (`None` = all four). Ranking: summed token weight, then newest
/// `updated_at`. Every query token must match (AND); a token with no
/// exact match falls back to a prefix match on that token.
pub async fn search(
    db: &dyn Db,
    site_id: i64,
    query: &str,
    kinds: Option<&[&str]>,
    page: i64,
    per_page: i64,
) -> Result<SearchResults, WordlessError> {
    let q = query.trim().to_string();
    if q.is_empty() || q.chars().count() > 200 {
        return Err(bad_request(
            "Query parameter \"q\" is required and must be 1–200 characters.",
        ));
    }
    let tokens = tokenize(&q);
    if tokens.is_empty() {
        // A query of only punctuation, wildcards or stopwords matches
        // nothing — that is an empty result, not an error.
        return Ok(SearchResults {
            query: q,
            results: Vec::new(),
            total: 0,
            page: page.max(1),
            per_page,
            total_pages: 0,
        });
    }
    let page = page.max(1);
    let per_page = per_page.clamp(1, 100);
    let kind_filter = match kinds {
        Some(k) if !k.is_empty() => {
            let placeholders = k.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            format!(" AND t.entity_kind IN ({placeholders})")
        }
        _ => String::new(),
    };
    // Per token: exact matches first; prefix matches only fill gaps.
    // Scores accumulate in a map keyed by (kind, id).
    let mut scores: std::collections::BTreeMap<(String, i64), i64> =
        std::collections::BTreeMap::new();
    for token in &tokens {
        let mut kind_params: Vec<Param> = Vec::new();
        if let Some(k) = kinds {
            for kind in k {
                kind_params.push(Param::Text(kind.to_string()));
            }
        }
        let mut params = vec![Param::Integer(site_id), Param::Text(token.clone())];
        params.extend(kind_params.clone());
        let exact: Vec<Row> = db
            .prepare(&format!(
                "SELECT entity_kind, entity_id, weight FROM wl_search_tokens t
                  WHERE t.site_id = ? AND t.token = ?{kind_filter}"
            ))
            .bind(params)
            .all()
            .await?;
        let rows = if exact.is_empty() {
            let mut params = vec![
                Param::Integer(site_id),
                Param::Text(format!("{token}%")),
            ];
            params.extend(kind_params);
            db.prepare(&format!(
                "SELECT entity_kind, entity_id, weight FROM wl_search_tokens t
                  WHERE t.site_id = ? AND t.token LIKE ?{kind_filter}"
            ))
            .bind(params)
            .all()
            .await?
        } else {
            exact
        };
        // AND semantics: only entities matching every token survive.
        // Track per-token matches, then keep the intersection.
        let matched: std::collections::BTreeMap<(String, i64), i64> = rows
            .iter()
            .map(|r| {
                (
                    (row_text(r, "entity_kind"), row_int(r, "entity_id")),
                    row_int(r, "weight"),
                )
            })
            .collect();
        if scores.is_empty() && token == &tokens[0] {
            scores = matched;
        } else {
            scores.retain(|k, v| {
                if let Some(w) = matched.get(k) {
                    *v += *w;
                    true
                } else {
                    false
                }
            });
        }
        if scores.is_empty() {
            break;
        }
    }
    let mut ranked: Vec<((String, i64), i64)> = scores.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let total = ranked.len() as i64;
    let total_pages = if total == 0 { 0 } else { (total + per_page - 1) / per_page };
    let page = page.min(total_pages.max(1));
    let start = ((page - 1) * per_page) as usize;
    let end = (start + per_page as usize).min(ranked.len());
    let mut results = Vec::new();
    for ((kind, id), score) in ranked.get(start..end).unwrap_or(&[]) {
        let row: Option<Row> = db
            .prepare(
                "SELECT title, text, url, updated_at FROM wl_search_index
                  WHERE site_id = ? AND entity_kind = ? AND entity_id = ? LIMIT 1",
            )
            .bind(vec![
                Param::Integer(site_id),
                Param::Text(kind.clone()),
                Param::Integer(*id),
            ])
            .first()
            .await?;
        if let Some(r) = row {
            let text = row_text(&r, "text");
            results.push(SearchHit {
                entity_kind: kind.clone(),
                entity_id: *id,
                title: row_text(&r, "title"),
                url: row_text(&r, "url"),
                score: *score,
                excerpt: excerpt_for(&text, &tokens),
            });
        }
    }
    Ok(SearchResults {
        query: q,
        results,
        total,
        page,
        per_page,
        total_pages,
    })
}

/// Token suggestions for a prefix (search-as-you-type). Served by a
/// prefix range scan on the token index; returns the most-used tokens
/// first. Never returns full entity text.
pub async fn suggest(
    db: &dyn Db,
    site_id: i64,
    prefix: &str,
    limit: i64,
) -> Result<Vec<String>, WordlessError> {
    let p = prefix.trim().to_lowercase();
    if p.is_empty() || p.chars().count() > 100 {
        return Err(bad_request(
            "A suggestion prefix of 1–100 characters is required.",
        ));
    }
    let rows: Vec<Row> = db
        .prepare(
            "SELECT token, COUNT(*) AS n FROM wl_search_tokens
              WHERE site_id = ? AND token LIKE ? GROUP BY token ORDER BY n DESC, token ASC LIMIT ?",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(format!("{p}%")),
            Param::Integer(limit.clamp(1, 20)),
        ])
        .all()
        .await?;
    Ok(rows.iter().map(|r| row_text(r, "token")).collect())
}

/// `EXPLAIN QUERY PLAN` for the exact-token lookup, for acceptance
/// evidence: the plan must show an index search
/// (`SEARCH wl_search_tokens USING INDEX ...`), never `SCAN`.
pub async fn explain_token_lookup(
    db: &dyn Db,
    site_id: i64,
    token: &str,
) -> Result<Vec<String>, WordlessError> {
    let rows: Vec<Row> = db
        .prepare(
            "EXPLAIN QUERY PLAN SELECT entity_kind, entity_id, weight FROM wl_search_tokens
              WHERE site_id = ? AND token = ?",
        )
        .bind(vec![Param::Integer(site_id), Param::Text(token.to_string())])
        .all()
        .await?;
    Ok(rows.iter().map(|r| row_text(r, "detail")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDb;
    use futures_executor::block_on;

    fn run<F: std::future::Future>(f: F) -> F::Output {
        block_on(f)
    }

    #[test]
    fn tokenize_shapes() {
        assert_eq!(tokenize("Hello, World!"), vec!["hello", "world"]);
        assert_eq!(tokenize("the quick brown"), vec!["quick", "brown"]);
        assert_eq!(tokenize("a b"), Vec::<String>::new());
        assert_eq!(tokenize("Maths 101: Algebra"), vec!["maths", "101", "algebra"]);
        assert_eq!(tokenize("well-known"), vec!["well", "known"]);
    }

    #[test]
    fn plain_text_strips_tags() {
        assert_eq!(plain_text("<p>Hello <b>world</b></p>"), "Hello world");
    }

    #[test]
    fn index_search_suggest_roundtrip() {
        let db = TestDb::new();
        run(index_entity(&db, 1, KIND_POST, 10, "Wolves at Dawn", "The pack runs at dawn.", "wolves, nature", "/wolves-at-dawn", "2026-12-04T00:00:00Z")).unwrap();
        run(index_entity(&db, 1, KIND_PRODUCT, 20, "Wolf Hoodie", "Warm hoodie for cold nights.", "clothing", "/shop/wolf-hoodie", "2026-12-04T00:00:00Z")).unwrap();
        run(index_entity(&db, 1, KIND_COURSE, 30, "Mathematics Basics", "Algebra and arithmetic for beginners.", "maths", "/school/courses/mathematics-basics", "2026-12-04T00:00:00Z")).unwrap();

        // "dawn" is in the title ("Wolves at Dawn") and the body: title
        // weight wins (3), because the token row keeps the max weight.
        let r = run(search(&db, 1, "dawn", None, 1, 10)).unwrap();
        assert_eq!(r.total, 1);
        assert_eq!(r.results[0].entity_id, 10);
        assert_eq!(r.results[0].score, WEIGHT_TITLE);

        // Tag finds the product.
        let r = run(search(&db, 1, "clothing", None, 1, 10)).unwrap();
        assert_eq!(r.total, 1);
        assert_eq!(r.results[0].entity_kind, KIND_PRODUCT);

        // Prefix fallback: "math" matches the "mathematics" token.
        let r = run(search(&db, 1, "math", None, 1, 10)).unwrap();
        assert_eq!(r.total, 1);
        assert_eq!(r.results[0].entity_kind, KIND_COURSE);

        // Kind filter.
        let r = run(search(&db, 1, "wolf", Some(&[KIND_PRODUCT]), 1, 10)).unwrap();
        assert_eq!(r.total, 1);
        let r = run(search(&db, 1, "wolf", Some(&[KIND_COURSE]), 1, 10)).unwrap();
        assert_eq!(r.total, 0);

        // Suggestions.
        let s = run(suggest(&db, 1, "wol", 8)).unwrap();
        assert!(s.contains(&"wolves".to_string()), "{s:?}");
        assert!(s.contains(&"wolf".to_string()), "{s:?}");

        // Removal.
        run(remove_entity(&db, 1, KIND_POST, 10)).unwrap();
        let r = run(search(&db, 1, "dawn", None, 1, 10)).unwrap();
        assert_eq!(r.total, 0);
    }

    #[test]
    fn explain_uses_index_not_scan() {
        let db = TestDb::new();
        run(index_entity(&db, 1, KIND_POST, 10, "Wolves", "pack", "", "/x", "2026-12-04T00:00:00Z")).unwrap();
        let plan = run(explain_token_lookup(&db, 1, "wolves")).unwrap();
        let joined = plan.join(" | ");
        assert!(joined.contains("SEARCH"), "plan: {joined}");
        assert!(!joined.contains("SCAN wl_search_tokens"), "plan: {joined}");
    }

    #[test]
    fn indexed_count_for_kinds_is_kind_aware() {
        // Stale-index trap (6 Dec 2026, staging): the index held one
        // course row and zero post rows. The all-kinds count said
        // "indexed" and post search returned 0 hits; the kind-aware
        // count must say 0 for post/page so the LIKE fallback runs.
        let db = TestDb::new();
        run(index_entity(&db, 1, KIND_COURSE, 1, "10", "", "", "/school/courses/10", "2026-12-06T00:00:00Z")).unwrap();
        assert_eq!(run(indexed_count(&db, 1)).unwrap(), 1);
        assert_eq!(
            run(indexed_count_for_kinds(&db, 1, &[KIND_POST, KIND_PAGE])).unwrap(),
            0
        );
        assert_eq!(
            run(indexed_count_for_kinds(&db, 1, &[KIND_COURSE])).unwrap(),
            1
        );
        assert_eq!(run(indexed_count_for_kinds(&db, 1, &[])).unwrap(), 0);
    }

    #[test]
    fn search_rejects_empty_and_too_long() {
        let db = TestDb::new();
        assert!(run(search(&db, 1, "   ", None, 1, 10)).is_err());
        assert!(run(search(&db, 1, &"x".repeat(201), None, 1, 10)).is_err());
        // Stopword-only / punctuation-only queries match nothing.
        let r = run(search(&db, 1, "the", None, 1, 10)).unwrap();
        assert_eq!(r.total, 0);
        let r = run(search(&db, 1, "%", None, 1, 10)).unwrap();
        assert_eq!(r.total, 0);
    }
}
