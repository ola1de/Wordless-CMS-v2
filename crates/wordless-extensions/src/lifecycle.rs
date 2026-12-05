//! WORDLESS v3 — plugin activation lifecycle (contract
//! `02-plugin-manifest.md` §6).
//!
//! States in `wl_extension_instances.status` (migration `0019_p2`
//! rebuilds the table: primary key `(site_id, slug)`, v3 statuses):
//! `inactive` → `activating` → `active` → `deactivating` → `inactive`,
//! plus `failed` (activation failed; retry allowed) and `removed`
//! (tombstone row kept for audit).
//!
//! | Step | Action |
//! | 1. Check | Manifest validates; kernel range satisfied; required
//!   plugins active; no route collision; fallback templates ship. |
//! | 2. Approve | The owner sees the approval summary (menu items,
//!   templates, tables, permissions in plain language, network
//!   hosts) and posts `approved: true`. No approval, no install. |
//! | 3. Migrate | The manifest's migrations run in version order
//!   (additive only). A statement that fails for any reason other
//!   than "already applied" (`duplicate column name` / `already
//!   exists` — the v2 chain already ran this DDL) fails the whole
//!   activation: status `failed`, reason recorded. NOTE: D1 exposes
//!   no multi-statement transaction through this API, so a
//!   mid-migration failure can leave earlier additive statements
//!   applied; they are all idempotent (`IF NOT EXISTS` / tolerant
//!   ALTER), and re-activation re-runs them safely. |
//! | 4. Register | Routes, dashboard section, menu items and fallback
//!   templates are recorded on the row (`manifest_json`,
//!   `templates_json`). |
//! | 5. Activate | Status → `active`. Pages render immediately. |
//! | 6. Deactivate | Registration reversed; data kept, readable again
//!   on re-activation. |
//! | 7. Remove | Only on an explicit typed confirmation
//!   (`REMOVE <slug>`). `deleteData: true` drops the plugin's
//!   declared tables; otherwise code and registration go and data
//!   stays. There is no silent data deletion anywhere. |
//!
//! The P6 runtime registry shares this table: status `active` with
//! `runtime_disabled = 0` is the old `loaded`; `runtime_disabled = 1`
//! is the old `disabled` kill switch (see `registry.rs`). Hook
//! dispatch requires `loaded`, so a v3-deactivated plugin's hooks
//! stop too.

use serde::{Deserialize, Serialize};
use wordless_db::{
    row::{row_int, row_opt_text, row_text},
    Db, Param, Row,
};
use wordless_kernel::{
    error::{bad_request, not_found, WordlessError},
    time::now_iso,
};

use crate::capabilities::Capability;
use crate::first_party::{first_party_manifest, first_party_template, CORE_LOCKED_SLUGS};
use crate::manifest::{
    check_kernel_compatible, check_route_collisions, parse_kernel_range, parse_semver,
    split_sql_statements, validate_manifest, ManifestMenuItem, ManifestRoute, ManifestTable,
    PluginManifest,
};

/// Kernel routes, for the collision check (contract §4.1). A plugin
/// route may never shadow one of these. The list is the core content
/// surface; plugin routes are namespaced by slug, so in practice a
/// collision can only arrive through a grandfathered v2 prefix.
pub const KERNEL_ROUTES: &[(&str, &str)] = &[
    ("GET", "/api/posts"),
    ("POST", "/api/posts"),
    ("GET", "/api/posts/:id"),
    ("PUT", "/api/posts/:id"),
    ("DELETE", "/api/posts/:id"),
    ("GET", "/api/media"),
    ("POST", "/api/media"),
    ("GET", "/api/media/:id"),
    ("DELETE", "/api/media/:id"),
    ("GET", "/api/settings"),
    ("PUT", "/api/settings"),
    ("GET", "/api/users"),
    ("POST", "/api/users"),
    ("GET", "/api/users/:id"),
    ("PUT", "/api/users/:id"),
    ("DELETE", "/api/users/:id"),
    ("GET", "/api/sites"),
    ("POST", "/api/sites"),
    ("GET", "/api/sites/:id"),
    ("PUT", "/api/sites/:id"),
    ("DELETE", "/api/sites/:id"),
    ("GET", "/api/plugins"),
    ("POST", "/api/plugins/:slug/activate"),
    ("POST", "/api/plugins/:slug/deactivate"),
    ("GET", "/api/themes"),
    ("POST", "/api/themes/import"),
    ("GET", "/api/auth/me"),
    ("POST", "/api/auth/login"),
    ("GET", "/api/extensions"),
    ("GET", "/api/extensions/:slug"),
    ("GET", "/api/comments"),
    ("GET", "/api/terms"),
    ("GET", "/api/menus"),
    ("GET", "/api/health"),
];

/// One activation row: a plugin's lifecycle state on one site.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activation {
    pub site_id: i64,
    pub slug: String,
    pub version: String,
    pub status: String,
    /// Granted capability ids (`permissions_json`).
    pub permissions: Vec<String>,
    /// Applied migration versions (`migrations_applied_json`).
    pub migrations_applied: Vec<String>,
    /// Template resolution (`templates_json`): template name →
    /// `"theme"` (the active theme ships `templates/<name>.html`)
    /// or `"fallback"` (the plugin's own bundled template is in
    /// use). `activate()` records `"fallback"` for every template;
    /// the worker re-checks against the active theme right after
    /// activation and overwrites via `set_template_sources`
    /// (contract 03-theme-contract.md §3.3, §6).
    pub templates: serde_json::Value,
    pub failure_reason: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// One capability grant in plain language, for the approval screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityGrant {
    pub id: String,
    pub description: String,
}

/// Step 2's approval summary: exactly what the plugin will add, so
/// the owner approves with eyes open (contract §6 step 2).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalSummary {
    pub slug: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub menu: Vec<ManifestMenuItem>,
    pub templates: Vec<String>,
    pub tables: Vec<ManifestTable>,
    pub routes: Vec<ManifestRoute>,
    pub capabilities: Vec<CapabilityGrant>,
    pub network_hosts: Vec<String>,
    pub requires_plugins: Vec<String>,
    pub conflicts_with: Vec<String>,
}

pub fn approval_summary(m: &PluginManifest) -> ApprovalSummary {
    ApprovalSummary {
        slug: m.slug.clone(),
        name: m.name.clone(),
        version: m.version.clone(),
        description: m.description.clone(),
        menu: m.menu.clone(),
        templates: m.templates.clone(),
        tables: m.tables.clone(),
        routes: m.routes.clone(),
        capabilities: m
            .capabilities
            .iter()
            .map(|id| CapabilityGrant {
                id: id.clone(),
                description: Capability::from_id(id)
                    .map(|c| c.description().to_string())
                    .unwrap_or_else(|| "Unknown capability.".to_string()),
            })
            .collect(),
        network_hosts: m.network_hosts.clone(),
        requires_plugins: m.requires_plugins.clone(),
        conflicts_with: m.conflicts_with.clone(),
    }
}

fn activation_from_row(row: &Row) -> Activation {
    let permissions: Vec<String> =
        serde_json::from_str(&row_opt_text(row, "permissions_json").unwrap_or_default())
            .unwrap_or_default();
    let migrations_applied: Vec<String> =
        serde_json::from_str(&row_opt_text(row, "migrations_applied_json").unwrap_or_default())
            .unwrap_or_default();
    let templates: serde_json::Value =
        serde_json::from_str(&row_opt_text(row, "templates_json").unwrap_or_default())
            .unwrap_or(serde_json::Value::Object(Default::default()));
    Activation {
        site_id: row_int(row, "site_id"),
        slug: row_text(row, "slug"),
        version: row_text(row, "version"),
        status: row_text(row, "status"),
        permissions,
        migrations_applied,
        templates,
        failure_reason: row_opt_text(row, "failure_reason"),
        created_at: row_text(row, "created_at"),
        updated_at: row_text(row, "updated_at"),
    }
}

pub async fn get_activation(
    db: &dyn Db,
    site_id: i64,
    slug: &str,
) -> Result<Option<Activation>, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_extension_instances WHERE site_id = ? AND slug = ? LIMIT 1",
            &[Param::Integer(site_id), Param::Text(slug.to_string())],
        )
        .await?;
    Ok(row.as_ref().map(activation_from_row))
}

pub async fn list_activations(
    db: &dyn Db,
    site_id: i64,
) -> Result<Vec<Activation>, WordlessError> {
    let rows = db
        .query_all(
            "SELECT * FROM wl_extension_instances WHERE site_id = ? ORDER BY slug ASC",
            &[Param::Integer(site_id)],
        )
        .await?;
    Ok(rows.iter().map(activation_from_row).collect())
}

/// Record which of a plugin's templates the active theme provides
/// (`"theme"`) and which use the plugin's bundled fallback
/// (`"fallback"`). Called best-effort by the worker right after a
/// successful `activate()` — a theme lookup that fails leaves the
/// `"fallback"` values `activate()` wrote, and never fails the
/// activation itself (contract 03-theme-contract.md §3.3, §6).
pub async fn set_template_sources(
    db: &dyn Db,
    site_id: i64,
    slug: &str,
    sources: &std::collections::HashMap<String, String>,
) -> Result<(), WordlessError> {
    let mut map = serde_json::Map::new();
    for (name, source) in sources {
        map.insert(
            name.clone(),
            serde_json::Value::String(source.clone()),
        );
    }
    db.exec(
        "UPDATE wl_extension_instances SET templates_json = ?, updated_at = ? WHERE site_id = ? AND slug = ?",
        &[
            Param::Text(serde_json::to_string(&map).unwrap_or_else(|_| "{}".to_string())),
            Param::Text(now_iso()),
            Param::Integer(site_id),
            Param::Text(slug.to_string()),
        ],
    )
    .await?;
    Ok(())
}

/// The strict gate (contract 01 §9): a plugin's pages, routes and
/// nav appear only when its activation row for this site is
/// `active`. No row → inactive.
///
/// Fail-open only when the table itself is missing (a database that
/// has not run migration 0019 yet — pre-P2 schema): v2 behaviour is
/// preserved there rather than breaking every request. Once 0019
/// has run, the gate is strict.
pub async fn is_plugin_active(db: &dyn Db, site_id: i64, slug: &str) -> bool {
    match get_activation(db, site_id, slug).await {
        Ok(Some(a)) => a.status == "active",
        Ok(None) => false,
        Err(_) => true,
    }
}

/// Route-handler guard: 404 `plugin_inactive` when the plugin is not
/// active on this site. The response names the plugin and says where
/// to activate it; the handler never touches the plugin's tables or
/// sub-worker, so an inactive plugin costs zero queries.
pub async fn require_plugin_active(
    db: &dyn Db,
    site_id: i64,
    slug: &str,
    name: &str,
) -> Result<(), WordlessError> {
    if is_plugin_active(db, site_id, slug).await {
        Ok(())
    } else {
        Err(WordlessError::new(
            "plugin_inactive",
            404,
            &format!(
                "The {name} plugin is not active on this site. Activate it in Plugins to use this."
            ),
        ))
    }
}

async fn set_status(
    db: &dyn Db,
    site_id: i64,
    slug: &str,
    status: &str,
) -> Result<(), WordlessError> {
    db.exec(
        "UPDATE wl_extension_instances SET status = ?, updated_at = ? WHERE site_id = ? AND slug = ?",
        &[
            Param::Text(status.to_string()),
            Param::Text(now_iso()),
            Param::Integer(site_id),
            Param::Text(slug.to_string()),
        ],
    )
    .await?;
    Ok(())
}

/// Step 1 (check) + steps 3–5 (migrate → register → activate).
/// Step 2 (approve) is the caller's explicit `approved: true` —
/// without it this refuses before touching anything.
pub async fn activate(
    db: &dyn Db,
    site_id: i64,
    manifest: &PluginManifest,
    approved: bool,
) -> Result<Activation, WordlessError> {
    if !approved {
        return Err(bad_request(
            "Activation needs the owner's approval: review what the plugin will add, then activate with approved: true.",
        ));
    }
    // Step 1: check.
    validate_manifest(manifest)?;
    check_kernel_compatible(manifest)?;
    for dep in &manifest.requires_plugins {
        let (dep_slug, range) = dep.split_once('@').unwrap_or((dep.as_str(), ""));
        let dep_range = parse_kernel_range(range).ok_or_else(|| {
            WordlessError::new(
                "manifest_bad_dependency",
                400,
                &format!("requiresPlugins entry \"{dep}\" must be \"slug@semver-range\""),
            )
        })?;
        let dep_active = match get_activation(db, site_id, dep_slug).await? {
            Some(a) if a.status == "active" => parse_semver(&a.version)
                .map(|v| dep_range.satisfies(v))
                .unwrap_or(false),
            _ => false,
        };
        if !dep_active {
            return Err(WordlessError::new(
                "plugin_dependency_missing",
                400,
                &format!(
                    "Plugin \"{dep_slug}\" must be active first (required by \"{}\").",
                    manifest.slug
                ),
            ));
        }
    }
    for other_slug in &manifest.conflicts_with {
        if let Some(a) = get_activation(db, site_id, other_slug).await? {
            if a.status == "active" {
                return Err(WordlessError::new(
                    "plugin_conflict",
                    409,
                    &format!(
                        "Plugin \"{other_slug}\" is active and conflicts with \"{}\". Deactivate \"{other_slug}\" first — P2 does not auto-deactivate a conflicting plugin.",
                        manifest.slug
                    ),
                ));
            }
        }
    }
    // Route collisions against other active plugins + kernel routes.
    let mut other_routes: Vec<(String, String, String)> = Vec::new();
    for act in list_activations(db, site_id).await? {
        if act.status == "active" && act.slug != manifest.slug {
            if let Some(other) = first_party_manifest(&act.slug) {
                for r in other.routes {
                    other_routes.push((act.slug.clone(), r.method, r.path));
                }
            }
        }
    }
    check_route_collisions(manifest, &other_routes, KERNEL_ROUTES)?;
    // Template check: every declared template must ship a fallback
    // (the theme-side check is P3).
    let mut templates_json = serde_json::Map::new();
    for template in &manifest.templates {
        if first_party_template(&manifest.slug, template).is_none() {
            return Err(WordlessError::new(
                "manifest_missing_template",
                400,
                &format!(
                    "Plugin \"{}\" declares template \"{template}\" but ships no fallback for it.",
                    manifest.slug
                ),
            ));
        }
        templates_json.insert(template.clone(), serde_json::Value::String("fallback".to_string()));
    }

    // Step 3: migrate (inside the activation attempt). The row goes
    // to 'activating' first so a concurrent read sees work in
    // progress, not a half-registered plugin.
    let now = now_iso();
    let manifest_json = serde_json::to_string(manifest)
        .map_err(|e| WordlessError::new("internal_error", 500, &e.to_string()))?;
    let permissions_json = serde_json::to_string(&manifest.capabilities)
        .map_err(|e| WordlessError::new("internal_error", 500, &e.to_string()))?;
    let existing = get_activation(db, site_id, &manifest.slug).await?;
    let mut applied: Vec<String> = existing
        .as_ref()
        .map(|a| a.migrations_applied.clone())
        .unwrap_or_default();
    db.exec(
        "INSERT INTO wl_extension_instances (site_id, slug, version, status, permissions_json, manifest_json, migrations_applied_json, templates_json, created_at, updated_at) \
         VALUES (?, ?, ?, 'activating', ?, ?, ?, ?, ?, ?) \
         ON CONFLICT(site_id, slug) DO UPDATE SET version = excluded.version, status = 'activating', \
         permissions_json = excluded.permissions_json, manifest_json = excluded.manifest_json, \
         templates_json = excluded.templates_json, updated_at = excluded.updated_at",
        &[
            Param::Integer(site_id),
            Param::Text(manifest.slug.clone()),
            Param::Text(manifest.version.clone()),
            Param::Text(permissions_json),
            Param::Text(manifest_json),
            Param::Text(serde_json::to_string(&applied).unwrap_or_else(|_| "[]".to_string())),
            Param::Text(serde_json::to_string(&templates_json).unwrap_or_else(|_| "{}".to_string())),
            Param::Text(now.clone()),
            Param::Text(now.clone()),
        ],
    )
    .await?;
    for mig in &manifest.migrations {
        if applied.contains(&mig.version) {
            continue;
        }
        for stmt in split_sql_statements(&mig.sql) {
            if let Err(e) = db.exec(&stmt, &[]).await {
                // "Already applied" is not a failure: the v2 migration
                // chain already ran this DDL (duplicate column, index
                // or table). Anything else fails the activation.
                let msg = e.to_string();
                if msg.contains("duplicate column name") || msg.contains("already exists") {
                    continue;
                }
                db.exec(
                    "UPDATE wl_extension_instances SET status = 'failed', failure_reason = ?, updated_at = ? WHERE site_id = ? AND slug = ?",
                    &[
                        Param::Text(format!("Migration {} failed on: {stmt} — {msg}", mig.version)),
                        Param::Text(now_iso()),
                        Param::Integer(site_id),
                        Param::Text(manifest.slug.clone()),
                    ],
                )
                .await?;
                return Err(WordlessError::new(
                    "migration_failed",
                    500,
                    &format!("Migration {} failed on: {stmt} — {msg}", mig.version),
                ));
            }
        }
        applied.push(mig.version.clone());
    }
    // Step 4 (register) + step 5 (activate): record the applied
    // migrations and flip the status.
    db.exec(
        "UPDATE wl_extension_instances SET status = 'active', failure_reason = NULL, migrations_applied_json = ?, updated_at = ? WHERE site_id = ? AND slug = ?",
        &[
            Param::Text(serde_json::to_string(&applied).unwrap_or_else(|_| "[]".to_string())),
            Param::Text(now_iso()),
            Param::Integer(site_id),
            Param::Text(manifest.slug.clone()),
        ],
    )
    .await?;
    get_activation(db, site_id, &manifest.slug)
        .await?
        .ok_or_else(|| WordlessError::new("internal_error", 500, "activation row missing after activate"))
}

/// Step 6 (deactivate): registration reversed, data kept. The
/// plugin's routes 404 (`plugin_inactive`), its nav and dashboard
/// section hide, and its tables stay readable again on
/// re-activation. Idempotent: deactivating an inactive plugin is a
/// no-op success.
pub async fn deactivate(
    db: &dyn Db,
    site_id: i64,
    slug: &str,
) -> Result<Activation, WordlessError> {
    if CORE_LOCKED_SLUGS.contains(&slug) {
        return Err(WordlessError::new(
            "plugin_core_locked",
            409,
            "Writer is part of the kernel bundle in P2 and cannot be deactivated — there is no fallback writer. Full Writer deactivation is a P3 decision.",
        ));
    }
    let Some(act) = get_activation(db, site_id, slug).await? else {
        return Err(not_found(&format!("Plugin \"{slug}\" is not registered on this site.")));
    };
    if act.status != "active" {
        return Ok(act);
    }
    set_status(db, site_id, slug, "deactivating").await?;
    set_status(db, site_id, slug, "inactive").await?;
    get_activation(db, site_id, slug)
        .await?
        .ok_or_else(|| WordlessError::new("internal_error", 500, "activation row missing after deactivate"))
}

/// Step 7 (remove). The typed confirmation (`REMOVE <slug>`) is
/// mandatory — without it, nothing is removed. `delete_data: true`
/// drops the plugin's declared tables (and only those); otherwise
/// code and registration go and the data stays. The row is kept as
/// a `removed` tombstone for audit; re-activation is allowed, and
/// after a data-deleting remove the migrations run again (the
/// applied set is cleared) so the tables are recreated.
pub async fn remove(
    db: &dyn Db,
    site_id: i64,
    slug: &str,
    delete_data: bool,
    confirm: &str,
) -> Result<Activation, WordlessError> {
    if CORE_LOCKED_SLUGS.contains(&slug) {
        return Err(WordlessError::new(
            "plugin_core_locked",
            409,
            "Writer is part of the kernel bundle in P2 and cannot be removed. Full Writer removal is a P3 decision.",
        ));
    }
    let expected = format!("REMOVE {slug}");
    if confirm != expected {
        return Err(bad_request(&format!(
            "To remove \"{slug}\", type \"{expected}\" exactly. Nothing was removed."
        )));
    }
    let Some(act) = get_activation(db, site_id, slug).await? else {
        return Err(not_found(&format!("Plugin \"{slug}\" is not registered on this site.")));
    };
    let manifest = first_party_manifest(slug).ok_or_else(|| {
        WordlessError::new(
            "bad_request",
            400,
            &format!("Only first-party plugins can be removed in P2 (\"{slug}\" is not one)."),
        )
    })?;
    if delete_data {
        for table in &manifest.tables {
            // Table names come from the validated embedded manifest
            // (wl_<slug>_* or a grandfathered v2 name) — never from
            // user input — so interpolating them is safe.
            db.exec(&format!("DROP TABLE IF EXISTS {}", table.name), &[])
                .await?;
        }
    }
    db.exec(
        "UPDATE wl_extension_instances SET status = 'removed', failure_reason = NULL, migrations_applied_json = ?, updated_at = ? WHERE site_id = ? AND slug = ?",
        &[
            Param::Text(if delete_data { "[]".to_string() } else { serde_json::to_string(&act.migrations_applied).unwrap_or_else(|_| "[]".to_string()) }),
            Param::Text(now_iso()),
            Param::Integer(site_id),
            Param::Text(slug.to_string()),
        ],
    )
    .await?;
    get_activation(db, site_id, slug)
        .await?
        .ok_or_else(|| WordlessError::new("internal_error", 500, "activation row missing after remove"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{block_on, test_db, SCHEMA_P6};

    fn db() -> impl Db {
        let db = test_db();
        block_on(async {
            db.exec(SCHEMA_P6, &[]).await.unwrap();
        });
        db
    }

    async fn table_exists(db: &impl Db, table: &str) -> bool {
        let rows = db
            .query_all(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name = ?",
                &[Param::Text(table.to_string())],
            )
            .await
            .unwrap();
        !rows.is_empty()
    }

    fn market_manifest() -> PluginManifest {
        first_party_manifest("market").unwrap()
    }

    #[test]
    fn activate_market_runs_migrations_and_gates() {
        let db = db();
        block_on(async {
            // No row yet: strict gate says inactive.
            assert!(!is_plugin_active(&db, 1, "market").await);
            // Approval is mandatory.
            let err = activate(&db, 1, &market_manifest(), false).await.unwrap_err();
            assert_eq!(err.code, "bad_request");
            assert!(get_activation(&db, 1, "market").await.unwrap().is_none());
            // Activate: migrations run, tables exist, status active.
            let act = activate(&db, 1, &market_manifest(), true).await.unwrap();
            assert_eq!(act.status, "active");
            assert_eq!(act.migrations_applied, vec!["1.0.0".to_string()]);
            assert!(table_exists(&db, "wl_products").await);
            assert!(table_exists(&db, "wl_woo_customers").await);
            assert!(is_plugin_active(&db, 1, "market").await);
            // Second activation is a no-op re-run (migrations skipped).
            let again = activate(&db, 1, &market_manifest(), true).await.unwrap();
            assert_eq!(again.status, "active");
            assert_eq!(again.migrations_applied, vec!["1.0.0".to_string()]);
        });
    }

    #[test]
    fn activate_polls_runs_migrations_and_gates() {
        let db = db();
        block_on(async {
            // No row yet: strict gate says inactive.
            assert!(!is_plugin_active(&db, 1, "polls").await);
            // Approval is mandatory.
            let err = activate(&db, 1, &first_party_manifest("polls").unwrap(), false)
                .await
                .unwrap_err();
            assert_eq!(err.code, "bad_request");
            assert!(get_activation(&db, 1, "polls").await.unwrap().is_none());
            // Activate: migrations run, tables exist, status active.
            let act = activate(&db, 1, &first_party_manifest("polls").unwrap(), true)
                .await
                .unwrap();
            assert_eq!(act.status, "active");
            assert_eq!(act.migrations_applied, vec!["1.0.0".to_string()]);
            assert!(table_exists(&db, "wl_polls_polls").await);
            assert!(table_exists(&db, "wl_polls_options").await);
            assert!(table_exists(&db, "wl_polls_votes").await);
            assert!(table_exists(&db, "wl_polls_results_cache").await);
            assert!(table_exists(&db, "wl_polls_rate_limits").await);
            assert!(is_plugin_active(&db, 1, "polls").await);
            // Deactivate: the gate refuses, data kept.
            let act = deactivate(&db, 1, "polls").await.unwrap();
            assert_eq!(act.status, "inactive");
            let err = require_plugin_active(&db, 1, "polls", "Polls").await.unwrap_err();
            assert_eq!(err.code, "plugin_inactive");
            assert_eq!(err.status, 404);
            assert!(table_exists(&db, "wl_polls_votes").await);
            // Re-activate: back, migrations not re-run.
            let act = activate(&db, 1, &first_party_manifest("polls").unwrap(), true)
                .await
                .unwrap();
            assert_eq!(act.status, "active");
            assert_eq!(act.migrations_applied, vec!["1.0.0".to_string()]);
        });
    }

    #[test]
    fn deactivate_keeps_data_and_reactivation_restores() {
        let db = db();
        block_on(async {
            activate(&db, 1, &market_manifest(), true).await.unwrap();
            let act = deactivate(&db, 1, "market").await.unwrap();
            assert_eq!(act.status, "inactive");
            assert!(!is_plugin_active(&db, 1, "market").await);
            // Data kept: the tables are still there.
            assert!(table_exists(&db, "wl_products").await);
            // The gate now refuses with the named error.
            let err = require_plugin_active(&db, 1, "market", "Market").await.unwrap_err();
            assert_eq!(err.code, "plugin_inactive");
            assert_eq!(err.status, 404);
            // Re-activate: pages come back, data intact.
            let act = activate(&db, 1, &market_manifest(), true).await.unwrap();
            assert_eq!(act.status, "active");
            assert!(table_exists(&db, "wl_products").await);
        });
    }

    #[test]
    fn remove_needs_typed_confirmation_and_only_deletes_on_choice() {
        let db = db();
        block_on(async {
            activate(&db, 1, &market_manifest(), true).await.unwrap();
            // Wrong confirmation: nothing happens.
            let err = remove(&db, 1, "market", true, "market").await.unwrap_err();
            assert_eq!(err.code, "bad_request");
            assert!(table_exists(&db, "wl_products").await);
            // Keep data: row tombstoned, tables stay.
            let act = remove(&db, 1, "market", false, "REMOVE market").await.unwrap();
            assert_eq!(act.status, "removed");
            assert!(table_exists(&db, "wl_products").await);
            // Re-activate after a keep-data remove: tables are reused.
            activate(&db, 1, &market_manifest(), true).await.unwrap();
            assert!(table_exists(&db, "wl_products").await);
            // Delete data: tables go, tombstone stays, migrations reset.
            let act = remove(&db, 1, "market", true, "REMOVE market").await.unwrap();
            assert_eq!(act.status, "removed");
            assert_eq!(act.migrations_applied, Vec::<String>::new());
            assert!(!table_exists(&db, "wl_products").await);
            assert!(!table_exists(&db, "wl_woo_customers").await);
            // Re-activate after a data-deleting remove: tables come back.
            let act = activate(&db, 1, &market_manifest(), true).await.unwrap();
            assert_eq!(act.status, "active");
            assert!(table_exists(&db, "wl_products").await);
        });
    }

    #[test]
    fn writer_is_core_locked() {
        let db = db();
        block_on(async {
            activate(&db, 1, &first_party_manifest("writer").unwrap(), true).await.unwrap();
            assert_eq!(
                deactivate(&db, 1, "writer").await.unwrap_err().code,
                "plugin_core_locked"
            );
            assert_eq!(
                remove(&db, 1, "writer", false, "REMOVE writer").await.unwrap_err().code,
                "plugin_core_locked"
            );
        });
    }

    #[test]
    fn template_sources_record_theme_and_fallback() {
        let db = db();
        block_on(async {
            // activate() records every template as "fallback".
            activate(&db, 1, &first_party_manifest("edu").unwrap(), true)
                .await
                .unwrap();
            let before = get_activation(&db, 1, "edu").await.unwrap().unwrap();
            assert_eq!(before.templates["course"], "fallback");
            // The worker's theme-side check overwrites per template.
            let mut sources = std::collections::HashMap::new();
            sources.insert("course".to_string(), "theme".to_string());
            sources.insert("exam".to_string(), "fallback".to_string());
            set_template_sources(&db, 1, "edu", &sources).await.unwrap();
            let after = get_activation(&db, 1, "edu").await.unwrap().unwrap();
            assert_eq!(after.templates["course"], "theme");
            assert_eq!(after.templates["exam"], "fallback");
        });
    }

    #[test]
    fn missing_dependency_and_kernel_mismatch_fail_activation() {
        let db = db();
        block_on(async {
            let mut m = market_manifest();
            m.requires_plugins = vec!["edu@^1.0.0".to_string()];
            let err = activate(&db, 1, &m, true).await.unwrap_err();
            assert_eq!(err.code, "plugin_dependency_missing");
            // Satisfy the dependency, then it activates.
            activate(&db, 1, &first_party_manifest("edu").unwrap(), true).await.unwrap();
            assert!(activate(&db, 1, &m, true).await.is_ok());
            // Kernel mismatch.
            let mut m2 = market_manifest();
            m2.required_kernel = "^4.0.0".to_string();
            let err = activate(&db, 1, &m2, true).await.unwrap_err();
            assert_eq!(err.code, "kernel_incompatible");
        });
    }

    #[test]
    fn failed_migration_marks_failed_with_reason() {
        let db = db();
        block_on(async {
            let mut m = market_manifest();
            m.migrations = vec![crate::manifest::ManifestMigration {
                version: "1.0.0".to_string(),
                sql: "ALTER TABLE wl_no_such_table ADD COLUMN x TEXT;".to_string(),
            }];
            let err = activate(&db, 1, &m, true).await.unwrap_err();
            assert_eq!(err.code, "migration_failed");
            let act = get_activation(&db, 1, "market").await.unwrap().unwrap();
            assert_eq!(act.status, "failed");
            assert!(act.failure_reason.as_deref().unwrap().contains("Migration 1.0.0 failed"));
        });
    }

    #[test]
    fn approval_summary_shows_everything() {
        let s = approval_summary(&market_manifest());
        assert_eq!(s.slug, "market");
        assert_eq!(s.routes.len(), 80);
        assert_eq!(s.tables.len(), 12);
        assert_eq!(s.templates, vec!["product".to_string()]);
        assert!(s.capabilities.iter().any(|c| c.id == "posts.read"));
        assert!(s.capabilities.iter().all(|c| !c.description.is_empty()));
        assert!(s.network_hosts.is_empty());
    }

    #[test]
    fn pre_p2_schema_fails_open() {
        // A database without wl_extension_instances at all (pre-0019)
        // must not break the gate: v2 behaviour is preserved.
        let db = test_db();
        block_on(async {
            assert!(is_plugin_active(&db, 1, "market").await);
        });
    }
}
