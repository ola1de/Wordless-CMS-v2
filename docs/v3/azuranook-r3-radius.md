# Azuranook round 3 — curved edges on all images

> Workstream 3 of 4, round 3. **Local only, no push, no production.**
> Verification date: **6 Dec 2026**. Theme version: **0.3.2 → 0.3.3**
> by this workstream, then **0.3.4** by a parallel round-3 workstream
> that bumped the shared version counter afterwards (this workstream's
> rules were verified intact after that bump — see "Re-check" below;
> the version assertions in the registry test were updated to 0.3.4
> with it).

## What changed

One radius system, defined once as `:root` variables at the top of
`themes/azuranook/style.css` (first file in the served `/theme.css`
concat, so `dark.css`, `search.css` and `stories.css` see the same
variables), and used by **every** image selector. No one-off pixel
radius remains on any `img` in the theme — verified by grep (every
remaining literal `border-radius` in the theme files is non-image UI:
navbars, buttons, form inputs, label chips, the TOC panel).

| Variable | Value | Used for |
|---|---|---|
| `--az-radius-sm` | 8px | Thumbnails: post cards' small thumbs, Trending / PopularPosts strips, category sections, related posts, sidebar popular lists, search thumbs, image widgets, header + footer logos |
| `--az-radius-md` | 12px | Large images: single post featured image, first (featured) home card 300×225 thumb, images inside post bodies (`.wl-post-body`, `.post-body`) |
| `--az-radius-lg` | 16px | Hero (`.az-hero` + slide img) and hero slider (`.az-slider` + thumb img) |
| `--az-radius-round` | 50% | Avatars (`#author-item img`); story tiles already circular via this shape |
| `--az-radius-pill` | 999px | Pills, unchanged |

The radius is set on **both** the image and its clipping wrapper
(`figure`, `.item-thumbnail`, `.az-hero`), so the 1s hover scale on
post-card images and keyboard focus never square a corner off. The
hero badge, category strip and title sit *inside* the rounded figure,
so nothing is clipped by the rounding.

### Files touched

- `themes/azuranook/style.css` — `:root` system, version 0.3.3, all
  image radii converted to variables; new rules for the rendered
  related markup (`.wl-related .item-thumbnail`, which previously had
  **no** radius or sizing rule at all — the old
  `#related-posts .related-post img` selector matches no rendered
  markup) and for bare image widgets (`.widget-image img`, covers the
  footer logo and any sidebar image widget); radius added to
  `.az-hero-slide img`, `.az-slide-thumb img`, `.wl-post-body img`,
  `.post-body img`, `#header-logo img`, `#footer1 img`,
  `.az-cat-posts .az-cat-thumb img`, `.az-popular .item-thumbnail img`.
- `themes/azuranook/assets/search.css` — `.az-search-card-thumb`
  container + its `img` (and the search post-card figure `img`) to
  `var(--az-radius-sm)`. Note: on search pages the search.css rule
  loads after `style.css`, so a search post-card thumb is 8px, not
  the 12px of the home stream — the search layer's own choice, kept.
- `themes/azuranook/assets/dark.css` — the two logo-pill rules
  (`body.Night` and the `html:not(.wl-theme-set)` fallback) 4px →
  `var(--az-radius-sm)`; the white pill behind the logo keeps its
  radius in dark mode.
- `crates/wordless-themes/src/registry.rs` — version 0.3.2 → 0.3.3
  (const, concat comment, test) + radius-system assertions in
  `bundled_azuranook_theme_parses_cleanly_and_replicates_the_template`
  (all four variables present; hero `lg`, single featured `md`,
  author avatar `round`, related container `sm`, image widget `sm`).
  A parallel round-3 workstream later bumped the shared version to
  0.3.4 and updated these version strings with it.
- `themes/azuranook/assets/stories.css` — **untouched**: tiles are
  already circular (50% media + ring, as designed) and the viewer
  card is already 12px with `overflow: hidden`.

Deliberate deviation from the replica: the original Blogger skin
rounds images at 4px. The user asked for visible curved edges, so
thumbnails are now 8px, featured 12px, hero 16px. Recorded here so
the replica doc's "matches the original exactly" claim is read with
this exception.

## Deliberately left square

- **Ad slots** — WORDLESS serves no ads, so no ad image ever renders;
  nothing to round and no rule added.
- **Story viewer media** (`.az-story-viewer-media img`) — clipped by
  its own 12px card (`overflow: hidden`); rounding the img as well
  would change nothing visually.
- **Story tiles** — kept circular/rounded as designed (50%), not
  given the thumbnail radius.
- Non-image UI keeps its own radii (navbars 4px, buttons, inputs,
  label chips, TOC panel 8px, hero badge/cat 3px, focus outline 4px).

## Verification

Seed: the same 29 real posts from the live Blogger feed
(`crates/wordless-render/tests/fixtures/azuranook-live-seed.json`),
re-rendered 6 Dec via `azuranook_live_seed_renders_home_and_single`
with `AZURANOOK_VERIFY_OUT` (absolute path — the test's cwd is the
crate dir, so a relative path writes a stray `crates/wordless-render/docs/…`
copy; one such stray was removed). The served stylesheet is the exact
server bytes — generated theme.json CSS + the style/dark/search/stories
concat — dumped via a temporary test (deleted after) to
`docs/v3/azuranook-verify/out/theme.css` (42 `az-radius` mentions,
`Version: 0.3.3` at dump time; re-dumped at 0.3.4 after the parallel
bump — same 42 mentions, same rules).

Harness: `docs/v3/azuranook-verify/r3-harness/` (`serve.py` on
`127.0.0.1:8932`, `cdp.mjs` CDP driver, Chromium 1148 headless).
Scroll-through triggers lazy images; screenshots use a viewport
resized to the full page height. Every run: 0 broken images, all
requests to `127.0.0.1:8932` only (no third-party requests).

### Computed style (border-radius) per image type

| Image | Desktop 1920 light | Desktop 1920 dark | Mobile 360 / 390 / 430 light | Mobile 390 dark |
|---|---|---|---|---|
| Hero container + slide img | 16px | 16px | 16px (366/336/406×220) | 16px |
| First home card figure + img (300×225) | 12px | 12px | 12px (full-width) | 12px |
| Post-card featured img (210×158) | 12px | 12px | 12px (full-width) | 12px |
| Trending `#PopularPosts1` thumb | 8px | 8px | hidden on mobile (by design) | hidden |
| Story tile media / ring | 50% / 50% | 50% / 50% | 50% / 50% (72px) | 50% / 50% |
| Category `.az-cat-thumb` img (72×72) | 8px | 8px | 8px | 8px |
| Sidebar popular `#PopularPosts2` / `.az-popular` thumb | 8px | 8px | 8px | 8px |
| Multitab `#populer` thumb | 8px | 8px | 8px | 8px |
| Single featured img (692×461) | 12px | 12px | 12px (366×244) | — |
| Body img `.wl-post-body` / `.post-body` | 12px | 12px | 12px | — |
| Related `.wl-related` container + img (×12) | 8px | 8px | 8px (366×366) | — |
| Header logo / footer logo / image widget | 8px | 8px (white pill) | 8px (fixed 24px logo) | 8px (white pill) |
| Search card thumb (fixture + standalone `.az-search-card-thumb` page) | 8px | — | — | — |
| Author avatar `#author-item img` | 50% (variable; no author box renders in the seed pages, rule verified in CSS) | — | — | — |

No horizontal overflow anywhere: `scrollW` equals the viewport at
1920, 430, 390 and 360 in both modes. Hero badge (141×29) and title
stay visible over the rounded hero at every width/mode; no caption
or overlay text is clipped.

### Hover / focus

- Post-card img hovered via CDP mouse move: `:hover` matches,
  `transform: matrix(1.2, …)` (the 1s scale) engages, computed
  radius stays **12px**, `scrollW` stays 1920.
- Related thumb hovered: radius stays **8px**, no transform rule
  applies there.
- No `:hover` / `:focus-visible` rule in the theme resets a radius
  (grep); the focus outline rule is unchanged.

### Stories viewer

Navigating to `/#az-story-1`: viewer `display` goes `none` → `flex`,
overlay dims the page, card (12px, `overflow: hidden`) centres with
progress segments, prev/next/close and "Read the full story"; the
media image fills the card top, clipped by the card's rounded top
corners. Viewer unbroken.

### Re-check after the parallel 0.3.4 bump

A sibling round-3 workstream bumped the theme to 0.3.4 while this
pass was running (and re-ran the live-seed test with a relative
`AZURANOOK_VERIFY_OUT`, which recreated the stray
`crates/wordless-render/docs/…` copy — removed again). All radius
rules were confirmed intact in the current files (28 `var(--az-radius-…`
uses in `style.css`, 2 each in `search.css`/`dark.css`), the served
stylesheet was re-dumped at 0.3.4, and a fresh desktop home CDP run
(`r3-home-1920-recheck`) reproduced the earlier measurements
exactly — hero, first card, card, trending, stories, category,
popular, multitab, logo and hover all identical, scrollW 1920,
0 broken images, local host only.

### Screenshots

`docs/v3/azuranook-verify/shots/r3-*.png` (+ `*-info.json` with the
full computed-style dump per run): `r3-home-1920`,
`r3-home-1920-dark`, `r3-home-390-mob`, `r3-home-360-mob`,
`r3-home-430-mob`, `r3-single-1920`, `r3-single-1920-dark`,
`r3-home-1920-viewer`, `r3-search-1920`, `r3-home-1920-recheck`
(post-0.3.4-bump re-check).

## Tests

- `cargo test --workspace --lib`: **1049 passed, 0 failed** (5 Dec
  baseline was 1027; the +22 are other workstreams' tests added
  since — this workstream added assertions to the existing themes
  test, no new test).
- `cargo test -p wordless-render --test stories`: **7 passed**.
- `cargo test -p wordless-themes --lib`: **84 passed**.

## Open observations (not fails)

- The single page still shows the known item-2 duplicate (featured
  image, then the same photo as the first body image) — unchanged
  by this workstream; both copies now have the 12px radius.
- `docs/v3/azuranook-verify/out/search.html` is the stale 5 Dec
  fixture (no test writes it); it has no `.az-search-card-thumb`
  element, so that rule was verified on a minimal page carrying the
  exact `search_page.rs:248` markup (8px, loaded).
- `theme.json` `settings.custom.radius` is still `"4px"` — the new
  system is five variables, not one value, and the generated CSS
  does not use `custom.radius` for images; left untouched.
