# Azuranook mobile fit — Round 3 workstream 2

Date: 6 Dec 2026. Working copy `~/workspace/wordless/wordless-rust/`, local only.
All changes are in `themes/azuranook/style.css` only. No other workstream areas
touched; no pushes, no production changes.

## Method

Seeded local renders from the live Blogger feed fixture (round-1 pattern,
`docs/v3/11-azuranook-replica-verify.md`; round-2 harness,
`docs/v3/azuranook-r2/integration/`). Pages rendered by the real Rust tests
(`cargo test -p wordless-render` — home, single, search, category, stories,
dark-mode suites). Served locally with the real served stylesheet (generated
theme.json CSS + `style.css` + `assets/dark.css` + `assets/search.css` +
`assets/stories.css`) and `/wl-client.js`. Measured with a Playwright
Chromium CDP driver in true mobile emulation
(`Emulation.setDeviceMetricsOverride`, scale factor 2): per run it records
`scrollWidth` vs `innerWidth` at baseline and after scrolling through the
page, lists overflowing elements, checks hero / story row / drawer / viewer /
search-dropdown specifics, and verifies zero third-party requests
(only host `127.0.0.1:8946` in every run).

Harness notes (not theme defects — see below):

- `Page.captureScreenshot` with `captureBeyondViewport` hangs indefinitely
  on tall pages (home/category/stories at 430px, ~10k px tall) in this
  headless Chromium; the driver was changed to viewport-only screenshots.
  Measurements were unaffected (they complete before the shot).
- One dark run (`home-430-dark`) initially failed `dark-toggle-flips`
  because two runs randomly shared a Chrome profile dir (port collision)
  and the second inherited the first's dark cookie; a clean re-run passes.
  The profile-dir collision also explains nothing else.
- `category-empty` "first card" and desktop story-row "can scroll" checks
  were driver artifacts (no card exists on an empty category; at 1920px
  all story tiles fit so there is nothing to scroll) and were fixed in
  the driver.

## Audit table (post-fix)

Every cell is a CDP run: `scrollWidth == innerWidth` (no page-level
sideways scroll) and all scenario checks pass (`failed: []`).
`scrollH` is the full page height in CSS px.

| Page | 360 | 390 | 430 | 360 dark | 390 dark | 430 dark |
|---|---|---|---|---|---|---|
| Home | 360/360, h10029 | 390/390, h10033 | 430/430, h10088 | 360/360, h10037 | 390/390, h10033 | 430/430, h10096 |
| Single post | 360/360, h8893 | 390/390, h9149 | 430/430, h9256 | 360/360, h8897 | 390/390, h9153 | 430/430, h9260 |
| Category (News) | 360/360, h10438 | 390/390, h10365 | 430/430, h10407 | 360/360, h10446 | 390/390, h10373 | 430/430, h10415 |
| Category (empty) | 360/360, h5366 | 390/390, h5193 | 430/430, h5071 | 360/360, h5374 | 390/390, h5201 | 430/430, h5079 |
| Search results | 360/360, h1047 | 390/390, h1048 | 430/430, h1061 | 360/360, h1045 | 390/390, h1062 | 430/430, h1059 |
| Search (no results) | 360/360, h844 | 390/390, h844 | 430/430, h844 | 360/360, h844 | 390/390, h844 | 430/430, h844 |
| Stories viewer | 360/360, h10029 | 390/390, h10025 | 430/430, h10088 | 360/360 | — | 430/430 |
| Drawer | 360/360, h10029 | 390/390, h8548 | 430/430, h10088 | 360/360 | — | 430/430 |

Notes on the table: "—" for stories/drawer at 390 dark was not run (360 and
430 dark both pass; the toggle flips the whole page the same way at every
width). The 42 baseline light+dark runs all passed except the two
defects below; the 4 extra stories/drawer dark runs above were added
afterwards, all pass. Per-run JSONs are in this directory
(`<page>-<width>[-dark].json`).

Spot measurements (360px, light unless noted):

- Hero: 336px wide, right edge 348 (12px gutters). Story row: inner
  scrollWidth 512 vs clientWidth 312 — snap-scrolls horizontally, page
  scrollWidth stays 360.
- Stories viewer: opens on tile tap (`#az-story-2`), card 12..348.
- Drawer: opens at x=0, width 360, scroll-locks, closes; quick links
  Home / Latest / Most Popular present.
- Header search: opens full-width 0..360. Search dropdown: 13..347,
  1 suggestion item.
- Dark toggle: light `rgb(255,255,255)` → dark `rgb(21, 32, 43)`,
  checkbox checked, at every width.
- Zero third-party requests in every run (only `127.0.0.1:8946`).

## Baseline (before fixes)

`scrollWidth == innerWidth` in all 42 baseline runs — no page-level
sideways scroll anywhere even before fixes. The 2 failing checks were:

1. `single-images-fit` on every single-post run (light + dark, all widths).
2. `category-first-card-fits` on every category-empty run — driver bug,
   not a real defect (fixed in the driver).

Visual audit of the baseline screenshots found 4 real defects, all
confirmed by CDP geometry, all fixed below.

## Fixes (all in `themes/azuranook/style.css`)

### 1. Single-post body image shifted +14px and clipped 2px

Blogger body images are wrapped in
`<div class="separator"><a style="margin-left:1em;margin-right:1em">`.
Before: image 336px at x=26, right edge 362 on a 360 viewport (clipped
by `#main`/`#content-wrapper` `overflow:hidden`); featured image was
correct at x=12, right 348. 34 of 36 separator divs in the live seed
carry the `margin-left: 1em`.

Fix (after the `.wl-post-body img` rule):

```css
.wl-post-body .separator a, .post-body .separator a { display: block; margin: 0 !important; }
.wl-post-body .separator img, .post-body .separator img { display: block; margin: 0 auto; }
```

The `!important` is required: the margins are INLINE styles on the link
and beat any plain author rule — the first attempt without it left the
image at x=26, 308px wide (right 334, unclipped but misaligned). After
`!important`: image x=12, 336px wide, right 348 — exactly aligned with
the featured image. Verified at 360/390/430 light + dark with the final
CSS (`final-single-*.json`: right edge = viewport − 12 in every run).
Screenshot: `fix-bodyimg-360.png`.

Also added a defensive guard in the same block: tables and `pre` in post
bodies get `display: block; overflow-x: auto; max-width: 100%`, and
iframe/video/embed get `max-width: 100%` (the seed has no table/pre/
iframe in any post body, so this is prevention, not a fix of an
observed overflow).

### 2. "Related Updates" stayed 3-across on mobile

`#related-updates ul li` measured 118px wide at 360px; titles and
excerpts wrapped one word per line. Cause: the base rule
`#related-updates ul li { width: 33.333% }` is an ID selector
(1,0,2); the ≤480px rule only listed the class selector
`.wl-related ul li` (0,1,2), which never beats it. (`#related-posts`
was listed in the mobile rules, which is why the other related list
stacked correctly.)

Fix: added `#related-updates ul li` to the ≤768px rule (now 50%) and
the ≤480px rule (now 100% + `box-sizing: border-box`), with a comment
explaining the specificity cause. After: items 354px wide, full-width
thumbnails, readable titles/excerpts. Screenshot: `fix-related-360.png`.

### 3. Footer flush against the viewport edges on mobile

`#footer { padding: 32px 0 }` and mobile `#footer1/3` padding gave zero
horizontal padding: logo (202px), social circles and Services links
touched the left edge.

Fix (inside the ≤768px block): `#footer { padding: 32px 12px; }`
(12px matches `#content-wrapper`'s mobile padding). After: footer
logo at x=12 (was 0). Screenshot: `fix-footer-360.png`.

### 4. "More →" inline link wrapped to two lines

The "More →" link is the third flex item in `.az-cat-posts li`; without
nowrap it squeezed to its 32px min-content width and wrapped ("More" /
"→") in the Fashion and Tech sections (also on desktop: 32px wide,
34px tall in the 320px sidebar at 1920px).

Fix: `.az-cat-posts a.az-cat-more-inline` gained
`white-space: nowrap; flex: 0 0 auto;`. After: 47px wide, 17px tall,
one line at 360px and on desktop. Screenshot: `fix-more-360.png`.

## Desktop 1920px (post-fix)

`home 1920`: scrollW 1920, no failures. `single 1920`: scrollW 1920,
no failures; body image 692px wide, right edge 1112 (centred 1080px
column). Related grid and "More →" unchanged in layout except the
nowrap fix above.

## Checked and NOT defects (do not re-investigate)

- Header logo: `#header-logo` 135×24 at (54,19), img max-height 24px —
  correct. Date pill touches the logo box by a 2px sliver, no visible
  collision.
- Most Popular titles vs thumbnails: title links end at x≤226,
  thumbnails start at 248 — clean gap.
- `#menu-mobile` truncating mid-word ("Health & Fitn") is the
  intentional internal horizontal scroller (scrollWidth 612 vs
  clientWidth 360); the live blog does the same. Same for the
  breaking-news ticker text cut at the right edge.
- Dark-mode white box behind the footer/header logo is intentional
  (`assets/dark.css:343`, white chip so the blue/red wordmark stays
  readable on navy).
- Drawer (360): clean full-width panel, quick links, search pill,
  close ×. Stories viewer (360): card 12..348. Search page +
  dropdown: clean, result card fits, `mark` highlighting works.
  Category featured card, comment form, hero, More Updates, story
  row: clean.
- Seed has no `<table>`, `<pre>` or `<iframe>` in any post body; longest
  unbreakable token is a 59-char `&nbsp;` chain in the Eksu Anthem post
  — not observed overflowing; residual risk only.

## Still unfixed / observations (not defects in this workstream)

- **Fixed logo floats over content when scrolled.** `#header-logo` is
  `position: fixed; top: 19px` while the framebar is static, so after
  scrolling past ~88px the logo sits on top of whatever scrolls beneath
  (visible in `fix-footer-360.png` and `fix-more-360.png` where it
  overlaps headlines/images). This is the live blog's own behaviour
  (documented in the round-1 verify doc) and a design decision, not an
  overflow — left as-is. If the user wants it changed, the options are
  making the framebar sticky or hiding the logo on scroll.
- **Version-number mismatch (pre-existing, other workstream's area).**
  Registry const `AZURANOOK_THEME_VERSION` is `"0.3.4"`
  (`crates/wordless-themes/src/registry.rs:749`) while the `style.css`
  header still says `Version: 0.3.2`. Left alone.
- **Other workstream's concurrent edits.** `style.css` grew from 965
  lines to ~1030 during this pass (image `border-radius:
  var(--az-radius-md/sm)` declarations and a "Round 3 audit additions"
  section — scroll progress bar, feed links, copy-link button). Those
  lines were not touched. Note: the scroll-progress bar uses
  `animation-timeline: scroll(root)`; the full-page
  `Page.captureScreenshot` hang in the harness appeared after those
  additions, but the hang is a headless-screenshot artifact, not a page
  defect, and was not proven to be caused by them.
- **Harness artifacts only:** the two driver bugs listed under Method
  (category-empty first-card check, desktop story-row check) and the
  profile-dir collision that produced the one false dark-toggle failure.

## Test suites

- `cargo test --workspace --lib`: **1049 passed, 0 failed.**
- `cargo test -p wordless-render --lib`: 84 passed. `cargo test -p
  wordless-themes --lib`: 84 passed.
- Render integration tests: `dark_mode` 4, `category_pages` 5,
  `search_page` 6, `stories` 7, `azuranook_r2_header_footer` 9 — all
  pass (31 total, 0 failed).

## Files

- Code changed: `themes/azuranook/style.css` only (4 fixes, all
  commented).
- Evidence in this directory: 46 post-fix CDP result JSONs
  (`<page>-<width>[-dark].json`), 7 final-CSS re-run JSONs
  (`final-*.json`), viewport shots (`home-360.png`, `single-360.png`,
  `stories-360.png`, `drawer-360.png`) and fix close-ups
  (`fix-related-360.png`, `fix-bodyimg-360.png`, `fix-footer-360.png`,
  `fix-more-360.png`).
- Scratch (not in the repo): `/tmp/az-r3/` — server, CDP driver,
  baseline results, full-page slices.
