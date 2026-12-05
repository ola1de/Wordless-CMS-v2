/**
 * Admin navigation — the single source of truth for the sidebar, the
 * phone sheet and the command palette. Labels are plain words a site
 * owner would use (no "capability matrix", no "conversion"), every
 * item has its own icon, and each item carries a one-line hint that
 * says what it is for — so "All sites" and "Domains" never sit next
 * to each other unexplained again.
 *
 * The suite gate stays strict: a page whose plugin is not active
 * renders no queries and its route stays gated (see App.tsx). What
 * changed is the sidebar no longer hides the fact — once the plugin
 * list has loaded, an inactive suite's item shows greyed with an
 * "Inactive" tag that points at Plugins. While the list is still
 * loading, the suites stay hidden (fail closed).
 */
import type { IconName } from "../components/icons";
import type { V3Plugin } from "./types";

export type Suite = "school" | "store" | "community" | "seo" | "newsletter" | "forms" | "events" | "polls" | "membership" | "analytics" | "ads";

export interface NavItem {
  hash: string;
  label: string;
  icon: IconName;
  group: string;
  suite?: Suite;
  /** One plain line saying what this page is for. */
  hint?: string;
}

export const NAV: NavItem[] = [
  { hash: "#/dashboard", label: "Dashboard", icon: "dashboard", group: "Content", hint: "Today at a glance" },
  { hash: "#/posts", label: "Posts", icon: "posts", group: "Content", hint: "Blog posts" },
  { hash: "#/pages", label: "Pages", icon: "pages", group: "Content", hint: "Standalone pages" },
  { hash: "#/builder", label: "Builder", icon: "layout", group: "Content", hint: "Drag-and-drop page builder" },
  { hash: "#/media", label: "Media", icon: "media", group: "Content", hint: "Images, video and files" },
  { hash: "#/files", label: "Files", icon: "file", group: "Content", hint: "Browse every uploaded file" },
  { hash: "#/terms", label: "Categories & Tags", icon: "terms", group: "Content", hint: "Organise posts into topics" },
  { hash: "#/comments", label: "Comments", icon: "comments", group: "Content", hint: "Read and reply to comments" },
  { hash: "#/menus", label: "Menus", icon: "menus", group: "Content", hint: "The links in your site's menus" },
  { hash: "#/ai", label: "AI assistant", icon: "ai", group: "Content", hint: "Let the AI draft, outline and check content" },
  { hash: "#/seo", label: "SEO", icon: "seo", group: "Content", suite: "seo", hint: "How your site shows up in search" },
  { hash: "#/studio", label: "Content planner", icon: "studio", group: "Content", hint: "Calendar, templates and ideas for what to publish next" },
  { hash: "#/themes", label: "Themes", icon: "themes", group: "Appearance", hint: "How your site looks" },
  { hash: "#/plugins", label: "Plugins", icon: "package", group: "Plugins", hint: "Add or remove features" },
  { hash: "#/capability-matrix", label: "Compatibility", icon: "table", group: "Plugins", hint: "Which themes work with which plugins" },
  { hash: "#/integrations", label: "Integrations", icon: "integrations", group: "Plugins", hint: "Connect other services" },
  { hash: "#/school", label: "School", icon: "book", group: "School", suite: "school", hint: "Courses, students and exams" },
  { hash: "#/commerce", label: "Store", icon: "commerce", group: "Store", suite: "store", hint: "Products and orders" },
  { hash: "#/social", label: "Community", icon: "message", group: "Community", suite: "community", hint: "Groups, members and discussion" },
  { hash: "#/newsletter", label: "Newsletter", icon: "send", group: "Plugins", suite: "newsletter", hint: "Email your subscribers" },
  { hash: "#/forms", label: "Forms", icon: "fileText", group: "Plugins", suite: "forms", hint: "Forms visitors fill in" },
  { hash: "#/events", label: "Events", icon: "calendar", group: "Plugins", suite: "events", hint: "Events and bookings" },
  { hash: "#/polls", label: "Polls", icon: "clipboardCheck", group: "Plugins", suite: "polls", hint: "Ask one question, count the votes" },
  { hash: "#/membership", label: "Membership", icon: "key", group: "Plugins", suite: "membership", hint: "Paid plans and who can see what" },
  { hash: "#/analytics", label: "Analytics", icon: "chart", group: "Plugins", suite: "analytics", hint: "Visits and popular pages" },
  { hash: "#/ads", label: "Ads", icon: "priceTag", group: "Plugins", suite: "ads", hint: "AdSense and other ads, where they show" },
  { hash: "#/notifications", label: "Notifications", icon: "bell", group: "Settings", hint: "Messages from your site" },
  { hash: "#/users", label: "Users", icon: "users", group: "Settings", hint: "People who can sign in" },
  { hash: "#/settings", label: "Settings", icon: "settings", group: "Settings", hint: "Site name, language and basics" },
  { hash: "#/domains", label: "Domains", icon: "globe", group: "Settings", hint: "This site's addresses — its subdomain and custom domains" },
  { hash: "#/mail", label: "Mail", icon: "mail", group: "Settings", hint: "Email your site sends" },
  { hash: "#/sites", label: "All sites", icon: "layers", group: "Settings", hint: "Every site on this network" },
  { hash: "#/health", label: "Site health", icon: "health", group: "Settings", hint: "Checks that catch problems early" },
  { hash: "#/activity", label: "Activity", icon: "activity", group: "Settings", hint: "Who did what, and when" },
  { hash: "#/conversion", label: "Convert PHP code", icon: "conversion", group: "Settings", hint: "Turn a WordPress plugin or theme file into Wordless code" },
  { hash: "#/security", label: "Security", icon: "security", group: "Settings", hint: "Sign-in protection and lockouts" },
  { hash: "#/backup", label: "Backup", icon: "backup", group: "Settings", hint: "Save a copy, restore one" },
  { hash: "#/import", label: "Import", icon: "import", group: "Settings", hint: "Bring content in from somewhere else" },
];

export const NAV_GROUP_ORDER = ["Content", "Appearance", "Plugins", "School", "Store", "Community", "Settings"];

export const SUITE_PLUGIN: Record<Suite, string> = {
  school: "edu",
  store: "market",
  community: "socio",
  seo: "seo",
  newsletter: "newsletter",
  forms: "forms",
  events: "events",
  polls: "polls",
  membership: "membership",
  analytics: "analytics",
  ads: "ads",
};

export function suiteActive(suite: Suite, plugins: V3Plugin[] | null): boolean {
  if (plugins === null) return false;
  return plugins.find((p) => p.slug === SUITE_PLUGIN[suite])?.status === "active";
}

export interface NavGroup {
  group: string;
  /** Items the owner can open. */
  items: NavItem[];
  /** Suite items whose plugin is not active (only once the plugin
   *  list has loaded — while it loads, these stay hidden). */
  inactive: NavItem[];
}

/** Split NAV into its groups for the current plugin state. Groups
 *  with nothing to show — neither open nor inactive items — are left
 *  out, so a site with no suites active shows no empty School /
 *  Store / Community headings while the list is still loading. */
export function navGroups(plugins: V3Plugin[] | null, aiOff: boolean): NavGroup[] {
  const out: NavGroup[] = [];
  for (const group of NAV_GROUP_ORDER) {
    const items: NavItem[] = [];
    const inactive: NavItem[] = [];
    for (const item of NAV) {
      if (item.group !== group) continue;
      if (item.hash === "#/ai" && aiOff) continue;
      if (item.suite === undefined) {
        items.push(item);
      } else if (suiteActive(item.suite, plugins)) {
        items.push(item);
      } else if (plugins !== null) {
        inactive.push(item);
      }
    }
    if (items.length > 0 || inactive.length > 0) out.push({ group, items, inactive });
  }
  return out;
}

/* ------------------------------------------------------------------ */
/* Often used — visit counts kept in this browser, nothing sent home.  */
/* ------------------------------------------------------------------ */

const VISITS_KEY = "wl_nav_visits";
const MAX_STORED = 20;

export function readVisitCounts(): Record<string, number> {
  try {
    const raw = window.localStorage.getItem(VISITS_KEY);
    if (raw === null) return {};
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null) return {};
    const out: Record<string, number> = {};
    for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
      if (typeof v === "number" && Number.isFinite(v) && v > 0) out[k] = v;
    }
    return out;
  } catch {
    return {};
  }
}

/** The `limit` most-visited nav items, most visited first. Only
 *  hashes that are real nav items count — a half-typed URL never
 *  shows up in the list. */
export function topFrequent(counts: Record<string, number>, limit = 4): NavItem[] {
  const known = new Map(NAV.map((item) => [item.hash, item]));
  return Object.entries(counts)
    .filter(([hash, n]) => known.has(hash) && n > 0)
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
    .slice(0, limit)
    .map(([hash]) => known.get(hash) as NavItem);
}

export function recordVisit(hash: string): void {
  if (!NAV.some((item) => item.hash === hash)) return;
  try {
    const counts = readVisitCounts();
    counts[hash] = (counts[hash] ?? 0) + 1;
    const trimmed = Object.entries(counts)
      .sort((a, b) => b[1] - a[1])
      .slice(0, MAX_STORED);
    window.localStorage.setItem(VISITS_KEY, JSON.stringify(Object.fromEntries(trimmed)));
  } catch {
    // Private mode etc. — the list just stays empty this session.
  }
}
