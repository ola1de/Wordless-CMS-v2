# Category pages — Azuranook round 2, workstream 4

> Local only, no push. Theme head at the time of writing: 92260bc
> (0.3.1). Staging/production untouched.

Category / label archive pages (`/category/<slug>`,
`/search/label/<label>`) designed properly in the Azuranook visual
language, instead of the bare 23-line template they had: a designed
header (name, description, post count), the homepage's list
treatment (featured first item, thumbnails, orange labels, relative
dates, short excerpts), the homepage's sidebar, working pagination,
a designed empty state for categories with no posts — and no other
category's posts ever leaking into the list.

## What was built

| File | What it is |
|---|---|
| `themes/azuranook/templates/archive.html` (redesigned) | Header (`wp:query-title` name + `wp:site-tagline` meta line), `wp:query` loop (terms / title / relative date / featured image / excerpt + pagination), homepage sidebar areas (`sidebar-desk` + `sidebar`, not the dead `widgets` area), `populertab1` strip, empty-state browse link. Loads `assets/category.css`. |
| `themes/azuranook/assets/category.css` (NEW) | All category styling. Not in `style.css` (untouched, as required). |
| `crates/wordless-render/src/category.rs` (NEW) | `category_header_subline`, `category_fallback_header`, `category_empty_state_html`, `category_post_count_text`, and `archive_render_opts` (§1). |
| `crates/wordless-render/src/pages.rs` | `render_term_archive` only (§4 for the exact region). |
| `crates/wordless-render/src/lib.rs` | One line: `pub mod category;` — see §4, flagged as a deviation. |
| `crates/wordless-render/tests/category_pages.rs` (NEW) | 5 integration tests on the 29-post live seed (§3). |
| This file | Notes + the wiring contract for the integration pass (§5). |

Nothing else was touched: no `style.css`, no header/footer parts,
no other template, no `layout.json`/`theme.json`, no worker, no
`templates.rs`, no search/single/home template.

## 1. The load-bearing finding: `archive.html` never rendered

Layout resolution (`select_template`,
`crates/wordless-layouts/src/resolve.rs`) prefers the resolved
layout's template — and both the Azuranook theme (`theme.json`,
`azuranook-home` layout, kinds `["home","archive"]`) and the kernel
defaults (`blog-home`, kinds `["home","archive"]`) file the
`archive` kind under a layout whose template is `home.html`. So
every category page rendered **the home template** (hero + "Latest
Update" heading) with the category's posts: no category name, no
description, no count, wrong heading. The old 23-line
`archive.html` was dead code under this theme, and round 1 never
checked the archive page itself (its item 10 was about sidebar
sections). This workstream would have delivered nothing visible
without fixing selection.

Fix (in my ownership, `category.rs::archive_render_opts`, called
from `render_term_archive`): when the theme ships
`templates/archive.html` but no layout points the `archive` kind
at it, inject a dedicated `archive` layout (slug `archive`, kinds
`["archive"]`, template `archive.html`) into a **copy** of the
theme's `theme.json`, unclaiming `archive` from the layout that
held it, and mirror that layout's regions/grid/breakpoints/width
so the page keeps the theme's columns and sidebar. The stored
theme is never written. Themes that already declare an archive
layout, themes without `archive.html`, and unthemed renders are
returned unchanged. A layout left with no kinds is dropped (the
parser rejects empty-kinds layouts).

Cleaner long-term alternative for the integration pass: declare
the archive layout in `theme.json` itself (remove `archive` from
`azuranook-home`'s kinds, add a layout with kinds `["archive"]`
and template `archive.html`). That is a one-line-class change in a
file this workstream was forbidden to touch; `archive_render_opts`
exists so the template renders correctly even without it, and can
be removed once the theme declares the layout.

## 2. The header data channel (deliberate, documented)

The engine exposes no archive-description / archive-count context
field, and `templates.rs` / `lib.rs` were out of scope for this
workstream, so the themed header uses the two text channels that
exist:

* `ctx.archive_title` = the term name only (was `"Category:
  News"`). The template renders it as the `<h1>` under an orange
  accent rule; the `<title>` stays `"Category: News — Azura
  Nook"`. The eyebrow is a CSS rule, not text, because the same
  template serves tag archives (`Tag: …`), where a literal
  "Category" eyebrow would be wrong.
* `ctx.description` = the header meta line
  (`category_header_subline`): `"{description} · {count}"`,
  `"{count}"` when there is no description, `"No posts yet"`
  when the count is 0. Rendered by the template's
  `wp:site-tagline` block. This is the only text channel the
  template engine exposes for an archive header, and the reuse is
  scoped: the Azuranook header/footer parts never render
  `site-tagline` (verified by grep — only comments mention it), so
  the value cannot leak into the page chrome, and the unthemed
  fallback body renders the description and the count as separate
  elements (`category_fallback_header`). The count is the
  authoritative `list_posts_by_term` total, not the term row's
  stored `count` (stale in the seed: always 1).

Follow-up for the integration pass (optional, not required): add
dedicated `archive_description` / `archive_count` fields to
`TemplateContext` and have the template read them; then
`category_header_subline` and the `ctx.description` reuse can go
away. The behaviour is identical either way.

## 3. Design

* **Header:** orange 36×4 rule, 28px `#21409A` name, 13px `#666`
  meta line, 2px blue rule under the header block. 22px name on
  mobile.
* **List:** the theme's global card rules (`style.css`) already
  give the homepage treatment — featured first card as a
  `1fr 300px` grid with a 300×225 thumbnail, the rest 210×158 on
  alternating sides, orange label chips, grey dates.
  `category.css` only adds what the archive needs on top: explicit
  grid rows for the featured card's date + excerpt (rows 3–4 of
  the text column), and excerpts shown here (home hides them).
* **No layout shift:** `aspect-ratio: 4 / 3` on every card figure
  (+ `height: 100%` on the image). On desktop the figures already
  have fixed boxes; on mobile (`height:auto` in `style.css`) the
  ratio is what reserves the space. Verified: first mobile figure
  renders 366×275 before its image arrives.
* **Pagination:** the engine's `wp:query-pagination` links, styled
  as bordered buttons (blue on white, blue fill on hover).
* **Focus:** `:focus-visible` gets the orange ring (`2px solid
  #EF662F`, offset 2px) on list, pagination, CTA and sidebar
  links. Verified by Tab-navigating in the browser: the ring
  settles at exactly `solid 2px rgb(239, 102, 47)` (an early
  1px reading was the `transition: all .3s` on `a` mid-flight).
* **Night mode:** the theme's `:is(body.Night,
  body:has(#modedark:checked))` selector flips the header, empty
  state and pagination buttons to the Night palette.
* **Empty state:** the engine's `wp:query` renders one plain
  `"No posts found."` paragraph when a category has no posts;
  `category.css` dresses it (white box, light-blue circle with an
  inline-SVG magnifier data URI, centred text) and the
  `Browse the latest stories →` link below it is shown only when
  the list holds no article
  (`.az-cat-list:has(> article.post-card) + .az-cat-empty-cta {
  display: none; }`). No post data in either, so nothing can leak.
  The unthemed fallback gets the same state as full markup
  (`category_empty_state_html`: icon, "No posts in X yet", links).
* **Sidebar:** exactly the homepage's (`sidebar-desk` +
  `sidebar`), plus the `populertab1` Most Popular Updates strip
  below the columns. Scholarships / Health & Fitness sidebar
  sections stay heading-only when they have no posts — the pinned
  round-1 behaviour, unchanged.
* **"No leak" scope:** the *category list* never contains another
  category's posts. The sidebar's Trending / Most Popular /
  breaking-news widgets are site-wide by design (same as home)
  and do name other categories' posts; the tests assert the
  no-leak property on the list slice, not the whole page.

## 4. Tests and verification

Tests — `cargo test -p wordless-render --test category_pages`:
**5 passed, 0 failed.** Live seed (29 real posts), themed render
with the shipped default layout:

1. Populated category renders posts, thumbnails, meta and the
   featured first item (10 cards + 10 figures on Entertainment
   page 1; newest post first; orange chip; "August 13, 2024
   (2 years ago)"; excerpts present; homepage sidebar areas;
   category stylesheet linked; no `src="http`).
2. Pagination is present and correct (page 1: 10 cards, `Older
   →` to `?page=2`; page 2: the 11th post only, `Newer` back to
   `?page=1`, no `page=3`; the two pages' lists are disjoint).
3. Header shows description + count when available (News:
   "Nigerian and world news. · 7 posts").
4. Empty category renders the designed empty state without leaks
   (Scholarships: header + "No posts yet" + "No posts found." +
   browse link, 0 cards, no pagination, no other category's
   title in the list; the unthemed fallback renders its own
   designed empty state too).
5. `category.css` is self-contained (no remote `url(`, no
   `@import`; only the inline SVG data URI).

`cargo check -p wordless-render` passes. `cargo test -p
wordless-render --lib`: **75 passed**, 1 failed —
`templates::tests::renders_azuranook_home_and_single_templates`
fails because a sibling workstream (stories, round 2) added
`<!-- wp:template-part {"slug":"stories"} /-->` to `home.html`
while its `parts/stories.html` is not yet in the compiled theme
registry; that failure is theirs, not this workstream's, and was
left untouched. Skipping it, the lib suite is green, including
the round-1 live-seed test and the existing
`search_and_term_archive_render` test (the fallback body still
renders `"Category: News"` + `"Site news"`).

`pages.rs` change, exact region: `render_term_archive` only
(function at ~line 3130). The body construction now calls
`category_fallback_header` / `category_empty_state_html`,
`ctx.archive_title` is the term name, `ctx.description` is the
header subline, and `finish_page` receives
`archive_render_opts(opts)`. No other function in the file was
touched.

Visual verification — local seeded render, static server on
`127.0.0.1:8941` (harness in `/tmp/az-cat-verify/`,
`serve-cat.py` + `cdp-cat.mjs` + `cdp-cat-mob.mjs`; rendered
pages in `/tmp/az-cat/`, shots + `*-info.json` in
`/tmp/az-cat-verify/shots/`), 29 real posts, zero third-party
requests (only host `127.0.0.1:8941`; the one extra "" host on the
Scholarships page is the `data:`-URI empty-state icon):

| Page | Desktop 1920 | Mobile 390 (true emulation) |
|---|---|---|
| Entertainment p1 | scrollW 1920, scrollH 5897; header y=893 h=95, h1 28px `#21409A`, orange rule 36×4 `#EF662F`, subline "11 posts"; first card grid `368px 300px`, title 24px, figure 300×225, ratio `4/3`, image 2048×2048 loaded; 10 cards / 10 figures / 0 broken; pagination `Older →` → `?page=2`; CTA hidden; sidebar + populer populated | scrollW **390**, scrollH 10359; h1 22px; first card stacked, figure 366×275; 10/10/0; pagination present; CTA hidden |
| Scholarships (empty) | scrollW 1920, scrollH 5536; h1 "Scholarships", subline "Funding opportunities for Nigerian students. · No posts yet"; empty box 144px, white, centred, 36/20/28px padding, magnifier icon; CTA button visible; 0 cards, no pagination | scrollW **390**, scrollH 5187; h1 22px; empty box centred, CTA visible |
| News p1 | Subline "Nigerian and world news. · 7 posts" | (not screenshotted; asserted in tests) |

Wide elements on mobile are only the five breaking-news ticker
`<a>` links (448–697px), the known round-1 behaviour — they sit
inside the `overflow-x:auto` scroller and do not expand the page
(scrollW stays 390).

## 5. Integration-pass checklist

1. **`lib.rs` (flagged deviation):** this workstream added one
   line, `pub mod category;` (alphabetical, after `pub mod
   blocks;`), although the task said the integration pass wires
   the module. It was added because `pages.rs` references
   `crate::category` and the crate otherwise does not compile,
   which would have made the required verification impossible.
   Keep the line (or re-add it identically).
2. **`scripts/regen-theme-files.py`:** run it so
   `AZURANOOK_THEME_ASSETS` picks up the new
   `themes/azuranook/assets/category.css` — the file is currently
   served from disk by the verification server only. The template
   text (`archive.html`) is picked up by the existing
   `include_str!` with no regen needed, but the stylesheet link
   `/assets/category.css` 404s in production until the asset is
   embedded. The registry glob already covers the assets
   directory, so no code change is needed, just the regen run.
   (The same regen also picks up the sibling stories assets.)
3. **Optional:** declare the archive layout in `theme.json`
   (§1) and/or add dedicated archive-description/count context
   fields (§2); both let the render-time workarounds in
   `category.rs` be removed. Neither is required for the pages to
   work as verified.
4. **Do not** run the full workspace suite from this workstream;
   the integration pass runs it. Note the one pre-existing lib
   failure above (sibling stories work, unwired registry entry).

## Honest gaps

* The themed header composes description + count into one meta
  line (§2) — they are separate elements only on the unthemed
  fallback. If the engine gains dedicated fields, split them.
* Tag archives share this template: the header shows the tag name
  + count with no "Tag" word anywhere (the eyebrow is a wordless
  orange rule). Acceptable — the URL and navbars carry the
  context — but a tag-specific eyebrow would need a template
  condition the engine does not have.
* The 481–768px band was not screenshotted (only 1920 and true
  390, as specified); the rules there are the theme's own mobile
  rules plus the category header/figure rules, and nothing in
  them is width-specific beyond the 768px breakpoint.
* `/search/label/<label>` pagination links point at
  `/category/<slug>` (the `base` built in `render_term_archive`,
  pre-existing behaviour): the links resolve to the same term,
  but the URL form changes when paging from a label URL.
