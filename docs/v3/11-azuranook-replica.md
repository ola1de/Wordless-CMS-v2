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
`layout.json` (the theme's default widget configuration — the
original template's 23 sections / 46 widgets, generated from the
file by `wordless-blogger`'s `dump_azuranook_layout` example; see
§5 below), `README.md`.

The theme is seeded as a built-in via the registry
(`crates/wordless-themes/src/registry.rs`), so the ThemeEditor's
server-side preview token can render it once activated. It is
deliberately **not** in the golden test's `SHIPPED_THEMES` list.

### Editability

Nothing is hard-coded and unchangeable: every header/footer/logo/ad
slot is a `data-wl-widget-area` the Layout editor fills from the
layout document. The logo is the Header widget's image — swappable
(upload/URL) in the customiser / editor; a fresh activation renders
the theme's shipped `layout.json` (navbars, sidebar gadgets,
tickers, footer columns and the Header logo, §5), so it looks like
the live blog out of the box, and every widget stays
editable/movable in the Layout editor afterwards. The worker loads
the site's saved `wl_layout_document` option first and falls back
to the theme's shipped default (`theme_default_layout_json`); the
Layout editor does the same for its starting document
(`GET /api/themes/default-layout`). Templates are plain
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
| "Slider" gadget | The gadget is an empty ad comment, so the replica correctly mirrors the file — but the live blog visibly has a large featured-image slider + "More Updates" strip. The home template carries a WORDLESS-native `hero-slider` block (first 5 of the site's latest featured posts, CSS scroll-snap, no third-party script), and the seeded Trending widget (PopularPosts1) under the navbars is the strip. **The slider is derived from live behaviour, not the XML file.** |
| Font Awesome 4.7 icon font (bootstrapcdn) | Inline SVG icons throughout. No icon font, no CDN. |
| Blogger comments (incl. IntenseDebate wrapper script) | WORDLESS `wp:post-comments` (the site's own comments). |
| Follower counts, Google Followers, FollowByEmail | Follow-links widget without a count; the Google data cannot move. |
| AdSense (`pagead2.googlesyndication.com`) | House ad slots (`data-wl-widget-area="header-ad"`, `top-ads`). The AdSense client/slot IDs are kept for export. |
| Google Custom Search, Translate, NewsBar, Google+ gadgets | Site search / nothing / nothing. Kept as passthrough gadgets for export. |
| Post thumbnails (`no_thumb` fallback on blogger.googleusercontent.com) | `wp:post-featured-image` renders the post's assigned featured image — 210×158, alternating sides on home cards, full width on the single post. No placeholder is fetched when none is assigned. |

Gaps closed by the 5 Dec 2026 verification pass (all verified in
§8's tests):

- **Label chips on home cards** — the home list used to call
  `to_template_post` with `include_terms=false` while only the
  single path passed `true`; the home path now passes `true`, and a
  regression test goes through the real `render_home` path with a
  categorised post (the old hand-built-fixture test could not catch
  it). Label archives resolve too: `/search/label/<label>` maps to
  the category of that (slugified) name — in BOTH resolvers: the
  render crate's `resolve_path` and the CMS crate's
  (`wordless-cms/src/permalinks.rs`), which is the one the worker's
  public GET actually goes through. The first live check 404'd on
  the label URL because only the render side had the alias; the CMS
  side was added after that and verified live.
- **Human dates** — post cards and single posts render "August 13,
  2024" (never ISO), the single byline adds the relative age
  ("2 years ago", `post-meta {"relative":true}`), and a "Last
  Updated" line renders when the modified date differs from the
  published date (post-date appends it as plain text; post-meta as
  a `<time>` element). The single byline is the live "Admin + date"
  line (`post-meta {"fields":"author,date,updated,comments"}` — no
  reading time); the author box stays as a separate element below
  the body.
- **Single-post presentation** — title blue (`#21409A`) and
  centred; top share row (Facebook / X / WhatsApp only, compact,
  no Telegram) with a "Comment" pill; navigation labelled "Next
  Article" / "Previous Article"; bottom labels are the category
  pill; "See also" related box. The renderer no longer prepends its
  SEO breadcrumbs above the framebar when a template renders its
  own (only Azuranook's single does so far).
- **Seeded widgets** — a fresh activation renders `layout.json`
  (see §2): navbar links from the file's Label2/Label4/Label7,
  sidebar gadgets (Most Popular Tags, Trending, Educational, Health
  & Fitness, Sponsored, …), running-text and breaking-news tickers
  (server-rendered from the site's latest posts — the original
  jQuery JSONP is never emitted), footer columns (logo + "Connect
  With Us" social links with inline SVG marks, Services), and the
  Header widget wired to the self-hosted logo PNG. "Popular" lists
  are newest-first — an acknowledged approximation, since the render
  path has no view counts without the Analytics plugin.
- **Widget-area names match the layout document's section ids**
  (`header-logo`, `header-ads`, `sidebar`, `populertab1`) — the
  template used `logo` / `header-ad` / `widgets` / `populer`
  before, so those sections never rendered. The home multitab area
  shows the `populertab1` week tab; the month/year sections stay in
  the layout document for the Layout editor. The `side-mobile`
  section has no template area and stays editor-only.
- **Mobile** — on mobile the logo is `position:fixed`, so `#header`
  rendered as an empty white block under the framebar; it is now
  collapsed (height 0, padding 0) on ≤768px. The seeded Label7
  widget fills the `#menu-mobile` label scroll-row.
- **Rubik removed** — the 4 Rubik woff2 files are deleted (the
  theme never names Rubik; see §7). Only the 3 Montserrat faces
  ship. The importer drops Rubik `@font-face` blocks now too
  (`SELF_HOSTED_FONTS` no longer lists them).
- **Version 0.2.0** — the theme version was bumped 0.1.0 → 0.2.0
  because built-in theme rows are refreshed only when the bundled
  version is newer (`ensure_builtin_theme`): without the bump, an
  existing install keeps the OLD `stylesheet` snapshot in
  `wl_themes` even after the code deploys — the CSS fixes (blue
  title, slider, mobile header collapse) would never arrive. The
  templates always come from the registry constants, so they were
  never stale; only the stylesheet was. Verified live: the served
  `/theme.css` went from the stale 32,248-byte 0.1.0 copy to the
  fresh 36,309-byte 0.2.0 copy after the bump.

Gaps that remain gaps (not papered over):

- The 878 Blogger expressions are not converted. A template whose
  look depends on `b:if` conditions (e.g. a different header on the
  home page vs. a post page) looks the same on every page until the
  owner adjusts the WORDLESS templates. The generated templates say
  so in a comment.
- The skin's non-latin font subsets are dropped on import (§7) —
  text outside latin falls back to the next family in the stack.
- The framebar's date slot (`.tglhariini`, "today's date" in the
  original) has no widget in the file, so the renderer fills it
  with today's date server-side ("Friday, December 5, 2026") when
  no layout document provides the slot.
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
| `assets/images/azura-nook-header.png` | blogger.googleusercontent.com (the blog's own header logo, 550x98) | The blog's own asset | 19,178 |

Rubik was downloaded too (4 files, 22,656–23,788 bytes), but the
theme never names it — "Rubik" appears 0 times in
style.css/theme.json/templates — so the files were removed 5 Dec
2026 and their registry entries deleted. Only the 3 Montserrat
faces ship.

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
  rewrites the skin's CSS at import time — the 3 latin font URLs
  become `/assets/fonts/…`, the other 29 `@font-face` blocks are
  dropped (25 non-latin subsets plus Rubik's 4 latin blocks — the
  theme never names Rubik), any other external `url(…)` becomes
  `none` — and the used font files plus the logo ship with the
  generated theme in `BloggerImport.assets`. The Header/Image logo URL is rewritten to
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
| `wordless-themes` lib | 83 | incl. Azuranook parse + self-hosted-asset tests + default-layout test; the parallel de-genericise work's version expectations now pass too |
| `wordless-render` lib | 68 | incl. Azuranook home+single render + self-hosting audit, home label-chip / featured-image / seeded-widget regression tests, label-archive resolution, and the §10 fix-pass tests (excerpt truncation, featured-image fallback, hero + More Updates, category sections, numbered popular + stars, lead-photo dedupe, live-seed render) |
| `wordless-render` templates | 8 | (counted inside the 52 above) incl. Azuranook home+single render + self-hosting audit |
| admin vitest `bloggerXml.test.ts` | 10 | incl. Azuranook-shaped file + logo rewrite tests |
| `cargo test --workspace --lib` | **1028 passed, 0 failed** | Baseline 1008; +4 from the verification-pass fixes (render home label-chip / featured-image / seeded-widget / label-archive tests, themes default-layout test) and the Rubik removal (blogger counts adjusted); +16 from the §10 fix pass (render 52 → 68) |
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
  parts/header.html, parts/footer.html, assets/fonts/ (3 woff2),
  assets/images/azura-nook-header.png, `layout.json` (23 sections /
  46 widgets, generated from the template file), README.md.
- `crates/wordless-render/src/widgets.rs` — widget-area renderer
  (`render_widget_areas`, `inject_widget_areas`): header/labels/
  popular-posts/link-list/html/image/text widgets, server-side
  tickers, Font Awesome → inline SVG, framebar date slot.
- `crates/wordless-render/src/pages.rs` — human dates
  (`format_date`, `format_relative_date`, `today_human`), label
  chips on every list path, featured-image resolution
  (`_thumbnail_id` → `/media/<key>`), `/search/label/<label>`
  resolution, `RenderOptions.layout_document`, breadcrumb
  suppression when a template renders its own.
- `crates/wordless-render/src/templates.rs` — `hero-slider` block,
  `post-meta` `relative` + `fields` attrs, `post-share`
  `networks` + `compact` attrs, `post-navigation`
  `olderLabel`/`newerLabel`, human dates + "Last Updated" in
  `post-date`/`post-meta`/`post-related`, featured-image block.
- `crates/wordless-blogger/examples/dump_azuranook_layout.rs` —
  generates `layout.json` from the fixture XML.
- `crates/wordless-themes/src/registry.rs` — Rubik entries removed,
  `AZURANOOK_DEFAULT_LAYOUT_JSON` + `theme_default_layout_json`,
  area-name test updates, default-layout test.
- `crates/wordless-themes/src/lib.rs` — default-layout exports.
- `crates/wordless-worker/src/routes.rs` — `load_layout_document`
  (saved option, else theme default) wired into `render_opts`,
  `GET /api/themes/default-layout`.
- `admin/src/lib/api.ts` — `api.getDefaultLayout()`.
- `admin/src/pages/LayoutEditor.tsx` — theme default as the
  starting document when no layout is saved yet.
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

## 10. Fix pass — 16 findings from the live comparison (5 Dec 2026, evening)

The user activated Azuranook on staging and judged it disorganised
and unlike the live blog. A live visual comparison (desktop 1920px,
~22:00 WAT, real blog vs staging) produced 16 itemised findings;
all were fixed locally the same evening (theme agent + engine agent
in parallel, then a verification pass). Nothing in this section was
pushed yet — the push needs the user's approval.

### What changed

- **Home list:** no excerpt/body anywhere on the homepage
  (excerpt block removed from `home.html`; engine truncates any
  excerpt to max 25 words / 160 chars everywhere else).
- **Featured image:** `post-featured-image` falls back to the first
  `<img>` in the post body when no `_thumbnail_id` exists, and the
  figure is never empty; a duplicate lead photo is stripped from
  the body (see below).
- **Hero:** rebuilt — `<section class="az-hero">` with red/white
  `LATEST UPDATES` badge, blue category strip, white title over the
  photo, 5 dots, prev/next chevrons, and a blue `More Updates`
  strip with bullet headlines; slides are the first 5 posts *with*
  an image, never an empty track.
- **Tickers:** header ticker is a blue-gradient pill with a yellow
  bell icon; breaking-news is an in-flow bar — the fixed blue bar
  pinned to the bottom of the viewport is gone.
- **Navbars (curated, not from the file):** navbar-first is
  `leadLink "Latest Update, /"` + `Crypto,Fashion,Tech`; the
  second bar is `Tips` + `#crypto #educational #fashion #tech`
  (`hashtag: true`). The live blog's lists differ from the template
  file's Label2/Label4 lists — curation wins; recorded in the
  theme README. Engine added `leadLink` and `hashtag` support to
  the labels widget.
- **Header:** exactly 90px, logo directly above the blue nav.
  Top bar rebuilt: hamburger, search button, red bold HOME with
  home icon, date, bell "Latest" + star "Most Popular" links,
  search box (`/search`, "Search Box" placeholder, × close).
- **Headings:** exactly one "Latest Update — View More" heading,
  below the hero; no heading above the hero, no stray text-only
  title.
- **Latest list:** thumbnails on every item (first item featured:
  large title left, 300×225 thumb right; rest 210×158 left),
  orange label above title, grey `Category | date (relative)` meta.
- **Sidebar:** an HTML widget whose plain-word content names an
  existing category now renders that category's posts (up to 5,
  thumbnails, `Go to X →`; `More →` on the first Fashion/Tech/
  Crypto item) — never another category's posts. "Iklan" slot
  headings restored (plain-word content on the ad widgets).
- **Tags:** exactly 4 — `Fashion,Crypto,Tech,Educational` — one
  tight horizontal row.
- **Popular:** numbered `<ol class="az-popular">` items with
  thumbnails and `★★★★★`; "Popular this week" renamed to
  "Most Popular Updates" (the extra section is gone).
- **Icons:** all inline SVG, no emoji, no font CDN — home, bell,
  star, magnifiers, ×, ticker bell, Tips icon + 5px red dot, hero
  dots/arrows/badge, → links, stars, person + verified check next
  to "Admin", comment icon in the grey pill, `SHARE` heading with
  icon-only circular share buttons, drop cap (`az-first-para`),
  chevron back-to-top, `•` before footer Services links, floating
  dismissible "Latest updates — UPDATE ×" card over the single
  title.
- **Footer:** LinkList3 cut to exactly 5 social links, LinkList1
  to exactly 3 Services links; all `wp:site-title` fallbacks
  removed from header and footer; copy line is the literal
  `Copyright ©2026 My Azura Nook`; dark-navy footer, 5 coloured
  social circles, bulleted Services; no "Wordless" branding
  anywhere.
- **Single:** breadcrumb home icon + first category only
  (`post-terms limit="1"`); long byline (`post-meta
  format="long"`: orange "Admin" + icons, `Thursday, August 1,
  2024 | August 01, 2024`); share rows with `SHARE` heading;
  author box removed; second `post-related` block ("Related
  Updates", up to 6 with thumbnails — `render_single` now supplies
  7 / `take(6)`); comments form reordered in both the themed block
  and the unthemed `comments_html` fallback (textarea first, then
  Name/Email, "Submit Comment"); M2 fallback lists also use
  `short_excerpt()`.
- **Lead-photo dedupe:** when `post-featured-image` renders, the
  same image is stripped from the post body — matched by exact
  src, size-segment-free URL, or filename after a Blogger size
  segment (`…/s2048/photo.jpg` ≡ `…/w400-h225-p-k-no-nu/photo.jpg`
  ≡ `…/photo.jpg`); only the first body image, only on a match,
  empty wrappers go with it. Stateful (`RenderState` records the
  emitted figure) so themes that render `post-content` alone keep
  their lead image. Regression test
  `post_featured_image_not_duplicated_in_body` covers both the
  `_thumbnail_id` path and the fallback path.
- **Version:** 0.2.0 → 0.3.0 (fix pass) → 0.3.1 (verification
  touch-ups: double-hash `::before` removed, Tips made a real
  link with the live blog's exact red-dot values, footer "Connect
  With Us" h2 hidden, mobile overflow fixed — framebar
  `box-sizing`, menu margin, related-item `box-sizing` — mobile
  "Label Mobile" heading hidden, first-card 2-column grid).

### Verification (seeded render)

Local worker seeded with **29 real posts from the live Blogger
feed**, rendered at 1920px desktop and true-390px mobile (CDP
emulation). Full evidence:
`docs/v3/11-azuranook-replica-verify.md`. Result: **14 of 16
checklist items pass**; mobile scroll width exactly 390 (was 426);
zero third-party requests on home + single. Tests at the time:
`cargo test --workspace --lib` **1028 passed, 0 failed** (render
68, themes 83); golden **337 passed, 0 failed**.

The two non-passes:

- **Item 2 (fixed after the check):** the duplicate lead photo —
  fixed by the dedupe above and covered by its regression test, so
  the checklist is effectively 15/16 with the dedupe in.
- **Item 10 (correct behaviour, not a bug):** Scholarships and
  Health & Fitness render heading-only because no such posts exist
  in the live feed, and the renderer deliberately never leaks
  another category's posts (pinned by
  `category_sections_filter_and_never_leak`). They fill once posts
  in those categories exist.

### Still open — stated plainly

- **Saved layout on staging will NOT pick up the new
  `layout.json` seed.** `load_layout_document`
  (`crates/wordless-worker/src/routes.rs`) returns the saved
  `wl_layout_document` verbatim whenever it parses; the theme
  default applies only when no saved document exists, and the
  theme-row version refresh updates `theme_json`/stylesheet only.
  `LayoutDocument` has no version/theme stamp. Remedy on staging:
  delete/reset the saved layout option so the shipped default
  applies (or add stamping + refresh — a schema + worker change
  needing a decision). Until that happens, the nav curation, the
  4-tag list and the footer cleanup will NOT show on staging even
  after this push deploys.
- `shownum` is not honoured by the engine (no `shownum` read in
  `widgets.rs`) — the footer de-duplication works only because
  `layout.json` was cleaned.
- The ticker pill has no marquee animation (CSS-only; no JS in
  rendered output) — it shows the first headlines with ellipsis.
- `format="long"` byline renders author + date only; the relative
  age, "Last Updated" and comment count are dropped from the
  byline (home cards still show Last Updated via post-date).
- Category sections show heading-only until matching
  categories/posts exist in the DB (see item 10 above).
- Search toggle and notification dismiss are CSS checkbox
  toggles (no JS in rendered output).

## 11. Round 2 — dark mode, header/footer, search, category, stories (6 Dec 2026, integration pass)

Five parallel workstreams, each with its own notes in
`docs/v3/azuranook-r2/` (`dark-mode.md`, `header-footer.md`,
`search.md`, `category.md`, `stories.md`). This section is the
integration record: what got wired together, the decisions, the
verification, and what is still open. **Version: 0.3.1 → 0.3.2**
(registry const + `style.css` header + registry test), so
installs refresh the stylesheet. Local only; production
untouched; no push yet — this section is the push-approval
record.

### What changed

**Stories.** `pub mod stories;` in `wordless-render/src/lib.rs`;
a `"stories"` arm in `templates.rs` next to `"hero-slider"`
calling `render_stories_for_posts(&ctx.posts)`; `parts/stories.html`
added to `files_for` in `scripts/regen-theme-files.py` (the next
regen would otherwise have dropped it); `assets/stories.css`
concatenated into the served `/theme.css`; `assets/stories.js`
appended to `CLIENT_JS`. Home now renders exactly 5 tiles
(newest-first, the Popular widget's ordering — no view counts
are invented) with the CSS `:target` viewer. Two fixes while
wiring: `stories.rs` used `wordless_render::…` self-imports,
which fail once the module is a real lib module — changed to
`crate::…`, and `tests/stories.rs` now uses the library module
instead of compiling the file via `#[path]`.

**Dark mode.** `assets/dark.css` concatenated into `/theme.css`
after `style.css` (option A from the workstream notes). The
toggle markup in `parts/header.html` is now rendered by a
`wp:dark-mode-toggle` block (`templates.rs`), not literal HTML
in the part — the server must render `checked` from the stored
choice, or a stored-dark page would leave the box unchecked and
the first click would do nothing visible (box checks,
`:has(:checked)` applies dark over dark, toggle looks dead).
Persistence is server-side, no JS in the first paint: the worker
reads the `wl-theme` cookie (`RenderOptions.theme_dark`, parsed
by the pure `theme_dark_from_cookie`) and `themed_document`
renders `class="wl-theme-set"` on `<html>` whenever a choice is
stored and `class="Night"` on `<body>` when it is dark; the
block renders `checked` to match. `/wl-client.js` writes the
cookie on toggle change (`wl-theme=dark|light`, 1 year,
`SameSite=Lax`) and syncs the classes live, so a dark-OS
visitor who switches to light does not get the OS rule back
mid-session. No stored choice → no classes → the
`prefers-color-scheme` rule in `dark.css` applies on first
visit. The dark agent's gap 3 (dark-OS visitor cannot force
light in pure CSS) heals itself the moment the toggle is first
used, because that click stores the choice. The toggle markup
in `parts/header.html` survived the header/footer rewrite
(verified: the dark agent had re-applied it once; the
integration pass re-checked — both the drawer and the toggle
are present, no conflicting edits).

**Header/footer.** `assets/header-footer.css` embedded via the
regen (now in `AZURANOOK_THEME_ASSETS`) and `".css"` added to
`THEME_ASSET_EXTENSIONS` (`registry.rs`), so the `<link>` in
`parts/header.html` serves. The drawer, schema.org microdata
and the `#footer2` removal all ride along. Worker one-liner
landed: `render_opts` sets
`request_base_url: Some(ctx.origin.clone())`, so staging share
links are absolute staging-domain links when the site has no
configured `siteurl`. This also fixed a real breakage: the
worker **did not compile** — the header/footer agent added the
field to `RenderOptions` but never updated the `routes.rs`
literal (E0063, missing `request_base_url`). The lib-test
literal at `pages.rs:4272` the brief flagged was already fixed
by a sibling before this pass (`request_base_url: None` was
present); only `theme_dark: None` needed adding there.

**Search.** The literal `<form class="az-search">` in
`parts/header.html` is replaced by the designed
`parts/search-box.html` (inlined; `wl-search-q` + `wl-suggest`
ids, so live token suggestions work through the existing
`/wl-client.js` wiring). `assets/search.css` concatenated into
`/theme.css`; `assets/search.js` appended to `CLIENT_JS`. The
known gap is **fixed, not left open**: `<mark>` highlighting
now exists on the themed results page — the `wp:post-title`
and `wp:post-excerpt` arms highlight via
`search_page::highlight_terms` when the page kind is search
(`search_page` is now `pub(crate)` in `pages.rs`; the match
happens on raw text before escaping, so it can never land
inside an HTML entity). A themed search test asserts
`<mark>Osimhen</mark>` in the card. Themed pagination stays
prev/next only — numbered pagination is fallback-only, left
as is.

**Category.** `archive.html` now actually renders: the cleaner
long-term fix from the category notes **was done and
verified** — `theme.json` declares a dedicated `archive`
layout (slug `archive`, kinds `["archive"]`, template
`archive.html`, mirroring the home layout's regions/grid/
breakpoints/width) and `archive` was removed from
`azuranook-home`'s kinds. `category.rs::archive_render_opts`
is kept as the safety net: for Azuranook it now returns the
options unchanged (the layout already covers archive), and it
still fixes themes that do not declare one. The category tests
(5/5) pass unchanged with the theme.json fix. `category.css`
is embedded by the regen and served from `/assets/category.css`
via the `<link>` in `archive.html` (not concatenated into
`/theme.css`, per the workstream's wiring contract).

**Shared wiring.** `scripts/regen-theme-files.py` now includes
`parts/stories.html` in `files_for` and excludes `.js` from
`assets_for` (theme scripts are never served from `/assets/`;
the JS layers live in `CLIENT_JS`, so embedding them would
only bloat the binary). Regen result: `AZURANOOK_THEME_FILES`
18 → 19, `AZURANOOK_THEME_ASSETS` 4 → 9 (4 fonts/logo + 5
stylesheets). `CLIENT_JS` 14,747 → **32,136 bytes** (search.js
9,010 + stories.js 7,196 + theme snippet), inside the 50 KB
budget. `content_type_for` already mapped `.css` to `text/css`.

### Bug found by the integration pass (not by any workstream)

The first `CLIENT_JS` concatenation put the three new blocks
**inside the ads IIFE**, before its closing `})();` — the
insertion matched the first `})();` before the raw-string
terminator, which is the ads section's close, not the const's
end. The ads IIFE returns early when the page has no ads
config, so **none of the three blocks ever ran**: the toggle
still flipped visually (pure CSS `:has()`), but no cookie was
ever written, and the search dropdown and stories
auto-advance were dead too. `node --check` and the
`CLIENT_JS.contains(...)` tests both passed — only the live
CDP pass caught it (cookie stayed empty after a toggle click).
Fixed by moving the blocks after the ads IIFE's close, and
pinned by a regression assertion in
`client_script_carries_azuranook_round_2_layers` (the R2
blocks must follow the ads IIFE close). Lesson for the next
concatenation: `CLIENT_JS` is one raw string with several
IIFEs — append after the LAST close, never before the first
match, and verify by executing, not by `contains`.

### Verification

**Rust.** `cargo test --workspace --lib`: **1040 passed,
0 failed** (render 79, themes 83, worker 38 — the worker lib
had not compiled before this pass). `cargo test -p
wordless-render --tests`: **109 passed, 0 failed** (dark 4,
search 5, category 5, stories 7, header/footer 9, plus the
lib's own live-seed test). Golden: **337 passed, 0 failed**
(5 sites). Admin vitest: **171 passed** (19 files).

**Seeded render (CDP, live-browser method).** 29 real posts
from `crates/wordless-render/tests/fixtures/azuranook-live-seed.json`,
served locally on 127.0.0.1:8945 with the real served bytes
(`/theme.css` = the `AZURANOOK_THEME_STYLE_CSS` concat,
`/wl-client.js` = the real `CLIENT_JS` const,
`/assets/*` from disk, `/api/search*` canned for the Osimhen
post). Harness + per-scenario JSON + screenshots:
`docs/v3/azuranook-r2/integration/` (`cdp-r2.mjs`,
`serve-r2.py`). 20 scenarios, **all green**: 13 at 1920px
(home, dark-toggle, dark-persist, dark-server, light-osdark,
osdark, drawer, search, search-empty, category,
category-empty, stories, single) and 7 at true 390px mobile
(home, search, category, stories, dark-toggle, drawer,
single). Zero sideways scroll everywhere (`scrollWidth` 390 =
`innerWidth` 390 on mobile; 1920 on desktop). Zero
third-party requests on every page (only host
`127.0.0.1:8945`; the category empty-state icon is a `data:`
URI, not a request).

Measured, per feature:

- **Dark toggle:** click flips body `#f1f1f1` → `#15202b`,
  sun shows, cookie `wl-theme=dark` set; reload re-renders
  dark from the server (`wl-theme-set` + `Night` + checked,
  no JS involved); stored light beats a dark OS on first load
  (body stays `#f1f1f1`); dark OS with no cookie renders dark
  on first visit; server-rendered dark page has `Night` +
  checked in the first HTML.
- **Header drawer:** closed off-canvas, opens on hamburger
  click (x=0, body scroll locked), quick links Home / Latest /
  Most Popular, closes on ×.
- **Search:** header box suggests (`osimhen` in the datalist
  on typing `osi`); results page `?q=Osimhen` → 1 card,
  heading `1 result for “Osimhen”`, `<mark>Osimhen</mark>` in
  title + excerpt; rich dropdown opens with the post title,
  Escape closes it, `/` focuses the visible box; empty query
  → `0 results`, `No posts found.`, 7 topic pills.
- **Category:** Entertainment p1 → h1 + `11 posts`, 10 cards
  with 10 figures, sidebar, `Older →` to page 2 (1 card,
  `Newer` back, no page 3); News → `Nigerian and world news.
  · 7 posts`; Scholarships → designed empty state + browse
  link, 0 cards.
- **Stories:** exactly 5 tiles with 5 loaded images; tile 2
  opens the viewer (hash `#az-story-2`, `display: flex`,
  focus moves into the dialog, body scroll locked);
  auto-advance moves to `#az-story-3` after the 6 s interval;
  Escape closes (`#az-stories`, focus returns to the tile);
  story 5 next wraps to `#az-story-1`; close button closes.
- **Single:** title, share links contain no `localhost`
  (relative in the seed render, which supplies no request
  base — absolute staging links need the worker one-liner
  above, now landed).
- **Scripts:** exactly one `<script src>` (`/wl-client.js`),
  zero inline `<script>`, on every page kind.

Two honest limits of this pass: the harness `/theme.css` is
exactly `AZURANOOK_THEME_STYLE_CSS` — the production route
prepends the generated `theme.json` CSS on top, which the
harness does not include (it is variables/defaults the
hand-written layer already covers; the generated part is
exercised by the registry tests, not by these screenshots).
The `/api/search` + `/api/search/suggest` stubs are canned
JSON for the Osimhen post — the dropdown fetch path is
exercised, but the real index behind it is covered by the
Rust search tests, not by this CDP pass.

### Still open — stated plainly

- Themed pagination is prev/next only; numbered pagination
  exists only in the fallback body.
- RSS still uses the localhost placeholder (`feeds::site_url`
  was not in this round's scope; the same request-host
  fallback belongs there if the feed matters).
- `shownum` is still not honoured by the engine — the drawer
  Service list is clamped by CSS, not by the widget.
- Renaming the staging site (`blogname` is still `Wordless`)
  is the user's call; every theme surface already follows the
  option.
- Drawer date omitted (the framebar already shows the same
  date); framebar date format differs from the original.
- The 481–768px band was not screenshotted (only 1920 and
  true 390).
- Tag archives share the archive template with no "Tag"
  eyebrow; `/search/label/<label>` pagination links point at
  `/category/<slug>`.
- "Trending" stories are newest-first, not most-read, and the
  five usually duplicate the hero slides (same as the live
  blog; a one-query change once Analytics lands).

## §12 — Logo hash fix (6 Dec 2026, CI run #25)

CI run #25 failed in deploy step 0 at `scripts/fetch-azuranook-assets.py`:
hash mismatch for `azura-nook-header.png` — got `04f1d1da…`, expected
`5dde1e15…`. Cause: Blogger re-encoded the file upstream. The new bytes
were verified to be the SAME image before the hash was updated — valid
PNG, 550×98, pixel-identical to the old file (0 differing pixels,
RMSE 0.0); the only difference is the embedded EXIF profile in the
`zTXt` chunk (34 → 200 bytes, "Google" → fuller "Picasa" profile),
which also grew the file 19,082 → 19,178 bytes. The expected hash in
the fetcher was updated to `04f1d1da…` and the check itself was kept
intact — it exists to catch exactly this kind of drift, and it did.
Lesson: an upstream re-encode of a self-hosted asset is a hash update,
never a reason to weaken verification.

## §13 — Round 2 live-verification fixes (6 Dec 2026, CI run #26 follow-up)

Run #26 deployed round 2 to staging, and fresh live curls proved it —
but the same verification found two real bugs that the local suites
had hidden, both fixed here before the re-push.

### Bug 1 — Category pages rendered the home template live

`/category/sport` was structurally identical to the home page (same
134 classes, `az-stories`, `az-hero`, `az-home`; body comment said
template `home.html`, layout `blog-home`).

Root cause: production `load_theme_files`
(`crates/wordless-themes/src/registry.rs`) returns the bundled theme
files, which do **not** include `theme.json`; `resolve_page_layout`
(`crates/wordless-render/src/pages.rs`) then parses `Value::Null`,
`parse_theme_layouts` falls back to kernel defaults, and kind
`archive` resolves to kernel `blog-home` / `home.html`. Local tests
passed only because every test helper manually inserts `theme.json`
from the `*_THEME_JSON` const.

Fix: `load_theme_files` now pushes `("theme.json", *_THEME_JSON)` in
every one of the 8 built-in branches (default, campus, storefront,
community, journal, portfolio, blank-canvas, azuranook). The bundles
themselves are untouched (a test asserts `DEFAULT_THEME_FILES.len()
== 18`). Regression test
`registry::tests::builtin_theme_files_include_theme_json_with_layouts`
asserts every built-in's loaded files carry a parseable `theme.json`
with declared layouts, and that Azuranook's declares the `archive`
layout with template `archive.html`. Note: the default theme's own
`blog-home` layout deliberately covers kinds `["home", "archive"]`,
so archive → home.html is by design there; only Azuranook declares a
dedicated archive layout.

### Bug 2 — Live search returned 0 results

`/search?q=osimhen` rendered the designed results page but said
"0 results for 'osimhen'"; `/api/search/suggest?q=osimhen` returned
`{"suggestions":[]}`.

Root cause: staging D1 `wl_search_index` held exactly **1 row** — a
stale course (`entity_kind=course, entity_id=1, title="10"`) — and
`wl_search_tokens` 2 rows; the Osimhen post (ID 2, published, site 1)
was never indexed. `search_posts` only used the LIKE fallback when
`indexed_count == 0`; the count was 1, so the index path ran and
found nothing. The index was never rebuilt on staging after migration
0027 (the rebuild endpoint needs `manage_options` admin auth, which
no agent holds).

Fix, kind-aware fallback (the index is NOT rebuilt by this change,
and no D1 write was made): new `indexed_count_for_kinds`
(`crates/wordless-search/src/lib.rs`) counts rows for the requested
kinds only, and `search_posts` (`crates/wordless-cms/src/search.rs`)
now runs the legacy LIKE scan — flagged `fallback_used: true` — when
the index holds zero rows for the requested kinds (post/page).
Suggestions got the same treatment: new `suggest_post_titles`
(`wordless-cms`) returns distinct published post/page titles
containing the prefix, newest first, and the `/api/search/suggest`
route (`crates/wordless-worker/src/routes.rs`) uses it only when the
token suggest comes back empty. Regression tests:
`wordless-search` `indexed_count_for_kinds_is_kind_aware` and
`wordless-cms` `search_falls_back_when_index_holds_only_other_kinds`
(the staging shape exactly: one stale course row, one published
Osimhen post, search finds it via fallback, titles suggest it).

### Verification after the fix

- cargo lib 1043/0 (was 1040; +3 new tests), render integration
  109/0, golden 337/0, admin vitest 171/0.
- Still open: the staging index is stale by content (only the course
  row). The fallback makes search work honestly today; a proper
  rebuild (`POST /api/search/rebuild`, admin auth) is still the right
  step when the site owner signs in, and will switch search back to
  the index path (`fallback_used: false`).

## §14 — Round 3 full template re-audit (6 Dec 2026, workstream 4 of 4)

The user said, plainly, many things from the template are still
missing. This section is the element-by-element audit of the whole
file (`theme-5761540174949754271_0_kki5.xml`, 3,512 lines) against
what the theme actually renders, plus everything this pass built.
Method: the file read in full (sections/widgets grepped, then the
head, skin, framebar, Blog1 includables, sidebars, footer and
closing scripts read line by line); the live blog re-fetched 6 Dec
2026 (homepage text + the Most Popular page, which now 404s on
both `/p/most-popular.html` and `/p/Most%20Popular.html`); a local
seeded render of the 29-post live fixture re-run after the fixes,
checked for each new element. Local only; production untouched; no
push. **Version: 0.3.3 → 0.3.4** (registry const + style.css header
+ registry test), so installs refresh the stylesheet.

### What this pass built

1. **`shownum` honoured for LinkList widgets** (`widgets.rs` +
   test `link_list_honours_shownum`). The file sets `shownum` 3 on
   the drawer's Service list and 5 on Connect With Us; the engine
   ignored it, so the footer only looked right because layout.json
   was pre-cut and the drawer list was clamped by CSS. Now the
   engine truncates. The drawer's 9-link Service list renders 3
   (About Us / Privacy Policy / Terms and Conditions); Connect
   With Us keeps its curated 5.
2. **Copy-link button on the single post** (`templates.rs`
   `post-share {"copy":true}` + test
   `post_share_copy_adds_copy_link_button_and_popup` +
   `CLIENT_JS` handler + placement test). The template's
   `salin-url` item in `bagikan1`: clipboard icon, copies
   `title:\nurl`, shows `#popup` ("URL copied to clipboard!")
   for 3 seconds. Mobile-only, exactly like the template
   (`.salin-url span{display:none}` on desktop). Wired on the
   second share row of `single.html` only, never the top row.
   The handler is appended after the dark-mode IIFE, per the
   §11 placement lesson, and `node --check` passes on the
   extracted const (33,634 bytes, inside the 50 KB budget).
3. **Visible feed links on list pages** (`home.html`,
   `archive.html`, `index.html`, `search.html` + `.blog-feeds`
   CSS). The template's `feedLinks` includable ("Subscribe to:")
   had no visible rendering — only the head `<link rel>`. The
   line names the one feed the site serves honestly: `Posts
   (RSS)` → `/feed`, not the original's Atom/RSS/comments trio.
4. **Search pager home square** (`search.html` + `search.css`).
   The template's search `blog-pager` is Prev / home / Next; the
   engine renders Prev/Next only. The orange 30px home square
   now follows the pager as its own centred row (the pager nav is
   a full-width flex row the template cannot wrap, so a shared
   row is not possible without engine work).
5. **Search page layout matches the template** (`search.html` +
   `search.css`). The template's sidebar sections are
   homepage-only and post pages get `sidebar-post*` — search
   pages have NO sidebar, and `#main` is 782px floated right.
   The replica rendered an empty 320px `#sidebar-outer` (dead
   `data-wl-widget-area="widgets"` area, matching no layout
   section) that narrowed the results column for nothing. The
   empty column is gone; `#main.az-search-page` is 782px float
   right on desktop (id-qualified selector — plain
   `.az-search-page` loses to style.css `#main{width:692px}`).
6. **Index template sidebar fixed** (`index.html`): the same dead
   `"widgets"` area now renders `sidebar-desk` + `sidebar`, the
   archive pattern from round 2.
7. **Scroll progress bar** (`parts/header.html` + `style.css`).
   The template's `#scrollProgressBar` (fixed 4px top bar,
   blue→red fill, JS-driven) was entirely absent. Pure CSS here:
   a scroll-timeline `scaleX` fill, no JS in the rendered
   output; browsers without scroll-driven animations keep an
   invisible empty bar rather than a broken one.
8. **Version 0.3.4** (see the header of this section).

### Audit table

Legend: **Present** = renders as the template/live blog shows it.
**Built** = this pass. **Partial** = renders with a documented
difference. **Cannot reproduce** = honestly not reproducible in
WORDLESS, with the reason — not silently skipped.

#### Head

| Template item | Status | Note |
|---|---|---|
| `robots noindex, nofollow` on every page | Cannot reproduce — deliberately not reproduced | Would deindex the whole site. The SEO core (`wordless-seo-core/src/head.rs`) emits `noindex` only on search/404 pages. |
| `og:title/description/image/url/site_name/type`, Twitter Card, canonical, JSON-LD | Present (via SEO core) | Emitted from the site's configured values through `opts.seo`, not the template's hardcoded "Azura Nook" strings. The template's static `og:image` (header PNG) becomes the post image / site logo when available. |
| `<title>` ("Page not found" / `pageName`) | Present | Renderer title from the page; the error page is `404.html` ("Page not found"). The template's own error redirect (`isError` → homepage JS) is not reproduced — WORDLESS serves a real 404 page. |
| Atom/RSS/comments-feed `<link rel="alternate">` | Present (one feed) | Head carries `/feed` (RSS). The Atom + comments-RSS links have no WORDLESS equivalent. |
| Favicon / apple-touch-icon (`blogspotFaviconUrl`) | Partial | The PWA head emits the manifest + theme-color; the site favicon comes from the site's configured icon, not a Blogger URL. |
| `theme-color` (`skin.vars.themeColor`) | Partial | PWA head emits `#1D4ED8` (the P0 accent), not the template's skin colour. The theme's own blue is `#21409A`. |
| AMP scripts (`cdn.ampproject.org` x4) | Cannot reproduce — third-party | AMP custom elements; no AMP output in WORDLESS. Nothing on the live blog's rendered pages needs them. |
| Search-engine ping script (Google/Bing `fetch` on load) | Cannot reproduce — third-party fetch | Outbound pings to google.com/bing.com on every page load; violates the self-hosting rule. Sitemaps are served by WORDLESS instead. |
| AdSense `pagead2` scripts + `ca-pub-1418762146732936` | Cannot reproduce — third-party | Replaced by house ad slots (doc §3). Client/slot IDs kept for export. |
| jQuery 2.2.4 (inlined, ~90 KB) | Cannot reproduce — not needed | The replica needs no jQuery; tickers, slider, tabs and toggles are server-rendered or CSS-only. |
| `timeago` plugin (`abbr.timeago` → "x ago") | Present (server-side) | Relative dates render server-side (`post-date {"relative":true}`); no JS plugin. |
| `label_pilihan` Video badge (fa-play badge on "Videos" posts) | Missing — not built | A JS `document.write` badge for posts labelled Videos. No engine hook renders a per-label badge on list cards. Small; needs a render-path addition, left open. |
| Scroll-progress CSS + JS (`#scrollProgressBar`) | Built (this pass) | CSS scroll-timeline fill; see item 7 above. |
| Sticky framebar JS, theiaStickySidebar, LazyAdSense, multitab JS, right-click blocker, URL-cleaner JS | Cannot reproduce — JS behaviours | The renderer strips scripts; the visual outcomes are covered otherwise (framebar is fixed by CSS, sidebar is not sticky, multitab is the one exception below). The right-click blocker is deliberately not reproduced. |

#### Framebar / drawer / header

| Template item | Status | Note |
|---|---|---|
| Framebar: hamburger, HOME (red, bold), today's date, Latest / Most Popular links, search button, running-text ticker pill | Present | Date is server-rendered; ticker is server-rendered from latest posts. Framebar date format differs slightly from the original's JS date. |
| `menu-mobile` Label7 (Crypto, Educational, Fashion, Health & Fitness, Scholarships, Tech, Tips) | Present | Horizontal scroll row on mobile. |
| Drawer `#css-menu`: close ×, date (`.tglhariini1`), quick links Home / Latest / Most Popular, mobile search box, `side-mobile` (Label3 News + LinkList2 Service) | Present except drawer date | Drawer date omitted (framebar already shows the same date; doc §11). Quick-link "Most Popular" anchors to `#populer` on home; the template links to `/p/Most Popular.html` (see multitab row below). |
| Drawer copyright line (`Copyright © <year>`, no site name) | Cannot reproduce — hidden in the file itself | The div exists in the file but the skin sets `.copyright{display:none}`, so the live blog never shows it. Not rendered, faithfully. |
| `side-mobile` search toggle ("Search Box" hide/show, `#tombol_show`/`#box`) | Partial | The drawer renders the mobile search form directly, without the collapsed toggle. Same form, same fields (`q`, `max-results=10`, `by-date=true`). |
| Header logo (Header1, 550×98) + header ad 728×90 (HTML1 "Iklan") | Present | Self-hosted logo PNG; ad slot is a house-ad area. |
| Dark-mode toggle `#modedark` (fixed top-right, moon/sun SVG) | Present (moved) | Round 2: the toggle lives in the framebar, not fixed at top-right of the header ad; same checkbox + `Night` class + cookie persistence. Position differs, function identical. |
| Navbar-first Label2 (Latest Update lead link + Crypto/Fashion/Tech) | Present | Curated from the live blog, not the file's list (doc §10). |
| Navbar-second Label4 (Tips + #crypto #educational #fashion #tech) | Present | Tips is a real link with the live blog's 5px red dot. |
| `top-ads` / `top-ads-mobile` (HTML2 / HTML11 "Iklan") | Present | House-ad areas. |
| `top-popular` PopularPosts1 "Trending" (5, thumbs + snippets, LAST_WEEK) | Present | Newest-first (no view counts without Analytics); the live blog's strip is the same 5. |

#### Home / list

| Template item | Status | Note |
|---|---|---|
| Hero slider (HTML32: Owl carousel, `postarea4`, 5 newest with images) + "More Updates" strip (`xmlsrp`, 7 recent) | Present | WORDLESS-native `hero-slider` block; same 5 slides + bullet strip. |
| "Latest Update — View More" heading | Present | Exactly one, below the hero. |
| Post cards: label chip, title, date, thumbnail, "Last Updated" | Present | First card is the 2-column featured grid (300×225); rest 210×158 alternating sides; no excerpts on home. |
| `box-header1` / `box-header2` (empty divs at stream positions 6 and 13) | Present (empty, as in the file) | The file inserts empty divs nothing populates; the replica does not invent content for them. |
| In-feed Advertorial (`iklan-infeed`, Sponsored posts, `tag-promoted`) | Partial | The ads plugin injects in-feed house units; the template's Sponsored-post Advertorial block (1 top + 1 bottom Sponsored post) is not reproduced as a content block. |
| "See More" button (`#more-news`) | Present | Links to `/search?max-results=20`. |
| `nextprev` blog-pager (Prev/Next + home square) on search pages | Partial | Prev/Next via `query-pagination`; home square built this pass (own centred row, not the template's one-row pager). |
| `feedLinks` ("Subscribe to: Posts (Atom/RSS), Comments") | Built (this pass, list pages) | One honest line, `Posts (RSS)` → `/feed`. The per-post comment feed on single pages has no WORDLESS equivalent — see below. |
| `status-message` (`navMessage`, e.g. "Showing posts with label X") | Partial | Search/archive headers carry the query/term + count; the literal `navMessage` box is not rendered. |
| `indeks` (Label5 "News Index", Scholarships) | Present (hidden, as in the file) | The area renders but the skin sets `#indeks{display:none}` — same as the live blog. |
| `Label8` "Most Popular Tags" (7 labels, main section) | Partial | The main-section 7-label widget has no area in `home.html`, so it does not render; the sidebar-desk 4-tag row is the one that shows (doc verify item 11). The file renders Label8 in the main section on all viewports (plain list on desktop, styled block ≤768px) — the replica drops it entirely. |

#### Sidebars

| Template item | Status | Note |
|---|---|---|
| `sidebar-desk`: HTML4 "Iklan", Label1 Most Popular Tags (4), HTML5 "Iklan", PopularPosts2 "Trending" (10, thumbs, LAST_WEEK) | Present | Homepage-only, as in the file. |
| `sidebar`: HTML6 "Iklan", category sections Educational / Health & Fitness / Sponsored / Fashion / Tech / Scholarships / Crypto (HTML81x), HTML12 + HTML3 + HTML9 "Iklan", PopularPosts3 "Most Popular Updates" (5, no thumbs) | Present | Category sections render the category's own posts (up to 5, thumbnails, `Go to X →`; `More →` on first Fashion/Tech/Crypto item) and heading-only when the category has no posts — never another category's posts (pinned test). The sidebar category sections use the `labelthumbssidebar` layout (1 top + list) in the file; the replica's list + "Go to" is the documented approximation. HTML14/HTML91/HTML92 in `sidebar-post*` use the `labelthumbssidebar3` variant (200×113 thumbs) — same approximation. |
| `sidebar-post-desk` / `sidebar-post`: HTML7/HTML10 "Iklan", HTML91 Sponsored, HTML92 Educational, HTML14 Scholarships, PopularPosts4 (5, thumbs), HTML8 "Iklan" (dead `###` link/img) | Present | Post pages only. HTML8's `href="###"` + `src="###"` placeholder is an empty ad slot in the replica — the dead link is not reproduced. |
| `shownum` on LinkLists | Built (this pass) | See item 1 above. |

#### Single post

| Template item | Status | Note |
|---|---|---|
| Schema.org BlogPosting (author, publisher, image, datePublished/Modified) | Present (via SEO core) | JSON-LD from the SEO core; the template's inline `itemprop` microdata on the post wrapper is not reproduced element-for-element. |
| Breadcrumb Home › category › title | Present | Home icon + first category only; the template lists every label — the replica shows the first (doc §10). Archive/label pages have no breadcrumb (the archive header carries the term + count instead). |
| Title (blue, centred), byline (orange Admin + check, weekday date \| short date, "Last Updated") | Present | Long-format byline; relative age and comment count are dropped from the byline itself (doc §10). |
| Top share row (`#bagikan`: Comment pill + Share Facebook/X/WhatsApp) | Present | Comment pill links to `#comments`; the template's `fb-comments-count` (Facebook comment count) is not reproduced — WORDLESS counts its own comments. |
| Right ad rail (`.ad-right-post`, 120×600, sticky) | Partial | No 120×600 rail; house-ad slots are the substitute. The file's rail is an empty comment, no ad code. |
| Body split at 2/3 with "See also" (max 2, text-only) between the halves + mid-post ad (`iklan-tengah`) | Partial — position differs | The replica renders the full body, then "See also" (same-category, up to 6 with thumbnails via `post-related`), then Next Article, second share row, "Related Updates". The 2/3 body split + mid-post ad slot is not reproduced — splitting post HTML at render time is the same class of work as the lead-photo dedupe, left open. "See also" shows 6 with thumbnails where the template shows 2 text-only — the replica's two related blocks share one list. |
| "Next Article" (newer post, title loaded from the post page) | Present | Labelled "Next Article" / "Previous Article". |
| Bottom labels (`#post-labels-bawah`, category pills) | Present | |
| Second share row (`#bagikan1` + copy-link button + `#popup`) | Built (this pass) | Copy button is mobile-only, as in the file. |
| Bottom ad (`iklan-bawah`, 970×250/728×90) | Partial | House-ad slot; no fixed 970×250 unit. |
| "Related Updates" (max 8, thumbnails) | Present | Up to 6 with thumbnails (render_single supplies 7, `take(6)`). |
| Comments: Blogger iframe comments / IntenseDebate wrapper | Cannot reproduce — Google/third-party service | WORDLESS `wp:post-comments` (the site's own comments, textarea first, Name/Email, "Submit Comment"). The IntenseDebate account id in the file is a third-party service that cannot move. |
| `post-feeds` (per-post comment feed links) | Cannot reproduce — no equivalent | No per-post comment feed in WORDLESS; the head `/feed` link and the list-page subscribe line are the feed surface. |
| `fbcomment` section (`#fbcomment` iframe) | Cannot reproduce — Facebook service | A Facebook comments iframe; third-party, not reproduced. |
| Backlinks (`backlinks` includable, `showBacklinks: false`) | Not rendered (off in the file) | The widget setting disables it; nothing to build. |
| Post quick-edit icon, comment delete icons, admin controls | Cannot reproduce — Blogger admin surface | The WORDLESS admin edits posts; no Blogger admin icons in public output. |
| Lightbox on post images (`.lighter`) | Cannot reproduce — JS lightbox | Clicking a linked image opens the lighter overlay in the template. In the replica the image's own link still works (navigates to the image); no overlay. |
| YouTube lazy-load on mobile (iframe `data-src` swap) | Cannot reproduce — JS behaviour | Iframes render normally; no deferred loading. |
| `download-button` click handler (navigates to `data-url`) | Cannot reproduce — no hook | No `.download-button` elements are emitted by the renderer; the handler has nothing to attach to. |
| TOC floating sidebar + toggle (HTML99 CSS + end-of-body script) | Missing — not built | The CSS ships (HTML99's content is in `style.css`, and the file's own `@media (min-width:768px)` hides it on desktop), but no `.toc-sidebar` markup or toggle button is ever rendered — the file builds it with JS from the post's h2/h3 headings. A server-rendered TOC needs a `post-content` heading scan; not built this pass. |
| Floating "Latest updates — UPDATE ×" card (`#update-box`) | Present | CSS checkbox dismiss, no JS. |
| Fixed side ads (`.fixed-lside` / `.fixed-rside`, 120×600) | Cannot reproduce — empty in the file | Both rails are empty comments, no ad code; nothing to reproduce. House-ad slots are the substitute. |
| `replaceText` "default" → "mqdefault" hacks (related posts + sidebar) | Cannot reproduce — Blogger URL hack | Rewrites Blogger feed URLs in rendered HTML; meaningless off Blogger. |
| Image `alt`/`title` = post title on load | Partial | Featured images carry the post title as alt; body images keep their own alt text (the template's blanket rewrite is not reproduced). |

#### Most Popular page + multitab

| Template item | Status | Note |
|---|---|---|
| `#populer` page (`/p/Most Popular.html`): h2 "Most Popular Updates" + "Update: <today's date>" + tabs Last Week / Last Month / Last Year + `populertab1/2/3` | Partial — week tab only | The home/archive strip renders `populertab1` (week). The month/year tabs (`populertab2/3`) have no template area anywhere, and the dedicated page does not exist in WORDLESS (a static page renders `page.html`: title + content). **The live page itself 404s now** (checked 6 Dec 2026 on both URL spellings), so there is no live behaviour left to match. Building it needs a slug-gated page template — left open, and weak justification while the live page is gone. |
| `update-populer` "Update: <date>" line | Missing — not built | Tied to the page above; the home strip has no update line. |

#### Mobile variants

| Template item | Status | Note |
|---|---|---|
| `mobile-main` / `mobile-index-post` / `mobile-post` / `mobile-nextprev` includables | Cannot reproduce — Blogger mobile detection | WORDLESS serves one responsive render; the mobile CSS (≤768px / ≤480px) carries the equivalent layout (stacked columns, 50% related grid, hidden navbars/top-popular/header-ads). The mobile pager (`‹` / `›` / home / desktop-link) is not reproduced — themed pagination is prev/next only. |
| `b:if data:blog.isMobileRequest` gating (running-text, header-ads, slider `xmlsrp`, PopularPosts2) | Cannot reproduce — no server-side device detection | The replica gates the same things by viewport width in CSS instead. |

#### Footer

| Template item | Status | Note |
|---|---|---|
| `footer1`: Image1 logo + caption "Azura Nook \| Eyes in the Sky", LinkList3 "Connect With Us" | Present | Logo self-hosted; social circles with inline SVG (Facebook, Instagram, Pinterest, X, YouTube — the file lists 10 links incl. LinkedIn/TikTok/WhatsApp/duplicates; `shownum: 5` + the curated layout keep 5). The file's `<h2>Connect With Us</h2>` is hidden by CSS, as on the live blog. |
| `footer3`: LinkList1 "Services" (About Us / Privacy Policy / Terms and Conditions) | Present | Bulleted links; the file's `<h3>` title renders. |
| `breakingnews` HTML17 (marquee of latest 10 titles) | Present | Server-rendered in-flow bar, no marquee animation (CSS-only; no JS in rendered output). |
| Copyright line (`Copyright © <year> <blog.title>`, footer) | Present | Literal "Copyright ©2026 My Azura Nook" in the part — the same hardcoded-year limitation as the template's JS year; the owner updates the literal. |
| `#footer2` | Not in the file | The template has only footer1/footer3; no footer2 column exists (doc §2). |
| `b:template-skin` (Blogger layout-editor styling) | Cannot reproduce — Blogger admin surface | Styles the Blogger layout editor only; meaningless in WORDLESS. |

#### Skin (155,929 chars, no `<Variable>`s)

| Template item | Status | Note |
|---|---|---|
| Palette, Montserrat (self-hosted latin woff2), measures (header 90px, 692/320 columns, 1080 max-width), Night dark mode | Present | Condensed into `style.css` + `assets/dark.css`; Rubik dropped (theme never names it). Non-latin font subsets dropped on import (doc §7). |
| Homepage-only `<style>` block (slider, `xmlsrp`, `.post-outer:nth-child` grid rules, advertorial, mobile rules) | Present (as theme CSS) | The nth-child post-grid rules are the home list's layout; the replica's first-card grid + card CSS carry them. |
| Search/page/post `<style>` blocks (pager, breadcrumbs, share rows, related, night rules) | Present (as theme CSS) | Rebuilt as `search.css` / `style.css` / `dark.css`. |
| Font Awesome 4.7 (bootstrapcdn) | Cannot reproduce — third-party icon font | Inline SVG throughout (doc §7). |
| `b:skin` variables / skin vars (`themeColor`) | Cannot reproduce — Blogger skin vars | No `<Variable>` definitions exist in the file at all; colours are literals carried into the theme tokens. |

### Verification (this pass)

- `cargo test --workspace --lib`: **1049 passed, 0 failed** (baseline
  1040 at §11; +2 this pass — `link_list_honours_shownum`,
  `post_share_copy_adds_copy_link_button_and_popup` — the rest are
  sibling workstreams' tests).
- `cargo test -p wordless-render --tests`: **115 passed, 0 failed**
  (84 lib-adjacent incl. live-seed + 9/5/4/6/7 integration files).
- Golden: **337 passed, 0 failed** (5 sites).
- `node --check` on the extracted CLIENT_JS: syntax OK, 33,634
  bytes (< 50 KB budget).
- Seeded render (29 real posts, `AZURANOOK_VERIFY_OUT`): home
  contains `#scrollProgressBar` + the `blog-feeds` subscribe line;
  single contains `#scrollProgressBar`, `li.salin-url`,
  `#popup`, `aria-label="Copy link"`. One own-goal caught by the
  check: my first feed-links comment contained the word "WORDLESS",
  which would have rendered into the page — reworded; the render
  now has no "Wordless" string in single and only pre-existing
  round-2 comments (`wordless-layout` warning, stories part
  comment) in home.
- The search-page layout change (no sidebar, 782px main) was
  verified by the search integration tests (5/5) and the template
  render, not by a fresh CDP screenshot pass — the R2 screenshots
  predate it. A CDP pass on the new search layout belongs to the
  next visual verification.

### Still open — stated plainly

- The Most Popular month/year tabs and the "Update:" line have no
  surface (see the multitab row); the live page 404s, so this is
  low priority until the owner wants the page back.
- The body-split "See also" position (mid-body, max 2 text-only)
  vs the replica's after-body related list; the Video label badge;
  the server-rendered TOC sidebar; the lightbox; the mobile pager
  (`‹`/`›`).
- `shownum` is now honoured for LinkList; the layout.json
  pre-cut lists stay as they are (no change needed).
- The search layout in `theme.json` still declares a
  `sidebar-right` region the template no longer renders — the
  Layout editor offers it, same as `side-mobile`, which has no
  template area and stays editor-only. Left as is deliberately.
- Saved layout on staging will NOT pick up the new `layout.json`
  seed or the template edits that live in the theme files (see
  §10): the theme-row version refresh updates `theme_json` /
  stylesheet only. The `shownum` engine change and the template
  changes arrive with the deploy; the layout document itself is
  untouched.
