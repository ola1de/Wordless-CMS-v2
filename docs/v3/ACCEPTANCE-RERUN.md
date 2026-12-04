# WORDLESS v3 — Acceptance Re-run (Mail + Dashboard, after P2)

**Date:** 2026-12-04 (runs ~13:00–13:40 UTC). **Role:** acceptance
re-run verifier. Local work only: no GitHub push, no Cloudflare deploy,
no product-code edits, no new cron trigger. Only the two acceptance
scripts themselves were fixed (see §4); no other file was edited.

## 1. Commands run

All from `~/workspace/wordless/wordless-rust` (cargo via
`$HOME/.cargo/bin`, which is not on the default PATH in this VM):

- `cargo check -p wordless-worker --lib` — clean (2 pre-existing
  warnings only: unused import in `routes.rs`, unused `Result` on the
  scheduled handler).
- `WORDLESS_NO_WASM_OPT=1 bash scripts/acceptance-dashboard.sh`
  (run twice — see §2).
- `WORDLESS_NO_WASM_OPT=1 bash scripts/acceptance-mail.sh`
  (run four times — see §3).
- Final fast suites: `cargo test --workspace --lib`,
  `npm run test:golden`, `npm test` in `admin/` (see §5).

`WORDLESS_NO_WASM_OPT=1` is the documented local-run flag (P2 note
§10: the stale 3 MiB size gate in `scripts/build-worker.sh`); it only
skips the ~90 s wasm-opt pass in the local build. It changes no check:
neither script asserts worker WASM size. It was needed because 5–7
concurrent `wasm-opt` processes from other builders sharing this VM
(1.5 shared CPUs) starved the first dashboard `wrangler dev` build
past the script's 300 s health wait.

## 2. Dashboard acceptance — 43 passed, 2 failed (exit 1)

Final run (re-run with `WORDLESS_NO_WASM_OPT=1`): **43 passed,
2 failed**. First run aborted before any live check: `wrangler dev`
never came up inside the 300 s health wait (wasm-opt contention, see
§1) and the first `curl` died under `set -e`. The worker-independent
half passed on both runs.

### What passed (real)

- Vitest: **61 passed, 0 failed** (6 files; was 40 at dashboard
  completion — other builders added tests since).
- Admin build + weight: first load **88,320 B gzip** (index.html 524 B
  + entry JS 75,674 B + CSS 12,122 B) — under the 500,000 B budget.
- Built JS ships all 9 dashboard strings + the global-search
  placeholder.
- Worker compile gate: ok.
- Live half: login 200; fresh site 0 posts / 0 drafts / 0 pending
  comments / 0 AI approvals / 0 queued mail; plugins list shows Market
  + Edu; courses refuse while Edu is inactive (503); per-user theme
  round-trip (admin midnight persists, editor forest persists, admin
  still midnight, restored to teal); editor reads posts but not orders
  (403); posts search 200; users list 200; products refuse (400);
  `GET /admin/` 200.

### The 2 failures — both are shared-state / script-premise issues, not dashboard bugs

1. **`fresh site has 0 activity entries`** — `GET /api/activity`
   returned 200 but total ≠ 0. Direct D1 check afterwards:
   `wl_activity_items` holds exactly **1 row**, a `post` entry from
   **2026-11-20** — stale fixture data in the shared local D1, not
   anything this run or the dashboard created. The script's
   "fresh site" premise does not hold for the shared local D1.
2. **`orders refuse while Market is inactive: expected a refusal, got
   200`** — on site 1 Market is **active**: migration 0019 seeds all
   seven first-party rows `active` for site 1 (verified by direct D1
   query: analytics, edu, market, membership, seo, socio, writer all
   active). So `/api/commerce/orders` correctly returns 200. The
   script's premise "fresh site ⇒ Market inactive" is false for site 1.
   Consequences: the courses/products "refusals" that passed are also
   not gate proofs — `/api/school/courses` returned 503 (gate open,
   proxy reached, no sub-worker locally) and products 400, i.e. they
   passed `check_not_200` for the wrong reason. **The live plugin-gate
   checks need a site with inactive plugins (or a deactivate → check →
   re-activate flow like P2's) to actually prove gating on this D1.**
   The editor-orders 403 is a genuine role refusal and did pass.

### Still open (unchanged from DASHBOARD-COMPLETION.md §6)

Teacher / shop-manager roles do not exist server-side; dashboard
layout is localStorage-only; no unified `/api/search` endpoint; no
drag-and-drop reorder; no real-browser pass.

## 3. Mail acceptance — 74 passed, 0 failed (exit 0)

Final run (4th): **74 passed, 0 failed**. Earlier runs surfaced three
script bugs (all fixed in the script, §4); no product failure was
found in any run.

### What passed (final run, all live over HTTP)

- Reset settings to a known state; initial status `test_mode` with the
  honest "never delivered" reason; 17 templates listed (5 spot-checked);
  DNS guidance waits for a from-address.
- Mock mode: published post + comment → `core.comment-notification`
  logged, never sent; admin password reset → `emailed:false`,
  `core.password-reset` logged.
- SMTP from the dashboard only: stored, status `failed` with the exact
  reason "cannot open SMTP connections directly"; secret field rejected
  400 naming `wrangler secret put`.
- Generic provider (local echo server on :8899 standing in for the
  provider API, fake key `acceptance-test-key`): test email delivered;
  Edu admission (`FLC/2026/0142`), Market order (`ORD-1`) and Socio
  notification all delivered through it; status `connected`.
- Provider switch in settings only: mock → Edu logged, not delivered,
  nothing reached the echo server; back to generic.
- Bad credentials (401 endpoint): not delivered, exact "wrong or
  revoked" reason, mail queued (id 12); queue lists it; fixing the
  endpoint + per-row retry delivers it; echo server received the
  retried admission (`FLC/2026/0144`).
- Daily cap 1 → mail queued with "Daily mail cap reached", not
  dropped; cap restored to 500.
- No provider (mock): mail logged only, status `test_mode`;
  `POST /api/mail/retry-due` 200 with counts; DNS guidance from the
  from-domain with SPF + "NOT verified"; owner confirmation
  (`dnsVerified:true`) 200; `GET /admin/` 200; built Mail chunk ships
  "Send test email", "SPF / DKIM / DMARC", "cannot speak SMTP
  directly".

### Run history (why four runs)

1. Aborted mid-run: after the admin self-password-reset, every later
   call 401'd — the reset issues a new temporary password and
   invalidates the old session, and the script kept using the old
   cookie. (Verified in D1 afterwards that the reset mail *was*
   logged as `core.password-reset`; only the reads 401'd.)
2. **69 passed, 4 failed**: the queue-needle bug + the built-JS
   chunk-selection bug (§4).
3. **71 passed, 2 failed**: the two DNS checks failed on stale
   persisted settings from run 2 (§4).
4. **74 passed, 0 failed**, exit 0.

### What was NOT proven (unchanged, stated plainly)

No real email was sent through Resend/SendGrid/Mailgun/Brevo/Postmark
— no real provider key exists in this VM. The echo server proves the
HTTP send path (same `fetch`, same payload shape), not a provider
account. No live browser exists in this VM, so Settings > Mail was
not clicked through in a real browser. A live send still needs a real
provider key on staging.

## 4. Script fixes made (acceptance scripts only — no product code)

All in `scripts/acceptance-mail.sh`:

1. **Re-login after the self password reset.** The reset invalidates
   the session, so the script now logs back in with the
   `temporaryPassword` from the reset response and refreshes
   `COOKIE`/`AUTH` before the log check. Without this every check
   after Phase A 401s.
2. **Queue check needle.** The script grepped the queue list for the
   admission number `FLC/2026/0144`, which lives only in the mail
   body; the queue API returns subject/template, not the body. Changed
   to the template id `edu.admission-letter` (the queued entry's
   subject is "Admission offer — Ada Okafor, Fixture Site").
3. **Built-JS chunk selection.** The script took the alphabetically
   first `assets/*.js` (`head -1`), which is now the lazy
   `Activity-*.js` chunk; the Mail page strings live in the lazy
   `Mail-*.js` chunk (verified by grep). Now selects `Mail-*.js`.
4. **Reset mail settings at the start.** Settings persist in the
   shared local D1, so a re-run started with the previous run's
   from-address and `dnsVerified:true`, failing the "no from-address"
   and "NOT verified" checks. The script now PUTs
   `provider:mock, fromEmail:"", dnsVerified:false, dailyCap:500`
   (plus clearing `fromName`/`apiUrl`) right after login.

No fix was needed in `scripts/acceptance-dashboard.sh`; its 2
failures are the shared-D1 premise issues in §2, which need a
script-design change (inactive-plugin site or toggle flow), not a
one-line fix.

Housekeeping: the mail runs leave the local-D1 admin password as the
reset's temporary password; it was restored to the seeded
`smoke-admin-2026` after the final run (every acceptance script
re-seeds it at start anyway).

## 5. Final fast suites (after both acceptance runs)

| Command | Result |
|---|---|
| `cargo test --workspace --lib` | **841 passed, 0 failed** (42 suites; was 824 at P2 completion — other builders added tests) |
| `npm run test:golden` | **114 passed, 0 failed** (4 golden sites; was 108) |
| `npm test` in `admin/` (vitest) | **61 passed, 0 failed** (6 files) |

## 6. What is still blocked / open

- **Dashboard live plugin-gate proof** (§2): the script's gate checks
  do not prove gating on site 1 because Market/Edu are seeded active
  there. Needs a script change (fresh/inactive site or a
  deactivate → check → re-activate flow). Not a product bug as far as
  this run shows — P2 already proved the gate live with the toggle
  flow (58/0).
- **Dashboard "fresh site" activity zero**: stale 20 Nov activity row
  in the shared local D1; the script needs either a clean D1 or a
  tolerant check. Not a product bug.
- **Mail live send on staging** (real provider key) and the
  real-browser pass for Settings > Mail: still open, unchanged from
  MAIL-COMPLETION.md §5–6.
- **Concurrent-builder contention**: other builders were running
  acceptance scripts on the same checkout throughout (ports 8814,
  8821, 8831, 8799); their `wasm-opt` processes starved the first
  dashboard `wrangler dev` start past its 300 s health wait. The
  `WORDLESS_NO_WASM_OPT=1` flag (documented, P2 §10) is the workaround
  for local runs until the size gate is updated.
