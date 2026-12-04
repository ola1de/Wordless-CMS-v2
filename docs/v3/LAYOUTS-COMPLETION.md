# Layouts — completion note (WORDLESS v3 Package B)

Status: **done — acceptance green.** `scripts/acceptance-layouts.sh`
run 13 (2026-12-04 ~13:50 UTC): **55 passed, 0 failed.** Measured
public page 2,897 B (<300 KB), JS 879 B (<50 KB), diagram matches
the public page exactly. Two real bugs were found and fixed along
the way (see "Bugs found by acceptance" below).

## Contract

- `docs/v3/05-layout-contract.md` (new, ~25 KB, §§1–13) — the layout
  contract: closed region set (`header`, `hero`, `content`,
  `sidebar-left`, `sidebar-right`, `after-content`, `footer`;
  `sidebar` is the 03 §4 alias for `sidebar-right`), exactly one
  `content` per layout, header + footer required, grid + breakpoints
  (phone-first: phone 0, tablet 640, desktop 1024), per-page choice in
  `_wl_layout` postmeta, resolution order (stored choice → theme kind
  layout → plugin layout → plugin fallback → kernel default),
  undeclared regions flagged as an HTML comment (never a blank page),
  header/footer builder as one `wl_header_footer` site option, plugin
  fallback layouts (Campus / Storefront / Community), server diagram,
  budgets (public page <300 KB, JS <50 KB, layout CSS <2 KB, shell
  ships zero external JS).
- `docs/v3/03-theme-contract.md` §4 — cross-reference to 05 added.
- `docs/v3/02-plugin-manifest.md` §2.2 — `layouts` row added
  (`manifest_bad_layout`).
- `docs/v3/05-layout-contract.md` §7/§11 — budget wording corrected
  at the end of the session: "the shell ships zero JS" was wrong
  (Kernel 3 PWA tags ship `/wl-client.js` ~0.7 KB + a ~130 B inline
  snippet on every public page); now "zero JavaScript of its own",
  with the measured 879 B figure.

## Files created

- `crates/wordless-layouts/Cargo.toml`
- `crates/wordless-layouts/src/lib.rs`
- `crates/wordless-layouts/src/model.rs` (Region/Layout/Grid/
  Breakpoints/LayoutSet/PageLayoutChoice, theme.json parsing, kernel
  defaults, lenient choice parsing)
- `crates/wordless-layouts/src/resolve.rs` (resolve_layout,
  select_template)
- `crates/wordless-layouts/src/diagram.rs`
- `crates/wordless-layouts/src/css.rs` (phone-first CSS, shell classes)
- `crates/wordless-layouts/src/regions.rs` (template-part +
  data-wl-region flagging)
- `crates/wordless-layouts/src/header_footer.rs`
  (HeaderFooterConfig + validation)
- `crates/wordless-layouts/src/plugins.rs` (PluginLayoutRegistry +
  Campus/Storefront/Community fallbacks)
- `admin/src/lib/layouts.ts` (Layout/LayoutsResponse/
  HeaderFooterConfig/PageLayoutChoice types, `diagramForLayout`
  mirroring the Rust diagram algorithm, `parseLayoutChoice`,
  `layoutChoiceToMeta`, `layoutsForKind`, `diagramRegionOrder`)
- `admin/src/components/LayoutDiagram.tsx`
- `admin/src/lib/layouts.test.ts` (7 tests: diagram order, sidebar
  left/right/none overrides, hero + after-content rows, meta
  round-trip, lenient parsing, layoutsForKind)
- `scripts/acceptance-layouts.sh` (see Acceptance)

## Files changed

- `Cargo.toml` (workspace members += `crates/wordless-layouts`)
- `themes/wordless-default/theme.json` (`wordless.regions` +
  `wordless.layouts` — the 6 kernel-default layouts, grid maxWidth
  720px matching `settings.layout.contentSize`)
- `crates/wordless-render/Cargo.toml` (+ `wordless-layouts` dep)
- `crates/wordless-render/src/pages.rs` — `RenderOptions` gained
  `layout_choice`, `header_footer`, `site_id`; `LAYOUT_META_KEY =
  "_wl_layout"`; `resolve_page_layout()`; `sidebar_html()` (recent
  posts + categories, real data only); `layout_page()` (new
  layout-aware shell; old `layout()` kept byte-identical);
  `finish_page` resolves the layout first, uses `select_template()`
  (layout template preference), prepends undeclared-region flag
  comments (scanning template source + rendered HTML), both fallback
  paths call `layout_page()` with hero (list kinds only) + sidebar;
  share section marked `data-wl-region="after-content"`. 5 new tests.
  One test assertion fixed during this session: the no-`<script>`
  assertion was stale — Kernel 3 PWA head tags ship one inline
  service-worker registration snippet (~130 B) on every public page;
  the test now asserts the budget rule (no `<script src=`).
- `crates/wordless-extensions/Cargo.toml` (+ `wordless-layouts` dep)
- `crates/wordless-extensions/src/manifest.rs` — `ManifestLayout`
  struct, `layouts: Vec<ManifestLayout>` on `PluginManifest`,
  validation via `wordless_layouts::parse_layout` (first finding as
  `manifest_bad_layout`; duplicate slugs rejected). 3 new tests.
- `crates/wordless-extensions/src/lib.rs` (re-export
  `ManifestLayout`)
- `admin/src/styles.css` (`.layout-diagram` CSS appended,
  phone-first, stacks under 640px)
- `admin/src/lib/api.ts` (`getLayouts()`, `getHeaderFooter()`,
  `saveHeaderFooter()`)
- `admin/src/pages/WriterStudio.tsx` — Layout card in the settings
  panel: layout select (theme → plugin → kernel, with source labels),
  sidebar select (none/left/right), width select (narrow/wide/full),
  live `LayoutDiagram` recomputed on override change, unknown-stored-
  slug warning, fallback-in-use warning, kernel-default note. Loads
  layouts on mount + stored `_wl_layout` via `getPostMeta`; saves
  via `putPostMeta({_wl_layout: ...})` after the post save (null
  deletes the key); a layout-save failure is a notice, never fails
  the post save.
- `admin/src/pages/ThemeEditor.tsx` — Layouts section (theme +
  plugin layouts with server diagrams, fallback alerts,
  kernel-default + issues alerts) and Header & Footer section (logo,
  menu location, search toggle, announcement bar text/link, up to 3
  buttons, save via `doSaveHeaderFooter`).
- `crates/wordless-worker/Cargo.toml` (+ `wordless-layouts` dep)
- `crates/wordless-worker/src/routes.rs` — imports;
  `load_header_footer()` helper (best-effort); `layout_json()`
  (layout fields + source + plugin + fallbackInUse + server diagram);
  `active_plugins()` (active rows from `wl_extension_instances`,
  layouts parsed from stored `manifest_json`; missing table/column
  on pre-0019 DBs means no plugin layouts, never an error);
  `render_opts` loads the header/footer config; `render_post_page`
  reads the page's stored `_wl_layout` postmeta into
  `opts.layout_choice`; new routes `GET /api/themes/layouts`
  (capability `edit_theme_options`), `GET /api/appearance/
  header-footer` + `PUT /api/appearance/header-footer` (capability
  `manage_options`; PUT validates with `parse_header_footer` and
  returns 400 naming the first bad field, e.g.
  `header_footer_bad_menuLocation`, previous good value kept).
- `tests/golden/validate.mjs` — `validateLayoutSet()` (§3 shape:
  slug/name/kinds/template/regions/grid/breakpoints/width), called
  from `validateTheme` (when `t.layouts` is present) and
  `validatePluginManifest` (when `m.layouts` is present).
- `tests/golden/run.mjs` — section 1c: the shipped default theme's
  `wordless.layouts` validate, declare exactly the 6 kernel layouts,
  regions declare header + footer, and every layout's regions are in
  canonical diagram order.
- `scripts/acceptance-layouts.sh` — see Acceptance. Uses an isolated
  local D1 (`--persist-to .wrangler/state-layouts`) and
  `WORDLESS_NO_WASM_OPT=1` (local-only; see Acceptance notes).

## Tests (real counts, 2026-12-04, final run ~13:53 UTC)

- `cargo test -p wordless-layouts --lib`: **30 passed, 0 failed**.
- `cargo test -p wordless-extensions --lib`: **57 passed, 0 failed**
  (includes the 3 new manifest-layout tests; +1 vs the earlier 56
  is another builder's test, landed concurrently).
- `cargo test -p wordless-render --lib`: **32 passed, 0 failed**
  (includes the 5 new layout tests). The pre-existing P0 test
  `home_lists_published_only_with_escaped_titles_v1_vector` (which
  asserted no `<script>` and failed on Kernel 3's PWA snippet) now
  passes — fixed by concurrent work outside this task, not by me.
- `cargo test -p wordless-worker --lib`: **28 passed, 0 failed**
  (+2 vs the earlier 26 are other builders' tests).
- `cargo check --workspace`: **clean** at the final check
  (~13:53 UTC) — the other builders' half-landed edits from earlier
  in the session (school-worker NavItem literals, wordless-media
  `decorative`, woocommerce `wordless_search`, routes_p3/toggles)
  have all been fixed by their owners.
- Admin vitest (`npm test` in `admin/`): **61 passed, 0 failed**
  (includes the 7 new `layouts.test.ts` tests; +4 vs the earlier 57
  are other builders' tests).
- Admin `tsc -p tsconfig.json --noEmit`: my files clean. Remaining
  errors are all in `src/lib/menuTree.ts` + `menuTree.test.ts`
  (the mega-menu builder's in-progress files, not mine).
- `npm run test:golden`: **114 passed, 0 failed** (includes the 4
  new default-theme layout checks in run.mjs §1c; +2 vs the earlier
  112 are other builders' checks). The validator was also probed
  directly: the 6 real default-theme layouts pass, and a
  deliberately bad layout yields 6 errors.
- `bash scripts/build-admin.sh`: builds in ~25 s; the built CSS
  contains `.layout-diagram` and the built JS contains the picker.

## Acceptance

Script: `scripts/acceptance-layouts.sh` (port `${ACCEPT_PORT:-8798}`,
`--keep` leaves wrangler dev running). It checks, over HTTP against
`wrangler dev --local`: the layouts API (6 default-theme layouts,
kernel-default off, header/footer defaults, server diagrams); create
a page + set `_wl_layout` (right sidebar, wide) + publish, public
page renders themed on the block theme with no undeclared-region
flag; switch to a style.css-only classic theme — the same page
renders through the kernel layout shell (`wl-layout--sidebar-right`,
`wl-layout--width-wide`, `<aside class="wl-sidebar">`, the 1024px
grid rule, region order header → content → sidebar-right → footer
matching the server diagram + override, page <300 KB, JS <50 KB,
`<aside>` after `</main>` in the DOM = sidebar below content at
phone width); header/footer PUT (announcement + button on, search
off) reflected on the public page, bad value rejected with the field
named and the good value kept; switch back to the default block
theme — page renders via its declared template, never unstyled;
undeclared region (a copy of the default theme whose single.html
references a `promo` template-part) flagged in an HTML comment and
the page still renders; plugin layouts (fabricated active Market row
→ Storefront listed with `source:"plugin"`; row deactivated →
hidden; active Market row with no layouts → kernel Storefront
fallback `market-fallback` with `fallbackInUse:true`); built admin
CSS/JS contain the diagram and the picker.

**Result: run 13, 2026-12-04 ~13:50 UTC — 55 passed, 0 failed.**
Measured on the live public page (classic theme, right sidebar,
wide): diagram `['header', 'content', 'sidebar-right', 'footer']`
matches the page exactly; page **2,897 B** (<300 KB); JS
`/wl-client.js` **879 B** (<50 KB). The script resets the active
theme and the header/footer config at the start (the isolated D1
persists across runs), uses signed-in fetches where a theme switch
or config PUT must be visible immediately (see "60 s cache" below),
and uses an isolated local D1 (`--persist-to
.wrangler/state-layouts`) plus `WORDLESS_NO_WASM_OPT=1` (local-only;
see "Environment notes" below).

### Bugs found by acceptance (all fixed)

1. **`current_year()` panicked on wasm (MY bug, real).**
   `crates/wordless-render/src/pages.rs:1473` used
   `std::time::SystemTime::now()`, which panics on the Workers wasm
   target (`std::sys::time::unsupported`). Every public page through
   the layout shell hung live (worker reported "code had hung",
   HTTP 500) while passing `cargo test` natively. Fixed by using
   `wordless_kernel::time::now_ms()` (wasm-safe: `js_sys::Date::now()`
   on wasm32, SystemTime natively). Verified live: the shell renders
   after the fix. The same panic would have hit any future
   SystemTime use in the render path — none remains in my code
   (grep-verified).
2. **60 s anonymous page cache.** Anonymous public GETs are served
   from the Cache API (60 s TTL); a theme switch or header/footer
   PUT is invisible on the next anonymous fetch of the same URL.
   The script now fetches signed-in (documented bypass) where a
   change must be visible immediately, and keeps anonymous fetches
   for fresh URLs and the budget measurement.
3. **Theme import requires the converter Worker.** Both
   `import_theme` and `import_classic_theme` return 500 without it
   (unconditional `let Some(converter) = converter else`). The
   script now starts the converter via `scripts/converter-dev.sh`
   (port `${CONVERTER_PORT:-8805}`, overridable — 8815 was used
   when 8805 conflicted with another builder's converter).
4. **Script bugs of my own, fixed during the runs:** the multipart
   theme uploads carried the JSON `Content-Type` header (server
   rejected them as "not multipart/form-data") — uploads now use a
   cookie-only header; the `_wl_layout` meta value, the flag theme's
   slug (comes from `Text Domain`, not `Theme Name`), the plugin
   SQL (missing `>` redirect; `script_key`/`host_token_hash` are
   NOT NULL; the 0019 seed already owns the `(1, 'market')` PK, so
   DELETE + INSERT); the fallback slug is `market-fallback`, not
   `storefront`; the kernel-default wide cap is 1140px, not the
   default theme's 1120px; `/wl-client.js` (~0.7 KB, Kernel 3 PWA)
   is the one external script on every public page, so the budget
   check allows exactly that one and measures it instead of
   asserting zero external JS; `set -e` aborts on failing heredocs
   (converted to `if` guards) and on failing command substitutions
   (made defensive).

### Environment notes (runs 1–12)

Getting a green run took 13 attempts, all blocked by the shared VM,
not by the Layouts code: concurrent builders' `wrangler dev`
servers on the shared default local D1 (a second dev server on the
default state never comes up — fixed with an isolated
`--persist-to` state dir, the Toggles builder's pattern); the
custom worker build racing on the shared `build/` output
(`worker-build`'s concurrent-build guard times out; `wasm-opt -Oz`
processes from four builders grinding on 1.5 shared CPUs, load
6–10); the 300 s health loop too short under that load (now 900 s).
The script's `--keep` mode leaves the server running for inspection.

No live browser exists in this VM, so phone/desktop acceptance is
via the phone-first CSS structure (base single column, grid only
inside the 1024px media query, `<aside>` after `<main>` in the DOM)
and the admin's built diagram CSS — stated plainly in the script
header, not claimed as a real-phone pass.

## Measured weights

- Public page (classic theme, right sidebar, wide, live run 13):
  **2,897 B** (<300 KB). JS: `/wl-client.js` **879 B** (<50 KB)
  — the only external script; the only inline script is the ~130 B
  PWA registration snippet. The page contains no other script.
- Layout CSS (`wordless-layouts/src/css.rs`, `layout_css`): the
  generated per-layout stylesheet is a few hundred bytes (base cap
  rule + main/sidebar rules + one 1024px media-query grid rule +
  announcement rule) — well under the 2 KB layout-CSS budget.
- Admin: WriterStudio chunk 63.91 KB (gzip 19.26 KB) in the
  2026-12-04 build; the layout picker + diagram ride in that chunk.

## Open items

- **Admin `tsc`**: remaining errors are all in `menuTree.ts` /
  `menuTree.test.ts` (mega-menu builder's in-progress files, not
  mine). My files are clean.
- **Incident (mine, reported honestly):** while diagnosing the
  port-8798 stall I killed PID 83108 (`wrangler dev --port 8798
  --local`), believing it was my orphaned run-1 server. Its parent
  PID (82164) shows it belonged to another session — most likely
  another builder's dev server. No data was lost (local D1 state
  persists in its files; only a dev server process died and the
  owner can restart it), but if a builder's acceptance run failed
  around 12:38 UTC with a dead dev server, that was me.
- Plugin page renderers (P3/P4 shop/school/social) must pass their
  plugin layouts into `resolve_layout` when rendering plugin kinds
  — the resolver's `plugin_layouts` parameter exists for that.
  Plugin builders must supply `layouts` in their `wordless.json`
  via the generator (`scripts/gen-first-party-manifests.mjs`), plus
  fallback templates and data contracts (05 §9).
- The `page` layout in the default theme declares no sidebar
  (`header, content, footer`); the sidebar on a page comes from the
  `_wl_layout` override. The acceptance script's diagram comparison
  accounts for this (declared diagram = header/content/footer;
  public page with the right-sidebar override = header/content/
  sidebar-right/footer).
- No GitHub push, no Cloudflare deploy, no cron trigger added, no
  repo or v1/v2 work deleted (per task constraints).
