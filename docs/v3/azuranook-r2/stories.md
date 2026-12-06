# Trending Stories — Azuranook round 2, workstream 5

> Local only, no push. Theme head at the time of writing: 92260bc
> (0.3.1). Staging/production untouched.

A Facebook-stories-style row of trending posts on the homepage:
exactly 5 circular tiles below the hero, above the Latest Updates
list, each with the post's featured image in a gradient ring, its
category label and its title. Tapping a tile opens a full-screen
story viewer that steps through the 5, with progress segments,
prev/next, close, and a link to the post.

## What was built

| File | What it is |
|---|---|
| `crates/wordless-render/src/stories.rs` (NEW) | Selection + HTML. `trending_stories` / `render_stories` (async, DB), `stories_from_posts` / `render_stories_for_posts` (sync, from `ctx.posts` — the one the block arm calls). `StoryPost`, `STORY_COUNT = 5`, `STORY_AUTO_ADVANCE_MS = 6000`. Unit tests inside the module. |
| `themes/azuranook/parts/stories.html` (NEW) | The `<!-- wp:stories /-->` block. Renders nothing until the block arm is wired. |
| `themes/azuranook/templates/home.html` | One insertion only: `<!-- wp:template-part {"slug":"stories"} /-->` between `wp:hero-slider` and the Latest Update heading. Nothing else changed. |
| `themes/azuranook/assets/stories.css` (NEW) | All stories styling. Not in `style.css` (untouched, as required). |
| `themes/azuranook/assets/stories.js` (NEW) | Progressive-enhancement IIFE for `/wl-client.js`. Never served on its own. |
| `crates/wordless-render/tests/stories.rs` (NEW) | 7 integration tests on the 29-post live seed (see §3). |
| This file | Notes + the wiring contract for the integration pass (§4). |

Nothing else was touched: no `style.css`, no header/footer,
no other template, no `layout.json`/`theme.json`, no worker, no
`pages.rs`, no `templates.rs`, no `lib.rs`.

## 1. "Trending" — the honest definition

"Trending" is the **same logic the Most Popular Updates widget
uses**: the newest published posts, newest first —
`list_posts(db, site_id, "publish", "post", 1, 5)` (the exact call
in the `PopularPosts` arm of `widgets.rs`). The render path has
**no view counts** without the Analytics plugin, so newest-first
is the stand-in — the same acknowledged approximation doc 11 §3
records for the Popular lists. **No view counts are invented**,
anywhere in the code, the markup, or these notes. When the
Analytics plugin lands, the selection is one query change in
`trending_stories` (`stories.rs`).

Consequences, stated plainly:

- The five stories are normally the same five posts as the hero
  slides and the top Trending widget (all three draw the newest
  posts). That matches the live blog, where the same headlines
  recur across the strip, the slider and the lists — it is not a
  bug.
- Fewer than five published posts renders fewer tiles, never
  duplicates and never filler. Zero published posts renders
  nothing at all (no heading, no empty row).
- A story post with no image at all (no `_thumbnail_id`, no
  `<img>` in its content) still renders, with the gradient
  fallback disc (blue `#21409A → #007CBD`, the category's first
  letter in white) in the tile and in the viewer. The server only
  ever emits an `<img>` when a real URL exists, so a broken-image
  glyph is impossible by construction — pinned by
  `stories_fallback_when_no_featured_image`.

## 2. How the viewer works (and what JS does / does not do)

### No JavaScript (the baseline — complete on its own)

The viewer is CSS `:target`: each overlay is `display: none`
until the URL hash names its id (`.az-story-viewer:target` in
`stories.css`). Tapping a tile (`href="#az-story-N"`) opens it;
prev/next are plain links that wrap around (story 1's prev is
story 5); the media itself is a link to the next story (tap to
advance); close links to `#az-stories` (the row); the browser
Back button closes the viewer, because opening it was a hash
navigation. Progress segments mark position: earlier segments
filled, the current one filled, later ones empty. Every viewer
carries the post title (linked), category, human date and a
"Read the full story →" pill to the post. This is the same
no-script discipline as the hero slider (scroll-snap, no carousel
library) and the CSS checkbox search toggle.

### With JavaScript (stories.js — progressive enhancement)

`stories.js` is an IIFE in the exact style of the Polls section
of `/wl-client.js`: server markup first, enhancement second,
silent failure. It adds:

- Auto-advance every 6 s, with pause on press-and-hold, focus
  inside the viewer, and tab-hidden; no auto-advance at all
  under `prefers-reduced-motion`.
- Animated progress fill (0 → 100% over the interval, frozen
  where it is while paused).
- Keyboard: `→` next, `←` prev, `Esc` close (Back also closes).
- Focus moves into the dialog on open and back to the tile on
  close; body scroll locks while a viewer is open.
- The opened tile's ring goes quiet grey (`.az-viewed`), like a
  read story. Session-only, no storage.

Without it — e.g. before the integration pass appends it to
`CLIENT_JS` — the viewer is fully usable, just manual. The row
itself never needs JS: tiles are plain links.

### Why the JS lives in stories.js and not in the page

The investigation, verified in code:

- Rendered pages contain exactly one `<script>`: `<script
  src="/wl-client.js" defer></script>` (emitted by `pages.rs`,
  asserted by its tests). The renderer strips inline scripts,
  and the theme has no script-injection path.
- `/wl-client.js` is a hardcoded const (`CLIENT_JS`) in
  `crates/wordless-worker/src/pwa.rs` — a shared kernel script
  (service-worker registration, search suggestions, polls
  hydration). Theme JS cannot be served from there by a theme
  file, and I may not edit the worker.
- The `/assets/` route serves **media/fonts only**
  (`THEME_ASSET_EXTENSIONS` in `wordless-themes/src/registry.rs`:
  `.png .jpg .jpeg .gif .svg .webp .woff .woff2 .ttf .otf`) —
  `.css` and `.js` 404 there, by design ("never theme source").
  So neither `stories.css` nor `stories.js` can be served from
  `/assets/…`, and no `<link>`/`<script>` to them was written.
- The established mechanism for interactive behaviour is the
  one the ads consent gating and the polls use: the server
  renders markup with `data-` attributes, `/wl-client.js`
  hydrates it. `stories.js` is written to be appended to
  `CLIENT_JS` verbatim (it reads `data-az-stories` and
  `data-az-story-duration` from the markup, needs no fetch, no
  storage, no framework).

The same applies to the CSS: `/theme.css` serves one
stylesheet (generated theme.json CSS + `style.css`), so
`stories.css` must be folded into the served stylesheet by the
integration pass — see §4.

## 3. Verification

### Rust tests (targeted only — the full suite belongs to the integration pass)

`cargo test -p wordless-render --test stories` — **10 tests, all
passing** (7 integration + 3 unit tests inside `stories.rs`).
`cargo check -p wordless-render` is clean. Note: the lib itself
was mid-edit by a sibling workstream during this task (first run:
`pages.rs` referenced a not-yet-existing `crate::category`, so
nothing compiled; later the lib test target failed on a missing
`request_base_url` in another sibling's test code — both outside
this workstream's files, both resolved by their owners while this
work ran; neither was touched here).

1. `stories_render_exactly_five_in_newest_first_order` — live
   seed: exactly 5 tiles, 5 rings, 5 tile titles + 5 viewer
   titles, 10 `<img>` (tile + viewer per story), no `<script>`,
   no `http://`/`https://`, no `src=""`, read-links in
   newest-first order, `Trending Stories` heading,
   `data-az-story-duration="6000"`.
2. `stories_selection_matches_most_popular_ordering` — the five
   story URLs/titles equal the first five of
   `list_posts(…, "publish", "post", 1, 5)` — the Popular widget's
   query, in order.
3. `stories_from_template_posts_matches_db_selection` — the sync
   path (from `ctx.posts`, what the block arm calls) selects the
   same five as the DB path.
4. `stories_fallback_when_no_featured_image` — five imageless
   posts: 5 tiles, 0 `<img>`, 5 tile fallbacks + 5 viewer
   fallbacks with the right initials, posts still linked.
5. `stories_viewer_cycles_and_closes` — 5 dialogs, 5 progress
   lists, `is-current` ×5, `is-past` ×10 (0+1+2+3+4), prev of 1
   → `#az-story-5`, next of 5 → `#az-story-1`, close ×5 →
   `#az-stories`, "Read the full story" ×5.
6. `stories_empty_when_no_posts` — empty DB renders `""`.
7. `stories_partial_css_js_and_home_wiring` — partial holds
   `wp:stories`; home.html order is hero → stories part →
   Latest Update; CSS holds the required selectors (ring,
   `:target` viewer, snap, aspect-ratio, focus-visible,
   reduced-motion, ≤768px rules, fallback, viewed) and no
   external URL; JS holds the hooks (hashchange, Escape/arrows,
   viewed, reduced-motion) and no `fetch(`/external URL.
   (The missing-ring bug — the first run failed this test because
   `story_media_html` emitted the media without its
   `.az-story-ring` wrapper — was caught here and fixed in
   `stories.rs`, not papered over in the test.)

### Visual verification (CDP, same method as the verify doc)

Assembled page: the 5 Dec live-seed `home.html` render +
`stories.html` fragment (written by test 1 via
`AZURANOOK_R2_STORIES_OUT`) injected below the hero, above the
Latest Update heading, with `stories.css` and `stories.js`
linked; served from a scratch static server on 127.0.0.1 (the
`/tmp/az-r2/serve.py` + `cdp-stories.mjs` driver; ports 8932/8933
were taken by sibling workstreams' servers, so the run used
8977). Screenshots in `shots/` below. Desktop 1920px and true
390px mobile (CDP `Emulation.setDeviceMetricsOverride`).

Measured, both widths:

- **Row:** 5 tiles, each with ring + loaded image (all
  `naturalWidth > 0`, `complete: true`) + orange label + title.
  Desktop: tiles 108px, ring 96px, gradient ring computed as
  `linear-gradient(135deg, #21409A, #007CBD 45%, #EF662F…)`;
  row `scrollWidth == clientWidth` (664) — all five fit, no
  scroll needed. Mobile: tiles 92px, ring 84px, row
  `scrollWidth 512 > clientWidth 342` — horizontal scroll with
  snap; **page `scrollW == 390 == innerW`** (no sideways page
  scroll). Desktop page `scrollW == 1920`.
- **Placement:** section at y=1535 on desktop (hero ends ~1273),
  directly below the hero / More Updates strip and above the
  Latest Update heading. Mobile section y=666, 366px wide.
- **Viewer (JS on):** click tile 2 → hash `#az-story-2`,
  viewer 2 `display: flex`, focus moved into the dialog,
  body scroll locked; after ~7.7 s the hash advanced to
  `#az-story-3` (6 s auto-advance working); `Esc` → hash
  `#az-stories`, viewer closed, focus returned to the tile
  (which now carries `az-viewed`); story 5 next → `#az-story-1`
  (wrap); close button → `#az-stories`. Same sequence verified
  on mobile.
- **Labels:** mobile "ENTERTAINMENT" initially ellipsised
  ("ENTERTAINM…") at 11px and still at 10px in a 92px tile;
  fixed by dropping the mobile label to 9px (re-screenshotted,
  full word visible).
- **Network:** all hosts `127.0.0.1` — zero third-party
  requests (desktop 37 requests, mobile 15, all local).
  One caveat: the `stories.js` in this run was served directly
  as `/stories.js`; on the real site it runs as part of
  `/wl-client.js` (integration step 4) — same code, same
  `data-` hooks, but the concatenated load is not what was
  exercised here.

Screenshots + measurement JSON: `shots/` in this directory
(`stories-1920-row.png`, `stories-1920-viewer-2.png`,
`stories-390d-row.png`, `stories-390d-viewer-2.png`,
`stories-1920-info.json`, `stories-390d-info.json`). The viewer
shots are full-page captures, so the viewer card reads small —
it is viewport-centred in the live page; the `-info.json`
geometry (viewer `display: flex`, focus, hash) is the
load-bearing evidence, the PNGs are the eyeball check.

## 4. Wiring contract for the integration pass

Four small steps, all outside this workstream's files. Nothing
here works on the live site until they land — until then the
homepage is byte-identical to before (the part renders nothing
without its block arm).

1. **`crates/wordless-render/src/lib.rs`** — add
   `pub mod stories;` (alphabetical: after `pages`, before
   `shop`).
2. **`crates/wordless-render/src/templates.rs`** — add a
   `"stories"` arm to `render_template_block`, next to
   `"hero-slider"`:
   ```rust
   "stories" => {
       let posts = ctx.posts.clone().unwrap_or_default();
       crate::stories::render_stories_for_posts(&posts)
   }
   ```
   The block renderer is sync with no DB handle, so the sync
   path (from `ctx.posts`, newest-first as `render_home` fills
   them) is the only one that can run there — this is why
   `stories.rs` has both entry points. Unknown-block fallback
   today renders the self-closing block as nothing, so this is
   safe to land on its own.
3. **Stylesheet — `crates/wordless-themes/src/registry.rs`** —
   fold `assets/stories.css` into the served stylesheet. The
   smallest change: make `AZURANOOK_THEME_STYLE_CSS` a concat,
   e.g.
   ```rust
   pub const AZURANOOK_THEME_STYLE_CSS: &str = concat!(
       include_str!("../../../themes/azuranook/style.css"),
       "\n",
       include_str!("../../../themes/azuranook/assets/stories.css"),
   );
   ```
   (check how the const is generated first — if the regen script
   owns it, extend the script instead of hand-editing.) The
   theme version should bump (0.3.1 → 0.3.2) so existing installs
   refresh the stylesheet snapshot, per doc 11 §3.
4. **Client JS — `crates/wordless-worker/src/pwa.rs`** — append
   the contents of `themes/azuranook/assets/stories.js` to the
   `CLIENT_JS` const, after the Polls section, and extend the
   `CLIENT_JS` test with a stories assertion
   (`data-az-stories`). Optional for launch (the viewer works
   without it); required for auto-advance/keyboard.
5. **Regen script — `scripts/regen-theme-files.py`** (do not
   skip): `files_for` only includes `parts/header` and
   `parts/footer` — `parts/stories.html` must be added or the
   next regen drops the part from `AZURANOOK_THEME_FILES` and
   the template-part renders a "not found" warning. Note
   `assets_for` sweeps *every* file under `assets/` into
   `AZURANOOK_THEME_ASSETS` — `stories.css`/`stories.js` will
   be embedded there too; harmless (they 404 on `/assets/` by
   the extension allowlist, so nothing leaks) but worth
   excluding for tidiness.

## 5. Honest gaps

- **Auto-advance needs the JS.** Without `stories.js` in
  `/wl-client.js`, the viewer is manual-only (tap/click/keys
  via links). The CSS-only current segment reads full rather
  than animating — it marks position, not progress.
- **No body-scroll lock without JS.** In CSS-only mode the page
  behind the fixed overlay can still scroll; the overlay covers
  the viewport, so this is cosmetic.
- **Focus does not move into the viewer without JS.** Keyboard
  users can still Tab through the viewer's links (they are real
  links in DOM order), but focus starts on the tile, not in the
  dialog. The JS moves it.
- **"Trending" is newest-first, not most-read** (§1). The
  honest limitation is in the code comments and in §1; when
  Analytics lands, it is a one-query change.
- **The five stories usually duplicate the hero slides.** Same
  source list (§1); matches the live blog's own repetition.
- **Viewer media is a fixed-height box** (`min(52vh, 480px)`,
  `object-fit: cover`), not the photo's native ratio — tall or
  wide photos crop, like the hero's 380px slides. Deliberate:
  it keeps the card a stable size with no layout shift.
- **A story post with no category renders no label** — title
  only, with the label's space reserved so tiles stay aligned.
