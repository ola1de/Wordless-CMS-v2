# New-Plugins Builder #2 — Completion Note (WORDLESS v3, Package B)

**Date:** 4 Dec 2026. **Builder:** new-plugins #2 (Membership & Paywall,
privacy-first Analytics, Notifications centre, scheduled publishing).
**Status:** built, tested, acceptance green (76/76). **One blocking issue
is NOT mine to fix:** the main worker WASM is over the Cloudflare
free-tier 3 MiB limit (see §5) — deployment to Cloudflare is blocked
until a size remedy lands. Everything here runs locally under
`wrangler dev --local` (no limit there).

## 1. What was built

### 1.1 Membership & Paywall (first-class plugin, migration 0024)
- Plans (`wl_membership_plans`: name/slug, price in kobo, NGN,
  monthly/yearly/one-off, duration) and subscriptions
  (`wl_membership_subscriptions`: pending → active → cancelled/expired,
  provider, reference). Free plans (₦0) activate immediately, no
  checkout. Paid plans create a pending subscription first
  (reference `memb-<uuid>`), then a provider checkout; activation
  happens ONLY from a verified webhook (Paystack/Flutterwave/Stripe
  HMAC via `wordless-commerce`, plus the `mock` provider for tests).
  Webhook re-delivery does not extend the period twice (idempotent
  activation). A bad webhook signature is a 401.
- Gating is postmeta (`_wl_membership` on `wp_posts`), a post setting
  in Writer Studio — not a different editor. Values: `"members"` (any
  active subscription) or one plan slug. An unknown/inactive plan slug
  in a gate is a 400, never a silent lock behind a phantom plan.
  Non-members see an excerpt teaser + paywall (plan name + naira
  price + link to `/membership/plans`); the full content never leaves
  the server, on the API or on the public page. Editors (`edit_posts`)
  always see the full post (preview). Inactive plugin = no gate at
  all (open), zero code/queries.
- Public plans page at `/membership/plans` (server-rendered, token
  colours, no external JS); member dashboard in the admin
  (Plans CRUD, members list with active-member count, cancel).
- Mail via the kernel: `membership.welcome`,
  `membership.payment-received`, `membership.subscription-ended`
  (manifest declares all three + `mail.send`).

### 1.2 Analytics (first-class plugin, migration 0025)
- Server-side only: the worker records a view when it renders a
  public 200 HTML GET — anonymous traffic only, never API/admin/
  logged-in. No cookie, no IP, no user-agent, no fingerprint; the
  referrer is stored as host only (same-host/internal dropped, junk
  hosts rejected). One table, `wl_analytics_views`
  (site_id, path, post_id, referrer_host, day). Per-site on
  multisite. The public site makes NO external request for analytics
  (acceptance asserts no analytics-vendor string in the HTML and no
  `Set-Cookie` for anonymous readers).
- Dashboard summary: totals, views today, zero-filled daily series
  (`daily`, 1–90 days), top paths/posts/products/referrers. The page
  says plainly that a page served from the 60 s public cache is not
  counted — these are rendered pages, not cache hits.

### 1.3 Notifications centre (kernel, not a plugin, migration 0026)
- One in-dashboard inbox (`wl_kernel_notifications`: site_id, user_id
  0 = broadcast, kind, title, body, link, object_type, object_id,
  read_at, digest_sent_at). Five kinds, refused at write time if
  unknown: `comment_moderation`, `new_order`, `new_subscription`,
  `failed_mail`, `plugin_update`.
- Events wired: comment awaiting moderation (API + public form),
  new order paid (the single `send_order_confirmation` funnel),
  new subscription (membership webhook), plugin activation
  (`plugin_update` on the activate endpoint — a true version-change
  update uses the same endpoint), failed mail (the 5-minute
  scheduled sweep calls `notify_failed_mail_all`; an additive
  `notified` flag on `wl_mail_queue` means once per failed row, not
  once per tick). New-enrolment notification: the kind exists, but
  Edu is P3 — there is no Edu call site yet; it fires when Edu lands.
- Email digest via the Mail kernel (`core.notification-digest`,
  kernel-owned, never listed in a manifest): on-demand from the
  inbox page, plus an on-demand twin for the failed-mail sweep
  (`POST /api/notifications/sweep-failed-mail`, same pattern as
  Mail's `POST /api/mail/retry-due`). Digest marks items
  `digest_sent_at` only once the mail is queued.

### 1.4 Scheduled publishing (kernel, no new cron trigger)
- **No stored `future` post status — deliberate (P4's decision,
  kept).** Scheduling rides on `draft` + `_wl_publish_at` postmeta,
  flipped by the existing 5-minute `publish_due_posts` sweep plus
  lazy `maybe_publish_due` on read. The gap closed here is
  visibility: `GET /api/posts/calendar` derives status
  `"scheduled"` for a draft with a future `publishAt` (stored status
  stays `draft`). Editorial calendar in the Posts list view
  (`#/posts`, List/Calendar toggle): month grid (Monday-first) of
  scheduled/draft/published posts, with publish times and a
  members-gate marker. Acceptance proves the lazy path live (a post
  scheduled ~2 minutes ahead publishes on re-read with no manual
  action); the sweep path is unit-tested in `wordless-cms`.

## 2. Files created

- `migrations/0024_membership.sql`, `migrations/0025_analytics.sql`,
  `migrations/0026_notifications.sql`
- `crates/wordless-membership/` (`Cargo.toml`, `src/lib.rs`,
  `plans.rs`, `subscriptions.rs`, `gating.rs`, `test_support.rs`)
- `crates/wordless-analytics/` (`Cargo.toml`, `src/lib.rs`,
  `record.rs`, `summary.rs`, `test_support.rs`)
- `crates/wordless-notifications/` (`Cargo.toml`, `src/lib.rs`,
  `inbox.rs`, `digest.rs`, `test_support.rs`)
- `plugins/membership/wordless.json`,
  `plugins/membership/templates/membership.html`
- `plugins/analytics/wordless.json`
- `crates/wordless-worker/src/routes_np.rs` (all Membership /
  Analytics / Notifications / calendar routes + shared helpers)
- `admin/src/pages/Membership.tsx`, `admin/src/pages/Analytics.tsx`,
  `admin/src/pages/Notifications.tsx`
- `scripts/acceptance-newplugins2.sh`
- `docs/v3/NEWPLUGINS2-COMPLETION.md` (this file)

## 3. Files changed (shared — minimal by design)

- `Cargo.toml` (workspace members: the three new crates).
- `crates/wordless-worker/Cargo.toml` (three path deps).
- `crates/wordless-worker/src/lib.rs`: `pub mod routes_np;`
  analytics hook after routing; failed-mail notify in the existing
  scheduled handler (same trigger, no new cron).
- `crates/wordless-worker/src/routes.rs`: `register_np_routes` call
  (moved to the TOP of `build_router` — the router returns the first
  match, so literal `/api/posts/calendar` must win over parametric
  `/api/posts/:id`); post create/update attach + apply
  `membershipGate`; single-post GET paywall + gate attach;
  `render_post_page` paywall; comment-moderation notify on both
  comment paths; `CommentStatus` import.
- `crates/wordless-worker/src/routes_p2.rs`: `plugin_update`
  notification on activation.
- `crates/wordless-worker/src/routes_p3.rs`: `new_order`
  notification in `send_order_confirmation` (single funnel).
- `crates/wordless-mail/src/templates.rs`: +4 templates (Membership
  ×3, `core.notification-digest`); count 23 → 27.
- `tests/golden/fixtures/mail-templates.json`: +4 entries (27).
- `tests/golden/validate.mjs`, `tests/golden/run.mjs`: counts 23 → 27,
  plugin list 5 → 7, §9c membership mail check.
- `crates/wordless-extensions/src/manifest.rs`: `mail.send`
  capability (contract §5.1 promised it, the validator never had
  it), `mailTemplates` manifest field + validation,
  `PLUGIN_TEMPLATES` + `"membership"`.
- `crates/wordless-extensions/src/first_party.rs`: membership +
  analytics manifests (10 first-party slugs total; builder #1's
  newsletter/forms/events merged alongside).
- `crates/wordless-worker/src/routes_p2.rs` (`FIRST_PARTY_ORDER`
  5 → 7).
- `docs/v3/02-plugin-manifest.md` §3.2: Membership / Analytics /
  Notifications-centre table maps. (§11.2/§11.3 already listed the
  27 templates incl. the 4 new ones — the Mail agent updated those.)
- `docs/v3/03-theme-contract.md` §3.2: Membership template row.
- `crates/wordless-analytics/src/summary.rs`: `Summary.days` echoed
  (the admin labels the period from it).
- `crates/wordless-membership/src/subscriptions.rs`:
  `SubscriptionWithUser.user_name/user_email` renamed to
  `member_name/member_email` so the API shape matches the admin
  members list (`memberName`/`memberEmail`).
- `admin/src/App.tsx`: lazy imports + NAV (Membership, Analytics
  under Plugins; Notifications under Settings, kernel — no suite
  gate) + `Suite`/`SUITE_PLUGIN` (+membership, +analytics) + route
  cases with `InactivePluginNotice` guards.
- `admin/src/lib/types.ts`: Membership/Analytics/Notifications/
  calendar types; `Post.membershipGate`.
- `admin/src/lib/api.ts`: membership/analytics/notifications/
  calendar client methods.
- `admin/src/pages/WriterStudio.tsx`: membership gate picker in the
  settings panel (hidden while Membership is inactive); gate rides
  on the normal save; `membershipGate` loaded from the post.
- `admin/src/pages/Posts.tsx`: editorial calendar (List/Calendar
  toggle, month grid from `GET /api/posts/calendar`).
- `crates/wordless-cms/src/comments.rs` (BUG FIX, see §6): `count_links`
  no longer panics on multi-byte UTF-8 text + regression test.

## 4. Tests — real counts (4 Dec 2026)

- `cargo test --workspace --lib`: **842 passed, 0 failed** (whole
  workspace, incl. wordless-school-worker which has 0 lib tests).
  My crates: membership 16, analytics 5, notifications 7,
  worker `routes_np` 4, mail 28, extensions 56, cms 61
  (incl. the new `count_links` regression test).
- `npm test` (admin): **61 passed, 0 failed** (5 files).
- `npm run test:golden`: **114 passed, 0 failed** (4 golden sites).
- `npx tsc --noEmit` (admin): no errors in any file I touched.
  45 pre-existing strict-null errors remain in
  `src/lib/menuTree.ts` + its test (another agent's in-flight
  menus work — not mine, not touched).
- `bash scripts/build-admin.sh`: builds clean; entry chunk
  254.17 kB (75.75 kB gzip). New lazy chunks: Membership 5,247 B,
  Analytics 3,898 B, Notifications 3,213 B.
- Acceptance: `bash scripts/acceptance-newplugins2.sh` →
  **76 passed, 0 failed** (final run 4 Dec 2026 ~14:15 WAT).
  Covers: plan create + public/admin plans list; gated post paywall
  (API + public page, body never leaks) before subscribing; mock
  subscribe + bad-signature webhook refused (401) + signed webhook
  activates (idempotent re-delivery); member reads the full post;
  plans page; analytics summary counts the visits + no vendor
  strings + no anonymous cookie; anonymous (pending) comment lands
  in the inbox; failed-mail sweep notifies once; digest queues via
  Mail (`core.notification-digest` in the mail log); mark-read
  arithmetic; scheduled post appears as `scheduled` on the calendar
  then publishes with no manual action; admin SPA ships all three
  pages. Log: `~/workspace/acceptance-newplugins2-run.log`.

## 5. Measured weights — and the blocking size issue

- Public page / public JS / dashboard budgets: the golden harness
  reports the dashboard first load at 305,706 B uncompressed
  (gzip figure is the budget figure, under 500 KB). Admin entry
  chunk 254.17 kB (75.75 kB gzip). No new public JS was added
  (analytics is server-side; the plans page has one small inline
  fetch script).
- **Main worker WASM is OVER the Cloudflare free-tier 3 MiB limit:
  3,908,850 B optimised (124.3%, over by 763,122 B), measured
  4 Dec 2026 ~14:20 WAT (unoptimised 4,496,692 B).** Before Mail
  it was 2,935,726 B (93.3%). The growth is cumulative across ALL
  Package B work landing in parallel (Mail, Newsletter/Forms/
  Events, Toggles, Layouts, Menus, PWA, and this package) — my
  three crates are small pure-logic crates and removing them would
  not bring the worker under the limit. Consequence:
  `scripts/build-worker.sh` exits 1 at its wasm-opt gate, so
  `wrangler dev` will not start without `WORDLESS_NO_WASM_OPT=1`
  (the acceptance script sets it, and says why). Deployment to
  Cloudflare free tier is blocked until a size remedy lands (the
  2026-11-20 remedy split P7/P8/P9 into separate workers; the same
  decision is needed here). This is a parent-level decision, not
  something builder #2 can fix by deleting the feature. No feature
  here needs a paid Cloudflare feature or a new cron trigger.

## 6. Bugs found and fixed while testing (all in the report, not hidden)

1. **Plan create required an explicit slug** (`plan_input` used
   `body_str("slug")`): the admin form and API clients send name
   only → 400. Fixed: slug defaults to `slugify(name)` on create.
   Update is now partial-merge (a toggle sending only
   `{"active": false}` no longer wipes the name, and renaming a
   plan no longer silently changes its slug — gates reference it).
   Unit-tested in `routes_np` (4 tests).
2. **Route shadowing:** `GET /api/posts/calendar` 404'd because
   `/api/posts/:id` (registered first) matched `id = "calendar"`.
   Fixed by registering `routes_np` first in `build_router`.
3. **Analytics field mismatch:** the Rust summary returns `daily`,
   the admin expected `series`; the endpoint also lacked `days`.
   Fixed the admin type/page and added `days` to the Rust struct.
4. **Members-list field mismatch:** the API returned
   `userName`/`userEmail`, the admin expected
   `memberName`/`memberEmail` (blank member column + the acceptance
   reset filter never matched). Renamed the Rust fields to
   `member_name`/`member_email`.
5. **Notifications count field:** the inbox endpoint returned
   `unreadCount`, the client expected `unread` (badge would have
   shown nothing). Renamed the endpoint field to `unread`.
6. **`count_links` panicked on non-ASCII comments** (pre-existing
   bug in `wordless-cms`, NOT my code): byte-index slicing
   (`&rest[..8]`) panics when the window cuts an em dash, accented
   letter or emoji. Found live: an anonymous comment containing
   "—" panicked at `comments.rs:230`, workerd cancelled the
   request, miniflare reported 500 — which first looked like a
   bug in my notification hook. Fixed the plain-URL loop to compare
   bytes and advance by whole characters + regression test
   (`count_links_never_panics_on_multibyte_text`). Any comment with
   non-ASCII text would have crashed the worker before this fix.

## 7. Open items (not done, not hidden)

- **Worker size remedy** (§5): the deploy blocker. Needs a
  parent decision (split workers / trim / paid plan) — out of
  scope for builder #2.
- `scripts/gen-first-party-manifests.mjs` does not read
  `routes_np.rs` — the Membership/Analytics manifests are
  hand-written to the same shape; the generator should learn the
  new module or the manifests will drift.
- Live provider send still needs a real key on staging (Paystack /
  Flutterwave / Stripe); only the mock provider is proved here.
- New-enrolment notification has no Edu call site yet (Edu is P3).
- Plugin-update notification fires on activation; a true
  version-change update uses the same endpoint, so it is covered
  by the same hook.
- Per-plugin mail cap UI: the kernel caps (500/day/site,
  100/day/plugin) are enforced server-side; no dashboard surface
  shows per-plugin usage yet.
- Acceptance runs share one local D1 with the other parallel
  agents' runs: seeds get overwritten (admin password) and writes
  collide (`SQLITE_BUSY` — one run failed outright on it, another
  run's webhook + comment 500'd on it, then passed on re-run).
  The script now re-seeds right before login, retries D1 writes,
  resets the reader's membership and the unread baseline per run.
  A per-agent local D1 (or serialised runs) would remove the
  flakiness properly.
- `tsc --noEmit` still reports 45 errors in `src/lib/menuTree.ts`
  + test (menus agent's in-flight work). `cargo test --workspace`
  is fully green; the earlier `wordless-school-worker` NavItem
  compile errors and the `wordless-render` PWA-script test failure
  were both fixed by their owners during this session.
- The scheduled sweep path (`publish_due_posts` on the 5-minute
  cron) is unit-tested, not proved live: `wrangler dev --local`
  fires no scheduled event. The lazy publish-on-read path IS
  proved live by the acceptance script.

## 8. Decisions recorded

- No stored `future` post status (P4's decision kept); the
  calendar derives `"scheduled"`.
- Analytics counts rendered pages, not cache hits (60 s public
  cache returns before routing); the dashboard says so.
- Subscriptions expire on read (`ends_at > now`); no expiry sweep,
  no new cron trigger.
- Webhook signature failure is a 401 (authentication failure), not
  a 400.
- A capability implies `require_auth` in the router, so anonymous
  readers get 401 (not 403) on admin-only routes.
- Notifications are kernel, not a plugin; the inbox page has no
  suite gate.
