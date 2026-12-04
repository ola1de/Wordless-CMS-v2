//! Advanced Toggles routes (docs/v3/06-toggles-contract.md §9).
//!
//! - `GET /api/toggles` — every switch in the OS, grouped by job,
//!   with its live state, availability, effect, and who changed it
//!   and when.
//! - `PUT /api/toggles/:id` — flip one switch. Core toggles write
//!   the toggles store; plugin toggles drive the activation
//!   lifecycle (they never write plugin state directly); delegated
//!   toggles write the owning feature's option. Every change is
//!   audited (`toggle.change`).
//! - `POST /api/toggles/:id/reset` — drop a site override so the
//!   site inherits the network default again.
//!
//! All three routes require `manage_options`. Plugin on/off
//! additionally requires `install_plugins` — the same capability the
//! Plugins page needs — checked inside the handler, because the
//! route table carries only one capability per route.

use std::collections::HashMap;

use serde_json::{json, Value};
use wordless_cms::activity::{log_activity, LogActivityInput};
use wordless_kernel::capabilities::user_can;
use wordless_kernel::error::{bad_request, not_found, WordlessError};
use wordless_kernel::router::{read_json_body, RequestContext, RouteOptions, Router};
use wordless_toggles::state::PluginApproval;
use wordless_toggles::{
    dependency_error, find, get_toggle_state, is_plugin_enabled, latest_toggle_changes,
    reset_toggle, set_delegated_toggle, set_toggle, view_toggle, DependencyStatus, ToggleKind,
    ToggleView, REGISTRY,
};

use crate::context::Ctx;
use crate::routes::{actor, ok, ok_json};

/// Live dependency inputs for this site (contract §2): mail
/// configured, analytics configured, active plugins. A failure to
/// read one input means "not configured" — a toggle check must never
/// break the request it guards.
async fn dependency_status(db: &dyn wordless_db::Db, site_id: i64) -> DependencyStatus {
    let mail_configured = match wordless_mail::settings::load_mail_settings(db).await {
        Ok(settings) => {
            !matches!(
                wordless_mail::ProviderKind::from_settings(&settings),
                wordless_mail::ProviderKind::Mock
            )
        }
        Err(_) => false,
    };
    let analytics_configured =
        match wordless_integrations::analytics::get_analytics_status(db).await {
            Ok(status) => status.configured,
            Err(_) => false,
        };
    let active_plugins = match wordless_extensions::list_activations(db, site_id).await {
        Ok(list) => list
            .into_iter()
            .filter(|a| a.status == "active")
            .map(|a| a.slug)
            .collect(),
        Err(_) => Vec::new(),
    };
    DependencyStatus {
        mail_configured,
        analytics_configured,
        active_plugins,
    }
}

/// Display names for the user ids in a toggle list, one query.
/// Unknown ids stay `None` (the screen shows "user #n").
async fn display_names(
    db: &dyn wordless_db::Db,
    ids: &[i64],
) -> HashMap<i64, String> {
    let mut out = HashMap::new();
    if ids.is_empty() {
        return out;
    }
    let placeholders = ids
        .iter()
        .map(|_| "?".to_string())
        .collect::<Vec<_>>()
        .join(",");
    let sql = format!("SELECT ID, display_name FROM wp_users WHERE ID IN ({placeholders})");
    let params: Vec<wordless_db::Param> =
        ids.iter().map(|id| wordless_db::Param::Integer(*id)).collect();
    let rows = db.query_all(&sql, &params).await.unwrap_or_default();
    for row in rows {
        let id = wordless_db::row::row_int(&row, "ID");
        let name = wordless_db::row::row_text(&row, "display_name");
        if id != 0 && !name.is_empty() {
            out.insert(id, name);
        }
    }
    out
}

/// The approval summary a plugin toggle shows before switch-on
/// (contract §5): capabilities in plain language, tables, menu.
fn plugin_approval(slug: &str) -> Option<PluginApproval> {
    let m = wordless_extensions::first_party_manifest(slug)?;
    let summary = wordless_extensions::approval_summary(&m);
    Some(PluginApproval {
        capabilities: summary
            .capabilities
            .iter()
            .map(|c| format!("{} — {}", c.id, c.description))
            .collect(),
        tables: summary.tables.iter().map(|t| t.name.clone()).collect(),
        menu: summary.menu.iter().map(|i| i.label.clone()).collect(),
    })
}

/// Build the full toggle list for a site, with names resolved.
async fn list_views(ctx: &Ctx) -> Result<Vec<ToggleView>, WordlessError> {
    let db = ctx.db.as_ref();
    let deps = dependency_status(db, ctx.site_id).await;
    let audit = latest_toggle_changes(db).await;
    let activations = wordless_extensions::list_activations(db, ctx.site_id)
        .await
        .unwrap_or_default();
    let mut views = Vec::with_capacity(REGISTRY.len());
    for def in REGISTRY {
        let plugin_on = match def.plugin_slug {
            Some(slug) => is_plugin_enabled(db, ctx.site_id, slug).await,
            None => false,
        };
        let mut view = view_toggle(db, ctx.site_id, def, &deps, plugin_on, &audit).await;
        if def.kind == ToggleKind::Plugin {
            view.approval = def.plugin_slug.and_then(plugin_approval);
            // The activation record is the plugin's own "changed"
            // metadata when no audit row exists yet: the lifecycle
            // updates `updated_at` on every flip.
            if view.changed_at.is_none() {
                if let Some(a) = activations.iter().find(|a| a.slug == def.plugin_slug.unwrap_or("")) {
                    view.changed_at = Some(a.updated_at.clone());
                }
            }
        }
        views.push(view);
    }
    let ids: Vec<i64> = views.iter().filter_map(|v| v.changed_by).collect();
    let names = display_names(db, &ids).await;
    for view in &mut views {
        if let Some(id) = view.changed_by {
            view.changed_by_name = names.get(&id).cloned();
        }
    }
    Ok(views)
}

/// Best-effort audit log (contract §8): a failed audit write never
/// breaks the toggle change it records.
async fn audit_toggle_change(ctx: &Ctx, def: &wordless_toggles::ToggleDef, detail: String) {
    let _ = log_activity(
        ctx.db.as_ref(),
        LogActivityInput {
            actor_id: actor(ctx),
            action: "toggle.change".to_string(),
            object_type: Some("toggle".to_string()),
            object_id: Some(def.id.to_string()),
            details: Some(detail),
            ip_hash: None,
        },
    )
    .await;
}

fn on_off(enabled: bool) -> &'static str {
    if enabled {
        "on"
    } else {
        "off"
    }
}

/// Register the Toggles routes on the router built by `routes.rs`.
pub fn register_toggles_routes(router: &mut Router<Ctx>) {
    // ------------------------------------------------------------ list
    router.get(
        "/api/toggles",
        |ctx| {
            Box::pin(async move {
                let views = list_views(ctx).await?;
                let value = serde_json::to_value(&views).map_err(|e| {
                    WordlessError::new("internal_error", 500, &e.to_string())
                })?;
                ok_json(
                    json!({ "siteId": ctx.site_id, "toggles": value }),
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    // ------------------------------------------------------------ flip
    router.put(
        "/api/toggles/:id",
        |ctx| {
            Box::pin(async move {
                let id = ctx.param("id").unwrap_or("").to_string();
                let Some(def) = find(&id) else {
                    return Err(not_found(&format!(
                        "No toggle \"{id}\" — see Settings > Toggles for the full list."
                    )));
                };
                let body = read_json_body(ctx)?;
                let enabled = body
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| {
                        bad_request("Body must include \"enabled\": true or false.")
                    })?;
                let scope = body
                    .get("scope")
                    .and_then(Value::as_str)
                    .unwrap_or("site");
                let confirm = body
                    .get("confirm")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);

                // Writer is locked (contract §5).
                if def.kind == ToggleKind::Plugin && def.plugin_slug == Some("writer") {
                    return Err(WordlessError::new(
                        "toggle_locked",
                        409,
                        "Writer is the core editor and cannot be switched off — there is no fallback writer.",
                    ));
                }
                // A dependency is re-checked on the write path — but
                // only when switching ON. Switching off is always
                // allowed: the owner must be able to turn off a
                // feature whose dependency just broke.
                if enabled {
                    let deps = dependency_status(ctx.db.as_ref(), ctx.site_id).await;
                    if let Some(err) = dependency_error(def, &deps) {
                        return Err(err);
                    }
                }
                // Destructive toggles need the confirm step.
                if def.destructive && !confirm {
                    return Err(WordlessError::new(
                        "confirm_required",
                        400,
                        &format!(
                            "“{}” needs a confirm step: send \"confirm\": true. {}",
                            def.name,
                            if enabled {
                                "Switching it on shows its pages, routes and menu on this site."
                            } else {
                                "Switching it off hides its pages, routes and menu within one request. Its data is kept."
                            }
                        ),
                    ));
                }

                let db = ctx.db.as_ref();
                let actor_id = actor(ctx);
                match def.kind {
                    ToggleKind::Plugin => {
                        // Same capability as the Plugins page.
                        let can_install = ctx
                            .user()
                            .map(|u| user_can(u, "install_plugins"))
                            .unwrap_or(false);
                        if !can_install {
                            return Err(WordlessError::new(
                                "forbidden",
                                403,
                                "Switching a plugin on or off needs the install_plugins capability.",
                            ));
                        }
                        let slug = def.plugin_slug.unwrap_or("");
                        let m = wordless_extensions::first_party_manifest(slug)
                            .ok_or_else(|| {
                                not_found(&format!("No first-party plugin \"{slug}\"."))
                            })?;
                        if enabled {
                            // The confirm step IS the approval: the
                            // screen shows the approval summary inline
                            // (capabilities, tables, menu) before the
                            // owner confirms.
                            wordless_extensions::activate(db, ctx.site_id, &m, true).await?;
                        } else {
                            wordless_extensions::deactivate(db, ctx.site_id, slug).await?;
                        }
                        audit_toggle_change(
                            ctx,
                            def,
                            format!(
                                "{}: {} → {} (plugin {})",
                                def.name,
                                on_off(!enabled),
                                on_off(enabled),
                                if enabled { "activated" } else { "deactivated — data kept" }
                            ),
                        )
                        .await;
                    }
                    ToggleKind::Delegated => {
                        if scope != "site" {
                            return Err(WordlessError::new(
                                "toggle_scope_invalid",
                                400,
                                "This switch is stored by the Login Customiser, so it is set per site, not as a network default.",
                            ));
                        }
                        let before =
                            get_toggle_state(db, ctx.site_id, def).await.enabled;
                        set_delegated_toggle(db, ctx.site_id, def, enabled).await?;
                        audit_toggle_change(
                            ctx,
                            def,
                            format!(
                                "{}: {} → {} (site override)",
                                def.name,
                                on_off(before),
                                on_off(enabled)
                            ),
                        )
                        .await;
                    }
                    ToggleKind::Core => {
                        if scope != "site" && scope != "network" {
                            return Err(WordlessError::new(
                                "toggle_scope_invalid",
                                400,
                                "Scope must be \"site\" or \"network\".",
                            ));
                        }
                        let before =
                            get_toggle_state(db, ctx.site_id, def).await.enabled;
                        set_toggle(db, ctx.site_id, def, enabled, scope, actor_id).await?;
                        audit_toggle_change(
                            ctx,
                            def,
                            format!(
                                "{}: {} → {} ({})",
                                def.name,
                                on_off(before),
                                on_off(enabled),
                                if scope == "network" {
                                    "network default"
                                } else {
                                    "site override"
                                }
                            ),
                        )
                        .await;
                    }
                }

                // Return the updated row, with the acting admin's name.
                let views = list_views(ctx).await?;
                let Some(view) = views.into_iter().find(|v| v.id == def.id) else {
                    return Err(WordlessError::new(
                        "internal_error",
                        500,
                        "The toggle changed but could not be read back.",
                    ));
                };
                ok(view, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );

    // ------------------------------------------------------------ reset
    router.post(
        "/api/toggles/:id/reset",
        |ctx| {
            Box::pin(async move {
                let id = ctx.param("id").unwrap_or("").to_string();
                let Some(def) = find(&id) else {
                    return Err(not_found(&format!(
                        "No toggle \"{id}\" — see Settings > Toggles for the full list."
                    )));
                };
                let before = get_toggle_state(ctx.db.as_ref(), ctx.site_id, def).await;
                let removed = reset_toggle(ctx.db.as_ref(), ctx.site_id, def).await?;
                if removed {
                    audit_toggle_change(
                        ctx,
                        def,
                        format!(
                            "{}: site override removed (was {}) — now follows the network default",
                            def.name,
                            on_off(before.enabled)
                        ),
                    )
                    .await;
                }
                let views = list_views(ctx).await?;
                let Some(view) = views.into_iter().find(|v| v.id == def.id) else {
                    return Err(WordlessError::new(
                        "internal_error",
                        500,
                        "The toggle reset but could not be read back.",
                    ));
                };
                ok(view, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("manage_options"),
        },
    );
}
