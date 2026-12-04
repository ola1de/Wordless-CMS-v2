# v3 Roadmap P5+ — Platform Follow-Ons (DESIGN ONLY)

Status: design. Nothing in this document is built. Each phase below
is named, scoped, and testable so a future builder can pick it up
without re-deciding the contract. Kernel 3 built the groundwork each
phase stands on; that groundwork is named at the top of each phase.

Budget and platform rules from P0 still apply to every phase: public
pages < 300 KB, JS < 50 KB, dashboard < 500 KB; no new cron trigger
(account is at 5/5 free triggers — a phase that needs one must say so
and wait for a trigger, not invent one); no paid Cloudflare feature
without the owner choosing it.

## What Kernel 3 already shipped (the groundwork)

- `crates/wordless-mail/src/channel.rs` — the one notification
  interface: `NotificationChannel` trait, `NotificationEnvelope`,
  `ChannelCtx`, `channel_statuses()`, `render_text_body()`. Mail is
  live behind it (`MailChannel` → existing `send_templated`, with
  caps, queue, retry, log). `SmsChannel` and `WhatsAppChannel`
  exist as designed-but-unbuilt structs: their `status()` says
  `not_built` and their `send()` returns `channel_not_available`
  (503). `GET /api/mail/channels` lists all three states.
- `docs/v3/02-plugin-manifest.md` §8 — the `wl_directory_entries`
  data model (not yet created as a table) and the seven contract
  checks a submission must pass.

## P5 — SMS notifications via Termii (build the provider)

Builds the `SmsChannel` that Kernel 3 designed. Edu fee/admission
notices and Market order updates go out as SMS through the same
`NotificationChannel` interface Mail uses — no plugin ever calls
Termii directly.

### Contract

- Provider: Termii Messaging API, `POST
  https://api.ng.termii.com/api/sms/send` (verified against
  Termii's developer docs, Dec 2026:
  `https://developer.termii.com/messaging-api`).
- Request body: `{ api_key, to, from, sms, type: "plain",
  channel }`. `to` is international format **without** `+`
  (`2348031234567`, not `+234…` or `0803…` — normalise in the
  channel, never trust caller formatting). `from` is the approved
  sender ID, 3–11 characters.
- `channel: "dnd"` for transactional notices (fee receipts,
  admission letters, order updates — bypasses DND restrictions);
  `channel: "generic"` for promotional messages only (never
  delivers to DND numbers; MTN numbers are not delivered 8pm–8am
  WAT on the generic route). The channel chooses the route from
  the template's purpose, not from a caller flag.
- Body: `render_text_body()` of the shared mail template (the same
  template id the Mail channel uses), truncated with a visible
  marker when it exceeds the segment limit. SMS is charged per
  160-character segment — the dashboard shows the segment count
  before sending, and a send over 3 segments needs an explicit
  confirm.
- Config: `SMS_TERMII_API_KEY` secret (never in code or the
  client), `sms_sender_id` setting, `sms_enabled` toggle in
  Settings > Toggles (default off). No key → `status()` says
  `not_configured`; the UI offers Mail, never a silent SMS.
- Delivery: queued through the mail queue's retry/caps machinery
  where it fits, or a parallel `wl_sms_log` table if the mail queue
  cannot carry a non-mail channel — decide at build time, and
  record the decision in the phase's completion note. Never fire
  synchronously inside a payment webhook or another time-sensitive
  handler; enqueue and let the worker send.
- Cost guard: a per-site daily cap setting (default 100/day);
  hitting it queues the rest for the next day and says so in the
  log. Termii is pay-as-you-go — an uncapped SMS channel is a
  billing hole.

### Scope (in)

- `SmsChannel::send` + `status`, Termii error classification
  (bad key, bad number, insufficient balance, DND), sender-ID
  setting, dashboard channel status, per-template SMS opt-in
  (which of the 17 shared templates may go by SMS — default:
  `edu.fee-receipt`, `edu.admission-letter`, `market.order-confirmation`
  only; the rest stay Mail-only until the owner opts them in).

### Scope (out — later phases)

- Bulk/promotional campaigns, phonebook management, two-way SMS
  (inbound replies), delivery-report webhooks (Termii callbacks
  need a public endpoint + HMAC check — design it, do not build
  it here).

### Acceptance tests

1. With a mock Termii endpoint, an Edu fee receipt sends one SMS
   to `234…` on the `dnd` route with the rendered template text;
   the receipt records provider message id + segments.
2. With no `SMS_TERMII_API_KEY`, `status()` is `not_configured`
   and `send()` refuses with the missing piece named; nothing is
   sent.
3. A phone number supplied as `0803…` or `+234…` is normalised
   to `234…` before the call; an unparseable number is a 400
   naming the number.
4. A message over 160 characters shows its segment count in the
   dashboard before sending; a 4-segment send needs a confirm.
5. Daily cap reached → the send queues for the next day and the
   log says so; the provider is not called.
6. Termii returns insufficient balance → the error is classified,
   logged, and surfaced as "top up Termii", not a generic 500.

## P6 — WhatsApp notifications (same interface, later)

Builds the `WhatsAppChannel` that Kernel 3 designed, behind the
same `NotificationChannel` trait. Same envelopes, same templates,
same dashboard list.

### Contract — decision to make at build time

Two provider routes exist; the channel interface does not care
which is chosen, but the build must pick one and record why:

- **Option A — Termii WhatsApp** (`POST
  https://api.ng.termii.com/api/sms/send` with `channel:
  "whatsapp"`): one provider, one key, one bill. Sender is the
  Termii device/alphanumeric id.
- **Option B — WhatsApp Business Cloud API** (`POST
  https://graph.facebook.com/v21.0/<phone-number-id>/messages`):
  own Meta app, own templates, `WHATSAPP_TOKEN` +
  `WHATSAPP_PHONE_NUMBER_ID` secrets. More setup, more control,
  no Termii dependency.

Either way, WhatsApp forbids free-form marketing text outside the
24-hour conversation window: every mail template used here needs
an approved WhatsApp template of the same name, and the channel
refuses a template with no approved WhatsApp twin instead of
sending a free-form message that Meta will reject.

### Scope (in)

- `WhatsAppChannel::send` + `status`, template-twin check,
  dashboard channel status, per-template WhatsApp opt-in
  (default: none — the owner opts templates in one at a time).

### Scope (out)

- Inbound WhatsApp (replies, webhooks), WhatsApp Business
  profile management, media messages, interactive buttons.

### Acceptance tests

1. A template with an approved WhatsApp twin sends; the receipt
   records the WhatsApp message id.
2. A template with no approved twin is refused with the template
   id named; nothing is sent.
3. With no provider configured, `status()` is `not_configured`
   and `send()` refuses honestly.
4. A send outside the 24-hour window uses the template message,
   never free-form text.

## P7 — Public plugin/theme directory (Package C groundwork)

Turns the P0 data model (`02-plugin-manifest.md` §8) into a real,
public directory. This is Package C work, after Package B has real
sites running on it.

### Contract

- Table `wl_directory_entries` (migration, additive only) exactly
  as modelled in 02 §8: `kind` (`plugin`|`theme`), `slug` UNIQUE,
  `name`/`author`/`description` copied from the manifest at
  submission, `version` (semver, one current version per entry),
  `contract_version` (`"3.0.0"`), `manifest_json` verbatim,
  `package_r2_key` (`directory/<kind>/<slug>/<version>.zip`),
  `status` (`pending`|`approved`|`rejected`|`withdrawn` — only
  `approved` is installable from the dashboard), `review_notes`
  (a rejection must name the failing check), `submitted_by`,
  `submitted_at`/`reviewed_at`.
- Submission: upload a ZIP; the server extracts `wordless.json`
  (plugins) or `theme.json`/`style.css` (themes) and runs the
  seven contract checks from 02 §8.2 — manifest validation, load
  gate, capability review (every capability justified in plain
  language; `posts.write.draft` and `network.declared` get a
  second look), theme checks (03 §2–§6), golden-site test
  (activates on a golden blog site, renders inside the 300 KB
  budget, deactivates leaving zero code and zero queries),
  no-secrets/no-phone-home check, licence declared.
- Review queue: a dashboard screen for reviewers (approve /
  reject with named reasons). No public listing of pending or
  rejected entries — only `approved` appears.
- Install from the dashboard: one-click install of an approved
  entry (download the R2 ZIP, run the same activation checks as
  a local install, activate inactive by default — the owner
  activates it, per P0).

### Scope (in)

- The table + submission + contract checks + review queue +
  public read-only listing + dashboard install.

### Scope (out — explicitly not in P7)

- Payments for paid plugins, paid-plugin licensing, ratings /
  reviews, auto-updates, update notifications. Those are
  Package C follow-ons, not P7.

### Acceptance tests

1. A valid plugin ZIP submits, passes all seven checks, and
   appears as `pending`; it is not installable while pending.
2. A ZIP with a bad manifest is rejected with the field and rule
   named; a ZIP with an undeclared network host fails the load
   gate with the host named.
3. A plugin that leaves code or queries behind after
   deactivation fails the golden-site test.
4. An approved entry installs from the dashboard and activates
   inactive; a rejected entry never appears in the public list.
5. A theme submission missing a required template
   (`search.html`, 03 §2) fails the theme checks with the
   template named.

## P8 — Directory trust follow-ons (after P7, only if the directory ships)

Named here so the work is not forgotten; not scoped in detail
until P7 exists.

- **P8a — Ratings and reviews**: one review per site per entry,
  owner replies, abuse reporting. Acceptance: a fake review is
  removable by a reviewer and the removal is logged.
- **P8b — Paid plugins**: payment at install (Paystack, the
  existing gateway), licence keys, refund window. Acceptance: a
  failed payment installs nothing; a refunded licence deactivates
  on the next check. Needs a paid-feature decision first.
- **P8c — Auto-updates**: update notifications for installed
  directory entries, one-click update with the same contract
  checks re-run. Acceptance: an update that fails the checks is
  refused and the old version keeps running.

## What stays out of P5+ entirely

- A new cron trigger for any of these phases (account is at 5/5
  free triggers). Queue processing reuses the existing mail
  queue worker or an existing scheduled handler; if a phase
  genuinely needs its own trigger, it waits for a trigger to be
  freed or the owner to upgrade — it does not silently add one.
- Any feature that needs a paid Cloudflare feature (Workers for
  Platforms, paid D1/R2 tiers) without the owner choosing it.
- Any AI capability that is not backed by a configured provider
  (see KERNEL3-COMPLETION.md: every AI feature degrades honestly).
