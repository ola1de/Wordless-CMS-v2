# WORDLESS v3 — New-Plugins Builder #1: Completion Note

**Plugins:** Newsletter (`newsletter`), Forms (`forms`), Events & Bookings
(`events`). **Builder:** new-plugins builder #1. **Date:** 2026-12-04.
**Scope:** local work only — nothing pushed to GitHub, nothing deployed
to Cloudflare, no repo or v1/v2 work deleted, no new cron trigger added
(account is at 5/5 free triggers).

## 1. What was built

Three first-class plugins, same pattern as Edu/Market/Socio: manifest
`wordless.json`, own tables/routes/templates/dashboard section, and a
plugin gate on every route (`require_plugin_active` → 404
`plugin_inactive`) so an inactive plugin ships zero code and zero
queries. All mail goes through the Mail kernel service
(`send_mail(template, to, data)`); no plugin speaks SMTP or a provider
API directly.

### Newsletter (`plugins/newsletter/`) — migration `0021_newsletter.sql`

- 8 tables, all site-scoped: `wl_newsletter_lists`,
  `wl_newsletter_subscribers` (status pending/confirmed/unsubscribed;
  `confirm_token`, `unsubscribe_token`; UNIQUE(site_id, list_id,
  email)), `wl_newsletter_campaigns` (draft/sending/sent; sent/open/
  click counts), `wl_newsletter_opens` (campaign_id + day only —
  privacy-first: no subscriber id, IP, user agent or cookies),
  `wl_newsletter_clicks` (campaign_id + url + day),
  `wl_newsletter_series`, `wl_newsletter_series_steps` (delay_days,
  position), `wl_newsletter_series_sends` (due_at, status
  pending/sent/skipped).
- 20 routes (admin `manage_options` + public): lists CRUD, subscribers
  per list, stats, campaigns (create/send), welcome series (create /
  add step / process-due), subscribe (accepts JSON **and**
  `application/x-www-form-urlencoded`, so the plain-HTML Writer Studio
  form works with no JS), confirm, unsubscribe, open-pixel (1×1
  transparent GIF, 43 bytes) and click tracking (302 redirect,
  http/https only).
- Behaviour: double opt-in by default (confirm mail, then welcome mail
  + series sends scheduled); re-subscribe after unsubscribe creates a
  fresh pending row; already-confirmed returns `alreadySubscribed`
  without re-mailing; campaign send refuses already-sent campaigns and
  future `scheduled_at` (scheduled sends are a later phase — see §6);
  every campaign mail carries a per-subscriber unsubscribe URL.
- Mail templates (kernel, §11.2): `newsletter.confirm-subscription`
  (`[confirm_url]`), `newsletter.welcome` (`[list_name]`),
  `newsletter.campaign` (`[campaign_subject, campaign_body,
  unsubscribe_url]`).
- Admin page `admin/src/pages/Newsletter.tsx`: stats row (lists,
  subscribers, confirmed, campaigns sent, aggregate opens/clicks),
  lists + subscribers tables, campaign composer + send, welcome-series
  create/add-step/process-due, subscribe-block embed snippet (plain
  HTML form posting to `/api/newsletter/subscribe`) + public subscribe
  page link.

### Forms (`plugins/forms/`) — migration `0022_forms.sql`

- 4 tables, all site-scoped: `wl_forms_definitions` (fields_json,
  notification_email, success_message, status draft/published;
  UNIQUE(site_id, slug)), `wl_forms_entries` (data_json),
  `wl_forms_challenges` (nonce UNIQUE, answer, expires_at),
  `wl_forms_rate_limits` (ip_hash, window_start, count; UNIQUE(site_id,
  form_id, ip_hash, window_start)).
- 11 routes: definitions CRUD, entries list + CSV export + entry
  delete; public view / challenge / submit.
- Field types: text, email, phone, textarea, select, checkbox, number,
  date; `validate_fields` enforces non-empty, unique keys, known types,
  options for select/checkbox.
- Submit protections, in order: honeypot (filled → silent fake success,
  nothing stored), rate limit 10/hour per form per caller (FNV-1a hash
  of the IP — the raw IP is never stored; `cf-connecting-ip` else first
  `x-forwarded-for`), one-time challenge nonce (arithmetic `a+b`,
  10-minute expiry, answer server-side only), required-field + email
  validation. Entry stored; notification mail via `forms.notification`
  to the form's address (best-effort).
- CSV export uses the human field **labels** as headers (data columns
  still keyed by field `key`).
- Mail template: `forms.notification` (`[form_name, entry_summary,
  entry_url]`).
- Admin page `admin/src/pages/Forms.tsx`: forms table, new-form builder
  (field rows with label/type/required, ↑↓ reorder, add/remove;
  defaults name/email/message, all required; creates as `published`),
  entries table + CSV export (blob download) + delete entry.
- Drag-and-drop itself is deferred (see §6): the builder is a
  field-list with ↑↓ reorder.

### Events & Bookings (`plugins/events/`) — migration `0023_events.sql`

- 3 tables, all site-scoped: `wl_events_calendar` (title, slug UNIQUE
  per site, description, venue, starts_at, ends_at, capacity −1 =
  unlimited, status draft/published/cancelled),
  `wl_events_slots`, `wl_events_bookings` (reference UNIQUE, status
  confirmed/cancelled, reminder_sent).
- 14 routes: events CRUD, slots CRUD (delete refuses if confirmed
  bookings exist), bookings list, remind, cancel; public list / detail
  / book.
- Booking: capacity per slot if a slot is picked, else per event;
  cancelled bookings free the place; reference
  `EVT-<year>-<6-digit id>` (e.g. `EVT-2026-000001`); confirmation
  mail via `events.booking-confirmation` (best-effort); remind sends
  `events.reminder` to confirmed bookings with `reminder_sent=0` and
  marks them, returning `{reminders, delivered, queued}`.
- Mail templates: `events.booking-confirmation` (`[name, event_title,
  event_date, event_venue, booking_reference]`), `events.reminder`
  (same vars).
- Admin page `admin/src/pages/Events.tsx`: events table, new-event form
  (title/venue/datetime-local start/end/capacity blank = unlimited/
  description; creates as `published`), per-event slots table + add
  slot, bookings table + remind button + cancel.

### Writer Studio subscribe block (v3.0 shape)

`admin/src/pages/WriterStudio.tsx` gained a "Subscribe" toolbar button
(mail icon) inserting a paragraph block `Subscribe to our letter —
[join the mailing list](/newsletter/subscribe)`. A full inline-form
block type was deliberately NOT added: the v3 document model has a fixed
block set, `raw` blocks render as nothing on the public site (contract
04 §2.1), and rendering a form from core would leak plugin code when
the plugin is inactive. The CTA link + public subscribe page +
Newsletter-page embed snippet is the v3.0 subscribe block; a real
`subscribe` block type needs a renderer hook aware of plugin state (P3
design decision, §6).

## 2. Files created / changed (exact paths, all under `~/workspace/wordless/wordless-rust/`)

### Created

- `migrations/0021_newsletter.sql`
- `migrations/0022_forms.sql`
- `migrations/0023_events.sql`
- `crates/wordless-worker/src/routes_newplugins.rs` (~70 KB, 45 routes,
  7 unit tests)
- `admin/src/pages/Newsletter.tsx`
- `admin/src/pages/Forms.tsx`
- `admin/src/pages/Events.tsx`
- `plugins/newsletter/wordless.json` (20 routes / 8 tables / 1 migration)
- `plugins/newsletter/templates/newsletter.html` (fallback template)
- `plugins/forms/wordless.json` (11 / 4 / 1)
- `plugins/forms/templates/form.html` (fallback template)
- `plugins/events/wordless.json` (14 / 3 / 1)
- `plugins/events/templates/event.html` (fallback template)
- `scripts/acceptance-newplugins1.sh` (82 checks; see §4)
- `docs/v3/NEWPLUGINS1-COMPLETION.md` (this note)

### Changed

- `crates/wordless-mail/src/templates.rs` — +6 templates (see §1);
  doc comment updated to "The 27 shared templates".
- `tests/golden/fixtures/mail-templates.json` — +6 template ids +
  variables.
- `tests/golden/validate.mjs` — `MAIL_TEMPLATE_IDS` +6; count check
  17→27 (total is 27 with builder #2's 4 templates); stale comment
  "The 23 kernel mail templates" → 27; `PLUGIN_TEMPLATES` 4→7
  (+ newsletter, form, event).
- `tests/golden/run.mjs` — plugin slug list 7→10; mail count 17→27;
  §9b checks that the three manifests declare exactly their templates
  and the `mail.send` capability.
- `crates/wordless-extensions/src/manifest.rs` — `PLUGIN_TEMPLATES`
  4→7 (+ newsletter, form, event) + error message text.
- `crates/wordless-extensions/src/first_party.rs` —
  `FIRST_PARTY_SLUGS` 7→10 (+ newsletter/forms/events); `include_str!`
  + `first_party_template` arms; tests updated (len 7→10; counts +=
  newsletter 20/8/1, forms 11/4/1, events 14/3/1).
- `crates/wordless-worker/src/lib.rs` — added
  `pub mod routes_newplugins;` (1 line).
- `crates/wordless-worker/src/routes.rs` — 1-line register call in
  `build_router` (after P2 registration).
- `crates/wordless-worker/src/routes_p2.rs` — `FIRST_PARTY_ORDER`
  7→10 (1 line).
- `scripts/gen-first-party-manifests.mjs` — header comment; `MIGRATIONS`
  += 0021/0022/0023; literal route tables `NEWSLETTER_ROUTES` (20),
  `FORMS_ROUTES` (11), `EVENTS_ROUTES` (14); three plugin entries
  (per-plugin `scope: "site"`; generator now supports `p.scope ??
  "network"`; `mailTemplates` in manifest output); menus
  (`/admin/#/newsletter|forms|events`, section `Plugins`, capability
  `manage_options`); templates `["newsletter"]`/`["form"]`/`["event"]`;
  dashboards `{section, widgets: []}`. The five pre-existing manifests
  are byte-identical after a generator run (verified against a backup).
- `admin/src/lib/types.ts` — +13 types (`NewsletterList`,
  `NewsletterSubscriber`, `NewsletterCampaign`, `NewsletterStats`,
  `NewsletterSeries`, `NewsletterSeriesStep`, `FormFieldType`,
  `FormField`, `WordlessForm`, `FormEntry`, `EventSlot`,
  `WordlessEvent`, `EventBooking`).
- `admin/src/lib/api.ts` — ~30 client methods (newsletter
  lists/subscribers/stats/campaigns/series/process-due; forms
  CRUD/entries/delete; events CRUD/slots/bookings/remind/cancel).
- `admin/src/App.tsx` — lazy imports for the 3 pages; `NAV` type
  extended with suites `newsletter|forms|events`; nav items under
  group `Plugins` (icons mail/fileText/calendar); `Suite` type +
  `SUITE_PLUGIN` mapping; route cases guarded by `suiteActive` with
  `InactivePluginNotice` fallback.
- `admin/src/pages/WriterStudio.tsx` — "Subscribe" toolbar button (1
  edit; see §1).
- `docs/v3/03-theme-contract.md` — §3.2: Newsletter/Form/Event
  template rows.
- `docs/v3/02-plugin-manifest.md` — §3.2: Newsletter/Forms/Events
  table maps; §11.2: the shared-templates table 17→27 (rows for my 6
  + membership 3 + `core.notification-digest`); §11.3: manifest
  declarations for Newsletter/Forms/Events (+ Membership).

### Not changed by this builder

`plugins/{writer,edu,market,socio,seo}/wordless.json` (verified
byte-identical after the generator run), `plugins/membership/`,
`plugins/analytics/`, `crates/wordless-cms/src/menus.rs`,
`crates/wordless-render/src/pages.rs`, P2's multisite files.

### Shared files touched (for the P2 integrator)

`crates/wordless-worker/src/lib.rs`,
`crates/wordless-worker/src/routes.rs`,
`crates/wordless-worker/src/routes_p2.rs`,
`crates/wordless-extensions/src/first_party.rs`,
`crates/wordless-extensions/src/manifest.rs`,
`scripts/gen-first-party-manifests.mjs`,
`tests/golden/validate.mjs`, `tests/golden/run.mjs`,
`tests/golden/fixtures/mail-templates.json`,
`crates/wordless-mail/src/templates.rs`,
`admin/src/App.tsx`, `admin/src/pages/WriterStudio.tsx`,
`docs/v3/03-theme-contract.md`, `docs/v3/02-plugin-manifest.md`.
New shared file: `scripts/acceptance-newplugins1.sh`.

## 3. Test results (real counts, 2026-12-04)

All run locally; nothing pushed or deployed.

| Command | Result |
|---|---|
| `cargo test -p wordless-mail --lib` | **28 passed, 0 failed** |
| `cargo test -p wordless-extensions --lib` | **57 passed, 0 failed** |
| `cargo test -p wordless-worker --lib` | **28 passed, 0 failed** (incl. my 7 `routes_newplugins` unit tests: email validation, slugify, CSV escaping, token uniqueness/hex, field validation, IP-hash stability, `url_decode`) |
| `cargo test --workspace --lib` | **842 passed, 0 failed** (final run 14:02 WAT; all crates incl. `wordless-school-worker`) |
| `cargo check -p wordless-worker --target wasm32-unknown-unknown` | clean (2 pre-existing warnings: unused import in `routes.rs`, `#[event(scheduled)]` unused-`Result` in `lib.rs:766` — both other builders' code) |
| `npm test` (admin vitest) | **61 passed, 0 failed** (6 files) |
| `tsc -p tsconfig.json --noEmit` (admin) | clean, exit 0 |
| `npm run test:golden` | **114 passed, 0 failed** (4 golden sites) |
| `bash scripts/build-admin.sh` | builds; see §5 for chunk sizes |
| `bash scripts/acceptance-newplugins1.sh` | **82 passed, 0 failed** (see §4) |

### In-flight failures seen during the day (all other builders', all resolved by the time of the final runs)

- Morning: worker failed to compile — `crates/wordless-cms/src/menus.rs`
  (`PostStatus` type mismatch; non-exhaustive `MenuItemType`) and
  `crates/wordless-render/src/pages.rs` (`NavItem` missing `children`/
  `mega`). Fixed by the menus/layouts builder.
- Midday: `crates/wordless-extensions` first_party tests failed —
  builder #2's `membership` manifest declared template `"membership"`
  before it was in `PLUGIN_TEMPLATES`. Fixed by builder #2.
- `wordless-media/src/service.rs`: `AttachmentMeta` gained a
  `decorative` field with three initializers un-updated. Fixed by the
  media builder.
- `wordless-school-worker`: 5× `NavItem` missing `children`/`mega`.
  Fixed by the menus builder (0 errors at final check).
- `wordless-render` test
  `home_lists_published_only_with_escaped_titles_v1_vector` failed
  (home HTML changed by the mega-menu work). Fixed by the menus
  builder (passes at final check).
- `routes_p3.rs:629,671`: `require_ai_enabled(ctx).await?;` inside a
  non-async `register_p3_routes`; `routes_toggles.rs`: missing
  `wordless_toggles::dependency_error` import. Both fixed by their
  owners during the day.
- `routes_p2.rs:237`: call to
  `wordless_extensions::set_template_sources` before the function
  existed. Fixed by P2 (landed 13:33 WAT).
- My own 5 errors, fixed by me during the day: five multi-line route
  registrations in `routes_newplugins.rs` were not wrapped in
  `Box::pin(...)` (the earlier scripted transform only handled
  single-line registrations); fixed, plus the two cosmetic leftovers
  (`let _ = list;`, unused `schedule_series_sends` params) removed.

## 4. Acceptance evidence — `scripts/acceptance-newplugins1.sh`

Runs the Rust worker under local `wrangler dev` (port 18798, echo
provider on 18898, isolated local D1 in
`.wrangler/state-newplugins1`), applies migrations, seeds one admin
(login `admin` / `smoke-admin-2026`, local-only seed as in
`acceptance-mail.sh`), and exercises all three plugins end to end over
HTTP. Final run 2026-12-04 ~14:0x WAT: **82 passed, 0 failed, exit 0**
(full log: `/tmp/newplugins1-acceptance.log`).

What it proves, check by check:

- **Inactive ships nothing:** before activation, Newsletter/Forms/Events
  APIs answer 404 `plugin_inactive`; after deactivation the same APIs
  answer 404 again, the public subscribe/form/book APIs answer 404,
  and (after the cache window, see below) the public pages contain no
  plugin content at all.
- **Newsletter:** list created (id 1); subscribe → double opt-in
  (`needsConfirmation: true`, token stored in D1, subscriber `pending`);
  confirm via token → page says confirmed, subscriber `confirmed`,
  welcome mail delivered (echo log: subject `Welcome to Weekly Letter
  — Wordless`); duplicate subscribe → `alreadySubscribed: true`;
  campaign created + sent to 1 recipient, `delivered: 1`, echo log
  shows subject `First letter`; open pixel returns 200 and a 43-byte
  GIF; stats count the aggregate open (`"opens": 1`); unsubscribe via
  token → page confirms.
- **Forms:** contact form created (published, id 1); public page renders
  the fields + anti-spam check; challenge + submit (honeypot empty,
  correct answer) → 201, entry id, `mailDelivered: true`, echo log
  shows `New Contact us submission — Wordless`; entries listed in the
  dashboard with the entry text; CSV export contains the entry and the
  label header (`Full name`); wrong challenge answer → 400; filled
  honeypot → 200 fake success, still exactly 1 entry stored.
- **Events:** event created (published, capacity 2, id 1) + slot
  (capacity 1, id 1); public page renders venue; book the slot → 201,
  reference `EVT-2026-000001`, `mailDelivered: true`, echo log shows
  `Your booking is confirmed — Christmas Carol Night`; second booking
  of the same slot → 400 `fully booked`; event-level booking (no slot)
  → 201 (`EVT-2026-000002`); remind → `{"reminders": 2}`, echo log
  shows `Reminder: Christmas Carol Night` ×2; cancel frees the slot
  (re-book → 201, `EVT-2026-000003`).
- **Mail log (D1 `wl_mail_log`, same run):** 9 rows, all
  `status: 'sent'`, provider `generic`, no error —
  `newsletter.confirm-subscription`, `newsletter.welcome`,
  `newsletter.campaign`, `forms.notification`,
  `events.booking-confirmation` ×3, `events.reminder` ×2.
- **Budgets (same run):** public subscribe page 923 B, public form
  page 2,248 B, public event page 2,102 B (all < 300 KB); dashboard
  first-load JS 75,863 B gzip (< 500 KB); built JS contains the three
  admin pages (checked for `Double opt-in`, `Export CSV`, `Bookings`).

### Acceptance-script notes (why it looks the way it does)

- **Ports 18798/18898:** the usual 87xx range is shared by every
  other builder's acceptance run on this box. Two `wrangler dev`s on
  one port do not split traffic — one wins the bind and the loser dies
  — while the readiness loop then happily tests the winner's database.
  This exact split-brain bit twice (a run showed "confirm token not in
  D1" because the CLI read `state-newplugins1` while the server that
  won the port wrote to `.wrangler/state`). The script now uses high
  ports, fails fast if the port already answers, wipes its dedicated
  state dir on every run (slugs are UNIQUE per site), and its cleanup
  kills the `cli.js` child as well as the shim (killing only the shim
  leaves the child holding the port).
- **`wrangler dev` startup on this box:** (a) `WRANGLER_SEND_METRICS=false`
  — the metrics POST hangs on the box's egress proxy; (b) proxy vars
  unset for the dev process — same reason; (c) `WORDLESS_NO_WASM_OPT=1`
  — the `-Oz` pass takes minutes under this box's load (wasm-opt ran
  2+ min at ~12% CPU on the 4.4 MB unoptimized wasm) and the current
  optimized wasm is already over the limit (see §5), so local
  acceptance skips it; `wrangler dev --local` does not enforce the
  deploy size gate. (d) The script pre-builds the worker before
  starting wrangler (the custom build shares one cargo lock with every
  other agent building on this box; a cold release build of the worker
  takes ~10 min with `-C codegen-units=1`).
- **Deactivation + the public cache:** the worker caches anonymous
  public GETs with `Cache-Control: public, max-age=60,
  stale-while-revalidate=60` (`wordless-render/src/cache.rs`), so a
  deactivated plugin's public pages can still be served stale for up
  to 120 s. The script waits 125 s after deactivation before asserting
  the pages ship nothing (this was found the hard way: a 65 s wait
  still served the stale plugin pages, with the pre-booking "0 of 2"
  count proving they were cached copies). API routes are never cached
  and 404 immediately. This is expected worker behaviour, not a plugin
  bug — but it means deactivation takes up to 2 minutes to show on
  public pages.

### What acceptance does NOT cover

No live browser (dashboard clicks are asserted via built-JS string
checks + API behaviour, not a real browser session) and no real mail
provider key in this VM — sends are proved through the generic HTTP
echo provider (same fetch, same payload shape). A live send on staging
still needs a real provider key. The echo log also shows a Mail-kernel
rendering quirk when `site_url` is unset in local dev: bodies read
"at Wordless ()" (empty site URL in parentheses) — cosmetic, Mail
builder's area, not this plugin's.

## 5. Measured weights

| Asset | Size | Budget | Verdict |
|---|---|---|---|
| Public subscribe page (`/newsletter/subscribe`) | 923 B | < 300 KB | pass |
| Public form page (`/forms/contact`) | 2,248 B | < 300 KB | pass |
| Public event page (`/events/carol-night`) | 2,102 B | < 300 KB | pass |
| Open pixel GIF | 43 B | — | — |
| Dashboard first-load JS (`index-*.js`) | 249,350 B uncompressed / **75,863 B gzip** | < 500 KB | pass |
| Admin chunk `Newsletter-*.js` | 8,225 B | — | — |
| Admin chunk `Forms-*.js` | 6,313 B | — | — |
| Admin chunk `Events-*.js` | 6,838 B | — | — |
| Admin `dist/` total | 724 KB on disk (all pages) | — | — |
| Main worker wasm, unoptimized (`build/index_bg.wasm`, 13:17) | 4,457,744 B | 3,145,728 B (3 MiB free-tier deploy limit) | **OVER — pre-existing, whole-worker** |
| Main worker wasm, `-Oz` optimized (12:05 build) | 3,753,765 B (119.3% of limit) | 3,145,728 B | **OVER — pre-existing, whole-worker** |

The wasm overage is NOT caused by these three plugins alone: the
Mail completion note measured the main worker at 2,935,726 B (93.3%)
before Mail; P2's kernel split, toggles, layouts, notifications,
membership/analytics and these plugins have grown it past the limit
since. `scripts/build-worker.sh` now fails its own size gate
(`AFTER_BYTES > 3145728 → exit 1`) on a full optimized build. This
needs a P2/integrator decision (wasm-opt flags, code-splitting, or a
paid plan) before any production deploy; local `wrangler dev` is
unaffected. The three plugins' own code is one ~70 KB Rust module +
three ~6–8 KB lazy admin chunks.

## 6. Open items (later phases — not forced in to fit a budget)

1. **Scheduled campaign sends** — send refuses a future
   `scheduled_at`; needs a sweep hook-up (no new cron trigger —
   account is at 5/5; ride the existing 5-minute sweep or an
   on-demand/dashboard trigger).
2. **Welcome-series `process-due`** is manual/dashboard-triggered for
   the same reason (no new cron trigger).
3. **Campaign `body_html`** is stored but not sent through the
   template — the `newsletter.campaign` template sends the plain-text
   body (HTML-escaping would break raw HTML). A rich-text campaign
   composer needs a template that takes safe HTML.
4. **Drag-and-drop form builder UI** — current builder is a field list
   with ↑↓ reorder; true drag-and-drop is a later phase.
5. **Real `subscribe` block type** in Writer Studio — needs a renderer
   hook aware of plugin state (P3 design decision); the v3.0 shape is
   the CTA link + public subscribe page + embed snippet.
6. **Dashboard widget integration** for the three plugin sections —
   manifest-declared (`dashboards: {section, widgets: []}`); the admin
   Dashboard widgets are another builder's scope. Plugin pages show
   real numbers.
7. **Live send on staging** needs a real provider key (mock/generic
   only in this VM).
8. **Wasm size gate** (see §5) — P2/integrator decision before deploy.
9. **`send_templated` always returns `queued: true`** (it enqueues a
   queue row first, then attempts delivery) — the plugin responses now
   expose `mailDelivered: outcome.delivered` instead of the misleading
   `mailQueued`. The campaign handler counts `delivered` vs `queued`
   as mutually exclusive, which is correct.
10. **Public-cache window on deactivation** (see §4) — up to 120 s
    before a deactivated plugin's public pages stop serving; API
    routes are immediate. Documented here for support, not a bug.
