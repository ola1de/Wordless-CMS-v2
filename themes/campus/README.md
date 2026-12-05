# Campus (`campus`)

School — the Edu default. Notice board, admissions banner, results-checker entry point.

A Wordless v3 block theme (contract `docs/v3/03-theme-contract.md`). It renders the blog and every suite — Edu, Market and Socio — on the same tokens, so a course, a product and a profile all look like they belong to the same site.

## Layouts

| Layout | Kinds | Template | Width |
|---|---|---|---|
| School Home | home, archive | `home.html` | wide |
| Single Post | single | `single.html` | narrow |
| Page | page | `page.html` | narrow |
| Landing | page | `page.html` | full |
| Search | search | `search.html` | wide |
| Not Found | 404 | `404.html` | narrow |
| Product | product | `product.html` | wide |
| Course | course | `course.html` | wide |
| Exam | exam | `exam.html` | narrow |
| Profile | profile | `profile.html` | wide |

## Widget areas

Named areas inside the theme's regions. Fill them from the Layout editor (Appearance → Themes → Widget areas); the diagram on the Themes page is generated from these declarations.

| Region | Widget areas |
|---|---|
| `header` | `logo`, `menu`, `search` |
| `footer` | `menu`, `about`, `copyright` |
| `sidebar` | `notice-board`, `widgets` |
| `after-content` | `share`, `related`, `author` |

## Suite variants

Each suite renders through this theme's own templates — no plugin fallback is needed while this theme is active.

| Suite | Templates | Widget areas |
|---|---|---|
| `edu` | `course.html`, `exam.html` | `notice-board`, `results-checker`, `course-list` |
| `market` | `product.html` | `featured-products` |
| `socio` | `profile.html` | `member-directory` |

## Customizer settings

Every setting below is editable in Appearance → Themes → Customizer, with live preview. The mapping to theme.json settings is the same for every theme in the set.

| Setting | Type | Section | Default | Effect |
|---|---|---|---|---|
| `accent_color` | `color` | Colours | `#14532D` | Palette `accent` |
| `primary_color` | `color` | Colours | `#1D6B45` | Palette `primary` |
| `surface_color` | `color` | Colours | `#F8FAFC` | Palette `surface` |
| `ink_color` | `color` | Colours | `#14261C` | Palette `contrast` |
| `headline_font` | `font` | Typography | `Georgia, "Times New Roman", serif` | Font family `serif` (headings) |
| `body_font` | `font` | Typography | `system-ui, -apple-system, "Segoe UI", sans-serif` | Font family `base` (body) |
| `header_layout` | `select` | Header & footer | `inline` | Header direction + alignment (CSS values) |
| `footer_columns` | `select` | Header & footer | `3` | Footer grid column count |
| `show_search` | `boolean` | Header & footer | `true` | Header search box on/off |
| `show_tagline` | `boolean` | Header & footer | `true` | Site tagline on/off |
| `sidebar_position` | `select` | Layout | `right` | Default sidebar side (page choice wins) |
| `content_width` | `range` | Layout | `720` | Reading-column width (`layout.contentSize`) |
| `section_spacing` | `range` | Layout | `32` | Space above/below main content |

## How to extend

1. Copy this theme's folder to a new slug and rename the `Theme Name` / `Text Domain` in `style.css` to match.
2. Change the palette in `theme.json` — every colour, including the suite pages, follows it.
3. Add a widget area by naming it in `wordless.regions` and marking the container with `data-wl-widget-area="<name>"` in the template or part.
4. Add a layout in `wordless.layouts` (header + content + footer, exactly one `content`); the picker and the live diagram pick it up with no code change.
5. Keep the contract: no gradients, no glass, no second accent, weights 400/600/700, one H1 per page.
