# WORDLESS v3 — Polls Plugin: Completion Note

**Plugin:** Polls (`polls`). **Date:** 2026-12-05.
**Scope:** local work only — nothing pushed to GitHub, nothing deployed
to Cloudflare, no production touched, no purchase, no new cron trigger,
no `.github/workflows/` change.

## 1. What was built

One first-class plugin, same pattern as Edu/Market/Socio: manifest
`wordless.json`, own tables/routes, and a plugin gate on every route
(`require_plugin_active` → 404 `plugin_inactive`) so an inactive
plugin ships zero code and zero queries. A poll is one question with
2–10 answers, and it can live in a post, a page, a Builder layout, or
a widget area — the same stable type (`poll`) and the same setting
(`pollId`) everywhere.

### Plugin (`plugins/polls/`, `crates/wordless-polls/`) — migration `0030_polls.sql`

- 5 tables, all site-scoped: `wl_polls_polls` (question, description,
  choice single/multiple, status draft/published/closed, allow_change,
  results_visibility always/after_vote/after_close, ends_at),
  `wl_polls_options` (label, description, image_url, sort_order),
  `wl_polls_votes` (voter_key, option_id; UNIQUE(site_id, poll_id,
  voter_key, option_id) — the database itself refuses a second ballot
  from the same key), `wl_polls_results_cache` (one row per poll,
  rewritten on every vote/close/reopen/option change, so public reads
  never recount), `wl_polls_rate_limits` (10 votes per minute per IP).
- 11 routes (admin `manage_options` + public): list/create/get/update/
  delete, results, results CSV, close, reopen, public view, vote.
- Lifecycle: approve → migrate → register → activate, exactly like
  Edu/Market/Socio. Deactivation keeps all data; re-activation does
  not re-migrate. Inactive = every route 404s, no queries run.

### Vote integrity — exactly what is enforced

One vote per visitor, enforced on the server, in three layers:

1. **Identity.** Every vote is checked against every proof the
   visitor has: signed-in account (`user:<id>`), the `wl_poll_voter`
   cookie (16 random bytes, HttpOnly, SameSite=Lax, 1 year), and IP
   (hashed per poll with FNV-1a — the raw IP is never stored). The
   vote is recorded under the strongest proof present, and the check
   consults all three — so a visitor who first votes by IP and is
   then given a cookie cannot vote again under the cookie.
2. **Uniqueness in the database.** `UNIQUE(site_id, poll_id,
   voter_key, option_id)` means a second ballot from the same key
   fails even if two requests arrive at the same moment; the race
   maps to `already_voted` (409).
3. **Rate limit.** 10 votes per minute per IP (`rate_limited`, 429).

Changing a vote is allowed only when the poll says so
(`allow_change`): the old ballot is deleted and the new one written
in one step, and the response says `changed: true`. Closed polls
refuse votes (`poll_closed`, 400); drafts are invisible to the public
(404). A vote for an answer that does not belong to the poll is
rejected (400). No tracking beyond this: no third-party script, no
fingerprint, no analytics on voters.

### Results

Percentages are shares of **people** (distinct ballots), one decimal
place, zero when nobody has voted. On a multiple-choice poll the
shares can add up past 100% — that is correct, because one person
can pick more than one answer, and the results say so. Who sees the
results is the poll's choice: everyone right away, after voting, or
only once voting closes. A closed poll always shows its results.

## 2. How to put a poll in a post or page

| Surface | How |
|---|---|
| Writer block | `<!-- wp:poll {"pollId":12} /-->` — the editor parses it as a first-class `poll` block (round-trips losslessly; a block without a usable id stays raw, never invents a poll). |
| Shortcode / embed | `[poll id="12"]` anywhere in post or page content (single quotes and spaces around `=` work too; a broken shortcode is left as plain text). |
| Builder element | The **Poll** element in the palette (appears when Polls is active; registered on activation). Its one setting is the poll, picked from a list of the site's open and closed polls. |
| Layout gadget (Blogger-style) | The same Poll element placed in a layout region — there is no separate gadget registry; the `poll` element is the gadget. The Blogger agent owns any future `<b:widget type='Poll'>` mapping; `poll` + `pollId` is the shared contract. |

Every surface renders the same canonical placeholder, which the
client script hydrates:

```html
<div class="wl-poll" data-wl-poll data-poll-id="12" role="group" aria-label="Poll">
  <p class="wl-poll-note">Poll loading — please wait a moment.</p>
</div>
```

Voting needs no page reload: the client script (`/wl-client.js`,
poll hydration ~4 KB of the 50 KB public-page JS budget) fetches the
poll, shows a vote form (radio for one answer, checkboxes for
several), posts the vote, and shows the results with animated bars
(CSS width transition). It also handles the states honestly: already
voted, voting over, results hidden until you vote, and "See results"
when the poll shows results to everyone. The poll's number is shown
in the admin list and in the results card, next to the shortcode and
the Writer block form, so the number is always one glance away.

### Accessibility and phones

The vote form is a `fieldset` with a `legend` (the question), labels
wrapping every input, and an error line with `role="alert"`. Results
are plain text first ("Tea — 12 votes (60%)") inside an
`aria-live="polite"` region, with `role="progressbar"` bars in the
admin results view; the public bars are decoration (`aria-hidden`),
so a screen reader hears the numbers, not the pictures. Option
images use empty `alt` (the label next to them says it). The layout
is plain stacked blocks — no fixed widths, no hover-only controls.

## 3. Admin

`admin/src/pages/Polls.tsx` (nav: Plugins → Polls, icon
`clipboardCheck`, gated by the plugin being active — otherwise the
`InactivePluginNotice` points at Plugins).

- **List:** question, poll number, status (Open/Draft/Closed, with
  end date), answer count, Results / Close–Reopen / Delete.
- **New poll:** question (max 200 chars), description, one answer
  or more than one, let people change their vote, who sees the
  results, end date (a bare date means the end of that day), start
  open or as a draft, 2–10 answers with optional image URL each
  (http/https or site-relative only) and ↑ ↓ reorder.
- **Results:** total ballots, per-answer votes and percentages with
  animated bars, and the shortcode + Writer block to copy.
- **Edit:** question, description, choice, change-vote, visibility,
  end date. Replacing the answers needs an explicit tick and a
  confirmation, because it clears every vote on the poll — the page
  says so before you save. Switching a poll that already has votes
  from multiple-choice to single-choice is refused by the server.
- **CSV export:** `GET /api/polls/:id/results.csv` downloads
  `poll-<id>-results.csv`: a `Poll,<question>` header, one row per
  answer (`option,votes,percentage`), a `Total ballots,N` row, and a
  note when people could pick more than one answer. Admin-side, the
  same download as Forms uses (fetch → blob → save).

Pure helpers live in `admin/src/lib/polls.ts` (percentages, closed
check, labels, shortcode/block builders, draft validation), tested in
`admin/src/lib/polls.test.ts`.

## 4. When Polls is inactive

- **Public pages:** the placeholder stays a plain note ("Poll
  loading — please wait a moment."), and if the poll cannot load the
  client script swaps it for "This poll is not available right now."
  The page never shows a broken block or an error page.
- **Admin:** the Polls page shows the inactive notice and points at
  Plugins; the nav item shows greyed with an "Inactive" tag.
- **Builder:** the Poll element leaves the palette (the gate hides
  extension widgets whose status is not `loaded`); layouts that
  already hold one render their other nodes and list the type as
  unsupported — the layout itself still renders.
- **API:** every Polls route answers 404 `plugin_inactive`, and no
  poll query runs. Votes and results stay in the database untouched
  until the plugin is activated again.
- **Golden sites:** the blog fixture (Writer + Themes only) carries
  a poll block, pinning this behaviour — see §5.

## 5. Tests

- `crates/wordless-polls` — **23 tests**: double-vote blocked (and
  blocked across identity keys — a vote under the IP key blocks a
  later attempt under the cookie key and the account key from the
  same IP, while a different visitor votes fine), change-vote moves
  the ballot, closed/draft behaviour, multiple-choice, visibility
  rules, results maths, cache refresh, CSV shape.
- `crates/wordless-extensions` — **58 tests** (was 57): activation
  runs the migration, the gate answers 404 when inactive, data is
  kept, re-activation does not re-migrate.
- `crates/wordless-render` — **41 tests** (was 40): poll block and
  shortcode render the canonical placeholder; excerpts never leak
  the "Poll loading" line.
- `crates/wordless-elementor` — **19 tests** (was 18): the `poll`
  widget renders the canonical placeholder (numeric or string id,
  legacy `poll_id` setting); a missing id renders nothing.
- `crates/wordless-worker` — **35 tests** (was 34): poll routes
  registered, client script hydrates polls without a reload and
  stays under the 50 KB budget.
- Admin vitest — **142 tests passed** (16 files, 0 failed; `tsc
  --noEmit` clean). The Polls share is 13: `polls.test.ts` (11 new:
  percentages incl. the past-100 multiple-choice case, closed
  logic incl. bare-date end-of-day, labels, shortcode/block
  builders, draft validation) and `blocks.test.ts` (+2: poll block
  parses and round-trips; a poll block without a usable id stays
  raw). The rest of the growth over the 62 baseline is parallel
  agents' tests landing in the same tree.
- Golden — **119 passed, 1 failed** (baseline 114 passed, 0 failed).
  `render.mjs` gained the `poll` oracle (byte-identical to the Rust
  placeholder); `validate.mjs` accepts `poll` with known attr
  `pollId` and requires a positive integer id; `run.mjs` validates
  the `polls` manifest and counts `poll` as exportable. The blog
  fixture's last post carries a poll block, and its two snapshots
  were regenerated for the placeholder only (recorded in
  `tests/golden/snapshots/CHANGES.md`). The 1 failure is the Layout
  agent's theme change — see §6.
- Full workspace — **`cargo test --workspace --lib`: 992 passed, 0
  failed, 45 crates** (baseline 851). The growth over baseline is
  the Polls work plus parallel agents' tests landing in the same
  tree.

## 6. Open items and notes for the parallel agents

- **Golden layout failure (not Polls):** `default theme: declares
  the 6 kernel layouts` fails because `themes/wordless-default/
  theme.json` now declares 10 layouts (course, exam, product,
  profile added by the parallel Layout agent's in-flight work)
  against the test's expected 6. That failure belongs to the Layout
  agent — do not "fix" it by editing the theme or the test from the
  Polls side.
- **Ads `RenderOptions` field:** the worker's `render_opts`
  initializer sets `ads: None` (one line, `routes.rs`) so the
  workspace compiles while the Ads agent's field lands; the Ads
  agent replaces that line with the real load when it is ready.
- **Builder picker:** the `pollId` palette field is a select whose
  options are filled at palette time from the site's published and
  closed polls (`routes_p11.rs`). If the Builder agent later adds a
  labelled picker, it should keep the stored value as the poll id
  string — the Elementor renderer and the shortcode both read that
  number.
- **Blogger gadget:** no gadget registry exists in code; the Layout
  gadget is the `poll` Builder element in a region. The Blogger
  agent owns any `<b:widget type='Poll'>` mapping.
- **Not built:** scheduled poll closing (a poll closes when its end
  date passes — checked on read, no cron); per-answer result images
  beyond the option image URL; vote counts by day.
