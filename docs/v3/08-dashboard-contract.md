# WORDLESS v3 — 08. Dashboard Contract

**Status:** P0-style contract for the Advanced Dashboard (Package B).
**Contract version:** `3.0.0`. **Date:** 2026-12-04.
**Source:** Transformation Proposal v3, pp. 11–12 (dashboard design system,
budgets); P0 contracts `01-design-tokens.md` §6 (real numbers only),
`02-plugin-manifest.md` §2.2 `dashboard` field.
**Applies to:** the admin dashboard (`admin/src/pages/Dashboard.tsx`),
the widget registry (`admin/src/lib/dashboard.ts`), the shell's global
search (`admin/src/App.tsx` + `admin/src/lib/globalSearch.ts`), and
every plugin that declares dashboard widgets in its manifest.

## 1. What the dashboard is

One screen, per user, built from widgets. The P1 shell (left nav on
desktop, bottom nav on mobile, top bar with site switcher and theme
picker) is not rebuilt here — the dashboard lives inside it. The
dashboard answers three questions, in order:

1. **What needs attention?** — the urgency-sorted list (§5).
2. **How is the site doing?** — widgets with the owner's real numbers.
3. **What do I do next?** — quick actions and empty states that point
   at the next real action.

A widget that has no real number to show does not appear, or shows a
real empty state with a next action (§4). It never shows a placeholder
number, a dash, or filler copy. `0` is a real number only when the
count genuinely is zero.

## 2. Widget definition

A widget is a registry entry, not a hard-coded card. The registry is
`WIDGETS` in `admin/src/lib/dashboard.ts`. Each entry has exactly:

| Field | Type | Rule |
|---|---|---|
| `id` | `WidgetId` | Stable string, `^[a-z][a-z0-9-]{0,39}$`. Never renamed once shipped — the id is stored in user layouts (§6). |
| `title` | string | 1–40 chars, shown on the card. |
| `sub` | string | 1–120 chars, shown under the title. States what the widget counts, in plain words. |
| `icon` | `IconName` | One of the admin icon set (`admin/src/components/icons.tsx`). |
| `roles` | `DashboardRole[]` | The roles this widget may appear for (§7). A role outside the list never sees the widget, even if it is in a saved layout. |
| `plugin` | `"edu" \| "market" \| null` | `null` = core widget. A plugin widget renders only while its plugin is `active` for the current site (same strict gate as the P1/P2 nav, `suiteActive` in `App.tsx`). An inactive plugin contributes zero widgets, zero queries. |
| `conditional` | boolean | `false` = the widget renders whenever it is in the layout (showing a real empty state at zero). `true` = the widget renders only when its count is greater than zero (see §4.2). Only `mail-failures` is conditional in v3.0. |

### 2.1 The v3.0 widget set (closed)

| Id | Title | Data source (existing API, no new endpoint) | Roles | Plugin |
|---|---|---|---|---|
| `next-actions` | What needs attention | §5, from the same sources below | all | — |
| `content-queue` | Content queue | `GET /api/posts?status=draft&per_page=5` (list) + `total` | admin, editor, author, contributor, teacher | — |
| `orders` | Orders | `GET /api/commerce/orders?status=pending&per_page=5` + `GET /api/commerce/orders?per_page=1` (total) | admin, shop-manager | market |
| `enrolments-exams` | Enrolments & exams | `GET /api/school/courses?page=1&per_page=20` (sum of `enrolmentCount`) + `GET /api/school/grading-queue` (count) | admin, teacher, student | edu |
| `comments` | Comments awaiting moderation | `GET /api/comments?status=pending&per_page=5` + `total` | admin, editor, shop-manager | — |
| `mail-failures` | Mail queue | `GET /api/mail/queue?status=queued` + `?status=failed` (totals) | admin, shop-manager | — |
| `site-health` | Site health | `GET /api/site-health` (checks) | admin, editor | — |
| `analytics` | Analytics | `GET /api/integrations/analytics/status` (configured? provider?) — configuration state only; WORDLESS has no visitor/traffic numbers, so this widget never shows a count | admin | — |
| `quick-actions` | Quick actions | Links only (Write, Add product, Add exam, Send newsletter), gated by role + plugin (§2.2) | all (actions filtered per role) | — |
| `recent-posts` | Recent posts | `GET /api/posts?per_page=5` | all | — |
| `recent-activity` | Recent activity | `GET /api/activity?per_page=8` | all | — |

No widget may invent a data source. A widget whose source endpoint
fails (network, 403, plugin inactive) is **hidden**, and the failure is
surfaced once in the dashboard alert — never one error per widget, and
never a widget rendered with invented data in place of the failed load.

### 2.2 Quick actions (per role, per plugin)

| Action | Target | Shown when |
|---|---|---|
| Write a post | `#/posts/new` | role in admin, editor, author, contributor, teacher |
| Add product | `#/commerce` | role in admin, editor, shop-manager, AND Market active |
| Add exam | `#/school` | role in admin, editor, teacher, AND Edu active |
| Send newsletter | `#/mail` | role is admin |
| View site | `/` (new tab) | always (every role) |

## 3. Layout model

- **Desktop columns:** 1–4, chosen by the user in customise mode.
  Default `2`. The grid is `.dash-grid` with `.dash-cols-1` … `.dash-cols-4`
  (`admin/src/styles.css`); at ≤ 1024 px, 3–4 columns collapse to 2; at
  ≤ 760 px (phone) every widget becomes a full-width card stacked in
  layout order, per the P1 shell's mobile rules. A widget is never
  narrower than 280 px on desktop.
- **Order:** the layout stores an ordered list of visible widget ids.
  Reorder is move-up / move-down in customise mode (no drag library —
  the dashboard budget has no room for one, and buttons work at 360 px).
- **Add / remove:** customise mode lists every widget the role may see
  that is not currently visible ("Add widget"); each visible widget has
  a Remove button. Removing a widget never deletes data — it only hides
  the card for that user.
- **Reset:** "Reset to role default" restores §7's default for the
  user's role and clears the saved layout.

## 4. Real numbers or nothing (§6 of `01-design-tokens.md`)

### 4.1 Empty states (non-conditional widgets)

When a widget's source loads successfully and the count is zero, the
widget renders a real empty state: the `EmptyState` component, a
one-line honest sentence naming the zero, and a next action that does
the thing (never a link to a dead page). Examples, normative copy:

- `content-queue`: "No drafts yet" — "Write your first post to get the site started." → Write a post.
- `orders`: "No orders yet" — "Orders will appear here when customers buy." → Add a product.
- `enrolments-exams`: "No enrolments yet" — "Enrolments appear when students join a course." → Open School.
- `comments`: "No comments waiting" — "New comments will wait here for moderation."
- `site-health`: "Everything is healthy" — no critical or recommended issues.
- `analytics`: "Analytics is not connected" — "Connect Google Analytics in Integrations to see it here." → Integrations.
- `recent-posts`: "No posts yet" — "Write your first post to get the site started." → Write a post.
- `recent-activity`: "No activity recorded yet" — "Changes to posts, settings and orders will appear here."

A fresh site with no data therefore shows a dashboard of true empty
states, never a fake number. The stat row at the top of the dashboard
(Posts, Comments awaiting moderation, AI approvals waiting, Critical
health issues) shows real totals; `0` there is a real count.

### 4.2 Conditional widgets

`mail-failures` renders **only** when `queued + failed > 0`. Zero failed
mail is good news, not an empty state — the widget is omitted, not
rendered as "0 failures". When it does render it shows the queued and
failed counts with their exact reasons and a link to `#/mail`. A user
who explicitly adds it in customise mode while the count is zero sees
the empty state "No mail waiting to retry".

### 4.3 What a widget must never do

- Show a number from a different site, a cached count from another
  user, or a count the endpoint did not return.
- Show a visitor, revenue, or traffic figure: WORDLESS has no such
  data in v3.0, so no widget claims one.
- Render "—", "N/A", or a spinner as a permanent state. Loading is a
  `Skeleton`; a failed load hides the widget (§2.1).

## 5. What needs attention (urgency sort)

`next-actions` is itself a widget (always first in every role default).
It merges the real queues into one list, sorted by severity, then by
count (largest first) inside a severity:

| Severity | Items (in this order within the severity) |
|---|---|
| `critical` | Critical health issues; failed mail (queue status `failed` > 0) |
| `warn` | AI approvals waiting; comments awaiting moderation; mail queued for retry; orders pending; exams/answers awaiting grading |
| `info` | Drafts to review |

Each item names the exact count and links to the screen that clears
it. The list shows at most 5 items; when there is nothing at all it
shows the all-clear empty state ("Nothing needs you right now") with
a Write action. The previous P1 behaviour (top 3) is superseded by
this 5-item urgency sort — the rule "the most urgent real queues,
each one click away" is unchanged.

## 6. Per-user persistence

- **Stored:** one layout per user: `{ version: 1, columns: 1–4,
  order: WidgetId[], hidden: WidgetId[] }`. Saved per **user**, not
  per site: the same user sees the same layout on every site they
  administer; switching site (the P1 top-bar switcher) never resets
  it.
- **Mechanism (v3.0):** `localStorage`, key
  `wl_dashboard_layout:<userId>` (`admin/src/lib/dashboard.ts`).
  The worker's profile endpoint (`PUT /api/users/:id/profile`) accepts
  only the whitelisted fields in `UpdateProfileInput`
  (`crates/wordless-auth/src/users.rs`) — there is no server-side
  dashboard-layout field in v3.0, so a server round-trip is an open
  item (§9.3), not a silent localStorage-only claim. The dashboard
  says so in customise mode ("Saved for your account in this browser
  for now").
- **Validation on load:** unknown ids are dropped; widgets the role
  may not see are dropped; plugin widgets whose plugin is inactive
  are dropped (they return to the "Add widget" list when the plugin
  activates); a corrupt or unparseable stored value falls back to the
  role default. A role-default widget that is in neither `order` nor
  `hidden` (e.g. a widget added by a later release, or a plugin that
  just activated) is appended at the end, so new widgets appear
  without wiping the user's arrangement.
- **Scope:** layout is per user id, never per device claim — two
  browsers hold two copies until the server field lands (§9.3).

## 7. Per-role dashboards

`DashboardRole = Role | "teacher" | "shop-manager" | "student"`
(`Role` is the five v2 roles in `admin/src/lib/types.ts`).

### 7.1 Defaults (normative)

| Role | Default widgets, in order |
|---|---|
| administrator | next-actions, content-queue, orders, enrolments-exams, comments, mail-failures, site-health, analytics, quick-actions, recent-posts, recent-activity |
| editor | next-actions, content-queue, comments, site-health, quick-actions, recent-posts, recent-activity |
| author | next-actions, content-queue, quick-actions, recent-posts |
| contributor | content-queue, quick-actions, recent-posts |
| subscriber | recent-posts, recent-activity |
| teacher | enrolments-exams, content-queue, quick-actions, recent-posts, recent-activity |
| shop-manager | orders, comments, mail-failures, quick-actions, recent-posts, recent-activity |
| student | enrolments-exams, recent-activity |

A role's default is filtered by §2.1 before render: plugin widgets
drop out when their plugin is inactive (e.g. an admin on a Writer-only
site never sees `orders` or `enrolments-exams`), and conditional
widgets drop out at zero (§4.2).

### 7.2 The teacher / shop-manager gap (recorded, not hidden)

The v3 server has **no `teacher` or `shop-manager` role**:
`Role::from_str` in `crates/wordless-kernel/src/capabilities.rs`
accepts only the five v2 roles, and an unknown `wp_capabilities` key
falls back to `subscriber`. The teacher and shop-manager defaults
above are therefore implemented in the admin registry and covered by
unit tests (`admin/src/lib/dashboard.test.ts`), but **no live login
as a teacher or shop manager is possible until the P3 roles work
lands**. The acceptance script verifies the live part (editor vs
admin dashboards differ; the registry maps teacher → Edu) and records
this as open item §9.1. No test pretends a teacher login happened.

### 7.3 Personal arrangement wins

A user's saved layout always wins over their role default, for that
user only. Changing role (admin action) does not rewrite a saved
layout; the next load re-validates it against the new role (§6) and
drops widgets the new role may not see.

## 8. Shell integration (P1 shell, extended — not rebuilt)

These already exist in the P1 shell and are **verified, not rebuilt**:

- **Site switcher:** top bar, `App.tsx` (`wl_site` + `X-Wordless-Site`
  header). Switching site reloads the admin under the new site; the
  dashboard layout is per user, so it survives the switch (§6).
- **Live site link:** top bar "View site" (`/` in a new tab) and the
  sidebar "View site" link, `App.tsx`.
- **Dashboard themes:** the dashboard theme card (`Dashboard.tsx`)
  and Settings → Appearance → Dashboard themes
  (`DashboardThemes.tsx`), backed by `lib/theme.ts` `saveTheme`
  (`PUT /api/users/:id/profile { theme }`). Per user, not per site;
  role defaults in `ROLE_DEFAULTS`; the one dark theme is `midnight`
  (`data-wl-theme="dark"`). This deliverable keeps that mechanism
  unchanged and verifies it round-trips per user (§10).

What this deliverable **adds** to the shell:

- **Global search (Ctrl+K / top-bar search box):** one box searching
  posts, pages, products, courses and users. There is **no kernel
  search endpoint** in v3.0 (no `/api/search` route; the kernel
  search builder has not landed it), so the search fans out to the
  existing list endpoints (`admin/src/lib/globalSearch.ts`):
  `GET /api/posts?type=post&search=…&per_page=5`,
  `GET /api/posts?type=page&search=…&per_page=5`,
  `GET /api/commerce/products?status=all&page=1` (client-filtered by
  name — first page only, see §9.2),
  `GET /api/school/courses?page=1&per_page=20` (client-filtered by
  title, Edu only),
  `GET /api/users?page=1&per_page=20` (client-filtered, admin only;
  a 403 silently drops the source).
  Each source is independently guarded: one failing source returns no
  results for its kind, never an error for the whole search. Results
  are capped at 20, grouped by kind, and open the edit/list screen
  for the item. A unified `/api/search` endpoint is open item §9.2.

## 9. Open items (not silently deferred)

1. **Teacher / shop-manager roles do not exist server-side** (§7.2).
   Needs P3 roles work (`Role` enum + capabilities + the school/store
   user flows) before a live teacher login test is possible.
2. **No unified search endpoint.** Global search fans out to five
   list endpoints; products/courses/users are client-filtered from
   page 1 only, so a match past the first 20 products is missed. A
   kernel `/api/search` is the fix.
3. **Dashboard layout is localStorage-only** (§6). Needs a worker
   change: a `dashboardLayout` field on `UpdateProfileInput` /
   `UserProfile` (`wl_dashboard_layout` usermeta), after which the
   admin reads the server copy first and the local copy as fallback.
4. **No drag-and-drop reorder.** Move-up / move-down buttons only;
   a drag library was not worth its weight against the 500 KB budget.
5. **Mail failures need a plugin gate decision.** `mail-failures`
   is a core widget (mail is a kernel service), so it shows for admin
   even on sites where no plugin sends mail — it simply stays hidden
   at zero (§4.2).

## 10. Budgets and acceptance

- **Dashboard first load < 500 KB** (transferred, gzip), per
  `01-design-tokens.md` §8. Measured from the production build
  (`bash scripts/build-admin.sh`): `index.html` + entry CSS + entry
  JS (the P2 code-split entry chunk: shell + Login + Dashboard only),
  gzip totals. The P1 measurement was 163,183 B gzip; this
  deliverable must not push it over 500,000 B. Measured numbers live
  in `docs/v3/DASHBOARD-COMPLETION.md`.
- **Acceptance script:** `scripts/acceptance-dashboard.sh` (runs
  `wrangler dev --local`, seeds an admin + an editor, checks the
  fresh-site totals, the theme PUT/GET round-trip per user, the
  plugin-gate behaviour on a fresh site, the global-search source
  endpoints, the built-bundle weight and the dashboard strings, and
  the vitest suite). Live-browser assertions (rearrange → reload →
  layout persists; theme switch persists in the UI) are localStorage
  behaviour covered by `dashboard.test.ts` plus the theme API
  round-trip; a real-browser pass is still an open manual check.
- **Tests that must stay green:** `cargo test --workspace --lib`,
  `npm test` (admin vitest, incl. `dashboard.test.ts`),
  `npm run test:golden`.

## 11. What "fails" means

| Failure | Visible as |
|---|---|
| A widget shows a number the API did not return | Contract violation; golden-test string scan / review gate |
| A plugin widget renders while its plugin is inactive | Suite-gate failure; the widget must be hidden |
| A saved layout with unknown/corrupt ids crashes the dashboard | Fallback to the role default; the dashboard always renders |
| A data source fails | Its widget is hidden; one alert names the failure |
| A theme choice does not survive reload | `saveTheme` reports `persisted: "local"`; the dashboard says so, never claims a server save |
| The dashboard first load exceeds 500 KB gzip | Budget failure; the acceptance script exits non-zero |
