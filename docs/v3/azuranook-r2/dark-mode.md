# Azuranook round 2, workstream 1 — dark mode

Local only, no push, production untouched. Companion to
`docs/v3/11-azuranook-replica.md` (§10) and
`docs/v3/11-azuranook-replica-verify.md`.

## What was wrong

The theme shipped a dark mode in name only:

1. **The toggle was hidden.** `style.css:194` has `.modedark
   { display: none; }`, so the checkbox in `parts/header.html`
   never rendered. The original blog's dark mode is a bare
   checkbox; the replica's was not even that — it was invisible.
2. **The icons were placeholders.** A star and a filled circle,
   not sun/moon; no accessible name (the input had only a
   `title`), no focus ring.
3. **The Night block was incomplete and partly failing contrast.**
   It covered the page, cards and some sidebars, but not the
   framebar, second navbar, search box, hero "More Updates" card,
   PopularPosts2's `#e3f5fe` background, comment/search forms,
   the notification card, code/tables, or the mobile framebar.
   Its `#3f7bbd` headings are 3.75:1 on `#15202b` (fails AA),
   its `#8899a6` muted text is 4.39:1 on a `#253341` panel
   (fails AA), and its `#3f7bbd` "See More" button is 4.39:1
   white-on-blue (fails AA).
4. **No persistence, no OS preference, no pre-paint story.** The
   `:has(#modedark:checked)` switch works for one page load
   only; nothing remembers the choice and nothing reads
   `prefers-color-scheme`.

## What was built

- `themes/azuranook/assets/dark.css` (new, ~460 lines) — the
  whole dark layer. It loads after `style.css`, so at equal
  specificity it wins by order, and light mode is untouched:
  every override reads a CSS variable whose fallback is the
  exact light value from `style.css`. Variables whose light
  value differs per rule (`--az-panel`, `--az-panel-2`,
  `--az-border`, `--az-ink`, `--az-muted`, `--az-link`,
  `--az-title`) are defined **only** in the dark contexts, so
  light mode gets each rule's own fallback — an earlier draft
  set `--az-panel-2` on `:root` and painted the second navbar
  dark in light mode; CDP caught it, the regression test below
  pins it.
- `themes/azuranook/parts/header.html` — toggle markup only
  (the one `.modedark` div): proper moon/sun SVG icons (no
  emoji), `aria-label="Dark mode"` + screen-reader text, the
  checkbox visually hidden but still tabbable, focus ring via
  `#modedark:focus-visible ~ .iconmode`. Moon shows in light
  mode, sun in dark mode. No JavaScript anywhere in the toggle.
- `crates/wordless-render/tests/dark_mode.rs` (new) — 4 tests
  (see Verification).
- No `dark-init.js`: there is no JavaScript mechanism for a
  theme (see Mechanism).

## Mechanism (investigated, not assumed)

- **The renderer strips scripts.** `strip_dangerous_html`
  (`crates/wordless-render/src/blocks.rs`) removes `<script>`
  from rendered content, and `pages.rs` asserts public pages
  carry no inline `<script>` and exactly one `<script src=>`
  (`/wl-client.js`). A pre-paint inline script is genuinely
  impossible through the renderer.
- **`/assets/` serves media/fonts only.** `THEME_ASSET_EXTENSIONS`
  (`crates/wordless-themes/src/registry.rs:1684`) is `.png/.jpg/
  .jpeg/.gif/.svg/.webp/.woff/.woff2/.ttf/.otf` — `.css` and
  `.js` 404. So `assets/dark.css` (and the siblings' new
  `assets/*.css`/`*.js` files) cannot be fetched until that
  allowlist or the stylesheet path changes.
- **`/wl-client.js` is a hardcoded worker const**
  (`crates/wordless-worker/src/pwa.rs`, `CLIENT_JS`) — service
  worker, search suggestions, polls, ads consent. It cannot be
  extended from the theme, and editing it is outside this
  workstream's ownership.
- **`/theme.css` serves only `style.css`** (plus the
  variation-generated CSS prepended):
  `AZURANOOK_THEME_STYLE_CSS` is a single `include_str!` of
  `style.css` (`registry.rs:754`); `get_active_stylesheet`
  returns that and nothing else. `AZURANOOK_THEME_FILES` is
  also a fixed list (templates + parts only; the regen script
  does not cover `assets/`).
- **No server-set class exists yet.** `Night` appears nowhere
  in Rust, and the `dark_mode_toggle` customizer key in
  `theme.json` is not consumed anywhere. The `body.Night` hook
  in the CSS is ready for the server to use; the server side
  is the integration follow-up below.

So persistence + pre-paint live server-side, not in JS — which
is the better design anyway: a `wl-theme` cookie read at render
time, `Night` (and `checked` on the toggle) in the first HTML,
means zero flash of the wrong theme and no JS dependency at all.
Three dark contexts share one variable set in `dark.css`, so no
rule is written three times:

1. `body.Night` — server-set from the persisted cookie
   (integration follow-up). Persisted path.
2. `body:has(#modedark:checked)` — the header checkbox, this
   page load, no JavaScript.
3. `@media (prefers-color-scheme: dark)` on
   `html:not(.wl-theme-set) body` — first visit, no stored
   choice. `wl-theme-set` is the class the server adds to
   `<html>` once a cookie exists, so the OS rule stops applying
   the moment a real choice is stored. The toggle icon follows
   the *actual* theme in this context (sun shows on a dark OS
   even though the box is unchecked).

## Wiring (integration pass — dark.css is inert until one lands)

Two options; the file is written to work under either:

- **Option A (recommended): concatenate** `assets/dark.css`
  after `style.css` into the served `/theme.css`
  (`AZURANOOK_THEME_STYLE_CSS` in `registry.rs`). One-line
  change, single request, cache-busted automatically by
  `stylesheet_hash`. This is what the CDP verification below
  simulated (`cat style.css dark.css`).
- **Option B: serve it as its own file** — extend
  `THEME_ASSET_EXTENSIONS` with `.css` and add
  `<link rel="stylesheet" href="/assets/dark.css">` to the
  header part (the pattern the header/footer workstream
  already uses for `/assets/header-footer.css`). Needs the
  link in `parts/header.html`, which is the header/footer
  workstream's file — coordinate, don't clobber.

Whichever lands, also do: bump `AZURANOOK_THEME_VERSION`
0.3.1 → 0.3.2 (registry const + `style.css` header + registry
test) so installs refresh the stylesheet (doc 11 §3); render
`checked` on `#modedark` when the cookie says dark (so the
icon is truthful under `body.Night`); add `wl-theme-set` to
`<html>` whenever the cookie exists (so the OS rule stands
down); read the cookie in the render path and add `Night` to
`<body>`. The cookie itself needs a tiny worker route or a
`Set-Cookie` on some existing response — the checkbox alone
cannot set one without JS, and there is no theme JS.

## Palette (measured, all AA ≥ 4.5:1 for normal text)

Page `#15202b`, panel `#253341`, deep surface `#1b2a38`,
border `#38444d`. Ink `#e9ebee` (13.8:1 on page), muted
`#a7b6c2` (7.9:1 on page, 6.2:1 on panel). Link/heading blue
`#7fb0e6` (7.3:1 — replaces the Night block's failing
`#3f7bbd`). Accent orange `#ff8a5c` (7.1:1 on page, 5.6:1 on
panel — the brand `#EF662F` is 4.1:1 on a panel, so small
orange text is brightened). Gold `#FFD200`, red `#ff7a6e`
(6.5:1 — the `#d00000` HOME link is 2.9:1 on dark). Blue
gradient navbars, ticker and breaking-news bar are already
dark and unchanged; `color-scheme: dark` is set so form
controls and scrollbars render dark natively.

Corrections to the Night block (same `:is(...)` selector, so
they win by order): widget/slider headings `#3f7bbd` →
`#7fb0e6`; "See More" `#3f7bbd` → brand `#21409A` (9.3:1
white-on-blue); muted text on panels `#8899a6` → `#a7b6c2`.

Logo legibility fix: the Azuranook wordmark is blue→red
gradient text on transparency — on the dark header/footer its
blue half vanishes (verified against the 5 Dec screenshots:
only "nook" reads on the dark footer). In dark mode the header
and footer logos sit on a white pill (`background:#fff`,
`border-radius:4px`, tighter padding on mobile). The brand art
itself is untouched.

## Verification

### Rust tests — `cargo test -p wordless-render --test dark_mode`

4 passed, 0 failed (targeted file only; the full workspace
suite was not run while siblings work in the same tree):

1. `toggle_present_visible_and_accessible_on_every_page_kind`
   — seeds 3 posts + a comment, renders home, single, search
   and the News category archive through the real render path
   and asserts the toggle on each: exactly one `#modedark`,
   `aria-label="Dark mode"`, wired label, screen-reader text,
   moon + sun SVG paths, no inline `<script>`, exactly one
   external script (`/wl-client.js`); asserts `dark.css`
   un-hides the wrapper (`.modedark { display: inline-flex`)
   and gives it a `:focus-visible` ring.
2. `persisted_choice_and_os_preference_hooks_exist` —
   `body.Night`, `body:has(#modedark:checked)`,
   `@media (prefers-color-scheme: dark)`,
   `html:not(.wl-theme-set)`, `color-scheme: dark` all present;
   the `style.css` Night block intact; pages link `/theme.css`.
3. `dark_styles_cover_home_single_search_and_category_surfaces`
   — one selector per surface on all four page kinds (framebar,
   navbars, ticker, hero/More Updates, cards, sidebar widgets,
   single body/share/related/comments, search form, footer, TOC,
   mobile menu); the AA palette hexes; no `http(s)://`, no
   `url(`, no emoji; and the light-fidelity regression (per-rule
   variables absent from `:root`).
4. `live_seed_renders_home_and_single_for_visual_check` —
   the 29 real posts from
   `tests/fixtures/azuranook-live-seed.json`, rendered home +
   single + search + News archive; writes all four to
   `$AZ_DARK_VERIFY_OUT` for the CDP pass. (A copy of the lib
   test's seeding, because the lib test does not compile while
   a sibling workstream has `RenderOptions` mid-edit —
   `request_base_url` added, lib-test struct literal not yet
   updated. Not this workstream's file to fix.)

### CDP visual pass (local seeded render, combined stylesheet)

Harness: `/tmp/az-dark/serve-dark.py` on 127.0.0.1:8932
(`/theme.css` = `style.css` + `dark.css`, i.e. wiring option
A; `/assets/*`, `/media/az/*` from disk), CDP driver
`/tmp/az-dark/cdpdark.mjs`, Chromium headless, fresh profile
per run (an earlier run was polluted by a cached
`/theme.css?v=abc123` from the 5 Dec verification — fresh
`--user-data-dir` per run fixed it). 29 real posts, real
images, zero third-party requests (409 requests logged, all
same-origin 127.0.0.1; `/wl-client.js` 404s in the harness —
no worker — as expected).

Measured computed styles, 1920px desktop:

| surface | light (baseline, unchanged) | dark (toggle / Night / OS) |
|---|---|---|
| body | `#f1f1f1` / `#333` | `#15202b` / `#e9ebee` |
| framebar | `#fff` | `#1b2a38` |
| navbar-second | `#f0f0f0`, links `#21409A` | `#1b2a38`, links `#7fb0e6` |
| content | `#f9f9f9` | `#15202b` |
| post title | `#21409A` | `#fff` |
| widget heading | `#21409A` | `#7fb0e6` |
| label chip | `#EF662F` | `#ff8a5c` |
| muted date | `#8899a6` | `#a7b6c2` |
| HOME link | `#d00000` | `#ff7a6e` |
| See More | `#21409A` | `#21409A` |
| More Updates | `#fff` / `#000` links | `#1b2a38` / `#fff` links |
| logo pill | none | `#fff` |
| comment input | — (single) | `#1b2a38` / `#e9ebee` |
| search input/button | — | `#1b2a38` / `#e9ebee`, button `#21409A` / `#fff` |

- **Light mode is pixel-identical to the baseline** on every
  measured surface (the `:root` fix above is what restored
  navbar-second `#f0f0f0`, dates `#8899a6`, HOME `#d00000`).
- **Toggle click** (`label.iconmode`): body flips to `#15202b`,
  icon swaps moon → sun, toggle turns gold `#FFD200`.
- **`body.Night`**: identical dark values. With `Night` +
  `checked` (what the cookie wiring will render) the sun shows
  — icon truthful.
- **OS dark, no click** (`prefers-color-scheme: dark`
  emulated): dark on first load, sun showing, no interaction.
- **Keyboard**: Tab reaches the toggle (15th stop from the
  top), `:focus-visible` matches, outline `3px solid #21409A`
  in light mode (`#FFD200` in dark); Space flips the theme.
- **True 390px mobile** (CDP device metrics override):
  toggle visible at the right end of the 88px framebar
  (36×36 at x=318), date pill and fixed logo pill readable,
  hero / More Updates / post cards all dark, `scrollWidth`
  390 = `innerWidth` 390 — no horizontal overflow on home,
  single, search or category at either width.
- Screenshots viewed: home + single full-page dark, home
  light, search dark, home 390 dark. Hero (badge, blue
  category strip, white title, dots, chevrons), More Updates,
  post cards, sidebar sections, byline/share/related/comments
  on the single, footer with readable logo pill, breaking-news
  bar — all consistent. No layout shift: the toggle is a
  fixed 34px circle in the existing flex framebar; the theme
  change is colour-only (the `body { transition: all .31s }`
  from the original skin animates it).

## Honest gaps

1. **Not wired yet.** `dark.css` is staged, not served:
   `/assets/` 404s `.css` and `/theme.css` is `style.css`
   only. Until the integration pass picks option A or B above,
   the toggle stays hidden by `style.css:194` and the site has
   no dark mode in production. The CDP pass verified the CSS
   with the wiring simulated, not with the production route.
2. **No persistence until the cookie lands.** The checkbox
   flips one page load; nothing remembers it. The CSS side is
   done (`body.Night` + `checked` + `wl-theme-set` contract);
   the server side (cookie read → `Night` class, `checked`
   attribute, `wl-theme-set` on `<html>`) is a worker/render
   change outside this workstream.
3. **Dark-OS visitors cannot force light in pure CSS.** A
   checkbox has two states; auto/dark/light needs three. With
   only the media query, a dark-OS visitor who unchecks still
   gets dark. This heals itself when the cookie wiring lands
   (the server then adds `wl-theme-set` and the media query
   stands down), but until then it is a real wart — documented
   in `dark.css`, not hidden.
4. **Minor inconsistency, both AA:** the copyright line is
   `#8899a6` (5.6:1) under `body.Night`/`:has()` (the Night
   block's value, kept) and `#a7b6c2` (7.9:1) under the OS
   media query. Same for a couple of other Night-block values
   this layer chose not to restate. Cosmetic only.
5. **No `dark-init.js`.** Deliberate — no mechanism exists
   (see Mechanism). If a future pass ever adds theme JS, the
   cookie + server class already make it unnecessary for dark
   mode; do not add JS just to have it.

## Sibling observations (not mine to fix)

- While this workstream ran, `parts/header.html` was rewritten
  by the header/footer workstream (menu drawer, mobile search,
  schema.org microdata). It overwrote the first version of the
  toggle edit; the toggle change was re-applied on top of the
  new file, touching only the `.modedark` div. If header.html
  is rewritten again, re-check the toggle div survived.
- The header/footer workstream's `/assets/header-footer.css`
  and the stories/category/search workstreams' new
  `assets/*.css`/`*.js` files have the same serving problem as
  `dark.css` — the integration pass should wire them together,
  not one by one.
- The `wordless-render` lib tests currently do not compile:
  a sibling added `request_base_url` to `RenderOptions`
  (`pages.rs:338`) and the lib-test struct literal at
  `pages.rs:4272` is missing the field. `cargo check -p
  wordless-render` (lib) is unaffected; the targeted
  `dark_mode` integration tests pass.
- Pre-existing, seen in the screenshots but not this
  workstream: the duplicate lead photo on the single (5 Dec
  verify FAIL item 2) and the full-width numbered "Most
  Popular Updates" list at the bottom of the home page.
