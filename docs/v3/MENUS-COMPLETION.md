# Advanced Menu — completion note (Package B, 07-menu-contract)

Date: 2026-12-04. Builder: Advanced Menu (subagent). Work local only:
no GitHub push, no Cloudflare deploy, no repo/v1/v2 deletions, no new
cron trigger (account stays at 5/5 free triggers).

## What was built

Contract first (`docs/v3/07-menu-contract.md`, ~23 KB), then the
implementation, in the existing menu storage — no new table, no
migration. A menu item is still a `nav_menu_item` post + postmeta;
two meta keys were added (`_menu_item_visibility`, `_menu_item_mega`).

- **Item types**: custom, post, page, term (category), product
  (`/shop/<slug>`), course (`/school/courses/<slug>`), plugin
  (stored path starting with `/`, plugin slug in `object`).
- **Builder screen** (`admin/src/pages/Menus.tsx`, rewritten from 195
  lines): nested drag-and-drop list (HTML5 DnD, drop-before/after/
  inside by pointer position) + keyboard (focus a row, Alt+↑/↓ move,
  Alt+→ nest, Alt+← lift, plus on-screen buttons), pickers for Pages,
  Posts, Categories, Products, Courses, Plugin pages (first-party
  Edu/Market/Socio list + active extensions) and Custom link,
  click-to-edit settings (title, URL for custom/plugin, visibility
  with plain-language consequence, mega toggle + columns + featured
  picker on top-level items only), menu create/delete, locations
  table with per-location menu selector + "View site" link + the
  mobile-fallback note. Reorders save in one bulk call with
  Saving/Saved/error + reload-on-failure. Pure tree logic lives in
  `admin/src/lib/menuTree.ts` (flatten/move/indent/outdent/drag-drop/
  reorder payload) with 10 vitest tests.
- **Locations**: header, mobile, footer, sidebar + per-plugin
  (`edu:school`, `market:shop`, `socio:community`); one menu per
  location; `primary` is stored as `header`; mobile falls back to
  the header menu when unassigned. `GET /api/menus/known-locations`
  lists them with the assigned menu each.
- **Mega-menu**: top-level items only; columns built from the item's
  children (ceil division, 1–4 columns); featured post/product/course
  resolves live (deleted/unpublished → card drops, panel stays).
- **Visibility**: everyone / signed-in / signed-out / one kernel role,
  evaluated server-side from the session on every public render and
  on the public location endpoint; hidden parent hides the subtree;
  unknown role matches nobody; malformed rule is hidden publicly and
  shown with a warning in the builder. The admin API never filters.
- **Public rendering, zero JS**: dropdowns on `:hover`/`:focus-within`,
  mega panel, mobile drawer as a native `<details>` bottom sheet at
  ≤640 px, footer/sidebar as flat lists. CSS lives in the render
  crate (`DEFAULT_CSS`) and in the default theme's `style.css`.
- **API**: `PUT /api/menus/:id/items/reorder` (whole menu, depth-first,
  parent before children; 400s name the offending item),
  `GET /api/menus/known-locations`, and `visibility`/`mega`/`object`
  on item create/update (`mega: null` on PUT clears). All writes still
  require `edit_theme_options`.

## Files created

- `docs/v3/07-menu-contract.md`
- `docs/v3/MENUS-COMPLETION.md` (this note)
- `crates/wordless-kernel/src/menu.rs` (Visibility, MegaConfig,
  locations, canonicalisation, mega column split)
- `admin/src/lib/menuTree.ts`
- `admin/src/lib/menuTree.test.ts`
- `scripts/acceptance-menus.sh`

## Files changed (exact paths)

- `crates/wordless-kernel/src/lib.rs` — `pub mod menu;`
- `crates/wordless-cms/src/menus.rs` — product/course/plugin types,
  visibility + mega meta, `reorder_menu_items`, `known_locations`,
  viewer-filtered `resolve_menu_by_location`, `MenuViewer`
- `crates/wordless-cms/src/service_tests.rs` — menu tests updated +
  new `menus_advanced_types_visibility_mega_reorder`
- `crates/wordless-render/src/pages.rs` — `NavItem` tree + mega +
  viewer, `nav_items(db, site_id, location, viewer)`, mobile/footer
  nav in `finish_page`, nav CSS in `DEFAULT_CSS`, new render test
- `crates/wordless-render/src/templates.rs` — `TemplateLink` tree +
  mega, shared nav/drawer renderers, `navigation` block by location
- `crates/wordless-render/src/shop.rs` — 5 `nav_items` call-site
  updates only
- `crates/wordless-worker/src/routes.rs` — `viewer` in `render_opts`
  (from `ctx.user`), menu routes: reorder, known-locations, viewer on
  the public location endpoint, visibility/mega/object passthrough
- `crates/wordless-media/src/service.rs` — **not my feature**: 2
  literals completed mechanically for the media builder's half-landed
  `decorative` field on `AttachmentMeta` (parse-from-JSON,
  preserve-on-rename, following the file's own patterns). Needs the
  media builder's review; without it the workspace did not compile.
- `crates/wordless-school-worker/src/routes_school.rs` — **my
  breaking change, my fix**: 5 `NavItem { title, url }` literals
  switched to `NavItem::leaf(..)` after `NavItem` gained
  `children`/`mega`.
- `crates/wordless-themes/src/registry.rs` —
  `DEFAULT_THEME_VERSION` 0.7.0 → **0.7.1** (the designed upgrade
  path: the stored `wl_themes` row refreshes only when the bundled
  version is newer; without the bump the new theme CSS would never
  reach an existing install) + the version test updated.
- `themes/wordless-default/style.css` — nav CSS (dropdowns, mega
  panel, mobile drawer, footer nav) + `Version: 0.7.1` header.
- `themes/wordless-default/parts/footer.html` — navigation block
  with `{"location":"footer"}`.
- `admin/src/lib/types.ts` — `MenuItem` gains `visibility` + `mega`,
  types extended to product/course/plugin, `KnownLocation`,
  `ReorderEntry` added.
- `admin/src/pages/Menus.tsx` — full builder rewrite (see above).
- `admin/src/styles.css` — builder CSS (scoped `.menu-*` classes,
  ≥44 px targets, 360 px layout).

## Tests — real counts (2026-12-04, all local)

| Command | Result |
|---|---|
| `cargo test --workspace --lib --no-fail-fast` | **841 passed, 0 failed, 42 suites** (final run ~13:39 WAT). Highlights: kernel 22, cms 60, render 32, themes 65, media 29, worker 28. |
| `npm test` (admin, vitest) | **61 passed, 0 failed, 6 files** (incl. `menuTree.test.ts` 10 tests). |
| `npx tsc -p tsconfig.json --noEmit` (admin) | Clean except **2 pre-existing errors in P2's `src/lib/layouts.test.ts`** (TS2532, lines 51/56) — a file this task never touched; left for P2. |
| `npm run test:golden` | **114 passed, 0 failed (4 golden sites)**. |
| `scripts/build-admin.sh` | Exit 0; `admin/dist/admin/assets/Menus-Bwwa7rL8.js` (18,560 B) contains "Mega menu panel", "Plugin pages", "Who sees this item". |
| `scripts/acceptance-menus.sh` | **62 passed, 0 failed** (run 6, ~13:31 WAT). See below. |

History worth knowing: an earlier full run showed **823 passed, 1
failed** — the single failure was P2's pre-existing render assertion
(`home_lists_published_only_with_escaped_titles_v1_vector`,
`pages.rs:2830`, asserting no `<script>` on a page that P2's PWA tags
now add). P2 fixed that assertion themselves during this session;
the final run is fully green. P2 also completed the `render_opts`
literal (layout fields) themselves mid-session; only the `viewer`
field was added here.

## Acceptance evidence (`scripts/acceptance-menus.sh`, 62/62)

Local `wrangler dev --local` (port 8821), migrations applied, seeded
admin + subscriber. The script builds a menu with 11 items:

- 3 levels: Learn → News → Featured Post (post). Homepage shows
  **3 dropdown parents** (`wl-has-children` × 3).
- Mega-menu on Shop (2 columns, featured post): homepage contains
  `wl-mega-panel` + `wl-mega-featured`.
- Assigned to header + mobile + footer. Homepage contains
  `wl-mobile-nav` (drawer) and `wl-footer-nav`.
- Known locations list: header, mobile, footer, sidebar,
  `edu:school`, `market:shop`, `socio:community`.
- Visibility, anonymous homepage: "Log in" present; "My exams"
  (subscriber-only) and "Dashboard" (logged-in-only) absent.
  As admin: "Dashboard" present, "Log in" and "My exams" absent.
  As subscriber: "My exams" + "Dashboard" present, "Log in" absent.
  Same split on the public `GET /api/menus/location/header`.
- Reorder via `PUT /api/menus/:id/items/reorder` (Learn before
  Shop): the public location API flips immediately; the anonymous
  homepage flips after the cache window (see note below).
- Budgets, real rendered homepage: **HTML 6,410 bytes** (< 300,000),
  **public JS 381 bytes** (< 50,000) — the PWA registration snippet
  only; menus add 0 bytes of JS. Served `/theme.css` contains
  `.wl-mobile-nav` and the ≤640 px breakpoint.

## Measured weights

- Homepage HTML: 6,410 B. Public JS: 381 B. Nav CSS: under 3 KB
  (part of `/theme.css`, 10,663 B served in the acceptance run).
- Admin Menus chunk: 18,560 B (`Menus-Bwwa7rL8.js`).
- Worker WASM: the **optimized `-Oz` size was NOT re-measured with
  the menu code** (see open items). Local unoptimized build is
  4,456,373 B; the 3 MiB limit is enforced by `build-worker.sh` on
  the next full build, not by local dev.

## Notes from the run (environment, not code)

- **Cache window is up to ~120 s, not 60 s.** The public cache is
  `max-age=60, stale-while-revalidate=60` (Workers Cache API), so a
  signed-out visitor can be served the previous page for up to 120 s
  after a menu edit. The contract (§5) and the builder copy were
  corrected to "about two minutes". The acceptance script polls the
  anonymous homepage for up to 150 s instead of a fixed 65 s sleep
  (the first attempt at 65 s landed inside the SWR window).
- **Shared local D1 / build contention.** Five builders run
  `wrangler dev` concurrently in this repo: `worker-build`
  serialises on `build/.tmp` (one run failed with "Timed out waiting
  for concurrent worker-build to finish") and `wasm-opt -Oz` runs
  (eleven concurrent at one point, none finishing on 1.5 CPUs).
  The acceptance script works around it, all local-only:
  `WORDLESS_NO_WASM_OPT=1`, a 4-attempt start retry loop, and
  dedicated acceptance users (`menus-admin` /
  `menus-member`) because the shared `admin` login's password is
  re-seeded by other builders' runs (observed: login 401 right after
  seeding; the stored hash did not match `smoke-admin-2026`).
- **Theme CSS ships via the version bump.** The served `/theme.css`
  comes from the stored `wl_themes` row, which refreshes only on a
  bundled-version increase — a disk edit alone never reaches it.
  The 0.7.0 → 0.7.1 bump is what makes the menu CSS live; verified
  by the acceptance CSS check (it failed on 0.7.0, passes on 0.7.1).

## Open items

1. **P3 (contract §11)**: manifest `menuLocations` validation;
   plugin role resolvers (e.g. Edu `student` — the kernel has no
   `student` role yet, so a subscriber-only "My exams" is the current
   stand-in); plugin templates rendering their locations
   (`edu:school`, `market:shop`, `socio:community` are stored but
   render "Stored. Renders when the templates land (P3)"); `aria-
   expanded` JS enhancement for dropdowns (currently pure
   `:hover`/`:focus-within`); menu rename.
2. **Re-measure the optimized worker WASM** (`bash
   scripts/build-worker.sh` with `-Oz`) and confirm it stays under
   the 3,145,728-byte free-tier gate with the menu code included.
3. `npx tsc` still reports the 2 pre-existing errors in P2's
   `layouts.test.ts` (not this task's file).
4. A menu-edit cache purge (home page + affected URLs) would cut the
   ~120 s visibility window for signed-out visitors; currently edits
   rely on cache expiry, as the contract now states.
5. Not verified in this VM (no live browser for subagents): pointer
   drag-and-drop in the builder, the 360 px builder layout, and a
   visual phone-width check of the drawer. Covered instead by the
   `menuTree` unit tests, the shipped-bundle string check, and the
   drawer markup + served-CSS checks in the acceptance script.
6. For the media builder: review the 2-line `decorative` completion
   in `crates/wordless-media/src/service.rs` (see "Files changed").
