//! Generic entity revisions (Kernel 3) — the revision history for
//! entities that are NOT `wp_posts` rows: products (`wl_products`)
//! and courses (`wl_courses`).
//!
//! Posts and pages keep the existing WordPress-style revision rows
//! (`post_type = 'revision'`, `post_parent` = post id) in
//! `wordless-cms::revisions` — this crate does not replace that, and
//! no post is ever written here. Products and courses had no history
//! at all; now every update snapshots the pre-update entity as one
//! row of `wl_entity_revisions` (migration `0027_kernel3.sql`):
//! a full JSON snapshot plus who made the change and when. Restoring
//! creates a new snapshot of the current state first, so a restore is
//! itself undoable — the same rule as post revisions.
//!
//! The snapshot JSON is the entity's public wire shape (the same
//! JSON the API returns for it), so the admin can show "what changed"
//! by diffing two snapshots field by field without a second format.

use serde::Serialize;
use wordless_db::row::{row_int, row_text};
use wordless_db::{Db, Param, Row};
use wordless_kernel::error::{not_found, WordlessError};

#[cfg(test)]
mod test_support;

/// Entity kinds stored here. Keep in sync with the route validation
/// in `wordless-worker` (`/api/revisions/:kind/:id`).
pub const KIND_PRODUCT: &str = "product";
pub const KIND_COURSE: &str = "course";

/// One revision row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityRevision {
    pub id: i64,
    pub entity_kind: String,
    pub entity_id: i64,
    pub author_id: i64,
    pub label: String,
    pub snapshot_json: String,
    pub created_at: String,
}

pub fn row_to_revision(row: &Row) -> EntityRevision {
    EntityRevision {
        id: row_int(row, "id"),
        entity_kind: row_text(row, "entity_kind"),
        entity_id: row_int(row, "entity_id"),
        author_id: row_int(row, "author_id"),
        label: row_text(row, "label"),
        snapshot_json: row_text(row, "snapshot_json"),
        created_at: row_text(row, "created_at"),
    }
}

/// Snapshot an entity's current JSON. Call BEFORE applying an update,
/// with the pre-update snapshot, so the history holds what was
/// replaced. `label` is a short human note, e.g. `"Updated price"` —
/// callers pass the field that changed; an empty label is allowed and
/// renders as "Edited".
pub async fn snapshot(
    db: &dyn Db,
    site_id: i64,
    kind: &str,
    entity_id: i64,
    author_id: i64,
    label: &str,
    snapshot_json: &str,
) -> Result<EntityRevision, WordlessError> {
    let now = wordless_kernel::time::now_iso();
    let meta = db
        .prepare(
            "INSERT INTO wl_entity_revisions
               (site_id, entity_kind, entity_id, author_id, label, snapshot_json, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(kind.to_string()),
            Param::Integer(entity_id),
            Param::Integer(author_id),
            Param::Text(label.to_string()),
            Param::Text(snapshot_json.to_string()),
            Param::Text(now),
        ])
        .run()
        .await?;
    let id = meta.last_row_id.unwrap_or(0);
    get_revision(db, site_id, id)
        .await?
        .ok_or_else(|| {
            WordlessError::new(
                "internal_error",
                500,
                "Failed to read back the created revision.",
            )
        })
}

/// List an entity's revisions, newest first.
pub async fn list_revisions(
    db: &dyn Db,
    site_id: i64,
    kind: &str,
    entity_id: i64,
    limit: i64,
) -> Result<Vec<EntityRevision>, WordlessError> {
    let rows: Vec<Row> = db
        .prepare(
            "SELECT * FROM wl_entity_revisions
              WHERE site_id = ? AND entity_kind = ? AND entity_id = ?
              ORDER BY created_at DESC, id DESC LIMIT ?",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(kind.to_string()),
            Param::Integer(entity_id),
            Param::Integer(limit.max(1).min(100)),
        ])
        .all()
        .await?;
    Ok(rows.iter().map(row_to_revision).collect())
}

/// Fetch one revision by id.
pub async fn get_revision(
    db: &dyn Db,
    site_id: i64,
    id: i64,
) -> Result<Option<EntityRevision>, WordlessError> {
    let row: Option<Row> = db
        .prepare("SELECT * FROM wl_entity_revisions WHERE id = ? AND site_id = ? LIMIT 1")
        .bind(vec![Param::Integer(id), Param::Integer(site_id)])
        .first()
        .await?;
    Ok(row.map(|r| row_to_revision(&r)))
}

/// Fetch one revision or 404.
pub async fn require_revision(
    db: &dyn Db,
    site_id: i64,
    id: i64,
) -> Result<EntityRevision, WordlessError> {
    get_revision(db, site_id, id)
        .await?
        .ok_or_else(|| not_found(&format!("Revision {id} not found.")))
}

/// Count revisions for an entity.
pub async fn count_revisions(
    db: &dyn Db,
    site_id: i64,
    kind: &str,
    entity_id: i64,
) -> Result<i64, WordlessError> {
    let row: Option<Row> = db
        .prepare(
            "SELECT COUNT(*) AS total FROM wl_entity_revisions
              WHERE site_id = ? AND entity_kind = ? AND entity_id = ?",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(kind.to_string()),
            Param::Integer(entity_id),
        ])
        .first()
        .await?;
    Ok(crate::count_total(&row))
}

fn count_total(row: &Option<Row>) -> i64 {
    row.as_ref().map(|r| row_int(r, "total")).unwrap_or(0)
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
    fn snapshot_list_get_roundtrip() {
        let db = TestDb::new();
        let snap = serde_json::json!({"id": 7, "name": "Wolf Hoodie", "priceMinor": 25000});
        let r1 = run(snapshot(
            &db,
            1,
            KIND_PRODUCT,
            7,
            42,
            "Updated price",
            &snap.to_string(),
        ))
        .unwrap();
        assert_eq!(r1.entity_kind, KIND_PRODUCT);
        assert_eq!(r1.author_id, 42);
        assert_eq!(r1.label, "Updated price");
        assert_eq!(r1.snapshot_json, snap.to_string());
        assert!(!r1.created_at.is_empty());

        let r2 = run(snapshot(
            &db,
            1,
            KIND_PRODUCT,
            7,
            42,
            "Updated stock",
            r#"{"id":7,"name":"Wolf Hoodie","priceMinor":27000}"#,
        ))
        .unwrap();
        assert!(r2.id > r1.id);

        let list = run(list_revisions(&db, 1, KIND_PRODUCT, 7, 100)).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, r2.id); // newest first
        assert_eq!(list[1].id, r1.id);
        assert_eq!(run(count_revisions(&db, 1, KIND_PRODUCT, 7)).unwrap(), 2);
        // Another entity / another site sees nothing.
        assert_eq!(run(list_revisions(&db, 1, KIND_COURSE, 7, 100)).unwrap().len(), 0);
        assert_eq!(run(list_revisions(&db, 2, KIND_PRODUCT, 7, 100)).unwrap().len(), 0);

        let got = run(require_revision(&db, 1, r1.id)).unwrap();
        assert_eq!(got.snapshot_json, snap.to_string());
        assert!(run(require_revision(&db, 1, 99999)).is_err());
    }
}
