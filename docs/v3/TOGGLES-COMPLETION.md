# Advanced Toggles — completion note (Package B)

Status: **done, verified end to end locally.** 2026-12-04.

The Toggles system is a real feature-flag / switch system, not a
settings page of checkboxes: one catalogue (`crates/wordless-toggles`),
one screen (Settings > Toggles), one API (`/api/toggles`), and every
switch wired to a live effect. Contract: `docs/v3/06-toggles-contract.md`.

## What was built

- **Contract first** — `docs/v3/06-toggles-contract.md` (~19 KB): every
  toggle's id, name, description, group, default, scope, dependencies,
  effect, effect note and audit behaviour; storage model (site value /
  network default / catalogue default); plugin lifecycle rules (the
  Toggles switch drives `wordless-extensions` activation, it does not
  duplicate it); delegated toggles; the effects table (§7, normative);
  audit rules (§8); API + screen spec (§9–§10); conformance checklist.
  Two amendments landed during the build: the dependency re-check on
  write applies only when switching **on** (switching off is always
  allowed); delegated toggles accept site scope only (network scope →
  `toggle_scope_invalid`). The catalogue table (§1) names all 18
  toggles explicitly.
- **New crate `crates/wordless-toggles`** — registry of 18 toggles
  (11 core, 5 plugin, 2 delegated), site/network/default resolution,
  dependency evaluation from caller-supplied status, plugin state read
  from `wl_extension_instances`, audit helpers. 10/10 lib tests.
- **Mail gating** — `wordless-mail`: Mail off queues instead of
  sending (`send_templated`, `send_raw`, `process_due` skips without
  consuming attempts, `retry_queued` refuses), with the reason
  "Mail is switched off in Settings > Toggles". Switching back on lets
  the next sweep deliver. 28/28 lib tests (incl. the new
  `mail_off_queues_and_switching_back_on_delivers`).
- **Analytics gating** — `wordless-render`: the snippet is injected
  only while the Analytics toggle is on (2 lines + dep).
- **Search-indexing gating** — `wordless-seo-worker`: sitemaps 404
  `search_indexing_disabled`, robots.txt disallow-all while off.
- **Worker routes** — `wordless-worker`: `GET /api/toggles`,
  `PUT /api/toggles/:id`, `POST /api/toggles/:id/reset`
  (`manage_options`; plugin flips additionally need
  `install_plugins`); writer locked (409 `toggle_locked`); unmet
  dependency on switch-on (409 `toggle_dependency_unmet`); destructive
  without confirm (400 `confirm_required`); every change audited as
  `toggle.change`. Maintenance / coming-soon gate (503 page, admins
  still sign in, `/api` and `/admin` excluded, maintenance wins);
  public-API gate (anonymous `/api/*` → 403 `public_api_disabled`,
  allowlist login/health/login-branding); `X-Robots-Tag: noindex,
  nofollow` on public GET 200s while indexing is off (60 s cache
  caveat documented in the contract); comments off → 403
  `comments_disabled` (API + public form) and no comment mail while
  `comment_notifications` is off; all 21 `/api/ai/*` handlers refuse
  with 403 `ai_disabled` while AI is off.
- **Admin UI** — `admin/src/pages/Toggles.tsx` (new): the one Toggles
  screen in Settings, grouped Content / Appearance / Plugins / Mail /
  Security / Site, each row with name, plain description, what it
  affects, state, who changed it and when (or "Not changed yet"),
  source badge ("Set for this site" / "Network default" / "Wordless
  default"), site-vs-network scope control, reset-to-network-default
  for site overrides, disabled + reason for unmet dependencies,
  confirm modal for destructive switches naming what happens and what
  is kept, plugin approval summary inline, and the
  `wordless:v3-plugins-changed` + `wordless:toggles-changed` events
  after a flip. `Settings.tsx` gains the Toggles tab.
  AI-off hiding: `CommandCentre.tsx` shows "AI assistance is switched
  off in Settings > Toggles" instead of its panels (and skips the AI
  calls that would 403); `Studio.tsx` hides the "Content ideas (AI)"
  card and the "Recent AI drafts" list with the same note;
  `App.tsx` hides the `#/ai` nav item and palette entry while AI is
  off (fail-open when the toggles list cannot load; refetches on
  `wordless:toggles-changed`). `api.ts` gains
  `listToggles` / `setToggle` / `resetToggle`; `types.ts` gains
  `ToggleView` / `ToggleList` / `ToggleApproval`.
- **Golden harness** — `tests/golden/fixtures/toggles.json` (18 rows),
  `validateToggles` in `validate.mjs`, and §1d checks in `run.mjs`:
  the fixture is well-formed and every fixture id is named in the
  contract catalogue. The Rust test `registry_matches_golden_fixture`
  pins fixture ↔ registry.
- **Acceptance script** — `scripts/acceptance-toggles.sh` (see below).

## Test results (real counts, 2026-12-04)

| Command | Result |
|---|---|
| `cargo test -p wordless-toggles --lib` | 10 passed, 0 failed |
| `cargo test -p wordless-mail --lib` | 28 passed, 0 failed |
| `cargo test -p wordless-worker --lib` | 26 passed, 0 failed |
| `cargo test -p wordless-seo-worker --lib` | 0 tests (compiles clean) |
| `cargo test -p wordless-school-worker --lib` | 0 tests (compiles clean) |
| `cargo test --workspace --lib --no-fail-fast --exclude wordless-school-worker` | **823 passed, 1 failed** (41 crates; the 1 failure is the Layouts builder's render test, see open items) |
| `cargo check -p wordless-mail / wordless-render / wordless-worker / wordless-school-worker` | all clean (worker: warnings only) |
| `npm run test:golden` | **114 passed, 0 failed** |
| `npm test` (admin vitest) | **40 passed, 0 failed** |
| `npx tsc -p tsconfig.json --noEmit` (admin) | **5 errors, all in other builders' files** (see open items) |
| `bash scripts/build-admin.sh` | passes (vite build, ~30 s; the Toggles screen ships in the Settings chunk) |
| `bash scripts/acceptance-toggles.sh` | **121 passed, 0 failed** (run 7, EXIT=0) |

## Acceptance evidence (`scripts/acceptance-toggles.sh`, 121 checks)

Runs the main worker + SEO worker under local `wrangler dev`
against an **isolated** local D1 (`--persist-to
.wrangler/state-toggles`, ports 9123 main / 9124 SEO / 9125 echo —
the shared D1 and the 88xx ports were in use by other builders'
running servers; see "Environment notes" below). Seeds one admin,
one order (`ORD-ACCEPT-1`), one analytics config. Proved live:

- Market on → `/shop` 200, `/api/commerce/orders` 200 listing the
  seeded order; Market off → both 404 `plugin_inactive` within one
  request, nav source no longer shows Market active, the order row
  is still in D1 (`SELECT COUNT(*) … = 1`); Market on again → shop
  and order back.
- Maintenance on → anonymous `GET /` 503 "We will be back soon",
  `/api/health` 200, admin sign-in 200, `/admin/` 200; off → 200.
  Coming-soon on → 503 "Coming soon"; off → normal.
- `comment_notifications` disabled + "Needs Mail configured" while
  Mail is Test Mode; `PUT` on → 409 `toggle_dependency_unmet`;
  after configuring a generic provider (local echo server) it is
  available and flips on.
- Mail off → `POST /api/mail/send` returns queued with the
  "switched off" reason, nothing reaches the echo provider, the
  retry sweep reports `stillQueued: 1` and delivers nothing; Mail
  on → retry sweep delivers (`sent: 1`, echo server got it).
- AI off → `GET /api/ai/providers` 403 `ai_disabled`; on → 200.
- Public API off → anonymous `GET /api/posts` 403
  `public_api_disabled`, signed-in call still 200; on → normal.
- Search indexing off → `X-Robots-Tag: noindex` on `/`, robots.txt
  disallow-all, `/sitemap.xml` 404 (generic not-found page through
  the proxy; the SEO worker itself answers 404
  `search_indexing_disabled` when asked directly); on → robots.txt
  no longer disallow-all.
- Comments off → `POST` comment 403 `comments_disabled`; on → 201.
- Registration: network write shows source `network` with the
  "No public sign-up page exists yet" note; site override shows
  source `site`; reset returns to the network default.
- Analytics off → the `G-TOGGLES123` snippet disappears from the
  home page; on → present.
- `GET /api/activity` records every change as `toggle.change` with
  the admin user id (`actorId: 1`) and details naming the switch
  ("Maintenance mode", "Market").
- The built admin ships the Toggles screen (Settings chunk contains
  "Set for this site" and the confirm copy).

## Files created / changed (exact paths)

Created:
- `crates/wordless-toggles/Cargo.toml`
- `crates/wordless-toggles/src/lib.rs`
- `crates/wordless-toggles/src/registry.rs`
- `crates/wordless-toggles/src/state.rs`
- `crates/wordless-toggles/src/test_support.rs`
- `crates/wordless-worker/src/routes_toggles.rs`
- `admin/src/pages/Toggles.tsx`
- `scripts/acceptance-toggles.sh`
- `docs/v3/TOGGLES-COMPLETION.md` (this note)

Changed:
- `Cargo.toml` (workspace member `crates/wordless-toggles`)
- `docs/v3/06-toggles-contract.md` (contract + catalogue table)
- `tests/golden/fixtures/toggles.json` (18-row catalogue fixture)
- `tests/golden/validate.mjs` (`validateToggles`)
- `tests/golden/run.mjs` (§1d toggles checks)
- `crates/wordless-mail/Cargo.toml`, `crates/wordless-mail/src/service.rs`
- `crates/wordless-render/Cargo.toml`, `crates/wordless-render/src/pages.rs` (2 lines: analytics gate + call site)
- `crates/wordless-seo-worker/Cargo.toml`, `crates/wordless-seo-worker/src/routes_seo.rs`
- `crates/wordless-worker/Cargo.toml`
- `crates/wordless-worker/src/lib.rs` (maintenance / coming-soon / public-API gates, `X-Robots-Tag`)
- `crates/wordless-worker/src/routes.rs` (comments gate, comment-notification gate)
- `crates/wordless-worker/src/routes_p3.rs` (`require_ai_enabled` in all 21 `/api/ai/*` handlers)
- `admin/src/lib/types.ts` (Toggle types)
- `admin/src/lib/api.ts` (toggles client methods)
- `admin/src/pages/Settings.tsx` (Toggles tab)
- `admin/src/pages/CommandCentre.tsx` (AI-off notice)
- `admin/src/pages/Studio.tsx` (AI cards hidden while off)
- `admin/src/App.tsx` (AI nav item hidden while off, `wordless:toggles-changed` refetch)

Nothing pushed to GitHub, nothing deployed to Cloudflare, no cron
trigger added, no repo or v1/v2 work deleted.

## Open items

1. **`tsc` fails on other builders' files** (not mine — do not fix by
   guessing): `admin/src/pages/ThemeEditor.tsx:441,444,453` and
   `admin/src/pages/WriterStudio.tsx:1300,1305` use
   `tone="amber"` on `Alert`, but `AlertTone` in
   `admin/src/components/elements.tsx:739` is `"ok" | "warn" | "err"
   | "info"`. Either the tone type gains `"amber"` or those call
   sites change to `"warn"` — the owners' call. My files typecheck.
2. **One render test fails** (Layouts builder's area, not mine):
   `wordless-render pages::tests::home_lists_published_only_with_escaped_titles_v1_vector`
   — the `<script>` assertion trips on the PWA `serviceWorker`
   script the Layouts builder added to the page head. Re-run after
   their fix; my render change is 2 lines and unrelated.
3. **School-worker NavItem errors are fixed** (owner fixed
   `routes_school.rs` during this session; `cargo check -p
   wordless-school-worker` is clean, 0 tests). The workspace run
   above still used `--exclude wordless-school-worker` because the
   fix landed mid-run; a plain `cargo test --workspace --lib` should
   now pass except item 2.
4. **Registration toggle has no live effect yet** — no public
   sign-up page exists in v3.0, so the switch stores and shows its
   `effect_note` ("No public sign-up page exists yet") until that
   page ships. Contract §7, deliberate.
5. **Writer Studio has no AI surface in v3.0** — nothing to hide
   there; AI hiding covers the Command Centre and the Studio's AI
   cards. Contract §7.
6. **Live-browser proof not done** — this subagent has no live
   browser: clicking the switches in Settings > Toggles and watching
   the admin nav hide a plugin were proved at the HTTP level only
   (the same `PUT /api/toggles/:id` the screen calls, plus the
   shipped-JS checks). A browser pass is still worthwhile on
   staging.
7. **No real provider mail send** — the echo server proves the HTTP
   send path with the same fetch and payload shape; a live send
   still needs a real provider key on staging.

## Environment notes (for the next acceptance run)

- The shared local D1 (`.wrangler/state`) and the 88xx ports were
  busy with other builders' running `wrangler dev` servers during
  this session (mail on 8797, others on 8798/8801/8805/8821/8831,
  echo servers on 8898). The script therefore uses its own ports
  (9123/9124/9125, overridable via `ACCEPT_PORT`/`SEO_PORT`/
  `ECHO_PORT`) and its own `--persist-to` dir
  (`.wrangler/state-toggles`), and resets toggle + mail state in
  the seed so runs are independent. Check `ss -tln` before
  re-running; if a port is taken the script now fails fast with a
  clear message instead of waiting 13 minutes against someone
  else's worker.
- `WORDLESS_NO_WASM_OPT=1` is exported by the script: wasm-opt
  -Oz adds ~90 s per build (far more with four concurrent
  wasm-opts) and its 3 MiB gate is a deploy concern, not an
  acceptance concern. Without it the health waits expired
  mid-optimise twice. Five concurrent `worker-build` processes were
  seen stomping the shared `crates/wordless-worker/build/` dir;
  worker-build itself times out waiting for a concurrent build
  (`build/.tmp is still being updated`) — retry the run if that
  fires.
- `wrangler dev` processes do not reliably die on SIGTERM and
  orphan their workerd children, which keep holding the port.
  Clean up by exact PID (`ss -tlnp` → kill the workerd PID), never
  with `pkill -f` on a pattern that also appears in your own
  command line (it kills your own shell).
- The Toggles list re-serialises through `serde_json::Value`, so
  keys sort alphabetically — tests must not assert field adjacency
  in the JSON. Public GET 200s are cached 60 s, so acceptance
  fetches that assert fresh content need a cache-busting query
  string. The proxied sitemap/robots 404s render the generic HTML
  not-found page; the machine code is proven by asking the SEO
  worker directly.
