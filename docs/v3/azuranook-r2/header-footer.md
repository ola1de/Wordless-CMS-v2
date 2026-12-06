# Azuranook round 2, workstream 2 — header + footer finish, site title + share base URL

Local only, no push, production untouched. Companion to
`docs/v3/11-azuranook-replica.md` (§10) and
`docs/v3/11-azuranook-replica-verify.md`.

## What was wrong

Checked against the live blog (template file
`crates/wordless-blogger/tests/fixtures/azuranook.xml` — the
`<header>` / `<footer>` markup — plus the 5 Dec verify evidence),
the replica's header and footer were still incomplete in three
ways, and the share links pointed at localhost:

1. **The slide-in drawer (`#css-menu`) was entirely absent.**
   The original template has it: close button, quick links
   (Home / Latest / Most Popular), the mobile search
   (`#pencarian-mobile`), and the `side-mobile` section (Label3
   News Category + LinkList2 Service). The replica's hamburger
   was a dead `<button>` — nothing opened. On mobile the drawer
   is the only place with Latest / Most Popular (the framebar
   links hide at ≤768px), so mobile had no way to reach them.
2. **No schema.org microdata** on `<header>` / `<footer>`
   (the original has `WPHeader` / `WPFooter`).
3. **An empty `#footer2` div** with no section behind it — the
   original has only footer1 + footer3.
4. **Share links pointed at `http://localhost:8787`**: every
   render path took `ctx.site_url` straight from
   `feeds::site_url`, which reads the stored `siteurl` option
   defaulting to the never-configured `http://localhost:8787`
   placeholder. The staging site's stored `siteurl` is still
   that placeholder.
5. **"Wordless" traces**: the staging site's `blogname` option
   is literally `Wordless`, so it showed in `<title>`,
   `og:site_name`, JSON-LD and the logo img `alt`. Verified by
   reading the code (not by guessing): every theme-controlled
   surface already reads the `blogname` option — `themed_document`
   takes `site_name` (`templates.rs:2421`), the Header widget
   uses it for the logo `alt` (`widgets.rs:385-387`), and
   `build_page_seo` reads it for `og:site_name` + JSON-LD
   (`wordless-seo-core/src/head.rs:204-206, 324-325, 358-360`).
   There is no hardcoded platform name left in the theme path;
   the visible leak is the stored value. Renaming the staging
   site is the user's call (explicitly deferred) — once renamed,
   every surface follows with no code change.

## What changed

### Theme files

- `themes/azuranook/parts/header.html`
  - The hamburger is now a checkbox + label toggle (same
    CSS-only pattern as the search box — the renderer strips
    scripts): `<input class="az-menu-check" id="az-menu-toggle">`
    + `<label class="menu" for="az-menu-toggle">`, keeping the
    `.menu` look and the SVG. Keyboard-focusable (`tabindex="0"`,
    `role="button"`, `aria-label="Open menu"`).
  - The drawer, in the original's order (framebar, menu-mobile,
    drawer, header): close label, `ul.linkcepat` (Home `/`,
    Latest `/search?max-results=20`, Most Popular `#populer` —
    the original's `/p/Most Popular.html` does not exist in
    WORDLESS; `#populer` is the anchor the replica already
    uses), `#pencarian-mobile` search form (`q`,
    `max-results=10`, `by-date=true`, placeholder
    "Type keyword & Enter", schema.org `SearchAction`), and the
    `side-mobile` widget area (renders Label3 + LinkList2 from
    the shipped layout). The drawer's date (`.tglhariini1`) is
    deliberately omitted — see gaps.
  - `<header>` carries the original's microdata
    (`itemprop="mainEntity" itemscope itemtype=".../WPHeader"`).
  - Links the new stylesheet:
    `<link rel="stylesheet" href="/assets/header-footer.css">`.
  - The dark-mode toggle markup is untouched (other workstream).
- `themes/azuranook/parts/footer.html`
  - `<footer>` carries the original's microdata (`WPFooter`).
  - The empty `#footer2` area div is gone.
  - Copyright, breaking-news bar, back-to-top unchanged.
- `themes/azuranook/assets/header-footer.css` (new)
  - Drawer styles from the original skin's own measures:
    fixed, `left:-100%`, `top:46px`, max-width 440px, 0.31s
    slide; white panel, 24px padding, 4px radius; close ×
    42px red; quick-link icon chips `#e3f5fe` / `#21409A`;
    mobile search pill 20px radius. Scroll lock while open
    (`body:has(.az-menu-check:checked){overflow:hidden}`),
    `prefers-reduced-motion` disables the slide, Night variants
    from the original skin (`#253341` panel).
  - Focus-visible rings (hamburger, close, drawer links,
    search input/button, footer links — `#FFD200` on navy).
  - Logo space reserved on desktop only
    (`#header-logo{min-height:90px}` at ≥769px; mobile `#header`
    collapses, so no min-height there). The logo img also
    carries `width="550" height="98"`.
  - Mobile footer (5 Dec verify open observation): `#footer1 h3`
    and `#footer3 h2` hidden at ≤768px, as on the live blog.
  - `shownum` stopgap: `#cssmenu #LinkList2 ul li:nth-child(n+4)`
    hidden, so the drawer shows exactly the first 3 Service
    links (About Us, Privacy Policy, Terms and Conditions) —
    the live blog's `shownum: 3`. Delete when `widgets.rs`
    honours `shownum` (see gaps).
  - No third-party URLs (self-hosting rule).

### Engine (`wordless-render`, site title / site_url plumbing only)

- `crates/wordless-render/src/pages.rs`
  - New `RenderOptions.request_base_url: Option<String>` — the
    absolute base URL from the incoming request (the worker's
    request origin). Used only when the site has no configured
    `siteurl`; a configured value always wins. Never hardcoded.
  - New `UNCONFIGURED_SITE_URL` const + `resolve_site_url_from`
    (pure, public) + `resolve_site_url` (async): stored `siteurl`
    wins when it is a real URL; when it is empty or still the
    `http://localhost:8787` placeholder, the request base URL
    wins; when neither is available the result is empty and
    `post_share_html` renders relative share URLs — never a
    localhost link. Infallible: a failed option read falls back
    instead of failing the page.
  - All eight public render paths now route `ctx.site_url`
    through it: `render_home`, `render_single` (also the
    fallback share section's `absolute_url`), `render_page`,
    `render_term_archive`, `render_date_archive`,
    `render_post_type_archive`, `render_search_page`,
    `render_not_found`. The last five previously left
    `site_url` empty, so any share row there was relative.
  - One mechanical fallout fix: the `RenderOptions` struct
    literal in the `pages.rs` test module gains
    `request_base_url: None`.
- `crates/wordless-render/src/templates.rs`
  - No behaviour change needed: `themed_document` already takes
    the site name, `post_share_html` already handles an empty
    `site_url`. Only the `TemplateContext.site_url` doc comment
    now records the resolution rule.

### Tests

- `crates/wordless-render/tests/azuranook_r2_header_footer.rs`
  (new, 9 tests; minimal in-memory SQLite `Db` harness mirroring
  the crate's `test_support::SqliteDb`, which integration tests
  cannot see):
  - document head uses the configured site name, never
    "Wordless" (`themed_document` + full `render_home`);
  - `resolve_site_url_from` prefers the configured URL, falls
    back to the request host for the placeholder (with and
    without trailing slash), is empty when nothing is configured;
  - `render_single` share links use the configured base URL, and
    use the request host (not localhost) when `siteurl` is the
    placeholder;
  - header/footer render every expected element (drawer, quick
    links, mobile search, side-mobile Service links, both
    navbars, ticker, logo with `width="550" height="98"` and
    site-name alt, 5 social links, 3 Services links, literal
    copyright, no `#footer2`, no "Wordless", schema microdata,
    stylesheet link);
  - `header-footer.css` covers the drawer and contains no
    third-party URL.

## Verification (local seeded render, 29 real posts)

Same harness as the 5 Dec pass: live-seed test
(`AZURANOOK_VERIFY_OUT=/tmp/az-verify/out`), static server
(` /tmp/az-verify/serve.py`, CSS mime fixed to `text/css`),
CDP (`/tmp/az-verify/cdpr2.mjs`, Playwright Chromium).
Screenshots + JSON in `docs/v3/azuranook-r2/shots/`
(`desktop-home-*`, `mobile-home-*`, `desktop-single-*`).

- `cargo check -p wordless-render`: clean.
- New tests: **9 passed, 0 failed**.
- `cargo test -p wordless-render --lib`: 75 passed, 1 failed —
  the failure is a sibling's in-flight change, not this work:
  `templates::tests::renders_azuranook_home_and_single_templates`
  fails on `Template part "stories" not found` because
  `home.html` now references a `parts/stories.html` that is not
  yet in `AZURANOOK_THEME_FILES` (registry.rs, regen pending).
  See gaps.
- Desktop 1920 home: header exactly 90px; logo 550×98, alt
  "Azura Nook"; `<title>` "Home — Azura Nook"; 0 "Wordless" in
  home + single; 0 "localhost" in either page (share links are
  relative in the seed render, which supplies no request base).
- Drawer: closed off-canvas (x=-1920 desktop, -390 mobile);
  opens on hamburger click (x=0, 440px desktop / full-width
  mobile, body scroll locked); closes on ×; quick links
  Home/Latest/Most Popular; search pill with the original
  placeholder; exactly 3 Service links visible (9 items, 6
  hidden by the clamp); News label link.
- Mobile true-390: scrollW exactly 390, header collapsed (h=0),
  footer caption + Services heading hidden, drawer full-width.
- Single desktop: title
  "Adekunle Gold appreciates Olamide for career boost — Azura
  Nook", same header/footer results.
- Zero third-party requests on home + single, desktop + mobile
  (all requests `127.0.0.1:8931`; the only new request is the
  same-origin `/assets/header-footer.css`).

## Gaps and follow-ups (honest list)

1. **The drawer stylesheet is not served yet in production.**
   `header-footer.css` exists in the theme, but two wiring
   steps belong to the integration pass (both outside this
   workstream's files): add the file to
   `AZURANOOK_THEME_ASSETS` (`crates/wordless-themes/src/registry.rs:842`,
   via `scripts/regen-theme-files.py`) and add `".css"` to
   `THEME_ASSET_EXTENSIONS` (`registry.rs:1684` — the `/assets/`
   route 404s anything outside media/font extensions today;
   `content_type_for` already maps `.css` to `text/css`). Until
   then the drawer is hidden-safe: the `hidden` attribute keeps
   it off-screen and the page renders exactly as before (the
   hamburger does nothing, as it did before this round). The
   local static server proves the drawer works once served.
   No theme version bump is needed: parts/templates come from
   registry constants (always fresh) and the CSS is a new URL,
   not the versioned stylesheet.
2. **The worker must pass the request origin.** One line in the
   worker's `render_opts`
   (`crates/wordless-worker/src/routes.rs:622`, not this
   workstream's file): `request_base_url: Some(ctx.origin.clone())`
   — `Ctx.origin` already exists
   (`context.rs:65`, "Request origin (`scheme://host[:port]`)").
   Until then, staging share links stay relative (never
   localhost) instead of absolute staging-domain links. The
   render side is done and tested.
3. **Renaming the staging site is the user's call.** The stored
   `blogname` is `Wordless`; every theme-controlled surface
   already follows the option, so renaming it fixes `<title>`,
   `og:site_name`, JSON-LD and the logo alt at once. The
   `blogname` fallbacks that still say `"Wordless"`
   (`pages.rs:site_info`, `feeds.rs:site_name`,
   `wordless-seo-core/src/head.rs:build_page_seo`) fire only
   when the option is unset — worth a decision, but not changed
   here (outside the site_url wiring scope).
4. **`shownum` is still not honoured by the engine**
   (doc 11 §10, still open): the drawer Service list is clamped
   by CSS, not by the widget. If the owner reorders LinkList2 in
   the Layout editor, the drawer shows the wrong first 3. The
   proper fix is a `widgets.rs` read of `shownum` (not this
   workstream's file); the CSS rule says so and should be
   deleted when that lands.
5. **Drawer date omitted.** The original drawer shows today's
   date (`.tglhariini1`), but `inject_widget_areas` fills only
   the first `today-date` div (`widgets.rs:inject_one` replaces
   the first occurrence), and the framebar already shows the
   same date on every viewport. Filling a second date slot needs
   a `widgets.rs` change (e.g. a `today-date-drawer` fill).
6. **Framebar date format.** The replica renders
   "Saturday, December 5, 2026" (`today_human`); the original
   shows weekday + "5 Dec 2026" in two spans. Same information,
   different format. Changing `today_human` is outside this
   workstream's `pages.rs` scope (site_url wiring only).
7. **Breaking-news condition unchanged.** The original shows the
   breaking-news bar only on mobile post pages; the replica
   shows it on all pages (deliberate deviation blessed by the
   5 Dec verify pass). Not revisited.
8. **RSS still uses the placeholder.** `feeds::site_url`
   (`feeds.rs`, not this workstream's file) still returns the
   localhost default for the RSS `<link>`s when `siteurl` is
   unset. Same request-host fallback belongs there if the feed
   matters; the share-link fix does not cover it.
9. **Sibling failure in the render lib suite** (see
   Verification): `renders_azuranook_home_and_single_templates`
   fails on the new `parts/stories.html` reference until
   `AZURANOOK_THEME_FILES` is regenerated. Not this
   workstream's file; the integration pass (or the stories
   workstream) owns the regen.
