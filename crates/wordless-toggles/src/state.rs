//! Toggle state: storage, effective-value resolution, dependency
//! evaluation, and the per-request effect checks (contract §2–§4, §7).
//!
//! Storage (contract §3): one option key per toggle.
//! - Site value: `wl_toggle_<id>` — site 1 in `wp_options`, sites > 1
//!   in `wl_site_options`.
//! - Network default: `wl_toggle_network_<id>` — always `wp_options`.
//! - Value: JSON `{"enabled": bool, "changed_by": <user id>,
//!   "changed_at": "<UTC ISO-8601>"}`.
//!
//! Reads use the `query_one` / `exec` primitives only (the same
//! reason `wordless-multisite` gives: in-memory test doubles
//! implement only the primitives). A missing table or a bad row never
//! fails a read — it falls through to the next source, so a toggle
//! check can never break the request it guards.

use serde::{Deserialize, Serialize};
use wordless_db::row::{row_opt_text, row_text};
use wordless_db::{Db, Param};
use wordless_kernel::error::WordlessError;
use wordless_kernel::time::now_iso;

use crate::registry::{find, Dependency, ToggleDef, ToggleKind};

/// Where an effective value came from (contract §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ToggleSource {
    /// Set for this site.
    Site,
    /// Inherited from the network default.
    Network,
    /// The catalogue default — nothing stored anywhere.
    Default,
}

/// A stored toggle value (contract §3).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredToggle {
    pub enabled: bool,
    #[serde(default)]
    pub changed_by: Option<i64>,
    #[serde(default)]
    pub changed_at: Option<String>,
}

/// The resolved state of one toggle for one site.
#[derive(Debug, Clone, Serialize)]
pub struct ToggleState {
    pub enabled: bool,
    pub source: ToggleSource,
    pub changed_by: Option<i64>,
    pub changed_at: Option<String>,
}

/// The live inputs a dependency is evaluated against (contract §2).
/// The caller supplies these — the toggles crate never reads mail or
/// integration settings itself, so it stays free of those crates.
#[derive(Debug, Clone, Default)]
pub struct DependencyStatus {
    /// A mail provider other than Mock is configured.
    pub mail_configured: bool,
    /// An analytics provider + measurement id are configured.
    pub analytics_configured: bool,
    /// Plugin slugs that are `active` on this site.
    pub active_plugins: Vec<String>,
}

impl DependencyStatus {
    pub fn dependency_met(&self, dep: &Dependency) -> bool {
        match dep {
            Dependency::MailConfigured => self.mail_configured,
            Dependency::AnalyticsConfigured => self.analytics_configured,
            Dependency::PluginActive { slug } => {
                self.active_plugins.iter().any(|s| s == slug)
            }
        }
    }
}

/// One toggle as the Toggles screen shows it (contract §9).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleView {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub group: &'static str,
    pub kind: ToggleKind,
    pub plugin_slug: Option<&'static str>,
    pub destructive: bool,
    pub default_value: bool,
    pub enabled: bool,
    pub source: ToggleSource,
    /// False when a dependency is unmet (or the toggle is locked) —
    /// the screen renders the switch disabled with `unavailable_reason`.
    pub available: bool,
    pub unavailable_reason: Option<String>,
    pub effect: &'static str,
    pub effect_note: Option<&'static str>,
    pub changed_by: Option<i64>,
    /// Display name for `changed_by`, filled in by the route layer
    /// (one `wp_users` lookup for the whole list). `None` here means
    /// "not resolved yet" — the route layer sets it, or leaves it
    /// `None` when the user row is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_by_name: Option<String>,
    pub changed_at: Option<String>,
    /// Plugin toggles only: the approval summary the owner sees
    /// before switching a plugin on (contract §5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval: Option<PluginApproval>,
}

/// Approval summary for a plugin toggle (contract §5): what the
/// plugin will add, in plain language. Filled in by the worker,
/// which reads the manifest; `None` here means "not supplied".
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginApproval {
    pub capabilities: Vec<String>,
    pub tables: Vec<String>,
    pub menu: Vec<String>,
}

fn site_key(id: &str) -> String {
    format!("wl_toggle_{id}")
}

fn network_key(id: &str) -> String {
    format!("wl_toggle_network_{id}")
}

/// Read one raw option row without failing on a missing table: the
/// multisite helpers (`get_site_option`) return the error, and a
/// toggle check must never break the request it guards.
async fn read_wp_option(db: &dyn Db, key: &str) -> Option<String> {
    let row = db
        .query_one(
            "SELECT option_value FROM wp_options WHERE option_name = ? LIMIT 1",
            &[Param::Text(key.to_string())],
        )
        .await
        .ok()?;
    row.map(|r| row_text(&r, "option_value"))
}

async fn read_site_option(db: &dyn Db, site_id: i64, key: &str) -> Option<String> {
    let row = db
        .query_one(
            "SELECT option_value FROM wl_site_options WHERE site_id = ? AND option_name = ? LIMIT 1",
            &[Param::Integer(site_id), Param::Text(key.to_string())],
        )
        .await
        .ok()?;
    row.map(|r| row_text(&r, "option_value"))
}

fn parse_stored(raw: &str) -> Option<StoredToggle> {
    serde_json::from_str::<StoredToggle>(raw).ok()
}

/// Read the site value for a toggle (no fallback): site 1 reads
/// `wp_options`, other sites read `wl_site_options`.
async fn read_site_value(db: &dyn Db, site_id: i64, id: &str) -> Option<StoredToggle> {
    let key = site_key(id);
    let raw = if site_id == 1 {
        read_wp_option(db, &key).await?
    } else {
        read_site_option(db, site_id, &key).await?
    };
    parse_stored(&raw)
}

/// Read the network default for a toggle.
async fn read_network_value(db: &dyn Db, id: &str) -> Option<StoredToggle> {
    let raw = read_wp_option(db, &network_key(id)).await?;
    parse_stored(&raw)
}

/// Read a delegated toggle's value from its owning option key
/// (contract §6), site-scoped with the network fallback the owning
/// feature already uses. Returns the plain boolean; change metadata
/// for delegated toggles comes from the audit log, not the option.
async fn read_delegated_value(db: &dyn Db, site_id: i64, def: &ToggleDef) -> bool {
    let Some(key) = def.delegated_key else {
        return def.default;
    };
    // Site value first, then the wp_options (network) value, then the
    // catalogue default — the same order the owning feature reads.
    let raw = if site_id == 1 {
        read_wp_option(db, key).await
    } else {
        match read_site_option(db, site_id, key).await {
            Some(v) => Some(v),
            None => read_wp_option(db, key).await,
        }
    };
    let Some(raw) = raw else {
        return def.default;
    };
    match serde_json::from_str::<serde_json::Value>(&raw) {
        Ok(serde_json::Value::Bool(b)) => b,
        Ok(_) => def.default,
        Err(_) => def.default,
    }
}

/// The effective state of one toggle for one site (contract §3).
/// Plugin toggles are NOT resolved here — their state is the
/// activation lifecycle and the caller passes it in (§5).
pub async fn get_toggle_state(db: &dyn Db, site_id: i64, def: &ToggleDef) -> ToggleState {
    if def.kind == ToggleKind::Delegated {
        return ToggleState {
            enabled: read_delegated_value(db, site_id, def).await,
            source: ToggleSource::Site,
            changed_by: None,
            changed_at: None,
        };
    }
    if let Some(v) = read_site_value(db, site_id, def.id).await {
        return ToggleState {
            enabled: v.enabled,
            source: ToggleSource::Site,
            changed_by: v.changed_by,
            changed_at: v.changed_at,
        };
    }
    if let Some(v) = read_network_value(db, def.id).await {
        return ToggleState {
            enabled: v.enabled,
            source: ToggleSource::Network,
            changed_by: v.changed_by,
            changed_at: v.changed_at,
        };
    }
    ToggleState {
        enabled: def.default,
        source: ToggleSource::Default,
        changed_by: None,
        changed_at: None,
    }
}

/// The effective on/off value of one toggle for one site. Unknown
/// ids are off (fail closed — an unknown switch must not enable
/// something). Plugin toggles are resolved by the caller and passed
/// through `get_plugin_state` instead.
pub async fn is_enabled(db: &dyn Db, site_id: i64, id: &str) -> bool {
    let Some(def) = find(id) else {
        return false;
    };
    if def.kind == ToggleKind::Plugin {
        // Plugin state lives in wl_extension_instances; without it
        // the caller must use is_plugin_enabled below.
        return false;
    }
    get_toggle_state(db, site_id, def).await.enabled
}

/// Per-request effect checks (contract §7). Each is one toggle read;
/// a missing table or bad row falls through to the catalogue
/// default, so the check never breaks the request it guards.
pub async fn maintenance_enabled(db: &dyn Db, site_id: i64) -> bool {
    is_enabled(db, site_id, "maintenance").await
}

pub async fn coming_soon_enabled(db: &dyn Db, site_id: i64) -> bool {
    is_enabled(db, site_id, "coming_soon").await
}

pub async fn mail_enabled(db: &dyn Db, site_id: i64) -> bool {
    is_enabled(db, site_id, "mail").await
}

pub async fn ai_enabled(db: &dyn Db, site_id: i64) -> bool {
    is_enabled(db, site_id, "ai").await
}

pub async fn public_api_enabled(db: &dyn Db, site_id: i64) -> bool {
    is_enabled(db, site_id, "public_api").await
}

pub async fn search_indexing_enabled(db: &dyn Db, site_id: i64) -> bool {
    is_enabled(db, site_id, "search_indexing").await
}

pub async fn analytics_enabled(db: &dyn Db, site_id: i64) -> bool {
    is_enabled(db, site_id, "analytics").await
}

pub async fn comment_notifications_enabled(db: &dyn Db, site_id: i64) -> bool {
    is_enabled(db, site_id, "comment_notifications").await
}

/// Comments on/off for a post type (`"post"` or `"page"`).
/// Unknown types fall back to the posts switch.
pub async fn comments_enabled(db: &dyn Db, site_id: i64, post_type: &str) -> bool {
    let id = if post_type == "page" {
        "comments_pages"
    } else {
        "comments_posts"
    };
    is_enabled(db, site_id, id).await
}

/// Plugin on/off from the activation lifecycle (contract §5): the
/// plugin is on exactly when its `wl_extension_instances` row for
/// this site has status `active`. A missing table or a missing row
/// means off — except for Writer, which is core-locked and always
/// on. (Mirrors `wordless-extensions::is_plugin_active` without
/// taking the dependency, so this crate stays usable from the mail,
/// render, and SEO crates.)
pub async fn is_plugin_enabled(db: &dyn Db, site_id: i64, slug: &str) -> bool {
    if slug == "writer" {
        return true;
    }
    let row = db
        .query_one(
            "SELECT status FROM wl_extension_instances WHERE site_id = ? AND slug = ? LIMIT 1",
            &[Param::Integer(site_id), Param::Text(slug.to_string())],
        )
        .await;
    match row {
        Ok(Some(r)) => row_text(&r, "status") == "active",
        _ => false,
    }
}

/// Write a core toggle value. `scope` is `"site"` (this site only)
/// or `"network"` (the default every site without its own value
/// inherits). Returns the stored value. The caller audits the change.
pub async fn set_toggle(
    db: &dyn Db,
    site_id: i64,
    def: &ToggleDef,
    enabled: bool,
    scope: &str,
    actor_id: i64,
) -> Result<StoredToggle, WordlessError> {
    let stored = StoredToggle {
        enabled,
        changed_by: Some(actor_id),
        changed_at: Some(now_iso()),
    };
    let json = serde_json::to_string(&stored)
        .map_err(|e| WordlessError::new("internal_error", 500, &e.to_string()))?;
    if scope == "network" {
        db.exec(
            "INSERT INTO wp_options (option_name, option_value, autoload) VALUES (?, ?, 'yes') \
             ON CONFLICT(option_name) DO UPDATE SET option_value = excluded.option_value",
            &[
                Param::Text(network_key(def.id)),
                Param::Text(json),
            ],
        )
        .await
        .map_err(WordlessError::from)?;
        return Ok(stored);
    }
    if scope != "site" {
        return Err(WordlessError::new(
            "toggle_scope_invalid",
            400,
            "Scope must be \"site\" or \"network\".",
        ));
    }
    if site_id == 1 {
        db.exec(
            "INSERT INTO wp_options (option_name, option_value, autoload) VALUES (?, ?, 'yes') \
             ON CONFLICT(option_name) DO UPDATE SET option_value = excluded.option_value",
            &[Param::Text(site_key(def.id)), Param::Text(json)],
        )
        .await
        .map_err(WordlessError::from)?;
    } else {
        db.exec(
            "INSERT INTO wl_site_options (site_id, option_name, option_value) VALUES (?, ?, ?) \
             ON CONFLICT(site_id, option_name) DO UPDATE SET option_value = excluded.option_value",
            &[
                Param::Integer(site_id),
                Param::Text(site_key(def.id)),
                Param::Text(json),
            ],
        )
        .await
        .map_err(WordlessError::from)?;
    }
    Ok(stored)
}

/// Write a delegated toggle's value through its owning option key
/// (contract §6), site-scoped exactly as the owning feature reads
/// it. No change metadata is stored — it lives in the audit log.
pub async fn set_delegated_toggle(
    db: &dyn Db,
    site_id: i64,
    def: &ToggleDef,
    enabled: bool,
) -> Result<(), WordlessError> {
    let Some(key) = def.delegated_key else {
        return Err(WordlessError::new(
            "internal_error",
            500,
            "Not a delegated toggle.",
        ));
    };
    let json = serde_json::to_string(&enabled)
        .map_err(|e| WordlessError::new("internal_error", 500, &e.to_string()))?;
    if site_id == 1 {
        db.exec(
            "INSERT INTO wp_options (option_name, option_value, autoload) VALUES (?, ?, 'yes') \
             ON CONFLICT(option_name) DO UPDATE SET option_value = excluded.option_value",
            &[Param::Text(key.to_string()), Param::Text(json)],
        )
        .await
        .map_err(WordlessError::from)?;
    } else {
        db.exec(
            "INSERT INTO wl_site_options (site_id, option_name, option_value) VALUES (?, ?, ?) \
             ON CONFLICT(site_id, option_name) DO UPDATE SET option_value = excluded.option_value",
            &[
                Param::Integer(site_id),
                Param::Text(key.to_string()),
                Param::Text(json),
            ],
        )
        .await
        .map_err(WordlessError::from)?;
    }
    Ok(())
}

/// Delete a site's value for a core toggle, so the site inherits the
/// network default (or the catalogue default) again. Returns true
/// when a row was removed. Plugin and delegated toggles have no site
/// value in this store.
pub async fn reset_toggle(
    db: &dyn Db,
    site_id: i64,
    def: &ToggleDef,
) -> Result<bool, WordlessError> {
    if def.kind != ToggleKind::Core {
        return Err(WordlessError::new(
            "toggle_reset_unsupported",
            400,
            "Only a core toggle has a site value to reset. Plugin state is the activation lifecycle; a delegated toggle lives in its owning feature's option.",
        ));
    }
    let meta = if site_id == 1 {
        db.exec(
            "DELETE FROM wp_options WHERE option_name = ?",
            &[Param::Text(site_key(def.id))],
        )
        .await
    } else {
        db.exec(
            "DELETE FROM wl_site_options WHERE site_id = ? AND option_name = ?",
            &[Param::Integer(site_id), Param::Text(site_key(def.id))],
        )
        .await
    }
    .map_err(WordlessError::from)?;
    Ok(meta.changes > 0)
}

/// The latest `toggle.change` audit rows, newest first, for the
/// delegated toggles' "who changed it and when" (contract §6, §8).
/// Returns `(toggle_id, user_id, created_at)` triples. A missing
/// audit table is not an error — it just means no changes recorded.
pub async fn latest_toggle_changes(db: &dyn Db) -> Vec<(String, i64, String)> {
    let rows = db
        .query_all(
            "SELECT object_id, user_id, created_at FROM wl_audit_log WHERE action = 'toggle.change' ORDER BY id DESC LIMIT 200",
            &[],
        )
        .await
        .unwrap_or_default();
    let mut out: Vec<(String, i64, String)> = Vec::new();
    for row in rows {
        let id = row_opt_text(&row, "object_id").unwrap_or_default();
        if id.is_empty() || out.iter().any(|(x, _, _)| *x == id) {
            continue;
        }
        let user_id = match row.get("user_id") {
            Some(serde_json::Value::Number(n)) => {
                n.as_i64().unwrap_or_else(|| n.as_f64().map(|f| f as i64).unwrap_or(0))
            }
            _ => 0,
        };
        out.push((id, user_id, row_text(&row, "created_at")));
    }
    out
}

/// Evaluate a toggle's availability against live dependencies
/// (contract §2). Returns `None` when the toggle applies, or the
/// plain-language reason it does not.
pub fn unavailable_reason(def: &ToggleDef, deps: &DependencyStatus) -> Option<String> {
    if def.kind == ToggleKind::Plugin && def.plugin_slug == Some("writer") {
        return Some(
            "Writer is the core editor and cannot be switched off — there is no fallback writer."
                .to_string(),
        );
    }
    for dep in def.dependencies {
        if !deps.dependency_met(dep) {
            return Some(dep.reason());
        }
    }
    None
}

/// Build one screen row. `plugin_on` is the activation state for a
/// plugin toggle (from `is_plugin_enabled`); ignored for other
/// kinds. `audit` is the output of `latest_toggle_changes`, used
/// for delegated toggles' change metadata.
pub async fn view_toggle(
    db: &dyn Db,
    site_id: i64,
    def: &ToggleDef,
    deps: &DependencyStatus,
    plugin_on: bool,
    audit: &[(String, i64, String)],
) -> ToggleView {
    let (enabled, source, changed_by, changed_at) = if def.kind == ToggleKind::Plugin {
        // Plugin state is the lifecycle; who/when comes from the
        // audit log, which records every flip through Toggles.
        let meta = audit.iter().find(|(id, _, _)| id == def.id);
        (
            plugin_on,
            ToggleSource::Site,
            meta.map(|(_, u, _)| *u),
            meta.map(|(_, _, t)| t.clone()),
        )
    } else if def.kind == ToggleKind::Delegated {
        let meta = audit.iter().find(|(id, _, _)| id == def.id);
        (
            read_delegated_value(db, site_id, def).await,
            ToggleSource::Site,
            meta.map(|(_, u, _)| *u),
            meta.map(|(_, _, t)| t.clone()),
        )
    } else {
        let s = get_toggle_state(db, site_id, def).await;
        (s.enabled, s.source, s.changed_by, s.changed_at)
    };
    ToggleView {
        id: def.id,
        name: def.name,
        description: def.description,
        group: def.group,
        kind: def.kind,
        plugin_slug: def.plugin_slug,
        destructive: def.destructive,
        default_value: def.default,
        enabled,
        source,
        available: unavailable_reason(def, deps).is_none(),
        unavailable_reason: unavailable_reason(def, deps),
        effect: def.effect,
        effect_note: def.effect_note,
        changed_by,
        changed_by_name: None,
        changed_at,
        approval: None,
    }
}

/// The error type for a rejected toggle write, so the route layer
/// can name the exact failure (contract §9).
pub fn dependency_error(def: &ToggleDef, deps: &DependencyStatus) -> Option<WordlessError> {
    unavailable_reason(def, deps).map(|reason| {
        WordlessError::new(
            "toggle_dependency_unmet",
            409,
            &format!("“{}” cannot be switched on: {}", def.name, reason),
        )
    })
}
