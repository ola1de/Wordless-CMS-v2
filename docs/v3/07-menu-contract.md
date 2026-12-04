# WORDLESS v3 — 07. Menu Contract

**Status:** P0-style contract for the Advanced Menu builder (Package B).
**Contract version:** `3.0.0`. **Date:** 2026-12-04.
**Source:** Transformation Proposal v3 (menus are theme/layout regions —
see `03-theme-contract.md` §4); v2 facts: `crates/wordless-cms/src/menus.rs`
(`wp_nav_menu` compat: menu = `nav_menu` term, item = `nav_menu_item`
post + postmeta, ordering by `menu_order`, nesting by `post_parent`,
locations in the `nav_menu_locations` option),
`crates/wordless-render/src/pages.rs` (`nav_items`, `layout`),
`admin/src/pages/Menus.tsx` (v2 screen: create menu, custom-link items
only, remove, assign a location).
**Applies to:** the menu builder screen, the menu API, and every public
rendering of a menu (header, mobile drawer, footer, sidebar, plugin
slots). A menu that violates this contract renders wrong, not silently
— the builder refuses invalid structures with the rule named.

## 1. Storage (unchanged — extend, never rebuild)

Menus keep the v2 WordPress-compatible storage. No new table, no
migration:

- A **menu** is a term in the `nav_menu` taxonomy. Its id is the term
  taxonomy id.
- A **menu item** is a `wp_posts` row of type `nav_menu_item`, linked
  to its menu by a `wp_term_relationships` row. `post_parent` is the
  parent item (0 = top level), `menu_order` is the global display
  order, `post_title` is the label.
- Item fields live in `wp_postmeta`, the WordPress way:
  `_menu_item_type`, `_menu_item_url`, `_menu_item_object_id`,
  `_menu_item_object`.
- **New in v3.0** (same storage, two more meta keys):
  - `_menu_item_visibility` — JSON, §5. Absent = visible to everyone.
  - `_menu_item_mega` — JSON, §6. Absent = ordinary dropdown item.
- Menu **locations** are the per-site option `nav_menu_locations`
  (JSON map location key → menu term taxonomy id), one menu per
  location. Site 1 reads/writes `wp_options`; other sites use
  `wl_site_options` (P12 rule, unchanged).

A menu item whose linked object (post, page, term, product, course)
was deleted resolves to `#` and keeps its label. It is never silently
dropped from the builder, and never silently dropped from the public
render — a dead link the owner can see is better than a menu that
changes shape on its own.

## 2. Item types

| `type` | Label in the builder | Linked object | URL resolution |
|---|---|---|---|
| `page` | Page | `wp_posts` row, `post_type = "page"` | The page permalink |
| `post` | Post | `wp_posts` row, `post_type = "post"` | The post permalink |
| `term` | Category / Tag | Term taxonomy id; `object` is the taxonomy (`category`, `tag`, …) | `/category/<slug>` or `/tag/<slug>` |
| `product` | Product | `wl_products` row | `/shop/<slug>` |
| `course` | Course | `wl_courses` row | `/school/courses/<slug>` |
| `custom` | Custom link | None | The stored URL, verbatim |
| `plugin` | Plugin page | Plugin slug in `object`; the page path in `url` | The stored path, verbatim |

Rules:

- `custom` items require a non-empty URL. `post` / `page` / `term` /
  `product` / `course` items require an `objectId` that exists and is
  of the right kind; a missing or wrong-kind object is a 400 naming
  the object (`"Post 99999 not found."`, `"Post 12 is not a page."`).
- `plugin` items require a plugin slug (`object`) and a path (`url`)
  starting with `/`. The builder only offers pages of plugins that
  are active on the site (§7.3). If the plugin is later deactivated,
  the item is hidden from the **public render** (integration pass,
  2026-12-04: a menu must not link at a page that 404s) while the
  item itself stays in the menu — the builder still lists it, marked
  "Plugin inactive", so the owner can see it and re-activate the
  plugin to bring the link back. Custom links are user content and
  are never hidden, whatever they point at. A visible child of a
  hidden plugin item is promoted to top level (the orphan rule in
  §3 — the same as a visibility-hidden parent's children), not
  hidden with its parent; that is the existing nesting behaviour,
  not a new rule. (Changed from the v3.0 rule, under which the item
  stayed visible as a plain link to a 404.)
- `term` items carry the taxonomy in `object` so the builder can
  label a category item "Category" and a tag item "Tag". The API
  accepts any taxonomy the site has; unknown taxonomies are a 400.
- Title: 1–200 characters, trimmed. URL for `custom` items: any
  absolute `https://` URL or site-relative path starting with `/`;
  anything else is a 400. A `custom` URL of `#` is allowed (a parent
  that only opens a dropdown) but the builder labels it "Link: # (no
  destination)" so it is never mistaken for a real page.

## 3. Nesting rules

- Items nest to **any depth**. A child is an item whose `parent_id`
  is another item in the same menu.
- A parent must be in the same menu. A parent id that does not exist
  is a 400; an item cannot be its own parent; a move that would make
  an item its own ancestor is a 400 naming the cycle
  (`"Move would create a cycle."`).
- Deleting an item promotes its children to top level (v2 behaviour,
  kept). Deleting a menu deletes its items and removes it from every
  location that pointed at it.
- **Order** is one number per item (`menu_order`, global within the
  menu, ascending). The builder saves order with one bulk call
  (`PUT /api/menus/:id/items/reorder`, §8.3): the client sends the
  items in display order (depth-first, parent before its children);
  the server assigns `menu_order` 0, 1, 2, … in that order and sets
  `post_parent` from the sent `parentId`. The server rejects a list
  that omits an item, repeats an id, names a parent that appears
  after its child, or names a parent from another menu — all with a
  400 naming the problem. Partial reorders do not exist: the whole
  list is the new order.
- The public renderer renders the tree as nested lists. A dropdown
  is a nested `<ul>` under its parent. Depth is unlimited in the
  data; the CSS shows dropdowns to any depth (each level opens to
  the side on desktop, indented on mobile).

## 4. Locations

### 4.1 Core locations

| Key | Label | Rendered where |
|---|---|---|
| `header` | Header | The site header on every template (the primary nav) |
| `mobile` | Mobile | The mobile drawer / bottom sheet (§7.1). Falls back to the `header` menu when unassigned |
| `footer` | Footer | The site footer on every template |
| `sidebar` | Sidebar | Wherever the active theme places a navigation block with `location: "sidebar"`; the default theme has no sidebar, so an assigned sidebar menu renders nowhere until the theme places it (the builder says so) |

- **Legacy alias:** `primary` is the v2 location key. It resolves
  to `header` everywhere it is read (public render, location API,
  builder). Assigning a menu to `primary` assigns it to `header`.
  New code never writes `primary`; the alias exists so existing
  sites keep their nav.
- **One menu per location.** Assigning a menu to a location replaces
  whatever was there. Unassigning a location (assign `null`) renders
  nothing there — never a fallback menu, except the `mobile` →
  `header` fallback above, which is the one documented exception.
- A location key is lowercase letters, digits, hyphen or underscore
  (§8.2 validation). The builder offers the known locations (§4.2);
  it also accepts a typed key, because a theme or plugin may declare
  a location the builder has not seen yet.

### 4.2 Known locations (the locations API)

`GET /api/menus/known-locations` returns the locations the builder
offers, each with its key, label, and which menu (if any) is assigned:

- The four core locations (§4.1).
- **Per-plugin locations** (§4.3).
- Every key already stored in `nav_menu_locations` (a location a
  theme or plugin declared earlier keeps working even if nothing
  declares it now).

### 4.3 Per-plugin locations

A plugin may declare public menu locations — named slots its own
templates render (for example a school area menu, a shop menu, a
community menu). The key is namespaced `<slug>:<name>`, e.g.
`market:shop`, `edu:school`, `socio:community`.

- **Declaration:** a plugin declares locations in its manifest
  under the new optional field `menuLocations`
  (`[{ "key": "<slug>:<name>", "label": "…" }]`), an extension of
  `02-plugin-manifest.md` §4.2. The manifest validator enforces the
  namespace (the part before `:` must equal the plugin slug) at P3;
  in v3.0 the locations endpoint accepts any well-formed key, so a
  declared location works as soon as a menu is assigned to it.
- **First-party locations in v3.0** (the suites are v2 core, active
  by definition until P3 registers them as plugin instances):

  | Key | Label | Plugin | Rendered by |
  |---|---|---|---|
  | `edu:school` | School (Edu) | Edu | Edu templates (P3) |
  | `market:shop` | Shop (Market) | Market | Market templates (P3) |
  | `socio:community` | Community (Socio) | Socio | Socio templates (P3) |

  Assigning a menu to one of these keys today stores the assignment
  and returns it from `GET /api/menus/location/:location`; the slot
  renders once the plugin's templates land (P3). The builder says
  exactly that — "Stored. Renders when the Edu templates land (P3)"
  — it never claims the menu is live on a page that does not exist.
- **Inactive plugins contribute nothing.** A plugin location whose
  plugin is inactive is listed by the builder as "Plugin inactive"
  and renders nothing. This is the same zero-cost rule as
  `01-design-tokens.md` §9: an inactive plugin ships no code, no
  queries, no menu.

## 5. Visibility rules (per-role / per-state)

An item carries one visibility rule, stored as JSON in
`_menu_item_visibility`:

```json
{ "kind": "all" }
{ "kind": "logged_in" }
{ "kind": "logged_out" }
{ "kind": "role", "role": "subscriber" }
```

- `all` (default, and the value when the meta key is absent):
  everyone sees the item.
- `logged_in`: only a signed-in visitor sees it.
- `logged_out`: only a signed-out visitor sees it.
- `role`: only a signed-in visitor whose role equals `role` sees it.
  `role` is a kernel role slug (`administrator`, `editor`,
  `author`, `contributor`, `subscriber` — see
  `wordless-kernel/src/capabilities.rs`).
- **Fail closed.** A `role` value that is not a kernel role matches
  nobody until the plugin that owns that role registers a resolver
  (P3 extension point — e.g. Edu's `student` role). An item with a
  malformed visibility value is treated as `all` in the builder
  (shown with a warning) and as hidden on the public site: the
  public render never shows an item whose rule it cannot evaluate.
  Hiding is always the safe direction.
- **A hidden parent does NOT hide its children in the render.**
  (Correction, integration pass 2026-12-04: the v3.0 text said a
  hidden parent hides its whole subtree, but the renderer promotes
  an item whose parent was dropped to top level — the orphan rule
  in §3. The builder's "hides its sub-items" label is therefore
  aspirational until the nesting is changed; the render is the
  truth. A parent hidden by visibility or by plugin-inactivity
  drops from the menu, and its visible children surface as
  top-level items.)
- **Server-side only.** Visibility is evaluated in the renderer
  from the request's session (`Ctx.user`), never in browser JS and
  never by CSS. A hidden item's title and URL are absent from the
  HTML entirely — not present-but-hidden.
- **Caching stays correct.** Anonymous public GETs are cached with
  `max-age=60, stale-while-revalidate=60` and logged-in traffic is
  never cached (`wordless-render` cache rules, unchanged). The
  cached anonymous page therefore always contains the logged-out
  view, and a signed-in visitor always gets a fresh render. Menu
  edits do not need a new purge rule, but note the window: a
  signed-out visitor can be served the previous page for up to
  ~120 s after an edit (60 s fresh + 60 s stale-while-revalidate),
  so the builder tells the owner "Changes show on the public site
  within about two minutes for signed-out visitors". (Measured
  2026-12-04: a reorder took >65 s to reach the anonymous
  homepage, inside the SWR window.)
- The admin API (`GET /api/menus/:id/items`) never filters: the
  owner sees every item with its rule. The public location endpoint
  (`GET /api/menus/location/:location`) filters by the caller's
  session, exactly like the page render.

Examples the contract must support: "My exams" (`role:
subscriber` — the role Edu gives enrolled students in v2) visible
only to signed-in students; "Dashboard" (`role: administrator`)
visible only to admins; "Log in" (`logged_out`); "My account"
(`logged_in`).

## 6. Mega-menu rules

A **mega-menu** is a top-level item that opens a panel instead of a
plain dropdown. One level only: the panel shows the item's children,
grouped into columns, plus one optional featured object.

- Stored as JSON in `_menu_item_mega` on the top-level item:

  ```json
  { "enabled": true, "columns": 3,
    "featured": { "kind": "post", "objectId": 42 } }
  ```

  `columns` is 1–4 (default 2). `featured.kind` is `post` |
  `product` | `course`; `objectId` must exist and be published.
  A featured object that is deleted or unpublished renders
  nothing — the panel keeps its columns.
- **Only a top-level item can be a mega-menu.** Enabling it on a
  child is refused by the API (`"Mega-menu is only available on
  top-level items."`) and the builder only offers the toggle on
  top-level items.
- **Columns are built from the same items, no code.** The item's
  children, in order, fill the columns left to right: with 3
  columns and 7 children, column 1 gets children 1–3, column 2
  gets 4–5, column 3 gets 6–7 (ceil division, no empty column
  unless there are fewer children than columns). A child that
  itself has children renders as a column heading with its own
  sub-links under it. Nothing about the panel is hand-coded: add,
  remove or reorder children and the panel follows.
- **One panel per top-level item.** A menu may have several
  mega-menu top items; each opens its own panel.
- **The featured object** renders as one card in the panel (title +
  link; a product also shows its price, a course its title only —
  no invented excerpt, no invented image). It is resolved at render
  time from the live object, so a renamed post renames the card.
- **Visibility applies inside the panel too.** A child hidden from
  the viewer (§5) is absent from its column; a featured object the
  viewer may not see is absent (products/courses are public in
  v3.0, so this only bites if a plugin restricts them later).
- **Mobile:** the mega panel becomes a stacked section inside the
  mobile drawer (columns stack, featured card last). No separate
  mobile configuration exists.

## 7. Public rendering

### 7.1 Shape

- **Desktop header:** a horizontal list. An item with children
  renders a nested `<ul>` dropdown, opened by hover and by keyboard
  focus (`:hover`, `:focus-within` — no JS). The parent link keeps
  working as a link; the dropdown opens alongside it. `aria-haspopup`
  and `aria-expanded` are present on parents (expanded is managed by
  CSS state, so it is set to `false` in the static markup and the
  contract records that a future JS enhancement owns it — the
  dropdown must never depend on JS to open).
- **Mobile menu: a real bottom sheet / drawer, not the desktop menu
  squeezed.** Below 640 px the desktop nav is hidden and a "Menu"
  button opens a `<details>` drawer fixed to the bottom of the
  viewport (bottom sheet on phones, left drawer on narrow tablets
  is the same element). It contains the `mobile` location's menu
  (or the header menu as fallback), with nested items indented and
  expandable by tap (nested `<details>`), and a close control. It
  is keyboard-operable: the toggle is a real `<summary>`, focus
  stays visible, Esc closes it only in the sense that the browser
  closes `<details>` on no key — the contract requires the toggle
  to be reachable and operable by keyboard, not a custom Esc
  handler.
- **Footer:** a plain horizontal list of the `footer` menu. No
  dropdowns in the footer (children render as a flat list after
  their parent, indented by nothing — a footer is a sitemap, not a
  nav).
- **Sidebar / plugin slots:** a plain vertical list of the assigned
  menu, children indented one level per depth.
- **Zero JS.** The public menu ships no JavaScript at all. All
  interaction is CSS (`:hover`, `:focus-within`) and native
  `<details>`. This is what keeps the public-page JS budget at
  zero for menus.

### 7.2 Classes and theme responsibility

The renderer emits these classes; a theme styles them with the
P0 tokens (`01-design-tokens.md`):

| Class | Meaning |
|---|---|
| `.wl-nav` | The desktop header nav |
| `.wl-nav-list` | The top-level `<ul>` |
| `.wl-has-children` | An `<li>` with a dropdown |
| `.wl-submenu` | A dropdown `<ul>` |
| `.wl-mega` | A top-level `<li>` with a mega panel |
| `.wl-mega-panel` | The panel (columns + featured) |
| `.wl-mega-columns` | The columns wrapper |
| `.wl-mega-column` | One column |
| `.wl-mega-featured` | The featured card |
| `.wl-mobile-nav` | The `<details>` drawer |
| `.wl-mobile-nav-list` | The drawer `<ul>` |
| `.wl-footer-nav` | The footer nav |
| `.wl-side-nav` | Sidebar / plugin-slot nav |

A theme that does not style them still gets a working menu: the
unstyled fallback is nested lists with working links. The default
theme ships the full styling (dropdowns, mega panel, bottom sheet).
The M2 fallback layout ships the same styling inline.

### 7.3 Budgets

- Public page < 300 KB transferred; public-page JS < 50 KB
  (`01-design-tokens.md` §8). Menus contribute **0 bytes of JS**
  and the nav CSS is under 3 KB. A menu with 50 items adds roughly
  5 KB of HTML. The acceptance script measures a real rendered
  homepage and records the numbers; a menu must never be the reason
  a page breaks the budget.
- Menu loading is bounded: one query for the location map, one
  query per assigned menu for its rows, one meta query per item
  (the v2 pattern, kept). A menu with 100 items is ~100 small
  queries — acceptable for the render path, and the 60 s anonymous
  cache absorbs repeat hits.

## 8. API

Base: the existing menu routes in `crates/wordless-worker/src/routes.rs`
(`GET/POST /api/menus`, `GET/POST /api/menus/locations`,
`GET /api/menus/location/:location`, `DELETE /api/menus/:id`,
`GET/POST /api/menus/:id/items`,
`PUT/DELETE /api/menus/:id/items/:itemId`). All write routes
require the `edit_theme_options` capability; reads require a
logged-in user, except `GET /api/menus/location/:location`, which
is public and filters by the caller's session (§5).

### 8.1 Item shape (extended)

```json
{
  "id": 12, "menuId": 3, "title": "Courses", "url": "/school/courses",
  "type": "course", "objectId": 7, "objectType": "course",
  "parentId": 0, "order": 2,
  "visibility": { "kind": "role", "role": "subscriber" },
  "mega": { "enabled": true, "columns": 3,
            "featured": { "kind": "course", "objectId": 7 } },
  "children": [ /* same shape, nested */ ]
}
```

- `visibility` is always present in responses (default
  `{"kind":"all"}`). `mega` is present only when set.
- `objectType` is the linked kind: for `term` items the taxonomy
  (`category`, `tag`); for `product` / `course` / `plugin` the type
  itself; for `post` / `page` the post type; empty for `custom`.
- `children` is a nested tree to any depth (the v2 `nest_items`
  behaviour, kept).

### 8.2 New item fields on write

`POST /api/menus/:id/items` and `PUT /api/menus/:id/items/:itemId`
accept optional `visibility` and `mega` (same JSON as §8.1).
Validation failures are 400s naming the field and the rule:
unknown `visibility.kind`, unknown `role` string shape, `columns`
outside 1–4, `featured.kind` outside `post|product|course`,
featured object missing/unpublished, `mega.enabled` on a non-top-level
item, `type` outside the §2 list. A `plugin` item validates
`object` (1–80 chars, slug shape) and `url` (starts with `/`).

### 8.3 Bulk reorder

```
PUT /api/menus/:id/items/reorder
{ "items": [ { "id": 12, "parentId": 0 }, { "id": 15, "parentId": 12 } ] }
```

- The list is the whole menu in display order, depth-first,
  parent before children. The server assigns `menu_order` in list
  order and `post_parent` from `parentId`.
- Rejects: an id not in this menu, a repeated id, a missing item,
  a parent that appears after its child, a parent from another
  menu, an item as its own parent. All 400, all naming the item.
- Registered before `PUT /api/menus/:id/items/:itemId` so the
  router does not read `reorder` as an item id.

### 8.4 Known locations

```
GET /api/menus/known-locations
{ "locations": [
  { "key": "header", "label": "Header", "menuId": 3, "menuName": "Main" },
  { "key": "mobile", "label": "Mobile", "menuId": null, "menuName": null },
  ...
] }
```

`menuId` / `menuName` are the currently assigned menu, or null.
Plugin locations carry `"plugin": "<slug>"` and `"renders": "p3"`
until their templates land (§4.3).

## 9. Builder screen (admin)

The Menus screen (`admin/src/pages/Menus.tsx`) is the builder:

- **Menu list:** create (name, 1–200 chars), rename is out of
  scope in v3.0 (create a new menu and reassign), delete (with the
  v2 confirm: deleting removes its items and clears its locations).
- **Add items** from every source in §2 — pages, posts, categories,
  tags, products, courses, plugin pages, custom link — each as a
  picker list with an Add button, never a bare id field. Pickers
  page at 100 rows and show the object's real title and URL.
- **Builder:** a nested list. Reorder by pointer drag-and-drop
  (HTML5 draggable, drop indicator shows the exact insert point
  and parent) **and** by keyboard: focus an item and use its
  Move up / Move down / Indent / Outdent buttons (also
  Alt+ArrowUp/Down/Left/Right). Every reorder saves through §8.3
  with a visible "Saving… / Saved" state; a failed save restores
  the previous order and says so.
- **Item settings:** click an item to edit its title, its
  visibility (§5, with the plain-language consequence — "Only
  signed-in subscribers will see this"), and — top-level items
  only — its mega-menu toggle, column count, and featured object
  picker.
- **Locations:** a table of the known locations (§8.4) with a
  menu selector each (one menu per location) and a "View site"
  link per location that opens the public site, so the owner sees
  which menu is live where. The table states the fallback plainly:
  "Mobile: no menu assigned — showing the Header menu".
- **Tokens and copy:** the screen uses the P0 `--wl-*` tokens
  and the 24-component set only; no new component is invented.
  Copy is real and specific ("3 items in Main menu"), never
  filler. Touch targets ≥ 44 px on phones; the builder is
  completable at 360 px (nested list becomes a flat indented list
  with the same keyboard buttons; drag-and-drop is desktop-only
  and the screen says so).

## 10. What "fails" means (summary)

| Failure | When | Visible as |
|---|---|---|
| `menu_item_bad_type` | `type` outside §2 | 400, type named |
| `menu_item_missing_object` | `objectId` missing / wrong kind | 400, object named |
| `menu_item_bad_url` | Custom/plugin URL fails §2 | 400, rule named |
| `menu_item_bad_visibility` | Unknown kind / bad role shape | 400, field named |
| `menu_item_bad_mega` | Columns out of range, bad featured, mega on a child | 400, rule named |
| `menu_reorder_invalid` | §8.3 list fails validation | 400, item named |
| `menu_location_bad_key` | Location key fails §4.1 shape | 400, key named |
| `menu_not_found` | Menu id does not exist | 404 |

## 11. Open items (for P3)

- Manifest `menuLocations` validation in `wordless-extensions`
  (namespace check, §4.3) — the contract field is defined here;
  the validator lands with the P3 plugin work.
- Plugin role resolvers (Edu `student`, Socio member roles) so a
  `role` rule can match non-kernel roles (§5).
- Plugin templates rendering their locations (`edu:school`,
  `market:shop`, `socio:community`) — assignments are stored now,
  rendering lands with the P3 plugin templates.
- `aria-expanded` management for dropdowns (needs a tiny JS
  enhancement; the CSS-only dropdown works without it, §7.1).
- Menu rename in the builder (§9).
