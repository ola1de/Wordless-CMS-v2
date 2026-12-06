# Search redesign — Azuranook round 2, workstream 3

> Local only, no push, no production. 6 Dec 2026. Search was "so
> 2005": a bare form, a plain list, no suggestions, no design.
> This workstream rebuilds it — and verifies the existing
> index-backed search really returns matches instead of assuming
> so.

## What was built

### 1. Top-bar search box — `themes/azuranook/parts/search-box.html` (new)

Drop-in replacement for the literal `<form class="az-search">` in
`parts/header.html` (the integration pass swaps it in; this file
is the partial, not the header edit). Keeps the classes the
existing checkbox toggle relies on (`az-search` on the form,
`az-search-close` label for `#az-search-toggle`), so open/close
keeps working with no JS.

- Proper SVG magnifier, `role="search"`, labelled input, `×`
  clear button (`type="reset"` — clears with no JavaScript, shown
  only once there is text, via `:has(input:not(:placeholder-shown))`).
- `id="wl-search-q"` + `<datalist id="wl-suggest">` — the exact
  ids the site-wide `/wl-client.js` already wires to live token
  suggestions from `/api/search/suggest`. Live suggestions in the
  top bar work **today**, with no new script.
- No `/` hint in the static markup: the hint is inserted by
  `search.js` only once the shortcut is actually wired (a hint for
  a shortcut that does nothing would be dishonest).

### 2. Results page — `themes/azuranook/templates/search.html` (redesigned)

- Literal designed form (same box, ids `wl-search-q-main` /
  `wl-suggest-main` — the header box owns `wl-search-q` on this
  page, and duplicate ids would break `getElementById`).
- Heading from `ctx.title` through `wp:query-title` with **no**
  `type`: `render_search_page` now sets it to `"N results for
  “q”"`, which is the one dynamic value the block path can carry
  (see § "Honest gaps").
- Cards from the blocks: `wp:post-featured-image` (falls back to
  the first body image), `wp:post-terms` (category chip),
  `wp:post-title` (linked), `wp:post-date {"relative":true}`,
  `wp:post-excerpt`; `wp:query-pagination` (prev/next).
- Empty state: the query block's own `<p>No posts found.</p>`
  (styled) plus a hint box with most-searched topic pills,
  shown only when no card exists
  (`.az-search-results:not(:has(article.post-card))`).

### 3. Results rendering — `crates/wordless-render/src/search_page.rs` (new)

The fallback body for unthemed pages (and the reference
implementation): designed form, heading + count, result cards
(thumbnail, category, title, date + relative age + "Last
updated", short excerpt) with matching terms wrapped in `<mark>`,
designed empty state with server-side "Related searches" (token
completions of the query's last word from
`wordless_search::suggest`), **numbered** pagination with an
ellipsis window, and the products/courses sections from the same
index. Helpers are public for reuse: `highlight_terms` (matches
on raw text before escaping, so a match can never land inside an
HTML entity; char-indexed, so non-ASCII lowercasing cannot panic
it), `search_tokens`, `results_heading`, `search_form_html`,
`numbered_pagination`.

`crates/wordless-render/src/pages.rs` changes (only inside/around
`render_search_page`, plus one module line directly above it):

- `#[path = "search_page.rs"] mod search_page;` immediately above
  `render_search_page` — the module ships with the page function,
  so no `lib.rs` change is needed.
- `render_search_page`: the old hand-built fallback body
  (plain form + `post_list_html` + prev/next `pagination()` +
  inline products/courses) is replaced by one call to
  `search_page::search_results_html(...)`; `ctx.title` is now
  `search_page::results_heading(query, result.total)` instead of
  `"Search: {query}"` (the document `<title>` still comes from the
  SEO title). The legacy count line (`"N result(s)."` with the
  period) is kept verbatim — the existing test asserts it.

### 4. CSS — `themes/azuranook/assets/search.css` (new)

All search styling, scoped under `.az-search-*`, loaded after
`style.css`. Search box (both forms), results page, cards,
pagination, empty state, suggestion dropdown, focus-visible
rings, `prefers-reduced-motion`. Thumbnails reserve space
(`aspect-ratio`, `object-fit: cover`, tinted placeholder, and a
gradient + magnifier block when a post has no image at all), so
cards never shift as images load. Mobile ≤768px: the framebar
search toggle comes back (style.css hides it) and the opened box
becomes a full-width bar under the fixed 88px framebar, so search
is reachable on a phone at all; cards go single-column with a
16/9 image.

Two CSS facts found while building (both in the file's comments):

- The template parser drops literal HTML between blocks inside
  `wp:post-template` (it lands in the block's `inner_html`, which
  the post-template renderer ignores) — so the text blocks cannot
  be wrapped in a div. The card layout is pure CSS grid
  placement: figure in column 1, every other child in column 2,
  `auto` first column so an imageless card's empty track
  collapses.
- `style.css`'s `article.post-card:first-of-type` rules
  (specificity 0,3,1) beat a plain `> :not(figure)` placement
  rule (0,2,2) and put the terms/title back in column 1 — the
  first screenshot showed the title overlapping the image. The
  placement rules now use a doubled class
  (`article.post-card.post-card > .wp-block-post-title`, 0,4,1)
  plus `grid-row: auto`, and the figure gets `align-self: start`
  + explicit `height: 158px` so it never stretches across the
  spanned rows.

### 5. JS — `themes/azuranook/assets/search.js` (new, not live yet)

Progressive enhancement in the `/wl-client.js` style (one IIFE,
ES5, no framework, silent failure): debounced (200 ms) fetch of
`/api/search` for real post titles + excerpts, a
keyboard-navigable listbox (ArrowUp/Down, Enter, Escape,
`aria-activedescendant`/`aria-expanded`), a "Searching…" loading
state, "See all results" footer row, `/` / Ctrl+K to focus the
first **visible** box, and prefilling an empty box from `?q=`
(the static template cannot print the query into the input).
The `/` fix matters: the first box in the DOM is the header box,
which is `display:none` until toggled — focusing it silently
fails, so the shortcut picks the visible box at keypress time
(verified: it focuses `wl-search-q-main` on the results page).

## The JS mechanism, honestly

There is no per-theme script route, and this workstream did not
invent one:

- `/assets/` serves media/font extensions only — `.js` 404s.
- Inline `<script>` is stripped, and the render tests assert no
  literal `<script>` and exactly one `<script src=` (the client
  script) in rendered HTML.
- The only JS on a public page is the worker's `/wl-client.js`
  (`CLIENT_JS` in `crates/wordless-worker/src/pwa.rs`, worker-owned
  and outside this workstream's files). It already wires
  `#wl-search-q` + `#wl-suggest` to `/api/search/suggest`.

So: live **token** suggestions work today through the existing
wiring (header box, and the fallback form which keeps the
`wl-search-q` ids). The rich **post-title** dropdown, the `/`
shortcut and the kbd hint live in `search.js`, written to be
concatenated into `CLIENT_JS` by the integration pass — it is not
live until then, and nothing on the page depends on it. The
dropdown behaviour was verified anyway (see § Verification):
typing, arrow keys, Escape and `/` all work when the file is
injected with a stubbed `/api/search`.

## Verification

Seed: the 29 real posts from the live Blogger feed
(`crates/wordless-render/tests/fixtures/azuranook-live-seed.json`),
indexed, rendered locally.

- `cargo check -p wordless-render`: clean.
- `cargo test -p wordless-render --test search_page`: **5 passed**
  (index-backed search returns matches with `<mark>` highlighting;
  nonsense term → designed empty state; `suggest("wol")` returns
  `wolves`; 12 matching posts paginate 10 + 2 with numbered links;
  themed page renders the redesigned template + empty state).
- `cargo test -p wordless-render --lib search_page`: **8 passed**
  (highlighting, entity safety, token merging, heading, numbered
  pagination, form ids).
- `cargo test -p wordless-render --lib`: 75 passed, 1 failed —
  `templates::tests::renders_azuranook_home_and_single_templates`
  fails on `Template part "stories" not found in the theme`: a
  **sibling workstream's** in-flight `home.html` references
  `parts/stories.html`, which is not in the embedded
  `AZURANOOK_THEME_FILES` (only header/footer parts are embedded).
  Not caused by this workstream; not fixed here (registry +
  home.html are outside my files).
- Visual (CDP, static server on 127.0.0.1:8933, `/theme.css` =
  style.css + search.css concatenated as the integration pass
  will serve it; `/wl-client.js` a harness stub):
  - Desktop 1920, `?q=Osimhen`: scrollW 1920, 1 card — 210×158
    thumb left, orange Sports chip, title, "August 1, 2024
    (2 years ago)", excerpt. `shots/search-1920-top.png`.
  - Desktop 1920, `?q=zzz-no-match`: "0 results for
    “zzz-no-match”", "No posts found.", topic pills + "Back to the
    homepage". `shots/search-empty-1920-top.png`.
  - Mobile 390 (true emulation): scrollW 390, no overflow; the
    header search toggle opens a full-width bar under the
    framebar; with the partial inlined (simulation — see below)
    the input is 306px wide, filling the bar (the old form's
    input is 150px). Card stacks with a 16/9 image.
    `shots/search-390-top.png`, `shots/search-sim-390-top.png`.
  - Zero third-party requests on every page: all hosts
    `127.0.0.1:8933` (10–16 requests).
  - Fallback page (unthemed): renders the designed section with
    `<mark>Osimhen</mark>` in title + excerpt. Note it is
    unstyled without a theme — `layout_page` inlines
    `DEFAULT_CSS` and never loads `/theme.css`, so `search.css`
    cannot reach it. Pre-existing behaviour, not a regression;
    the SVGs now carry intrinsic width/height so nothing renders
    giant unstyled.
  - `search.js` behaviour (injected, stubbed fetch, trusted CDP
    key events): typing "osi" → 2 post titles in the dropdown;
    ArrowDown sets the active option + `aria-activedescendant`;
    Escape closes; `/` focuses the visible box.
  - `node --check` on `search.js`: clean.
- Rendered pages written to `docs/v3/azuranook-verify/out/`:
  `search.html`, `search-empty.html`, `search-fallback.html`.
  Screenshots in `docs/v3/azuranook-verify/shots/`:
  `search-1920-*`, `search-empty-1920-*`, `search-390-*`,
  `search-sim-390-*`, `search-fallback-1920-*`. Harness:
  `/tmp/az-verify/serve-search.py`, `cdpsearch.mjs`,
  `inspect-card.mjs`, `test-searchjs.mjs`, `test-searchjs2.mjs`.

## Honest gaps

- **No `<mark>` highlighting on the themed (Azuranook) results
  page.** `wp:post-title` and `wp:post-excerpt` escape their
  text, so highlighting cannot pass through the blocks — the
  fallback body has it, the themed page does not. Fixing it
  needs a `templates.rs` change (a highlight-aware block or
  attribute), which is outside this workstream's files.
- **Themed pagination is prev/next only.** `wp:query-pagination`
  renders no page numbers; numbered pagination exists only in
  the fallback body.
- **The rich dropdown / `/` shortcut are written, not live.**
  They need the integration pass to concatenate `search.js`
  into `CLIENT_JS` (`wordless-worker/src/pwa.rs`). Until then:
  datalist token suggestions on the header box (and fallback
  form), plain submit everywhere else.
- **The results-page form does not prefill the query** until
  `search.js` runs (the static template cannot print it; the
  JS prefills from `?q=`).
- **Empty-state topic pills are static** (Olamide,
  Entertainment, Crypto, Tech, Fashion, Sports, News — the live
  feed's real categories). The fallback empty state instead
  shows server-side "Related searches" from the index when it
  has any.

## Integration checklist (for the integration pass)

1. Swap the literal `<form class="az-search">` in
   `parts/header.html` for `parts/search-box.html` (same spot,
   inside `#framebar`). Verified by simulation only — see
   `shots/search-sim-390-*` and `out/search-header-sim.html`
   (scratch file, deleted after the check; regenerate from the
   test if needed).
2. Concatenate `assets/search.css` into the served `/theme.css`
   (e.g. `AZURANOOK_THEME_STYLE_CSS` in `registry.rs`) **and bump
   the theme version** (0.3.1 → 0.3.2): built-in theme rows refresh
   only when the bundled version is newer, or staging keeps the
   stale stylesheet. `scripts/regen-theme-files.py` does not do
   this — it only rewrites the `*_THEME_FILES` /
   `AZURANOOK_THEME_ASSETS` arrays, and it would pick up
   `search.css`/`search.js` into `AZURANOOK_THEME_ASSETS` (harmless:
   the `/assets/` route still refuses `.css`/`.js`).
3. Concatenate `assets/search.js` into `CLIENT_JS`
   (`crates/wordless-worker/src/pwa.rs`), after the existing
   suggestions block. Budget: `CLIENT_JS` is 14,747 bytes today;
   `search.js` adds 9,010 → 23,757 total, inside the 50 KB
   public-page JS budget (the budget test asserts
   `CLIENT_JS.len() < 50_000`).
4. No `lib.rs` change is needed for `search_page.rs` (declared
   from `pages.rs` via `#[path]`). No worker, template-engine or
   docs changes were made by this workstream.
5. Full suite + golden re-run belongs to the integration pass
   (this workstream ran targeted `wordless-render` tests only,
   per the brief).
