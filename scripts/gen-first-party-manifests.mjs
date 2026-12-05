// WORDLESS v3 P2 — first-party plugin manifest generator.
//
// Generates plugins/<slug>/wordless.json for the eight first-party
// plugins from the actual source of truth, so the manifests cannot
// drift from the code:
//
//   routes     — parsed out of crates/wordless-worker/src/routes_proxy.rs
//                (SOCIAL/WOO/SCHOOL/SEO tables) plus the verified
//                commerce + shop route lists from routes_p3.rs
//                (extracted 2026-12-04; see the COMMERCE_ROUTES and
//                SHOP_ROUTES tables below), plus the Newsletter /
//                Forms / Events route lists from
//                crates/wordless-worker/src/routes_newplugins.rs
//                (new-plugins builder #1 — kept as literal tables
//                here; update both places when a route changes).
//   migrations — CREATE TABLE / CREATE INDEX / ALTER TABLE ADD COLUMN
//                statements extracted verbatim from migrations/*.sql
//                for exactly the tables the plugin owns (contract
//                02-plugin-manifest.md §3.2). CREATE TABLE is
//                normalised to IF NOT EXISTS so re-running a manifest
//                migration on an install the global chain already
//                migrated is a no-op; the lifecycle additionally
//                tolerates "duplicate column" on ALTERs.
//
// Regenerate with: node scripts/gen-first-party-manifests.mjs
// Then run: cargo test -p wordless-extensions (validates every
// generated manifest against the contract) and
// npm run test:golden (validates them again in Node).
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");

// ---------------------------------------------------------------- routes

function parseProxyTable(src, name) {
  const m = src.match(new RegExp(`const ${name}: &\\[ProxyRoute\\] = &\\[([\\s\\S]*?)\\];`));
  if (!m) throw new Error(`proxy table ${name} not found`);
  const rows = [];
  const re = /\(\s*"([A-Z]+)",\s*"([^"]+)",\s*(true|false),\s*(None|Some\("([^"]+)"\))\s*,?\s*\)/g;
  let mm;
  while ((mm = re.exec(m[1])) !== null) {
    rows.push({ method: mm[1], path: mm[2], auth: mm[3] === "true", cap: mm[5] ?? null });
  }
  return rows;
}

const proxySrc = readFileSync(join(ROOT, "crates/wordless-worker/src/routes_proxy.rs"), "utf8");
const SOCIAL = parseProxyTable(proxySrc, "SOCIAL_ROUTES");
const WOO = parseProxyTable(proxySrc, "WOO_ROUTES");
const SCHOOL = parseProxyTable(proxySrc, "SCHOOL_ROUTES");
const SEO = parseProxyTable(proxySrc, "SEO_ROUTES");

// Verified by extraction from routes_p3.rs lines 816-1223 (commerce)
// and 1574-2144 (shop) on 2026-12-04. Keep in sync by re-extracting
// if those sections change; the golden manifest test lists the counts.
const COMMERCE_ROUTES = [
  ["GET", "/api/commerce/products", null],
  ["POST", "/api/commerce/products", "manage_options"],
  ["GET", "/api/commerce/products/:id", null],
  ["PUT", "/api/commerce/products/:id", "manage_options"],
  ["DELETE", "/api/commerce/products/:id", "manage_options"],
  ["GET", "/api/commerce/cart", null],
  ["POST", "/api/commerce/cart", null],
  ["PUT", "/api/commerce/cart", null],
  ["DELETE", "/api/commerce/cart", null],
  ["POST", "/api/commerce/checkout", null],
  ["GET", "/api/commerce/orders", "manage_options"],
  ["GET", "/api/commerce/orders/:id", "manage_options"],
  ["POST", "/api/commerce/orders/:id/transition", "manage_options"],
  ["GET", "/api/commerce/payments/providers", "manage_options"],
  ["GET", "/api/commerce/payments/selected", "manage_options"],
  ["POST", "/api/commerce/payments/select", "manage_options"],
  ["GET", "/api/commerce/webhooks/log", "manage_options"],
  ["POST", "/api/commerce/webhooks/:provider", null],
];
const SHOP_ROUTES = [
  ["GET", "/shop", null],
  ["GET", "/shop/cart", null],
  ["GET", "/shop/checkout/test", null],
  ["GET", "/shop/checkout/success", null],
  ["GET", "/shop/checkout/cancelled", null],
  ["GET", "/shop/category/:slug", null],
  ["GET", "/shop/account", null],
  ["GET", "/shop/account/orders/:id", null],
  ["GET", "/shop/vendor", null],
  ["GET", "/shop/:slug", null],
  ["POST", "/shop/cart/add", null],
  ["POST", "/shop/cart/remove", null],
  ["POST", "/shop/cart/quantity", null],
  ["POST", "/shop/checkout", null],
  ["POST", "/shop/checkout/test", null],
];

// New-plugins builder #1 — literal route tables, kept in sync with
// crates/wordless-worker/src/routes_newplugins.rs by hand (the
// first_party.rs count test fails the build if they drift).
// [method, path, capability-or-null, handler] — null = public;
// handler is the Rust function name in routes_newplugins.rs.
const NEWSLETTER_ROUTES = [
  ["GET", "/api/newsletter/lists", "manage_options", "newsletter_list_lists"],
  ["POST", "/api/newsletter/lists", "manage_options", "newsletter_create_list"],
  ["GET", "/api/newsletter/lists/:id", "manage_options", "newsletter_get_list"],
  ["PUT", "/api/newsletter/lists/:id", "manage_options", "newsletter_update_list"],
  ["DELETE", "/api/newsletter/lists/:id", "manage_options", "newsletter_delete_list"],
  ["GET", "/api/newsletter/lists/:id/subscribers", "manage_options", "newsletter_list_subscribers"],
  ["GET", "/api/newsletter/stats", "manage_options", "newsletter_stats"],
  ["GET", "/api/newsletter/campaigns", "manage_options", "newsletter_list_campaigns"],
  ["POST", "/api/newsletter/campaigns", "manage_options", "newsletter_create_campaign"],
  ["POST", "/api/newsletter/campaigns/:id/send", "manage_options", "newsletter_send_campaign"],
  ["GET", "/api/newsletter/series", "manage_options", "newsletter_list_series"],
  ["POST", "/api/newsletter/series", "manage_options", "newsletter_create_series"],
  ["POST", "/api/newsletter/series/:id/steps", "manage_options", "newsletter_add_series_step"],
  ["POST", "/api/newsletter/series/process-due", "manage_options", "newsletter_process_due_series"],
  ["POST", "/api/newsletter/subscribe", null, "newsletter_subscribe"],
  ["GET", "/newsletter/subscribe", null, "newsletter_subscribe_page"],
  ["GET", "/newsletter/confirm", null, "newsletter_confirm"],
  ["GET", "/newsletter/unsubscribe", null, "newsletter_unsubscribe"],
  ["GET", "/newsletter/track/open", null, "newsletter_track_open"],
  ["GET", "/newsletter/track/click", null, "newsletter_track_click"],
];
const FORMS_ROUTES = [
  ["GET", "/api/forms/", "manage_options", "forms_list"],
  ["POST", "/api/forms/", "manage_options", "forms_create"],
  ["GET", "/api/forms/:id", "manage_options", "forms_get"],
  ["PUT", "/api/forms/:id", "manage_options", "forms_update"],
  ["DELETE", "/api/forms/:id", "manage_options", "forms_delete"],
  ["GET", "/api/forms/:id/entries", "manage_options", "forms_list_entries"],
  ["GET", "/api/forms/:id/entries.csv", "manage_options", "forms_export_csv"],
  ["DELETE", "/api/forms/entries/:entry_id", "manage_options", "forms_delete_entry"],
  ["GET", "/forms/:slug", null, "forms_public_page"],
  ["GET", "/api/forms/:slug/challenge", null, "forms_challenge"],
  ["POST", "/api/forms/:slug/submit", null, "forms_submit"],
];
const EVENTS_ROUTES = [
  ["GET", "/api/events/", "manage_options", "events_list"],
  ["POST", "/api/events/", "manage_options", "events_create"],
  ["GET", "/api/events/:id", "manage_options", "events_get"],
  ["PUT", "/api/events/:id", "manage_options", "events_update"],
  ["DELETE", "/api/events/:id", "manage_options", "events_delete"],
  ["GET", "/api/events/:id/slots", "manage_options", "events_list_slots"],
  ["POST", "/api/events/:id/slots", "manage_options", "events_create_slot"],
  ["DELETE", "/api/events/slots/:slot_id", "manage_options", "events_delete_slot"],
  ["GET", "/api/events/:id/bookings", "manage_options", "events_list_bookings"],
  ["POST", "/api/events/:id/remind", "manage_options", "events_remind"],
  ["POST", "/api/events/bookings/:id/cancel", "manage_options", "events_cancel_booking"],
  ["GET", "/events/", null, "events_public_list"],
  ["GET", "/events/:slug", null, "events_public_page"],
  ["POST", "/api/events/:slug/book", null, "events_book"],
];

// Polls — literal route table, kept in sync with
// crates/wordless-worker/src/routes_polls.rs by hand (the
// first_party.rs count test fails the build if they drift).
// [method, path, capability-or-null, handler] — null = public;
// handler is the Rust function name in routes_polls.rs.
const POLLS_ROUTES = [
  ["GET", "/api/polls/", "manage_options", "polls_list"],
  ["POST", "/api/polls/", "manage_options", "polls_create"],
  ["GET", "/api/polls/:id", "manage_options", "polls_get"],
  ["PUT", "/api/polls/:id", "manage_options", "polls_update"],
  ["DELETE", "/api/polls/:id", "manage_options", "polls_delete"],
  ["GET", "/api/polls/:id/results", "manage_options", "polls_results"],
  ["GET", "/api/polls/:id/results.csv", "manage_options", "polls_export_csv"],
  ["POST", "/api/polls/:id/close", "manage_options", "polls_close"],
  ["POST", "/api/polls/:id/reopen", "manage_options", "polls_reopen"],
  ["GET", "/api/polls/:id/public", null, "polls_public_get"],
  ["POST", "/api/polls/:id/vote", null, "polls_vote"],
];

function toLiteralRouteEntries(rows) {
  return rows.map(([method, path, cap, handler]) => ({
    method, path, handler, auth: cap ?? "public",
  }));
}

function toRouteEntries(rows, handler) {
  return rows.map((r) => ({
    method: r.method,
    path: r.path,
    handler,
    auth: r.cap ?? (r.auth ? "read" : "public"),
  }));
}

// ---------------------------------------------------------------- DDL

// Split a migration file into statements: strip `--` comment lines
// from the whole file FIRST (a comment can contain a `;`, which
// must not split a statement), then split on `;`.
function statementsOf(file) {
  const sql = readFileSync(join(ROOT, "migrations", file), "utf8");
  const noComments = sql
    .split("\n")
    .filter((line) => !line.trim().startsWith("--"))
    .join("\n");
  return noComments
    .split(";")
    .map((s) => s.trim())
    .filter((s) => s.length > 0)
    .map((s) => s + ";");
}

const MIGRATIONS = [
  "0002_m2.sql", "0007_m7.sql", "0008_m8.sql", "0013_p7.sql",
  "0014_p8.sql", "0015_p9.sql", "0016_p10.sql", "0018_p12.sql",
  "0021_newsletter.sql", "0022_forms.sql", "0023_events.sql",
  "0028_p3_edu.sql", "0030_polls.sql",
];
const ALL_STMTS = MIGRATIONS.flatMap((f) => statementsOf(f));

function createTableSql(table) {
  // The 0018 rebuild of wl_404_log is the live form; use it (the
  // 0007 form has the old single-column PK).
  if (table === "wl_404_log") {
    const stmt = ALL_STMTS.find((s) => s.includes("CREATE TABLE wl_404_log_new"));
    if (!stmt) throw new Error("wl_404_log rebuild not found in 0018");
    return stmt.replace("wl_404_log_new", "wl_404_log");
  }
  const stmt = ALL_STMTS.find((s) => {
    const m = s.match(/CREATE TABLE (?:IF NOT EXISTS )?(\w+)/);
    return m && m[1] === table;
  });
  if (!stmt) throw new Error(`CREATE TABLE for ${table} not found`);
  return stmt.replace(/CREATE TABLE (?:IF NOT EXISTS )?(\w+)/, "CREATE TABLE IF NOT EXISTS $1");
}

function relatedSql(table) {
  // ALTER TABLE ADD COLUMN + CREATE INDEX statements touching this table.
  return ALL_STMTS.filter((s) => {
    if (/^CREATE TABLE/.test(s)) return false;
    if (/^ALTER TABLE (\w+)/.test(s)) return s.match(/^ALTER TABLE (\w+)/)[1] === table;
    if (/^CREATE (UNIQUE )?INDEX/.test(s)) return s.includes(`ON ${table} `) || s.includes(`ON ${table}(`);
    return false;
  });
}

function migrationSql(tables) {
  const parts = [];
  for (const t of tables) {
    parts.push(createTableSql(t));
    parts.push(...relatedSql(t));
  }
  return parts.join("\n");
}

// ---------------------------------------------------------------- manifests

const COMMON = {
  version: "1.0.0",
  author: "Wordless",
  authorUrl: "https://wordless.site",
  requiredKernel: "^3.0.0",
  contractVersion: "3.0.0",
  license: "proprietary",
  requiresPlugins: [],
  conflictsWith: [],
  networkHosts: [],
  scheduledJobs: [],
  settings: [],
};

// NOTE on tables: the v2 plugin tables are network-wide (P12 limit —
// the sub-worker tables are NOT site-scoped), so every table is
// declared with scope "network". Per-site row isolation for plugin
// tables is P3 work; activation in P2 gates routes/nav/code, and an
// inactive plugin makes zero queries to these tables.
// NOTE on wl_woo_products: the P0 contract §3.2 lists it, but P8
// extended wl_products instead — the table was never created. The
// manifest lists the tables that actually exist (wl_woo_product_terms
// among them); see docs/v3/P2-COMPLETION.md.
const PLUGINS = [
  {
    slug: "writer",
    name: "Writer Studio",
    description: "The Word-style writer: posts, pages, media and revisions. Ships with the kernel and is active on every site.",
    capabilities: ["posts.read", "posts.write.draft", "media.read", "hooks.register", "options.read"],
    tables: [],
    routes: [],
    menu: [],
    templates: [],
    dashboard: null,
    migrationTables: [],
  },
  {
    slug: "edu",
    name: "Edu",
    description: "School portal: admissions, students and class arms, academics, attendance, CBT exams with practice mode, broadsheets and report cards with a parent PIN checker, fees with server-side verified payments and receipts, staff and parent accounts, notices.",
    capabilities: ["posts.read", "media.read", "options.read", "options.write", "hooks.register", "users.read", "mail.send"],
    tables: [
      "wl_courses", "wl_lessons", "wl_enrolments", "wl_lesson_progress",
      "wl_question_banks", "wl_questions", "wl_exams", "wl_exam_attempts",
      "wl_exam_answers", "wl_results", "wl_certificates",
      "wl_edu_class_arms", "wl_edu_subjects", "wl_edu_schemes", "wl_edu_timetables",
      "wl_edu_assignments", "wl_edu_lesson_notes", "wl_edu_applications", "wl_edu_students",
      "wl_edu_attendance", "wl_edu_staff", "wl_edu_parent_links", "wl_edu_notices",
      "wl_edu_fee_schedules", "wl_edu_fee_payments", "wl_edu_result_pins", "wl_edu_report_cards",
    ],
    routes: toRouteEntries(SCHOOL, "proxy_school"),
    menu: [{ label: "School", path: "/admin/#/school", section: "School", capability: "edit_posts", icon: "book" }],
    templates: ["course", "exam"],
    dashboard: { section: "School", widgets: ["enrolments-exams"] },
    migrationTables: [
      "wl_courses", "wl_lessons", "wl_enrolments", "wl_lesson_progress",
      "wl_question_banks", "wl_questions", "wl_exams", "wl_exam_attempts",
      "wl_exam_answers", "wl_results", "wl_certificates",
      "wl_edu_class_arms", "wl_edu_subjects", "wl_edu_schemes", "wl_edu_timetables",
      "wl_edu_assignments", "wl_edu_lesson_notes", "wl_edu_applications", "wl_edu_students",
      "wl_edu_attendance", "wl_edu_staff", "wl_edu_parent_links", "wl_edu_notices",
      "wl_edu_fee_schedules", "wl_edu_fee_payments", "wl_edu_result_pins", "wl_edu_report_cards",
    ],
    mailTemplates: ["edu.admission-letter", "edu.exam-invite", "edu.result-released", "edu.fee-receipt", "edu.attendance-notice"],
  },
  {
    slug: "market",
    name: "Market",
    description: "Store: products, cart, checkout, orders, coupons and payment verification.",
    capabilities: ["posts.read", "media.read", "options.read", "options.write", "hooks.register", "users.read", "mail.send"],
    tables: [
      "wl_products", "wl_orders", "wl_order_items", "wl_carts",
      "wl_woo_attributes", "wl_woo_variations", "wl_woo_product_terms",
      "wl_woo_coupons", "wl_woo_tax_rates", "wl_woo_shipping_zones",
      "wl_woo_shipping_methods", "wl_woo_customers",
    ],
    routes: [
      ...toRouteEntries(WOO, "proxy_woo"),
      ...COMMERCE_ROUTES.map(([method, path, cap]) => ({ method, path, handler: "commerce", auth: cap ?? "public" })),
      ...SHOP_ROUTES.map(([method, path]) => ({ method, path, handler: "shop", auth: "public" })),
    ],
    menu: [{ label: "Store", path: "/admin/#/commerce", section: "Store", capability: "manage_options", icon: "commerce" }],
    templates: ["product"],
    // P4: the `orders` widget already rendered from the pending +
    // latest orders (admin registry, plugin-gated on market); the
    // manifest now declares it, like edu declares enrolments-exams.
    dashboard: { section: "Store", widgets: ["orders"] },
    migrationTables: [
      "wl_products", "wl_orders", "wl_order_items", "wl_carts",
      "wl_woo_attributes", "wl_woo_variations", "wl_woo_product_terms",
      "wl_woo_coupons", "wl_woo_tax_rates", "wl_woo_shipping_zones",
      "wl_woo_shipping_methods", "wl_woo_customers",
    ],
    // P4: only the templates Market actually sends. order-confirmation
    // on paid (webhook + admin transition), shipping on paid →
    // fulfilled. payment-received has no distinct trigger without
    // double-mailing the paid order, and refund has no refund flow
    // (no refunded status) — both are planned, not declared.
    mailTemplates: ["market.order-confirmation", "market.shipping"],
  },
  {
    slug: "socio",
    name: "Socio",
    description: "Community: profiles, friends, activity feed, groups and messages.",
    capabilities: ["posts.read", "media.read", "options.read", "hooks.register", "users.read", "users.write", "mail.send"],
    tables: [
      "wl_social_profiles", "wl_friendships", "wl_activity_items",
      "wl_activity_likes", "wl_groups", "wl_group_members",
      "wl_message_threads", "wl_thread_participants", "wl_messages",
      "wl_notifications",
    ],
    routes: toRouteEntries(SOCIAL, "proxy_social"),
    menu: [{ label: "Community", path: "/admin/#/social", section: "Community", capability: "edit_posts", icon: "users" }],
    templates: ["profile"],
    // P4: the `community` widget (members / posts / groups /
    // messages from GET /api/social/dashboard) — same pattern as
    // edu's enrolments-exams.
    dashboard: { section: "Community", widgets: ["community"] },
    migrationTables: [
      "wl_social_profiles", "wl_friendships", "wl_activity_items",
      "wl_activity_likes", "wl_groups", "wl_group_members",
      "wl_message_threads", "wl_thread_participants", "wl_messages",
      "wl_notifications",
    ],
    // P4: only the templates Socio actually sends through the kernel
    // mail service. welcome has no clean join event (profiles are
    // created lazily on first read) and comment-reply has no trigger
    // (activity has no comments) — both are planned, not declared.
    mailTemplates: ["socio.friend-request", "socio.new-message", "socio.group-invite"],
  },
  {
    slug: "seo",
    name: "SEO",
    description: "Search: meta and schema, sitemaps, redirects, 404 log and audit runs.",
    capabilities: ["posts.read", "options.read", "options.write", "hooks.register"],
    tables: ["wl_seo_audit_runs", "wl_redirects", "wl_404_log"],
    routes: toRouteEntries(SEO, "proxy_seo"),
    menu: [{ label: "SEO", path: "/admin/#/seo", section: "Content", capability: "edit_posts", icon: "seo" }],
    templates: [],
    dashboard: { section: "SEO", widgets: [] },
    migrationTables: ["wl_seo_audit_runs", "wl_redirects", "wl_404_log"],
  },
  {
    slug: "newsletter",
    name: "Newsletter",
    description: "Mailing lists, double opt-in subscribers, campaigns and a welcome series — sent through the kernel mail service, with privacy-first aggregate open/click counts.",
    capabilities: ["options.read", "hooks.register", "mail.send"],
    tables: [
      "wl_newsletter_lists", "wl_newsletter_subscribers", "wl_newsletter_campaigns",
      "wl_newsletter_opens", "wl_newsletter_clicks", "wl_newsletter_series",
      "wl_newsletter_series_steps", "wl_newsletter_series_sends",
    ],
    routes: toLiteralRouteEntries(NEWSLETTER_ROUTES),
    menu: [{ label: "Newsletter", path: "/admin/#/newsletter", section: "Plugins", capability: "manage_options", icon: "mail" }],
    templates: ["newsletter"],
    dashboard: { section: "Newsletter", widgets: [] },
    migrationTables: [
      "wl_newsletter_lists", "wl_newsletter_subscribers", "wl_newsletter_campaigns",
      "wl_newsletter_opens", "wl_newsletter_clicks", "wl_newsletter_series",
      "wl_newsletter_series_steps", "wl_newsletter_series_sends",
    ],
    scope: "site",
    mailTemplates: ["newsletter.confirm-subscription", "newsletter.welcome", "newsletter.campaign"],
  },
  {
    slug: "forms",
    name: "Forms",
    description: "Form builder: contact, admission, order and survey forms with entries, email notification and CSV export. Spam protection is a honeypot, rate limit and simple challenge — no paid captcha.",
    capabilities: ["hooks.register", "mail.send"],
    tables: ["wl_forms_definitions", "wl_forms_entries", "wl_forms_challenges", "wl_forms_rate_limits"],
    routes: toLiteralRouteEntries(FORMS_ROUTES),
    menu: [{ label: "Forms", path: "/admin/#/forms", section: "Plugins", capability: "manage_options", icon: "fileText" }],
    templates: ["form"],
    dashboard: { section: "Forms", widgets: [] },
    migrationTables: ["wl_forms_definitions", "wl_forms_entries", "wl_forms_challenges", "wl_forms_rate_limits"],
    scope: "site",
    mailTemplates: ["forms.notification"],
  },
  {
    slug: "events",
    name: "Events",
    description: "Events with dates, venues and tickets; bookings and appointments with calendar slots, capacity limits and reminder mails.",
    capabilities: ["hooks.register", "mail.send"],
    tables: ["wl_events_calendar", "wl_events_slots", "wl_events_bookings"],
    routes: toLiteralRouteEntries(EVENTS_ROUTES),
    menu: [{ label: "Events", path: "/admin/#/events", section: "Plugins", capability: "manage_options", icon: "calendar" }],
    templates: ["event"],
    dashboard: { section: "Events", widgets: [] },
    migrationTables: ["wl_events_calendar", "wl_events_slots", "wl_events_bookings"],
    scope: "site",
    mailTemplates: ["events.booking-confirmation", "events.reminder"],
  },
  {
    slug: "polls",
    name: "Polls",
    description: "Ask visitors one question with a few answers, take one vote each, and show live results. A poll drops into any page, post or widget area — Builder element, Writer block, Layout gadget, or [poll id=\"12\"] shortcode.",
    capabilities: ["users.read"],
    tables: ["wl_polls_polls", "wl_polls_options", "wl_polls_votes", "wl_polls_results_cache", "wl_polls_rate_limits"],
    routes: toLiteralRouteEntries(POLLS_ROUTES),
    menu: [{ label: "Polls", path: "/admin/#/polls", section: "Plugins", capability: "manage_options", icon: "chart" }],
    templates: [],
    dashboard: { section: "Polls", widgets: [] },
    migrationTables: ["wl_polls_polls", "wl_polls_options", "wl_polls_votes", "wl_polls_results_cache", "wl_polls_rate_limits"],
    scope: "site",
  },
];

for (const p of PLUGINS) {
  const tables = p.tables.map((name) => ({ name, purpose: `Data for the ${p.name} plugin`, scope: p.scope ?? "network" }));
  const migrations = p.migrationTables.length > 0
    ? [{ version: "1.0.0", sql: migrationSql(p.migrationTables) }]
    : [];
  const manifest = {
    slug: p.slug,
    name: p.name,
    version: COMMON.version,
    author: COMMON.author,
    authorUrl: COMMON.authorUrl,
    description: p.description,
    requiredKernel: COMMON.requiredKernel,
    contractVersion: COMMON.contractVersion,
    license: COMMON.license,
    capabilities: p.capabilities,
    tables,
    routes: p.routes,
    menu: p.menu,
    templates: p.templates,
    requiresPlugins: COMMON.requiresPlugins,
    conflictsWith: COMMON.conflictsWith,
    networkHosts: COMMON.networkHosts,
    scheduledJobs: COMMON.scheduledJobs,
    migrations,
    dashboard: p.dashboard,
    settings: COMMON.settings,
    ...(p.mailTemplates ? { mailTemplates: p.mailTemplates } : {}),
  };
  const dir = join(ROOT, "plugins", p.slug);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, "wordless.json"), JSON.stringify(manifest, null, 2) + "\n");
  console.log(`${p.slug}: ${p.routes.length} routes, ${p.tables.length} tables, ${migrations.length} migration(s)`);
}
