# WORDLESS v3 — P1 Completion Note (Shell + Writer)

Date: 2026-12-04. Package B (Kernel + Plugins), P1 only.
Scope: responsive dashboard shell on the P0 tokens + Writer Studio
replacing the v2 editor, per `docs/v3/01-design-tokens.md`,
`02-plugin-manifest.md`, `03-theme-contract.md`,
`04-document-model.md`. Nothing was pushed to GitHub, nothing was
deployed to Cloudflare, no repo or v1/v2 work was deleted except the
v2 editor file itself (replaced, see below), and no cron trigger was
added (account is at 5/5 free triggers).

## 1. What was built

### Dashboard shell (`admin/src/App.tsx`, `admin/src/styles.css`)

- Phone-first shell on the P0 `--wl-*` token layer (§2.1 colours, §3.1
  type scale, §4 spacing/radius/shadow, `--wl-content-width: 720px`,
  breakpoints 640/1024px). New shell/writer code references `--wl-*`
  only. The accent is the fixed P0 value (#1D4ED8 light / #60A5FA
  dark); surfaces/ink/borders still follow the active v2 dashboard
  theme vars (`--th-*`), so the user's chosen dashboard theme still
  applies. `data-wl-theme` (`dark` when the dashboard theme is
  `midnight`, else `light`) is set by `applyTheme` in
  `admin/src/lib/theme.ts`, so it is set before first paint.
- Flat sidebar and top bar: the v2 dark-teal gradient sidebar and the
  `backdrop-filter: blur(8px)` glass top bar are overridden flat.
  (The login page's radial-gradient glows were left alone — out of
  scope; P2 cleanup.)
- Left nav grouped by job: Content (Dashboard, Posts, Pages, Builder,
  Media, Files, Categories & Tags, Comments, Menus, AI, SEO, Content
  Studio), Appearance (Themes), Plugins (Plugins, Integrations),
  School, Store, Community, Settings (Users, Settings, Sites, Site
  Health, Activity, Conversion, Security, Backup, Import). All 27
  v2 pages keep working — 27 route cases in `App.tsx`, no page
  orphaned. `CommandCentre` is the AI route; `DashboardThemes` and
  `LoginCustomiser` are screens inside Settings.
- Suite gating (provisional): School / Store / Community groups show
  only when the suite is active, decided from `api.listExtensions()`:
  extensions list fails to load → show (fail open); no record mentions
  the suite → show (v2 core state — the suite has not been registered
  as a plugin instance yet, so it is active by definition); a record
  exists → show only when its status is active/loaded/enabled. P2
  registers the suites as real plugin instances and the gate becomes
  strict (no record = hidden).
- Top bar: site switcher (unchanged), search box opening the command
  palette on focus/click (Ctrl+K), live-site "View site" link, theme
  switcher (unchanged).
- Bottom nav on mobile (≤640px): Dashboard, Write (`#/posts/new`),
  Media, Comments, Menu (opens the sidebar drawer). Hidden on desktop
  (`.bottom-nav { display: none; }` base rule).
- One spacing scale, one button set, one form/table/empty-state style:
  the existing `components/elements.tsx` set, now driven by the
  `--wl-*` tokens in the shell/writer CSS. No purple-blue gradients,
  no glassmorphism, one accent, real numbers only.

### Writer Studio (`admin/src/pages/WriterStudio.tsx`, replaces the v2 editor)

- `admin/src/pages/Editor.tsx` (v2 editor) deleted — it is the file
  being replaced. No other v1/v2 work was deleted.
- Word-style ribbon with Home / Insert / Review tabs:
  - Home: style select (Normal, Heading 1/2, Quote, Caption), Bold,
    Italic, Link (Ctrl+K dialog), alignment, bullet/numbered lists,
    canvas Zoom (100/125/150% — a view preference like Word's zoom;
    it never changes the document). Font control is deliberately
    omitted: type comes from the active theme's tokens via Styles, and
    the canvas uses the theme's real fonts/spacing.
  - Insert: Image, Gallery, Table (rows/cols), Video embed (YouTube /
    Vimeo / Dailymotion, provider validated from the URL, privacy-
    enhanced lazy embed, never autoplayed), Divider (empty paragraph —
    not a v3.0 block, labelled as such), Button (paragraph with a link
    placeholder — not a v3.0 block, labelled as such), Quote.
  - Review: word count, reading time (200 wpm), Flesch readability
    estimate from the existing SEO analysis (only when the text is long
    enough), version history with one-click restore and diff, and an
    honest spelling note: "Spelling check is not available yet —
    Wordless does not guess at spelling." No spelling provider exists.
- Theme-width page canvas (`--wl-content-width: 720px`) with a
  "Content" heading above the block list (bug (b) fixed) and the
  placeholder rule `[data-placeholder]:empty::before`
  (bug (a) fixed) so the "Write… (type / for blocks)" hint renders.
- Styles (Heading 1/2, Quote, Caption, Normal) from theme tokens, one
  click each. Heading 1 only on the first block (enforced in the UI
  with a notice). Caption applies only to an image block.
- Post and page as one tool: the same component, `type="post" |
  "page"`; the difference is a setting, not a different editor.
- Right-hand panel (desktop) / bottom sheet (mobile): status &
  scheduling, categories, tags, featured image, excerpt, slug, SEO.
- Autosave every 10 s with a visible save state ("Saved 09:41",
  `en-NG` locale) and full version history with one-click restore.
  Autosave does NOT validate (messy drafts autosave fine); the
  publish/save path validates and refuses with the block id and rule.
- Keyboard-first: Ctrl/Cmd+S saves a revision (via a ref, avoiding
  the stale-closure bug), Ctrl/Cmd+B/I bold/italic, Ctrl/Cmd+K link
  dialog, slash commands (`/` menu: paragraph, heading, list, image,
  gallery, table, embed, code, quote), drag reorder, move up/down,
  delete. Full operation without a mouse.
- Mobile writing mode: ribbon collapses to six tools (B, I, Link, H2,
  List, Image), canvas full width, settings panel becomes a bottom
  sheet (`.sheet` / `.sheet-backdrop`).
- Local draft backup: every edit is mirrored to localStorage
  (debounced 300 ms) as a net for a tab closed inside the 10-second
  autosave window. On open, the newest of {local backup, server
  autosave, saved post} wins, with a notice saying which one was
  restored.

### Document model (`admin/src/lib/document.ts`, `crates/wordless-render/src/document.rs`, `crates/wordless-cms/src/document.rs`)

- v3 document stored as JSON in `post_content` (04 §1.1 cutover).
  Renderer detects v3 JSON and renders it byte-for-byte like the
  golden oracle (`tests/golden/render.mjs`); v2 block-comment HTML and
  classic HTML keep the legacy path unchanged.
- Client validator mirrors the server error codes; server validation
  runs on create/update before any write (autosave exempt).
- v2 → v3 migration (04 §8.1): separator → empty paragraph; v2 `raw`
  blocks (unknown `wp:*` or non-wp HTML) → P1 `"raw"` preservation
  block (`{type:"raw", attrs:{html}, content:""}`), which renders as
  nothing on the public site, is never created by the editor, and is
  never dropped. **Decision for P2 to ratify:** `"raw"` is outside
  contract §2.2's closed block list. The P0 contract was not edited.

### Featured-image endpoint — bug (c) fixed

- `PUT /api/posts/:id/featured-image` in
  `crates/wordless-worker/src/routes.rs`: body
  `{featuredImageId: number|null}` (tri-state; absent → 400); calls
  `update_post` with `featured_image_id` only (meta-only update: no
  revision, no empty row UPDATE); stored as `_thumbnail_id` in
  `wp_postmeta`; returns the post with `attach_publish_at` +
  `attach_featured_image`; capability `edit_posts`; logs
  `post.featured_image`; purges the post cache.
- Note: P0's "no endpoint" claim was stale — the write path already
  existed via `featuredImageId` on POST/PUT `/api/posts` and PUT
  `/api/posts/:id/meta`, plus `attach_featured_image` read-back. P1
  added the dedicated endpoint (the contract's first option) + admin
  wiring (`api.setFeaturedImage` in `admin/src/lib/api.ts`,
  `featuredImageId` on `Post` in `admin/src/lib/types.ts`) + route
  tests, rather than pretending nothing existed.
- Admin: featured image persists immediately via `setFeaturedImage`
  on saved posts (and in the create/update body for new ones).

### Theme-import dispatch — bug (d) fixed

- `import_theme_auto()` in `crates/wordless-themes/src/registry.rs`:
  extracts the ZIP once; theme.json present → block import; style.css
  only → classic import; neither → 400 "This ZIP has no style.css or
  theme.json, so it cannot be imported as a theme."
- `POST /api/themes/import` now calls it; `/api/themes/import-classic`
  is kept for the explicit classic path. The admin dropdown is gone:
  `api.importTheme(file)` returns `{theme, kind, warnings}` and
  `ThemeEditor.tsx` states which path was taken.
- Test `rejects_block_import_without_theme_json` was replaced by
  `auto_import_derives_kind_from_the_zip` (block ZIP → block;
  style.css-only ZIP → classic with kind `"classic"`; readme-only ZIP
  → the "no style.css or theme.json" error), per the task and
  contract 03 §2.3.

### Deploy guard (P0 §5 item 1)

- `scripts/deploy.mjs` step 0 now runs `npm run test:golden` after
  the cargo tests and fails the deploy on golden failure. Not yet
  exercised by a deploy (no deploy was performed in P1).

## 2. Files created / changed

Created:

- `crates/wordless-render/src/document.rs` — v3 document renderer
- `crates/wordless-cms/src/document.rs` — v3 document validator
- `tests/golden/snapshots/blog-document-rendered.html`
- `tests/golden/snapshots/school-document-rendered.html`
- `tests/golden/snapshots/shop-document-rendered.html`
- `tests/golden/snapshots/portfolio-document-rendered.html`
- `admin/src/lib/document.ts` — v3 document types, marker HTML, counts, client validation, local-draft backup
- `admin/src/lib/document.test.ts` — 9 tests
- `admin/src/pages/WriterStudio.tsx` — Writer Studio (2,080 lines)
- `scripts/acceptance-p1.sh` — P1 acceptance script (local wrangler dev, see §4)

Changed:

- `crates/wordless-render/src/pages.rs` — v3 document render hook in `render_post_content()`
- `crates/wordless-render/src/lib.rs` — `pub mod document`
- `crates/wordless-render/Cargo.toml` — `wordless-media` dependency
- `crates/wordless-cms/src/posts.rs` — validation wired into `create_post` / `update_post_inner`
- `crates/wordless-cms/src/lib.rs` — `pub mod document`
- `crates/wordless-worker/src/routes.rs` — featured-image endpoint, theme-import auto-dispatch, route tests
- `crates/wordless-themes/src/registry.rs` — `import_theme_auto()` + `AutoImportResult`
- `crates/wordless-themes/src/lib.rs` — export
- `scripts/deploy.mjs` — golden run in step 0
- `tests/golden/snapshots/CHANGES.md` — new P1 section
- `admin/src/styles.css` — P0 token layer, shell/writer CSS, placeholder rule, bottom nav, bottom sheet, mobile ribbon
- `admin/src/lib/api.ts` — `importTheme(file)`, `setFeaturedImage()`, `Post` import
- `admin/src/lib/types.ts` — `Post.featuredImageId`, `Revision.excerpt` / `Revision.isAutosave`
- `admin/src/lib/theme.ts` — `applyTheme` also sets `data-wl-theme`
- `admin/src/App.tsx` — shell rewrite (nav regrouping, suite gate, bottom nav, top-bar search + View site, WriterStudio routes)
- `admin/src/pages/ThemeEditor.tsx` — kind dropdown removed, derived-kind notice
- `admin/package.json` — `"test": "vitest run"` script

Deleted:

- `admin/src/pages/Editor.tsx` — the v2 editor, replaced by Writer Studio. (Only this file; no other v1/v2 work was deleted.)

## 3. Test results (real counts, 2026-12-04)

| Command | Result |
|---|---|
| `cargo test --workspace --lib` (needs `~/.cargo/bin` on PATH) | **653 passed, 0 failed** (34 test-result lines; baseline 636, +17 new) |
| `npm run test:golden` | **81 passed, 0 failed** (4 golden sites) |
| `npm test` in `admin/` (vitest) | **15 passed, 0 failed** — `src/lib/document.test.ts` (9) + `src/editor/blocks.test.ts` (6). One suite is reported "failed" only because vitest collects `src/lib/builderHistory.test.ts`, a `node:test` file (its header says run with `node --test`); under `node --test` it passes **3/3**. Pre-existing, not a P1 regression. |
| `tsc -p tsconfig.json --noEmit` in `admin/` | Clean, exit 0 |
| `bash scripts/build-admin.sh` | Builds (see §5) |
| `bash scripts/acceptance-p1.sh` | **33 passed, 0 failed** (see §4) |

Pre-existing warnings only (unused `set_option` in
`crates/wordless-cms/src/login_branding.rs:37`, unused
`get_option_value` in `routes.rs:59`, unused `Result` somewhere) —
none introduced by P1.

## 4. Acceptance-test evidence

`scripts/acceptance-p1.sh` runs the Rust worker under local
`wrangler dev --local` on port 8797 against a local D1 (migrations
applied, one seeded admin + one seeded attachment row), then checks
over HTTP. Run on 2026-12-04: **33 passed, 0 failed.**

What it did, in order:

1. Logged in as the seeded local admin (`admin` /
   `smoke-admin-2026`, local-dev only).
2. Created a draft post with a v3 document (H1 + paragraph with
   `*bold*` and a `[link](https://example.com)`) — 201.
3. Autosaved a second version adding a paragraph — 200.
4. Re-read the post: the saved row still holds the first draft (the
   autosave did not overwrite it — WordPress semantics).
5. Listed revisions: the autosave revision is present, flagged
   `"isAutosave":true`, and holds the newer draft; read it directly
   by id — content matches.
6. `PUT /api/posts/:id/featured-image` with the seeded attachment id
   — 200, `"featuredImageId":9001` on write and on read-back; bad id
   `999999` → 400; `null` → 200 and the id is gone on read-back.
7. Published the post — 200. `GET /?p=<id>` renders the v3 document:
   heading, `<strong>bold</strong>`, `<a href="https://example.com">`
   all present; the unsaved autosave paragraph is correctly NOT on
   the public page.
8. `GET /admin/` serves the built admin SPA — 200. Built CSS contains
   `.bottom-nav`, `.ribbon-mobile`, `.sheet`, the `max-width:640px`
   breakpoint, the `data-placeholder` rule and `.writer-canvas`;
   built JS ships Writer Studio and the autosave-restore code.

Two findings the acceptance run caught, both fixed in P1:

- The script first used PUT for autosave and got 405 — the route is
  POST. The admin client was already correct (`api.post`), so only
  the script was wrong.
- The editor did not load the server autosave on open: the autosave
  lived in the revisions list but only the localStorage backup was
  consulted, so edits made on another device would never load. Fixed:
  `Revision` now carries `isAutosave` (admin type), and Writer Studio
  fetches revisions before choosing the document — the newest
  autosave newer than the post's `modified` time wins over the saved
  copy (the local backup still wins when it is newer), with a notice
  ("Restored the autosave from … — newer than the last saved
  version. Save to keep it.").

What was NOT tested, stated plainly: **no live browser exists in
this VM, so Writer Studio was not clicked through in a real browser,
no contentEditable was typed in, and no real phone was used.** The
phone part of the proposal's acceptance test (write and publish a
post entirely on a phone; close the tab mid-draft, lose nothing) is
therefore not fully proven. What stands in its place: the server-side
autosave/revision/featured-image/publish/render flow above (33
checks), the built-CSS mobile checks (640px breakpoint, bottom nav
hidden on desktop, six-tool ribbon, bottom sheet), and the
localStorage + server-autosave restore logic in code. A real-phone
pass is a P2 item.

Note on the local D1: it is shared scratch — it already held the
parity corpus seed (`admin` / `parity-admin-2026`, plus `ed` and
`carol`). The acceptance script resets the local admin password to
the smoke value before running (other local users untouched), because
its `INSERT OR IGNORE` seed would otherwise be a no-op and login
would 401.

## 5. Measured dashboard first-load weight

Local production build (`bash scripts/build-admin.sh`,
`admin/dist/admin/`), measured 2026-12-04 after the final P1 change:

| File | Plain | gzip |
|---|---|---|
| `index.html` | 411 B | 275 B |
| `assets/index-*.css` | 55,161 B | 11,533 B |
| `assets/index-*.js` | 530,096 B | 151,375 B |
| **Total** | **585,668 B** | **163,183 B** |

- **Transferred (gzip) 163,183 B — PASS against the <500 KB budget.**
  P0 staging baseline was 154,871 B gzip; P1 adds 8,312 B gzip
  (Writer Studio + `document.ts` + shell/writer CSS).
- **Uncompressed 585,668 B — over 500 KB.** This was already true
  before P1 (551,070 B; P1 adds 34,598 B). The JS is a single
  530 KB chunk; vite warns about it and suggests dynamic `import()`
  code-splitting. That is the P2 fix — see open items.
- Public-page budgets were not worsened by P1: the pre-existing P0
  findings stand (staging theme CSS 121 KB uncompressed, 12× the
  local default; post page's 201 KB image is an unresized original,
  derivatives unbound). The golden suite still passes 81/0, including
  its budget checks.

## 6. Open items for P2

1. **Ratify the `"raw"` preservation block** (04 §2.2's closed block
   list does not include it) or define a migration path for it.
2. **Code-split the admin JS bundle** — one 530 KB chunk; uncompressed
   dashboard load 585,668 B > 500 KB. Dynamic `import()` per page
   (Writer Studio is the obvious first split).
3. **Real-phone acceptance pass** — write + publish a post entirely
   on a phone; close the tab mid-draft and confirm nothing is lost
   (localStorage backup + server autosave restore are in place, but
   never exercised on a real phone).
4. **Full token migration of all 27 pages** — P1 added the `--wl-*`
   layer for the shell and Writer Studio; page surfaces still follow
   the v2 `--th-*` dashboard theme vars. Decide whether pages move to
   fixed P0 values or keep following the dashboard theme.
5. **P2 kernel split** — School / Store / Community become real
   plugin instances; the suite gate in `App.tsx` becomes strict (no
   record = hidden) and inactive suites ship zero code and zero
   queries.
6. **PDF export mechanism** — undecided (proposal p7 lists it; no
   mechanism chosen in P1).
7. **Scheduled `future` posts sweep** — undecided (no new cron
   trigger may be added; account is at 5/5).
8. **Spelling and readability providers** — Review tab is honest that
   spelling is unavailable; readability is a Flesch estimate from the
   existing SEO analysis only.
9. **Nested pages/lists, custom HTML, divider/button blocks** — not
   v3.0 blocks; Divider/Button are paragraph workarounds in the
   Insert menu, labelled as such.
10. **Per-capability partial grants** — not in P1 scope.
11. **Theme CSS budget + image derivatives** — staging theme CSS
    121 KB uncompressed (12× local default); post images unresized
    (201 KB original). Pre-existing P0 findings, not made worse by P1.
12. **TTFB on 4G** — unmeasured (warm staging TTFB 0.40 s, cold
    10–21 s, per P0).
13. **Package C** — not built.
14. **Login page gradient glows** — left alone in P1; P2 cleanup.
15. **Vitest collection quirk** — `src/lib/builderHistory.test.ts`
    is a `node:test` file that vitest collects and reports as a failed
    suite; exclude it from vitest or convert it.
16. **No git in this VM** — `~/workspace/wordless/wordless-rust`
    has no `.git` directory; nothing could be committed or pushed.
    The durable record of P1 is this note plus the files listed in §2.
