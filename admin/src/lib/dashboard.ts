/**
 * Advanced Dashboard — widget registry, per-role defaults, layout
 * persistence, and the urgency sort (docs/v3/08-dashboard-contract.md).
 *
 * Pure logic, no React, no network: the Dashboard page fetches the
 * data and hands it to the functions here. Every rule in the contract
 * that can be tested without a browser is tested in dashboard.test.ts.
 *
 * Roles: the five v2 roles plus `teacher` (lib/types.ts), and the
 * future roles "shop-manager" / "student". `teacher` exists
 * server-side since P3 Edu (Role::Teacher in wordless-kernel);
 * shop-manager and student do not yet — the registry maps them so
 * the day those roles land, the dashboards are already defined.
 */
import type {
  ActivityItem,
  AnalyticsStatus,
  CommunityDashboardStats,
  HealthCheck,
  Order,
  Post,
  Role,
  SchoolCourse,
  SchoolDashboardStats,
  WpComment,
} from "./types";

export type DashboardRole = Role | "teacher" | "shop-manager" | "student";

export type WidgetId =
  | "next-actions"
  | "content-queue"
  | "orders"
  | "enrolments-exams"
  | "community"
  | "comments"
  | "mail-failures"
  | "site-health"
  | "analytics"
  | "quick-actions"
  | "recent-posts"
  | "recent-activity";

export type PluginGate = "edu" | "market" | "socio";

export interface WidgetDef {
  id: WidgetId;
  title: string;
  sub: string;
  icon:
    | "ai"
    | "posts"
    | "commerce"
    | "book"
    | "comments"
    | "mail"
    | "health"
    | "chart"
    | "zap"
    | "activity"
    | "users";
  roles: DashboardRole[];
  plugin: PluginGate | null;
  /** True = renders only when its count is > 0 (contract §4.2). */
  conditional: boolean;
}

/** The closed v3.0 widget set (contract §2.1). Order here is the
 *  registry order, not any role's layout order. */
export const WIDGETS: WidgetDef[] = [
  { id: "next-actions", title: "What needs attention", sub: "The most urgent real queues on this site, most urgent first.", icon: "zap", roles: ["administrator", "editor", "author", "contributor", "subscriber", "teacher", "shop-manager", "student"], plugin: null, conditional: false },
  { id: "content-queue", title: "Content queue", sub: "Drafts waiting to be finished and published.", icon: "posts", roles: ["administrator", "editor", "author", "contributor", "teacher"], plugin: null, conditional: false },
  { id: "orders", title: "Orders", sub: "Pending orders and the latest orders on the store.", icon: "commerce", roles: ["administrator", "shop-manager"], plugin: "market", conditional: false },
  { id: "enrolments-exams", title: "Enrolments & exams", sub: "Students enrolled and answers waiting to be graded.", icon: "book", roles: ["administrator", "teacher", "student"], plugin: "edu", conditional: false },
  { id: "community", title: "Community", sub: "Members, visible posts, groups and direct messages.", icon: "users", roles: ["administrator"], plugin: "socio", conditional: false },
  { id: "comments", title: "Comments awaiting moderation", sub: "Comments that need approve, spam, or trash.", icon: "comments", roles: ["administrator", "editor", "shop-manager"], plugin: null, conditional: false },
  { id: "mail-failures", title: "Mail queue", sub: "Mail that failed or is waiting to retry.", icon: "mail", roles: ["administrator", "shop-manager"], plugin: null, conditional: true },
  { id: "site-health", title: "Site health", sub: "Critical and recommended fixes for this site.", icon: "health", roles: ["administrator", "editor"], plugin: null, conditional: false },
  { id: "analytics", title: "Analytics", sub: "Whether analytics is connected for this site.", icon: "chart", roles: ["administrator"], plugin: null, conditional: false },
  { id: "quick-actions", title: "Quick actions", sub: "The next thing you probably want to do.", icon: "zap", roles: ["administrator", "editor", "author", "contributor", "subscriber", "teacher", "shop-manager", "student"], plugin: null, conditional: false },
  { id: "recent-posts", title: "Recent posts", sub: "Latest content, newest first.", icon: "posts", roles: ["administrator", "editor", "author", "contributor", "subscriber", "teacher", "shop-manager", "student"], plugin: null, conditional: false },
  { id: "recent-activity", title: "Recent activity", sub: "What changed on the site.", icon: "activity", roles: ["administrator", "editor", "author", "contributor", "subscriber", "teacher", "shop-manager", "student"], plugin: null, conditional: false },
];

export function widgetById(id: string): WidgetDef | undefined {
  return WIDGETS.find((w) => w.id === id);
}

function isWidgetId(id: string): id is WidgetId {
  return widgetById(id) !== undefined;
}

/** Per-role default layouts (contract §7.1). */
export const ROLE_DEFAULT_WIDGETS: Record<DashboardRole, WidgetId[]> = {
  administrator: ["next-actions", "content-queue", "orders", "enrolments-exams", "community", "comments", "mail-failures", "site-health", "analytics", "quick-actions", "recent-posts", "recent-activity"],
  editor: ["next-actions", "content-queue", "comments", "site-health", "quick-actions", "recent-posts", "recent-activity"],
  author: ["next-actions", "content-queue", "quick-actions", "recent-posts"],
  contributor: ["content-queue", "quick-actions", "recent-posts"],
  subscriber: ["recent-posts", "recent-activity"],
  teacher: ["enrolments-exams", "content-queue", "quick-actions", "recent-posts", "recent-activity"],
  "shop-manager": ["orders", "comments", "mail-failures", "quick-actions", "recent-posts", "recent-activity"],
  student: ["enrolments-exams", "recent-activity"],
};

export function roleDefaultWidgets(role: DashboardRole): WidgetId[] {
  return [...(ROLE_DEFAULT_WIDGETS[role] ?? ROLE_DEFAULT_WIDGETS.subscriber)];
}

/** Which plugins are active for the current site (from
 *  GET /api/plugins/v3, via the App shell's strict suite gate). */
export interface ActivePlugins {
  edu: boolean;
  market: boolean;
  socio: boolean;
}

export function pluginActiveFor(widget: WidgetDef, plugins: ActivePlugins): boolean {
  if (widget.plugin === "edu") return plugins.edu;
  if (widget.plugin === "market") return plugins.market;
  if (widget.plugin === "socio") return plugins.socio;
  return true;
}

/** A widget may appear for this role on this site at all (before any
 *  count or layout rule is applied). */
export function widgetAllowed(widget: WidgetDef, role: DashboardRole, plugins: ActivePlugins): boolean {
  return widget.roles.includes(role) && pluginActiveFor(widget, plugins);
}

/* ------------------------------------------------------------------ */
/* Layout persistence (contract §6)                                    */
/* ------------------------------------------------------------------ */

export const DASHBOARD_LAYOUT_VERSION = 1;
export const DEFAULT_COLUMNS = 2;

export interface DashboardLayout {
  version: number;
  columns: number;
  order: WidgetId[];
  hidden: WidgetId[];
}

export function defaultLayout(role: DashboardRole): DashboardLayout {
  return { version: DASHBOARD_LAYOUT_VERSION, columns: DEFAULT_COLUMNS, order: roleDefaultWidgets(role), hidden: [] };
}

export function layoutStorageKey(userId: number): string {
  return `wl_dashboard_layout:${userId}`;
}

/** Minimal storage surface so tests can pass a fake and the real code
 *  stays safe where localStorage is unavailable (private mode, SSR). */
export interface LayoutStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

function realStorage(): LayoutStorage | null {
  try {
    if (typeof window === "undefined" || window.localStorage === undefined) return null;
    return window.localStorage;
  } catch {
    return null;
  }
}

/**
 * Load a user's saved layout and validate it against the role and the
 * active plugins (contract §6): unknown ids dropped, role-forbidden
 * and plugin-inactive widgets dropped, corrupt values fall back to
 * the role default, and role-default widgets that are in neither
 * `order` nor `hidden` are appended — so a widget from a plugin that
 * just activated appears without wiping the user's arrangement.
 */
export function loadLayout(
  userId: number,
  role: DashboardRole,
  plugins: ActivePlugins,
  storage: LayoutStorage | null = realStorage(),
): DashboardLayout {
  const fallback = defaultLayout(role);
  const allowed = (id: WidgetId): boolean => {
    const def = widgetById(id);
    return def !== undefined && widgetAllowed(def, role, plugins);
  };
  if (storage === null) return { ...fallback, order: fallback.order.filter(allowed) };
  let raw: string | null = null;
  try {
    raw = storage.getItem(layoutStorageKey(userId));
  } catch {
    raw = null;
  }
  if (raw === null) return { ...fallback, order: fallback.order.filter(allowed) };
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw) as unknown;
  } catch {
    return { ...fallback, order: fallback.order.filter(allowed) };
  }
  if (typeof parsed !== "object" || parsed === null) {
    return { ...fallback, order: fallback.order.filter(allowed) };
  }
  const p = parsed as { version?: unknown; columns?: unknown; order?: unknown; hidden?: unknown };
  if (p.version !== DASHBOARD_LAYOUT_VERSION) {
    return { ...fallback, order: fallback.order.filter(allowed) };
  }
  const columns = typeof p.columns === "number" && p.columns >= 1 && p.columns <= 4 ? Math.floor(p.columns) : DEFAULT_COLUMNS;
  const order = Array.isArray(p.order)
    ? (p.order.filter((v): v is WidgetId => typeof v === "string" && isWidgetId(v)) as WidgetId[]).filter(allowed)
    : fallback.order.filter(allowed);
  const hidden = Array.isArray(p.hidden)
    ? (p.hidden.filter((v): v is WidgetId => typeof v === "string" && isWidgetId(v)) as WidgetId[])
    : [];
  const seen = new Set(order);
  for (const id of fallback.order) {
    if (!seen.has(id) && !hidden.includes(id) && allowed(id)) {
      order.push(id);
      seen.add(id);
    }
  }
  return { version: DASHBOARD_LAYOUT_VERSION, columns, order, hidden: hidden.filter((id) => !seen.has(id)) };
}

/** Persist a layout. Returns false when there is nowhere to store it
 *  (private mode); the in-memory layout still applies this session. */
export function saveLayout(
  userId: number,
  layout: DashboardLayout,
  storage: LayoutStorage | null = realStorage(),
): boolean {
  if (storage === null) return false;
  try {
    storage.setItem(layoutStorageKey(userId), JSON.stringify(layout));
    return true;
  } catch {
    return false;
  }
}

export function clearLayout(userId: number, storage: LayoutStorage | null = realStorage()): void {
  if (storage === null) return;
  try {
    storage.removeItem(layoutStorageKey(userId));
  } catch {
    // Ignore: the layout is already effectively gone.
  }
}

/** The visible widgets for a user: saved order, filtered by role,
 *  plugin, and the conditional rule (§4.2 — mail-failures only above
 *  zero). `mailWaiting` is queued + failed from the mail queue. */
export function visibleWidgets(
  layout: DashboardLayout,
  role: DashboardRole,
  plugins: ActivePlugins,
  mailWaiting: number,
): WidgetId[] {
  return layout.order.filter((id) => {
    const def = widgetById(id);
    if (def === undefined || !widgetAllowed(def, role, plugins)) return false;
    if (def.conditional && id === "mail-failures" && mailWaiting <= 0) return false;
    return true;
  });
}

/** Widgets the user may add in customise mode: allowed for the role
 *  and site, but not currently visible. */
export function addableWidgets(
  layout: DashboardLayout,
  role: DashboardRole,
  plugins: ActivePlugins,
): WidgetDef[] {
  const visible = new Set(layout.order);
  return WIDGETS.filter((w) => !visible.has(w.id) && widgetAllowed(w, role, plugins));
}

export function moveWidget(layout: DashboardLayout, id: WidgetId, direction: -1 | 1): DashboardLayout {
  const order = [...layout.order];
  const i = order.indexOf(id);
  const j = i + direction;
  if (i < 0 || j < 0 || j >= order.length) return layout;
  [order[i], order[j]] = [order[j]!, order[i]!];
  return { ...layout, order };
}

export function removeWidget(layout: DashboardLayout, id: WidgetId): DashboardLayout {
  return {
    ...layout,
    order: layout.order.filter((w) => w !== id),
    hidden: layout.hidden.includes(id) ? layout.hidden : [...layout.hidden, id],
  };
}

export function addWidget(layout: DashboardLayout, id: WidgetId): DashboardLayout {
  if (layout.order.includes(id)) return layout;
  return { ...layout, order: [...layout.order, id], hidden: layout.hidden.filter((w) => w !== id) };
}

/* ------------------------------------------------------------------ */
/* Dashboard data + urgency sort (contract §5)                         */
/* ------------------------------------------------------------------ */

/**
 * Everything the dashboard fetches, in one place. A field is `null`
 * when its source failed to load — the widget that needs it is hidden
 * (contract §2.1), never rendered with invented data. A count field
 * is a real total from the API; `0` means genuinely zero.
 */
export interface DashboardData {
  postsTotal: number | null;
  recentPosts: Post[] | null;
  drafts: Post[] | null;
  draftTotal: number | null;
  pendingComments: WpComment[] | null;
  pendingCommentTotal: number | null;
  pendingApprovals: number | null;
  activity: ActivityItem[] | null;
  health: HealthCheck[] | null;
  /** When the health report was fetched (client clock) — the API
   *  sends no timestamp, so "last checked" is the fetch time. */
  healthFetchedAt: number | null;
  orders: Order[] | null;
  orderTotal: number | null;
  pendingOrderTotal: number | null;
  courses: SchoolCourse[] | null;
  enrolmentTotal: number | null;
  gradingQueue: number | null;
  schoolStats: SchoolDashboardStats | null;
  communityStats: CommunityDashboardStats | null;
  mailQueued: number | null;
  mailFailed: number | null;
  analytics: AnalyticsStatus | null;
}

export function emptyDashboardData(): DashboardData {
  return {
    postsTotal: null,
    recentPosts: null,
    drafts: null,
    draftTotal: null,
    pendingComments: null,
    pendingCommentTotal: null,
    pendingApprovals: null,
    activity: null,
    health: null,
    healthFetchedAt: null,
    orders: null,
    orderTotal: null,
    pendingOrderTotal: null,
    courses: null,
    enrolmentTotal: null,
    gradingQueue: null,
    schoolStats: null,
    communityStats: null,
    mailQueued: null,
    mailFailed: null,
    analytics: null,
  };
}

export type AttentionSeverity = "critical" | "warn" | "info";

export interface AttentionItem {
  id: string;
  severity: AttentionSeverity;
  label: string;
  detail: string;
  href: string;
  icon: "health" | "ai" | "comments" | "mail" | "commerce" | "book" | "pen";
}

const SEVERITY_RANK: Record<AttentionSeverity, number> = { critical: 0, warn: 1, info: 2 };

function plural(n: number, one: string, many: string): string {
  return n === 1 ? one : many;
}

/**
 * The "What needs attention" list (contract §5): every real queue
 * merged, sorted by severity, then by count (largest first) inside a
 * severity, capped at 5. Only queues with a count above zero appear.
 */
export function attentionItems(data: DashboardData): AttentionItem[] {
  const items: Array<AttentionItem & { count: number }> = [];
  const critical = data.health?.filter((c) => c.status === "critical").length ?? 0;
  if (critical > 0) {
    items.push({
      id: "health", severity: "critical", count: critical,
      label: `${critical} critical health ${plural(critical, "issue", "issues")}`,
      detail: "Fix these first — they can break the site.",
      href: "#/health", icon: "health",
    });
  }
  if ((data.mailFailed ?? 0) > 0) {
    const n = data.mailFailed ?? 0;
    items.push({
      id: "mail-failed", severity: "critical", count: n,
      label: `${n} failed ${plural(n, "mail", "mails")}`,
      detail: "Mail that gave up retrying — check the reason before it is lost.",
      href: "#/mail", icon: "mail",
    });
  }
  if ((data.pendingApprovals ?? 0) > 0) {
    const n = data.pendingApprovals ?? 0;
    items.push({
      id: "approvals", severity: "warn", count: n,
      label: `${n} AI ${plural(n, "approval", "approvals")} waiting`,
      detail: "Review what the AI wants to do before it applies anything.",
      href: "#/ai", icon: "ai",
    });
  }
  if ((data.pendingCommentTotal ?? 0) > 0) {
    const n = data.pendingCommentTotal ?? 0;
    items.push({
      id: "comments", severity: "warn", count: n,
      label: `${n} ${plural(n, "comment", "comments")} to moderate`,
      detail: "Approve, mark as spam, or trash — nothing publishes itself.",
      href: "#/comments", icon: "comments",
    });
  }
  if ((data.mailQueued ?? 0) > 0) {
    const n = data.mailQueued ?? 0;
    items.push({
      id: "mail-queued", severity: "warn", count: n,
      label: `${n} ${plural(n, "mail", "mails")} waiting to retry`,
      detail: "Queued mail retries on its own — check the reason if it keeps failing.",
      href: "#/mail", icon: "mail",
    });
  }
  if ((data.pendingOrderTotal ?? 0) > 0) {
    const n = data.pendingOrderTotal ?? 0;
    items.push({
      id: "orders", severity: "warn", count: n,
      label: `${n} pending ${plural(n, "order", "orders")}`,
      detail: "Orders waiting to be paid or fulfilled.",
      href: "#/commerce", icon: "commerce",
    });
  }
  if ((data.gradingQueue ?? 0) > 0) {
    const n = data.gradingQueue ?? 0;
    items.push({
      id: "grading", severity: "warn", count: n,
      label: `${n} ${plural(n, "answer", "answers")} waiting to be graded`,
      detail: "Students are waiting on these results.",
      href: "#/school", icon: "book",
    });
  }
  if ((data.draftTotal ?? 0) > 0) {
    const n = data.draftTotal ?? 0;
    items.push({
      id: "drafts", severity: "info", count: n,
      label: `${n} ${plural(n, "draft", "drafts")} to review`,
      detail: "Finish and publish the work already started — open Posts and filter by Draft.",
      href: "#/posts", icon: "pen",
    });
  }
  items.sort((a, b) => SEVERITY_RANK[a.severity] - SEVERITY_RANK[b.severity] || b.count - a.count);
  return items.slice(0, 5).map(({ count: _count, ...item }) => item);
}

/** Quick actions for a role on a site (contract §2.2). */
export interface QuickAction {
  id: string;
  label: string;
  href: string;
  icon: "pen" | "commerce" | "book" | "mail" | "external";
  external?: boolean;
}

export function quickActions(role: DashboardRole, plugins: ActivePlugins): QuickAction[] {
  const actions: QuickAction[] = [];
  if (role === "administrator" || role === "editor" || role === "author" || role === "contributor" || role === "teacher") {
    actions.push({ id: "write", label: "Write a post", href: "#/posts/new", icon: "pen" });
  }
  if ((role === "administrator" || role === "editor" || role === "shop-manager") && plugins.market) {
    actions.push({ id: "product", label: "Add product", href: "#/commerce", icon: "commerce" });
  }
  if ((role === "administrator" || role === "editor" || role === "teacher") && plugins.edu) {
    actions.push({ id: "exam", label: "Add exam", href: "#/school", icon: "book" });
  }
  if (role === "administrator") {
    actions.push({ id: "newsletter", label: "Send newsletter", href: "#/mail", icon: "mail" });
  }
  actions.push({ id: "view-site", label: "View site", href: "/", icon: "external", external: true });
  return actions;
}
