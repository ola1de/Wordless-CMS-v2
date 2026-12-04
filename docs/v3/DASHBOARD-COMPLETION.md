# Advanced Dashboard — Completion Note (Package B, docs/v3/08)

**Date:** 2026-12-04. **Status:** delivered, with the live half of
acceptance BLOCKED on other builders' half-landed Rust edits (see
§5). No GitHub push, no Cloudflare deploy, no repo or v1/v2 work
deleted, no cron trigger added.

## 1. What was built

A customisable, role-aware dashboard inside the P1 shell — the shell
itself was extended, not rebuilt.

- **Contract first:** `docs/v3/08-dashboard-contract.md` — widget
  definition (id, title, data source, roles, refresh/empty-state
  rule), layout model (1–4 columns desktop, cards on mobile),
  per-user persistence, per-role defaults, the urgency sort, shell
  integration, budgets, and the open items.
- **Widget system:** 11 widgets in a closed registry
  (`admin/src/lib/dashboard.ts`): what-needs-attention, content
  queue, orders (Market), enrolments & exams (Edu), comments awaiting
  moderation, mail queue (conditional — only above zero), site health,
  analytics (configuration state only — Wordless has no traffic
  figures, so none are invented), quick actions, recent posts, recent
  activity. Every widget shows the owner's real numbers from existing
  API endpoints or does not appear; a zero renders a real empty state
  with a next action; a failed source hides its widget and is named
  once in a dashboard alert.
- **Customisation:** per-user add / remove / move-up / move-down,
  1–4 column choice, reset to role default. Layout is saved per user
  (key `wl_dashboard_layout:<userId>`), not per site, and survives a
  site switch. Role defaults: admin everything, editor content,
  teacher Edu (not shop), shop manager Market (not Edu), author /
  contributor / subscriber progressively smaller.
- **Urgency sort:** what-needs-attention merges critical health,
  failed mail, AI approvals, pending comments, queued mail, pending
  orders, grading queue and drafts, sorted critical → warn → info,
  largest count first inside a severity, capped at 5.
- **Shell additions:** global search (Ctrl+K) across posts, pages,
  products, courses and users from one box (`admin/src/lib/globalSearch.ts`,
  fanned out to the existing list endpoints — there is no kernel
  `/api/search` endpoint yet); the site switcher and live-site link
  were verified present in the P1 shell, not rebuilt. Dashboard
  themes per user are unchanged in mechanism (`lib/theme.ts` +
  the dashboard theme card + DashboardThemes screen) and are verified
  to round-trip per user by the acceptance script (live half pending,
  see §5).

## 2. Files created / changed (exact paths)

Created:

- `docs/v3/08-dashboard-contract.md` (312 lines)
- `docs/v3/DASHBOARD-COMPLETION.md` (this file)
- `admin/src/lib/dashboard.ts` (473 lines — registry, role defaults,
  layout persistence, urgency sort, quick actions)
- `admin/src/lib/dashboard.test.ts` (249 lines — 25 tests)
- `admin/src/lib/globalSearch.ts` (109 lines)
- `admin/src/components/DashboardWidgets.tsx` (509 lines — the 11
  widget cards)
- `scripts/acceptance-dashboard.sh` (259 lines)

Changed (shared files — minimal, listed in full):

- `admin/src/pages/Dashboard.tsx` (rewritten, 423 lines — was 268;
  widget grid + customise mode; theme card kept as-is)
- `admin/src/App.tsx` (passes `plugins={v3Plugins}` to the dashboard;
  global-search wiring into the command palette; hooks declared with
  the other hooks so none sits after an early return)
- `admin/src/components/elements.tsx` (CommandPalette only: additive
  optional `extraEntries` + `onQueryChange` props — no existing
  behaviour changed)
- `admin/src/styles.css` (added `.dash-grid`, `.dash-cols-1..4`,
  `.dash-widget`, `.dash-customise-bar`, `.dash-add`,
  `.dash-widget-controls` + the 1024 px / 760 px collapse rules)
- `tests/golden/fixtures/{blog,school,shop,portfolio}.json`
  (`assets.dashboardGzip` only — see §4)
- `tests/golden/budgets.mjs` (comment only — the measured-numbers
  note)
- `tests/golden/snapshots/CHANGES.md` (change-log entry for the
  fixture update)

No Rust file was touched. No worker route, migration, manifest or
config was touched.

## 3. Test commands with real counts

| Command | Result (4 Dec 2026, ~12:16 WAT) |
|---|---|
| `npm run typecheck` (admin) | Clean, no errors |
| `npm test` (admin vitest) | **40 passed, 0 failed** (3 files; 25 new dashboard tests, 15 pre-existing) |
| `npm run test:golden` | **108 passed, 0 failed** (4 golden sites) |
| `bash scripts/build-admin.sh` | Clean build in ~4–6 s |
| `cargo test --workspace --lib` | **FAIL — exit 101, 0 tests ran.** The workspace does not compile: `wordless-render` fails with 2 errors (see §5). Not my code — zero Rust edits in this deliverable. |
| `bash scripts/acceptance-dashboard.sh` | **12 passed, 0 failed on the worker-independent half; live half BLOCKED** at the compile gate (see §5). Script exit code 1, by design. |

## 4. Measured weights (dashboard first load < 500 KB)

Production build (`bash scripts/build-admin.sh`, 4 Dec 2026 ~12:16 WAT),
`admin/dist/admin/`:

| File | Plain | gzip |
|---|---|---|
| `index.html` | 411 B | 284 B |
| `assets/index-<hash>.css` | 55,943 B | 11,705 B |
| `assets/index-<hash>.js` (entry: shell + Login + Dashboard only) | 249,352 B | 74,510 B |
| **Total** | **305,706 B** | **86,499 B** (sum of per-file gzip) |

**PASS — 86,499 B gzip against the 500,000 B budget** (fixture
convention total, html counted plain as P0 did: 86,626 B). For
comparison: P1 measured 163,183 B gzip with a single 530 KB chunk;
the P2 code-split is what shrank the entry — this deliverable adds
the dashboard widgets to that already-split entry. The golden
fixtures' `dashboardGzip` figures were updated to these measured
numbers (all four sites) with a change-log entry; the golden suite
still passes 108/0. Note: the entry chunk is shared with the other
builders' concurrent `api.ts` additions, so the figure moves a little
while they edit (74,253 B gzip at 12:08, 74,510 B at 12:16); the
headroom is ~413 KB, so drift does not threaten the budget.

## 5. Acceptance evidence — and what is BLOCKED

`scripts/acceptance-dashboard.sh` runs the worker-independent checks
first, then gates the live half on `cargo check -p wordless-worker
--lib`. What passed (real, 4 Dec 2026):

- Vitest 40/40, including the 25 dashboard tests (role defaults,
  layout save/load round-trip per user, corrupt-layout fallback,
  plugin gating, conditional mail widget, urgency sort, quick actions).
- Admin build + weight: 86,499 B gzip < 500 KB.
- Built JS contains: "Content queue", "What needs attention",
  "No drafts yet", "Customise dashboard", "Enrolments & exams",
  "Mail queue", "Quick actions", "Reset to role default", and the
  global-search placeholder "Search posts, pages, products, courses,
  users".

What is BLOCKED (other builders' half-landed edits — I did not touch
their work, per the task):

- **The worker does not compile at completion time.** Final
  `cargo test --workspace --lib` (exit 101) fails in
  `wordless-render` only, 2 errors, both E0063:
  - `crates/wordless-render/src/pages.rs:983` — `NavItem` initializer
    missing fields `children` and `mega`
  - `crates/wordless-render/src/pages.rs:1881` — `TemplateLink`
    initializer missing fields `children` and `mega`
  Cause: the menus/layouts builder added `children` and `mega` fields
  to those structs without yet updating the two initializers in
  `pages.rs`. The errors shifted during the session (earlier runs
  showed `wordless_kernel::search` E0432, `resolve_menu_by_location`
  E0061, `CreateMenuItemInput`/`UpdateMenuItemInput` E0063, and
  newsletter/events E0271 in `routes_newplugins.rs` — those have
  since been fixed by their owners mid-session; the files' mtimes
  show live concurrent editing, e.g. `routes.rs` 12:06,
  `pages.rs` 12:12, `WriterStudio.tsx` 12:09). `cargo check -p
  wordless-worker --lib` passed at ~12:03, then failed, then passed,
  then failed again as edits landed — the breakage is moving, not
  mine.
- **Consequence:** `wrangler dev --local` cannot start (its build
  step rebuilds the worker), so the script's live checks never ran:
  fresh-site totals, plugin-gate refusals, the per-user theme
  PUT/GET round-trip, the editor-vs-admin dashboard check, and the
  global-search source endpoints. **Re-run
  `bash scripts/acceptance-dashboard.sh` once the worker compiles
  again** — the script is written to do exactly that, and the live
  checks are all in place.
- **My own code compiles clean:** `tsc --noEmit` clean, vitest
  40/40, admin build clean, golden 108/0. I made zero Rust edits, so
  no Rust failure in this run is attributable to this deliverable.

## 6. Open items

1. **Re-run the acceptance script's live half** once the worker
   compiles (theme round-trip, fresh-site zeros, plugin gates,
   editor check, search sources). The script exits 1 until then.
2. **Teacher / shop-manager roles do not exist server-side**
   (contract §7.2). `Role::from_str`
   (`crates/wordless-kernel/src/capabilities.rs`) accepts only the
   five v2 roles; an unknown `wp_capabilities` key falls back to
   `subscriber`. Their dashboard defaults are implemented and
   unit-tested, but no live teacher/shop-manager login is possible
   until the P3 roles work lands.
3. **Dashboard layout is localStorage-only** (contract §6). The
   worker's `UpdateProfileInput` has no dashboard-layout field, so
   the layout follows the user across sites but not across devices.
   Needs a worker change (`wl_dashboard_layout` usermeta + profile
   field); the dashboard says so in customise mode.
4. **No unified search endpoint** (contract §9.2). Global search
   fans out to five list endpoints; products/courses/users are
   client-filtered from page 1 only, so a match past the first 20 is
   missed. A kernel `/api/search` is the fix.
5. **No drag-and-drop reorder** — move-up / move-down buttons only
   (a drag library was not worth its weight against the 500 KB budget).
6. **Real-browser pass still open** — rearrange → reload → layout
   persists, and the theme switch in the UI, are covered by unit
   tests + the theme API round-trip, not by a driven browser.
7. **Golden fixture figures drift while other builders edit** — the
   entry chunk is shared; re-measure (`bash
   scripts/acceptance-dashboard.sh` does this) and update the four
   fixtures if the entry moves materially. Budget headroom is ~413 KB.
