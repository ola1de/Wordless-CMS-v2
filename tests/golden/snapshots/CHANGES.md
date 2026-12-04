# Golden snapshot change log

Every approved change to a snapshot in this directory, with the reason.
A snapshot change is a product change — never update snapshots just to
make a failing test pass.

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
