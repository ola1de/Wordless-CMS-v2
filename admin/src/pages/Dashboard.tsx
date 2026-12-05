/**
 * Dashboard — a customisable, role-aware command deck
 * (docs/v3/08-dashboard-contract.md).
 *
 * The page is a widget grid, not a fixed set of cards. The registry,
 * per-role defaults and layout persistence live in lib/dashboard.ts;
 * the cards themselves live in components/DashboardWidgets.tsx.
 * Every widget shows the owner's real numbers or does not appear:
 * a source that fails hides its widget (one alert names the failure),
 * a source that loads with zero shows a real empty state with a next
 * action — never a fake number. The theme switcher lives on the
 * dashboard itself (preview + §6.3): eight themes, the role default
 * shown, personal override saved via lib/theme.ts saveTheme
 * (PUT /api/users/:id/profile).
 */
import { useEffect, useMemo, useState } from "react";
import { api } from "../lib/api";
import type {
  ActivityList,
  CommentList,
  CommunityDashboardStats,
  OrderList,
  PostList,
  SchoolCourseList,
  SchoolDashboardStats,
  SchoolGradingItem,
  User,
  V3Plugin,
} from "../lib/types";
import { Alert, Badge, Button, Card, Select, Skeleton, StatCard } from "../components/elements";
import {
  addWidget,
  addableWidgets,
  attentionItems,
  clearLayout,
  defaultLayout,
  loadLayout,
  moveWidget,
  quickActions,
  removeWidget,
  saveLayout,
  visibleWidgets,
  widgetById,
} from "../lib/dashboard";
import type { ActivePlugins, DashboardData, DashboardLayout, DashboardRole, WidgetId } from "../lib/dashboard";
import {
  AnalyticsWidget,
  CommentsWidget,
  CommunityWidget,
  ContentQueueWidget,
  EnrolmentsWidget,
  MailFailuresWidget,
  NextActionsWidget,
  OrdersWidget,
  QuickActionsWidget,
  RecentActivityWidget,
  RecentPostsWidget,
  SiteHealthWidget,
} from "../components/DashboardWidgets";
import { THEMES, applyTheme, getRoleDefaultTheme, saveTheme, themeById } from "../lib/theme";
import type { ThemeId, ThemePersistence } from "../lib/theme";
import { formatLastChecked, normalizeSiteHealth } from "../lib/health";
import type { RawHealthCheck } from "../lib/health";

/** One source's failure hides its widget; it never kills the page. */
async function settled<T>(promise: Promise<T>): Promise<T | null> {
  try {
    return await promise;
  } catch {
    return null;
  }
}

function pluginsActive(plugins: V3Plugin[] | null): ActivePlugins {
  if (plugins === null) return { edu: false, market: false, socio: false };
  return {
    edu: plugins.find((p) => p.slug === "edu")?.status === "active",
    market: plugins.find((p) => p.slug === "market")?.status === "active",
    socio: plugins.find((p) => p.slug === "socio")?.status === "active",
  };
}

export function DashboardPage({ timezone, plugins }: { timezone: string; plugins: V3Plugin[] | null }): React.ReactElement {
  const [data, setData] = useState<DashboardData | null>(null);
  const [loadErrors, setLoadErrors] = useState<string[]>([]);
  const [me, setMe] = useState<User | null>(null);
  const [layout, setLayout] = useState<DashboardLayout | null>(null);
  const [customising, setCustomising] = useState(false);
  const [addWidgetId, setAddWidgetId] = useState("");
  const [theme, setTheme] = useState<ThemeId>("teal");
  const [themePersisted, setThemePersisted] = useState<ThemePersistence | "role-default" | null>(null);
  const [themeBusy, setThemeBusy] = useState(false);

  const active = useMemo(() => pluginsActive(plugins), [plugins]);
  const role = (me?.role ?? "subscriber") as DashboardRole;

  useEffect(() => {
    let cancelled = false;
    (async () => {
      const errors: string[] = [];
      const [
        health, posts, drafts, comments, approvals, activity, meRes,
        pendingOrders, allOrders, courses, grading, schoolStats, communityStats, mailQueued, mailFailed, analytics,
      ] = await Promise.all([
        settled(api.get<{ checks: RawHealthCheck[] }>("/api/site-health")),
        settled(api.get<PostList>("/api/posts?per_page=5")),
        settled(api.get<PostList>("/api/posts?status=draft&per_page=5")),
        settled(api.get<CommentList>("/api/comments?status=pending&per_page=5")),
        settled(api.listAiApprovals("pending")),
        settled(api.get<ActivityList>("/api/activity?per_page=8")),
        settled(api.me()),
        // Plugin-gated sources: only queried while the plugin is
        // active — an inactive plugin costs zero queries (§9 of
        // 01-design-tokens.md). `active` here is the prop value at
        // fetch time; the effect re-runs when it resolves.
        active.market ? settled(api.get<OrderList>("/api/commerce/orders?status=pending&per_page=5")) : Promise.resolve(null),
        active.market ? settled(api.get<OrderList>("/api/commerce/orders?per_page=1")) : Promise.resolve(null),
        active.edu ? settled(api.get<SchoolCourseList>("/api/school/courses?page=1&per_page=20")) : Promise.resolve(null),
        active.edu ? settled(api.get<{ items: SchoolGradingItem[] }>("/api/school/grading-queue")) : Promise.resolve(null),
        active.edu ? settled(api.get<SchoolDashboardStats>("/api/school/dashboard")) : Promise.resolve(null),
        active.socio ? settled(api.get<CommunityDashboardStats>("/api/social/dashboard")) : Promise.resolve(null),
        settled(api.listMailQueue("queued")),
        settled(api.listMailQueue("failed")),
        settled(api.getAnalyticsStatus()),
      ]);
      if (cancelled) return;
      // The API sends pass/fail + detail; normalize once here so
      // every count on this page reads the real checks.
      const normalizedHealth = normalizeSiteHealth(health);
      if (health === null) errors.push("Site health");
      if (posts === null) errors.push("Posts");
      if (drafts === null) errors.push("Content queue");
      if (comments === null) errors.push("Comments");
      if (approvals === null) errors.push("AI approvals");
      if (activity === null) errors.push("Activity");
      if (active.market && (pendingOrders === null || allOrders === null)) errors.push("Orders");
      if (active.edu && (courses === null || grading === null || schoolStats === null)) errors.push("School");
      if (active.socio && communityStats === null) errors.push("Community");
      if (mailQueued === null || mailFailed === null) errors.push("Mail queue");
      if (analytics === null) errors.push("Analytics");
      setLoadErrors(errors);
      setData({
        postsTotal: posts?.total ?? null,
        recentPosts: posts?.posts ?? null,
        drafts: drafts?.posts ?? null,
        draftTotal: drafts?.total ?? null,
        pendingComments: comments?.comments ?? null,
        pendingCommentTotal: comments?.total ?? null,
        pendingApprovals: approvals?.total ?? null,
        activity: activity?.entries ?? null,
        health: normalizedHealth?.checks ?? null,
        healthFetchedAt: normalizedHealth?.fetchedAt ?? null,
        orders: pendingOrders?.orders ?? null,
        orderTotal: allOrders?.total ?? null,
        pendingOrderTotal: pendingOrders?.total ?? null,
        courses: courses?.items ?? null,
        enrolmentTotal: courses !== null ? courses.items.reduce((sum, c) => sum + c.enrolmentCount, 0) : null,
        gradingQueue: grading !== null ? grading.items.length : null,
        schoolStats: schoolStats ?? null,
        communityStats: communityStats ?? null,
        mailQueued: mailQueued?.total ?? null,
        mailFailed: mailFailed?.total ?? null,
        analytics: analytics ?? null,
      });
      if (meRes !== null) {
        setMe(meRes.user);
        setTheme((document.documentElement.getAttribute("data-theme") as ThemeId) ?? "teal");
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [active.edu, active.market, active.socio]);

  // Layout loads once the user is known, and re-validates when the
  // active plugins change (a widget whose plugin just activated
  // appears; one whose plugin deactivated drops out — §6).
  useEffect(() => {
    if (me === null) return;
    setLayout(loadLayout(me.id, me.role as DashboardRole, active));
  }, [me, active.edu, active.market, active.socio]);

  const changeTheme = (id: ThemeId): void => {
    setTheme(id);
    applyTheme(id);
    if (me === null) return;
    setThemeBusy(true);
    void saveTheme(me.id, id)
      .then(({ persisted }) => setThemePersisted(persisted))
      .finally(() => setThemeBusy(false));
  };

  const updateLayout = (next: DashboardLayout): void => {
    setLayout(next);
    if (me !== null) saveLayout(me.id, next);
  };

  const roleDefault = me !== null ? getRoleDefaultTheme(me.role) : "teal";
  const loading = data === null;
  const mailWaiting = (data?.mailQueued ?? 0) + (data?.mailFailed ?? 0);
  const visible = layout !== null ? visibleWidgets(layout, role, active, mailWaiting) : [];
  const attention = data !== null ? attentionItems(data) : [];
  const critical = data?.health?.filter((c) => c.status === "critical").length ?? 0;
  const recommended = data?.health?.filter((c) => c.status === "recommended").length ?? 0;
  const good = data?.health?.filter((c) => c.status === "good").length ?? 0;
  // No health claim until the report actually loads — "everything is
  // healthy" was the old default when the checks had never run.
  const healthLine =
    data?.health === null || data?.health === undefined
      ? null
      : critical > 0
        ? `${critical} critical health issue${critical === 1 ? "" : "s"} need${critical === 1 ? "s" : ""} attention.`
        : recommended > 0
          ? `Everything is up. ${recommended} recommended health fix${recommended === 1 ? "" : "es"} outstanding.`
          : data.healthFetchedAt !== null
            ? `${good} of ${data.health.length} checks passed · ${formatLastChecked(data.healthFetchedAt)}.`
            : `${good} of ${data.health.length} checks passed.`;
  const addable = layout !== null ? addableWidgets(layout, role, active) : [];

  const widgetControls = (id: WidgetId, index: number): React.ReactElement | undefined => {
    if (!customising || layout === null) return undefined;
    return (
      <span className="dash-widget-controls">
        <Button variant="ghost" size="small" disabled={index === 0} onClick={() => updateLayout(moveWidget(layout, id, -1))}>
          Up
        </Button>
        <Button variant="ghost" size="small" disabled={index === visible.length - 1} onClick={() => updateLayout(moveWidget(layout, id, 1))}>
          Down
        </Button>
        <Button variant="ghost" size="small" onClick={() => updateLayout(removeWidget(layout, id))}>
          Remove
        </Button>
      </span>
    );
  };

  const renderWidget = (id: WidgetId, index: number): React.ReactElement | null => {
    if (data === null) return null;
    const controls = widgetControls(id, index);
    switch (id) {
      case "next-actions":
        return <NextActionsWidget items={attention} controls={controls} />;
      case "content-queue":
        if (data.drafts === null || data.draftTotal === null) return null;
        return <ContentQueueWidget drafts={data.drafts} draftTotal={data.draftTotal} timezone={timezone} controls={controls} />;
      case "orders":
        if (data.orders === null || data.orderTotal === null || data.pendingOrderTotal === null) return null;
        return <OrdersWidget orders={data.orders} orderTotal={data.orderTotal} pendingTotal={data.pendingOrderTotal} controls={controls} />;
      case "enrolments-exams":
        if (data.courses === null || data.enrolmentTotal === null || data.gradingQueue === null) return null;
        return <EnrolmentsWidget courses={data.courses} enrolmentTotal={data.enrolmentTotal} gradingQueue={data.gradingQueue} schoolStats={data.schoolStats} controls={controls} />;
      case "community":
        if (data.communityStats === null) return null;
        return <CommunityWidget stats={data.communityStats} controls={controls} />;
      case "comments":
        if (data.pendingComments === null || data.pendingCommentTotal === null) return null;
        return <CommentsWidget comments={data.pendingComments} total={data.pendingCommentTotal} timezone={timezone} controls={controls} />;
      case "mail-failures":
        if (data.mailQueued === null || data.mailFailed === null) return null;
        return <MailFailuresWidget queued={data.mailQueued} failed={data.mailFailed} controls={controls} />;
      case "site-health":
        if (data.health === null) return null;
        return <SiteHealthWidget health={data.health} fetchedAt={data.healthFetchedAt} controls={controls} />;
      case "analytics":
        if (data.analytics === null) return null;
        return <AnalyticsWidget analytics={data.analytics} controls={controls} />;
      case "quick-actions":
        return <QuickActionsWidget actions={quickActions(role, active)} controls={controls} />;
      case "recent-posts":
        if (data.recentPosts === null) return null;
        return <RecentPostsWidget posts={data.recentPosts} timezone={timezone} controls={controls} />;
      case "recent-activity":
        if (data.activity === null) return null;
        return <RecentActivityWidget activity={data.activity} timezone={timezone} controls={controls} />;
      default:
        return null;
    }
  };

  return (
    <div>
      {loadErrors.length > 0 ? (
        <Alert tone="warn" title="Some dashboard data could not be loaded" onDismiss={() => setLoadErrors([])}>
          {loadErrors.join(", ")} — {loadErrors.length === 1 ? "its" : "their"} widget{loadErrors.length === 1 ? " is" : "s are"} hidden for now. Reload to try again.
        </Alert>
      ) : null}

      <div className="page-head">
        <h2>{me !== null ? `Good to see you, ${me.displayName}` : "Dashboard"}</h2>
        <p>
          {healthLine !== null ? <>{healthLine} </> : null}
          {attention.length > 0 ? `${attention.length} thing${attention.length === 1 ? "" : "s"} need${attention.length === 1 ? "s" : ""} your eye.` : ""}
        </p>
      </div>

      {loading ? (
        <div className="grid" aria-label="Loading dashboard">
          <Skeleton height={92} label="Loading posts count" />
          <Skeleton height={92} label="Loading comments count" />
          <Skeleton height={92} label="Loading approvals count" />
          <Skeleton height={92} label="Loading health count" />
        </div>
      ) : (
        <div className="grid">
          {data?.postsTotal !== null && data?.postsTotal !== undefined ? (
            <StatCard label="Published + draft posts" value={String(data.postsTotal)} icon="posts" />
          ) : null}
          {data?.pendingCommentTotal !== null && data?.pendingCommentTotal !== undefined ? (
            <StatCard label="Comments awaiting moderation" value={String(data.pendingCommentTotal)} icon="comments" tone={data.pendingCommentTotal > 0 ? "warn" : undefined} />
          ) : null}
          {data?.pendingApprovals !== null && data?.pendingApprovals !== undefined ? (
            <StatCard label="AI approvals waiting" value={String(data.pendingApprovals)} icon="ai" tone={data.pendingApprovals > 0 ? "warn" : undefined} />
          ) : null}
          {data?.health !== null && data?.health !== undefined ? (
            <StatCard label="Critical health issues" value={String(critical)} icon="alert" tone={critical > 0 ? "danger" : undefined} />
          ) : null}
        </div>
      )}

      <div className="dash-customise-bar">
        <Button variant="secondary" size="small" icon="settings" onClick={() => setCustomising((c) => !c)}>
          {customising ? "Done customising" : "Customise dashboard"}
        </Button>
        {customising && layout !== null ? (
          <>
            <Select
              label="Columns"
              aria-label="Dashboard columns"
              value={String(layout.columns)}
              onChange={(e) => updateLayout({ ...layout, columns: Number(e.target.value) })}
            >
              <option value="1">1 column</option>
              <option value="2">2 columns</option>
              <option value="3">3 columns</option>
              <option value="4">4 columns</option>
            </Select>
            {addable.length > 0 ? (
              <span className="dash-add">
                <Select
                  label="Add widget"
                  aria-label="Add widget"
                  value={addWidgetId}
                  onChange={(e) => setAddWidgetId(e.target.value)}
                >
                  <option value="">Add widget…</option>
                  {addable.map((w) => (
                    <option key={w.id} value={w.id}>{w.title}</option>
                  ))}
                </Select>
                <Button
                  variant="secondary"
                  size="small"
                  disabled={addWidgetId === "" || widgetById(addWidgetId) === undefined}
                  onClick={() => {
                    const def = widgetById(addWidgetId);
                    if (def !== undefined) {
                      updateLayout(addWidget(layout, def.id));
                      setAddWidgetId("");
                    }
                  }}
                >
                  Add
                </Button>
              </span>
            ) : null}
            <Button
              variant="ghost"
              size="small"
              onClick={() => {
                if (me !== null) {
                  clearLayout(me.id);
                  setLayout(defaultLayout(me.role as DashboardRole));
                }
              }}
            >
              Reset to role default
            </Button>
            <span className="hint">Saved for your account in this browser for now — it follows you across sites, but not yet across devices.</span>
          </>
        ) : null}
      </div>

      {loading || layout === null ? (
        <div className="dash-grid dash-cols-2" aria-label="Loading dashboard">
          <Skeleton height={180} label="Loading widgets" />
          <Skeleton height={180} label="Loading widgets" />
        </div>
      ) : visible.length === 0 ? (
        <Card title="Your dashboard is empty" sub="Every widget is hidden for this role on this site.">
          <p>There is nothing to show yet. Add a widget above, or reset to your role default.</p>
          <Button variant="secondary" size="small" onClick={() => { if (me !== null) { clearLayout(me.id); setLayout(defaultLayout(me.role as DashboardRole)); } }}>
            Reset to role default
          </Button>
        </Card>
      ) : (
        <div className={`dash-grid dash-cols-${layout.columns}`}>
          {visible.map((id, index) => {
            const widget = renderWidget(id, index);
            if (widget === null) return null;
            return (
              <div key={id} className="dash-widget">
                {widget}
              </div>
            );
          })}
        </div>
      )}

      <Card title="Dashboard theme" sub={me !== null ? `Your role default is ${themeById(roleDefault).name}. Your personal choice overrides it and follows your account.` : "Pick the look of your admin."} actions={themePersisted === "local" ? <Badge tone="amber">Saved in this browser only</Badge> : null}>
        <div className="theme-grid" role="group" aria-label="Dashboard themes">
          {THEMES.map((t) => {
            const activeTheme = t.id === theme;
            return (
              <button
                key={t.id}
                type="button"
                className={`theme-card${activeTheme ? " active" : ""}`}
                aria-pressed={activeTheme}
                disabled={themeBusy}
                onClick={() => changeTheme(t.id)}
              >
                <span className="theme-swatch" style={{ background: t.vars["--th-bg"], borderColor: t.vars["--th-line"] }} aria-hidden="true">
                  <span className="theme-swatch-bar" style={{ background: t.vars["--th-sidebar"] }} />
                  <span className="theme-swatch-card" style={{ background: t.vars["--th-surface"] }}>
                    <span style={{ background: t.vars["--th-accent"] }} />
                    <span style={{ background: t.vars["--th-soft"] }} />
                  </span>
                </span>
                <span className="theme-name">{t.name}{t.id === roleDefault ? " · role default" : ""}</span>
                <span className="muted">{t.desc}</span>
              </button>
            );
          })}
        </div>
        <div className="actions" style={{ marginTop: 14 }}>
          <Select label="Theme" value={theme} onChange={(e) => changeTheme(e.target.value as ThemeId)} aria-label="Dashboard theme">
            {THEMES.map((t) => (
              <option key={t.id} value={t.id}>{t.name}</option>
            ))}
          </Select>
          <Button variant="secondary" size="small" disabled={themeBusy || theme === roleDefault} onClick={() => changeTheme(roleDefault)}>
            Reset to role default ({themeById(roleDefault).name})
          </Button>
        </div>
        <p className="hint">Theme choices apply instantly to every admin screen — sidebar, cards, buttons and badges all re-skin from one token set. Manage all eight themes and role defaults in Settings → Appearance → Dashboard themes.</p>
      </Card>
    </div>
  );
}
