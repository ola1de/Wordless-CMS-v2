# WORDLESS v3 — 03. Theme Contract

**Status:** P0 contract. **Contract version:** `3.0.0`. **Date:** 2026-12-04.
**Source:** Transformation Proposal v3, pp. 8, 11 (themes, dashboard design
system); v2 facts: `crates/wordless-themes` (theme.json v1–v3 engine, ZIP
import, registry, customizer v1, default theme with 7 templates),
`admin/src/pages/ThemeEditor.tsx` (kind dropdown defaults to `block` and
hard-fails classic themes — see §2.3), `themes/wordless-default/`.
**Applies to:** every theme, first-party starter themes (Journal, Campus,
Storefront, Community, Blank Canvas) and third-party themes (Package C).
A theme missing any part of §2 fails validation before activation — the
dashboard says so, instead of the site discovering it later.

## 1. A theme is a package with four parts

| Part | Defined in | Missing part means |
|---|---|---|
| Design tokens | §2 (`theme.json` `settings` + token map) | Activation refused: `theme_tokens_missing` |
| Templates | §3 (named, required list) | Activation refused: `theme_template_missing` (or fallback, §6) |
| Regions | §4 (header/footer/sidebar/after-content) | Activation refused: `theme_regions_missing` |
| Customizer schema | §5 (declared settings, live preview) | Activation refused: `theme_customizer_missing` |

- **Package layout** (ZIP, after the single-top-level-folder strip):
  `style.css` (header required), `theme.json` (v3; v1/v2 accepted with the
  documented gaps in `docs/themes/theme-support.md`), `templates/*.html`,
  `parts/*.html`, `assets/*` (optional). Maximum ZIP 50 MB / 10,000 files
  (v2 M11 limits, unchanged).
- **Identity:** `style.css` header fields `Theme Name`, `Version`
  (semver), `Author`, `Text Domain` (= theme slug). The slug is
  `^[a-z0-9][a-z0-9-]{0,62}$`. The slug in `theme.json` (if present) must
  match the `Text Domain`; a mismatch fails with `theme_slug_mismatch`.

## 2. Design tokens

### 2.1 Token binding

- A theme's tokens are declared in `theme.json` under `settings`, and the
  engine generates CSS custom properties from them (v2: preset vars, fluid
  `clamp()`, global + per-block styles, cyrb53 hash for `?v=`).
- The theme **must** map every token in `01-design-tokens.md` §2–§4
  (colours, type scale, spacing, radius, shadow) to a value. It may change
  the values; it may not rename tokens, drop a token, or add a token
  outside the `--wl-` namespace.
- Token values must satisfy the rules in `01-design-tokens.md`: one accent,
  no gradients/glass/glow, AA contrast in both light and dark, both light
  and dark values for every colour. A theme that supplies only light values
  fails with `theme_tokens_dark_missing`.
- **Validation:** at import, the engine resolves the full token set and
  reports the first missing/invalid token by name
  (`theme_token_invalid: --wl-color-accent …`). Import does not proceed
  with a partial token set.

### 2.2 Starter themes (v3 launch, proposal p. 8)

| Theme | Slug | For | Must ship |
|---|---|---|---|
| Journal | `journal` | Editorial blog/magazine (Writer sites) | All §3 templates; serif headline option |
| Campus | `campus` | Edu default | Notice board, admissions banner, results-checker entry point (regions, §4); `course`, `exam` templates or fallbacks (§6) |
| Storefront | `storefront` | Market default | Product grid, cart drawer, checkout clarity; `product` template or fallback |
| Community | `community` | Socio default | Profile header, feed column, member directory; `profile` template or fallback |
| Blank Canvas | `blank-canvas` | Owners building their own look | Minimal tokens + all §3 templates, no opinionated sections |

- A starter theme is a conformant theme like any other; "starter" only
  means it ships with the product. No starter theme may hard-code a
  plugin's colours or layout — plugin pages use tokens (§2.1), so an Edu
  timetable and a Market product page look like they belong to the same site.

### 2.3 Theme kind is derived, never chosen (v2 bug fix, normative)

- **v2 bug (diagnosed 2026-11-21):** `ThemeEditor.tsx` defaulted the
  "Theme kind" dropdown to `"block"`, and `import_theme` hard-required
  `theme.json` at the ZIP root — a classic theme (e.g. `ngo-formula.0.1.0.zip`,
  which genuinely has no `theme.json`) failed with a hard error because
  the user guessed the kind wrong.
- **v3 rule:** there is no kind dropdown. The import route extracts the
  ZIP once, checks for `theme.json` at the root, and dispatches: present →
  block import; absent but `style.css` present → classic import (stylesheet
  imported, PHP analysed never executed, per-file conversion report).
  A ZIP with neither `style.css` nor `theme.json` fails with
  `theme_no_theme_files` ("This ZIP has no style.css or theme.json, so it
  cannot be imported as a theme."). The import result message states which
  path was taken ("Imported as a classic theme — theme.json was not found").
- **Contract consequence:** `kind` (`"block"` | `"classic"`) is a
  *derived, read-only* property of an installed theme, reported by the API
  and shown in the UI. It is never an input. The existing regression test
  `rejects_block_import_without_theme_json` must be updated at P1/P2 to
  the new behaviour (a no-`theme.json` ZIP now imports as classic instead
  of erroring).

## 3. Templates (named, required)

### 3.1 Required templates (core)

Every theme must ship all of these, as `templates/<name>.html`:

| Template | File | Route / use |
|---|---|---|
| Home | `templates/home.html` | `/` — the front page / post list |
| Single Post | `templates/single.html` | `/<slug>` — one post |
| Page | `templates/page.html` | `/<page-slug>` — one page |
| Archive | `templates/archive.html` | `/category/<slug>`, `/tag/<slug>`, `/author/<name>`, date archives |
| Search | `templates/search.html` | `/search?q=…` |
| 404 | `templates/404.html` | Unknown paths; must be a real designed page, not a bare message |
| Index | `templates/index.html` | Fallback for any of the above when a more specific template is missing *within* the theme (see §3.3) |

- Template files are block templates (v2: `wp:template-part`,
  `wp:query`, `wp:post-template`, `wp:post-title`, `wp:post-content`, …).
  Patterns (`wp:pattern`) are recorded and rendered (v2 M10 pattern
  support); a template that is only patterns with no post loop renders
  an empty page — the import validator warns
  (`theme_template_no_loop`) when a Home/Archive template contains no
  query loop.
- **Theme gallery:** the dashboard shows a real preview of *each*
  template, not one screenshot of the homepage. Previews are rendered
  from the theme against the site's own content (or the golden fixtures
  when the site has none).

### 3.2 Plugin templates (required when the plugin is active)

| Template | File | Plugin | Route / use |
|---|---|---|---|
| Product | `templates/product.html` | Market | `/shop/<product-slug>` |
| Course | `templates/course.html` | Edu | `/school/courses/<slug>` |
| Exam | `templates/exam.html` | Edu | `/school/exams/<slug>` (taking an exam; the timed-exam UI) |
| Profile | `templates/profile.html` | Socio (and Edu parent view) | `/members/<username>` |
| Membership | `templates/membership.html` | Membership | `/membership/plans` (plans page + member's current subscription) |
| Newsletter | `templates/newsletter.html` | Newsletter | `/newsletter/subscribe` (public subscribe page) |
| Form | `templates/form.html` | Forms | `/forms/<form-slug>` (public form page) |
| Event | `templates/event.html` | Events | `/events/<event-slug>` (public event page + booking) |

- A theme is **not** required to ship plugin templates to be activated on
  a site without those plugins. The check happens at **plugin activation**
  (see §6): activating Edu/Market/Socio checks the active theme for the
  templates that plugin needs.
- If the theme ships a plugin template, it must use the theme's tokens and
  regions (§2, §4) and must render the plugin's data through the plugin's
  declared data contract (P3/P4: each plugin documents the fields its
  templates receive; a template referencing an undeclared field fails
  validation with `theme_template_unknown_field`).

### 3.3 Fallback-template rule (normative)

- **Within a theme:** if `home.html` (or any named template) is missing,
  `index.html` renders instead. `index.html` is the only intra-theme
  fallback, and it is required.
- **Across theme/plugin:** if the active theme lacks a plugin template the
  active plugin needs, the **plugin supplies its own fallback template**,
  built on the same tokens (see `02-plugin-manifest.md` §4.3). The site
  never shows an unstyled page. The dashboard tells the owner a fallback
  is in use: the theme page shows "Product page uses the Market fallback
  template — your theme does not ship one" with a link to the fallback.
- **Fallback precedence (highest first):** (1) theme's plugin template;
  (2) plugin's fallback template; (3) theme's `index.html`; (4) kernel
  minimal page (title + content, tokens only — never a blank page, never
  a stack trace).
- **Failure:** if the plugin's fallback template is itself missing or
  invalid, plugin activation fails with `manifest_missing_template`
  (§4.3 of `02-plugin-manifest.md`). A missing template is an activation
  failure, never a runtime blank page.

## 4. Regions

Declared in `theme.json` under `wordless.regions` (new in v3.0; v2 themes
without it get the default below, with a warning):

```json
"wordless": {
  "regions": {
    "header":   { "widgets": true,  "areas": ["logo", "menu", "search"] },
    "footer":   { "widgets": true,  "areas": ["menu", "copyright"] },
    "sidebar":  { "widgets": true,  "areas": ["widgets"] },
    "after-content": { "widgets": true, "areas": ["share", "related"] }
  }
}
```

| Region | Required | Rules |
|---|---|---|
| `header` | Yes | Present on every template. Contains site title/logo + primary menu. `widgets: true` means the owner may add widgets; `false` means fixed. |
| `footer` | Yes | Present on every template. Contains secondary menu + copyright with the real site name and year. |
| `sidebar` | No (may be `null`) | If present, declares which templates show it (`"templates": ["single", "page"]`). A theme with no sidebar declares `"sidebar": null` explicitly — silence is not a declaration. |
| `after-content` | No (may be `null`) | Share links, related posts, author box. Only rendered on Single Post / Page / Product / Course. |

- **Widget support:** a region with `"widgets": true` accepts widgets from
  the kernel widget list (search, menu, recent posts, categories — the
  list is closed in v3.0; plugins may not inject widgets into a region
  unless the plugin's manifest declares it and the region allows it).
- **Layout diagram:** the dashboard shows a layout diagram of the active
  theme (header/footer/sidebar/after-content boxes with their widget
  support) so an owner can see where things go before adding them. The
  diagram is generated from the declared regions, never hand-drawn.
  Layouts as a whole — named arrangements of these regions, grids,
  breakpoints, per-page choice, plugin presets, and the header/footer
  builder — are defined in `05-layout-contract.md`; this section is the
  region half of that contract, and the two documents are read together.
- **Validation:** a theme with no `header` or no `footer` region fails
  with `theme_regions_missing`. A region name outside the four above fails
  with `theme_region_unknown`.

## 5. Customizer schema

Every setting the owner can change is declared by the theme and rendered
by the dashboard with live preview. **No settings page that changes
nothing visible.**

### 5.1 Schema shape

In `theme.json` under `wordless.customizer`, an array of setting objects:

```json
{ "key": "logo", "type": "image", "label": "Logo", "default": null,
  "section": "Site identity", "livePreview": true }
```

| Field | Type | Required | Validation |
|---|---|---|---|
| `key` | string | Yes | `^[a-z][a-z0-9_]{0,39}$`; unique within the theme; reserved keys: `logo`, `siteTitle`, `tagline` (kernel-owned, a theme may not redeclare them) |
| `type` | string | Yes | One of `color`, `font`, `image`, `text`, `boolean`, `select`, `number`, `range` |
| `label` | string | Yes | 1–60 chars, plain language |
| `default` | any | Yes | Must match `type` (see §5.2); `null` allowed only for `image` |
| `section` | string | Yes | 1–40 chars; groups settings in the customizer |
| `livePreview` | boolean | No (default `true`) | `false` only when a live preview is genuinely impossible (must be justified in `help`) |
| `options` | string[] | Only for `select` | 2–20 options, each 1–60 chars |
| `min` / `max` / `step` | number | Only for `number`/`range` | `min < max`; `step > 0` |
| `help` | string | No | 1–200 chars, shown under the control |

### 5.2 Type rules

| Type | Value | Validation |
|---|---|---|
| `color` | string, hex `#RRGGBB` | Must be a valid hex colour; must map onto a token (the setting changes a token value, it does not create a free colour) |
| `font` | string | One of the font stacks in `01-design-tokens.md` §3.1, or a self-hosted font the theme bundles (path under `assets/fonts/`); a Google-Fonts URL is forbidden in v3.0 (external font fetch counts against the budget and leaks visitor data) |
| `image` | string \| null | R2 media key or site-relative URL; external URLs forbidden |
| `text` | string | 0–200 chars, no HTML |
| `boolean` | boolean | — |
| `select` | string | Must be one of `options` |
| `number` / `range` | number | Within `min`/`max`, on `step` |

- **Storage:** saved values live in `wp_options` as
  `wl_theme_variation_<slug>` (v2 rule, unchanged), merged by slug; the
  variation is per-site (`wl_site_options` for non-main sites, v2 P12).
  Preview uses a 30-minute server-side token (`?wl_preview=`, never
  cached, no JS injection — v2 M5 rule, unchanged).
- **Live preview:** changing a setting updates the preview without a save
  (v2 customizer behaviour). A setting with `livePreview: false` must
  still show its effect after save; a setting that changes nothing visible
  after save is a contract violation and the theme fails review.
- **Unknown setting keys** in a saved variation are ignored on read and
  pruned on the next save (never an error, never rendered).

## 6. Plugin-template check at activation (normative)

On plugin activation, the kernel:

1. Reads the plugin's `templates` list from its manifest.
2. Checks the active theme for each listed template file.
3. For each missing template, checks the plugin ships its fallback
   (§3.3). If yes: activation proceeds, the dashboard records
   "fallback in use" for that template, and the owner is told.
   If no: activation fails with `manifest_missing_template`.
4. Records the outcome per template (`theme` | `fallback`) in
   `wl_extension_instances` so the theme page can show it.

## 7. What "fails" means (summary)

| Failure | When |
|---|---|
| `theme_no_theme_files` | ZIP has neither `style.css` nor `theme.json` |
| `theme_slug_mismatch` | `theme.json` slug ≠ `style.css` Text Domain |
| `theme_tokens_missing` / `theme_token_invalid` | Token set incomplete or a value breaks §2 / `01-design-tokens.md` |
| `theme_tokens_dark_missing` | A colour has no dark value |
| `theme_template_missing` | A §3.1 required template (or `index.html`) is absent |
| `theme_template_no_loop` | Home/Archive template has no query loop (warning, not a refusal — but the theme gallery must show the empty result honestly) |
| `theme_template_unknown_field` | A plugin template references a field the plugin does not declare |
| `theme_regions_missing` / `theme_region_unknown` | Header/footer absent, or an unknown region name |
| `theme_customizer_missing` | No `wordless.customizer` array (a theme with no customisable settings declares `"wordless": { "customizer": [] }` explicitly) |
| `manifest_missing_template` | Plugin fallback template missing at activation |

## 8. Conformance checklist (for P1/P2 builders)

- [ ] All four parts present (§1); kind is derived, never a dropdown (§2.3).
- [ ] Every token mapped, both themes, AA contrast (§2).
- [ ] All §3.1 templates ship; `index.html` is the fallback; plugin
      templates or fallbacks per §6.
- [ ] Regions declared; layout diagram generated from them (§4).
- [ ] Every customizer setting has a visible effect with live preview (§5).
- [ ] Golden snapshots: each template rendered for each golden site;
      a template change without an approved reason fails the release.
