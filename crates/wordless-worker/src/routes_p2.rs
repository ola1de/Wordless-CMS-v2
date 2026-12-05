//! P2 route table — v3 plugin activation lifecycle + Domains.
//!
//! Registered from `routes::build_router` after the P12 table, before
//! the proxy table. Two groups:
//!
//! 1. **Plugins v3** (`/api/plugins/v3/*`): the first-party plugins
//!    (Writer, Edu, Market, Socio, SEO, Membership, Analytics) under the P0 plugin contract
//!    (`02-plugin-manifest.md` §6). Activation is check → approve →
//!    migrate → register → activate; deactivation reverses registration
//!    and hides pages while keeping data; remove deletes data only on
//!    an explicit typed confirmation. The list/get endpoints are open
//!    to any logged-in user (the admin needs the nav state); the
//!    mutations need `install_plugins`. This is a distinct namespace
//!    from the P3 marketplace routes (`/api/plugins/:slug/activate`,
//!    `routes_p3.rs`) — those are untouched.
//!
//! 2. **Domains** (`/api/sites/:id/domains/*`, `/api/domains`): claim
//!    a subdomain on the platform domain, rename it (old name redirects
//!    90 days), attach a custom domain with DNS verification, and list
//!    every site's domains for network admins. All `manage_options`.
//!    Custom-domain verification is DNS-over-HTTPS against
//!    `cloudflare-dns.com`; it runs in the Worker runtime only —
//!    native tests and local `wrangler dev --local` get an honest 503
//!    ("verification needs the Worker runtime") because `worker::Fetch`
//!    does not exist outside wasm32. A domain whose DNS verifies
//!    (`dns_verified`) still does not serve until the platform mapping
//!    exists — Cloudflare for SaaS is a paid, undecided decision (Q14,
//!    20 Nov); see `docs/v3/P2-COMPLETION.md`. Subdomains on the
//!    platform domain work fully: claim → live in local routing at
//!    once, rename → 90-day 301 (handled in `lib.rs`).

use serde_json::{json, Value};
use wordless_kernel::error::{bad_request, not_found};
use wordless_kernel::router::{read_json_body, RequestContext, RouteOptions, Router};
use wordless_multisite::domains::{
    active_subdomain, apply_dns_check, attach_custom_domain, check_subdomain_available,
    claim_subdomain, delete_domain, dns_expected_record, get_domain, list_all_domains,
    list_domains, rename_subdomain, validate_custom_hostname, validate_subdomain_label,
    DnsLookup, PLATFORM_DOMAIN_DEFAULT,
};

use crate::context::Ctx;
use crate::routes::{ok, ok_json, parse_id};

/// The seven first-party slugs, in dashboard order.
const FIRST_PARTY_ORDER: [&str; 11] = ["writer", "edu", "market", "socio", "seo", "membership", "analytics", "newsletter", "forms", "events", "ads"];

/// One plugin's admin payload: manifest facts + per-site activation
/// state + the approval summary the owner reviews before activating.
fn plugin_view(
    m: &wordless_extensions::PluginManifest,
    activation: Option<&wordless_extensions::Activation>,
) -> Value {
    let status = activation
        .map(|a| a.status.clone())
        .unwrap_or_else(|| "inactive".to_string());
    json!({
        "slug": m.slug,
        "name": m.name,
        "version": m.version,
        "description": m.description,
        "status": status,
        "coreLocked": wordless_extensions::CORE_LOCKED_SLUGS.contains(&m.slug.as_str()),
        "capabilities": m.capabilities,
        "tables": m.tables,
        "routes": m.routes,
        "menu": m.menu,
        "templates": m.templates,
        "mailTemplates": m.mail_templates,
        "dashboard": m.dashboard,
        "networkHosts": m.network_hosts,
        "requiresPlugins": m.requires_plugins,
        "conflictsWith": m.conflicts_with,
        "approval": wordless_extensions::approval_summary(m),
        "activation": activation,
    })
}

/// Look up a first-party manifest by slug, or 404 with the slug named.
fn first_party(slug: &str) -> Result<wordless_extensions::PluginManifest, wordless_kernel::WordlessError> {
    wordless_extensions::first_party_manifest(slug).ok_or_else(|| {
        not_found(&format!(
            "No first-party plugin \"{slug}\" — the five are writer, edu, market, socio, seo."
        ))
    })
}

/// DNS-over-HTTPS CNAME lookup for one hostname (wasm32 only).
///
/// Returns the `DnsLookup` the multisite `apply_dns_check` consumes:
/// `Found` with the CNAME targets (or the A records when no CNAME
/// exists, so a bare-A record is reported as the wrong record rather
/// than as "not found"), `NotFound` when the name has no records at
/// all, `Unreachable` when the DoH service cannot be reached.
#[cfg(target_arch = "wasm32")]
async fn doh_cname_lookup(hostname: &str) -> DnsLookup {
    use worker::{Fetch, Method, Request, RequestInit};
    let url = format!(
        "https://cloudflare-dns.com/dns-query?name={hostname}&type=CNAME"
    );
    let mut init = RequestInit::new();
    init.with_method(Method::Get);
    let headers = worker::Headers::new();
    if headers.set("accept", "application/dns-json").is_err() {
        return DnsLookup::Unreachable("Failed to build the DNS request.".to_string());
    }
    init.with_headers(headers);
    let req = match Request::new_with_init(&url, &init) {
        Ok(r) => r,
        Err(e) => return DnsLookup::Unreachable(format!("Failed to build the DNS request: {e}")),
    };
    let mut resp = match Fetch::Request(req).send().await {
        Ok(r) => r,
        Err(e) => return DnsLookup::Unreachable(format!("DNS lookup failed: {e}")),
    };
    let text = match resp.text().await {
        Ok(t) => t,
        Err(e) => return DnsLookup::Unreachable(format!("DNS lookup returned no body: {e}")),
    };
    let parsed: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => return DnsLookup::Unreachable(format!("DNS lookup returned non-JSON: {e}")),
    };
    let status = parsed.get("Status").and_then(Value::as_u64).unwrap_or(0);
    if status == 3 {
        // NXDOMAIN: the name does not exist.
        return DnsLookup::NotFound;
    }
    let answers = parsed
        .get("Answer")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut targets: Vec<String> = answers
        .iter()
        .filter_map(|a| a.get("data").and_then(Value::as_str).map(str::to_string))
        .collect();
    targets.sort();
    targets.dedup();
    if targets.is_empty() {
        DnsLookup::NotFound
    } else {
        DnsLookup::Found(targets)
    }
}

/// Non-wasm (native tests, `wrangler dev --local`): there is no
/// `worker::Fetch`, so verification honestly reports unavailable
/// rather than pretending to check DNS.
#[cfg(not(target_arch = "wasm32"))]
async fn doh_cname_lookup(_hostname: &str) -> DnsLookup {
    DnsLookup::Unreachable(
        "DNS verification needs the Worker runtime (worker::Fetch); it is not available in local native builds.".to_string(),
    )
}

/// Register every P2 route on the router built by `routes.rs`.
pub fn register_p2_routes(router: &mut Router<Ctx>) {
    // ------------------------------------------------------- plugins v3
    // List: any logged-in user — the admin needs the nav state even
    // before it can activate anything.
    router.get(
        "/api/plugins/v3",
        |ctx| {
            Box::pin(async move {
                let activations =
                    wordless_extensions::list_activations(ctx.db.as_ref(), ctx.site_id).await?;
                let views: Vec<Value> = FIRST_PARTY_ORDER
                    .iter()
                    .filter_map(|slug| {
                        wordless_extensions::first_party_manifest(slug).map(|m| {
                            let a = activations.iter().find(|a| a.slug == *slug);
                            plugin_view(&m, a)
                        })
                    })
                    .collect();
                ok_json(json!({ "plugins": views }), 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    // Get one plugin.
    router.get(
        "/api/plugins/v3/:slug",
        |ctx| {
            Box::pin(async move {
                let slug = ctx.param("slug").unwrap_or("").to_string();
                let m = first_party(&slug)?;
                let a = wordless_extensions::get_activation(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &slug,
                )
                .await?;
                ok_json(plugin_view(&m, a.as_ref()), 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    // Activate: check → approve → migrate → register → activate.
    // Body: { "approved": true }. Without approval the lifecycle
    // refuses (400) — the owner must see the approval summary first.
    router.post(
        "/api/plugins/v3/:slug/activate",
        |ctx| {
            Box::pin(async move {
                let slug = ctx.param("slug").unwrap_or("").to_string();
                let m = first_party(&slug)?;
                let body = read_json_body(ctx)?;
                let approved = body
                    .get("approved")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut a = wordless_extensions::activate(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &m,
                    approved,
                )
                .await?;
                // Theme-side template check (contract 03 §6): record
                // which of the plugin's templates the active theme
                // provides and which fall back to the plugin's bundled
                // template. Best-effort — a theme lookup failure
                // leaves the "fallback" values activate() wrote and
                // never fails the activation.
                if !m.templates.is_empty() {
                    if let Ok(sources) =
                        crate::routes::template_sources_for_plugin(ctx, &m).await
                    {
                        let _ = wordless_extensions::set_template_sources(
                            ctx.db.as_ref(),
                            ctx.site_id,
                            &m.slug,
                            &sources,
                        )
                        .await;
                        if let Ok(Some(fresh)) = wordless_extensions::get_activation(
                            ctx.db.as_ref(),
                            ctx.site_id,
                            &m.slug,
                        )
                        .await
                        {
                            a = fresh;
                        }
                    }
                }
                // New-plugins #2: a plugin activation / update lands
                // in the one Notifications inbox (best-effort).
                crate::routes_np::notify_best_effort(
                    ctx,
                    wordless_notifications::KIND_PLUGIN_UPDATE,
                    &format!("Plugin activated: {} {}", m.name, m.version),
                    &format!(
                        "{} {} is now active on this site.",
                        m.name, m.version
                    ),
                    "/admin/#/plugins",
                    "plugin",
                    0,
                )
                .await;
                // Polls: activation registers the `poll` Builder
                // element, so it appears in the palette while Polls
                // is active. The palette gate hides it again on
                // deactivation (the row stays, the extension status
                // stops being `loaded`), so no deactivation hook is
                // needed. Best-effort: a registration failure never
                // fails the activation.
                if slug == "polls" {
                    let _ = wordless_builder::register_widget(
                        ctx.db.as_ref(),
                        "polls",
                        wordless_polls::POLL_TYPE,
                        wordless_polls::POLL_WIDGET_LABEL,
                        wordless_polls::POLL_WIDGET_ICON,
                        wordless_polls::POLL_WIDGET_DESCRIPTION,
                        wordless_polls::POLL_WIDGET_SCHEMA_JSON,
                    )
                    .await;
                }
                ok(a, 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("install_plugins"),
        },
    );

    // Deactivate: reverses registration, hides pages, keeps data.
    router.post(
        "/api/plugins/v3/:slug/deactivate",
        |ctx| {
            Box::pin(async move {
                let slug = ctx.param("slug").unwrap_or("").to_string();
                first_party(&slug)?;
                let a = wordless_extensions::deactivate(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &slug,
                )
                .await?;
                ok(a, 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("install_plugins"),
        },
    );

    // Remove: deletes data only when the caller says so explicitly
    // AND types the confirmation ("REMOVE <slug>").
    router.post(
        "/api/plugins/v3/:slug/remove",
        |ctx| {
            Box::pin(async move {
                let slug = ctx.param("slug").unwrap_or("").to_string();
                first_party(&slug)?;
                let body = read_json_body(ctx)?;
                let delete_data = body
                    .get("deleteData")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let confirm = body
                    .get("confirm")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let a = wordless_extensions::remove(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &slug,
                    delete_data,
                    confirm,
                )
                .await?;
                ok(a, 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("install_plugins"),
        },
    );

    // ------------------------------------------------------- domains
    // Network list: every site's domains, for network admins.
    router.get(
        "/api/domains",
        |ctx| {
            Box::pin(async move {
                let domains = list_all_domains(ctx.db.as_ref()).await?;
                ok(domains, 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("manage_options"),
        },
    );

    // List one site's domains.
    router.get(
        "/api/sites/:id/domains",
        |ctx| {
            Box::pin(async move {
                let site_id = parse_id(ctx, "id", "site")?;
                let domains = list_domains(ctx.db.as_ref(), site_id).await?;
                let current = active_subdomain(ctx.db.as_ref(), site_id)
                    .await?
                    .map(|d| d.hostname);
                ok_json(
                    json!({ "domains": domains, "currentSubdomain": current }),
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("manage_options"),
        },
    );

    // Availability check: GET /api/sites/:id/domains/check?label=…
    // (also ?hostname=… for a custom domain). No write.
    router.get(
        "/api/sites/:id/domains/check",
        |ctx| {
            Box::pin(async move {
                let site_id = parse_id(ctx, "id", "site")?;
                if let Some(label) = ctx.query("label") {
                    // Invalid label: report valid:false rather than
                    // failing the check — the admin types live.
                    if let Err(e) = validate_subdomain_label(&label) {
                        return ok_json(
                            json!({
                                "kind": "subdomain",
                                "label": label,
                                "valid": false,
                                "available": false,
                                "reason": format!("{e}"),
                                "hostname": null,
                            }),
                            200,
                        );
                    }
                    let (available, reason) = check_subdomain_available(
                        ctx.db.as_ref(),
                        site_id,
                        &label,
                        &ctx.platform_domain,
                    )
                    .await?;
                    return ok_json(
                        json!({
                            "kind": "subdomain",
                            "label": label,
                            "valid": true,
                            "available": available,
                            "reason": reason,
                            "hostname": format!("{label}.{}", ctx.platform_domain),
                        }),
                        200,
                    );
                }
                if let Some(hostname) = ctx.query("hostname") {
                    let valid = validate_custom_hostname(&hostname, &ctx.platform_domain).is_ok();
                    return ok_json(
                        json!({
                            "kind": "custom",
                            "hostname": hostname,
                            "valid": valid,
                            "expectedRecord": dns_expected_record(&hostname, &ctx.platform_domain),
                        }),
                        200,
                    );
                }
                Err(bad_request(
                    "Pass ?label=<name> to check a subdomain or ?hostname=<domain> to check a custom domain.",
                ))
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("manage_options"),
        },
    );

    // Claim: { "kind": "subdomain", "label": "yourschool" } or
    // { "kind": "custom", "hostname": "example.org" }.
    router.post(
        "/api/sites/:id/domains",
        |ctx| {
            Box::pin(async move {
                let site_id = parse_id(ctx, "id", "site")?;
                let site = wordless_multisite::get_site_by_id(ctx.db.as_ref(), site_id)
                    .await?
                    .ok_or_else(|| not_found("Site not found."))?;
                let _ = site;
                let body = read_json_body(ctx)?;
                let kind = body
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("subdomain");
                match kind {
                    "subdomain" => {
                        let label = body
                            .get("label")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let d = claim_subdomain(
                            ctx.db.as_ref(),
                            site_id,
                            &label,
                            &ctx.platform_domain,
                        )
                        .await?;
                        ok(d, 201)
                    }
                    "custom" => {
                        let hostname = body
                            .get("hostname")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let d = attach_custom_domain(
                            ctx.db.as_ref(),
                            site_id,
                            &hostname,
                            &ctx.platform_domain,
                        )
                        .await?;
                        ok(d, 201)
                    }
                    _ => Err(bad_request(
                        "kind must be \"subdomain\" or \"custom\".",
                    )),
                }
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("manage_options"),
        },
    );

    // Verify a custom domain's DNS: live DoH check, status lands on
    // the row (pending_verification / failed / dns_verified). On a
    // non-wasm runtime the lookup reports unreachable and the row
    // keeps its status with the reason recorded.
    router.post(
        "/api/sites/:id/domains/:domainId/verify",
        |ctx| {
            Box::pin(async move {
                let site_id = parse_id(ctx, "id", "site")?;
                let domain_id = parse_id(ctx, "domainId", "domain")?;
                // Site-scoped lookup: a domain of another site 404s.
                let domain = get_domain(ctx.db.as_ref(), site_id, domain_id)
                    .await?
                    .ok_or_else(|| not_found("Domain not found."))?;
                if domain.kind != "custom" {
                    return Err(bad_request(
                        "Only custom domains need DNS verification — subdomains on the platform domain are live as soon as they are claimed.",
                    ));
                }
                let lookup = doh_cname_lookup(&domain.hostname).await;
                let updated = apply_dns_check(
                    ctx.db.as_ref(),
                    site_id,
                    domain_id,
                    &ctx.platform_domain,
                    &lookup,
                )
                .await?;
                ok(updated, 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("manage_options"),
        },
    );

    // Rename a subdomain: { "label": "newname" }. The old hostname
    // redirects to the new one for 90 days.
    router.post(
        "/api/sites/:id/domains/:domainId/rename",
        |ctx| {
            Box::pin(async move {
                let site_id = parse_id(ctx, "id", "site")?;
                let domain_id = parse_id(ctx, "domainId", "domain")?;
                let _domain = get_domain(ctx.db.as_ref(), site_id, domain_id)
                    .await?
                    .ok_or_else(|| not_found("Domain not found."))?;
                let body = read_json_body(ctx)?;
                let label = body
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let (new_domain, old_domain) = rename_subdomain(
                    ctx.db.as_ref(),
                    site_id,
                    &label,
                    &ctx.platform_domain,
                )
                .await?;
                let _ = domain_id;
                ok_json(
                    json!({ "domain": new_domain, "redirectFrom": old_domain }),
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("manage_options"),
        },
    );

    // Delete a domain row (ends a redirect early, or drops a custom
    // domain that never verified).
    router.delete(
        "/api/sites/:id/domains/:domainId",
        |ctx| {
            Box::pin(async move {
                let site_id = parse_id(ctx, "id", "site")?;
                let domain_id = parse_id(ctx, "domainId", "domain")?;
                let _domain = get_domain(ctx.db.as_ref(), site_id, domain_id)
                    .await?
                    .ok_or_else(|| not_found("Domain not found."))?;
                delete_domain(ctx.db.as_ref(), site_id, domain_id).await?;
                ok_json(json!({ "deleted": domain_id }), 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: Some("manage_options"),
        },
    );
}

/// The platform domain when no `WORDLESS_PLATFORM_DOMAIN` is set.
#[allow(dead_code)]
pub const DEFAULT_PLATFORM_DOMAIN: &str = PLATFORM_DOMAIN_DEFAULT;
