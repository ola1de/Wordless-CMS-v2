# WORDLESS v3 — 06. Toggles Contract (Advanced Toggles)

**Status:** P0-adjacent contract (Package B, Advanced Toggles).
**Contract version:** `3.0.0`. **Date:** 2026-12-04.
**Source:** Transformation Proposal v3, p. 5 (kernel + plugin
architecture), p. 11 (Dashboard); v2 facts: `crates/wordless-extensions`
(plugin activation lifecycle), `crates/wordless-multisite`
(per-site options), `crates/wordless-mail` (kernel mail service),
`crates/wordless-cms/src/activity.rs` (audit log).
**Applies to:** every switch in the OS — core switches and per-plugin
switches alike. There is one Toggles screen (Settings > Toggles) and
one storage model; a switch that lives anywhere else is a contract
violation, not a second system.

## 1. What a toggle is

A toggle is a named, on/off switch with a plain-language meaning.
Every toggle has exactly these fields:

| Field | Type | Rule |
|---|---|---|
| `id` | string | `^[a-z0-9][a-z0-9_]{0,40}$`, unique across the catalogue. Plugin toggles are `plugin_<slug>`; core toggles never use the `plugin_` prefix. |
| `name` | string | 1–60 chars, plain words ("Maintenance mode"). |
| `description` | string | 1–300 chars, plain language: what the switch does in the owner's words, never jargon. |
| `group` | string | One of `Content`, `Appearance`, `Plugins`, `Mail`, `Security`, `Site`. The Toggles screen groups by this value, in this order. |
| `default` | boolean | The value a fresh site gets when nothing is stored anywhere. |
| `scope` | string | `"site"` (a value per site, with a network default — §4) for every toggle in v3.0. A future `"network"` scope (one value for the whole network, no per-site override) is reserved, not implemented. |
| `kind` | string | `"core"` (stored in the toggles store, §3) or `"plugin"` (state lives in the plugin activation lifecycle, §5) or `"delegated"` (state lives in another feature's own option, §6). |
| `plugin_slug` | string \| null | For `kind: "plugin"`: the plugin slug (`edu`, `market`, `socio`, `seo`, `writer`). `null` otherwise. |
| `destructive` | boolean | `true` when switching it off (or on) needs a confirm step: maintenance mode on, any plugin off, any plugin on. The confirm dialog names what happens and what is kept. |
| `dependencies` | object[] | See §2. Empty means the toggle always applies. |
| `effect` | string | 1–300 chars, plain language: what routes, pages, menu items, or behaviour the switch hides or shows. This is a promise the implementation must keep — see §7. |
| `effect_note` | string \| null | Shown when the effect cannot apply right now even though the switch is available (e.g. "No public sign-up page exists yet in v3.0"). A toggle whose effect cannot apply must show why — never silently do nothing. |

The canonical catalogue is `crates/wordless-toggles/src/registry.rs`
and the golden fixture `tests/golden/fixtures/toggles.json`; the Rust
test `registry_matches_golden_fixture` fails the build if the two
disagree (§9).

### Catalogue (v3.0 — 18 toggles)

| `id` | Group | Kind | Default | Notes |
|---|---|---|---|---|
| `comments_posts` | Content | core | on | |
| `comments_pages` | Content | core | on | |
| `comment_notifications` | Content | core | on | Needs Mail configured (§2). |
| `ai` | Content | core | on | |
| `login_social_buttons` | Appearance | delegated | off | Owns `wl_login_show_social` (§6). |
| `login_back_link` | Appearance | delegated | on | Owns `wl_login_show_back_link` (§6). |
| `plugin_writer` | Plugins | plugin | on | **Locked on** — the core editor (§5). |
| `plugin_edu` | Plugins | plugin | off | School. Destructive. |
| `plugin_market` | Plugins | plugin | off | Store. Destructive. |
| `plugin_socio` | Plugins | plugin | off | Community. Destructive. |
| `plugin_seo` | Plugins | plugin | off | SEO. Destructive. |
| `mail` | Mail | core | on | |
| `registration` | Security | core | off | No public sign-up page yet in v3.0 (§7). |
| `public_api` | Security | core | on | |
| `maintenance` | Site | core | off | Destructive. |
| `coming_soon` | Site | core | off | |
| `search_indexing` | Site | core | on | |
| `analytics` | Site | core | on | Views are counted by the native Analytics plugin (server-side); no third-party snippet is ever injected. |

A new toggle is added by adding a row here, a registry entry, and a
fixture row — all three, or the golden harness (§9) and the Rust
fixture test fail.

## 2. Dependencies — a toggle that cannot apply must say why

A dependency is `{ "kind": "mail_configured" }`,
`{ "kind": "analytics_configured" }`, or
`{ "kind": "plugin_active", "slug": "<slug>" }`.

- **Evaluation is live, not stored.** The Toggles list endpoint
  evaluates each dependency against the current site on every read:
  `mail_configured` is true when the kernel mail service has a
  provider other than Mock configured (Settings > Mail);
  `analytics_configured` is true when an analytics provider +
  measurement id are configured (Settings > Integrations);
  `plugin_active` is true when the named plugin's
  `wl_extension_instances` row for this site has status `active`.
- **Unmet dependency → disabled + reason, never hidden, never
  silently inert.** The list response carries `available: false` and
  `unavailableReason` in plain language, e.g. "Needs Mail configured
  in Settings > Mail before comment notifications can be sent."
  The switch renders disabled with that reason underneath it, and a
  `PUT` that switches it **on** while the dependency is unmet fails
  with `toggle_dependency_unmet` naming the dependency — the write
  path re-checks, so a stale screen cannot flip a switch that cannot
  apply. Switching it **off** is always allowed: the owner must be
  able to turn off a feature whose dependency just broke.
- **Dependencies are about applicability, not about the value.**
  A toggle whose dependency is unmet keeps its stored value; when the
  dependency is met later, the stored value applies again. Nothing is
  reset behind the owner's back.

## 3. Storage (core toggles)

No new table. Core toggles are options, one key per toggle:

- **Site value:** `wl_toggle_<id>`.
  Site 1 stores it in `wp_options`; sites > 1 in `wl_site_options`
  (the multisite rule: site-scoped keys, `wordless-multisite`
  `get_site_option` / `set_site_option` semantics).
- **Network default:** `wl_toggle_network_<id>`, always in
  `wp_options`. An admin with network scope sets this; every site
  without its own value inherits it.
- **Value:** JSON `{"enabled": bool, "changed_by": <user id>,
  "changed_at": "<UTC ISO-8601>"}`. `changed_by` / `changed_at`
  are the "who changed it and when" the screen shows; they are
  written by the same request that flips the switch, never derived
  later.
- **Reset:** deleting the site value (POST
  `/api/toggles/:id/reset`) makes the site inherit the network
  default again (or the contract default when no network default is
  set). Reset is itself an audited change (§8).

Effective value resolution, in order:

1. Site value, when a row exists → source `"site"`.
2. Network default, when a row exists → source `"network"`.
3. The catalogue `default` → source `"default"`.

The list response carries `source` for every toggle, so the screen
can say plainly "Set for this site", "Network default", or "Wordless
default" — an override is never confused with a default.

## 4. Scope: per-site toggles, network defaults

- Every toggle is per site. A plugin active on site A is inert on
  site B (02-plugin-manifest.md §6); the same holds for every core
  toggle — maintenance mode on one site never puts another site into
  maintenance.
- Network defaults are the one network-wide lever: an admin sets a
  default once (scope `network` on the PUT) and every site without
  its own value follows it. Setting a site value (scope `site`)
  overrides the network default for that site only, and the screen
  shows both values so the override is visible.
- Site 1 is the main site: its site value and the network default are
  different keys, so a network default and a main-site override can
  coexist and be told apart.

## 5. Plugin toggles — the Toggles screen drives the activation lifecycle, it does not duplicate it

A plugin toggle is a view onto `wl_extension_instances.status`
(02-plugin-manifest.md §6). The Toggles screen never writes plugin
state directly:

- **On:** calls the activation lifecycle (`activate`, check →
  approve → migrate → register → activate). The Toggles screen
  shows the approval summary inline (capabilities in plain
  language, tables, menu items) and the confirm step is the owner's
  approval. A plugin that has never been activated on this site is
  still activated through this path — the summary shown *is* the
  approval screen. `approved: true` is passed only after that
  confirm.
- **Off:** calls the deactivation lifecycle (`deactivate`,
  `active` → `deactivating` → `inactive`). Registration is reversed
  within one request: routes unregister, menu items and dashboard
  section hide, fallback templates withdraw. **Data is kept**,
  clearly marked as belonging to an inactive plugin, and readable
  again on re-activation (02-plugin-manifest.md §6 step 6).
- **The kill switch is the same switch.** The registry
  (`wl_extension_instances.status`) is checked on every invocation;
  a disabled plugin is never dispatched (02 §5.2). The Toggles
  screen does not add a second "off" flag that could disagree with
  the lifecycle.
- **Writer is locked.** The `plugin_writer` toggle is shown disabled
  with the reason "Writer is the core editor and cannot be switched
  off — there is no fallback writer." A `PUT` to it fails with
  `toggle_locked`.
- **The admin nav follows the same source.** The strict suite gate
  (`admin/src/App.tsx`) reads GET `/api/plugins/v3`; a plugin
  switched off in Toggles disappears from the nav without a reload
  (the Toggles page dispatches the same `wordless:v3-plugins-changed`
  event the Plugins page does).

## 6. Delegated toggles — switches that already have a home

Two Appearance switches predate this system and already store their
state in the login-branding options (`crates/wordless-cms/src/
login_branding.rs`): `login_social_buttons`
(`wl_login_show_social`, default off) and `login_back_link`
(`wl_login_show_back_link`, default on). They are listed in the
Toggles catalogue as `kind: "delegated"` and the Toggles screen
reads/writes the *same option keys* through the same site-scoped
helpers — the Login Customiser keeps working, and there is exactly
one stored value, not two that can disagree. Their "who changed it
and when" comes from the audit log (§8), because the branding
options carry no change metadata. No new delegated toggle may be
added without naming the owning store in its contract row. Delegated
toggles accept site scope only — the owning feature's option is per
site, and a network default for it would be a second stored value
for the same switch. A delegated `PUT` with scope `network` fails
with `toggle_scope_invalid`.

## 7. Effects (normative — what each switch must do)

| Toggle | On | Off |
|---|---|---|
| `maintenance` | Visitors (anyone who cannot `manage_options`) get the maintenance page (HTTP 503, site name, "back soon") for every public page. Admins can still sign in (`/api/auth/login`, `/admin`) and use the admin. API routes stay available to signed-in admins. | Normal site. |
| `coming_soon` | Visitors get the coming-soon page (HTTP 503) for every public page; admins can still sign in and use the admin. Maintenance wins when both are on. | Normal site. |
| `comments_posts` | New comments on posts accepted (subject to moderation rules). | `POST /api/posts/:slug/comments` and the public comment form for a post answer 403 `comments_disabled`, naming the switch. Existing comments still render. |
| `comments_pages` | Same, for pages. | Same, for pages. |
| `comment_notifications` | The admin is emailed (`core.comment-notification`) when a new comment arrives. Needs Mail configured (§2). | No comment mail is sent. The comment still succeeds. |
| `registration` | Public self-registration is allowed. **v3.0 note: no public sign-up page exists yet, so this switch currently changes nothing** — the screen shows that note (`effect_note`) until a sign-up page ships. Admin user creation in Users is unaffected either way. | Public self-registration is refused. |
| `search_indexing` | Search engines may index the site. | `robots.txt` answers `User-agent: * / Disallow: /`, every sitemap answers 404 `search_indexing_disabled`, and public pages carry `X-Robots-Tag: noindex, nofollow`. |
| `mail` | Mail sends through the configured provider. | **Mail is queued, never sent and never dropped.** `send_templated` / `send_raw` enqueue with the reason "Mail is switched off in Settings > Toggles" and do not attempt delivery; the retry sweep skips queued mail for that site while the switch is off (attempts are not consumed); switching it back on lets the next sweep deliver the queued mail. The Mail page's queue shows the reason. |
| `analytics` | Page views are counted server-side by the native Analytics plugin (no cookie, no third-party script). | Same — counting is server-side; no snippet is injected either way. The Integrations status still reports a stored legacy provider honestly. |
| `ai` | AI features are available. | Every `/api/ai/*` route answers 403 `ai_disabled`; the Command Centre shows "AI assistance is switched off in Settings > Toggles" instead of its panels, and the Studio's AI draft box is hidden. Writer Studio has no AI surface in v3.0, so there is nothing to hide there. |
| `public_api` | Anonymous API access works as before. | Anonymous (`user: null`) requests to `/api/*` answer 403 `public_api_disabled`, except `/api/auth/login` and `/api/health`, which must keep working so an admin can sign in and health checks can run. Signed-in requests are unaffected. Public page rendering is not API traffic and is unaffected. |
| `plugin_<slug>` | The plugin is active on this site: routes, menu, dashboard section, templates. | Within one request the plugin is inert: routes answer 404 `plugin_inactive`, menu and dashboard section hide, zero queries, zero code (§5, 01-design-tokens.md §9). Data is kept. |
| `login_social_buttons` | The login page shows social sign-in buttons. | Hidden. |
| `login_back_link` | The login page shows the "Back to the site" link. | Hidden. |

Effect checks are read on **every request** (the toggle value is
looked up per request, never cached across requests in the Worker),
so a flip takes effect within one request — there is no "wait for
the cache" window. The one exception is the 60-second public Cache
API: a page cached before maintenance was switched on may still be
served from cache for up to 60 seconds; the maintenance page itself
is never cached.

## 8. Audit — every change is recorded

- Every toggle change (PUT, reset, plugin on/off through Toggles)
  writes one row to `wl_audit_log` (`wordless-cms/src/activity.rs`),
  action `toggle.change`, `object_type: "toggle"`,
  `object_id: <toggle id>`, `details: "<Name>: off → on (site
  override)"` (or "network default" / "reset to network default"),
  `user_id` the acting admin, `created_at` UTC. Audit logging is
  best-effort and never breaks the toggle change itself.
- The Activity page already renders `wl_audit_log` newest-first
  with actor and time; no new audit screen is built. A toggle
  change is visible there with the user and the time, and the
  Toggles screen shows the same "who changed it and when" from the
  stored value (§3).
- A failed toggle change (unmet dependency, locked writer, missing
  confirm) writes no audit row — nothing changed, so there is
  nothing to audit. The API error names the reason instead.

## 9. API

All routes require `manage_options` (admin). The site is the
resolved site (`X-Wordless-Site` header / path, as for every admin
call).

- `GET /api/toggles` → `{ "siteId": <id>, "toggles": [ToggleView] }`.
  `ToggleView`: `{ id, name, description, group, kind, pluginSlug,
  destructive, defaultValue, enabled, source ("site" | "network" |
  "default"), available, unavailableReason (string | null),
  effect, effectNote (string | null), changedBy (user id | null),
  changedByName (string | null), changedAt (ISO | null),
  approval (plugin toggles only: { capabilities, tables, menu }) }`.
- `PUT /api/toggles/:id` — body `{ "enabled": bool, "scope":
  "site" | "network", "confirm": bool }`. `confirm` must be `true`
  for destructive toggles (maintenance on, any plugin on/off) or the
  call fails 400 `confirm_required`. Plugin toggles delegate to the
  lifecycle (§5); core toggles write the store (§3); delegated
  toggles write the owning option (§6). Returns the updated
  `ToggleView`. Errors: `toggle_unknown` (404),
  `toggle_dependency_unmet` (409), `toggle_locked` (409),
  `confirm_required` (400), `toggle_scope_invalid` (400).
- `POST /api/toggles/:id/reset` — deletes the site value; the site
  inherits the network default (or the contract default). Returns
  the updated `ToggleView`. Plugin and delegated toggles have no
  site value to reset and answer 400 `toggle_reset_unsupported`
  (plugin state is the lifecycle; delegated state is the owning
  option).

## 10. The Toggles screen (Settings > Toggles)

- One screen, in Settings as a tab, grouped by `group` in the order
  Content, Appearance, Plugins, Mail, Security, Site. Groups with no
  toggles are not rendered.
- Every row shows: name, plain-language description, current state,
  who changed it and when (or "Not changed yet"), what it affects
  (`effect`), and its source ("Set for this site" / "Network
  default" / "Wordless default"). A per-row scope control chooses
  whether a change is a site override or a network default; a site
  override shows a "Reset to network default" action.
- Every switch is the design-system Toggle (01-design-tokens.md
  §5, component 7): on/off, disabled + the reason when
  `available` is false, and a confirm Modal for destructive ones
  that names what happens and what is kept.
- Plugin rows show the approval summary (capabilities in plain
  language, tables, menu items) and the data-kept promise on
  switch-off.
- The screen never invents state: a failed load shows the error;
  a toggle the API does not know is not rendered.

## 11. What is explicitly NOT in v3.0

- No per-user toggles (all toggles are per site + network default).
- No scheduled toggles (no "maintenance on Tuesday").
- No per-capability plugin grants (02-plugin-manifest.md §5.1: the
  owner grants the whole capability set or declines).
- No public sign-up page (the `registration` toggle waits for it).
- No dashboard secret provisioning (mail secrets stay
  `wrangler secret put`, 02 §11.5).

## 12. Conformance checklist (for builders touching a toggle)

- [ ] The toggle is in the catalogue (`registry.rs`) and the golden
      fixture; the Rust test and the golden harness agree.
- [ ] Its effect is implemented at the enforcement point (§7), read
      per request, with the exact error code named in §7/§9.
- [ ] Its dependency (if any) is evaluated live and shown disabled
      with the reason when unmet; the write path re-checks.
- [ ] Its change is audited (`toggle.change`, actor + time) and the
      screen shows who changed it and when.
- [ ] Its confirm step (if destructive) names what happens and what
      is kept; data is never deleted by switching something off.
- [ ] The golden blog site (Writer + Themes only) still shows zero
      inactive-plugin cost (§9 of 01-design-tokens.md).
