# Integration Pass Completion — WORDLESS v3 Package B

Date: 4 Dec 2026. Builder: integration pass. Scope: code only, local
work only in `~/workspace/wordless/wordless-rust/`. No GitHub push, no
Cloudflare deploy, no production touch, no new cron trigger, no
purchase, no paid Cloudflare feature. Reads
`docs/v3/P4-COMPLETION.md` "Open items for the integration pass"
(§1–12), `docs/v3/P3-COMPLETION.md` and `docs/v3/MAIL-COMPLETION.md`
first — they are authoritative on what was open and why.

## Fixed

### 1. Plugin-fallback renderer step (contract 03 §3.3 step 2) — WIRED for product

- `crates/wordless-render/src/pages.rs`: `RenderOptions` gains
  `plugin_fallback_template: Option<(String, String)>` (template
  file name + content). `finish_page` injects it into the theme's
  files only when the theme ships no template of that name, so
  precedence is theme template → plugin fallback → theme
  `index.html` → kernel minimal page. The injected file renders
  against the theme's own parts (header/footer), so the page keeps
  the theme's chrome on the theme's tokens. No clone when there is
  no fallback or the theme already ships the template.
- `crates/wordless-worker/src/routes_p3.rs`: the `/shop/:slug`
  route supplies the Market fallback from
  `wordless_extensions::first_party_template("market", "product")`.
- `crates/wordless-render/src/templates.rs`: the stale
  `TemplateKind::Product` doc (fallback "still recorded at
  activation, not selected by the renderer") updated.
- Test: `pages::tests::product_page_uses_plugin_fallback_when_theme_has_no_product_template`
  — a theme with only `index.html` renders the fallback (marker
  present, index marker absent); a theme with `product.html` wins
  over the fallback. The test's theme also ships `page.html`: the
  first version of this test (no `page.html`) passed while the live
  page still rendered `page.html` — see the layout bug below.
- **Live bug found and fixed while proving this item.**
  `resolve_page_layout` called `resolve_layout` with EMPTY plugin
  and fallback layout lists, so a plugin kind fell through to the
  kernel-default "page" layout, whose template is `page.html` —
  and `select_template` lets a layout template win before the
  kind-default candidates, so the injected fallback was never
  selected on any theme that ships `page.html` (every theme). The
  fix passes the kernel's per-plugin fallback layouts
  (`wordless_layouts::all_fallback_layouts()`) into
  `resolve_layout`: a plugin kind now resolves to its fallback
  layout (template `None`, 05 §9), so the kind candidates pick the
  injected fallback. Theme layouts still win first and a stored
  choice still wins first; fallback layouts only cover plugin
  kinds, so core kinds resolve exactly as before. The regression
  test above was verified to FAIL with the fix reverted and PASS
  with it applied. A second test,
  `templates::tests::real_market_fallback_template_keeps_its_html_comment`,
  renders the real `plugins/market/templates/product.html` and
  asserts its `<!-- Market fallback template -->` comment survives
  — kept as a regression guard for the live marker the probe
  checks for.
- Evidence: `cargo test -p wordless-render --lib`: **35 passed, 0
  failed** (32 baseline + fallback test + comment test + menu
  test, §5); live probe §10.

### 1b. Profile template — LEFT OPEN (not feasible without a risky refactor)

The profile template is still not renderer-wired, deliberately.
The social pages (`/members`, `/members/:id`, `/activity`) do not
go through the block renderer at all: they are hand-built HTML in
the Socio worker (`crates/wordless-social-worker/src/routes_social.rs`,
`social_html`), which does not depend on `wordless-render`. Wiring
the profile fallback would mean adding that dependency and
re-plumbing the member pages through `finish_page` with a
`TemplateContext` — a refactor of a working public surface with
visibility rules (private / friends-only / blocked profiles hide
members from each other) that live in the shell today. The P4
position stands: the social shell links `/theme.css` and uses the
theme preset tokens plus the `.profile-header` / `.feed-column` /
`.member-directory` hooks the Community theme styles. The
`plugins/socio/templates/profile.html` fallback remains the theme's
record of the data contract (title = display name; content = bio,
then the visible activity feed), and activation still records
`profile = "theme"` vs `"fallback"`.

The same applies to the Edu `course` / `exam` templates: the public
course page (`/school/courses/:slug`) is hand-built HTML in the
school worker (`routes_school.rs`), not renderer-driven, so there
is no renderer step to wire them into either. Their fallbacks
likewise remain the contract record.

### 2. Order transition response reports the mail outcome — FIXED

- `crates/wordless-worker/src/routes_p3.rs`: `send_order_confirmation`
  and `send_shipping_notification` now return the mail outcome
  (`{delivered, queued, provider, error?}`) instead of discarding
  it, and the transition handler returns the P3 shape —
  `{"order": <order>, "mail": {"sent": [...], "delivered": n,
  "queued": n}}` — via a local `mail_outcomes` helper mirroring
  `routes_p3_edu.rs`. A paid → fulfilled transition now shows
  `"queued": 1` for the shipping mail. A transition with no mail
  (e.g. → cancelled) reports an empty `sent` list. The mail never
  fails the transition. The two webhook call sites keep discarding
  the outcome (`let _ = …`).
- Admin updated for the new shape: `admin/src/lib/types.ts`
  (`OrderTransitionResult`), `admin/src/lib/api.ts`
  (`transitionOrder` return type), `admin/src/pages/Commerce.tsx`
  (uses `result.order`; the notice names the queued/sent mail —
  "Shipping email queued." / "Confirmation email sent.").
- Evidence: `cargo check -p wordless-worker` clean (2 pre-existing
  warnings, neither new); `cargo test -p wordless-worker --lib`:
  **28 passed, 0 failed**; admin `tsc --noEmit` clean, vitest **62
  passed**; acceptance run live proof below (§10).

### 3. Mail templates market.payment-received / market.refund, socio.welcome / socio.comment-reply — LEFT UNWIRED (no honest trigger exists)

Checked in code, not assumed:

- `market.payment-received`: the paid event already sends
  `market.order-confirmation` (3 call sites in `routes_p3.rs`);
  there is no distinct payment-received event, and sending both
  would double-mail the customer. No trigger to wire.
- `market.refund`: there is no refund flow — no `refunded` order
  status (`is_allowed_transition` allows pending→paid/cancelled
  and paid→fulfilled/cancelled only), no refund endpoint, no
  refund code anywhere in `wordless-commerce` or the worker.
  Inventing a refund flow to have something to mail from would be
  inventing the feature, not wiring mail. Left unwired.
- `socio.welcome`: no clean join event. Profiles are created
  lazily by `ensure_profile` on first read (`view_profile`,
  `update_profile`, `GET /api/social/me` — all GETs); a GET must
  not send mail, and there is no registration/join endpoint to
  hook. Left unwired.
- `socio.comment-reply`: activity has no comments (no comment
  code in `wordless-social` or the social worker). Core post
  comments already use `core.comment-notification` instead. Left
  unwired.

All four are already listed in the Planned section of
`admin/src/pages/CapabilityMatrix.tsx` with these reasons, so no
matrix edit was needed. The templates themselves stay declared in
the kernel's 17-template list and the golden fixture (they are
valid templates; they are just never sent yet). Recorded here so
the next pass does not re-audit them.

### 4. PIN-checker rate limiting (P3 open item) — FIXED

- New additive migration `migrations/0029_pin_rate_limit.sql`: one
  new table `wl_edu_pin_attempts` (site + admission number + term +
  session → `failed_count`, `locked_until`, `updated_at`); no
  existing table altered, no existing row touched. `TestDb` applies
  it (`crates/wordless-school/src/test_support.rs`).
- `crates/wordless-school/src/results.rs`: `check_result_with_pin`
  gains a `site_id` parameter (both school-worker call sites and
  the existing tests updated). Rules: **5 wrong PINs per card,
  then a 15-minute lockout**. While locked the checker answers the
  same 404 as a wrong PIN or an unpublished card — never a 429,
  which would reveal that the admission number exists. Only a
  non-matching PIN hash counts as a failure (a correct-but-exhausted
  or expired PIN, or a correct PIN on an unpublished card, does
  not); an unknown admission number counts the same way, so
  guessing at numbers for one card is rate-limited too. A correct
  PIN clears the count; an expired lock resets it. A failure to
  write the attempts row never fails the check itself.
- Constants `MAX_WRONG_PIN_ATTEMPTS = 5`, `PIN_LOCKOUT_MS = 15 min`
  are public in `results.rs` for the next pass to tune.
- Test:
  `service_tests::pin_checker_locks_out_after_five_wrong_pins_and_recovers`
  — 4 wrong PINs then the correct PIN works; after a success the
  count resets; 5 wrong PINs lock the card (correct PIN gets the
  same 404, status 404, never a 429); 16 minutes later the correct
  PIN works again.
- Evidence: `cargo test -p wordless-school --lib`: **35 passed, 0
  failed** (34 baseline + 1 new); `cargo check -p
  wordless-school-worker` clean (1 pre-existing warning: the
  unused-`Result` on `#[event(scheduled)]`, noted in P3).

### 5. Suite nav links while their plugin is inactive — FIXED (public render only)

- `crates/wordless-render/src/pages.rs`: `nav_items` now reads
  the item type + plugin slug (`_menu_item_object`) for `plugin`
  items and hides the item from the public render while that plugin
  is inactive (one `SELECT slug FROM wl_extension_instances WHERE
  site_id = ? AND status = 'active'`, only when the menu actually
  has plugin items). Custom links are user content and are never
  hidden, whatever they point at — a user-placed `/shop` link
  stays. The admin builder still lists plugin items, marked
  "Plugin inactive" (admin API untouched). A lookup failure hides
  nothing (fail-open: a DB problem never strips a menu); a plugin
  item naming no plugin is shown (fail-open).
- Contract updated: `docs/v3/07-menu-contract.md` §2 (plugin items
  hide on the public render while inactive; was: stay visible as a
  plain link to a 404) and §5 (correction: the v3.0 text said a
  hidden parent hides its whole subtree, but the renderer promotes
  an item whose parent was dropped to top level — the orphan rule
  in §3. The builder's "hides its sub-items" label is aspirational
  until the nesting is changed; the render is the truth).
- Known edge, documented not hidden: a visible child of a hidden
  plugin item is promoted to top level (the existing orphan rule),
  not hidden with its parent — so nesting items under a plugin page
  can still surface a link to a 404ing page. That is the existing
  nesting behaviour for visibility-hidden parents too; redesigning
  nesting is out of scope for this pass.
- `product` / `course` menu items (object-linked, not plugin-type)
  are NOT hidden: they point at individual products/courses, and
  hiding them is a separate semantic change. Their pages 404 while
  the plugin is inactive, as before.
- Test:
  `pages::tests::plugin_menu_items_hide_while_their_plugin_is_inactive`
  — Market active / Socio inactive hides Members, keeps Shop
  (plugin) and the custom /shop link; flipped, the reverse; with
  the activation table dropped (lookup failure) everything renders
  again (fail-open proven).
- Evidence: `cargo test -p wordless-render --lib`: **35 passed, 0
  failed** (32 baseline + 3 new).

### 6. Stale 3 MiB WASM gate — FIXED

- `scripts/build-worker.sh`: the gate is now the real **64 MiB**
  Cloudflare limit (67,108,864 B, changelog 2026-09-04). The gate
  check and every comment saying "free-tier 3 MiB limit" / "over
  the 3 MiB free-tier limit" are updated; no stale claim remains in
  that script (the one remaining "3.9 MB" mention is the measured
  size, not a limit).
- Evidence: `bash scripts/build-worker.sh` (full run, wasm-opt
  on): `wasm-opt -Oz: 4524496 -> 3944095 bytes (limit 67108864)`,
  exit 0. The main worker is 3,944,095 B optimized — 5.9% of the
  real limit (P3: 3,908,850 B; the growth is this pass's code).
- NOT in scope, still stale: the same old gate text survives in
  `scripts/build-school.sh` and `scripts/build-converter.sh` (and
  in the header comments of the older acceptance scripts). The
  school worker (1,048,730 B at P3) is under the stale gate so it
  does not block; the converter is a different worker. Flagged
  here so the next pass can update them the same way — this pass
  was scoped to `build-worker.sh` only.

### 7. Per-site isolation — LEFT OPEN (needs a risky migration)

Assessed, not attempted. The v2 plugin tables have **no `site_id`
column at all** — `wl_products` / `wl_orders` (migration 0008),
`wl_groups` (0013), `wl_courses` / `wl_exams` /
`wl_exam_attempts` / `wl_results` (0015) and the other v2 tables
carry no site column (zero `site_id` mentions in migrations
0001/0008/0013/0015). Full isolation would need: (a) an additive
`ADD COLUMN site_id` per table (the easy part); (b) a backfill —
existing rows belong to no recorded site, so any backfill guesses
which site owns them and a wrong guess misattributes live rows;
(c) a `site_id` filter in every query across `wordless-commerce`,
the v2 school code, `wordless-social`, analytics and the render
paths — dozens of call sites, where one missed filter silently
leaks rows across sites (worse than today's known network-wide
behaviour, because it would be partial); (d) new per-site unique
indexes — e.g. `wl_products.slug` is globally `UNIQUE`, and
SQLite cannot drop a UNIQUE constraint without rebuilding the
table, which is a data-risk migration on live rows. Activation
gating (routes, nav, code) already holds; rows stay network-wide,
as documented since P2. Left open for a dedicated migration pass
with a backfill plan and a per-query audit — not forced here.

### 8. Mail decision doc — DONE

- `docs/v3/MAIL-DECISION.md` (new): Mail stays in Test Mode by
  default on staging (Mock is the default provider; staging ships
  with no key, deliberately); Resend is the recommended first API
  provider (simplest of the five, free 100/day, 3,000/month);
  Cloudflare Email Sending needs the Paid plan for arbitrary
  recipients; SMTP is relay-only (Workers have no TCP sockets,
  direct SMTP impossible); a real provider key is needed before
  any live send (exact steps recorded — no key invented, bought,
  or provisioned); custom domains: do NOT buy Cloudflare for SaaS
  — platform subdomains + DNS verification work free today
  (`dns_verified` means "DNS right, platform mapping still
  needed", never "live"); serving custom hostnames stays
  undecided/pending the user's paid decision. Open decisions
  listed for the user (§7 of that doc).

### 9. Not in this pass (still open, unchanged)

- **Stripe fee webhook** (P3 open item): Paystack/Flutterwave fee
  webhooks are verified; Stripe has no
  `POST /api/school/fees/webhooks/stripe` route yet. Not in this
  pass's task list; still open.
- **No live proctoring** for CBT exams (P3 open item): out of scope
  by instruction; the admin page and the Campus exam template say
  so, and still do.
- **Phone acceptance / 4G TTFB unmeasured**: no live browser or
  phone in this VM. The HTTP checks prove the API and routing the
  pages read; a real-browser pass over the Store / Community tabs,
  the Plugins page, the capability matrix page and both new themes
  is still open.
- **Shared local D1 contention (`SQLITE_BUSY`)**: the acceptance
  scripts retry (6 × 15 s); concurrent builders' runs can still
  slow or flake a run. Unchanged.
- **Live payment verification unproven in this VM**: workerd cannot
  reach the internet here and no live provider keys exist; the mock
  path is verified live and webhook signature + amount checks are
  proven by Rust unit tests. Unchanged.
- **Shop-manager role does not exist server-side** (P3 note): the
  dashboard registry maps it, but only administrators manage the
  store. Unchanged.
- **Fee schedule name is not unique** (P3 open item 9): re-runs
  accumulate same-named schedules; no uniqueness rule or
  "supersedes" flow was added. Unchanged.
- **Acceptance script header comments** in `scripts/acceptance-p4.sh`
  (and older scripts) still describe the 3 MiB gate as a P4 item to
  update; the gate is now fixed (§6). The scripts were not edited
  (per instruction); the comment is stale, not the behaviour.

## 10. Test evidence

All run locally on 4 Dec 2026, after the last code change:

| Command | Result |
|---|---|
| `cargo test --workspace --lib` | **851 passed, 0 failed** (847 P4 baseline + 4 new: render fallback, render fallback-comment, render menu hide, school PIN lockout) |
| `cargo test -p wordless-render --lib` | **35 passed, 0 failed** (32 + 3 new) |
| `cargo test -p wordless-school --lib` | **35 passed, 0 failed** (34 + 1 new) |
| `cargo test -p wordless-worker --lib` | **28 passed, 0 failed** |
| `cargo test -p wordless-cms --lib` | **61 passed, 0 failed** (untouched, sanity) |
| `cargo check -p wordless-school-worker` | clean (1 pre-existing warning) |
| `cargo check -p wordless-worker` | clean (2 pre-existing warnings, neither new) |
| `npm test` (admin vitest) | **62 passed, 0 failed** (6 files) |
| `tsc -p tsconfig.json --noEmit` (admin) | clean |
| `npm run test:golden` | **114 passed, 0 failed** (4 golden sites) |
| `bash scripts/build-worker.sh` | exit 0; wasm-opt -Oz 4,524,496 → 3,944,095 B (limit 67,108,864) |

### Acceptance (live, `scripts/acceptance-p4.sh --keep`)

`bash scripts/acceptance-p4.sh --keep`: **167 passed, 0 failed**,
exit 0, 4 Dec 2026. Log `/tmp/p4-acceptance-integration.log`.
Workers left running: main :8799, social :8807, woo :8808,
school :8813. (The main worker was restarted once during this
pass — same command, new build — after the §1 layout fix, because
wrangler dev's watcher did not rebuild on the file change; log
`/tmp/wordless-main-restart.log`.)

Targeted live probe (`/tmp/probe-integration.sh`, re-run after the
§1 fix): **25 passed, 0 failed**, 4 Dec 2026 ~15:30 UTC. Probe tmp
kept at `/tmp/tmp.nWDYsZvLIl` (fulfil.json, prod.html,
home-on/off.html). Second run's order
`9a5fc3ea-ed45-4393-adaf-ac8efc3557f8`, product
`probe-tee-1796398064`:

- Transition paid → fulfilled returns
  `{"order": …, "mail": {"delivered": 0, "queued": 1, "sent":
  [{"queued": true, …}]}}`; mail-queue check finds
  `market.shipping` queued (Test Mode, no key — expected).
- `/shop/probe-tee-1796398064` under the default theme
  (`wordless-default`, no `product.html`) renders the Market
  fallback template — the `<!-- Market fallback template -->`
  comment is present in the live HTML (1 match). This is what
  caught the §1 layout bug: the first probe run (23 passed,
  2 failed) showed the comment missing even though the unit test
  passed; the layout fix + restart resolved it.
- Probe menu with a plugin item (market, /shop) and a custom item
  (/shop): while market is active both links render on `/`; after
  deactivating market the plugin link is gone and the custom link
  stays. Probe cleanup restored the previous header menu (id 16),
  reactivated market, and deleted the probe menu; edu / market /
  socio confirmed active afterwards.
- The probe script had one cosmetic bug (login curl lacked
  `-w "%{http_code}"`, so the first run's login check failed
  while login itself succeeded) — fixed in the script; acceptance
  scripts themselves were not edited.

## Files created / changed (exact paths)

Created:

- `migrations/0029_pin_rate_limit.sql`
- `docs/v3/MAIL-DECISION.md`
- `docs/v3/INTEGRATION-COMPLETION.md` (this note)

Changed:

- `crates/wordless-render/src/pages.rs` (`RenderOptions::plugin_fallback_template`,
  `finish_page` injection, `resolve_page_layout` passing the
  kernel fallback layouts, `nav_items` plugin-hide +
  `active_plugin_slugs`, 3 new tests, orphan-rule comment corrections)
- `crates/wordless-render/src/templates.rs` (`TemplateKind::Product` doc
  + real-fallback-comment regression test)
- `crates/wordless-worker/src/routes.rs` (`render_opts` literal: new field)
- `crates/wordless-worker/src/routes_p3.rs` (product route fallback,
  transition response `mail` object, `mail_outcomes`, mail helpers
  return outcomes)
- `crates/wordless-school/src/results.rs` (PIN rate limit, `site_id` param)
- `crates/wordless-school/src/test_support.rs` (migration 0029)
- `crates/wordless-school/src/service_tests.rs` (PIN lockout test + 3 call-site updates)
- `crates/wordless-school-worker/src/routes_p3_edu.rs` (2 call sites gain `site_id`)
- `admin/src/lib/types.ts` (`OrderTransitionResult`)
- `admin/src/lib/api.ts` (`transitionOrder` return type + import)
- `admin/src/pages/Commerce.tsx` (transition response unwrap + mail notice)
- `scripts/build-worker.sh` (64 MiB gate)
- `docs/v3/07-menu-contract.md` (§2 plugin-hide rule, §5 orphan-rule correction)
