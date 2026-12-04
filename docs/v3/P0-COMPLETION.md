# WORDLESS v3 — P0 Completion Note (Package B)

**Date:** 2026-12-04. **Scope:** P0 only — contracts written and tested,
no new screens. Nothing was pushed to GitHub, nothing was deployed to
Cloudflare (staging or production), no repo or v1/v2 work was deleted.
No new cron trigger was added (the account is at 5/5 free triggers).

## 1. Files created / changed (exact paths)

All paths under `~/workspace/wordless/wordless-rust/`.

### Created — contract documents (`docs/v3/`)

| File | What it settles |
|---|---|
| `docs/v3/01-design-tokens.md` | Colour/type/spacing/radius/shadow scales, light+dark values, one-accent rule, anti-AI-look rules (checkable subset), Nigerian money/date/phone formats, 24-component set, responsive shell, zero-cost rule for inactive plugins |
| `docs/v3/02-plugin-manifest.md` | `wordless.json` fields (required/optional, exact validation, error codes), semver `requiredKernel` ranges, table/migration rules (additive only), routes/menu/templates, the 11 v2 capability ids, WASM sandbox rules (no PHP ever executes), activation lifecycle (check → approve → migrate → register → activate; deactivate keeps data, remove deletes only on explicit choice), free-tier constraints, Package C directory data model + contract checks only (no public marketplace) |
| `docs/v3/03-theme-contract.md` | Four-part theme package, token binding, required templates (Home, Single Post, Page, Archive, Search, 404, Index + plugin templates Product/Course/Exam/Profile), regions (header/footer/sidebar/after-content), customizer schema, fallback-template rule, starter themes (Journal, Campus, Storefront, Community, Blank Canvas), **theme kind is derived, never user-chosen** (fixes the v2 dropdown bug that hard-failed classic themes) |
| `docs/v3/04-document-model.md` | Document JSON (`version: 3`, blocks), 9 block types each with its own validation, inline formatting, one-H1 rule, post/page as one tool differing by settings, right-hand panel fields with storage mapping (`_thumbnail_id`, `_wl_seo_*`), .docx/PDF export from the same source, autosave, Writer Studio behaviour |

### Created — golden-site tests (`tests/golden/`)

| File | What it is |
|---|---|
| `tests/golden/README.md` | How to run, what is checked, what it cannot do, snapshot-change procedure |
| `tests/golden/run.mjs` | Entry point; validates, renders, snapshot-compares, budgets, reports counts; exit 1 on any failure |
| `tests/golden/validate.mjs` | Executable form of the contracts (manifest / theme / document validators) |
| `tests/golden/render.mjs` | Reference block→HTML renderer + page assembly (test oracle, not the product renderer) |
| `tests/golden/budgets.mjs` | Budget checks on transferred bytes |
| `tests/golden/gen-fixtures.mjs` | Deterministic fixture generator (one shared token set) |
| `tests/golden/fixtures/blog.json` | Golden blog (The Lagos Notebook, Journal theme, Writer only) |
| `tests/golden/fixtures/school.json` | Golden school (Faith and Love College, Campus theme, Edu plugin, fees in ₦) |
| `tests/golden/fixtures/shop.json` | Golden shop (Ado Market Store, Storefront theme, Market plugin, prices in ₦) |
| `tests/golden/fixtures/portfolio.json` | Golden portfolio (Olawande photography, Blank Canvas theme, Writer only) |
| `tests/golden/snapshots/*.html`, `*-api.json`, `*-document.json` (20 files) | Stored expected outputs, 5 per site (home / post / plugin / api / document) |
| `tests/golden/snapshots/CHANGES.md` | Log of approved snapshot changes (initial baseline, 2026-12-04) |

### Changed

| File | Change |
|---|---|
| `package.json` | Added `"test:golden": "node tests/golden/run.mjs"` (no other change) |

### Deliberately NOT changed

- No Rust source, no React page, no `wrangler.toml`, no migration, no
  `scripts/deploy.mjs` (wiring the golden run into the deploy guard is a
  P1 task — see §5). No new screens, per the P0 brief.
- The local `wrangler dev` runs rebuilt the Worker WASM from unchanged
  source (`crates/wordless-worker/build/index_bg.wasm`, same 2,935,726
  bytes as the 20 Nov artifact) and created/updated local `.wrangler`
  state; no source file was modified by the build.

## 2. Test commands run, with real counts

| Command | Result |
|---|---|
| `cargo test --workspace --lib` (baseline, before P0 changes; P0 touches no Rust, so this is the standing suite) | **636 passed, 0 failed**, exit 0 (full log: `/tmp/wl-cargo-test.log`) |
| `node tests/golden/gen-fixtures.mjs` | 4 fixtures written, deterministic |
| `UPDATE_SNAPSHOTS=1 node tests/golden/run.mjs` | Snapshots written (20 files), **81 passed, 0 failed** |
| `node tests/golden/run.mjs` (also via `npm run test:golden`) | **81 passed, 0 failed** (4 golden sites), exit 0 |
| Negative test: appended `<!-- tamper -->` to `snapshots/blog-home.html`, ran `node tests/golden/run.mjs`, restored the file | **80 passed, 1 failed**, exit 1 — the harness fails a release on an unapproved snapshot change, as designed; restored run back to 81/0 |

The golden harness runs locally in under a second with plain Node ≥ 20,
no dependencies, no network, no deploy.

## 3. Measured budgets (real numbers, no invented figures)

Method: `curl` read-only GETs, 2026-12-04 ~10:35–10:50 WAT. Staging is
`https://wordless-staging.ola1de-olawande.workers.dev`. Local is
`wrangler dev --local` on port 8797 (see the local-dev note below).
"Transferred" = bytes actually downloaded (gzip where the server
compresses). 1 KB = 1,024 B.

### 3.1 Budget table

| Budget | Limit | Measured | Verdict |
|---|---|---|---|
| Public page < 300 KB transferred | 307,200 B | Staging home: HTML 2,585 B plain / 1,306 B gzip + theme.css 19,496 B gzip = **20,802 B** transferred. Staging post: HTML 10,038 B + theme.css 19,496 B gzip + post image 201,100 B = **~230,600 B** worst case (HTML ungzipped in that sum; gzip would be lower) | **PASS** (both pages; the post page passes only because the image is 201 KB — one more large image would break it) |
| Public-page JS < 50 KB | 51,200 B | Staging home and post pages contain **0 B** of JavaScript (no `<script>` tags at all) | **PASS** |
| Dashboard first load < 500 KB | 512,000 B | Staging, transferred (gzip): HTML 411 B + JS 144,801 B + CSS 9,659 B = **154,871 B**. Uncompressed: 411 + 505,430 + 45,229 = **551,070 B** | **PASS** on transferred bytes (the budget's wording); **FAIL** uncompressed — the 505 KB JS bundle exceeds 500 KB before compression, so the budget depends entirely on gzip staying on |
| TTFB < 1.5 s on 4G | 1.5 s | Staging home TTFB across 6 requests: 20.67 s, 13.29 s, 13.18 s, 0.40 s (plus 14.75 s on the gzip run and 11.37 s / 10.29 s for theme.css / post page on cold hits); warmest request **0.40 s**. `/api/health` 0.39 s. Local dev (loopback): warm home **0.033–0.050 s**, first hit 0.69 s | **MIXED** — warm staging passes (0.40 s), cold/first hits fail badly (10–21 s). 4G itself is **UNMEASURED** (no 4G throttling is available from curl on this VM; the numbers below are wired/local) |
| Inactive plugin cost: zero code, zero queries | 0 | Golden blog site (Writer + Themes only): rendered pages contain no Edu/Market/Socio asset, class, route or API string — asserted by the harness, passing | **PASS** (fixture-level; the Worker-side proof is a P1/P2 test) |
| Worker size (free-tier 3 MiB limit) | 3,145,728 B | Main Worker WASM, fresh local rebuild 2026-12-04 10:41: **2,935,726 B (93.3%, headroom 210,002 B)** — identical to the 20 Nov artifact (`node scripts/size-report.mjs`: PASS). Split workers: converter 619,641 B; social 618,060 B; woo 881,877 B; school 650,443 B; seo 807,836 B (from the 20 Nov build artifacts; not rebuilt in P0) | **PASS** (main Worker), with only 210 KB headroom — the kernel split in P2 must not grow the main Worker |

### 3.2 Raw measurements (for audit)

- Staging `/`: 200, 2,585 B, TTFB 20.67 s / 13.29 s / 13.18 s / 0.40 s across
  four sequential plain requests; gzip run 1,306 B, TTFB 14.75 s.
  No `<script>` tags; one stylesheet `/theme.css?v=f008b4773db4`; one post
  link; one image on the post page.
- Staging `/api/health`: 200, 103 B, TTFB 0.39 s,
  `{"data":{"status":"ok","time":"2026-12-04T10:35:30.892Z","version":"2.0.0-dev"},"error":null,"ok":true}`.
- Staging `/theme.css?v=f008b4773db4`: 200, 121,568 B plain / 19,496 B gzip,
  TTFB 8.75–11.37 s. **Note:** the staging theme's CSS is 121 KB
  uncompressed — 12× the local default theme's 10,663 B. Staging is
  evidently running a heavier theme than the local default; that CSS alone
  is 40% of the public-page budget before compression.
- Staging post page (`/epl-osimhen-open-to-man-utd-move-as-pochettino-eyes-striker-signing`):
  200, 10,038 B, TTFB 10.29 s.
- Staging `/media/9006a235-Osimhen.jpeg`: 200, **201,100 B** — an
  unresized original; image derivatives are unbound (v2 M9 rule: serve the
  original and say so). This single image is 65% of the post page's
  transferred weight.
- Staging `/admin/`: 200, 411 B, TTFB 0.51 s. Admin JS
  `/admin/assets/index-_SWLBedp.js`: 505,430 B plain / 144,801 B gzip.
  Admin CSS: 45,229 B plain / 9,659 B gzip.
- Local dev (`wrangler dev --local`, port 8797): home 200, 2,941 B, TTFB
  warm 0.033–0.050 s, first hit 0.69 s; `/api/health` 103 B, 0.088 s;
  `/theme.css` 10,663 B plain / 2,902 B gzip; admin JS 505,430 B plain /
  145,383 B gzip (slightly different hash/build from staging's 144,801 B);
  `/sitemap.xml` returned **503 locally** — fresh local D1 with no seed
  data; a local-seed artifact, not a product verdict (staging's sitemap
  is 200, 729 B).
- **Local-dev note:** plain `wrangler dev` (remote mode) fails in this
  environment because the `[ai]` binding forces a remote session and
  there is no `CLOUDFLARE_API_TOKEN` here — and none was sought or used.
  `wrangler dev --local` works (build takes ~2–3 min, mostly wasm-opt).
  The dev server was stopped afterwards; port 8797 is free. The first
  attempt also failed only because `worker-build` was not on PATH
  (`~/.cargo/bin`); retrying with the cargo bin directory on PATH fixed it.

### 3.3 What the TTFB numbers mean (and do not mean)

- The 10–21 s cold TTFBs on staging are real measurements from this VM,
  but they are **not** a clean product measurement: the same URL returned
  0.40 s warm minutes later, and `/api/health` was 0.39 s throughout.
  The spread is consistent with Worker cold starts and/or slow egress
  from this VM (the VM sits behind a proxy — wrangler itself warns
  "Proxy environment variables detected"). Do not quote "staging TTFB is
  20 s" or "staging TTFB is 0.4 s" alone — quote the range and the warm
  figure, as above. A proper TTFB verdict needs a warm, repeated,
  throttled-4G measurement from a real device/network, which P0 did not
  have. That is the honest status: **warm PASS, cold FAIL, 4G UNMEASURED**.
- The two genuine budget risks the numbers expose: (1) staging's theme
  CSS is 121 KB uncompressed — theme CSS size needs a budget of its own
  in P1; (2) the 201 KB unresized post image dominates the post page —
  image derivatives (Images binding, still unbound) or enforced resizing
  is the fix, and it is P1/P2 work, not P0.

## 4. v2 facts the contracts build on (verified in code this session)

- Editor: `Editor.tsx` blocks are paragraph/heading/list/quote/image/
  code/separator; the placeholder `data-placeholder="Write… (type / for
  blocks)"` has no CSS rule and there is no "Content" heading (diagnosis
  2026-11-21 — the contract in `04-document-model.md` §6 fixes both).
- Featured image: UI state only (`Editor.tsx:190-192`, `api.ts:636`
  declares `featuredImageId?`); no API endpoint persists it. Specified in
  `04-document-model.md` §5, endpoint is P1 work.
- Theme import: kind dropdown defaults to `block` (`ThemeEditor.tsx:367`);
  block import hard-requires `theme.json` (`registry.rs:697-726`).
  The contract (`03-theme-contract.md` §2.3) makes kind derived, never
  chosen; the existing test `rejects_block_import_without_theme_json`
  must be updated when the dispatch changes.
- Sites: path-based `example.com/<slug>/` with subdomain only as a
  Workers-routes note (`Sites.tsx:165`); multisite crate resolves header →
  subdomain → path (`wordless-multisite/src/lib.rs`).
- Extensions: capability model (11 ids), load gate, dispatch namespace /
  service-binding executor, kill switch (`wordless-extensions/src/*`);
  the dispatch namespace is not free (Workers for Platforms $25/mo) and
  not locally testable; service bindings are the free-tier path.
- Cron: `[triggers] crons = ["*/5 * * * *"]` in the main `wrangler.toml`
  and the school worker's; the account is at 5/5 free triggers — no new
  trigger was added, and manifests must declare `scheduledJobs: []`.
- School/Market/Socio tables exist as v2 migrations `0013_p7`–`0015_p9`;
  the manifest contract grandfathers their names and requires
  `wl_<slug>_*` for new tables.

## 5. Anything P1 will need that P0 did not settle

1. **Wire the golden run into the deploy guard.** `scripts/deploy.mjs`
   runs tests + build + setup check; `npm run test:golden` is not yet in
   that chain. P1 should add it so a release cannot deploy with a failing
   golden snapshot. (One-line change, deliberately left out of P0.)
2. **Worker-side golden tests.** The harness is a Node oracle over
   fixtures. P1/P2 must add the Rust/HTTP half: render the same fixture
   documents through the real renderer, hit the real API, and compare
   against these same snapshots; and generate a real .docx (and PDF once
   the mechanism is chosen) from a fixture document.
3. **Featured-image endpoint** (`04 §5`): `PUT /api/posts/:id/featured-image`
   or extend post update to accept `featuredImageId`; golden test must
   publish a post with a featured image end-to-end.
4. **Theme-import dispatch** (`03 §2.3`): extract ZIP once, dispatch on
   `theme.json` presence; update `rejects_block_import_without_theme_json`.
5. **Editor placeholder CSS + "Content" heading** (`04 §6`): one CSS rule
   (tokenised) + one heading. Small, still undone.
6. **v2 → v3 content migration** (`04 §8.1`): how block-comment HTML
   becomes document JSON; fate of the v2 separator block.
7. **PDF export mechanism** (`04 §4`): content mapping is fixed; the
   mechanism is undecided. Until it lands, export offers .docx only and
   says so.
8. **Scheduled (`future`) posts** (`04 §8.6`): needs a sweep, but no new
   cron trigger may be added — mechanism (existing sweep callback vs.
   lazy publish on read) undecided.
9. **Nested pages, nested lists, custom HTML / divider / button blocks**
   (`04 §2.4, §8`): undecided; each needs a render + export mapping
   before it can be added.
10. **Per-capability partial grants** (`02 §5.1`): v3.0 is all-or-nothing
    at approval; partial grants are an open question.
11. **Theme CSS budget** (§3.3): staging's theme CSS is 121 KB
    uncompressed. P1 should set a CSS budget (suggested: theme CSS
    < 30 KB gzip) and enforce image derivatives so a post page cannot be
    dominated by one unresized original.
12. **TTFB on 4G** (§3.3): needs a warm, repeated, throttled measurement
    from a real device/network. P0 reports wired/local numbers only.
13. **Spelling/readability providers** (`04 §8.7`): Review tab word count
    is deterministic; spelling/readability engines undecided and must
    never fabricate a score.
14. **Package C** (`02 §8`): directory data model + checks are specified;
    the `wl_directory_entries` table, review queue, and any marketplace UI
    are not built and not scheduled in P1.
15. **Repo note:** `~/workspace/wordless/wordless-rust` has no `.git`
    directory in this VM (`git status` reports "not a git repository"),
    although the brief describes it as synced to `ola1de/Wordless-CMS-v2`.
    Nothing was pushed (per the brief), but P1 should confirm how this
    working copy is version-controlled before relying on it as the source
    of truth.
