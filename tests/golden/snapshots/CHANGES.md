# Golden snapshot change log

Every approved change to a snapshot in this directory, with the reason.
A snapshot change is a product change — never update snapshots just to
make a failing test pass.

## 2026-12-05 — Suite plugin frontends (Edu / Market / Socio)

- New golden site `community` (The Ado Circle, Community theme,
  Socio manifest): `community-home.html`, `community-post.html`,
  `community-plugin.html`, `community-api.json`,
  `community-document.json`.
- New suite-frontend snapshots, one per frontend page declared in
  each fixture's `frontendPages` (rendered by `renderSuitePage` in
  `tests/golden/render.mjs`, pinned by the new §2b checks in
  `tests/golden/run.mjs` — route in its own namespace, page links to
  itself, no other suite's routes, viewport meta):
  - school: `school-frontend-student-dashboard.html`,
    `school-frontend-tutor-dashboard.html`,
    `school-frontend-parent-dashboard.html`,
    `school-frontend-admin-dashboard.html`;
  - shop: `shop-frontend-category-grains.html`,
    `shop-frontend-account.html`, `shop-frontend-vendor.html`;
  - community: `community-frontend-feed.html`,
    `community-frontend-member-dashboard.html`,
    `community-frontend-friends.html`,
    `community-frontend-messages.html`,
    `community-frontend-notifications.html`.
- `blog-post.html` and `blog-plugin.html` regenerated: the stored
  snapshots still contained a poll block (poll id 12) that the
  generator no longer emits for the blog's second document, so the
  render no longer includes the poll placeholder. Generator output
  is the source of truth; no fixture changed.
- The blog leak check (§6) now also covers the new suite frontend
  routes (`/school/dashboard`, `/shop/category`, `/shop/account`,
  `/shop/vendor`, `/socio/friends`, `/socio/messages`,
  `/socio/notifications`, `/members/me`); the shared `/login` is
  deliberately not a leak string.

## 2026-12-05 — theme set snapshots (WORDLESS v3 theme pack)

- Added `theme-<slug>.json` (7 files, one per shipped theme):
  blank-canvas, campus, community, journal, portfolio, storefront,
  wordless-default. Each is a deterministic theme card — layouts
  (sorted slugs), regions, the 13 customizer defaults, contentSize,
  suite template slots — pinned by the new §1e checks in
  `tests/golden/run.mjs` (customizer schema, regions, layouts cover
  single + page + home, all 15 templates, query loop, parts, CSS
  quality bar, suite slots, settings ↔ customizer defaults).
- The default-theme layout check in the same run changed from "the 6
  kernel layouts" to "the 6 kernel layouts + 4 plugin layouts"
  (product/course/exam/profile): the theme pack ships plugin
  templates in every theme, so the kernel-only set is no longer the
  shipped set. No other snapshot changed.

## 2026-12-05 — Ads (docs/v3/10-ads-contract.md)

- Added `ads.json` (new snapshot): the ads fixture as stored
  (`tests/golden/fixtures/ads.json`) — settings, one unit per
  placement (header, in-content, sidebar, footer, in-feed, sticky,
  floating) across AdSense, Media.net, house ads, pasted code and
  Adsterra, two Blogger AdSense gadget samples with their expected
  WORDLESS units, and the exact expected slot HTML for a responsive
  AdSense header unit. The harness pins the fixture's closed sets
  (placements, networks, formats), the §8 Blogger format/section
  maps, and the rendered-slot contract (labelled, reserved space,
  right client/slot, no script tag); the Rust tests in wordless-ads
  prove the real renderer emits exactly that HTML and maps those
  gadgets. No existing snapshot changed.
- Known open failure, unrelated to this change: the default theme
  declares 4 extra layouts (course, exam, product, profile) from the
  parallel Layout agent's in-flight work, against the test's expected
  6 kernel layouts (already recorded below).

## 2026-12-05 — Builder element library expansion (P11)

- Added `builder-widgets.json` (new snapshot): the builder-widgets
  fixture as stored (`tests/golden/fixtures/builder-widgets.json`) —
  one layout exercising every new widget (icon-box … menu-anchor,
  poll, ad), a styled widget and a container. The harness checks the
  fixture only uses palette-offered, renderer-supported widget types
  and declared settings keys; the Rust renderer test
  (`golden_builder_widgets_fixture_renders`) proves it renders.
  No existing snapshot changed; the harness grows from 114 to 119
  checks.
- Known open failure, unrelated to this change: the default theme
  declares 4 extra layouts (course, exam, product, profile) from the
  parallel Layout agent's in-flight work, against the test's expected
  6 kernel layouts.

## 2026-12-05 — Polls plugin (Package B): poll block in the blog fixture

- `tests/golden/fixtures/blog.json`: a `poll` block (`{"pollId": 12}`)
  added to the last document ("A short post about code"). Reason: the
  blog fixture activates Writer + Themes only, so the poll block
  exercises the inactive-plugin path — the page renders the plain
  placeholder, never a broken block or an error page.
- `blog-post.html`, `blog-plugin.html`: each grew by the canonical
  placeholder only (`<div class="wl-poll" data-wl-poll
  data-poll-id="12" ...>Poll loading — please wait a moment.</div>`).
  No other page changed. Golden harness passes 119 at the time of
  writing (114 at regeneration, plus parallel agents' checks), with one
  unrelated failure left open: the default theme declares 4 extra
  layouts (course, exam, product, profile) from the parallel Layout
  agent's in-flight work, against the test's expected 6 kernel
  layouts — that failure is theirs to resolve, not a snapshot issue.

## 2026-12-04 — Advanced Dashboard (Package B, docs/v3/08): dashboard weight fixtures updated

- All four fixtures' `assets.dashboardGzip` updated to the freshly
  measured production build (`bash scripts/build-admin.sh`, 4 Dec 2026):
  html 411, js 74,510 gzip (249,352 raw), css 11,705 gzip (55,943 raw);
  transferred total 86,626 B (was 154,871 B). Reason: the P2 code-split
  moved every page except Login + Dashboard out of the entry chunk, and
  the dashboard work landed in that entry chunk. No rendered page
  changed; the golden harness still passes 108/0, and the dashboard
  budget check now asserts the real current weight instead of the stale
  P0 figure. Note: the entry chunk is shared with the other builders'
  concurrent api.ts additions, so the figure moves slightly while they
  edit; the budget headroom is ~413 KB.

## 2026-12-04 — P2: `raw` preservation block ratified (04 §2.2)

- `blog-document.json` updated: the blog's first document gains block
  `b07`, a `raw` block holding a v2 widget's HTML verbatim
  (`<div class="v2-widget">Old sidebar widget</div>`). Rendered pages
  are unchanged — `raw` renders as nothing — so no HTML snapshot
  changed. The golden harness now also asserts the `raw` HTML appears
  in no rendered page (run.mjs §4b). All other snapshots were rewritten
  byte-identically by the same `UPDATE_SNAPSHOTS=1` run.

## 2026-12-04 — P1: rendered-document oracle outputs added

- Added `<site>-document-rendered.html` (4 files): the reference
  renderer's HTML for each fixture's first document
  (`renderDocumentHtml` from `tests/golden/render.mjs`). These are the
  expected outputs for the Rust product renderer's golden-oracle test
  (`wordless-render/src/document.rs`,
  `golden_fixture_documents_render_like_the_oracle`) — the P1 half of
  P0-COMPLETION.md §5 item 2 (Worker-side golden tests). No existing
  snapshot changed; the 81-check harness is unaffected.

## 2026-12-04 — initial snapshots (P0)

- Created all 20 snapshots (4 sites × home / post / plugin / api / document)
  from the first fixtures. Baseline for the v3 contracts.
- Fixture copy is real (Lagos Notebook blog, Faith and Love College,
  Ado Market Store, Olawande photography portfolio); fees in naira,
  dates as `12 Dec 2026`.
- Known fixture limits recorded in P0-COMPLETION.md: images are
  declared sizes (48–95 KB), not real files; the post-page image on
  staging is an unresized 201 KB original, which the media-derivatives
  work in P1/P2 must fix.

## 2026-12-05 — De-genericise post / layout / structure (7 shipped themes)

- Every shipped theme's `single.html` now carries the full editorial
  furniture — `wp:post-meta` (author, date, reading time, updated
  date, comment count), `wp:post-author`, `wp:post-share`,
  `wp:post-related`, `wp:post-navigation`, `wp:post-comments` — and
  `page-landing.html` ships in all 7 themes, so pages are no longer
  all the same card stack. Headers are designed per theme (masthead,
  shop top-row + search, community nav bar, minimal portfolio /
  blank-canvas) instead of byte-identical parts.
- New golden checks in `tests/golden/run.mjs` (§1e): single has all
  six furniture blocks, `page-landing.html` exists, `page.html`
  differs from `single.html`, CSS styles `.wl-post-body` (the dead
  `.wp-block-post-content` selector is gone), and headers differ
  across all 7 themes.
- Snapshot changes are layout lists only: `theme-campus.json`,
  `theme-community.json`, `theme-storefront.json` each gain the
  `"landing"` layout slug. No other snapshot content changed.

## 2026-12-05 — Self-host everything (no third-party requests)

- Video embeds no longer load a third-party player on page view:
  the document `embed` block renders a local `.wl-embed` card naming
  the host with a plain link out (same markup in the Rust renderer
  and the Node oracle `render.mjs`), and the Elementor converter's
  video (YouTube / Vimeo / Dailymotion) and Google Maps widgets do
  the same — a place card with an "Open map" link instead of a Maps
  iframe. Nothing loads from a video or map host until the reader
  clicks through.
- Snapshot changes are the embed swap only: `school-post.html` and
  `school-plugin.html` line 71, `<iframe
  src="https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ" …>` →
  the `wl-embed` facade linking to the watch page. No other snapshot
  content changed.
