# WORDLESS v3 — P2 Completion Note (Kernel split + Domains)

Date: 4 Dec 2026. Builder: P2 subagent (session `1ea4ee04`).
Scope: P2 only, local work only. Nothing pushed to GitHub, nothing deployed
to Cloudflare (staging or production), no repo or v1/v2 work deleted, no new
cron trigger added.

## What P2 delivered

### 1. Kernel split — five real first-party plugins

Each plugin carries a `wordless.json` manifest (validated in Rust against
contract `02-plugin-manifest.md`), its own additive-only migrations, routes,
dashboard section and templates. Manifests are generated from the real route
tables and DDL — regenerate with `node scripts/gen-first-party-manifests.mjs`.

| plugin | routes | tables | templates |
|---|---|---|---|
| writer (core-locked) | 0 | 0 | — |
| edu | 42 | 11 | course.html, exam.html |
| market | 76 | 12 | product.html |
| socio | 43 | 10 | profile.html |
| seo | 31 | 3 | — |

- Activation lifecycle (`crates/wordless-extensions/src/lifecycle.rs`):
  check → approve (owner sees menu items, templates, tables, permissions in
  plain language) → migrate → register → activate. Approval is mandatory
  (`activate` without `approved: true` → 400). Deactivation reverses
  registration and hides pages while keeping data. Remove needs the typed
  confirmation `REMOVE <slug>` and deletes data only when the owner ticks
  "Also delete its data" (default off); re-activation recreates empty tables.
- Writer is core-locked (409 on deactivate/remove): there is no fallback
  writer. Full Writer deactivation is a P3 decision.
- Strict gating (P1's provisional fail-open suite gate replaced):
  `GET /api/plugins/v3` is the single source of truth; nav items, dashboard
  cards (`admin/src/pages/Dashboard.tsx` receives `plugins={v3Plugins}`) and
  routes (`#/school`, `#/commerce`, `#/social`, `#/seo`) render only when
  that plugin is `active` for the site. A load failure fails CLOSED
  (empty list, sections hidden). Inactive plugins make zero queries: the
  worker gates run first in `routes_proxy.rs` (socio/woo/school/seo) and in
  all 29 commerce/shop closures in `routes_p3.rs`, before any proxy or table
  touch. New sites get no plugin rows, so their suites are hidden until
  activated there; site 1 keeps its five rows seeded `active` by migration
  0019 (v2 behaviour preserved).
- Known P2 limits (state plainly, do not hide): plugin tables are
  network-wide — the v2 tables have no `site_id` column, so activation gates
  routes/nav/code but row-level per-site isolation is P3 work. SEO public
  files (`/sitemap*`, `/robots.txt`, `/llms*`) are kernel public surface and
  stay served when SEO is inactive; full separation is P3. Theme-side
  template check at activation is not done — the plugin's fallback template
  is the source of truth in P2.

### 2. The "raw" block — RATIFIED (not removed)

Contract `04-document-model.md` §2.2 now lists `raw` as a preservation-only
block: `attrs.html` string, 0–100,000 chars (the §1.1 per-block cap, enforced
in `crates/wordless-cms/src/document.rs` — previously uncapped); `content`
must be `""`; only the `html` attr is allowed; never created by the editor;
preserved verbatim on round-trip; renders as nothing on the public site;
omitted from .docx/PDF export by design and listed in the export notice.
Golden harness validates it (`tests/golden/validate.mjs`, `run.mjs`,
`render.mjs`) and a `b07` raw block ships in the blog fixture.

### 3. Admin bundle code-split — UNDER the 500 KB budget

All pages except Login + Dashboard are `React.lazy` + `Suspense` in
`admin/src/App.tsx`. Measured 4 Dec 2026 ~12:55 WAT via
`bash scripts/build-admin.sh` (chunk count grew 30 → 39 across the session
because concurrent work added admin pages/tests; first load still under
budget):

- Entry chunk `index-BjHqnUkX.js`: **254,166 B uncompressed** (gzip ~68 kB
  at the 11:51 measurement; the later builds' vite gzip line was not
  captured separately — the uncompressed figure is the budget figure).
- CSS: ~58,529 B. **First load (entry JS + CSS): 312,695 B uncompressed —
  UNDER the 500,000 B budget** (P1 baseline was a single 530,096 B JS chunk,
  585,668 B total, over budget).
- All JS chunks total 677,044 B (lazy chunks load on demand only).
- Largest lazy chunks: WriterStudio 61,134 B, Commerce 38,532 B,
  Plugins 22,653 B, Builder 22,340 B, School ~19,924 B, Seo ~18,796 B,
  Settings ~17,891 B, Domains ~9,546 B.
- Entry-chunk leak check: no suite page code in the entry chunk. The single
  `enrolment` hit is the Dashboard's next-actions card registry
  (`{id:"enrolments-exams", title:"Enrolments & exams", ...}`) — a label
  only, and the card renders/fetches only when Edu is active (Dashboard
  gates on the v3 list). `Built-in plugins`: 0 hits in the entry chunk.

### 4. Domains in Settings (`admin/src/pages/Domains.tsx`)

- Claim a subdomain: debounced (400 ms) live availability check; site live
  at `<name>.wordless.site` within seconds in local routing (Host-header
  resolution in `crates/wordless-multisite/src/domains.rs` + `lib.rs`,
  `platform_domain` from `WORDLESS_PLATFORM_DOMAIN`, default
  `wordless.site`). One live subdomain per site; rename instead of a second
  claim.
- Safe rename: new name live at once, old name → 301 redirect to the new
  name for 90 days (`redirect_until = now + 90d`), old → new path preserved.
  Renaming BACK to the site's own just-renamed-away name works (P2 fix, see
  §6): the site's own redirect row is dropped and the name goes live again.
- Attach a custom domain: the screen shows the single DNS record to add
  (`CNAME <host> -> wordless.site`), per-row "Verify now", and live status.
  Verification is real DNS-over-HTTPS against Cloudflare DNS.
  Statuses: `pending_verification` → `dns_verified` (DNS right) /
  `failed` (DNS answered with a different record — `dns_found` names the
  wrong value) / stays pending with `check_error` when DNS is unreachable.
  **`dns_verified` ≠ `active` and ≠ serving** — see §5.
- Per-site domains on multisite, plus a network-admin list of all sites'
  domains (`GET /api/domains`; 403 hides the section).
- `wl_domains` table (migration 0019): `kind` subdomain|custom, `hostname`
  UNIQUE, `status` active|pending_verification|dns_verified|failed|redirect,
  `redirect_to`, `redirect_until`, `dns_expected`, `dns_found`,
  `last_checked_at`, `check_error`.

### 5. Cloudflare for SaaS — THE DECISION NEEDED (flagged, not hidden)

The 20 Nov Q14 decision ruled custom-hostname domain mapping OUT because
Cloudflare for SaaS is paid. Proposal p10 says to use it. P2 implements the
whole product-side flow (claim / verify / status / redirects / network list)
so it works with a platform subdomain today and with a custom domain the
moment the platform mapping exists — but **custom domains are NOT live and
P2 does not claim they are**:

- Works free today: platform subdomains (`<name>.wordless.site`) claim,
  rename, 90-day redirect, Host-header routing — all proven locally.
- Works free today: custom-domain DNS verification (DoH) and failure states
  naming the wrong record.
- BLOCKED on a paid decision: actually SERVING a site on a custom hostname.
  That needs Cloudflare for SaaS (custom hostnames), a paid add-on. Until
  the user decides and pays, a `dns_verified` custom domain shows
  "DNS verified — not serving yet" in the UI. P2 signed the user up for
  nothing paid.

### 6. Bugs found by the acceptance work and fixed in P2

1. `GET /api/sites/:id/domains` returned `currentSubdomain` as the whole
   Domain row (`active_subdomain` returns `Option<Domain>`). The admin type
   declares it `string | null`. Fixed in `routes_p2.rs`: mapped to the
   hostname. (Found by `scripts/acceptance-p2.sh`, 4 Dec ~12:04.)
2. Renaming back to the site's own just-renamed-away name was refused with
   "was renamed away and still redirects" — the site's own live redirect row
   blocked it. Fixed in `domains.rs`: `drop_own_redirect` deletes a redirect
   row for the target hostname when it belongs to THIS site, before the
   availability check (another site's redirect still blocks with the right
   reason). Same fix applied to `claim_subdomain`. Unit test added to
   `claim_rename_redirect_90_days` (rename A→B→A, B redirects to A, other
   sites still cannot take either name). (Found by the acceptance script's
   re-run, 4 Dec ~12:05.)
3. Acceptance script's expected market name was "Market Store"; the manifest
   name is "Market". Script-only fix.
4. Acceptance script's unit-proof check piped `cargo test` through
   `tail -1 | grep -q "0 failed"` — cargo test's output ends with a blank
   line, so `tail -1` always grabbed the blank line and the check always
   failed. Fixed: grep the whole output. (This was misread as transient
   concurrent-edit breakage on two runs before the pipeline was tested
   directly.)
5. Acceptance script's entry-chunk check grepped for "enrolment" — the
   Dashboard's next-actions card registry legitimately carries the label
   `enrolments-exams` in the entry chunk (label only; the card renders and
   fetches only when Edu is active). Needle changed to "question bank",
   which is School-page-only UI text (entry 0, School chunk 1).

### 7. Marketplace groundwork only

Directory data model + contract checks from P0 kept; no public marketplace
UI built (per the brief).

## Files created / changed

Created:
- `plugins/writer/wordless.json`, `plugins/edu/wordless.json`,
  `plugins/market/wordless.json`, `plugins/socio/wordless.json`,
  `plugins/seo/wordless.json`
- `plugins/market/templates/product.html`,
  `plugins/edu/templates/course.html`, `plugins/edu/templates/exam.html`,
  `plugins/socio/templates/profile.html`
- `migrations/0019_p2.sql` (rebuilds `wl_extension_instances` for the v3
  lifecycle, seeds the five first-party rows active for site 1, creates
  `wl_domains`)
- `crates/wordless-extensions/src/manifest.rs` (strict `wordless.json`
  validation, semver/range parsing, route-collision + cron-budget checks)
- `crates/wordless-extensions/src/first_party.rs` (embedded manifests +
  fallback templates, `CORE_LOCKED_SLUGS = ["writer"]`)
- `crates/wordless-extensions/src/lifecycle.rs` (activate/deactivate/remove,
  approval summary, strict `is_plugin_active`)
- `crates/wordless-multisite/src/domains.rs` (subdomain/custom-domain model,
  availability, claim/rename/verify, Host resolution, 90-day redirect)
- `crates/wordless-worker/src/routes_p2.rs` (plugin v3 + Domains API,
  live DoH verification)
- `admin/src/pages/Domains.tsx` (Settings > Domains)
- `admin/vitest.config.ts` (excludes the `node:test` builderHistory file —
  closes P1 open item 15)
- `scripts/gen-first-party-manifests.mjs` (regenerates the five manifests
  from the real route tables + DDL)
- `scripts/acceptance-p2.sh` (P2 acceptance; see §9 for its run status)

Changed:
- `crates/wordless-extensions/src/{registry,lib,test_support}.rs`
  (site-aware registry, `runtime_disabled` kill switch, 0019 schema)
- `crates/wordless-multisite/src/lib.rs` (`pub mod domains`, `redirect_to`
  on `SiteResolution`, `platform_domain` param on `resolve_site`, MemDb 0019)
- `crates/wordless-cms/src/document.rs` (raw `attrs.html` 100k cap)
- `docs/v3/04-document-model.md` (raw ratified §2.1/§2.2/§4)
- `docs/v3/02-plugin-manifest.md` (§3.2: `wl_woo_products` never existed —
  P8 extended `wl_products`; §4.1/§4.2 grandfather clauses for v2 routes
  and menu paths; icon-set gap: the contract's "26-icon set" does not exist
  as a list — validation uses the admin's real 104 `IconName` values)
- `tests/golden/{validate,run,render,gen-fixtures}.mjs`,
  `tests/golden/fixtures/{blog,school,shop,portfolio}.json`,
  `tests/golden/snapshots/blog-document.json`,
  `tests/golden/snapshots/CHANGES.md` (raw block; fixture manifests gained
  the `mailTemplates` + `mail.send` the generator had been dropping)
- `crates/wordless-worker/src/{lib,context,routes,routes_p2,routes_p3,routes_p6,routes_proxy}.rs`
  (routes_p2 registration, platform-domain env + 301 redirect handling,
  4 proxy gates, 29 commerce/shop gates, test ctx `platform_domain`)
- `admin/src/{App.tsx,lib/types.ts,lib/api.ts,pages/Plugins.tsx,pages/Settings.tsx}`
  (lazy code-split, strict v3 gate, route guards, `V3PluginsSection`,
  Domains nav + Settings card)

## Test results (real counts)

| command | result | when |
|---|---|---|
| `cargo test -p wordless-multisite --lib` | 11 passed, 0 failed | 4 Dec ~12:20 |
| `cargo test -p wordless-extensions --lib` | 56 passed, 0 failed | 4 Dec ~12:20 |
| `cargo test -p wordless-cms --lib document` | 10 passed, 0 failed | 4 Dec ~12:20 |
| `cargo test -p wordless-worker --lib` | 12 passed, 0 failed | 4 Dec ~12:05 |
| `cargo test --workspace --lib` | 824 passed, 0 failed (42 suites ok) | 4 Dec ~12:55 |
| `npm run test:golden` | 108 passed, 0 failed (4 golden sites) | 4 Dec ~12:20 |
| `npm test` (admin, vitest) | 40 passed, 0 failed | 4 Dec ~12:20 |
| `node --test admin/src/lib/builderHistory.test.ts` | 3 passed, 0 failed | 4 Dec ~12:20 |

Notes on the counts: the golden (95 → 108) and admin vitest (15 → 40)
counts and the extensions count (53 → 56) grew during this session because
another agent is concurrently extending the same checkout (new golden
checks, new admin tests). The numbers above are what the commands printed
when run; they are not P2-only deltas.

## Acceptance evidence

Local dev: `wrangler dev --local` on port 8797 (admin `admin` /
`smoke-admin-2026`, local-dev only). `WORDLESS_NO_WASM_OPT=1` is needed for
local runs until the stale 3 MiB size gate in `scripts/build-worker.sh` is
updated (see §10).

### Live probing, 4 Dec ~12:01–12:04 (before the concurrent tree breakage)

- Market toggle: deactivate → `GET /api/woo/products` 404
  `plugin_inactive`, `GET /api/commerce/products` 404 `plugin_inactive`,
  `GET /shop` 404 (site 404 page, no shop content). Re-activate
  (`{approved:true}`) → `/api/woo/products` 503 (gate open, proxy reached,
  no sub-worker locally — honest), `/shop` 200,
  `/api/commerce/products` 200 with real data ("Parity Import Hoodie",
  NGN). Activate without `approved:true` → 400. Writer deactivate → 409.
  Market left active.
- Domains (site 3, slug `p2news`, title "P2 News"): claim `p2news` →
  201 `p2news.wordless.site` active; `?label=p2news` → `available:false`
  ("already taken"); fresh name → available. Host routing:
  `Host: p2news.wordless.site` → site 3; site-3 home lists the site-3 post
  (id 9010), site-1 home does not. Rename `p2news` → `p2morning` → 200:
  old row → redirect, `redirectUntil: 2027-03-04T12:01:34Z` (~90 days);
  old-host request → HTTP 301, `Location: http://p2morning.wordless.site/some-post`
  (path preserved). Custom domains `p2test.example.com` and `example.com`
  attached → `pending_verification` with
  `dnsExpected: "CNAME <host> -> wordless.site"`. Verify on a subdomain →
  400 ("Only custom domains need DNS verification"). Network list
  `GET /api/domains` → all 4 domains. `GET /admin/` → 200.
- Caveat 1: live DoH verification from workerd cannot reach the internet in
  this VM — verify returns 200 but the row stays `pending_verification`
  with `check_error: "Could not reach DNS to check the record: DNS lookup
  failed: Error: internal error; …"`. That is the designed `Unreachable`
  branch working as specified (curl DoH from the VM itself works). The
  live **failed** (wrong record named) and **dns_verified** states therefore
  cannot be demonstrated from this VM; they are proven by the Rust unit
  tests with a fake lookup (`custom_domain_verification_states` in
  `domains.rs`), and the acceptance script asserts them from those tests
  and branches on the live verify outcome.
- Caveat 2: site-3 home `<title>` still reads "Fixture Site" — `blogname`
  is a global (non-site-scoped) option, a pre-existing P12 behaviour, not a
  P2 routing failure; the post-listing difference is the proof of routing.

### `scripts/acceptance-p2.sh` — FINAL RUN: 58 passed, 0 failed (4 Dec ~12:50)

- First run, 4 Dec ~12:02: **28 checks passed**, 1 fail (the script's own
  wrong "Market Store" string), then aborted on the `currentSubdomain`
  shape bug (§6.1). Every Market-toggle, subdomain-claim, availability and
  Host-routing check in the script passed live.
- Second run, ~12:05: aborted on the rename-back bug (§6.2).
- Third run, ~12:30: **55 passed, 3 failed** — the entry-chunk `enrolment`
  needle (§6.5) and the two unit-proof checks (§6.4, `tail -1` bug).
- Fourth run, ~12:43: aborted at login — wrangler dev never came up inside
  the 300 s health wait because the tree was briefly broken by a concurrent
  edit mid-build. The script now restarts the dev server once after 30 s
  and aborts with the wrangler log tail if it still does not come up,
  instead of running 50 checks against a dead server.
- Fifth run, ~12:50: **58 passed, 0 failed.** All sections green:
  Market toggle on/off (404 `plugin_inactive` off, 503 proxy-reached /
  200 shop on, approval-required 400, writer core-lock 409), subdomain
  claim + availability + Host routing + rename with 90-day redirect
  (301, path-preserving Location, 90.0 days asserted), custom-domain
  attach + verify (pending + `checkError` branch — see caveat 1 below),
  verify-on-subdomain 400, network list, bundle checks (39 chunks, first
  load 312,611 B — under budget; no School/Plugins page code in the
  entry), `GET /admin/` 200, and the Rust unit proof for the DNS states
  and lifecycle. Market restored to active at the end; the p2news site,
  its domains and the P2 test post stay in the local D1 (shared scratch).

## 9. Concurrent edits on the same checkout (4 Dec ~12:06–12:50) — resolved

While P2 was finishing, another agent edited the same checkout continuously
(`routes_newplugins.rs`, `routes.rs`, `wordless-cms/src/menus.rs`,
`posts.rs`, `search.rs`, `wordless-kernel/src/menu.rs`,
`wordless-membership`, `wordless-toggles`, `wordless-media`, admin, golden
harness, … — mtimes every few minutes). At 12:20 `cargo check -p
wordless-worker --target wasm32-unknown-unknown` reported **22 errors**,
including syntax errors, missing `Box::pin` wrappers on 5 newsletter/events
handlers, menu `CreateMenuItemInput`/`UpdateMenuItemInput` initializers
missing the new `mega`/`visibility`/`object_type` fields, a `RenderOptions`
initializer missing `header_footer`/`layout_choice`/`site_id`, and a 4-arg
function called with 3 args. Those were half-finished refactor edits
outside P2 scope; P2 did not touch those files and did not guess their
design. One exception, a mechanical 2-line fix P2 did make in the shared
`wordless-media/src/service.rs` (the other agent's new `AttachmentMeta.decorative: bool`
field was missing from the `parse_meta` initializer — P2 added
`decorative: parsed.get("decorative").and_then(|v| v.as_bool()).unwrap_or(false)`,
following the file's own pattern; the other agent fixed the second
initializer themselves minutes later). The tree went green during the
session: final `cargo test --workspace --lib` 824/0 and acceptance
**58/0**. The acceptance script now tolerates a concurrently-edited tree:
one retry on the unit-proof checks, one dev-server restart on a health
timeout, and a clear abort with the wrangler log tail if the server never
comes up. Counts that grew during the session (golden 95 → 108, admin
vitest 15 → 40, workspace 707 → 824, admin chunks 30 → 39) are the other
agent's additions, recorded here as measured, not as P2 deltas.

## 10. Open items for P3

1. Cloudflare for SaaS decision (§5) — user must choose before custom
   domains can serve.
2. Mail kernel service (new requirement, 4 Dec 2026): SMTP + API providers
   (Resend, SendGrid, Mailgun, Brevo, Postmark) + log-only test mode,
   Settings > Mail setup under 2 minutes with a Test button and live
   status, secrets in Cloudflare secrets never in D1/logs, one central
   queue/log with retry, shared templates per plugin (Edu admission/result/
   fee receipt, Market order/shipping, Socio welcome/message, core password
   reset); plugins call kernel `send_mail` only. Current v2 has only mock +
   generic HTTP provider.
3. Writer deactivation (P3 decision): no fallback writer exists in P2.
4. Per-site plugin-table isolation: v2 plugin tables have no `site_id`
   column; activation gates routes/nav/code but rows are network-wide.
5. SEO public-file separation: `/sitemap*`, `/robots.txt`, `/llms*` are
   kernel public surface in P2.
6. Theme-side template check at activation (fallback template is the P2
   source of truth).
7. Stale 3 MiB size gate in `scripts/build-worker.sh` (and `size-report`):
   the Worker limit is now 64 MiB uncompressed (Cloudflare changelog
   2026-09-04). P2 WASM sizes: optimized 3,251,469 B, unoptimized
   3,749,242 B (~4.9% of 64 MiB). Until the gate is updated, local runs
   need `WORDLESS_NO_WASM_OPT=1`.
8. Phone-acceptance pass and 4G TTFB measurement (P1 open items): still
   unmeasured — no live browser/phone in this VM. Say so plainly; do not
   fake them.
9. `blogname` is a global option, so a multisite home title does not follow
    the site title (P12 behaviour surfaced by P2 probing).
10. P1 open item 14 (login page radial-gradient glows) still untouched.
11. Package C not built.
