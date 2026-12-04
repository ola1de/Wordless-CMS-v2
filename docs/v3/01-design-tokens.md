# WORDLESS v3 — 01. Design Tokens

**Status:** P0 contract. **Contract version:** `3.0.0`. **Date:** 2026-12-04.
**Source:** Transformation Proposal v3, pp. 8, 11–12 (theme contract, dashboard
design system, anti-AI-look rules, budgets).
**Applies to:** every dashboard screen, every theme template, and every plugin
page (Writer, Edu, Market, Socio, SEO, Forms, Analytics). A plugin page that
does not use these tokens is non-conformant and fails the golden-site tests.

## 1. Authority and versioning

- The token set in this document is the single source of truth. Themes and
  plugins **reference tokens, never hard-code** colour, type, spacing, radius
  or shadow values. A literal hex colour, `px` font size, or `box-shadow`
  outside this file (or a theme's `theme.json`, which must map 1:1 onto it)
  is a contract violation.
- Tokens are published as CSS custom properties on `:root` with the prefix
  `--wl-` (e.g. `--wl-color-accent`). The dashboard and the public site use
  the same names; a theme may change the *values* through its `theme.json`
  (see `03-theme-contract.md`), never the names.
- **Versioning:** `contractVersion` is a semver string (`"3.0.0"`).
  Minor additions (new optional token) are backwards-compatible. Removing or
  renaming a token, or changing a token's meaning, is a **major** bump and
  requires every theme and plugin to re-declare compatibility (see
  `02-plugin-manifest.md` §2, `requiredKernel`, and `03-theme-contract.md` §2).
- **What "fails" means:** a theme or plugin that references an undefined
  token, or ships a literal value where a token is required, fails
  validation at import/activation time with the token name and file/line.
  It is never silently corrected, and it never falls back to a browser
  default on the public site. In the dashboard, an undefined token renders
  as the `danger` colour so the break is visible in development, and the
  golden-site test fails the release.

## 2. Colour

One accent only. No purple-blue gradients, no glassmorphism, no glowing
accents (proposal p. 11). All colours are flat, opaque, and listed here.

### 2.1 Token names and types

Every colour token is a string, CSS colour, hex `#RRGGBB` (or `#RRGGBBAA`
only where an alpha variant is explicitly listed). No named colours, no
`rgb()` with magic numbers outside this table.

| Token | Light value | Dark value | Use |
|---|---|---|---|
| `--wl-color-accent` | `#1D4ED8` | `#60A5FA` | The ONE accent: primary buttons, links, active nav, focus rings |
| `--wl-color-accent-ink` | `#FFFFFF` | `#0B1220` | Text/icons on a filled accent surface |
| `--wl-color-accent-soft` | `#DBEAFE` | `#1E3A5F` | Accent tint backgrounds (selected rows, info callouts) |
| `--wl-color-surface` | `#FFFFFF` | `#111827` | Cards, panels, page canvas, inputs |
| `--wl-color-surface-muted` | `#F3F4F6` | `#1F2937` | Lower-emphasis backgrounds, table striping, code blocks |
| `--wl-color-page` | `#F9FAFB` | `#0B1220` | App/page background behind cards |
| `--wl-color-ink` | `#111827` | `#F9FAFB` | Primary text |
| `--wl-color-ink-2` | `#374151` | `#D1D5DB` | Secondary text |
| `--wl-color-ink-3` | `#6B7280` | `#9CA3AF` | Muted text, placeholders, helper copy |
| `--wl-color-border` | `#D1D5DB` | `#374151` | Borders, dividers, input outlines |
| `--wl-color-danger` | `#B91C1C` | `#F87171` | Destructive actions, errors |
| `--wl-color-danger-soft` | `#FEE2E2` | `#450A0A` | Error backgrounds |
| `--wl-color-success` | `#15803D` | `#4ADE80` | Success states only (never as a second accent) |
| `--wl-color-warning` | `#B45309` | `#FBBF24` | Warnings only |
| `--wl-color-overlay` | `rgba(17,24,39,0.5)` | `rgba(0,0,0,0.6)` | Modal/sheet scrims — the only translucent colour allowed |

### 2.2 Rules

- **One accent.** `accent` is the only hue used for interactive emphasis.
  `success`, `warning`, `danger` appear only in their semantic states, never
  as decoration, illustration, or a second brand colour.
- **Forbidden:** any `linear-gradient` / `radial-gradient` combining purple
  and blue (or any two hues); `backdrop-filter: blur` / glass panels;
  `box-shadow` with a coloured glow; gradient text. A theme that needs a
  hero treatment uses a flat `accent-soft` block or a real photograph.
- **Contrast:** body text (`ink` on `surface`, `ink-2` on `surface`) must
  reach WCAG AA (≥ 4.5:1) in both themes. Accent text on `accent` (`accent-ink`
  on `accent`) must reach ≥ 4.5:1. The golden tests assert the six pairs in
  the table above, computed from the hex values, not by eye.
- **Status colours are not copy.** An error state must name the problem in
  words ("Fee amount is missing"), never rely on red alone.

### 2.3 Light + dark

- Both themes are required. Every token has a light and a dark value in §2.1.
- Selection: the dashboard and public site honour, in order: (1) the owner's
  explicit choice stored in `wl_theme` / user preference (`light` | `dark` |
  `system`); (2) `system` → `prefers-color-scheme`. The attribute is
  `data-wl-theme="light" | "dark"` on `<html>`. No other mechanism.
- A theme must supply both values for every colour token it overrides. A
  theme that supplies only light values fails validation
  (`theme.tokens.<name>.dark` missing). There is no auto-darkening.
- Images: no token governs photography. Plugin pages must not recolour
  user images to fit a theme.

## 3. Type

### 3.1 Scale

| Token | Size | Line-height | Use |
|---|---|---|---|
| `--wl-text-display` | `32px` / `2rem` | `1.2` | Page titles (dashboard), hero headline (theme) |
| `--wl-text-title` | `24px` / `1.5rem` | `1.25` | Section titles, post titles on archive |
| `--wl-text-heading` | `20px` / `1.25rem` | `1.3` | Card titles, H2 in content |
| `--wl-text-body` | `16px` / `1rem` | `1.6` | Body copy, form labels, table cells |
| `--wl-text-small` | `14px` / `0.875rem` | `1.5` | Helper text, meta, table footnotes |
| `--wl-text-caption` | `12px` / `0.75rem` | `1.4` | Captions, timestamps, badges |

- Type is a **scale, not a free choice**: text uses one of the six tokens.
  Arbitrary sizes (`font-size: 17px`) are a violation. Line-height is fixed
  per token; do not override it per component.
- Font families (tokens, not stacks invented per screen):

| Token | Value | Use |
|---|---|---|
| `--wl-font-sans` | system stack: `-apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif` | UI and body copy |
| `--wl-font-serif` | `Georgia, "Times New Roman", serif` | Editorial themes only (Journal), for post headlines when the theme declares it |
| `--wl-font-mono` | `ui-monospace, "SF Mono", "Cascadia Code", Consolas, monospace` | Code blocks, slugs, IDs, amounts in tables are NOT mono — amounts use `--wl-font-sans` with tabular figures via `font-variant-numeric: tabular-nums` |

- **Weights:** `400` (body), `600` (semibold, headings and buttons),
  `700` (display only). No `500`, no `800`, no `900`. Bold in content
  (`<strong>`) is `600`, never `700`.
- **No webfont is mandatory.** A theme may declare one display font via the
  customizer (see `03-theme-contract.md` §5); it must be self-hosted or
  system, must have a `font-display: swap` fallback to the stack above, and
  its transferred size counts against the 300 KB public-page budget.

### 3.2 Content type

Writer content (see `04-document-model.md`) maps heading levels to tokens:
H1 → `--wl-text-display`, H2 → `--wl-text-title`, H3 → `--wl-text-heading`,
body → `--wl-text-body`. A post must contain at most one H1 (the title);
the renderer rejects a second H1 in body content (validation error, not a
silent demotion).

## 4. Spacing, radius, shadow

### 4.1 Spacing scale (4 px base, `--wl-space-*`)

| Token | Value | Use |
|---|---|---|
| `--wl-space-1` | `4px` | Icon-to-label gaps, tight inline gaps |
| `--wl-space-2` | `8px` | Between related controls, list-item padding |
| `--wl-space-3` | `12px` | Card inner padding (compact), form field gaps |
| `--wl-space-4` | `16px` | Card padding, section gaps |
| `--wl-space-6` | `24px` | Between sections |
| `--wl-space-8` | `32px` | Page-section separation |
| `--wl-space-12` | `48px` | Major page breaks (public site only) |

- Only these seven values. Margins, padding and gaps use tokens; `13px`,
  `10px`, `20px` etc. are violations. (The scale deliberately skips 20 px
  and 40 px: pick the neighbour.)
- Layout grid: dashboard content max width `1200px`, centred, with
  `--wl-space-4` side padding on desktop and `--wl-space-3` on phones.
  Public content column: theme-defined via `--wl-content-width`
  (default `720px`, range `560–880px`, step `8px`) and
  `--wl-wide-width` (default `1120px`).

### 4.2 Radius

| Token | Value | Use |
|---|---|---|
| `--wl-radius-sm` | `4px` | Badges, small inputs, tags |
| `--wl-radius-md` | `8px` | Buttons, inputs, cards, table containers |
| `--wl-radius-lg` | `12px` | Modals, sheets, large cards |
| `--wl-radius-full` | `999px` | Pills, avatars |

No other radius. Images in content use `--wl-radius-md` unless the theme
declares square images.

### 4.3 Shadow

| Token | Value | Use |
|---|---|---|
| `--wl-shadow-sm` | `0 1px 2px rgba(17,24,39,0.08)` | Cards at rest, dropdowns |
| `--wl-shadow-md` | `0 4px 12px rgba(17,24,39,0.12)` | Modals, hover lift on cards |
| `--wl-shadow-none` | `none` | Flat surfaces, public content |

- Shadows are neutral-grey, small, and flat. No coloured shadows, no
  multi-layer "floating" shadows, no shadow on the page canvas in Writer
  (the canvas edge is a `1px` `--wl-color-border` line).
- Dark theme: shadows stay the same values; depth in dark mode comes from
  surface elevation (`surface` vs `surface-muted`), not stronger shadows.

## 5. Components (the 24)

Every dashboard screen and plugin dashboard section is built from this
closed set. A screen that invents a new component instead of composing
these fails design review (not a runtime failure, but a golden-test
snapshot change that must be approved explicitly).

1. Button (primary / secondary / danger / ghost; sizes `sm` `md`; disabled
   state is `opacity 0.5` + `cursor: not-allowed`, never a colour change).
2. Input, 3. Textarea, 4. Select, 5. Checkbox, 6. Radio, 7. Toggle,
8. Card, 9. Table (with empty state), 10. Badge, 11. Tabs, 12. Modal,
13. Bottom sheet (mobile settings panel), 14. Toast, 15. Empty state,
16. Search field, 17. Pagination, 18. Breadcrumb, 19. Avatar,
20. Menu (dropdown), 21. Stat (number + label + change, real numbers only),
22. Callout (info / warning / danger), 23. Progress (linear, labelled),
24. Skeleton (content-shaped loading placeholder, never a spinner alone).

Component rules that apply to all 24: `border-radius` from §4.2 only;
borders `1px solid var(--wl-color-border)`; focus ring
`2px solid var(--wl-color-accent)` with `2px` offset; touch targets
≥ `44px` on phone widths; no component ships its own colour.

## 6. Anti-AI-look rules (normative)

These are proposal p. 11, written as checkable rules. The golden tests
assert the checkable subset (6.1–6.3, 6.5); 6.4 and 6.6 are review gates.

1. **No purple-blue gradients, no glassmorphism, no glowing accents**
   (§2.2). Test: no `gradient`, `backdrop-filter`, or coloured `box-shadow`
   in any shipped stylesheet.
2. **No identical icon-card grids as filler.** Every dashboard widget shows
   the owner's real numbers or does not appear. Test: golden dashboard
   fixtures contain no widget whose value is a placeholder (`0` is a real
   number only when the count genuinely is zero; a widget with no data is
   omitted, not rendered as "—").
3. **Real copy.** Every screen's copy is written for that screen
   ("3 results awaiting approval"), never filler or generic phrasing.
   Forbidden strings in shipped UI copy: `lorem`, `Lorem`, `TODO`,
   `Coming soon` (as a permanent label), `Welcome to your dashboard`
   without the site name. Test: string scan of admin bundle + fixture copy.
4. **Human details, consistently:** the owner's site name, real dates, and
   Nigerian formats where they matter (see §7). A screen that shows a date
   must show a real one from the data; a screen that shows money must show
   a real amount.
5. **Identity test:** with the logo covered, a person can tell which
   product a screen belongs to (site name in the top bar, real content in
   the body). Test: golden dashboard snapshot contains the site name and at
   least one real data value on every screen.
6. **No AI-voice copy in UI:** no em-dash-led asides, no "delve", "elevate",
   "seamless", "cutting-edge", "unlock the power of". Test: string scan of
   the admin bundle and theme copy.

## 7. Nigerian formats

Where a screen shows money, dates, or phone numbers, these formats are
normative (they are what parents, school bursars and shop owners read):

- **Money:** naira, symbol `₦` (U+20A6), thousands separators, no decimals
  for whole-naira amounts: `₦25,000`, `₦1,250,000`. Kobo only when the
  amount genuinely has kobo (`₦25,000.50`). Never `$`, never `NGN 25000`,
  never `N25,000`. Money is stored as integer minor units (kobo) in the
  database (v2 rule, unchanged); formatting happens at render time.
  Fee schedules, receipts, debtors lists and shop prices all use this.
- **Dates:** `12 Dec 2026` (day, abbreviated month, year) in lists and
  parent-facing surfaces; `Friday, 12 December 2026` in full contexts
  (letters, report cards). Never `12/12/2026` or `2026-12-12` in UI.
  Times: 12-hour clock with `am`/`pm`, e.g. `9:30 am`. Timezone for display
  is the site timezone option (`timezone_string`); stored values stay UTC
  ISO-8601.
- **Phone numbers:** Nigerian national format `0803 123 4567` (11 digits,
  grouped 4-3-4) or international `+234 803 123 4567`. Never a bare
  11-digit run in display copy.
- **Names:** personal names render as supplied, never auto-capitalised or
  reordered by the system.

## 8. Motion and responsive

- Motion: one duration token `--wl-motion-fast: 120ms` and
  `--wl-motion-base: 200ms`, easing `ease-out`. No bounce, no spring.
  `prefers-reduced-motion: reduce` disables all transitions.
- Responsive shell (proposal p. 11): phone-first. Breakpoints:
  `--wl-bp-phone: 640px`, `--wl-bp-tablet: 1024px`. Below 640 px the
  dashboard uses bottom navigation with the five jobs (Dashboard, Write,
  Media, Comments, Menu); tables become cards; touch targets ≥ 44 px.
  The Writer ribbon collapses to six tools on phones; the settings panel
  becomes a bottom sheet. These are layout rules, not suggestions — a
  screen that is not completable at 360 px wide fails the golden tests'
  mobile snapshot.
- **Budgets (normative, measured in P0 — see `P0-COMPLETION.md`):**
  public page < 300 KB transferred; public-page JS < 50 KB; dashboard
  first load < 500 KB; TTFB < 1.5 s on 4G (4G itself unmeasured in P0 —
  wired/local numbers reported instead). Inactive plugins ship zero code
  and zero queries (§9).

## 9. Inactive-plugin cost: zero

- A plugin that is not activated for a site contributes **zero** bytes to
  that site's public pages and dashboard bundle, and **zero** queries to
  its requests. Concretely: no `<script>`/`<link>` from the plugin, no
  menu item, no dashboard widget, no route registered, no migration run,
  no scheduled job. The kernel must not import a plugin's code to decide
  this — activation state is read from `wl_extension_instances` (status
  column) before any plugin code loads.
- Test: golden blog site (Writer + Themes only) snapshot contains no
  Edu/Market/Socio asset URL, class name, or API call. Any leak fails the
  release.

## 10. Conformance checklist (for P1 builders)

- [ ] All colours/type/spacing/radius/shadow come from §2–§4 tokens.
- [ ] Both light and dark values exist for every overridden colour.
- [ ] No gradient, glass, glow, or second accent anywhere.
- [ ] Copy is real and specific; no forbidden strings (§6).
- [ ] Money/dates/phones use §7 formats.
- [ ] Screen is completable at 360 px; tables become cards.
- [ ] Inactive plugins contribute zero code/queries (§9).
- [ ] Golden snapshots updated only with an approved reason, recorded in
      the snapshot's change log (`tests/golden/snapshots/CHANGES.md`).
