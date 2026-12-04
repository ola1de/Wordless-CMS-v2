# WORDLESS v3 — Mail Completion Note (Package B, Kernel Mail Service)

**Date:** 2026-12-04. **Scope:** Mail only — kernel mail service, Settings >
Mail page, contract update. Nothing was pushed to GitHub, nothing was
deployed to Cloudflare (staging or production), no repo or v1/v2 work was
deleted, and no new cron trigger was added (the account is at 5/5 free
triggers; retries ride the existing 5-minute sweep + on-demand retry).

## 1. What was built

Mail is a **kernel service**, not per-plugin mail code. Plugins never talk
to SMTP or to a provider API: they declare `mail.send` + `mailTemplates`
in their manifest and call `send_mail(template, to, data)`. One provider,
configured once in Settings > Mail, serves core and every plugin, with
the same from-address rules, caps and unsubscribe handling.

### The SMTP position (read first — this is the honest part)

Cloudflare Workers run in V8 isolates with **no raw TCP sockets**, so
**direct SMTP from the Worker is not possible** — no library, no
`nodejs_compat` shim, no workaround changes that; a shim only moves the
failure from build time to connect time. (Corroborated by public
sources this session: Workers expose `fetch()` only; SMTP needs a TCP
handshake on port 25/465/587. Cloudflare Email Sending entered public
beta in April 2026 with a REST API, a Workers `send_email` binding,
and an SMTP endpoint for external clients — not for use *from inside*
a Worker.)

So the SMTP path in this service is a **relay path**: the owner enters
host / port (25/465/587) / TLS (implicit / STARTTLS) / username /
password **plus an HTTP-to-SMTP relay URL**. The Worker POSTs the
message as JSON to the relay over HTTPS; the relay speaks SMTP to the
configured host. With no relay URL, the SMTP provider reports `Failed`
with the exact reason ("Workers cannot open SMTP connections directly")
and queues the mail — it never pretends to send. The recommended
production path is a named HTTP API provider (Resend, SendGrid,
Mailgun, Brevo, Postmark — each with its own endpoint + payload shape),
or Cloudflare Email Sending (REST API; public beta; needs the Workers
Paid plan for arbitrary recipients and a domain on Cloudflare DNS).
Test Connection in the dashboard reports the exact failure either way.

### Providers (all selectable in Settings > Mail, wizard, no code)

| Provider | How it sends | Secret |
|---|---|---|
| Mock (Test Mode) | Log only, never delivered. Explicit, never a silent fallback. | none |
| Resend / SendGrid / Mailgun / Brevo / Postmark | `fetch()` POST to the provider's HTTPS endpoint, provider-shaped payload | `MAIL_API_KEY` |
| Generic HTTP (legacy `EMAIL_API_URL`) | `fetch()` POST, Resend/SendGrid-shaped body | `MAIL_API_KEY` (legacy `EMAIL_API_KEY` also works) |
| Cloudflare Email Sending | `fetch()` POST to `…/accounts/{id}/email/sending/send` | `MAIL_CF_API_TOKEN` (+ account id, non-secret config) |
| SMTP | `fetch()` POST to the owner's HTTP-to-SMTP relay URL | `MAIL_SMTP_PASSWORD` |

### Queue + log + caps + retry (no new cron trigger)

- `wl_mail_queue` (migration `0020_mail.sql`): one row per mail, per
  site — `queued` / `sent` / `failed` / `logged`, attempts, next retry
  time, exact last error. `wl_mail_log` gains `site_id`,
  `plugin_slug`, `template_id`, `error` (additive columns).
- A failed send **never fails the action that triggered it**: the mail
  is queued with its exact error and shown in Mail. Retry with
  backoff 5, 15, 60, 240, 1440 minutes; after 5 attempts the mail is
  `failed` and stays visible. Retries ride (a) the existing 5-minute
  scheduled-post sweep in the main Worker (same trigger — `scheduled`
  in `crates/wordless-worker/src/lib.rs` now also drains due mail),
  and (b) on-demand `POST /api/mail/retry-due` / per-row Retry.
- Caps: daily cap per site (default 500) + per-plugin daily cap
  (default 100). A cap hit queues the mail with the exact reason —
  never dropped, never a broken checkout.
- Status is always live: `connected` (a send actually succeeded with
  this provider), `ready` (configured + secret present, no successful
  send yet), `test_mode`, `failed` + exact reason, `not_configured`.
  Never a silent "pending".

### Templates (17, shared, per plugin)

Core (3): `core.password-reset`, `core.new-user`,
`core.comment-notification`. Edu (5): `edu.admission-letter`,
`edu.exam-invite`, `edu.result-released`, `edu.fee-receipt`,
`edu.attendance-notice`. Market (4): `market.order-confirmation`,
`market.payment-received`, `market.shipping`, `market.refund`.
Socio (5): `socio.welcome`, `socio.friend-request`,
`socio.new-message`, `socio.comment-reply`, `socio.group-invite`.
Variables use `{{name}}`; `site_name` / `site_url` are always
available and never listed; a missing variable fails loudly (queued
with the error, never sent half-rendered); values are HTML-escaped in
the HTML body; every template has a plain-text fallback. The canonical
list is `tests/golden/fixtures/mail-templates.json`; the Rust test
`template_ids_match_golden_fixture` and the golden harness both fail
the build if the two disagree.

### Wired call sites (existing code now goes through the kernel)

- Order confirmation (payment webhook → paid): was a hand-built
  `send_mail` call; now `market.order-confirmation` via
  `send_templated` (`routes_p3.rs`).
- Comment notification (`POST /api/posts/:slug/comments`): was a
  NOTE saying no mail was sent; now `core.comment-notification` to
  `admin_email`, best-effort (`routes.rs`).
- Admin password reset (`POST /api/users/:id/reset-password`): was
  `emailed: false` always; now `core.password-reset` to the user,
  best-effort, and `emailed` reflects the real outcome (`routes.rs`).
- Edu / Market / Socio plugins do not exist as v3 plugins yet
  (P3/P4): the templates + manifest declarations are shipped so P3/P4
  just call `send_mail` (§11.3 of the contract).

### SPF / DKIM / DMARC

Settings > Mail shows the exact records for the from-domain and
provider (SPF include per provider, DMARC `p=none` + rua, DKIM
host/value or where to find it in the provider dashboard) and a clear
"NOT verified" note until the owner presses "I added these records".
**Honest limit:** the Worker does not verify DNS live in v3.0 (no DNS
API in the runtime); the flag is the owner's confirmation, never an
invented live check. Live verification via DNS-over-HTTPS is an open
item, not a claim.

## 2. Files created / changed (exact paths)

All paths under `~/workspace/wordless/wordless-rust/`.

### Created

| File | What it is |
|---|---|
| `crates/wordless-mail/Cargo.toml` | New crate (kernel mail service) |
| `crates/wordless-mail/src/lib.rs` | Crate docs + re-exports |
| `crates/wordless-mail/src/settings.rs` | One provider config (`wl_mail` option), secret rejection, validation |
| `crates/wordless-mail/src/providers.rs` | Provider kinds, endpoints, payload shapes, error classification |
| `crates/wordless-mail/src/templates.rs` | The 17 shared templates + rendering |
| `crates/wordless-mail/src/service.rs` | `send_templated` / `send_raw` / `send_test` / `process_due` / `retry_queued` / `mail_status`, caps, backoff |
| `crates/wordless-mail/src/log.rs` | Searchable log + queue reads |
| `crates/wordless-mail/src/dns.rs` | SPF/DKIM/DMARC guidance |
| `crates/wordless-mail/src/secrets.rs` | `MailSecrets` (presence only) |
| `crates/wordless-mail/src/test_support.rs` | In-memory SQLite + fake HTTP client for tests |
| `crates/wordless-kernel/src/http.rs` | `HttpClient` / `HttpResponse` / `HttpError` trait (moved here so mail + integrations share one definition) |
| `migrations/0020_mail.sql` | `wl_mail_queue` + `wl_mail_log` columns (additive only) |
| `tests/golden/fixtures/mail-templates.json` | Canonical 17-template list (test oracle) |
| `admin/src/pages/Mail.tsx` | Settings > Mail page (wizard, test, status, DNS, queue, log, templates) |
| `scripts/acceptance-mail.sh` | Mail acceptance script (local wrangler dev + echo provider) |
| `docs/v3/MAIL-COMPLETION.md` | This note |

### Changed

| File | Change |
|---|---|
| `docs/v3/02-plugin-manifest.md` | `mail.send` capability (§5.1, §5.4), `mailTemplates` field (§2.2), `manifest_bad_mail_template` error (§9), new §11 (template schema, the 17 templates, first-party declarations, SMTP position, secrets open decision) |
| `crates/wordless-kernel/src/lib.rs` | `pub mod http` + re-export of the HTTP types |
| `crates/wordless-integrations/src/platform.rs` | `HttpClient`/`HttpResponse`/`HttpError` now re-exported from the kernel (same public API; `WorkerHttpClient` unchanged) |
| `crates/wordless-integrations/src/env.rs` | `EnvSecrets` gains `mail_api_key`, `mail_smtp_password`, `mail_cf_api_token` |
| `crates/wordless-worker/src/lib.rs` | Reads the three mail secrets; `scheduled` sweep also drains due mail retries (same trigger) |
| `crates/wordless-worker/src/routes_p3.rs` | `/api/mail/*` routes (status, settings, dns, test, log, queue, retry-due, queue retry, templates, send); order confirmation via the `market.order-confirmation` template |
| `crates/wordless-worker/src/routes.rs` | Comment notification + password-reset mail via the kernel service (best-effort) |
| `crates/wordless-worker/Cargo.toml` | `wordless-mail` dependency |
| `crates/wordless-social-worker/src/lib.rs` | Reads the three mail secrets (same fallback as the main Worker) |
| `Cargo.toml` | `crates/wordless-mail` workspace member |
| `tests/golden/validate.mjs` | `mail.send` capability, `mailTemplates` validation, `validateMailTemplates` |
| `tests/golden/run.mjs` | Mail-template fixture check (17 ids + variables) + school/shop manifest declarations |
| `tests/golden/fixtures/school.json` | Edu manifest: `mail.send` + its 5 templates |
| `tests/golden/fixtures/shop.json` | Market manifest: `mail.send` + its 4 templates |
| `admin/src/lib/types.ts` | Mail types (`MailSettings`, `MailStatus`, `MailDnsGuidance`, `MailTemplateInfo`, `MailQueueEntry/List`, `MailSendOutcome`, `MailRetryOutcome`); `MailLogEntry` gains optional kernel fields |
| `admin/src/lib/api.ts` | Mail API client (`getMailStatus`, `getMailSettings`, `updateMailSettings`, `getMailDns`, `listMailTemplates`, `listKernelMailLog`, `listMailQueue`, `sendMailTest`, `retryMailDue`, `retryMailQueued`) |
| `admin/src/App.tsx` | **P2-owned file — minimal edit (3 lines):** import `MailPage`, nav entry `#/mail` under Settings, route case `mail`. Flagged here so P2 can confirm/own it. |

### Deliberately NOT changed

- No P2-owned files except the 3-line `App.tsx` addition above (and
  migration number: P2 already owned `0019_p2.sql`, so mail used
  `0020_mail.sql` to avoid a collision). No `Plugins.tsx`,
  `Sites.tsx`, no wrangler trigger, no cron.
- The legacy integrations email path (`/api/integrations/email/log`,
  generic HTTP provider, `EMAIL_API_KEY`) still works unchanged;
  the kernel mail service's `generic` provider is its successor and
  falls back to the same key.
- No GitHub push, no Cloudflare deploy, no repo or v1/v2 work deleted.

## 3. Test commands run, with real counts

| Command | Result |
|---|---|
| `cargo test -p wordless-mail --lib` | **24 passed, 0 failed** |
| `cargo test -p wordless-kernel -p wordless-integrations --lib` | **42 + 17 passed, 0 failed** (kernel http move + integrations refactor) |
| `cargo test -p wordless-extensions --lib` | **53 passed, 0 failed** (P2's crate, green after P2 finished it) |
| `cargo test -p wordless-worker --lib` | **12 passed, 0 failed when last run (11:35 UTC)** — currently unbuildable, see §3.1 |
| `cargo test --workspace --lib` | **Blocked by P2's live edits — see §3.1** |
| `npm run test:golden` | **86 passed, 0 failed** (was 81; +5 mail checks) |
| `npm test` in `admin/` (vitest) | **15 passed, 0 failed** (pre-existing `builderHistory.test.ts` collection quirk, as in P1 — not a regression) |
| `tsc -p tsconfig.json --noEmit` in `admin/` | Clean, exit 0 |
| `bash scripts/build-admin.sh` | Builds; built JS verified to contain the Mail page (`Send test email`, `SPF / DKIM / DMARC`, the SMTP honesty note, `#/mail` route — 1 match each) |
| `bash scripts/acceptance-mail.sh` | **BLOCKED — see §4** (P2's in-flight worker edits break the wasm build; script + migration verified as far as the build allows) |

### 3.1 Workspace suite — P2 is editing the worker live; Mail is green in isolation

`cargo test --workspace --lib` does not pass end-to-end right now,
**because the parallel P2 agent is mid-edit of the shared worker**:
`crates/wordless-worker/src/lib.rs` / `context.rs` / `routes.rs` /
`routes_p6.rs` / `routes_p2.rs` were being rewritten through
11:44–11:45 UTC on 2026-12-04 (multisite `resolve_site` gained a
`platform_domain` argument + `redirect_to`, `Ctx` gained
`platform_domain`, a new `routes_p2.rs` was being written). The
failures move as P2 edits: at 11:36 the 8 failures were in
`wordless-extensions` (first-party manifests mid-generation); by
11:45 those are green (**53 passed, 0 failed**) and the breakage is
in `wordless-worker` test initializers missing the new `Ctx` field
and the wasm build's 5-arg `resolve_site` call site. None of the
failing code is Mail's: I never touched `wordless-multisite`,
`wordless-extensions`, or the worker's site-resolution path, and
`cargo check -p wordless-mail --target wasm32-unknown-unknown`
passes clean while `cargo check -p wordless-worker --target
wasm32-unknown-unknown` fails with exactly the 2 multisite errors.
The suite must be re-run after P2 lands; Mail's own crates are
green in isolation and in the worker build whenever the worker
itself compiles.

## 4. Acceptance-test evidence

`scripts/acceptance-mail.sh` runs the worker under local wrangler
dev (port 8797) against a local D1, with a tiny local echo server
(port 8899) standing in for a provider API, and the fake key
`MAIL_API_KEY=acceptance-test-key` passed as a wrangler `--var`
(local only, never a real key).

### 4.1 Status: BLOCKED by P2's in-flight worker edits (not by Mail)

The script ran on 2026-12-04 ~11:39 UTC and got as far as the
wrangler build, which failed — not on Mail code but on P2's
half-landed multisite change: `wordless-multisite::resolve_site`
had gained a 6th argument (`platform_domain`) and `SiteResolution`
a `redirect_to` field, while the worker call site still passed 5
arguments. The run was interrupted by a runtime restart before the
health-check loop timed out; no acceptance checks executed. Verified
afterwards, separately:

- `cargo check -p wordless-mail --target wasm32-unknown-unknown`:
  **clean** (Mail compiles for the Worker target).
- `cargo check -p wordless-worker --target
  wasm32-unknown-unknown`: fails with **exactly the 2 multisite
  errors** — no Mail error anywhere in the worker build.
- Migration `0020_mail.sql` **applies cleanly**: `wrangler d1
  migrations apply DB --local` reports "No migrations to apply!"
  (already applied by the acceptance run's first step) and
  `wl_mail_queue` exists in local D1 with the exact schema.
- The acceptance script itself is written and ready; **re-run it
  (`bash scripts/acceptance-mail.sh`) once P2's worker compiles
  again** — it needs no changes. The Rust-level proof (below)
  already covers every acceptance behaviour except the live HTTP
  round-trip.

### 4.2 What the Rust tests prove (green now, no build needed)

`cargo test -p wordless-mail --lib` (24 passed) proves: mock mode
logs and never claims delivery; Resend sends Edu + Market + Socio
through the one provider; switching provider (Resend → SendGrid →
mock) switches all three with no code change; a 401 bad key fails
with the exact "wrong or revoked" reason and queues the mail for
retry, and the retry then delivers it; SMTP without a relay fails
with the exact honest reason and makes no HTTP call; a missing
secret fails naming the exact `wrangler secret put` command; the
daily cap queues instead of dropping; retry backoff holds mail
until its retry time and stops after 5 attempts; template rendering
escapes HTML and fails loudly on a missing variable; secret fields
are rejected, never stored. The golden harness (86/0) proves the
17-template contract + manifest declarations.

What was NOT proven, stated plainly: **no real email was sent**
through Resend/SendGrid/Mailgun/Brevo/Postmark — there is no real
provider key in this VM, and the echo server proves the HTTP send
path (same `fetch`, same payload shape), not a provider account. A
live send still needs a real provider key on staging. No live
browser exists in this VM, so Settings > Mail was not clicked
through in a real browser; the page is proved at the API level +
built-JS string checks.

## 5. Decisions needed from the user

1. **SMTP mechanism (the big one).** The Worker cannot speak SMTP
   directly — that is a platform fact, not a choice. The options
   are: (a) use a named HTTP API provider (recommended — Resend is
   the simplest; free 100/day); (b) use Cloudflare Email Sending
   (beta, Paid plan, domain on Cloudflare DNS); (c) run a tiny
   HTTP-to-SMTP relay (owner-hosted or a relay service) and paste
   its URL into the SMTP form so existing SMTP credentials keep
   working. Which one should be the documented default for
   Wordless sites?
2. **Secrets provisioning.** In v3.0 the dashboard cannot write a
   Worker secret: the owner/operator runs `wrangler secret put
   MAIL_API_KEY` (etc.) or sets it in the Cloudflare dashboard, and
   the Mail page shows the exact command + set/not-set state. Should
   that stay the mechanism, or should the dashboard provision
   secrets itself (Cloudflare API token flow, or encrypted KV —
   which needs an encryption key secret anyway, so it moves the
   problem rather than solving it)? No dashboard secret flow will
   be built until this is decided.
3. **Live DNS verification.** v3.0 shows SPF/DKIM/DMARC guidance
   with an owner confirmation ("I added these records"), not a live
   check. A live check (DNS-over-HTTPS lookup from the Worker) is
   possible later — worth it, or is the owner confirmation enough?
4. **Caps.** Defaults are 500 sent/day/site and 100/day/plugin.
   Keep them, or set different defaults (e.g. lower for a small
   school, higher for a shop)?

## 6. Open items for P3/P4

1. **Live send on staging** — a real provider key on staging +
   one real test email per provider (Resend first), then the
   acceptance script's mock/echo proof becomes a live proof.
2. **P3/P4 manifest declarations** — Edu, Market, Socio manifests
   must declare `mail.send` + their `mailTemplates` (§11.3) when
   they land as v3 plugins; the golden fixtures already declare
   Edu/Market's.
3. **Retry visibility** — `process_due` runs in the 5-minute sweep;
   a mail that keeps failing is visible in Mail, but there is no
   proactive nudge (e.g. dashboard badge count) yet.
4. **Live DNS verification** — see decision 3 above.
5. **Per-plugin sending caps UI** — caps are enforced and editable
   in settings; there is no per-plugin cap editor per plugin page
   yet.
6. **Unsubscribe handling** — templates carry no unsubscribe footer
   yet beyond the `unsubscribeBaseUrl` setting; Socio/Edu bulk mail
   should include it before any bulk send.
7. **Re-run `cargo test --workspace --lib` and
   `bash scripts/acceptance-mail.sh`** after P2 lands (see §3.1, §4)
   and confirm the worker builds and the acceptance script passes.
8. **Worker size** — the main Worker WASM was 2,935,726 B (93.3% of
   the 3 MiB free-tier limit) before Mail; the mail crate + routes
   add weight. Measure with `node scripts/size-report.mjs` on the
   next build and confirm it stays under 3,145,728 B (P2's kernel
   split is the structural fix if it does not).
