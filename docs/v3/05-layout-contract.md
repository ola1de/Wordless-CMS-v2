# WORDLESS v3 — 05. Layout Contract

**Status:** Layouts (Package B) contract. **Contract version:** `3.0.0`.
**Date:** 2026-12-04.
**Source:** Transformation Proposal v3, pp. 8, 11, 12 (themes, dashboard,
budgets); P0 contracts `01-design-tokens.md` (breakpoints 640/1024px,
`--wl-content-width: 720px`, `--wl-wide-width: 1140px`),
`02-plugin-manifest.md` (§4.3 templates, §6 activation),
`03-theme-contract.md` (§3 templates, §4 regions, §6 plugin-template
check), `04-document-model.md`.
**Applies to:** every theme (which declares its layouts), every page/post
(which may pick one), every plugin that ships pages (which registers its
layouts), and the kernel renderer (which enforces the rules below).
A theme that declares no layouts is still valid — it gets the kernel
default set (§3) with a warning, never an unstyled page.

## 1. What a layout is

A layout is a named arrangement of **regions** on a page. It answers three
questions, in this order:

1. **Which regions exist, and in what order?** — from the closed region
   set in §2.
2. **How wide is the content, and where does the sidebar sit?** — the
   grid in §4 and the per-page width/sidebar override in §5.
3. **Which template renders the content region?** — §6; a layout names
   at most one block-theme template, and the renderer falls back through
   the template hierarchy when it is absent.

A layout never invents content. The content region renders the page/post
(or the plugin's data); header/footer render the theme's parts; the
sidebar renders the theme's widgets (or, on the kernel fallback shell,
recent posts + categories — real data, never lorem ipsum).

## 2. Regions (closed set — normative)

| Region | Required in a layout | Renders |
|---|---|---|
| `header` | Yes, every layout | Logo/site title, primary menu, search, header buttons, announcement bar (§8). Present on every template (03 §4). |
| `hero` | No | A large introductory band (title, tagline, call to action). Only on layouts that declare it. |
| `content` | Yes, every layout | The page/post body, or the plugin's page data. Exactly one `content` region per layout. |
| `sidebar-left` | No | Widgets, at phone width stacked **below** the content (phone-first, §4.3). |
| `sidebar-right` | No | Widgets, at phone width stacked **below** the content. |
| `after-content` | No | Share links, related posts, author box. Only on Single Post / Page / Product / Course (§3 of 03). |
| `footer` | Yes, every layout | Secondary menu + copyright with the real site name and year (03 §4). |

- **Closed set:** a region name outside this table fails validation with
  `layout_region_unknown`, naming the region and the layout. A layout
  with no `content` region fails with `layout_no_content`; a layout
  with no `header` or no `footer` fails with `layout_regions_missing`
  (same code family as 03 §7).
- **Backward compatibility with 03 §4:** the regions object in
  `theme.json` (`wordless.regions`) uses the v2 name `sidebar` for the
  sidebar region. In a layout, `sidebar` is an alias for
  `sidebar-right`. A theme that declares `wordless.regions` but no
  `wordless.layouts` gets the kernel default layouts (§3), built from
  its declared regions.
- **No template may invent a region the theme does not declare.** The
  renderer scans every rendered template for region references
  (`wp:template-part {"slug": "<name>"}` and `data-wl-region="<name>"`)
  and flags any reference to a region the resolved layout does not
  declare (§7). A flagged region is **flagged, not silently rendered**:
  the page still renders (a missing region must never blank a page),
  but the HTML carries an `<!-- wordless-layout: undeclared region … -->`
  comment at the top of `<body>` and the theme page in the dashboard
  lists the flag. The flag names the region, the template, and the
  layout, so the owner can fix the theme or the layout.

## 3. Declaring layouts in a theme

In `theme.json`, under `wordless.layouts` — an array of layout objects.
A theme may declare zero layouts (kernel defaults apply, §3.1); a theme
that declares layouts must declare at least one layout whose `kinds`
include `single` and one whose `kinds` include `page`, or the import
validator warns `layout_kind_uncovered` (warning, not a refusal — the
kernel default covers the kind).

```json
"wordless": {
  "regions": {
    "header":   { "widgets": true,  "areas": ["logo", "menu", "search"] },
    "footer":   { "widgets": true,  "areas": ["menu", "copyright"] },
    "sidebar":  { "widgets": true,  "areas": ["widgets"] },
    "after-content": { "widgets": true, "areas": ["share", "related"] }
  },
  "layouts": [
    {
      "slug": "single-post",
      "name": "Single Post",
      "kinds": ["single"],
      "template": "single.html",
      "regions": ["header", "content", "sidebar-right", "after-content", "footer"],
      "grid": { "columns": 12, "gap": "24px", "maxWidth": "720px", "wideMaxWidth": "1140px" },
      "breakpoints": { "phone": 0, "tablet": 640, "desktop": 1024 },
      "width": "narrow"
    },
    {
      "slug": "landing",
      "name": "Landing",
      "kinds": ["page"],
      "template": "page.html",
      "regions": ["header", "hero", "content", "footer"],
      "grid": { "columns": 12, "gap": "24px", "maxWidth": "720px", "wideMaxWidth": "1140px" },
      "breakpoints": { "phone": 0, "tablet": 640, "desktop": 1024 },
      "width": "full"
    }
  ]
}
```

### 3.1 Field rules

| Field | Type | Required | Validation |
|---|---|---|---|
| `slug` | string | Yes | `^[a-z0-9][a-z0-9-]{0,62}$`; unique within the theme; reserved: `default` is the kernel's own slug and may not be declared |
| `name` | string | Yes | 1–60 chars, plain language |
| `kinds` | string[] | Yes | Non-empty subset of `home`, `single`, `page`, `archive`, `search`, `404`, `product`, `course`, `exam`, `profile`, `landing`; `landing` is a page kind (a full-width page) |
| `template` | string \| null | No (default `null`) | A template file name from 03 §3 (e.g. `single.html`); when set and the theme ships the file, the layout selects it (§6); when set and the file is absent, the kind default applies and the dashboard warns `layout_template_missing` |
| `regions` | string[] | Yes | Non-empty; every entry from the §2 closed set (or the `sidebar` alias); exactly one `content`; `header` first and `footer` last (the renderer enforces the order: header → hero → content/sidebar → after-content → footer, regardless of declaration order) |
| `grid.columns` | number | No (default `12`) | 1–12 |
| `grid.gap` | string | No (default `"24px"`) | A CSS length (`px`/`rem`/`em`), 0–64px equivalent |
| `grid.maxWidth` | string | No (default `"720px"`) | A CSS length; the narrow width; must equal the theme's `settings.layout.contentSize` when the theme declares one, or the validator warns `layout_width_mismatch` |
| `grid.wideMaxWidth` | string | No (default `"1140px"`) | A CSS length; the wide width; `>= maxWidth` |
| `breakpoints.phone` | number | No (default `0`) | Must be `0` (phone-first: the base styles are the phone styles) |
| `breakpoints.tablet` | number | No (default `640`) | Must equal the P0 token breakpoint (640) or the validator warns |
| `breakpoints.desktop` | number | No (default `1024`) | Must equal the P0 token breakpoint (1024) or the validator warns |
| `width` | string | No (default `"narrow"`) | One of `narrow`, `wide`, `full` (§5) |

### 3.2 Kernel default layouts (when a theme declares none)

The kernel ships one default layout per core kind, built on the P0
tokens (`--wl-content-width: 720px`, `--wl-wide-width: 1140px`,
breakpoints 640/1024). A theme with no `wordless.layouts` uses these,
and the theme page says so ("This theme declares no layouts — using the
kernel defaults").

| Slug | Name | Kinds | Regions | Width |
|---|---|---|---|---|
| `blog-home` | Blog Home | `home`, `archive` | header, hero, content, footer | wide |
| `single-post` | Single Post | `single` | header, content, sidebar-right, after-content, footer | narrow |
| `page` | Page | `page` | header, content, footer | narrow |
| `landing` | Landing | `page` | header, hero, content, footer | full |
| `search` | Search | `search` | header, content, footer | wide |
| `not-found` | Not Found | `404` | header, content, footer | narrow |

The default theme (`wordless-default`) declares exactly this set in its
own `theme.json`, so the shipped default and the kernel fallback agree.

## 4. The grid (normative)

- **Phone-first.** The base styles (no media query) are the phone
  layout: one column, regions stacked in §2 order, sidebar **below**
  the content. A layout that puts the sidebar beside the content on a
  phone fails review.
- **Tablet (≥640px):** the content column may widen; the sidebar stays
  below the content unless the layout's grid says otherwise. The kernel
  shell keeps the sidebar below content until desktop.
- **Desktop (≥1024px):** the grid applies: 12 columns by default, the
  content spans the content columns and the sidebar the sidebar
  columns (sidebar 4 columns, content 8, by default — `content 8 /
  sidebar 4` for a right sidebar, mirrored for left). The gap is
  `grid.gap`.
- **Widths:** `narrow` caps the page at `grid.maxWidth` (720px default);
  `wide` caps it at `grid.wideMaxWidth` (1140px default); `full` has no
  cap (100% with the theme's page padding). The width is a property of
  the *resolved* layout (§5), not of the template.
- **Tokens only.** Layout CSS uses the theme's tokens (`--wl-*` custom
  properties and the theme stylesheet) for colours, type and spacing.
  A layout never introduces its own colours, fonts, or a second
  breakpoint scale. The layout CSS the kernel emits on the fallback
  shell is under 2 KB uncompressed.
- **No horizontal scroll at 360px.** Every layout must render without
  horizontal overflow at 360px width (the smallest phone in the golden
  fixtures). A layout that overflows fails the release check.

## 5. Per-page layout choice (Writer Studio / page settings)

- **Storage:** one postmeta row per post/page, key `_wl_layout`, value
  a JSON string:
  `{"layout": "<slug>", "sidebar": "none"|"left"|"right", "width": "narrow"|"wide"|"full"}`.
  `sidebar` and `width` are optional; absent means "the layout's own
  default". The value is set through the existing generic postmeta
  endpoint (`PUT /api/posts/:id/meta`); the renderer parses it
  leniently — an invalid value is ignored with a warning, never a 500,
  and the kind default applies.
- **Picker:** Writer Studio's settings panel shows, for the post/page
  kind, the layouts whose `kinds` include that kind (theme layouts
  first, then active plugin layouts, then kernel defaults), a sidebar
  position control (None / Left / Right) and a width control
  (Narrow / Wide / Full), and a **live layout diagram** (§9) that
  updates as the controls change. The diagram is generated from the
  resolved layout, never hand-drawn, and it must match what the public
  page renders: same regions, same order, same sidebar side, same
  width. Saving the post saves the choice; the choice is per post/page,
  never global.
- **Override rules:** `sidebar: "none"` removes the sidebar region
  from the resolved layout; `"left"`/`"right"` replace the layout's
  sidebar side (or add one when the layout has none). `width` replaces
  the layout's `width`. An override never adds a region outside the
  §2 closed set, and never changes which template renders (§6).
- **Unknown layout slug:** if the stored slug names no layout in the
  active theme, no active plugin, and no kernel default (e.g. the
  theme was switched), the renderer falls back to the kind default and
  the editor shows "Layout '<slug>' is not available in the active
  theme — using <kind default>" with a one-click reset. The page is
  never unstyled and never blank.

## 6. Theme switching and template selection

- **Layout resolution order (highest first):** (1) the page's stored
  choice, when its slug resolves in the active theme or an active
  plugin; (2) the active theme's first layout whose `kinds` include the
  page kind; (3) the kernel default layout for the kind (§3.2).
  Switching theme therefore re-resolves every page through the new
  theme's layouts; a page whose stored layout does not exist in the new
  theme falls back to (2)/(3) — never an unstyled page, never a 404.
- **Block themes:** when the resolved layout names a `template` and the
  active theme ships that file, the renderer uses it instead of the
  kind-default template (e.g. a `landing` layout selects `page.html`
  for a page). When the named template is absent, the kind-default
  template hierarchy applies (03 §3.3) and the dashboard warns.
- **Classic themes / no template:** the kernel fallback shell renders
  the layout directly (§7): header, hero, content grid with sidebar,
  after-content, footer, with the layout CSS. This is the path the
  acceptance test exercises for the sidebar and width.
- **The layout is not the template.** A theme may ship one template
  used by several layouts (different widths/sidebars), and several
  templates may share one layout. The layout decides arrangement; the
  template decides markup inside the content region.

## 7. The renderer rules (normative)

1. Resolve the layout (§5, §6) before rendering. Resolution never
   fails: the worst case is the kernel default for the kind.
2. On the **fallback shell** path, render exactly the resolved
   layout's regions, in §2 order, with the layout CSS (§4). Header
   and footer come from the header/footer configuration (§8); the
   sidebar renders the theme's widgets when the theme declares them,
   otherwise recent posts + categories (real data). The after-content
   region renders share links / related posts when the page kind
   allows it.
3. On the **block template** path, the template renders the content;
   the layout selects the template (§6) and the renderer scans the
   rendered template for region references and flags undeclared ones
   (§2). The scan covers `wp:template-part` slugs and
   `data-wl-region` attributes. The flag is an HTML comment at the top
   of `<body>` (`<!-- wordless-layout: undeclared region "promo" in
   template "single" (layout "single-post") -->`) and a dashboard
   entry; the flagged region's content still renders.
4. **Budgets:** every layout must pass the proposal p. 12 budgets —
   public page < 300 KB total, public-page JS < 50 KB. The kernel
   shell ships **zero JavaScript of its own** (the only scripts on a
   public page are Kernel 3's PWA tags — `/wl-client.js`, ~0.7 KB,
   plus a ~130 B inline snippet — measured live: 879 B total); the
   layout CSS is < 2 KB. Weight is measured on the rendered page
   (HTML + CSS + JS + images) and reported per layout in the
   acceptance run (§10).
5. **Phone width first:** the shell is verified at 360px (no horizontal
   overflow, sidebar below content) before desktop is checked.

## 8. Header / footer builder (Appearance, not code)

Header and footer are regions in the layout contract, so they follow
the same rules — and they are editable from Appearance, never by
editing theme files.

- **Storage:** one site option, `wl_header_footer`, a JSON object:
  ```json
  {
    "logo": null,
    "menuLocation": "primary",
    "showSearch": true,
    "buttons": [{ "label": "Get started", "url": "/pricing" }],
    "announcementBar": { "text": "Admissions open for 2027", "url": "/school/admissions" }
  }
  ```
- **Fields:** `logo` — an R2 media key or site-relative URL, or `null`
  (site title text); external URLs forbidden. `menuLocation` —
  `"primary"` (header), `"secondary"` (footer), `"none"`. `showSearch`
  — boolean, renders the site search form in the header. `buttons` —
  0–3 buttons, each `{label 1–40 chars, url site-relative or https}`.
  `announcementBar` — `null` or `{text 1–140 chars, url?}`; renders
  above the header on every layout.
- **Validation:** an invalid value is rejected with the field named
  (`header_footer_bad_<field>`); the previous good value stays. The
  configuration applies to **all** layouts of the active theme (it is
  site chrome, not per-layout), and it is stored per site
  (`wl_site_options` for non-main sites).
- **Rendering:** on the fallback shell the header renders logo (or
  site title), tagline, primary menu when `menuLocation` is
  `"primary"`, search form when `showSearch`, and buttons; the footer
  renders the secondary menu when `menuLocation` is `"secondary"`,
  plus `© <year> <site name>` and the "Powered by Wordless" link. On
  the block-template path the theme's own header/footer parts render
  (the theme owns them); the announcement bar still renders above
  them when set, because it is site chrome.
- **API:** `GET /api/appearance/header-footer` and
  `PUT /api/appearance/header-footer` (`manage_options`). The Themes
  page (Appearance) hosts the editor; Writer Studio does not edit
  header/footer.

## 9. Layout presets per plugin (registration + fallback)

- **Registration hook (manifest):** a plugin declares its layouts in
  `wordless.json` under the optional `layouts` array (new optional
  field in 02 §2.2; see §9.1). Each entry is a full layout object in
  the §3 shape, plus the plugin it belongs to is implied by the
  manifest slug. The kernel validates the entries at install
  (`manifest_bad_layout` on a bad slug, unknown region, unknown kind,
  or missing `content` region). Unknown fields inside a layout entry
  are rejected, like every other manifest field.
- **Activation:** activating a plugin registers its layouts; the
  layouts appear in the Writer Studio picker for their kinds and in
  the theme/layouts API response with `source: "plugin"`.
  Deactivating a plugin hides its layouts in the same request (same
  lifecycle step as routes/menu withdrawal, 02 §6 step 6); a page
  whose stored layout belonged to the deactivated plugin falls back
  per §5 (kind default), never unstyled. Data is kept, like every
  other deactivation.
- **Theme lacks the plugin layout:** when the active theme has no
  layout for a plugin kind (e.g. no `course` layout while Edu is
  active), the **plugin's fallback layout** is used — a layout built
  on the theme's tokens (§4, no plugin-private colours), shipped by
  the plugin as its fallback. The dashboard says so: the theme page
  shows "Course pages use the Edu fallback layout — your theme does
  not ship one" (the same wording family as the template fallback in
  03 §3.3), and the layouts API marks the entry
  `fallbackInUse: true`. The precedence for a plugin kind is: (1)
  theme layout for the kind; (2) plugin's declared layout; (3) plugin
  fallback layout; (4) kernel default for the kind.
- **The three first-party presets** (what the plugin builders ship at
  P3/P4; the kernel already carries the fallbacks so the rule is
  provable before they land):

  | Plugin | Preset layout | Kinds | Regions | Width |
  |---|---|---|---|---|
  | Edu | Campus | `course`, `exam`, `profile` | header, hero, content, sidebar-right, footer | wide |
  | Market | Storefront | `product` | header, content, sidebar-right, after-content, footer | wide |
  | Socio | Community | `profile` | header, content, sidebar-left, after-content, footer | wide |

  The kernel fallback for each is the same shape with `source:
  "fallback"` and the plugin's name in the label ("Storefront
  (Market fallback)").
- **What the plugin builders must supply** (P3/P4, recorded here so
  the hook is not re-invented): the `layouts` array in their
  `wordless.json` (generated by `scripts/gen-first-party-manifests.mjs`
  — the generator must gain a layouts source, not a hand edit); the
  fallback template for each layout's kind (02 §4.3, already required);
  and the data contract their templates receive (P3/P4). The layout
  registry in `crates/wordless-layouts` (`PluginLayoutRegistry`) is
  the code that reads the manifest entries; the layouts API
  (`GET /api/themes/layouts`) is the code that merges theme + plugin +
  fallback and marks `fallbackInUse`.

### 9.1 Manifest `layouts` field (amendment to 02 §2.2)

New optional field, default `[]`:

| Field | Type | Default | Validation |
|---|---|---|---|
| `layouts` | object[] | `[]` | Each entry: `{ "slug", "name", "kinds", "template"?, "regions", "grid"?, "breakpoints"?, "width"? }` — the §3 shape. A bad entry fails with `manifest_bad_layout`, naming the field. |

## 10. Layout diagram (live, generated — normative)

- The dashboard shows a layout diagram for the active theme's
  layouts and for the resolved layout of the page being edited. The
  diagram is **generated from the resolved layout** (regions, sidebar
  side, width) — never hand-drawn, never a static image.
- The diagram's rows are: header (full width), hero (full width,
  only when declared), body (content + sidebar side by side on
  desktop, stacked on phone), after-content (full width, only when
  declared), footer (full width). Each box is labelled with its region
  name; the body row shows the content/sidebar column split (8/4) and
  the width label (Narrow 720px / Wide 1140px / Full).
- The diagram must match the public page: same regions, same order,
  same sidebar side, same width. The acceptance test checks this by
  comparing the diagram's region order against the rendered page's
  region order (§11).
- The diagram data is computed server-side (`GET /api/themes/layouts`
  returns a `diagram` per layout; the per-page choice re-computes it
  from the same code) and rendered by one shared admin component
  (`LayoutDiagram.tsx`), so the picker diagram and the theme-page
  diagram cannot drift apart.

## 11. Acceptance (what must be shown)

`scripts/acceptance-layouts.sh` runs locally against
`wrangler dev --local` and checks, over HTTP:

1. Create a page, pick a layout with a right sidebar (via the meta
   API, as Writer Studio does), publish it — the public page renders
   the layout: sidebar `<aside>` on the right of the content at
   desktop widths (grid CSS present), stacked below the content at
   phone widths (phone-first base CSS present, no horizontal overflow
   at 360px — checked from the CSS, since no live browser exists in
   this VM).
2. The public page's region order matches the layout diagram's region
   order (header → content → sidebar → footer).
3. Switch theme (block → classic and back): the page falls back to a
   declared layout in the new theme, never an unstyled page.
4. An undeclared region in a template is flagged (HTML comment +
   dashboard entry), not silently rendered.
5. Header/footer builder: an announcement bar + button set through
   the API appears on the public page; turning search off removes the
   search form.
6. Plugin layouts: a fabricated active Market instance (manifest with
   a Storefront layout) appears in the layouts API with
   `source: "plugin"`; removing it hides the layout; with no theme
   layout for `product`, the Storefront fallback is used and flagged
   `fallbackInUse: true`.
7. Budgets: the rendered layout pages measure < 300 KB total and
   < 50 KB JS. (The shell itself adds no JS of its own; the only
   scripts on a public page are Kernel 3's PWA tags — `/wl-client.js`,
   ~0.7 KB, plus a ~130 B inline service-worker registration
   snippet — measured live: 879 B total. An earlier draft of this
   contract said "zero JS"; that was wrong and is corrected here.)
8. `cargo test`, `npm test` (admin), `npm run test:golden` stay green.

## 12. What "fails" means (summary)

| Failure | When |
|---|---|
| `layout_region_unknown` | A layout declares a region outside the §2 closed set |
| `layout_no_content` | A layout has no `content` region (or more than one) |
| `layout_regions_missing` | A layout has no `header` or no `footer` |
| `layout_kind_uncovered` | (warning) No declared layout covers `single` or `page` |
| `layout_template_missing` | (warning) A layout's named template file is absent from the theme |
| `layout_width_mismatch` | (warning) `grid.maxWidth` differs from the theme's `settings.layout.contentSize` |
| `layout_region_undeclared` | A rendered template references a region the resolved layout does not declare (flag, §2/§7) |
| `manifest_bad_layout` | A plugin manifest `layouts` entry breaks §3.1 |
| `header_footer_bad_<field>` | A header/footer setting breaks §8 validation |
| `theme_layouts_missing` | (warning, never a refusal) A theme declares no layouts — kernel defaults apply |

## 13. Conformance checklist (for theme + plugin builders)

- [ ] Layouts declared in `theme.json` (`wordless.layouts`); regions declared (`wordless.regions`, 03 §4).
- [ ] Every layout has header + content + footer; exactly one content.
- [ ] Phone-first grid; sidebar below content under 1024px; no horizontal overflow at 360px.
- [ ] Per-page picker + live diagram in Writer Studio; diagram matches the public page.
- [ ] Theme switch re-resolves layouts; no unstyled page.
- [ ] Undeclared template regions are flagged, not silently rendered.
- [ ] Header/footer editable from Appearance; announcement bar, search, buttons, menu location.
- [ ] Plugin layouts register on activation, hide on deactivation; fallback layout used and disclosed when the theme lacks one.
- [ ] Budgets: public page < 300 KB, JS < 50 KB, layout CSS < 2 KB.
