# P3 — Edu as a Full School-Portal Plugin (WORDLESS v3 Package B)

**Status: complete, 4 Dec 2026.** All acceptance tests green locally.
Acceptance script `scripts/acceptance-p3.sh` (run 11): **130 passed, 0 failed**
(exit 0). `cargo test --workspace --lib`: **842 passed, 0 failed, 42 suites**.
Admin vitest: **61 passed** (6 files). `tsc --noEmit`: clean.
`npm run test:golden`: **114 passed, 0 failed** (4 golden sites).

Local work only: nothing pushed to GitHub, nothing deployed to Cloudflare,
no repo or v1/v2 work deleted, no new cron trigger added (still 5/5).

## What was built

Edu went from the P2 course/CBT tool (42 routes, 11 tables) to a full
school portal: **101 routes, 27 tables**, the `mail.send` capability,
5 mail templates, and the `enrolments-exams` dashboard widget, all
declared in the regenerated `plugins/edu/wordless.json` (via
`scripts/gen-first-party-manifests.mjs`, which parses the real proxy
table and migration DDL).

- **Admissions** — public application form (`POST /api/school/admissions`,
  no login), screening (score + notes), admit into a class arm (idempotent;
  mints `ADM-<session>-<seq>`, e.g. `ADM-2026-2027-0005` in the
  acceptance run), reject. Admit sends `edu.admission-letter` through
  the Mail kernel to the student + parent emails, and returns the mail
  outcome in the response (a mail failure never fails the admission).
  Acceptance letters are server-rendered print pages
  (`/school/admissions/<number>/letter`, `@media print`) — the browser
  prints/saves them as PDF. **PDF mechanism and limit:** there is no
  PDF library in the Worker; admission letters, report cards and
  receipts are HTML with a print stylesheet (the v2 certificate
  pattern). Every print page says so.
- **Students and classes** — student records, class arms (unique
  name+session), promotion (moves a student to another arm, refuses
  the same arm), attendance registers (present/absent/late/excused;
  present+late+excused count as attended in the summary).
- **Academics** — subjects, schemes of work (weeks 1–14), timetables
  (one cell per arm/day/period, upsert), assignments, lesson notes.
- **CBT exams** — the v2 tool extended, not rebuilt: question banks,
  timed exams with server-side timing, shuffling, attempt limits and
  windows; instant scoring; **practice mode** (past questions,
  shuffled, no answer keys up front, instant per-question feedback
  with the correct answer shown after answering; stores nothing —
  no attempt, no result, no attempt-limit interaction). **No live
  proctoring** — no webcam, no lockdown browser; the admin page says
  so, and so does the Campus exam template.
- **Results** — broadsheets (students × exams per arm/term/session),
  report cards (published flag; unpublished cards are staff-only and
  the PIN checker returns 404 for them), result checker with a PIN
  (6 digits from SQLite `random()`, plain PIN returned once at issue,
  only its SHA-256 hash stored; bound to student+term+session, use
  limit default 5, optional expiry; wrong PIN and unpublished card
  are indistinguishable 404s) or parent login.
- **Fees (naira, integer kobo everywhere)** — fee schedules,
  balances from verified payments only, payments with a server-minted
  `WLF-…` reference and the amount taken from the schedule (never
  from the browser), **server-side verification only**: `mock`
  verifies against the server's own ledger (row exists, still
  pending, amount == schedule amount); `paystack`/`flutterwave`
  verify returns 409 `verify_via_webhook` — real verification happens
  only through the signed provider webhook, reusing
  `wordless-commerce`'s HMAC-SHA512 / verif-hash checks, then the
  amount is checked against the ledger (Paystack kobo; Flutterwave
  naira ×100; currency must be NGN). Receipts `WL-RCT-…`
  (e.g. `WL-RCT-4eb56650` in the acceptance run), debtors list.
  The kernel `HttpClient` offers POST only, so there is no
  server-side GET `transaction/verify` — the webhook is the existing
  verification path, same as the shop.
- **People** — staff records, parent accounts (a `subscriber` user
  linked to a child via `wl_edu_parent_links`; parents are not a
  role), notices by inbox + email (Mail kernel, `edu.attendance-notice`,
  parents audience, cap 200 recipients).
- **Roles** — `Role::Teacher` is now a real server-side role in
  `wordless-kernel` (capabilities: `read`, `edit_posts`,
  `upload_files` only — no `publish_posts`, `manage_options`,
  `edit_users`, `edit_others_posts`). `ALL_ROLES` is 5 → 6.
  `wordless-auth` picks it up generically via `Role::from_str`.
  Admin: role union, Users/Menus role lists, a teacher theme default
  and role description. The Dashboard builder's note (teacher /
  shop-manager were unit-tested defaults only) is closed for teacher;
  shop-manager and student still do not exist server-side.
- **Campus theme** — the Edu default (`themes/campus/`, Theme Name:
  Campus, Text Domain: `campus`, v0.1.0), a second built-in theme
  seeded alongside `wordless-default` by `ensure_default_theme`
  (embedded with `include_str!`, served from the bundle, refreshed
  only when the bundled version is newer). `theme.json` maps the
  token set (school-green palette on the default's safe base);
  home page carries the three Edu entry points as template sections
  (admissions banner → `/school/admissions`, notice board →
  `/school`, results checker → `/school/results/check` — the live
  board is rendered by the plugin at `/school`); plus
  `templates/course.html` and `templates/exam.html` (contract 03
  §3.2) and the six other required templates. With Campus active,
  the Edu activation records `course`/`exam` as `"theme"` instead
  of `"fallback"` (proven in acceptance).
- **Theme-side template check at activation** (contract 03 §6, P2
  open item 6 — closed): `activate()` still records `"fallback"`
  for every template; the main worker's activate handler then
  best-effort loads the active theme's files
  (`template_sources_for_plugin` in `routes.rs`) and overwrites
  the row via `lifecycle::set_template_sources`. A theme lookup
  failure leaves the fallback values and never fails activation.
  The Plugins page shows the per-template source ("from the active
  theme" / "plugin fallback").
- **Dashboard** — `GET /api/school/dashboard` returns real numbers
  (pending applications, students, grading queue, outstanding fees
  in kobo, pending payments); the `enrolments-exams` widget renders
  them as extra stat cards (students, applications pending, fees
  outstanding, payments pending verification), still gated on Edu
  being active. Manifest `dashboard.widgets` is now
  `["enrolments-exams"]` (was `[]`).

## Files created / changed (exact paths)

Created:

- `migrations/0028_p3_edu.sql` — 16 new tables (`wl_edu_class_arms`,
  `wl_edu_subjects`, `wl_edu_schemes`, `wl_edu_timetables`,
  `wl_edu_assignments`, `wl_edu_lesson_notes`, `wl_edu_applications`,
  `wl_edu_students`, `wl_edu_attendance`, `wl_edu_staff`,
  `wl_edu_parent_links`, `wl_edu_notices`, `wl_edu_fee_schedules`,
  `wl_edu_fee_payments`, `wl_edu_result_pins`, `wl_edu_report_cards`)
  plus `ALTER TABLE wl_exams ADD COLUMN term/session`. New tables are
  namespaced `wl_edu_*` — the manifest validator requires it
  (only v2 tables are grandfathered); the first version used bare
  `wl_*` names and failed validation, which is how the rule was found.
  All new tables carry `site_id` (default 1); v2 school tables stay
  network-wide (P2 known limit, unchanged).
- `crates/wordless-school/src/admissions.rs` — class arms,
  applications (submit/screen/admit/reject), students
  (create/update/promote), admission numbers.
- `crates/wordless-school/src/academics.rs` — subjects, schemes,
  timetable upsert, assignments, lesson notes.
- `crates/wordless-school/src/attendance.rs` — mark (upsert per
  student/arm/day), register, summary.
- `crates/wordless-school/src/results.rs` — broadsheet, report card
  + publish, PIN issue/check, practice set/check.
- `crates/wordless-school/src/fees.rs` — schedules, balances,
  payments, `verify_fee_payment`, `apply_fee_webhook`, debtors.
- `crates/wordless-school/src/people.rs` — staff, parent links,
  notices, `school_dashboard_stats`.
- `crates/wordless-school-worker/src/routes_p3_edu.rs` (~1,900
  lines) — all 59 new P3 routes + the 5 public print/form pages.
- `themes/campus/style.css`, `themes/campus/theme.json`,
  `themes/campus/templates/{home,single,page,archive,search,404,index,course,exam}.html`,
  `themes/campus/parts/{header,footer}.html`.
- `scripts/acceptance-p3.sh` — the acceptance script (see below).
- `docs/v3/P3-COMPLETION.md` — this note.

Changed:

- `crates/wordless-kernel/src/capabilities.rs` — `Role::Teacher` +
  capabilities + test `teacher_role_is_real_but_not_an_admin`.
- `crates/wordless-school/src/lib.rs` (new modules exported),
  `src/types.rs` (all P3 types + `Exam.term`/`session`),
  `src/exams.rs` (`CreateExamInput`/`UpdateExamInput` + term/session),
  `src/test_support.rs` (migration 0028 in `TestDb`),
  `src/service_tests.rs` (11 new P3 tests),
  `Cargo.toml` (`wordless-commerce` dep for webhook verification
  reuse + dev-dep `hmac` for the Paystack webhook test).
- `crates/wordless-school-worker/src/lib.rs` (secret structs),
  `src/ctx.rs` (`mail_secrets`, `payment_secrets`),
  `src/routes_school.rs` (exam create/update read term/session;
  `/school` home renders the admissions banner + notice board),
  `Cargo.toml` (`wordless-mail`, `wordless-integrations`,
  `wordless-commerce` deps).
- `crates/wordless-worker/src/routes_proxy.rs` — all 59 new routes
  added to `SCHOOL_ROUTES` (edu 42 → 101).
- `crates/wordless-worker/src/routes.rs` —
  `template_sources_for_plugin` helper.
- `crates/wordless-worker/src/routes_p2.rs` — activate handler runs
  the theme-side template check and re-reads the activation.
- `crates/wordless-extensions/src/lifecycle.rs` —
  `set_template_sources` + test, Activation doc update;
  `src/lib.rs` (re-export); `src/first_party.rs` (count test
  `("edu", 42, 11, 1)` → `("edu", 101, 27, 1)`).
- `crates/wordless-themes/src/registry.rs` — `CAMPUS_THEME_*`
  constants, `campus_theme_row`, `ensure_default_theme` now seeds
  both built-ins via `ensure_builtin_theme`, `load_theme_files`
  serves Campus from the bundle, seed test updated (2 themes) +
  2 Campus tests; `src/lib.rs` (exports).
- `scripts/gen-first-party-manifests.mjs` — migration 0028, edu
  tables 11 → 27, capability `mail.send`, `mailTemplates` (5 edu
  templates), dashboard widget `enrolments-exams`.
- `plugins/edu/wordless.json` — regenerated (101 routes, 27 tables).
- `admin/src/lib/types.ts` — P3 School types + `formatNaira`.
- `admin/src/pages/School.tsx` — 7 new tabs (Admissions, Students,
  Attendance, Academics, Fees, Results, Staff & parents) + practice
  mode in My Exams; 941 → 2,200 lines.
- `admin/src/pages/Dashboard.tsx`, `admin/src/lib/dashboard.ts`
  (`schoolStats` in `DashboardData`), `admin/src/components/DashboardWidgets.tsx`
  (Enrolments widget renders the P3 stats).
- `admin/src/pages/Users.tsx` (teacher role description),
  `admin/src/pages/Menus.tsx` (teacher in role list),
  `admin/src/pages/Plugins.tsx` (per-template source line),
  `admin/src/lib/theme.ts` (teacher theme default),
  `admin/src/lib/layouts.test.ts` (2 pre-existing `tsc`
  `noUncheckedIndexedAccess` nits fixed with `!` so `tsc` is clean).

Shared files touched (minimal, listed above): the proxy table,
`routes.rs`/`routes_p2.rs`, the extensions lifecycle/first-party
files, the themes registry, the manifest generator, and the admin
files above. No other builder's files were edited.

## Test commands with real counts

| Command | Result (4 Dec 2026) |
|---|---|
| `cargo test --workspace --lib` | **842 passed, 0 failed, 42 suites** (baseline 826; +11 school, +3 extensions, +2 themes) |
| `cargo test -p wordless-school --lib` | **34 passed, 0 failed** (23 pre-existing + 11 new P3) |
| `cargo test -p wordless-extensions --lib` | **57 passed, 0 failed** |
| `cargo test -p wordless-themes --lib` | **65 passed, 0 failed** |
| `cargo test -p wordless-kernel --lib` | **22 passed, 0 failed** |
| `npm test` (admin vitest) | **61 passed, 0 failed** (6 files; baseline 40) |
| `tsc -p tsconfig.json --noEmit` (admin) | clean |
| `npm run test:golden` | **114 passed, 0 failed** (4 golden sites; baseline 108) |
| `bash scripts/acceptance-p3.sh` | **130 passed, 0 failed** (run 11, exit 0) |

`cargo check -p wordless-school-worker` and `cargo check -p wordless-worker`
are green. Two pre-existing warnings remain, neither mine: unused import
`set_option` in `crates/wordless-cms/src/login_branding.rs`, and the
unused-`Result` warning on the school worker's `#[event(scheduled)]`.

## Acceptance evidence (`scripts/acceptance-p3.sh`, run 11)

School worker on :8813, main worker on :8798, `WORDLESS_SCHOOL_URL`
pointed at the school worker, `WORDLESS_NO_WASM_OPT=1`, local D1,
seeded admin (`admin` / `smoke-admin-2026`). Flow, in order:

- Manifest: edu 101 routes, 27 tables, `mail.send`, all 5 mail
  templates, widget `enrolments-exams`; edu active.
- Admissions: public application → screen (score 85) → admit into
  JSS 1A with the student user linked → admission number
  **ADM-2026-2027-0005**; admission letter queued in the Mail kernel
  (`edu.admission-letter`, same-entry template+recipient check).
- Academics: subject Mathematics, scheme week 1, timetable Mon
  period 1, assignment, lesson note (as the teacher user).
- CBT: course P3 Maths + bank + 3 questions + exam (First Term,
  2026/2027) → enrol → practice set has no answer keys, practice
  check scores instantly (9 marks) → attempt as the student →
  submit **9/11, 81.82%**, passed.
- Results: report card published (result-released mail queued) →
  PIN issued → wrong PIN 404 → correct PIN returns the card as a
  parent with **average 81.82%** → broadsheet lists the result.
- Fees: schedule ₦25,000 → balance outstanding ₦25,000 → mock
  payment → tampered amount verify refused (409) → mock verify
  (server-side) → receipt **WL-RCT-4eb56650** → receipt page (print
  CSS) → this student's debt fell by exactly ₦25,000
  (10,000,000 → 7,500,000 kobo) → dashboard outstanding fell by
  exactly ₦25,000 (45,000,000 → 42,500,000 kobo).
- Attendance: marked present → register lists it → summary 100%.
- People: staff record (teacher user), parent linked, notice
  (audience `all`, mailed to parents via `edu.attendance-notice`,
  shown on the `/school` home board).
- Dashboard: real numbers; exam invite queued (`edu.exam-invite`);
  public pages `/school/admissions`, `/school/results/check`,
  `/school/fees/receipts/:reference`, `/school/admissions/<number>/letter`
  all 200 with print CSS where applicable.
- Campus: activated Campus → re-activated Edu → activation records
  `course`/`exam` as `"theme"`; default theme re-activated after.
- Toggle: deactivate Edu → `/api/school/admissions` 404
  `plugin_inactive`, `/school` 404 with no portal content
  (cache-busted); re-activate → 200 again. Edu restored active.
- Admin bundle: 39 JS chunks, School as its own chunk, entry chunk
  has no School page code.

What the script cannot do (no live browser in this VM): click
through the School tabs, the Plugins page or the Campus theme in a
real browser, or open the site on a real phone. Live Paystack /
Flutterwave verification is also out (workerd cannot reach the
internet here, and no live provider keys exist here): the mock path
is verified live, and the webhook signature + amount checks are
proven by the Rust unit tests (`p3_fee_paystack_webhook_needs_a_valid_signature_and_amount`
and the `wordless-commerce` webhook tests).

Runs 1–10 of the script are documented in its header comments and
in the run logs under `/tmp/p3-acceptance-run*.log`: the failures
were all in the script or the shared environment, not the product —
an empty reply when wrangler rebuilt on another builder's save,
`SQLITE_BUSY` on the shared local D1 (proven by the error bodies:
`database is locked: SQLITE_BUSY`), re-run 409s from unique
constraints (class arm, student user, staff user), and my own
script bugs (Python comprehensions inside JS `eval`, a missing
`data` level, global-state assertions on an accumulating D1).
The script now retries curl 52s and `SQLITE_BUSY` bodies, reuses
existing arms/courses/users on re-run, uses a fresh student user
per run, and asserts payment-scoped before/after totals.

## Measured weights (budgets)

- Admin first load (entry JS + CSS, uncompressed): **313,357 B** —
  under the 500,000 B budget (P2: 312,695 B). 39 JS chunks;
  entry chunk contains no School page code (`question bank` needle
  absent); School ships as its own chunk.
- Main worker WASM, `wasm-opt -Oz`: **3,908,850 B** (4,496,692 →
  3,908,850) — 6.1% of the real 64 MiB Cloudflare limit (P2:
  3,251,469 B; growth is all builders' P3 work, not just Edu).
  **The stale 3 MiB gate in `scripts/build-worker.sh` now fails
  `npm run build` (exit 1) on this size** — see open items.
- School worker WASM, `wasm-opt -Oz`: **1,048,730 B** (1,202,067 →
  1,048,730) — under the stale gate; `build-school.sh` exits 0.
- Golden budget line (dashboard first load, uncompressed): 305,706 B
  in the golden harness (its own figure, unchanged by P3).

## Design decisions recorded

- Teacher is a real role; parents are not (subscriber + link).
- Fees verified server-side only; real providers verify via signed
  webhook only (409 `verify_via_webhook` on the direct endpoint).
- PDFs are print-stylesheet HTML, not generated PDFs.
- Result PINs: plain PIN once, SHA-256 hash stored; bound to
  student+term+session; use limit; no brute-force rate limit yet.
- Practice mode is stateless and stores nothing.
- Mail never fails the action; outcomes are returned in the API
  response (`mail: {sent, delivered, queued}`) and every send
  enqueues a `wl_mail_queue` row carrying its template id.
- New P3 tables are `wl_edu_*` and carry `site_id`; v2 school
  tables stay network-wide.
- Money is integer kobo; naira formatting (`₦25,000`) happens at render.
- The `/school` home shows student-audience notices (`all` +
  `students`); parent-only notices go to the inbox + email, not the
  home board.
- The public-fallback 404 page renders with a 200 status for
  unknown slugs (v1 behaviour): the acceptance toggle check
  therefore uses a cache-busted URL and asserts the portal content
  is absent, not only the status. The 60-second public cache also
  serves the warm portal home right after deactivation — same
  cache-buster.

## Open items for P4

1. **Stale 3 MiB WASM gates — now blocking.** `scripts/build-worker.sh`
   (and the same gate in `scripts/build-school.sh`) still enforce
   3,145,728 B although the real Cloudflare limit is 64 MiB.
   The main worker is now 3,908,850 B optimized, so `npm run build`
   exits 1 at the gate even though the build itself succeeded.
   Update the gate to the real limit (and record the new size). The
   school worker (1,048,730 B) is unaffected. Local runs use
   `WORDLESS_NO_WASM_OPT=1`.
2. **Brute-force rate limit on the PIN checker** — `POST
   /api/school/results/check` has no rate limit yet (recorded in the
   P3 task; the PIN is 6 digits, 5 uses, but an attacker can try
   many PINs across many attempts).
3. **Stripe fee webhook not wired** — Paystack/Flutterwave webhooks
   are verified; Stripe (`stripe_secret_key`,
   `stripe_webhook_secret` exist in `PaymentSecrets`) has no
   `POST /api/school/fees/webhooks/stripe` route yet.
4. **Per-site isolation of v2 school tables** — `wl_courses`,
   `wl_lessons`, `wl_enrolments`, `wl_question_banks`,
   `wl_questions`, `wl_exams`, `wl_exam_attempts`,
   `wl_exam_answers`, `wl_results`, `wl_certificates` are still
   network-wide (P2 known limit); only the 16 new P3 tables carry
   `site_id`.
5. **Cloudflare for SaaS decision** (from P2) still open — custom
   domains verify DNS but serving still needs the platform mapping.
6. **Phone acceptance / 4G TTFB unmeasured** — no live browser or
   phone in this VM; the real-browser pass for the School tabs,
   Plugins template-source line, Campus theme and a phone check are
   still open.
7. **Shared local D1 contention** — acceptance runs of parallel
   builders contend for the same local D1 write lock
   (`SQLITE_BUSY`); `acceptance-p3.sh` now retries, but a
   long-running parallel acceptance can still stretch a run.
8. **Admin `tsc` was failing on 2 pre-existing nits** in
   `layouts.test.ts` (fixed here with `!`); the teacher role also
   required a theme default and a Users role description, both added.
9. **Fee schedule name is not unique** — re-runs accumulate
   same-named schedules per arm/session/term; the acceptance script
   asserts payment-scoped totals, but a school creating "Tuition"
   twice gets two live schedules. Decide whether schedules need a
   uniqueness rule or an explicit "supersedes" flow.
10. **Exam invite mail goes to enrolled students only** (cap 100);
    there is no invite for applicants or parents, and no
    result-released mail to parents who have no email on file
    (only the student's + linked parent account's emails are used).
