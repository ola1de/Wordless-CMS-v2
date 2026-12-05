# Wordless themes

The shipped theme set. Every theme is a complete package — header and
footer styles, page / post / home layouts, widget areas, colour palette,
typography, and suite variants for Edu, Market and Socio — and every
theme is editable from the admin customizer with live preview.

| Theme | Slug | For |
|---|---|---|
| Wordless | `wordless-default` | General blog (the default) |
| Journal | `journal` | Editorial blog / news |
| Campus | `campus` | School (Edu default) |
| Storefront | `storefront` | Shop (Market default) |
| Community | `community` | Social (Socio default) |
| Portfolio | `portfolio` | Portfolio + social |
| Blank Canvas | `blank-canvas` | Minimal starter for a custom look |

## What every theme ships

- The 7 core templates (`home`, `single`, `page`, `archive`, `search`,
  `404`, `index`) and all 8 plugin templates (`product`, `course`,
  `exam`, `profile`, `membership`, `newsletter`, `form`, `event`), so
  a suite page never needs the plugin fallback template while any
  shipped theme is active (contract 03 §3.3).
- Layouts for the core kinds plus `product`, `course`, `exam` and
  `profile` (contract 05 §3).
- Named widget areas in `wordless.regions` (header / footer / sidebar /
  after-content) and per-suite areas in `wordless.suites`:
  `edu` (course, exam), `market` (product), `socio` (profile).
  The Layout editor fills these areas; the Themes page shows them.
- A 12-setting customizer schema (`wordless.customizer`, contract 03
  §5.1) with live preview.

## Customizer mapping

One mapping for the whole set (implemented in Rust as
`wordless-themes::customizer::apply_schema_setting`, mirrored in
`admin/src/lib/themeCustomizer.ts`):

| Setting | Maps to |
|---|---|
| `accent_color`, `primary_color`, `surface_color`, `ink_color` | Palette rows `accent`, `primary`, `surface`, `contrast` |
| `headline_font`, `body_font` | Font families `serif`, `base` |
| `header_layout` (`inline` / `centred` / `stacked`) | `settings.custom` `header-direction` + `header-align`, as CSS values (`row`/`flex-start`, `column`/`center`, `column`/`flex-start`) |
| `footer_columns` (`1`–`4`) | `settings.custom` `footer-columns` (number, used by `repeat(var(--wp--custom--footer-columns, 3), 1fr)`) |
| `show_search`, `show_tagline` | `settings.custom` `show-search` / `show-tagline` (`block` / `none`) |
| `sidebar_position` (`right` / `left` / `none`) | `settings.custom` `sidebar-position`; the worker also reads it as the site-wide default sidebar side for layout resolution — a page's stored `_wl_layout` choice still wins |
| `content_width` (560–880, step 8) | `settings.layout.contentSize` |
| `section_spacing` (16–64, step 4) | `settings.custom` `section-gap` (`"32px"`) |

`settings.custom` values are emitted by the theme.json engine as
`--wp--custom--*` custom properties on `:root`, so the theme's
`style.css` consumes them with `var()`. That is why the select and
boolean settings translate to literal CSS values instead of being
stored as words the CSS cannot use.

## Plugin gating

Themes never query a plugin. Suite templates render the plugin's data
as the post (title + content); when a plugin is inactive its routes,
nav and templates are absent, and the theme ships zero bytes for it
(contract 01 §9). A theme with no template for a plugin kind falls
back to the plugin's own fallback template (03 §3.3) — with this set
that never happens, because every theme ships every plugin template.

## Quality bar

- One accent family per theme; flat opaque colours only — no
  gradients, no glassmorphism, no glow (contract 01 §6).
- Type scale from `theme.json`; weights 400/600/700 only.
- Asymmetric where it earns it (Journal's lead story, Portfolio's
  title-led grid); plain rule lines instead of card grids everywhere.
- Phone-first: one column under 640px, sidebar below content, footer
  in one column, no horizontal overflow at 360px.

## Regenerating

`python3 scripts/gen-theme-pack.py` rebuilds this set from the spec in
that file (theme.json surface, parts, plugin templates, new-theme
files). Hand-written CSS in the existing themes is preserved — the
script only appends the customizer/suite block. Check the diff before
committing, as with any generated file.
