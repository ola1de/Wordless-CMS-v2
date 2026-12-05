# Azuranook replica — seeded render verification

> Companion to `11-azuranook-replica.md` (the fix record). This file is the
> evidence for the visual verification only. **Local only, no push, no
> production.** Verification date: **5 Dec 2026**. Theme version verified:
> **0.3.1** (`AZURANOOK_THEME_VERSION` in `crates/wordless-themes/src/registry.rs`
> line 749; `Version: 0.3.1` in `themes/azuranook/style.css`).

## Verdict

**14 of 16 checklist items pass. 2 fail** (item 2, duplicate lead photo on
single; item 10, Scholarships / Health & Fitness sidebar sections render
heading-only because the live feed has no such posts). Both fails are
recorded with file/line and cause below; neither was fixed (both are
bigger than a ~20-line fix, or would overturn pinned behaviour).

## Seed

Live Blogger feed fetched 5 Dec 2026:
`https://myazuranook.blogspot.com/feeds/posts/default?alt=json&max-results=150`
(73 posts total; latest 13 Aug 2024, "[Music] Olawande.Ft Scarlex Swiss X
BlaqPelz - Eksu Anthem", Entertainment). Categories in feed: News 17,
Entertainment 11, Metro 9, Sports 8, Videos 8, Politics 7, Fashion 6,
Sponsored 5, Business 4, Crypto 4, Tech 4, Educational 2.
**No Scholarships, Health & Fitness, or Tips labels exist in the live feed.**

Fixture: 29 real posts (newest 20 across categories + all 9 remaining
Entertainment posts so the single has 6 related items) in
`crates/wordless-render/tests/fixtures/azuranook-live-seed.json` (real
titles, dates, labels, slugs, real content HTML; image URLs rewritten to
local `/media/az/imgNN_k.jpg`; featured image via `_thumbnail_id`).
Featured images (34 files) in `docs/v3/azuranook-verify/media/`.

Harness test: `azuranook_live_seed_renders_home_and_single` in
`crates/wordless-render/src/pages.rs` — seeds an in-memory SQLite DB via
`test_support.rs` `SqliteDb`, renders home + single with the shipped
default layout (`AZURANOOK_DEFAULT_LAYOUT_JSON`), asserts 200 + single
contains "Thursday, August 1, 2024" + "Related Updates" + home contains
`az-hero`; writes `home.html`/`single.html` to `AZURANOOK_VERIFY_OUT`.
Single under test: "Adekunle Gold appreciates Olamide for career boost"
(1 Aug 2024, Entertainment, slug
`adekunle-gold-appreciates-olamide-for-career-boost`).

## Method

Local static server `/tmp/az-verify/serve.py` on `http://127.0.0.1:8931/`
(maps `/` → `out/home.html`, slug → `out/single.html`,
`/theme.css` → `themes/azuranook/style.css`, `/assets/*` →
`themes/azuranook/assets/*`, `/media/az/*` → verify media dir).
Screenshots: `~/.cache/ms-playwright/chromium-1148/chrome-linux/chrome`
headless (`/opt/meta-chromium/chrome` does not work here — "Hatch WebGL
domain policy is required"). Plain `--window-size=390` clamps to a 500px
layout viewport, so true 390px uses CDP `Emulation.setDeviceMetricsOverride`
(width 390, mobile true); CDP driver scripts in `/tmp/az-verify/`
(`cdp.mjs`, `cdpmob.mjs`, `cdpmeasure.mjs`, `cdp390.mjs`, `cdpfinal.mjs`).
CDP `captureBeyondViewport` full screenshots do NOT trigger lazy images
below the fold — tall-window (`--window-size=1920,6658`) screenshots used
for fully-loaded images.

## Tests

- `cargo test --workspace --lib`: **1027 passed, 0 failed.**
- `cargo test -p wordless-render --lib`: **67 passed** (66 + 1 live-seed
  test), 0 failed. `cargo test -p wordless-themes --lib`: **83 passed**,
  0 failed.

## Fixes applied during this verification (all minimal, re-checked)

1. **Double hash (item 6):** deleted `#navbar-second ul li a::before
   { content: "#"; }` (`themes/azuranook/style.css`).
2. **Tips blue + red dot (items 6/13):** the first fix retargeted the
   rules to the plain first `<li>`, but CDP showed the red dot's `::after`
   was overridden by the later monitor-base `::after` (10×3 blue) and the
   live blog links Tips (`<li class='myvideos'><a
   href='/search/label/Tips'>Tips</a></li>`, FontAwesome laptop icon
   `\f109` + `a::after` 5px red dot, `/tmp/az-home.html`). So: Tips is
   now a link — `crates/wordless-render/src/widgets.rs` hashtag branch
   renders `<li><a href="/search/label/Tips">Tips</a></li>` (original
   case, no `#`), its test updated (`labels_lead_link_hashtag_and_tag_list`),
   and the red dot is `li:first-child a::after` with the live blog's exact
   values (5px, `#d00000`, `position:absolute; margin: 12px 0 0 4px`).
   Re-verified by CDP: link colour `rgb(33,64,154)`, dot `5×5
   rgb(208,0,0)`, visible in `home-1920-top.png`.
3. **Footer heading (item 14):** `#footer1.widget h2` (`#333` on navy,
   nearly invisible) → `display: none` (live blog hides `#footer1 h2`).
   CDP: `connectWithUsDisplay: "none"`.
4. **Mobile overflow (item 16):** `box-sizing: border-box` on the
   `@media (max-width: 768px)` `#framebar` rule; `#menu-mobile ul`
   `margin: 0 -10px` → `margin: 0`; `box-sizing: border-box` added to the
   `@media (max-width: 480px)` related-item rule (extended to
   `.wl-related ul li`). Mobile scrollW: 426 → 400 → **390** (home and
   single, CDP true-mobile emulation).
5. **Mobile "Label Mobile" heading:** added `#menu-mobile h2` to the
   mobile `display:none` list (live blog hides it too).
6. **First-card grid (item 9):** first `article.post-card` is now a
   2-column grid (`1fr 300px`, terms/title col 1, figure col 2, 300×225,
   no float); mobile resets with `article.post-card:first-of-type
   { display: block; }`. Visually confirmed in `home-1920-s1.png`
   (large blue title left, large thumb right).
7. **Blogname (item 14):** live-seed test sets `blogname` to `"Azura
   Nook"` — `<title>` now "Home — Azura Nook", logo alt "Azura Nook",
   0 occurrences of "Wordless" in either page.
8. **Theme version bump:** 0.3.0 → **0.3.1** (registry const + style.css
   header + registry test), so existing installs refresh the stylesheet
   per doc 11 §3.

## Per-item evidence (one line each)

1. **PASS** — 0 `post-excerpt` occurrences on home; cards are label +
   title + date only.
2. **FAIL** — featured image renders, then the SAME photo appears again
   as the first body image (Blogger body contains the lead image;
   `_thumbnail_id` also assigned), so the body starts with a duplicate
   photo; the large blue drop cap exists but only on the first text
   paragraph below the duplicate. Dedupe would need render-path logic
   in `crates/wordless-render/src/templates.rs` (`post_image` ~line
   995 falls back to first content image; no dedupe anywhere) — bigger
   than a trivial fix, so recorded, not fixed.
3. **PASS** — hero via CDP clip: red "LATEST UPDATES" badge (x=432
   y=905 w=141 h=29), blue "Entertainment" strip, white title over
   image, 5 dots, arrows; "More Updates" blue strip with 5 bullet
   headlines distinct from the 5 slides; images load, never an empty
   black rectangle.
4. **PASS** — no within-widget repeats (top-popular 5 distinct links,
   category sections pure per category); newest post (Eksu Anthem)
   appears in hero + list item 1 + Trending 1 + Most Popular 1 — the
   live blog hides its first stream item
   (`.post-outer:nth-child(1){display:none}`); the replica shows it.
   Not treated as a fail.
5. **PASS** — only fixed-position element is `.back-top` (chevron-up);
   CDP `fixedBlueBar: []`; search box toggles `display:none` →
   `flex` on click; framebar has hamburger/search left, red bold
   "HOME", date, blue-gradient ticker pill with yellow icon, Home /
   Latest / Most Popular links with icons; search input placeholder
   "Search Box".
6. **PASS** — nav1 = ["Latest Update", "Crypto", "Fashion", "Tech"]
   (CDP); nav2 = ["Tips", "#crypto", "#educational", "#fashion",
   "#tech"] — single hashes after fix 1; Tips blue `#21409A` + red
   dot after fix 2.
7. **PASS** — CDP: `#header` y=46 h=90; logo directly above blue nav.
8. **PASS** — exactly one "Latest Update View More" heading (CDP
   count 1, y=1535), below the hero.
9. **PASS** — first card is now a grid: orange label above title,
   large title left + 300×225 thumb right (fix 6, `home-1920-s1.png`);
   all list items have thumbnails; "Category | date (relative)" grey
   meta; no body text.
10. **PARTIAL / FAIL** — Educational (1 post), Sponsored (1), Fashion
    (1), Tech (1), Crypto (2) populated with thumbnails + orange "Go
    to X →" (inline "More →" on Fashion/Tech/Crypto first items);
    Most Popular Updates sidebar present; "Iklan" headings present.
    **Scholarships and Health & Fitness render heading only** — no
    such posts exist in the live feed, and the renderer deliberately
    returns heading-only: `render_category_section` empty branch
    (`crates/wordless-render/src/widgets.rs` ~lines 127–189, comment
    "A category with no posts renders just the heading") and the
    Html-widget fallback (~lines 550–580) for labels with no term at
    all. The live blog shows heading + "Go to Scholarships →" even
    when empty. Changing this would overturn the pinned test
    `category_sections_filter_and_never_leak` (asserts heading-only
    for empty Scholarships and for "Sponsored names no category") —
    recorded, not fixed.
11. **PASS** — "Most Popular Tags" appears exactly once on home
    (sidebar-desk widget, 4 tags `#fashion #crypto #tech #educational`
    in one row); the main-section 7-label widget has no area in
    home.html so it does not render.
12. **PASS** — Trending (top, 5) and bottom "Most Popular Updates"
    (populertab1, 10) numbered with thumbnails + ★★★★★; no "Popular
    this week" (grep 0). The sidebar "Most Popular Updates" (5 items)
    has numbers + stars but NO thumbnails — faithful to the original
    XML (`PopularPosts3 showThumbnails: false` in
    `crates/wordless-blogger/tests/fixtures/azuranook.xml`).
13. **PASS** — inline SVG only (17 home / 25 single `<svg>`; the only
    characters in the emoji range are the ★ rating stars the checklist
    itself requires); Tips icon + red dot now verified (fix 2); search
    icon + "Search Box" + × present in DOM (toggle-verified); ticker
    bell; hero dots/arrows/badge; → in links; stars; person icon +
    verified check next to "Admin"; comment icon in grey pill;
    "SHARE" + 3 icon-only circles; drop cap (52px `#21409A`
    `::first-letter` on `.az-first-para`, `style.css` line 499);
    chevron-up back-to-top; "•" before footer Services links;
    floating "Latest updates — UPDATE ×" card over the single-post
    title (visible on desktop and mobile).
14. **PASS** — footer dark-navy, logo + "Azura Nook | Eyes in the
    Sky", exactly 5 social circles (Facebook, Instagram, Pinterest, X,
    YouTube), Services only About Us / Privacy Policy / Terms and
    Conditions (CDP), "Copyright ©2026 My Azura Nook", breaking-news
    ticker in-flow above copyright, no duplicated social links, 0
    "Wordless" strings (fix 7), "Connect With Us" h2 hidden (fix 3).
15. **PASS** — breadcrumb "Home › Entertainment" left-aligned;
    centred dark-blue title; byline orange "Admin" + check,
    "Thursday, August 1, 2024 | August 01, 2024" centred; share row
    (grey "Comment" pill left, "SHARE" + 3 icon-only circles right:
    Facebook/X/WhatsApp); "See also" + "Next Article →" (older:
    Osimhen) / "Previous Article" (newer: Eksu) + second SHARE row +
    "Related Updates" — both related sections render the SAME 6
    Entertainment items, all with thumbnails (6 items, 6 imgs each);
    comments "There are no comments posted yet. Be the first one!" +
    form in order Comment box → Name → Email (not published) →
    "Submit Comment"; no author box, no duplicate label, no second
    "Share this post" section. (The category appears as breadcrumb +
    top chip + bottom pill — the live blog's own structure, doc 11 §3
    "label → title → … → labels → share" — not a duplicated
    rendering bug.)
16. **PASS** — 1920px density/colours match the live blog (1080px
    max-width, `#f1f1f1` body, 692/320 columns). Zero third-party
    *requests*: CDP network capture showed all hosts
    `127.0.0.1:8931` (home 17–23, single 15–21, mobile 20–23
    requests). One third-party *link* (not a request) inside imported
    post content: the Blogger body wraps the lead image in `<a
    href="https://blogger.googleusercontent.com/...">`. All 29 seed
    posts report `updated = 2024-08-19` in the live feed, so every
    card shows "Last Updated August 19, 2024" — faithful, not a bug.
    Mobile 390px: **scrollW 390, no horizontal overflow** after fixes
    4–5; navbars/top-popular/header-ads `display:none` per the
    original template; breaking-news long links (up to 697px) sit
    inside an `overflow-x:auto` scroller and do not expand the page.

## Geometry (observed 5 Dec 2026, local render)

- Desktop 1920: home scrollH 6658; hero x=420 y=893 w=692 h=380;
  badge x=432 y=905 w=141 h=29; header y=46 h=90; nav1 y=136 h=42;
  nav2 y=178 h=42; framebar h=46; footer y=6388 h=270; only fixed
  element `.back-top`. Single scrollH 5380; breadcrumb y=893; h1
  y=1007; byline y=1077; footer y=5109 h=270.
- Mobile 390 (true emulation): scrollW 390 (was 426 pre-fix),
  scrollH 9874 (home) / 7795–7896 (single); hero w=366; header h=0
  (collapsed), logo fixed y=19; framebar h=88 w=390.

## Screenshots

`docs/v3/azuranook-verify/shots/` — `home-1920-top.png`,
`home-1920-full.png`, `home-1920-s0..s6.png` (950px slices),
`single-1920-*`, `home-390b/c-mob-*`, `single-390b-mob-*`,
`home-1920b-cdp-hero.png`, CDP `*-info.json` files. Note:
`home-1920-top.png` and `single-1920-top.png` are byte-identical
because both pages share the same above-the-fold header + Trending
strip (hero/breadcrumb start below 950px) — not a server bug.

## Open observations (not checklist fails)

- Mobile footer: live blog hides `#footer1 h3` caption and
  `#footer3 h2` on mobile; the replica does not.
- Mobile framebar hides the search button (`.az-search-btn` in the
  mobile `display:none` list); the live blog's mobile framebar is
  hamburger + logo + date, and the search control's mobile visibility
  is ambiguous in the live CSS.
- At 481–768px the related grid's 50% + padding items wrap to one
  column (same `width: 50%` + `padding: 0 9px` pattern as the live
  blog); only 390px and 1920px were checked.
- Top-popular Trending strip sits above the hero (y=893), matching the
  live blog's header-then-main order.
