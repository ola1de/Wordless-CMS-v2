# P4 Completion — Market + Socio as full v3 plugins

Date: 4 Dec 2026. Builder: P4 (Market + Socio). Scope: P4 only, local
work only. No GitHub push, no Cloudflare deploy, no repo or v1/v2 work
deleted, no new cron trigger. P0–P3 complete; P4 verifies and completes
Market and Socio as proper v3 plugins on the P2 lifecycle, reusing the
existing crates (`wordless-commerce`, `wordless-woocommerce`,
`wordless-social`, `wordless-social-worker`,
`wordless-woocommerce-worker`). The tree was green at the start
(`cargo test --workspace --lib`: 842 passed, 0 failed, 42 suites) and
is green at the end.

## What P4 delivered

### 1. Market as a proper plugin

- **Manifest** (`plugins/market/wordless.json`, regenerated): 76 routes,
  12 tables, `mail.send` capability, mail templates
  `market.order-confirmation` + `market.shipping`, dashboard
  `{section: "Store", widgets: ["orders"]}`. The mail templates and
  the dashboard widget are now also emitted by the API view
  (`GET /api/plugins/v3` carries `mailTemplates` + `dashboard` —
  P2's view did not; P3's manifest had them only in `wordless.json`).
- **Mail — only what is actually sent.** `market.order-confirmation`
  was already sent on paid (3 call sites in `routes_p3.rs`).
  `market.shipping` is newly wired: `send_shipping_notification` in
  `crates/wordless-worker/src/routes_p3.rs`, called by the order
  transition handler when status becomes `fulfilled`. Orders store no
  tracking number, so `tracking_line` is empty. `market.payment-received`
  is NOT declared (no distinct trigger — the paid event already sends
  the order confirmation, and sending both would double-mail the
  customer). `market.refund` is NOT declared (no refund flow exists:
  no refunded order status, no refund endpoint). Both are listed as
  planned in the capability matrix instead.
- **Storefront theme** (`themes/storefront/`): product grid, cart
  drawer and checkout clarity on theme tokens. Palette derived from
  the golden shop fixture light values (primary #1D4ED8, accent
  #1E40AF, plus danger #B91C1C / success #15803D so stock states use
  tokens, not hardcoded colours). `templates/product.html` is wired
  into the renderer as `TemplateKind::Product`
  (`wordless-render/src/templates.rs`, `src/shop.rs`;
  candidates `product.html → page.html → index.html`).
- **Template-source check at activation** (same rule as P3/Edu):
  activating Storefront then re-activating Market records
  `product = "theme"`; the Plugins page shows the per-template source
  line ("from the active theme" / "plugin fallback").

### 2. Socio as a proper plugin

- **Manifest** (`plugins/socio/wordless.json`, regenerated): 44 routes
  (43 + the new dashboard route), 10 tables, `mail.send` capability,
  mail templates `socio.friend-request`, `socio.new-message`,
  `socio.group-invite`, dashboard
  `{section: "Community", widgets: ["community"]}`.
- **Mail — switched from the generic integrations mailer to the kernel
  `send_templated`, for the 3 mappable kinds only.** `friend_request →
  socio.friend-request`; `message → socio.new-message` (excerpt = the
  latest message in the thread, truncated to 140 chars);
  `group_invite → socio.group-invite` (group name looked up from
  `wl_groups`). Kinds with no kernel template (`friend_accepted`,
  `activity_like`, `activity_mention`, `group_join_request`,
  `group_approved`) stay in-app only — a deliberate, visible decision.
  `socio.welcome` and `socio.comment-reply` are NOT declared: there is
  no clean join event (profiles are created lazily on first GET) and
  activity has no comments. Both are listed as planned in the matrix.
- **Community dashboard widget**: new `crates/wordless-social/src/stats.rs`
  (`community_dashboard_stats`: members, visible posts only, groups,
  messages) + `GET /api/social/dashboard` in the social worker
  (admin-only, `manage_options`), proxied via `routes_proxy.rs`,
  fetched by the admin only when Socio is active, following the P3
  school-widget pattern exactly.
- **Community theme** (`themes/community/`): profile header, feed
  column, member directory on theme tokens (teal: primary #0F766E,
  accent #115E59). The social public pages do NOT go through the
  block renderer, so the profile template is not renderer-wired;
  instead the social shell now links `/theme.css` and uses theme
  preset tokens (`--wp--preset--color--*`) plus the
  `.profile-header` / `.feed-column` / `.member-directory` hooks the
  Community theme styles (`routes_social.rs`: `social_html`,
  `/members`, `/members/:id`, `/activity`).
- **Template-source check at activation**: activating Community then
  re-activating Socio records `profile = "theme"`.

### 3. In-dashboard capability matrix

New page `admin/src/pages/CapabilityMatrix.tsx` (lazy chunk, nav entry
under Plugins, no suite gate — it shows all plugins):

- **Themes × plugin templates** — live from `GET /api/themes/:slug`
  file lists: product (market), course + exam (edu), profile (socio)
  per theme; "Theme" vs "Plugin fallback" per cell, plus the
  fallback-in-use line from each plugin's activation record.
- **Plugins — what each provides** — live from `GET /api/plugins/v3`:
  status, route/table counts, capability ids, menu, kernel mail
  templates actually sent, dashboard widgets.
- **Planned — not shipped** — curated, clearly labelled as roadmap
  (not manifest data): `market.payment-received`, `market.refund`,
  the renderer plugin-fallback step, the shop-manager role,
  `socio.welcome`, `socio.comment-reply`, mail for likes/mentions/
  accepts/approvals, the profile-template renderer step, live
  proctoring, the PIN brute-force rate limit, the Stripe fee webhook,
  per-site isolation of v2 tables, serving on a custom domain, phone
  acceptance / 4G TTFB measurement. Each with the reason and the note
  it is recorded in.

### 4. Budgets — measured, not claimed

One site running Edu + Market + Socio (acceptance run 3, 4 Dec 2026):

| Measure | Budget | Measured |
|---|---|---|
| Public page `/shop` | < 300,000 B | **5,710 B** |
| Public page `/` (home) | < 300,000 B | **6,844 B** |
| Public JS `/wl-client.js` | < 50,000 B | **879 B** (the only external script on public pages; the second `<script>` on `/shop` is a JSON-LD data block, not code) |
| Dashboard first load (entry JS + CSS, uncompressed) | < 500,000 B | **315,132 B** (entry JS 256,603 B + CSS 58,529 B) |

Admin ships 40 JS chunks (code-split): Commerce, School, Social and
CapabilityMatrix each as their own lazy chunk; the entry chunk has no
School page code (`question bank` absent) and no suite page code.

A blog-only site ships none of their code — proven by deactivating
edu + market + socio and checking: `/api/social/activity`,
`/api/woo/products`, `/api/school/admissions` and
`/api/social/dashboard` all 404 with `plugin_inactive`; `/shop` and
`/members` 404 with their content gone; the blog home (6,844 B) loads
only the kernel client script and carries no `member-directory` /
`feed-column` hooks and no storefront markup. (The nav menu keeps its
`/shop`, `/members`, `/school` links while inactive — the menu is user
content, not shipped code; the routes behind the links 404.)
Re-activation restores all three suites.

## Files created / changed (exact paths)

Created:

- `crates/wordless-social/src/stats.rs`
- `scripts/acceptance-p4.sh`
- `docs/v3/P4-COMPLETION.md` (this note)
- `themes/storefront/{style.css, theme.json, templates/home.html, templates/product.html, templates/single.html, templates/page.html, templates/archive.html, templates/search.html, templates/404.html, templates/index.html, parts/header.html, parts/footer.html}`
- `themes/community/{style.css, theme.json, templates/home.html, templates/profile.html, templates/single.html, templates/page.html, templates/archive.html, templates/search.html, templates/404.html, templates/index.html, parts/header.html, parts/footer.html}`
- `admin/src/pages/CapabilityMatrix.tsx`

Changed:

- `crates/wordless-worker/src/routes_p3.rs` (shipping mail on fulfil)
- `crates/wordless-worker/src/routes_proxy.rs` (social dashboard route)
- `crates/wordless-worker/src/routes_p2.rs` (`plugin_view` emits `mailTemplates` + `dashboard`)
- `crates/wordless-social-worker/Cargo.toml` (`wordless-mail` + `wordless-multisite` deps)
- `crates/wordless-social-worker/src/ctx.rs` (`site_id` + `mail_secrets`)
- `crates/wordless-social-worker/src/lib.rs` (Ctx construction)
- `crates/wordless-social-worker/src/routes_social.rs` (kernel mail for 3 kinds, dashboard route, theme-linked social shell + hooks)
- `crates/wordless-social/src/lib.rs` (doc comment)
- `crates/wordless-social/src/service_tests.rs` (stats test)
- `crates/wordless-extensions/src/first_party.rs` (socio route count 43 → 44)
- `crates/wordless-render/src/templates.rs`, `src/shop.rs` (`TemplateKind::Product`)
- `crates/wordless-themes/src/registry.rs` (Storefront + Community seeding, 4 new tests)
- `scripts/gen-first-party-manifests.mjs` (market/socio manifest entries)
- `plugins/market/wordless.json`, `plugins/socio/wordless.json` (regenerated)
- `plugins/market/templates/product.html`, `plugins/socio/templates/profile.html` (real data contracts)
- `admin/src/lib/types.ts` (`V3Plugin.mailTemplates` + `dashboard`, `CommunityDashboardStats`)
- `admin/src/lib/dashboard.ts` (`community` widget, `socio` gate, admin default)
- `admin/src/lib/dashboard.test.ts` (`socio` in plugin fixtures + community gating test)
- `admin/src/components/DashboardWidgets.tsx` (`CommunityWidget`)
- `admin/src/pages/Dashboard.tsx` (socio in `pluginsActive`, community fetch, render case, deps)
- `admin/src/App.tsx` (CapabilityMatrix lazy route + nav entry)

Shared files touched (minimal, listed): `routes_p2.rs`, `routes_p3.rs`,
`routes_proxy.rs`, `first_party.rs`, `templates.rs` + `shop.rs`
(`wordless-render`), `registry.rs` (`wordless-themes`),
`gen-first-party-manifests.mjs`, `Dashboard.tsx`, `App.tsx`,
`dashboard.ts`, `DashboardWidgets.tsx`, `types.ts`. No other builder's
work was edited.

## Tests — real counts

All run locally on 4 Dec 2026, after the last code change (the only
changes after these runs were to `scripts/acceptance-p4.sh` itself):

- `cargo test --workspace --lib`: **847 passed, 0 failed, 42 suites**
  (842 baseline + 1 new social stats test + 4 new theme tests).
- `npm test` (admin vitest): **62 passed, 0 failed** (6 files;
  61 at P3 + 1 new community gating test).
- `tsc -p tsconfig.json --noEmit` (admin): **clean, no errors**.
- `npm run test:golden`: **114 passed, 0 failed** (4 golden sites).
- `bash scripts/build-admin.sh`: builds in ~3.5 s, 40–41 chunks
  (41 in the first build, 40 in the acceptance run — chunk count
  varies with the build's content hashing, not with missing code;
  Commerce / School / Social / CapabilityMatrix chunks all present
  in both).

## Acceptance evidence — `scripts/acceptance-p4.sh`

Run 3, 4 Dec 2026, main :8799 + social :8807 + woo :8808 + school
:8813, `WORDLESS_NO_WASM_OPT=1`: **167 passed, 0 failed**
(exit 0). Runs 1–2 found and fixed 6 script issues, all in the script
or its assertions, none in product code: the fulfil response carries
no `queued` field (the mail-queue check is the proof); the community
dashboard counts real profiles, which are created lazily (members now
read their profiles first — run 3 counted 3); `/shop`'s second
`<script>` is JSON-LD data, not code; the blog home keeps menu links
to suite routes that 404; the friend request/accept steps are
re-run-tolerant (409/404 when already friends).

Evidence highlights (run 3):

- Manifests: market 76 routes / 12 tables, socio 44 / 10, edu 101 / 27;
  `mail.send` and the mail templates + dashboard widgets present in
  the `GET /api/plugins/v3` API view.
- Market e2e: variable "P4 Hoodie" (Size × Colour, S/Red 1299,
  M/Blue 1499, parent price synced to 1299); coupon `P4ONE…` fixed 500,
  `maxUses: 1`; cart 3297; mock checkout 201 with
  `discountMinor: 500`; signed mock webhook → order paid; replay →
  `duplicate`; coupon usage 1 after paid and still 1 after replay;
  variation stock 5 → 4; paid → fulfilled 200; `market.shipping`
  and `market.order-confirmation` both queued in the Mail kernel to
  the buyer; `/shop` lists the hoodie and the product page has the
  Size selector and the S/Red variation.
- Socio e2e: friend request + accept (friend-request mail queued);
  post visible in B's feed; like → `likeCount: 1`; group created +
  joined; group invite (group-invite mail queued); private message
  (new-message mail queued, B reads it); admin hide → the post is
  gone from A's and B's feeds while the admin list still shows it
  with `status: "hidden"`; `GET /api/social/dashboard` counts
  3 members; `/members` (member-directory hook, lists P4 B),
  `/members/:id` (profile-header + feed-column hooks), `/activity`
  (feed-column hook, links `/theme.css`) all 200.
- Themes: Storefront activation → market `product = "theme"`;
  Community activation → socio `profile = "theme"`; default theme
  restored. `GET /api/themes/storefront` contains
  `templates/product.html`; Community contains `templates/profile.html`.
- Budgets: see the table above.
- Blog-only: all three suites deactivated → suite routes, public
  pages and dashboard endpoints 404 `plugin_inactive`; re-activation
  restores everything; edu, market, socio left active and the default
  theme re-activated at the end of the run.
- Rust unit proof inside the script: `wordless-social`,
  `wordless-commerce`, `wordless-themes`, `wordless-extensions`,
  `wordless-render` all "0 failed".

## Open items for the integration pass

1. **Plugin-fallback renderer step (contract 03 §3.3 step 2) still not
   wired.** A theme without `product.html` renders `page.html`, not
   the plugin's fallback template. Activation records theme vs
   fallback and the Plugins page shows it, but the renderer does not
   select the fallback. Same gap exists for the profile template,
   which is not renderer-wired at all (social pages use the shell +
   theme stylesheet + hooks).
2. **Order transition response does not report the mail outcome.**
   The P3 admit/verify responses carry `"queued": 1`; the
   `paid → fulfilled` transition returns the plain order envelope.
   The shipping mail is queued (proven by the mail-queue check), but
   the caller cannot see that from the response. Minor inconsistency
   to align.
3. **`market.payment-received` / `market.refund`,
   `socio.welcome` / `socio.comment-reply` unwired** — see the reasons
   in §1/§2 above and the matrix's Planned section. A refund flow
   would be needed before `market.refund` can exist; a real join event
   before `socio.welcome`; activity comments before
   `socio.comment-reply`.
4. **Per-site isolation of v2 plugin tables still outstanding** (P2
   known limit): tables have no `site_id`; activation gates routes,
   nav and code, but rows are network-wide.
5. **Stripe fee webhook not wired** (P3 open item); Paystack /
   Flutterwave fee webhooks are verified.
6. **PIN brute-force rate limit missing** (P3 open item); **no live
   proctoring** for CBT exams (P3 open item).
7. **Phone acceptance / 4G TTFB unmeasured** — no live browser or
   phone in this VM; the HTTP checks prove the API and routing the
   pages read. A real-browser pass over the Store / Community tabs,
   the Plugins page, the capability matrix page and both new themes
   is still open.
8. **Stale 3 MiB WASM gate in `scripts/build-worker.sh`** (P3 open
   item, still blocking): the main worker is 3,908,850 B optimized —
   6.1% of the real 64 MiB Cloudflare limit (changelog 2026-09-04).
   The acceptance run uses `WORDLESS_NO_WASM_OPT=1` locally; the
   gate needs updating, not working around.
9. **Shared local D1 contention (`SQLITE_BUSY`)** (P2/P3 known
   limit): the acceptance script retries (6 × 15 s) and passed, but
   concurrent builders' runs can still slow or flake a run.
10. **Live payment verification unproven in this VM** — workerd cannot
    reach the internet here and no live provider keys exist; the mock
    path is verified live and webhook signature + amount checks are
    proven by Rust unit tests.
11. **Shop-manager role does not exist server-side** (P3 note): the
    dashboard registry maps it, but only administrators manage the
    store.
12. **Nav menu keeps suite links while plugins are inactive.** The
    menu is user content; the routes behind the links 404, but the
    links themselves stay visible. Worth a product decision: hide
    menu items whose plugin is inactive, or leave them as the user
    placed them.
