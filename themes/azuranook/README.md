# Azuranook (`azuranook`)

Replica of the Azura Nook Blogger template — the live Nigerian news
blog at https://myazuranook.blogspot.com/ ("Azura Nook": tech,
fashion, education, health, crypto, scholarships, entertainment,
sports, politics). Montserrat on a grey page, deep-blue navbars,
orange label chips, a five-across Trending strip and a fixed
breaking-news ticker at the bottom.

A WORDLESS v3 block theme (contract `docs/v3/03-theme-contract.md`).
It renders the blog and every suite — Edu, Market and Socio — on
the same tokens, so a course, a product and a profile all look like
they belong to the same site.

The full story — what the source template contains, what the
replica keeps, what was substituted and what the importer still
cannot carry over — is in `docs/v3/11-azuranook-replica.md`. The
import of the exact source file is proven in
`crates/wordless-blogger/tests/azuranook.rs`.

## Source

The original file is `theme-5761540174949754271_0_kki5.xml`
(514 KB, 3,512 lines): 23 sections, 46 widgets, a 155,929-char
skin with no `<Variable>` definitions, 73 includables in the Blog
widget. Import that file (Appearance → Themes → Import Blogger
XML) to get the full 23-section layout document with the real
logo URL, links and widget settings; this bundled theme ships the
same chrome, skin and templates, and activates out of the box.

## Layouts

| Layout | Kinds | Template | Width |
|---|---|---|---|
| Azuranook Home | home, archive | `home.html` | wide |
| Single Post | single | `single.html` | narrow |
| Page | page | `page.html` | narrow |
| Search | search | `search.html` | wide |
| Not Found | 404 | `404.html` | narrow |
| Product | product | `product.html` | wide |
| Course | course | `course.html` | wide |
| Exam | exam | `exam.html` | narrow |
| Profile | profile | `profile.html` | wide |

## Widget areas

Named areas inside the theme's regions. Fill them from the Layout
editor (Appearance → Themes → Widget areas); the diagram on the
Themes page is generated from these declarations. The home page
also carries the template's own slots — `running-text`,
`menu-mobile`, `navbar-first`, `navbar-second`, `top-ads`,
`top-popular`, `sidebar-desk`, `sidebar`, `sidebar-post-desk`,
`sidebar-post`, `populertab1`, `footer1`, `footer2`, `footer3`,
`breakingnews` — which the theme's shipped `layout.json` fills on
a fresh activation (see below); the area names match the layout
document's section ids.

| Region | Widget areas |
|---|---|
| `header` | `logo`, `menu`, `search`, `header-ad` |
| `footer` | `menu`, `about`, `copyright` |
| `sidebar` | `widgets`, `newsletter` |
| `after-content` | `share`, `related`, `author` |

## Logo

The logo is the Header widget's image, not a hard-coded file:
swap it in the customiser (Site identity → Logo) or in the Layout
editor (header-logo section → Header gadget → Logo image). The
theme ships `layout.json` — the original template's 23 sections /
46 widgets — so a fresh activation already shows the self-hosted
logo, `/assets/images/azura-nook-header.png` (the blog's own header
image, 550x98, shipped with this theme), plus the navbars, sidebar
gadgets, tickers and footer columns; everything stays editable in
the Layout editor afterwards.

## Self-hosted assets

Everything the theme would otherwise pull from a third party is
served by WORDLESS itself (Dec 2026 rule — see
`docs/v3/11-azuranook-replica.md` §7):

- `assets/fonts/` — Montserrat latin 400/600/700 (SIL OFL), loaded
  from `/assets/fonts/…`, never from Google Fonts.
- `assets/images/azura-nook-header.png` — the blog's own header
  logo, served from `/assets/…`.
- The Worker route `GET /assets/:dir/:file` serves a theme's assets
  for the active theme only, from R2 (`themes/<slug>/assets/…`) or,
  for this theme, from the embedded constants in the registry.
  Only media/font extensions serve; theme source never does.

## Suite variants

Each suite renders through this theme's own templates — no plugin
fallback is needed while this theme is active.

| Suite | Templates | Widget areas |
|---|---|---|
| `edu` | `course.html`, `exam.html` | `course-list` |
| `market` | `product.html` | `featured-products` |
| `socio` | `profile.html` | `member-directory` |

## Deliberate deviations (recorded, not hidden)

- The navbar and the breaking-news ticker keep the original's blue
  `linear-gradient` — the token rules forbid gradients, but this is
  a replica and the gradient *is* the original's look.
- Montserrat is self-hosted (Dec 2026 rule): the latin 400/600/700
  woff2 files live in `assets/fonts/` and load from `/assets/…`,
  never from Google Fonts. Rubik's files were removed 5 Dec 2026 —
  the theme never names Rubik. The imported `style.css` self-hosts
  the same way — see
  `docs/v3/11-azuranook-replica.md` § Self-hosting.
- The home page's hero slider is WORDLESS-native (first 5 latest
  featured posts, CSS scroll-snap, no script) — derived from the
  live blog's behaviour, not the source file, whose "Slider" gadget
  is an empty ad comment. The hero is a large photo with a red
  "LATEST UPDATES" badge, a blue category strip, a white title over
  the image, dots and prev/next chevrons, plus a blue "More Updates"
  strip with bullet headlines underneath; the home stream shows
  label + title + date only, never an excerpt.
- The dark (Night) mode switch is a checkbox styled by CSS
  (`body:has(#modedark:checked)`); the original's JavaScript is
  stripped by the renderer, so there is no script behind it. The
  search box and the single-post "Latest updates — UPDATE" card
  dismiss the same way (CSS checkbox toggles).
- The running-text and breaking-news tickers are server-rendered
  recent-post lists, not the original's jQuery/Blogger-feed
  marquee — same bar, same headlines, no script. The header ticker
  is a blue-gradient pill at the right of the top bar; the
  breaking-news bar is a normal in-flow bar in the footer, never
  fixed to the bottom of the viewport.
- The seeded navbar lists are curated from the live blog, not the
  template file: navbar-first is "Latest Update, Crypto, Fashion,
  Tech" and navbar-second is "Tips, #crypto, #educational, #fashion,
  #tech" (the file's Label2/Label4 lists carry Health & Fitness,
  Scholarships and News-era labels the live blog no longer shows).
  Likewise "Most Popular Tags" is Fashion, Crypto, Tech,
  Educational in the live blog's order, and the footer link lists
  hold exactly the 5 social links and the 3 Services links (the
  file's LinkedIn/TikTok/WhatsApp `#` duplicates are dropped;
  the renderer does not honour `shownum`, so the layout cleanup
  alone stops the duplication).
