# WORDLESS v3 — 02. Plugin Manifest

**Status:** P0 contract. **Contract version:** `3.0.0`. **Date:** 2026-12-04.
**Source:** Transformation Proposal v3, pp. 5, 9 (kernel + plugin
architecture, activation, Edu/Market/Socio); v2 facts: `crates/wordless-extensions`
(capability model, loader, registry, executor), `crates/wordless-school`,
`crates/wordless-woocommerce`, `crates/wordless-social`, migrations
`0012_p6`–`0015_p9`.
**Applies to:** every plugin, first-party (Writer, Themes, Edu, Market,
Socio, SEO, Forms, Analytics) and third-party (Package C directory).
A plugin without a valid manifest cannot be installed. A manifest that
lies about its needs fails activation, never at runtime.

## 1. The manifest file

- **File:** `wordless.json`, at the root of the plugin package (ZIP root
  after the single-top-level-folder strip that already applies to themes).
  Exactly one manifest per package. If `wordless.json` is absent, the
  package is not a plugin: install refuses with
  `manifest_missing` ("This package has no wordless.json, so it cannot be
  installed as a plugin.").
- **Format:** JSON, UTF-8, no comments, no trailing commas. Maximum size
  64 KiB. Parsed strictly: unknown top-level fields are **rejected**
  (fail `manifest_unknown_field`, naming the field) — a manifest must not
  silently carry fields the kernel ignores.
- **Identity:** the manifest is the plugin's identity. The package
  directory/ZIP name is ignored for identity; `slug` decides.

## 2. Fields

### 2.1 Required fields

| Field | Type | Validation | Fails when |
|---|---|---|---|
| `slug` | string | `^[a-z0-9][a-z0-9-]{0,62}$`, not a reserved word (`admin`, `api`, `shop`, `school`, `members`, `groups`, `activity`, `builder`, `search`, `feed`, `sitemap`, `robots.txt`, `login`, `wp-admin`, `wp-json`, `favicon.ico`, `settings`, `themes`, `plugins`, `media`, `users`) | `manifest_bad_slug` |
| `name` | string | 1–80 chars, trimmed, non-empty | `manifest_bad_name` |
| `version` | string | Semver `MAJOR.MINOR.PATCH`, no pre-release/build suffix in v3.0 (e.g. `"1.2.0"`) | `manifest_bad_version` |
| `author` | string | 1–120 chars | `manifest_bad_author` |
| `authorUrl` | string \| null | If present: `https://` URL, ≤ 200 chars | `manifest_bad_author_url` |
| `description` | string | 1–400 chars, plain text, no HTML | `manifest_bad_description` |
| `requiredKernel` | string | Semver range, see §2.2 | `manifest_bad_kernel_range` / `kernel_incompatible` |
| `contractVersion` | string | Must equal `"3.0.0"` in v3.0 | `manifest_bad_contract` |
| `capabilities` | string[] | Non-empty subset of §5 ids; duplicates rejected; `log` is always implied and must NOT be listed | `manifest_bad_capability` |
| `tables` | object[] | See §3; may be `[]` only if the plugin stores no data | `manifest_bad_table` |
| `routes` | object[] | See §4; may be `[]` | `manifest_bad_route` |
| `menu` | object[] | See §4; may be `[]` | `manifest_bad_menu` |
| `templates` | string[] | Template names from `03-theme-contract.md` §3 that this plugin provides as fallbacks; may be `[]` | `manifest_bad_template` |
| `layouts` | object[] | Layouts this plugin registers while active (see `05-layout-contract.md` §9.1); each entry is a §3-shaped layout object | `manifest_bad_layout` |

### 2.2 Optional fields

| Field | Type | Default | Validation |
|---|---|---|---|
| `license` | string | `"proprietary"` | One of `proprietary`, `GPL-2.0-or-later`, `MIT`, `Apache-2.0` |
| `homepage` | string \| null | `null` | `https://` URL, ≤ 200 chars |
| `requiresPlugins` | string[] | `[]` | Each entry `"slug@semver-range"`; the named plugin must be active first (activation order enforced; a missing dependency fails activation, `plugin_dependency_missing`) |
| `conflictsWith` | string[] | `[]` | Slugs that cannot be active on the same site; activating one deactivates the other only with explicit owner approval |
| `networkHosts` | string[] | `[]` | Hostnames the plugin may `fetch()` (see §5.3); each must be a bare hostname, no scheme/path, ≤ 253 chars; `*` is forbidden |
| `scheduledJobs` | object[] | `[]` | `{ "name": string, "schedule": string }`; `schedule` is a cron expression; **v3.0 rule: no new cron triggers may be added** — the account is at 5/5 free cron triggers, so `scheduledJobs` must be `[]` until a trigger budget is freed (see §7.3). A non-empty list fails validation with `manifest_cron_budget_exhausted`. |
| `migrations` | object[] | `[]` | `{ "version": string (semver), "sql": string }` — additive-only SQL, see §3.3 |
| `dashboard` | object \| null | `null` | `{ "section": string (1–40 chars), "widgets": string[] }` — dashboard section name and widget ids; widgets show real numbers only (see `01-design-tokens.md` §6) |
| `settings` | object[] | `[]` | Settings schema, same shape as theme customizer settings (`03-theme-contract.md` §5): `{ "key", "type", "label", "default", ... }`; keys are namespaced `<slug>.<key>` |
| `mailTemplates` | string[] | `[]` | Mail template ids this plugin sends through the kernel mail service (see §11); each id must exist in the kernel template list and start with `<slug>.` (or `core.` for the kernel's own templates, which plugins never declare). A plugin that lists a template it does not use, or a template outside its slug, fails with `manifest_bad_mail_template`. Only plugins with the `mail.send` capability (§5.4) may list mail templates. |
| `permissions` | object[] | derived from `capabilities` | Human-readable grants shown at approval time; if present, must list exactly the capabilities in `capabilities` (same set, same order not required) — a mismatch fails with `manifest_permissions_mismatch` |
| `textDomain` | string | = `slug` | `^[a-z0-9][a-z0-9-]{0,62}$` |

### 2.3 `requiredKernel` — semver range rules

- Syntax: a subset of npm-style ranges: exact (`"3.0.0"`), caret
  (`"^3.0.0"`), tilde (`"~3.0.0"`), or `">=3.0.0 <4.0.0"`. No `*`, no
  `latest`, no URL, no `||` unions in v3.0.
- Compatibility check (activation step 1, §6): the running kernel version
  must satisfy the range. Kernel `3.x` satisfies `^3.0.0`; kernel `4.0.0`
  does not. A plugin whose range is satisfied by no released kernel fails
  with `kernel_incompatible` and the message names the running kernel
  version and the required range.
- Kernel **minor** bumps may add capabilities and optional manifest fields;
  they never remove a capability id or change a field's meaning. Kernel
  **major** bumps may do either, and every plugin must re-declare
  `requiredKernel` to install.

## 3. Data: tables and migrations

### 3.1 Table declarations

Each entry in `tables`:

```json
{ "name": "wl_edu_students", "purpose": "Student records for one school site" }
```

- `name`: string, must match `^wl_<slug>_[a-z0-9_]{1,40}$` — the plugin's
  tables live under its own prefix, never under `wp_*` (core tables) and
  never under another plugin's prefix. **Grandfathered exception:** the
  v2 tables that predate this rule keep their names and are owned by the
  plugin named in §3.2 (`wl_products`, `wl_orders`, `wl_order_items`,
  `wl_carts`, `wl_courses`, `wl_lessons`, `wl_enrolments`,
  `wl_lesson_progress`, `wl_question_banks`, `wl_questions`, `wl_exams`,
  `wl_exam_attempts`, `wl_exam_answers`, `wl_results`,
  `wl_certificates`, `wl_social_*`, `wl_woo_*`). No *new* table may use
  a grandfathered-style name — new tables use `wl_<slug>_*`.
- The kernel owns the D1 schema for core tables; a plugin may **read**
  core tables only through the capabilities in §5 (`posts.read`,
  `media.read`) and never declares a `wp_*` table.
- **Per-site isolation:** every plugin table that holds site content must
  carry a `site_id INTEGER NOT NULL DEFAULT 1` column (multisite rule,
  v2 P12: site-id column on content tables; single-site installs use
  site id 1). Tables that are genuinely network-wide (e.g. a directory
  listing, §8) declare `"scope": "network"` explicitly; anything without
  `"scope"` is assumed `"site"` and the kernel verifies the `site_id`
  column exists at migration time.

### 3.2 First-party table maps (normative for P3/P4)

These are the tables the named plugins own. A plugin must not create
tables outside its map without a manifest change and a migration version
bump.

- **Edu** (`slug: "edu"`): `wl_courses`, `wl_lessons`, `wl_enrolments`,
  `wl_lesson_progress`, `wl_question_banks`, `wl_questions`, `wl_exams`,
  `wl_exam_attempts`, `wl_exam_answers`, `wl_results`, `wl_certificates`
  (migration `0015_p9.sql`, v2 — carried over unchanged; Edu additionally
  owns admissions/fees/people tables in v3, to be declared in its v3
  manifest at P3: `wl_edu_admissions`, `wl_edu_students`,
  `wl_edu_classes`, `wl_edu_attendance`, `wl_edu_fees`,
  `wl_edu_payments`, `wl_edu_staff`, `wl_edu_parents`,
  `wl_edu_notices`).
- **Market** (`slug: "market"`): `wl_products`, `wl_orders`,
  `wl_order_items`, `wl_carts` (v2 M8) plus
  `wl_woo_variations`, `wl_woo_attributes`, `wl_woo_product_terms`,
  `wl_woo_coupons`, `wl_woo_tax_rates`, `wl_woo_shipping_zones`,
  `wl_woo_shipping_methods`, `wl_woo_customers` (migration `0014_p8.sql`).
  **Correction (P2, 4 Dec 2026):** this section previously listed
  `wl_woo_products` — that table was never created. P8 extended the
  existing `wl_products` instead (added `type` and `sku`; see
  `0014_p8.sql` header comment), and product↔term links live in
  `wl_woo_product_terms`. The Market manifest (`plugins/market/wordless.json`)
  lists the tables that actually exist.
  Market reuses the v2 payment-webhook verification (HMAC per provider) — it does not invent
  a new one.
- **Socio** (`slug: "socio"`): `wl_social_profiles`, `wl_friendships`,
  `wl_activity_items`, `wl_activity_likes`, `wl_groups`,
  `wl_group_members`, `wl_message_threads`, `wl_thread_participants`,
  `wl_messages`, `wl_notifications` (migration `0013_p7.sql`).
- **Writer** (`slug: "writer"`): no new tables; uses `wp_posts`,
  `wp_postmeta` (`_thumbnail_id`, `_wl_seo_*`), `wp_terms`,
  `wp_term_relationships`, `wl_revisions` (core tables, via capabilities).
- **SEO** (`slug: "seo"`): `wl_seo_audit_runs`, `wl_redirects`,
  `wl_404_log` (migrations `0002_m2.sql`, `0007_m7.sql`).
- **Newsletter** (`slug: "newsletter"`, new-plugins builder #1):
  `wl_newsletter_lists`, `wl_newsletter_subscribers`,
  `wl_newsletter_campaigns`, `wl_newsletter_opens`,
  `wl_newsletter_clicks`, `wl_newsletter_series`,
  `wl_newsletter_series_steps`, `wl_newsletter_series_sends`
  (migration `0021_newsletter.sql`). All site-scoped (`site_id`).
- **Forms** (`slug: "forms"`, new-plugins builder #1):
  `wl_forms_definitions`, `wl_forms_entries`, `wl_forms_challenges`,
  `wl_forms_rate_limits` (migration `0022_forms.sql`). All
  site-scoped (`site_id`).
- **Events** (`slug: "events"`, new-plugins builder #1):
  `wl_events_calendar`, `wl_events_slots`, `wl_events_bookings`
  (migration `0023_events.sql`). All site-scoped (`site_id`).
- **Membership** (`slug: "membership"`, new-plugins builder #2):
  `wl_membership_plans`, `wl_membership_subscriptions`
  (migration `0024_membership.sql`). All site-scoped (`site_id`).
  A post's gate is postmeta (`_wl_membership` on `wp_posts`), not a
  table — the gate is a post setting, not a different editor.
- **Analytics** (`slug: "analytics"`, new-plugins builder #2):
  `wl_analytics_views` (migration `0025_analytics.sql`). Site-scoped
  (`site_id`). Privacy-first: no cookie, no IP, no user-agent, no
  fingerprint — a row is a rendered public page (path, post id,
  referrer host, day).
- **Notifications centre** (kernel, not a plugin — new-plugins
  builder #2): `wl_kernel_notifications` (migration
  `0026_notifications.sql`), plus an additive `notified` flag on
  `wl_mail_queue` so a failed mail is notified once, not once per
  5-minute sweep. Socio's `wl_notifications` (migration `0013_p7`)
  is a different table — per-user social notifications, no
  `site_id`, no message body — and is not reused here.

### 3.3 Migrations

- Each entry in `migrations` is `{ "version": "<semver>", "sql": "<SQL>" }`.
  `version` must be greater than the plugin's previous migration version
  and ≤ the plugin `version`. Versions are strictly increasing; a
  re-ordered or re-used version fails with `migration_version_reused`.
- SQL rules: **additive only** — `CREATE TABLE IF NOT EXISTS`,
  `ALTER TABLE … ADD COLUMN`, `CREATE INDEX IF NOT EXISTS`. Forbidden:
  `DROP`, `TRUNCATE`, `DELETE` (outside a migration that the owner
  explicitly approved as data removal, which is a `remove` action, not a
  migration), `ALTER TABLE … DROP COLUMN`, `ALTER TABLE … RENAME`.
  A forbidden statement fails the migration check with
  `migration_forbidden_statement`, naming the statement.
- Migrations run inside the activation transaction (§6 step 3). If any
  statement fails, the whole activation rolls back: no tables, no routes,
  no menu, status stays `inactive`. The failure is recorded in
  `wl_extension_runs` and shown in the dashboard with the failing
  statement.
- The kernel applies migrations in `version` order, once each, tracked in
  `wl_extension_instances` (`migrations_applied_json`). Re-running an
  applied migration is a no-op, never an error.

## 4. Routes, menu, templates

### 4.1 Routes

Each entry in `routes`:

```json
{ "method": "GET", "path": "/api/edu/students", "handler": "listStudents", "auth": "edit_posts" }
```

| Field | Type | Validation |
|---|---|---|
| `method` | string | One of `GET`, `POST`, `PUT`, `PATCH`, `DELETE` |
| `path` | string | Must start with `/api/<slug>/` (API) or `/<slug>/` (public page, e.g. `/school/courses/:slug`); `:param` segments allowed; no `*` wildcards; must not collide with a kernel route or another active plugin's route (collision fails activation with `route_conflict`, naming both plugins) |
| `handler` | string | 1–80 chars, `[A-Za-z0-9_]+`; names the exported function in the plugin's converted code |
| `auth` | string | A capability id from the v2 roles map (`manage_options`, `edit_posts`, `publish_posts`, `read`, …) or `"public"`; `"public"` routes must not accept a body that writes data |

- Route registration is **per site**: a route is live only on sites where
  the plugin is active. Deactivation unregisters it in the same request
  (§6 step 5).
- **Grandfather clause (P2, 4 Dec 2026):** the first-party v2 plugins
  predate the `/api/<slug>/` rule, and renaming their public routes
  would churn every existing client and admin link. Their existing
  route prefixes are grandfathered and stay valid:
  Edu `/api/school/`, `/school`; Market `/api/woo/`, `/api/commerce/`,
  `/shop`; Socio `/api/social/`, `/members`, `/groups`, `/activity`;
  SEO `/api/seo/`, `/api/posts/`, `/sitemap` (plain prefix, covers
  `/sitemap*.xml`), `/robots.txt`, `/llms` (plain prefix, covers
  `/llms*.txt`). The validator (`wordless-extensions/src/manifest.rs`,
  `GRANDFATHERED_ROUTE_PREFIXES`) accepts these prefixes for the named
  plugin only. **New** routes — in any plugin, first- or third-party —
  must still use `/api/<slug>/` or `/<slug>/`. A third-party plugin may
  never claim a grandfathered prefix.
- Public plugin pages are server-rendered through the active theme's
  templates (§5 of `03-theme-contract.md`); a plugin never serves its own
  unstyled HTML page.

### 4.2 Menu items

Each entry in `menu`:

```json
{ "label": "Students", "path": "/admin/#/edu/students", "section": "School", "capability": "edit_posts", "icon": "users" }
```

| Field | Type | Validation |
|---|---|---|
| `label` | string | 1–40 chars |
| `path` | string | Must start with `/admin/#/`; the fragment after `#/` must start with `/<slug>/` |
| `section` | string | 1–40 chars; groups items in the left nav (Content / Appearance / Plugins / School / Store / Community / Settings — a plugin creates its section only while active) |
| `capability` | string | Role capability; the item is hidden (not just disabled) for users without it |
| `icon` | string | One of the 26-icon set in the design system (`01-design-tokens.md` §5); an unknown icon fails with `manifest_bad_icon` |

- Menu items appear only while the plugin is active on that site, and
  only for users with the capability. An inactive plugin contributes no
  menu items, no dashboard section, and no widgets (§9 of
  `01-design-tokens.md`).
- **Grandfather clause (P2, 4 Dec 2026):** the first-party menu paths
  predate the `/<slug>/` fragment rule and are the real admin routes
  every existing admin link points at: Edu `#/school`, Market
  `#/commerce`, Socio `#/social` (validator
  `GRANDFATHERED_MENU_PATHS`). New menu items must still use
  `#/<slug>/…`.
- **Icon-set gap (P2, 4 Dec 2026):** the "26-icon set" named here does
  not exist as a list anywhere — neither this contract nor
  `01-design-tokens.md` §5 enumerates it. The validator uses the admin's
  real icon set instead: the 104 `IconName` values in
  `admin/src/components/icons.tsx` (`wordless-extensions/src/manifest.rs`,
  `ICON_NAMES`). A future contract revision should either publish the
  26-icon list or correct this row to the 104-icon set.

### 4.3 Templates

`templates` lists the template names (from `03-theme-contract.md` §3)
this plugin provides as **fallbacks** when the active theme lacks them:
e.g. Edu lists `["course", "exam", "profile"]`, Market lists
`["product"]`, Socio lists `["profile"]`. Fallback templates are built on
the theme's tokens, never on plugin-private styles (see
`03-theme-contract.md` §6). A plugin that lists a template it does not
ship fails activation with `manifest_missing_template`.

## 5. Capabilities and the sandbox

### 5.1 Capability ids (normative — the v2 set, plus `mail.send`)

These are the capability ids from `crates/wordless-extensions/src/capabilities.rs`,
plus `mail.send`, added by Mail (Package B) for the kernel mail
service (§5.4, §11). The manifest uses exactly these strings; no
other capability id exists in v3.0.

| Id | Grants |
|---|---|
| `options.read` | Read options (`get_option`). Options never hold secrets by design. |
| `options.write` | Write options, scoped to the plugin's own `<slug>_*` keys plus option names the conversion carried over as defaults. |
| `hooks.register` | Register action/filter callbacks. Granted on every load — registering hooks is the point of a plugin. |
| `posts.read` | Read posts, terms, categories, menus, revisions. |
| `posts.write.draft` | Create posts as drafts only; update/delete drafts; restore a revision to draft. **Never publishes.** |
| `media.read` | Read media library items and file URLs. |
| `theme.enqueue` | Record stylesheet/script enqueues. The enqueue is recorded in the log only — the theme engine serves the actual assets, so a plugin can never inject an arbitrary stylesheet or script URL into a page. |
| `users.read` | Read user meta for the invoking actor. |
| `users.write` | Write user meta for the invoking actor. |
| `network.declared` | `fetch()` to hosts in `networkHosts` only. Default: no hosts, so any `fetch(` in converted code blocks the load. |
| `mail.send` | Send mail **only** through the kernel mail service (`send_mail(template, to, data)`, §11). Grants nothing else: no SMTP, no provider API, no secret access. A plugin with this capability that calls `fetch(` to a mail provider, or that embeds SMTP/API credentials, fails the load gate. The kernel enforces the per-plugin daily cap; the plugin never sees the provider or the key. |
| `log` | Write to the plugin's own log. Always granted; must not be listed in `capabilities`. |

- **Least privilege:** a plugin lists only the capabilities it needs.
  The approval screen shows each capability in plain language (the
  descriptions in `capabilities.rs`). The owner grants the whole set or
  declines the plugin — there is no per-capability partial grant in v3.0
  (recorded as a P1 question in `P0-COMPLETION.md`).
- **Grant storage:** granted capabilities live in
  `wl_extension_instances.permissions_json` (v2 table, migration
  `0012_p6.sql`). The host endpoint checks **every** host call against
  that stored set; a call outside the set is refused and logged
  (`wl_extension_logs`), never silently allowed.
- **No capability, no access.** There is no ambient authority: a plugin
  cannot read D1 directly, cannot read R2 directly, cannot read secrets,
  cannot read another plugin's tables, cannot touch the network unless
  `network.declared` is granted *and* the host is in `networkHosts`,
  and cannot send mail except through the kernel mail service with the
  `mail.send` capability (§11).

### 5.4 Mail capability (normative — Mail, Package B)

- A plugin sends mail **only** by calling the kernel:
  `send_mail(template, to, data)` — one call, three arguments. The
  kernel renders the template (§11), picks the one configured
  provider, enforces the caps, queues on failure, and logs the
  outcome. The plugin never sees the provider, the key, or the
  SMTP credentials.
- The manifest declares the capability (`"mail.send"` in
  `capabilities`, §5.1) and the templates it uses (`mailTemplates`,
  §2.2). Both are checked at activation: a plugin that calls
  `send_mail` without the capability is refused and logged; a
  plugin that declares a template outside its slug, or a template
  that does not exist, fails activation with
  `manifest_bad_mail_template`.
- **Switching provider switches all plugins at once.** There is one
  configured provider per site (Settings > Mail). Core and every
  plugin share its from-address rules, rate limits and unsubscribe
  handling. No per-plugin provider exists in v3.0.
- **Caps.** The kernel enforces a daily cap per site (default 500
  sent/day) and a per-plugin daily cap (default 100 sent/day/plugin).
  A cap hit queues the mail with the exact reason — it does not drop
  the mail and it does not fail the action that triggered it.
- **A failed send never fails the triggering action.** The mail is
  queued for retry (backoff 5, 15, 60, 240, 1440 minutes; 5
  attempts) and shown in Mail with its exact error. An order, an
  admission, a comment, or a password reset succeeds even when the
  mail does not go out.

### 5.2 WASM sandbox rules (normative)

- **No PHP ever executes.** Only converted TypeScript runs, and only code
  whose conversion report allows it (v2 rule, unchanged). A plugin whose
  conversion report has blocked files cannot load; the UI says exactly why.
- **Converted code runs as its own Worker** (dispatch namespace in
  production — Workers for Platforms, $25/mo, not the free-tier path;
  service binding `EXT_<SLUG>` is the free-tier production path; local dev
  uses `dev_url`/HTTP executor). It never runs inside the main Worker's
  isolate. The mechanism is behind one `ExtensionExecutor` trait; the
  manifest does not name a mechanism.
- **Sandbox prohibitions** (load-gate checks, `crates/wordless-extensions/src/loader.rs`):
  `eval`, `Function(`, dynamic `import(`, `WebAssembly.*` instantiation
  from plugin code, direct D1/R2/KV binding access, `process.env` /
  secret access, and `fetch(` to a host not in `networkHosts` each fail
  the load with a named reason. The load gate also refuses code that calls
  a host method that does not exist.
- **Kill switch:** disabling a plugin stops its hooks within one request.
  The registry (`wl_extension_instances.status`) is checked on every
  invocation; a disabled plugin is never dispatched.
- **Timeouts:** a plugin invocation that exceeds `DEFAULT_INVOKE_TIMEOUT_MS`
  (v2: 5,000 ms — the value in `executor.rs`) is killed and logged as a
  timeout; the host request continues without the plugin's output (hooks
  fail open for reads, fail closed for writes — a write hook that times
  out aborts the write).
- **Logging:** every invocation is recorded in `wl_extension_runs`
  (slug, hook, duration, outcome); violations in `wl_extension_logs`.
  Logs are per-plugin and visible on the plugin's detail screen.

### 5.3 Network

- `networkHosts` is the complete allowlist. A plugin with no
  `network.declared` capability and an empty `networkHosts` that calls
  `fetch(` fails the load gate. A plugin with the capability but a
  `fetch(` to a host outside the list fails at runtime (refused + logged).
- Payment verification (Market/Edu fees) does **not** go through plugin
  network access: it uses the kernel's gateway layer
  (`wordless-gateways`) with server-side HMAC verification, as v2 does.
  A plugin never holds a payment secret.

## 6. Activation lifecycle (normative)

States in `wl_extension_instances.status`:
`inactive` → `activating` → `active` → `deactivating` → `inactive`, plus
`failed` (activation failed; retry allowed) and `removed` (tombstone row
kept for audit; see §6.5).

| Step | Action | On failure |
|---|---|---|
| 1. Check | Kernel reads the manifest; checks `requiredKernel` against the running kernel; checks `requiresPlugins` are active; checks route/menu/template collisions; checks the load gate (conversion report, forbidden constructs, capability sanity). | Any failure stops here with a named error code. Nothing is installed. Status stays `inactive`. |
| 2. Approve | The site owner sees exactly what the plugin will add — menu items, templates, data tables, permissions (plain-language capability list), network hosts — and approves. No approval, no install. | Owner declines → stays `inactive`. The approval screen must show the full list; a plugin that hides a capability fails review. |
| 3. Migrate | Kernel runs the plugin's migrations in version order, inside the activation transaction (additive only, §3.3). | Any statement failure rolls the whole activation back (§3.3). Status `failed`, reason recorded. |
| 4. Register | Kernel registers routes (§4.1), dashboard section + menu items (§4.2), and inserts fallback templates into the theme (§4.3). | Registration failure rolls back to step 3's state (migrations stay, but the plugin is `inactive` and its routes are not live — a re-activation re-runs registration, not migrations). |
| 5. Activate | Status → `active`. The public site gains the plugin's pages immediately, rendered through the active theme's tokens. | — |
| 6. Deactivate | Status → `active` → `deactivating` → `inactive`. Registration is reversed: routes unregistered, menu items and dashboard section hidden, fallback templates withdrawn (theme templates take over if present). **Data is kept**, clearly marked as belonging to an inactive plugin, and readable again on re-activation. | Deactivation never deletes data. A deactivation that fails part-way retries the reversal; the plugin stays `active` and the failure is logged, never half-removed. |
| 7. Remove | Owner chooses "Remove plugin and its data" explicitly (a typed confirmation, as v2 backup-restore uses `RESTORE`). Only then are the plugin's tables dropped and its files deleted. "Remove plugin, keep data" removes code and registration only. | Remove without the explicit data choice keeps data. There is no silent data deletion anywhere in the lifecycle. |

- **Update:** updating a plugin is a new package + new manifest with a
  higher `version`. The kernel runs the new version's migrations (only
  those above the applied set), re-checks compatibility, and re-registers.
  Rollback is re-installing the previous package version; migrations are
  additive, so rolling back code never needs to roll back schema.
- **Per-site activation:** activation is per site (multisite rule). A
  plugin active on site A is inert on site B — zero code, zero queries
  (§9 of `01-design-tokens.md`). Network-wide activation is not a v3.0
  feature.

## 7. Free-tier and platform constraints

- **No new cron triggers.** The account is at 5/5 free cron triggers
  (main Worker `*/5 * * * *` scheduled-post sweep; school Worker
  `*/5 * * * *` exam-attempt sweep; plus three others on the account).
  `scheduledJobs` in a manifest must be `[]` in v3.0 (§2.2). Any plugin
  that needs periodic work must use one of: the kernel's existing sweep
  (registering a callback the sweep calls), a lazy check on read (the
  v2 pattern for scheduled posts), or an explicit P1 decision that frees
  a trigger. Do not add a `[triggers]` block to any `wrangler.toml`.
- **Worker size:** the main Worker WASM is 2,935,726 bytes (93.3% of the
  3 MiB free-tier limit, measured 2026-12-04 — see `P0-COMPLETION.md`).
  A plugin must not be linked into the main Worker. Plugin code ships as
  its own Worker; the kernel only carries the manifest, registry, and
  executor. A P1 change that grows the main Worker past 3,145,728 bytes
  fails the build (existing `size-report` gate).
- **Dispatch namespaces are not free.** Workers for Platforms is $25/mo
  with no free tier. The free-tier production path is service bindings
  (`EXT_<SLUG>`). The manifest does not choose a mechanism; the deploy
  script does.

## 8. Package C groundwork: directory data model + contract checks (P0 only)

Package C (public plugin/theme marketplace) is **not** built in P0 or P1.
What P0 settles is the data model and the checks a directory entry must
pass, so that when C is built it enforces contracts that already exist.

### 8.1 Directory entry (data model, not a screen)

A directory entry is a row in `wl_directory_entries` (to be created by a
P4/C migration — **not** created in P0):

| Column | Type | Rule |
|---|---|---|
| `id` | INTEGER PK | — |
| `kind` | TEXT | `'plugin'` \| `'theme'` |
| `slug` | TEXT UNIQUE | Same slug rules as §2.1 |
| `name`, `author`, `description` | TEXT | Copied from the manifest at submission; the manifest remains the truth |
| `version` | TEXT | Semver; the directory lists one current version per entry |
| `contract_version` | TEXT | Must be `"3.0.0"` |
| `manifest_json` | TEXT | The submitted `wordless.json`, verbatim |
| `package_r2_key` | TEXT | R2 key of the submitted ZIP (`directory/<kind>/<slug>/<version>.zip`) |
| `status` | TEXT | `'pending'` \| `'approved'` \| `'rejected'` \| `'withdrawn'`; only `approved` is installable from the dashboard |
| `review_notes` | TEXT | Reviewer notes; rejection must name the failing check |
| `submitted_by` | TEXT | Account that submitted it |
| `submitted_at`, `reviewed_at` | TEXT | UTC ISO-8601 |

### 8.2 Contract checks (a submission must pass all of these)

1. Manifest validates under §2 (all fields, all rules).
2. Load gate passes (§5.2): no blocked conversion files, no forbidden
   constructs, no undeclared network hosts.
3. Capability review: every capability justified in plain language;
   `posts.write.draft` and `network.declared` get a second look.
4. Theme submissions additionally pass `03-theme-contract.md` §2–§6
   (tokens, required templates, regions, customizer schema, fallback rule).
5. Golden-site test: the plugin activates on a golden blog site, renders
   its pages inside the 300 KB budget, and deactivates leaving zero code
   and zero queries (§9 of `01-design-tokens.md`).
6. No secrets, no hardcoded credentials, no phone-home without a declared
   host and a stated purpose.
7. Licence declared; proprietary submissions must state support contact.

### 8.3 What is explicitly NOT in P0

No public marketplace UI, no directory browsing, no one-click install
from the dashboard, no payments for paid plugins, no review queue screen.
Those are Package C work, after B has real sites running on it (proposal
p. 13). The `wl_directory_entries` table is not created in P0; the model
above is the contract C will implement.

## 9. What "fails" means (summary)

| Failure | When | Visible as |
|---|---|---|
| `manifest_missing` | No `wordless.json` | Install refused, plain message |
| `manifest_*` | Bad field (see §2) | Install refused, field + rule named |
| `kernel_incompatible` | Range not satisfied | Activation refused, kernel version + range named |
| `plugin_dependency_missing` | Required plugin not active | Activation refused, missing slug named |
| `route_conflict` | Route/menu collision | Activation refused, both plugins named |
| `migration_forbidden_statement` | Non-additive SQL | Activation refused, statement named |
| `manifest_cron_budget_exhausted` | `scheduledJobs` non-empty | Activation refused (5/5 triggers used) |
| `manifest_bad_mail_template` | `mailTemplates` lists an unknown id, an id outside the plugin's slug, or is present without `mail.send` | Activation refused, template id + rule named |
| Load-gate refusal | Blocked files / forbidden constructs / undeclared fetch | Load refused, exact reason named; plugin stays `inactive` |
| Capability violation at runtime | Host call outside granted set | Call refused + logged; plugin continues |
| Invocation timeout | > 5,000 ms | Invocation killed + logged; read hooks fail open, write hooks fail closed |

## 10. Conformance checklist (for P1/P3 builders)

- [ ] `wordless.json` validates under §2; no unknown fields.
- [ ] Tables declared under `wl_<slug>_*`, with `site_id`, additive migrations only.
- [ ] Routes/menu/templates declared; no collisions; no hardcoded colours (tokens only).
- [ ] Capabilities minimal; `networkHosts` empty unless genuinely needed.
- [ ] Load gate passes; kill switch verified (disable → hooks stop within one request).
- [ ] Deactivate keeps data; remove deletes data only on explicit choice.
- [ ] Golden-site test: activates, renders in budget, deactivates to zero.
- [ ] Mail (if the plugin sends any): `mail.send` declared, `mailTemplates`
  lists only templates the plugin actually sends, each id exists in the
  kernel template list (§11) and starts with the plugin's slug; the
  plugin calls `send_mail(template, to, data)` and nothing else for mail.

## 11. Mail templates (normative — Mail, Package B)

### 11.1 Template schema

A mail template is a kernel-owned record with exactly these fields:

| Field | Type | Rule |
|---|---|---|
| `id` | string | `<plugin>.<name>`, e.g. `edu.admission-letter`. The part before the dot is the owning plugin (`core`, `edu`, `market`, `socio`). |
| `plugin` | string | Owner, same as the id prefix. |
| `name` | string | Human name for the dashboard template list. |
| `description` | string | One line: when this mail is sent. |
| `subject` | string | Subject line; `{{variables}}` allowed. |
| `text` | string | Plain-text body; `{{variables}}` allowed. **Always rendered** — a mail with no usable text is never sent. |
| `html` | string \| null | HTML body, same content as `text` in a minimal branded wrapper. Optional; `null` = text-only mail. |
| `variables` | string[] | The `{{name}}` placeholders the template uses, **excluding** the always-available `site_name` and `site_url`. |

Rendering rules (enforced by the kernel, `crates/wordless-mail`):

- `site_name` and `site_url` are injected automatically from the
  site; a template never lists them in `variables`.
- A missing variable fails loudly: the mail is queued with the
  error naming the variable, never sent half-rendered.
- Variable values are plain text, never HTML: they are escaped in
  the HTML body, so a name like `<script>` cannot become markup.
- Branding comes from the site (name + URL), never from a
  plugin-private colour or font. Templates use the site's tokens
  only.

### 11.2 The 27 shared templates (v3.0)

The kernel ships these templates; P3/P4 plugins call them, they do
not redeclare them. The canonical list is also
`tests/golden/fixtures/mail-templates.json` (ids + variables); the
Rust test `template_ids_match_golden_fixture` fails the build if
the two disagree.

| Id | Plugin | When it is sent |
|---|---|---|
| `core.password-reset` | Core | Admin resets a password, or a user asks for a reset |
| `core.new-user` | Core | A user account is created |
| `core.comment-notification` | Core | A new comment arrives (to the admin / post author) |
| `core.notification-digest` | Core | Admin digest of unread notifications (new-plugins builder #2) |
| `edu.admission-letter` | Edu | A student is admitted (student + parent) |
| `edu.exam-invite` | Edu | Before a CBT exam (date, time, link) |
| `edu.result-released` | Edu | A result / report card is published |
| `edu.fee-receipt` | Edu | A fee payment is verified |
| `edu.attendance-notice` | Edu | Attendance alert or school notice to parents |
| `market.order-confirmation` | Market | An order is paid and confirmed |
| `market.payment-received` | Market | A payment is verified for an order |
| `market.shipping` | Market | An order ships |
| `market.refund` | Market | A refund is issued |
| `socio.welcome` | Socio | Someone joins the community |
| `socio.friend-request` | Socio | Someone sends a friend request |
| `socio.new-message` | Socio | Someone sends a direct message |
| `socio.comment-reply` | Socio | Someone replies to a comment or post |
| `socio.group-invite` | Socio | Someone invites you to a group |
| `newsletter.confirm-subscription` | Newsletter | Double opt-in: someone subscribes, with the confirm link |
| `newsletter.welcome` | Newsletter | A subscription is confirmed (welcome series, step 0) |
| `newsletter.campaign` | Newsletter | A campaign letter to confirmed subscribers; also carries welcome-series steps |
| `forms.notification` | Forms | Someone submits a form (to the form's notification address) |
| `events.booking-confirmation` | Events | A booking is made, with the booking reference |
| `events.reminder` | Events | Reminder to confirmed bookings before an event |
| `membership.welcome` | Membership | A membership payment is verified and the subscription becomes active (new-plugins builder #2) |
| `membership.payment-received` | Membership | Receipt for a verified membership payment (new-plugins builder #2) |
| `membership.subscription-ended` | Membership | A membership is cancelled or its period ends (new-plugins builder #2) |

### 11.3 Manifest declarations for the first-party plugins (P3/P4)

Edu, Market and Socio do not exist as v3 plugins yet (P3/P4).
When they land, their manifests declare:

- **Edu:** `capabilities` includes `mail.send`;
  `mailTemplates: ["edu.admission-letter", "edu.exam-invite",
  "edu.result-released", "edu.fee-receipt",
  "edu.attendance-notice"]`.
- **Market:** `capabilities` includes `mail.send`;
  `mailTemplates: ["market.order-confirmation",
  "market.payment-received", "market.shipping", "market.refund"]`.
- **Socio:** `capabilities` includes `mail.send`;
  `mailTemplates: ["socio.welcome", "socio.friend-request",
  "socio.new-message", "socio.comment-reply",
  "socio.group-invite"]`.
- **Newsletter** (new-plugins builder #1): `capabilities` includes
  `mail.send`; `mailTemplates:
  ["newsletter.confirm-subscription", "newsletter.welcome",
  "newsletter.campaign"]`.
- **Forms** (new-plugins builder #1): `capabilities` includes
  `mail.send`; `mailTemplates: ["forms.notification"]`.
- **Events** (new-plugins builder #1): `capabilities` includes
  `mail.send`; `mailTemplates: ["events.booking-confirmation",
  "events.reminder"]`.
- **Membership** (new-plugins builder #2): `capabilities` includes
  `mail.send`; `mailTemplates: ["membership.welcome",
  "membership.payment-received", "membership.subscription-ended"]`.
- **Core** (Writer / kernel itself): uses `core.password-reset`,
  `core.new-user`, `core.comment-notification`,
  `core.notification-digest`; core templates are
  kernel-owned and never listed in a plugin manifest.

### 11.4 The SMTP position (normative — do not re-litigate silently)

Cloudflare Workers have no raw TCP sockets, so **direct SMTP from
the Worker is not possible**. The SMTP provider in Settings > Mail
is a **relay path**: the owner enters host / port (25/465/587) /
TLS / username / password **plus an HTTP-to-SMTP relay URL**; the
Worker POSTs the message to the relay, the relay speaks SMTP. The
alternatives are the named HTTP API providers (Resend, SendGrid,
Mailgun, Brevo, Postmark) or Cloudflare Email Sending (public beta
since April 2026; REST API; Paid plan for arbitrary recipients).
With no relay configured, SMTP reports `Failed` with the exact
reason and queues the mail — it never pretends to send. Any future
change to this mechanism (e.g. a native `send_email` binding) is a
contract change, recorded here, not a silent implementation swap.

### 11.5 Secrets provisioning (open decision)

Secrets (API keys, SMTP passwords, Cloudflare API tokens) live
only in Worker secrets. The dashboard stores non-secret config in
D1 and reports secret presence only; it **cannot** write a Worker
secret in v3.0. The owner (or an operator) sets the secret with
`wrangler secret put MAIL_API_KEY` / `MAIL_SMTP_PASSWORD` /
`MAIL_CF_API_TOKEN`, or in the Cloudflare dashboard. Whether the
dashboard should ever provision secrets itself (Cloudflare API
token flow, or encrypted KV) is undecided — see
`docs/v3/MAIL-COMPLETION.md`. Until the user decides, the settings
screen shows the exact command to run and the secret's set/not-set
state, and never asks for the secret value in a form that would
store it in D1.
