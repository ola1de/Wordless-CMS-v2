# 11 — Azuranook replica theme

The WORDLESS theme **azuranook** ("Azuranook") is a replica of a real
Blogger template: the theme running the live blog
https://myazuranook.blogspot.com/ ("Azura Nook", a Nigerian news blog —
tech, fashion, education, health, crypto, scholarships,
entertainment, sports, politics). The source file is
`~/workspace/user/files/theme-5761540174949754271_0_kki5.xml` (514 KB,
3,512 lines; a copy is the test fixture
`crates/wordless-blogger/tests/fixtures/azuranook.xml`).

Two artefacts come from that one file, and they are not the same
thing:

- **The bundled theme** `themes/azuranook/` — the curated replica:
  the template's chrome, skin and templates, hand-condensed, with
  every slot a widget area. Activate it and the site looks like the
  original.
- **The import** (`crates/wordless-blogger`) — importing the exact
  XML produces a theme with the same 23 sections, 46 widgets and skin
  (slug `azura-nook`, from the blog title "Azura Nook"). See §6 for
  what the importer can and cannot carry over.

## 1. What the template contains (verified from the file)

### Skin

- 155,929 chars of CSS, no `<Variable>` definitions at all: a CSS
  reset, body background `#f1f1f1`, text `#333`, base 14px, links
  `#21409A`, typeface Montserrat (Google Fonts woff2, latin 400/600/700)
  with Rubik (400/500, normal + italic) for some UI text.
- Palette by frequency: `#fff` 161, `#21409A` 116, `#000` 70,
  `#EF662F` 45 (label orange), `#8899A6`/`#253341` 40, `#e9ebee` 35,
  `#15202b` 30, `#ffd200` 25, `#007cbd` 20, `#e3f5fe` 20.
- Key measures: `#header` 90px, max-width 1044px, logo max 298px,
  header ad 728x90; navbars 42px, blue gradient `#21409A→#007cbd`,
  radius 4px (first: white bold links, hover `#FFD200`; second:
  `#f0f0f0`, black lowercase `#`-prefixed links); `#content-wrapper`
  max 1080px, `#main` 692px float left, `#sidebar-outer` 320px float
  right; post title 20px `#000` 600; post labels 12px `#EF662F` 600;
  post thumbnail 210x158 float left; running text fixed bottom, blue
  gradient, 12px white; footer max 1044px (footer1 25%, footer3 15%),
  social circles (facebook `#3b5998`, pinterest `#e60023`, twitter/X
  `#0f0f0f`, youtube `#d00000`).
- Night dark mode (`#15202b` background, `#253341` panels, `#3f7bbd`
  headings, `#8899a6` muted).
- `@media (max-width:768px)`: the framebar becomes a fixed 88px
  header, the logo is pinned, desktop navbars / top-popular /
  header-ads hide, the mobile label menu becomes a horizontal scroll
  row, columns stack.

### Sections and widgets (file order)

23 sections: custom-css, running-text, menu-mobile, side-mobile,
header-logo, header-ads, navbar-first, navbar-second, top-ads,
top-ads-mobile, top-popular, indeks, main, sidebar-desk, sidebar,
sidebar-post-desk, sidebar-post, populertab1/2/3, footer1, footer3,
breakingnews.

46 widgets, of which the ones that matter:

| Gadget | WORDLESS equivalent | Notes |
|---|---|---|
| Header1 | Header | Logo "Azura Nook Header.png", 550x98, displayUrl on blogger.googleusercontent.com. Title + logo + 550/98 carry over (see §6). |
| Blog1 (locked) | Blog posts | showLabels / showShareButtons / showAuthor / showTimestamp true; timestampLabel `MMM d, yyyy`; no postsPerPage. 73 includables incl. post, comments, comment-form, shareButtons, nextprev, breadcrumb, feedLinks, mobile-post, mobile-index-post, threaded_comments. |
| PopularPosts x5 | Popular posts | Trending x2, Most Popular Updates x2; week/month/year tabs with timeRange LAST_WEEK / LAST_MONTH / LAST_YEAR; counts 5 or 10. |
| Label x5 | Labels | Mobile, News Category, News Index, Most Popular Tags x2; selectedLabelsList e.g. Crypto, Educational, Fashion, Health & Fitness, Scholarships, Tech, Tips. |
| LinkList x3 | Link list | Service, Connect With Us, Services. The links **are** in the file as link-N/text-N pairs (the old doc 09 claim that they live only in Blogger settings is wrong for this file). |
| Image1 | Image | "Azura Nook | Eyes in the Sky", same logo URL, caption, link "/". |
| HTML x~27 | HTML / ad slot | Mostly "Iklan" (Indonesian for ads) ad placeholders; HTML77 notification ticker (fetches `/feeds/posts/default` JSONP); HTML17 breaking-news marquee of the latest 10 titles; HTML32 "Slider" is an empty ad comment — the slider headline "Latest Updates" is hard-coded template markup, not a gadget; HTML99 "Add CSS" (floating TOC sidebar CSS + Twitter→𝕏 icon replacement). |

878 template-language expressions (`b:if`, `b:loop`, `data:…`,
`expr:…`) — counted, never converted (§5).

The live blog (fetched 5 Dec 2026): the homepage stream shows a
label chip, title, date ("August 13, 2024") and a "Last Updated"
line; a post page shows a breadcrumb (Home › Entertainment › title),
Comment link, Share (Facebook/Twitter/WhatsApp), body, "Next
Article", labels, Share again, Comment section. Latest homepage post
at fetch time: "[Music] Olawande.Ft Scarlex Swiss X BlaqPelz - Eksu
Anthem", Entertainment, 13 Aug 2024.

### Real-file quirks

- The `<head>` tags are escaped as text (`&lt;head&gt;`); the meta
  tags inside are real elements, and `<b:skin>` /
  `<b:template-skin>` sit as direct children of `<html>`.
- The two literal `<title>` elements are "Page not found" and
  `<data:blog.pageName/>`. The blog title lives in the `og:title`
  meta ("Azura Nook"; og:description "Stay updated on tech, fashion,
  education, health, and more.", og:url https://www.azuranook.ng).

## 2. What was built

`themes/azuranook/` — `theme.json` (v3; palette Base `#F1F1F1`,
Surface `#FFFFFF`, Contrast `#333333`, Primary `#21409A`,
Secondary `#007CBD`, Accent `#EF662F`, Muted `#8899A6`;
contentSize 692px, wideSize 1080px; regions header
`[logo, menu, search, header-ad]`, footer `[menu, about,
copyright]`, sidebar `[widgets, newsletter]`, after-content `[share,
related, author]`; layouts azuranook-home / single-post / page /
landing / search / not-found / product / course / exam / profile;
customizer with journal-style keys plus `dark_mode_toggle`,
`breaking_news`, `top_popular` booleans), `style.css` (~25 KB,
condensed deduplicated replica), `templates/` (16: home, index,
archive, single, page, page-landing, search, 404, product, course,
exam, profile, membership, newsletter, form, event),
`parts/header.html` + `parts/footer.html`, `assets/` (see §7),
`README.md`.

The theme is seeded as a built-in via the registry
(`crates/wordless-themes/src/registry.rs`), so the ThemeEditor's
server-side preview token can render it once activated. It is
deliberately **not** in the golden test's `SHIPPED_THEMES` list.

### Editability

Nothing is hard-coded and unchangeable: every header/footer/logo/ad
slot is a `data-wl-widget-area` the Layout editor fills from the
layout document. The logo is the Header widget's image — swappable
(upload/URL) in the customiser / editor; a fresh activation shows
the site title until a logo is set, or the imported layout's Header
widget (which carries the self-hosted logo, §7). Templates are plain
HTML with block comments inline — no `wp:group` wrapper around
literal chrome, because the renderer renders a group's blocks first
and its literal HTML after them, which would reorder the header.

## 3. Replica closeness and honest gaps

Close: layout (framebar, two navbars, running-text bar, header ad,
top-popular strip, 692/320 columns, footer areas), skin (same
palette, measures, Montserrat, post item order label → title → date
→ thumbnail → excerpt, single-post order label → title → date →
author → body → labels → share → next/prev → related → comments),
widgets (all 46 mapped; 41 supported, 5 partial, 0 placeholder,
0 passthrough on import).

Substitutions — what the original does with Google/Blogger that
WORDLESS does natively instead:

| Original behaviour | Replica |
|---|---|
| Running-text / breaking-news tickers: jQuery + Blogger feed JSONP (`/feeds/posts/default`) + marquee | Server-rendered recent-post lists in the same bars. Same bar, same headlines, no script. |
| Dark-mode toggle: JavaScript switching a `Night` class | CSS-only: `:is(body.Night, body:has(#modedark:checked))`. The renderer strips `<script>` tags, so the original's JS toggle cannot run. |
| "Slider" gadget | Not a carousel: the gadget is an empty ad comment. The slider area is the static "Latest Updates" headline over the post stream plus the PopularPosts1 Trending strip. No new carousel widget kind was invented. |
| Font Awesome 4.7 icon font (bootstrapcdn) | Inline SVG icons throughout. No icon font, no CDN. |
| Blogger comments (incl. IntenseDebate wrapper script) | WORDLESS `wp:post-comments` (the site's own comments). |
| Follower counts, Google Followers, FollowByEmail | Follow-links widget without a count; the Google data cannot move. |
| AdSense (`pagead2.googlesyndication.com`) | House ad slots (`data-wl-widget-area="header-ad"`, `top-ads`). The AdSense client/slot IDs are kept for export. |
| Google Custom Search, Translate, NewsBar, Google+ gadgets | Site search / nothing / nothing. Kept as passthrough gadgets for export. |
| Post thumbnails (`no_thumb` fallback on blogger.googleusercontent.com) | `wp:post-featured-image` renders nothing until a featured image is assigned (one warning, not an error). No placeholder is fetched. |

Gaps that remain gaps (not papered over):

- The 878 Blogger expressions are not converted. A template whose
  look depends on `b:if` conditions (e.g. a different header on the
  home page vs. a post page) looks the same on every page until the
  owner adjusts the WORDLESS templates. The generated templates say
  so in a comment.
- The skin's non-latin font subsets are dropped on import (§7) —
  text outside latin falls back to the next family in the stack.
- "Last Updated" (post_modified) is not rendered: the renderer has
  the field, the single template does not show it yet.
- The framebar's date slot (`.tglhariini`, "today's date" in the
  original) is an empty widget area — WORDLESS has no date block.
  The owner can put a Text widget there.
- The navbar/ticker keep the original's blue `linear-gradient` —
  a deliberate deviation from the token rules (no gradients),
  documented as replica fidelity.
- Slug difference, not a bug: the import slug is `azura-nook`
  (from og:title "Azura Nook") while the curated bundled theme is
  named `azuranook`.

## 4. Renderer notes (found while building)

- A `wp:query` block used to drop every child that was not
  `wp:post-template` — so `wp:query-pagination` inside a query never
  rendered. Fixed in `crates/wordless-render/src/templates.rs`: the
  query renders its post-template per post, then its other children
  once, after the list. This fixes pagination for every theme, not
  just Azuranook.
- `wp:post-featured-image` renders nothing (and one warning) until
  featured images are assigned.

## 5. Importer deltas (what the real file forced)

In `crates/wordless-blogger` (`parse.rs`, `model.rs`, `mapping.rs`,
`export.rs`, `import.rs`, new `selfhost.rs`) and the client mirror
`admin/src/lib/bloggerXml.ts`:

- `b:skin` / `b:template-skin` are found **anywhere** in the tree
  (recursive search), not only under `<head>` — the real file has
  its `<head>` escaped as text and the skin as a direct child of
  `<html>`. A head-only lookup loses the whole skin.
- Blog title: `og:title` meta content wins; else the first literal
  `<title>` with no `data:` in it. (`titleFromOgTitle` recorded in
  theme.json blogger metadata.)
- Setting translations added: Header `displayUrl→imageUrl`,
  `displayWidth→logoWidth`, `displayHeight→logoHeight`; Image
  `displayUrl→imageUrl`, `link→linkUrl`; Blog
  `timestampLabel→dateFormat`; LinkList `link-N/text-N` pairs folded
  into the editor `links` value ("title, url" per line, sorted by N)
  and expanded back on export.
- Montserrat detection: a skin containing "Montserrat" sets the
  theme.json base font to `'Montserrat', arial, sans-serif`.
- Generated templates: home loop (label chip, title, date, featured
  image, excerpt, pagination), single (label, title, date, author,
  content, tags, share, navigation, related, comments).
- The client mirror (`bloggerXml.ts`) carries the same three fixes
  (skin anywhere, og:title fallback, setting translations + LinkList
  folding + export expansion) plus the logo rewrite and a warning
  for any other remote image URL.

What the importer still cannot carry over: the 878 expressions
(§3); anything that lives only in Blogger's settings (follower
lists, the featured post choice, a BlogList's followed blogs);
Google services (§3); the `<b:template-skin>` block (reported, not
imported); non-latin font subsets and Font Awesome (§7).

## 6. Doc 09 corrections

The Azuranook file contradicts two rows of
`docs/v3/09-blogger-compatibility.md` §3 / §5.2, which were written
for the usual case where the data lives in Blogger's settings:

- **Header**: the logo image **does** carry over when the template
  file writes `displayUrl` — this file does, so the header logo
  comes over as the header widget's logo image. When a template has
  no `displayUrl`, the old note still holds.
- **LinkList**: the links **do** carry over when the template file
  writes them as `link-N/text-N` pairs — this file does, so its
  Service, Services and Connect With Us links come over. When a
  template keeps its links in Blogger's settings instead, they do
  not come over.
- The escaped-`<head>` / `og:title` real-file finding is now in §5
  alongside the other parse findings.

The mapping notes in `mapping.rs` and `bloggerXml.ts` carry the same
corrected wording, so the code, the client mirror and the doc agree.

## 7. Self-hosting (Dec 2026 standing rule)

**Rule:** anything the replica would otherwise pull from a third
party is downloaded once and served by WORDLESS itself, so the site
does not depend on or track users to third parties. Only assets
that belong to the user's own blog/template or are freely licensed
were downloaded — nothing copyrighted, no third-party proprietary
script.

### Downloaded and self-hosted

All files live once under `themes/azuranook/assets/` and are served
from WORDLESS at `/assets/<path>` (see below):

| File | Source | Licence / ownership | Bytes |
|---|---|---|---|
| `assets/fonts/montserrat-latin-400.woff2` | fonts.gstatic.com (Montserrat v14, latin) | SIL Open Font License | 19,172 |
| `assets/fonts/montserrat-latin-600.woff2` | fonts.gstatic.com (Montserrat v14, latin) | SIL OFL | 19,264 |
| `assets/fonts/montserrat-latin-700.woff2` | fonts.gstatic.com (Montserrat v14, latin) | SIL OFL | 19,480 |
| `assets/fonts/rubik-latin-400.woff2` | fonts.gstatic.com (Rubik v9, latin) | SIL OFL | 22,656 |
| `assets/fonts/rubik-latin-500.woff2` | fonts.gstatic.com (Rubik v9, latin) | SIL OFL | 23,172 |
| `assets/fonts/rubik-italic-latin-400.woff2` | fonts.gstatic.com (Rubik v9, latin italic) | SIL OFL | 23,416 |
| `assets/fonts/rubik-italic-latin-500.woff2` | fonts.gstatic.com (Rubik v9, latin italic) | SIL OFL | 23,788 |
| `assets/images/azura-nook-header.png` | blogger.googleusercontent.com (the blog's own header logo, 550x98) | The blog's own asset | 19,082 |

Verified on download: every woff2 file starts with the `wOF2`
magic; the PNG is 550x98 and renders as the "Azuranook"
blue-to-red gradient wordmark.

### Replaced locally (no download — the original cannot be re-hosted)

- **Font Awesome 4.7** (bootstrapcdn, icon font): replaced by
  inline SVG icons. The `@font-face` block is dropped on import.
- **AdSense** (`pagead2.googlesyndication.com/pagead/js/adsbygoogle.js`):
  proprietary third-party script — replaced by house ad slots. The
  client/slot IDs are kept for export.
- **IntenseDebate comment wrapper** (`intensedebate.com` script):
  replaced by WORDLESS comments.
- **Blogger feed JSONP** (`/feeds/posts/default`): replaced by
  server-rendered recent-post lists.
- **Non-latin font subsets** (Montserrat/Rubik cyrillic, greek,
  vietnamese, hebrew, latin-ext — 24 `@font-face` blocks): dropped
  on import; the browser falls back to the next family in the stack
  for those codepoints. Downloading every subset would have meant
  24 more files for text this English-language blog never renders.
- **Post `no_thumb` fallback** (blogger.googleusercontent.com):
  not replicated at all — no thumbnail is shown until a featured
  image is assigned, and no request is made.

### How it is served

- **Bundled theme:** the files are embedded in
  `crates/wordless-themes/src/registry.rs`
  (`AZURANOOK_THEME_ASSETS`, `include_bytes!`) and served by the
  Worker route `GET /assets/:dir/:file` and `GET /assets/:file`
  (`crates/wordless-worker/src/routes.rs`), which resolves them
  through `wordless_themes::get_active_theme_asset` — built-in
  assets from the embedded constants, any other theme's assets from
  R2 under `themes/<slug>/assets/…` (where uploaded theme ZIPs store
  theirs). Public, like `/theme.css`; `Cache-Control: public,
  max-age=31536000, immutable`. Only media/font extensions serve
  (`.png .jpg .jpeg .gif .svg .webp .woff .woff2 .ttf .otf`) —
  `style.css`, `theme.json`, templates and PHP never serve from this
  route, and `..` / dotted / empty segments 404.
- **Imported theme:** `crates/wordless-blogger/src/selfhost.rs`
  rewrites the skin's CSS at import time — the 7 latin font URLs
  become `/assets/fonts/…`, the other 25 `@font-face` blocks are
  dropped, any other external `url(…)` becomes `none` — and the
  used font files plus the logo ship with the generated theme in
  `BloggerImport.assets`. The Header/Image logo URL is rewritten to
  `/assets/images/azura-nook-header.png` when it is the known
  Azuranook logo; any other remote image is reported, not kept
  silently (`ImportReport.external_assets_remaining`). The same logo
  rule is mirrored in `admin/src/lib/bloggerXml.ts`.
- **Export back to Blogger** reverses the self-hosting
  (`export.rs`): `/assets/fonts/…` becomes the original Google
  Fonts URL again and the logo becomes its Blogger URL, so the XML
  still works on Blogger. The font files themselves live in the
  WORDLESS theme, not in the XML — same as the generated block
  templates, which also do not export.

### Final external-request list (target: zero)

Rendered Azuranook home + single pages, plus the served
stylesheet, were audited (render test
`renders_azuranook_home_and_single_templates` asserts this):

| URL the page requests | Verdict |
|---|---|
| `/assets/fonts/montserrat-latin-*.woff2` (3) | Served by WORDLESS (`/assets/` route). Was fonts.gstatic.com. |
| `/assets/images/azura-nook-header.png` (when the Header widget has the logo) | Served by WORDLESS. Was blogger.googleusercontent.com. |
| Share links (Facebook/Twitter/WhatsApp) | Plain `<a href>` links — fetched only if the reader clicks. Not a page request. |
| "Connect With Us" social links (facebook, instagram, twitter, youtube, tiktok, pinterest, linkedin) | Plain `<a href>` links — fetched only if the reader clicks. |
| `https://schemas.wp.org/wp/6.7/theme.json` | The `$schema` string in theme.json. Never fetched by a browser. |
| `https://myazuranook.blogspot.com/`, `https://github.com/ola1de/Wordless-CMS`, `https://opensource.org/licenses/MIT` | Words in the style.css header comment. Never fetched. |
| Google Fonts, bootstrapcdn, googlesyndication, intensedebate, blogger.googleusercontent.com | **Gone.** Zero third-party requests in normal use. |

The same check was run over the other seven bundled themes
(wordless-default, campus, storefront, community, journal,
portfolio, blank-canvas): their only `https://` strings are the
same style.css header-comment URLs (GitHub, MIT licence). No
fetched external asset in any of them.

### What is still open

- The `/assets/` route has no end-to-end dispatch test yet: the
  worker test harness has no store and its stub DB cannot seed
  themes, so the lookup is covered at the `wordless-themes` level
  (`azuranook_self_hosted_assets_serve_from_the_active_theme`)
  and the route itself is a thin wrapper (param → lookup → 200/404
  + cache header). A live check belongs to the visual-comparison
  pass, which should load a page with the theme active and confirm
  the fonts arrive from `/assets/` with 200s.
- A theme asset is only served for the **active** theme, like
  `/theme.css`. Preview tokens (`?wl_preview=…`) are accepted and
  ignored on the route: preview applies to the active theme only,
  and variations never change asset files.

## 8. Tests

| Suite | Count | Notes |
|---|---|---|
| `wordless-blogger` lib | 24 | incl. new `selfhost` tests (rewrite/drop, table round-trip) |
| `wordless-blogger` azuranook integration | 4 | real file: parse, import (incl. self-hosting assertions), templates, export round-trip |
| `wordless-blogger` import/export | 7 | |
| `wordless-themes` lib | 82 | incl. Azuranook parse + self-hosted-asset tests; the parallel de-genericise work's version expectations now pass too |
| `wordless-render` templates | 8 | incl. Azuranook home+single render + self-hosting audit |
| admin vitest `bloggerXml.test.ts` | 10 | incl. Azuranook-shaped file + logo rewrite tests |
| `cargo test --workspace --lib` | **1008 passed, 0 failed** | Baseline 994; +14 from this work and the parallel agent's |
| golden (`tests/golden/run.mjs`) | **337 passed, 0 failed** (5 golden sites) | Baseline 308; Azuranook deliberately not in `SHIPPED_THEMES` |
| admin vitest (full) | **171 passed, 0 failed** (19 files) | Baseline 165 |

All verified 5 Dec 2026 after the final edits. No failures anywhere
in the workspace at the time of writing — the parallel
de-genericise agent's version-expectation failures in
wordless-themes (wordless-default 0.9.0, campus 0.3.0, journal
0.2.0) were fixed by them, and the registry entries their rewrite
had dropped (page-landing in all 7 default theme lists, suite
templates in campus/storefront/community) were restored by them and
are now protected by the extended `scripts/regen-theme-files.py`
(see §9).

## 9. Files written

- `themes/azuranook/` — theme.json, style.css, templates/ (16),
  parts/header.html, parts/footer.html, assets/fonts/ (7 woff2),
  assets/images/azura-nook-header.png, README.md.
- `crates/wordless-blogger/src/selfhost.rs` — font/logo tables,
  skin rewrite, tests.
- `crates/wordless-blogger/src/import.rs` — self-hosting in the
  import flow, `BloggerImport.assets`,
  `ImportReport.self_hosted_assets` /
  `external_assets_remaining`, logo rewrite, external-URL scan.
- `crates/wordless-blogger/src/export.rs` — reverse rewrites on
  export (fonts + logo back to their Blogger URLs).
- `crates/wordless-blogger/src/lib.rs` — `selfhost` module export.
- `crates/wordless-blogger/tests/azuranook.rs` — self-hosting
  assertions + export-reverse assertions.
- `crates/wordless-blogger/tests/fixtures/azuranook.xml` — the exact
  uploaded XML.
- `crates/wordless-themes/src/registry.rs` — Azuranook seed,
  `AZURANOOK_THEME_ASSETS`, `get_active_theme_asset` /
  `ThemeAsset` / `THEME_ASSET_EXTENSIONS`, tests.
- `crates/wordless-themes/src/lib.rs` — asset exports.
- `crates/wordless-worker/src/routes.rs` — `GET /assets/:dir/:file`
  and `GET /assets/:file`.
- `crates/wordless-render/src/templates.rs` — query-pagination fix
  (§4) + Azuranook render test + self-hosting audit.
- `admin/src/lib/bloggerXml.ts` — skin-anywhere, og:title fallback,
  setting translations, LinkList folding/export, logo rewrite,
  remote-image warning.
- `admin/src/lib/bloggerXml.test.ts` — Azuranook-shaped fixture
  tests + logo tests.
- `scripts/regen-theme-files.py` — full `TEMPLATE_ORDER`
  (page-landing + suite templates; a regen used to silently drop
  them) + `AZURANOOK_THEME_ASSETS` regeneration.
- `docs/v3/11-azuranook-replica.md` — this file.
- `docs/v3/09-blogger-compatibility.md` — Header/LinkList rows and
  §5.2 corrected for file-carried data; escaped-head/og:title
  finding added.

Notes for the next agent (visual screenshot comparison): the theme
is switchable in the preview data (seeded built-in; activate
`azuranook` and the preview token renders it). With the theme
active, confirm the fonts arrive from `/assets/fonts/…` with 200s
and no request leaves the site's own origin.
