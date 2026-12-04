import { lazy, Suspense, useEffect, useMemo, useRef, useState } from "react";
import { api, ApiError, getCurrentSiteId, setCurrentSite } from "./lib/api";
import type { Settings, Site, User, V3Plugin } from "./lib/types";
import { THEMES, applyTheme, loadTheme, readCachedTheme, saveTheme } from "./lib/theme";
import type { ThemeId, ThemePersistence } from "./lib/theme";
import { globalSearch } from "./lib/globalSearch";
import { Icon, LogoMark } from "./components/icons";
import type { IconName } from "./components/icons";
import { Button, Card, CommandPalette, ToastProvider, useCommandPaletteHotkey } from "./components/elements";
import type { PaletteEntry } from "./components/elements";
import { LoginPage } from "./pages/Login";
import { DashboardPage } from "./pages/Dashboard";
// P2 code-split: every other page loads on demand (React.lazy), so
// the first-load entry chunk is the shell + Dashboard only. The
// heavy pages (Writer Studio, School, Store, Community) are the
// ones that pushed the single P1 chunk over the 500 KB budget.
// Login + Dashboard stay in the entry: they are the first paint.
const PostsPage = lazy(() => import("./pages/Posts").then((m) => ({ default: m.PostsPage })));
const WriterStudioPage = lazy(() => import("./pages/WriterStudio").then((m) => ({ default: m.WriterStudioPage })));
const MediaPage = lazy(() => import("./pages/Media").then((m) => ({ default: m.MediaPage })));
const TermsPage = lazy(() => import("./pages/Terms").then((m) => ({ default: m.TermsPage })));
const CommentsPage = lazy(() => import("./pages/Comments").then((m) => ({ default: m.CommentsPage })));
const MenusPage = lazy(() => import("./pages/Menus").then((m) => ({ default: m.MenusPage })));
const UsersPage = lazy(() => import("./pages/Users").then((m) => ({ default: m.UsersPage })));
const PluginsPage = lazy(() => import("./pages/Plugins").then((m) => ({ default: m.PluginsPage })));
const SettingsPage = lazy(() => import("./pages/Settings").then((m) => ({ default: m.SettingsPage })));
const DomainsPage = lazy(() => import("./pages/Domains").then((m) => ({ default: m.DomainsPage })));
const HealthPage = lazy(() => import("./pages/Health").then((m) => ({ default: m.HealthPage })));
const ActivityPage = lazy(() => import("./pages/Activity").then((m) => ({ default: m.ActivityPage })));
const ConversionPage = lazy(() => import("./pages/Conversion").then((m) => ({ default: m.ConversionPage })));
const ThemeEditorPage = lazy(() => import("./pages/ThemeEditor").then((m) => ({ default: m.ThemeEditorPage })));
const CommandCentrePage = lazy(() => import("./pages/CommandCentre").then((m) => ({ default: m.CommandCentrePage })));
const SeoPage = lazy(() => import("./pages/Seo").then((m) => ({ default: m.SeoPage })));
const StudioPage = lazy(() => import("./pages/Studio").then((m) => ({ default: m.StudioPage })));
const CommercePage = lazy(() => import("./pages/Commerce").then((m) => ({ default: m.CommercePage })));
const IntegrationsPage = lazy(() => import("./pages/Integrations").then((m) => ({ default: m.IntegrationsPage })));
const MailPage = lazy(() => import("./pages/Mail").then((m) => ({ default: m.MailPage }))); // Mail (Package B): Settings > Mail, kernel mail service
const NewsletterPage = lazy(() => import("./pages/Newsletter").then((m) => ({ default: m.NewsletterPage }))); // New-plugins #1
const FormsPage = lazy(() => import("./pages/Forms").then((m) => ({ default: m.FormsPage }))); // New-plugins #1
const EventsPage = lazy(() => import("./pages/Events").then((m) => ({ default: m.EventsPage }))); // New-plugins #1
const MembershipPage = lazy(() => import("./pages/Membership").then((m) => ({ default: m.MembershipPage }))); // New-plugins #2
const AnalyticsPage = lazy(() => import("./pages/Analytics").then((m) => ({ default: m.AnalyticsPage }))); // New-plugins #2
const NotificationsPage = lazy(() => import("./pages/Notifications").then((m) => ({ default: m.NotificationsPage }))); // New-plugins #2 (kernel)
const SecurityPage = lazy(() => import("./pages/Security").then((m) => ({ default: m.SecurityPage })));
const BackupPage = lazy(() => import("./pages/Backup").then((m) => ({ default: m.BackupPage })));
const CapabilityMatrixPage = lazy(() => import("./pages/CapabilityMatrix").then((m) => ({ default: m.CapabilityMatrixPage }))); // P4: theme × plugin capability matrix
const ImportPage = lazy(() => import("./pages/Import").then((m) => ({ default: m.ImportPage })));
const FilesPage = lazy(() => import("./pages/Files").then((m) => ({ default: m.FilesPage })));
const SocialPage = lazy(() => import("./pages/Social").then((m) => ({ default: m.SocialPage })));
const SchoolPage = lazy(() => import("./pages/School").then((m) => ({ default: m.SchoolPage })));
const BuilderPage = lazy(() => import("./pages/Builder").then((m) => ({ default: m.BuilderPage })));
const SitesPage = lazy(() => import("./pages/Sites").then((m) => ({ default: m.SitesPage })));

export interface AppSettings {
  timezone: string;
  permalinkStructure: string;
  siteTitle: string;
}

// P1 shell (docs/v3/01-design-tokens.md): one nav grouped by job.
// Content / Appearance / Plugins are always present; School, Store,
// Community and SEO appear only when their plugin is active (see
// `suiteActive` below). Every v2 page is reachable from exactly
// one group — no page is orphaned by the regrouping.
const NAV: Array<{ hash: string; label: string; icon: IconName; group: string; suite?: "school" | "store" | "community" | "seo" | "newsletter" | "forms" | "events" | "membership" | "analytics" }> = [
  { hash: "#/dashboard", label: "Dashboard", icon: "dashboard", group: "Content" },
  { hash: "#/posts", label: "Posts", icon: "posts", group: "Content" },
  { hash: "#/pages", label: "Pages", icon: "pages", group: "Content" },
  { hash: "#/builder", label: "Builder", icon: "layout", group: "Content" },
  { hash: "#/media", label: "Media", icon: "media", group: "Content" },
  { hash: "#/files", label: "Files", icon: "file", group: "Content" },
  { hash: "#/terms", label: "Categories & Tags", icon: "terms", group: "Content" },
  { hash: "#/comments", label: "Comments", icon: "comments", group: "Content" },
  { hash: "#/menus", label: "Menus", icon: "menus", group: "Content" },
  { hash: "#/ai", label: "AI", icon: "ai", group: "Content" },
  { hash: "#/seo", label: "SEO", icon: "seo", group: "Content", suite: "seo" },
  { hash: "#/studio", label: "Content Studio", icon: "studio", group: "Content" },
  { hash: "#/themes", label: "Themes", icon: "themes", group: "Appearance" },
  { hash: "#/plugins", label: "Plugins", icon: "package", group: "Plugins" },
  { hash: "#/capability-matrix", label: "Capability matrix", icon: "chart", group: "Plugins" }, // P4: theme × plugin matrix, backed by the manifests
  { hash: "#/integrations", label: "Integrations", icon: "integrations", group: "Plugins" },
  { hash: "#/school", label: "School", icon: "book", group: "School", suite: "school" },
  { hash: "#/commerce", label: "Store", icon: "commerce", group: "Store", suite: "store" },
  { hash: "#/social", label: "Community", icon: "users", group: "Community", suite: "community" },
  { hash: "#/newsletter", label: "Newsletter", icon: "mail", group: "Plugins", suite: "newsletter" }, // New-plugins #1
  { hash: "#/forms", label: "Forms", icon: "fileText", group: "Plugins", suite: "forms" }, // New-plugins #1
  { hash: "#/events", label: "Events", icon: "calendar", group: "Plugins", suite: "events" }, // New-plugins #1
  { hash: "#/membership", label: "Membership", icon: "users", group: "Plugins", suite: "membership" }, // New-plugins #2
  { hash: "#/analytics", label: "Analytics", icon: "chart", group: "Plugins", suite: "analytics" }, // New-plugins #2
  { hash: "#/notifications", label: "Notifications", icon: "bell", group: "Settings" }, // New-plugins #2 (kernel)
  { hash: "#/users", label: "Users", icon: "users", group: "Settings" },
  { hash: "#/settings", label: "Settings", icon: "settings", group: "Settings" },
  { hash: "#/domains", label: "Domains", icon: "globe", group: "Settings" },
  { hash: "#/mail", label: "Mail", icon: "mail", group: "Settings" }, // Mail (Package B)
  { hash: "#/sites", label: "Sites", icon: "globe", group: "Settings" },
  { hash: "#/health", label: "Site Health", icon: "health", group: "Settings" },
  { hash: "#/activity", label: "Activity", icon: "activity", group: "Settings" },
  { hash: "#/conversion", label: "Conversion", icon: "conversion", group: "Settings" },
  { hash: "#/security", label: "Security", icon: "security", group: "Settings" },
  { hash: "#/backup", label: "Backup", icon: "backup", group: "Settings" },
  { hash: "#/import", label: "Import", icon: "import", group: "Settings" },
];

const NAV_GROUP_ORDER = ["Content", "Appearance", "Plugins", "School", "Store", "Community", "Settings"];

/** P2 suite gate — STRICT. The nav item (and its page, see the route
 *  guards in the switch below) appears only when the owning plugin is
 *  `active` for this site, per GET /api/plugins/v3. No record, or a
 *  record that is not active, means hidden. While the list is still
 *  loading — or when it fails to load — the suites stay hidden (fail
 *  closed); a load failure is surfaced on the Plugins page, which
 *  fetches the same endpoint and shows the error. This replaces the
 *  P1 fail-open gate (no record = show), which could not tell an
 *  inactive plugin from a not-yet-registered one. */
type Suite = "school" | "store" | "community" | "seo" | "newsletter" | "forms" | "events" | "membership" | "analytics";
const SUITE_PLUGIN: Record<Suite, string> = {
  school: "edu",
  store: "market",
  community: "socio",
  seo: "seo",
  newsletter: "newsletter",
  forms: "forms",
  events: "events",
  membership: "membership",
  analytics: "analytics",
};
function suiteActive(suite: Suite, plugins: V3Plugin[] | null): boolean {
  if (plugins === null) return false;
  return plugins.find((p) => p.slug === SUITE_PLUGIN[suite])?.status === "active";
}

/** Shown instead of a suite page when its plugin is not active on
 *  this site. The page stays reachable by direct URL, but explains
 *  itself and points at Plugins instead of rendering a dead page. */
function InactivePluginNotice({ plugin, label }: { plugin: string; label: string }): React.ReactElement {
  return (
    <Card title={`${label} is not active on this site`}>
      <p>
        The {plugin} plugin is not active here, so its pages are hidden and its routes answer 404. Your data is
        still there — deactivation never deletes it.
      </p>
      <Button variant="primary" onClick={() => { window.location.hash = "#/plugins"; }}>
        Go to Plugins to activate it
      </Button>
    </Card>
  );
}

// Phone bottom navigation: the five jobs an owner does on a phone
// (proposal p. 11). "Menu" opens the full navigation drawer.
const BOTTOM_NAV: Array<{ hash: string; label: string; icon: IconName }> = [
  { hash: "#/dashboard", label: "Dashboard", icon: "dashboard" },
  { hash: "#/posts/new", label: "Write", icon: "pen" },
  { hash: "#/media", label: "Media", icon: "media" },
  { hash: "#/comments", label: "Comments", icon: "comments" },
];

function routeFromHash(): string {
  const hash = window.location.hash.replace(/^#\/?/, "");
  return hash === "" ? "dashboard" : hash;
}

function pageTitle(route: string): string {
  const item = NAV.find((n) => n.hash === `#/${route.split("/")[0] ?? ""}`);
  if (route.startsWith("posts/new")) return "New Post";
  if (route.startsWith("posts/")) return "Edit Post";
  if (route.startsWith("pages/new")) return "New Page";
  if (route.startsWith("pages/")) return "Edit Page";
  if (route.startsWith("builder/")) return "Visual Builder";
  if (route === "builder") return "Visual Builder";
  return item?.label ?? "Dashboard";
}

export function App(): React.ReactElement {
  const [user, setUser] = useState<User | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  // P12 multisite: the sites list for the header switcher, and the
  // id the admin is acting on (null = main site). The header select
  // writes it via lib/api and reloads so every page re-fetches
  // under the new site.
  const [sites, setSites] = useState<Site[]>([]);
  const [siteId, setSiteIdState] = useState<number | null>(() => getCurrentSiteId());
  // P2: v3 plugin activations for the strict suite gate (School /
  // Store / Community / SEO nav + pages show only when their plugin
  // is active for this site). null = still loading (suites hidden
  // until it resolves); a load error is surfaced on the Plugins
  // page, which fetches the same endpoint.
  const [v3Plugins, setV3Plugins] = useState<V3Plugin[] | null>(null);
  // Advanced Toggles (Package B, contract 06 §7): the AI nav item
  // hides while the AI switch is off. Fail-open (false) when the
  // toggles list cannot load — the switch defaults to on, and the
  // Command Centre explains itself when the switch is off.
  const [aiOff, setAiOff] = useState(false);
  const refreshSites = (): void => {
    api
      .listSites()
      .then((list) => setSites(list))
      .catch(() => {
        // Non-admins get 403 here; the switcher simply stays hidden.
      });
  };
  const [checking, setChecking] = useState(true);
  const [route, setRoute] = useState(routeFromHash());
  const [navOpen, setNavOpen] = useState(false);
  // P4 theme: cached choice first (no flash — main.tsx already applied it),
  // refined from the user profile once /api/auth/me resolves.
  const [theme, setTheme] = useState<ThemeId>(() => readCachedTheme() ?? "teal");
  const [themePersisted, setThemePersisted] = useState<ThemePersistence | "role-default" | null>(null);
  const [paletteOpen, setPaletteOpen] = useState(false);
  // Global search hits for the palette (contract §8): static entries
  // cover pages and actions; live results arrive via onPaletteQuery
  // below. Declared here, with the other hooks, so no hook sits after
  // the early returns further down.
  const [searchHits, setSearchHits] = useState<PaletteEntry[]>([]);
  const searchTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const searchSeq = useRef(0);
  // Set when session restore finds a forced password change pending:
  // the user is sent to sign-in with an explanation (see below).
  const [loginNotice, setLoginNotice] = useState<string | null>(null);

  useCommandPaletteHotkey(() => {
    if (user !== null) setPaletteOpen(true);
  });

  useEffect(() => {
    const onHash = (): void => {
      setRoute(routeFromHash());
      setNavOpen(false);
    };
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  // P2: a plugin activated/deactivated/removed on the Plugins page
  // re-reads the v3 list, so the School / Store / Community / SEO
  // nav groups appear or disappear without a reload.
  useEffect(() => {
    const onV3Changed = (): void => {
      void api
        .listV3Plugins()
        .then(({ plugins }) => setV3Plugins(plugins))
        .catch(() => setV3Plugins([]));
    };
    window.addEventListener("wordless:v3-plugins-changed", onV3Changed);
    return () => window.removeEventListener("wordless:v3-plugins-changed", onV3Changed);
  }, []);

  // Advanced Toggles: a flip on the Toggles page re-reads the AI
  // switch, so the AI nav item appears or disappears without a reload.
  useEffect(() => {
    const onTogglesChanged = (): void => {
      void api
        .listToggles()
        .then(({ toggles }) => {
          setAiOff(toggles.find((t) => t.id === "ai")?.enabled === false);
        })
        .catch(() => {
          // Fail-open: the AI nav stays visible.
        });
    };
    window.addEventListener("wordless:toggles-changed", onTogglesChanged);
    return () => window.removeEventListener("wordless:toggles-changed", onTogglesChanged);
  }, []);

  useEffect(() => {
    let cancelled = false;
    api
      .me()
      .then(async ({ user: me, mustChangePassword }) => {
        if (cancelled) return;
        if (mustChangePassword === true) {
          // Forced password change gate (P4, coordinator fix): a session
          // restored from /me must NOT bypass the forced-change step.
          // A temp-password session is not an admin session — revoke it
          // (best effort; the flag stays set server-side) and send the
          // user to sign-in with an explanation. The Login page's
          // forced-change step takes over after they sign in with the
          // temporary password; until then nothing in the admin loads.
          void api.logout().catch(() => {
            // The session may already be gone; the flag is what matters.
          });
          setLoginNotice(
            "Your password was reset — sign in with your temporary password, then set a new one before you can use the admin.",
          );
          setUser(null);
          return;
        }
        setUser(me);
        // /api/auth/me carries no theme field (User = id/login/email/
        // displayName/role/registered), so the effective theme comes from
        // the user profile — lib/theme.ts loadTheme() reads it from
        // GET /api/users/:id (UserProfile.theme), then the local fallback,
        // then the role default. Personal choice overrides role default.
        void loadTheme(me).then(({ theme: t, source }) => {
          if (cancelled) return;
          setTheme(t);
          setThemePersisted(source);
          applyTheme(t);
        });
        try {
          const s: Settings = await api.getSettings();
          if (!cancelled) {
            setSettings({ timezone: s.timezone, permalinkStructure: s.permalinkStructure, siteTitle: s.siteTitle });
          }
        } catch {
          // Settings need manage_options; editors can still use the admin.
          if (!cancelled) setSettings({ timezone: "UTC", permalinkStructure: "postname", siteTitle: "Wordless" });
        }
        if (!cancelled) refreshSites();
        void api
          .listV3Plugins()
          .then(({ plugins }) => {
            if (!cancelled) setV3Plugins(plugins);
          })
          .catch(() => {
            // v3 list unavailable: the strict gate hides the suites
            // (see suiteActive); the Plugins page shows the error.
            if (!cancelled) setV3Plugins([]);
          });
        void api
          .listToggles()
          .then(({ toggles }) => {
            if (!cancelled) setAiOff(toggles.find((t) => t.id === "ai")?.enabled === false);
          })
          .catch(() => {
            // Fail-open: the AI nav stays visible.
          });
      })
      .catch((err: unknown) => {
        if (!cancelled && !(err instanceof ApiError && err.status === 401)) {
          // Any failure to check the session → treat as logged out.
        }
        if (!cancelled) setUser(null);
      })
      .finally(() => {
        if (!cancelled) setChecking(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const go = (hash: string): void => {
    window.location.hash = hash;
  };

  const changeTheme = (id: ThemeId): void => {
    setTheme(id);
    applyTheme(id);
    if (user !== null) {
      void saveTheme(user.id, id).then(({ persisted }) => setThemePersisted(persisted));
    }
  };

  if (checking) {
    return (
      <div className="login-wrap">
        <div className="spinner-row">
          <span className="spinner" aria-hidden="true" />
          <span style={{ color: "rgba(255,255,255,0.75)" }}>Loading Wordless admin…</span>
        </div>
      </div>
    );
  }

  if (!user) {
    return (
      <LoginPage
        notice={loginNotice ?? undefined}
        onLoggedIn={(me) => {
          setLoginNotice(null);
          setUser(me);
          go("#/dashboard");
        }}
      />
    );
  }

  const logout = async (): Promise<void> => {
    try {
      await api.logout();
    } catch {
      // Ignore logout errors; the session cookie is cleared server-side on success.
    }
    setLoginNotice(null);
    setUser(null);
    go("#/login");
  };

  const [section, ...rest] = route.split("/");
  const tz = settings?.timezone ?? "UTC";
  const permalinkStructure = settings?.permalinkStructure ?? "postname";

  let page: React.ReactElement;
  switch (section) {
    case "posts":
      if (rest[0] === "new") {
        page = <WriterStudioPage type="post" settings={{ timezone: tz, permalinkStructure }} onDone={() => go("#/posts")} />;
      } else if (rest[0]) {
        page = (
          <WriterStudioPage
            type="post"
            postId={Number(rest[0])}
            settings={{ timezone: tz, permalinkStructure }}
            onDone={() => go("#/posts")}
          />
        );
      } else {
        page = <PostsPage type="post" timezone={tz} />;
      }
      break;
    case "pages":
      if (rest[0] === "new") {
        page = <WriterStudioPage type="page" settings={{ timezone: tz, permalinkStructure }} onDone={() => go("#/pages")} />;
      } else if (rest[0]) {
        page = (
          <WriterStudioPage
            type="page"
            postId={Number(rest[0])}
            settings={{ timezone: tz, permalinkStructure }}
            onDone={() => go("#/pages")}
          />
        );
      } else {
        page = <PostsPage type="page" timezone={tz} />;
      }
      break;
    case "builder":
      page = rest[0] ? <BuilderPage postId={Number(rest[0])} /> : <BuilderPage />;
      break;
    case "media":
      page = <MediaPage />;
      break;
    case "files":
      page = <FilesPage />;
      break;
    case "terms":
      page = <TermsPage />;
      break;
    case "comments":
      page = <CommentsPage timezone={tz} />;
      break;
    case "menus":
      page = <MenusPage />;
      break;
    case "users":
      page = <UsersPage currentUser={user} />;
      break;
    case "plugins":
      page = <PluginsPage />;
      break;
    case "capability-matrix":
      page = <CapabilityMatrixPage />;
      break;
    case "settings":
      page = <SettingsPage onSaved={setSettings} />;
      break;
    case "sites":
      page = <SitesPage onSitesChanged={refreshSites} />;
      break;
    case "health":
      page = <HealthPage />;
      break;
    case "activity":
      page = <ActivityPage timezone={tz} />;
      break;
    case "conversion":
      page = <ConversionPage />;
      break;
    case "themes":
      page = <ThemeEditorPage />;
      break;
    case "ai":
      page = <CommandCentrePage />;
      break;
    case "seo":
      // P2 route guard: the SEO page renders only while the SEO
      // plugin is active for this site.
      page = suiteActive("seo", v3Plugins) ? (
        <SeoPage />
      ) : (
        <InactivePluginNotice plugin="SEO" label="SEO" />
      );
      break;
    case "studio":
      page = <StudioPage />;
      break;
    case "commerce":
      // P2 route guard (see "seo").
      page = suiteActive("store", v3Plugins) ? (
        <CommercePage />
      ) : (
        <InactivePluginNotice plugin="Market" label="Store" />
      );
      break;
    case "integrations":
      page = <IntegrationsPage />;
      break;
    case "mail": // Mail (Package B): Settings > Mail
      page = <MailPage />;
      break;
    case "newsletter": // New-plugins #1: Newsletter
      page = suiteActive("newsletter", v3Plugins) ? (
        <NewsletterPage />
      ) : (
        <InactivePluginNotice plugin="Newsletter" label="Newsletter" />
      );
      break;
    case "forms": // New-plugins #1: Forms
      page = suiteActive("forms", v3Plugins) ? (
        <FormsPage />
      ) : (
        <InactivePluginNotice plugin="Forms" label="Forms" />
      );
      break;
    case "events": // New-plugins #1: Events & Bookings
      page = suiteActive("events", v3Plugins) ? (
        <EventsPage />
      ) : (
        <InactivePluginNotice plugin="Events" label="Events" />
      );
      break;
    case "membership": // New-plugins #2: Membership & Paywall
      page = suiteActive("membership", v3Plugins) ? (
        <MembershipPage />
      ) : (
        <InactivePluginNotice plugin="Membership" label="Membership" />
      );
      break;
    case "analytics": // New-plugins #2: Analytics
      page = suiteActive("analytics", v3Plugins) ? (
        <AnalyticsPage />
      ) : (
        <InactivePluginNotice plugin="Analytics" label="Analytics" />
      );
      break;
    case "notifications": // New-plugins #2: Notifications centre (kernel — always live)
      page = <NotificationsPage />;
      break;
    case "security":
      page = <SecurityPage />;
      break;
    case "social":
      // P2 route guard (see "seo").
      page = suiteActive("community", v3Plugins) ? (
        <SocialPage timezone={tz} />
      ) : (
        <InactivePluginNotice plugin="Socio" label="Community" />
      );
      break;
    case "school":
      // P2 route guard (see "seo").
      page = suiteActive("school", v3Plugins) ? (
        <SchoolPage timezone={tz} user={user} />
      ) : (
        <InactivePluginNotice plugin="Edu" label="School" />
      );
      break;
    case "domains":
      page = <DomainsPage siteId={siteId ?? 1} />;
      break;
    case "backup":
      page = <BackupPage />;
      break;
    case "import":
      page = <ImportPage />;
      break;
    case "dashboard":
    default:
      page = <DashboardPage timezone={tz} plugins={v3Plugins} />;
      break;
  }

  // Global search (docs/v3/08-dashboard-contract.md §8): the palette's
  // static entries cover pages and actions; live results for posts,
  // pages, products, courses and users arrive here, debounced, from
  // lib/globalSearch.ts. There is no kernel /api/search endpoint, so
  // the search fans out to the existing list endpoints; one failing
  // source just contributes nothing.
  const onPaletteQuery = (query: string): void => {
    if (searchTimer.current !== null) clearTimeout(searchTimer.current);
    const q = query.trim();
    if (q.length < 2) {
      setSearchHits([]);
      return;
    }
    searchTimer.current = setTimeout(() => {
      const seq = ++searchSeq.current;
      void globalSearch(q, {
        edu: suiteActive("school", v3Plugins),
        market: suiteActive("store", v3Plugins),
      }).then((hits) => {
        if (seq !== searchSeq.current) return; // a newer query won
        setSearchHits(
          hits.map((hit) => ({
            id: `search-${hit.id}`,
            label: hit.label,
            group: hit.group,
            icon: hit.icon,
            onSelect: () => go(hit.href),
          })),
        );
      });
    }, 250);
  };

  const paletteEntries: PaletteEntry[] = [
    ...NAV.filter((item) => item.hash !== "#/ai" || !aiOff).map((item) => ({
      id: `page-${item.label}`,
      label: item.label,
      group: item.group,
      icon: item.icon,
      onSelect: () => go(item.hash),
    })),
    { id: "action-new-post", label: "New post", group: "Actions", icon: "plus" as IconName, onSelect: () => go("#/posts/new") },
    { id: "action-logout", label: "Log out", group: "Actions", icon: "logout" as IconName, onSelect: () => void logout() },
  ];

  return (
    <ToastProvider>
    <div className={`app-shell${navOpen ? " nav-open" : ""}`}>
      {navOpen ? (
        <button
          type="button"
          className="sidebar-scrim"
          aria-label="Close navigation"
          onClick={() => setNavOpen(false)}
        />
      ) : null}
      <aside className="sidebar">
        <div className="brand">
          <LogoMark size={40} />
          <div className="wordmark">
            <h1>Wordless</h1>
            <p>{settings?.siteTitle ?? "Admin"}</p>
          </div>
        </div>
        <nav>
          {NAV_GROUP_ORDER.map((group) => {
            const items = NAV.filter(
              (item) =>
                item.group === group &&
                (item.suite === undefined || suiteActive(item.suite, v3Plugins)) &&
                (item.hash !== "#/ai" || !aiOff),
            );
            if (items.length === 0) return null;
            return (
              <div key={group}>
                <div className="nav-section">{group}</div>
                {items.map((item) => (
                  <a
                    key={item.hash}
                    href={item.hash}
                    className={section === item.hash.replace("#/", "") ? "active" : ""}
                  >
                    <Icon name={item.icon} size={18} />
                    {item.label}
                  </a>
                ))}
              </div>
            );
          })}
        </nav>
        <div className="side-foot">
          <div className="side-user">
            <span className="avatar" aria-hidden="true">
              {initials(user.displayName)}
            </span>
            <div style={{ minWidth: 0 }}>
              <div className="who-name">{user.displayName}</div>
              <div className="who-role">{user.role}</div>
            </div>
          </div>
          <button type="button" onClick={() => void logout()}>
            <Icon name="logout" size={16} />
            Log out
          </button>
          <a className="side-link" href="/" target="_blank" rel="noreferrer">
            View site <Icon name="external" size={14} />
          </a>
        </div>
      </aside>
      <div className="main">
        <header className="topbar">
          <button
            type="button"
            className="menu-btn icon-btn"
            aria-label="Open navigation"
            onClick={() => setNavOpen(true)}
          >
            <Icon name="menu" size={20} />
          </button>
          <h2>{pageTitle(route)}</h2>
          <span className="search-box input-icon">
            <Icon name="search" size={16} />
            <input
              type="search"
              placeholder="Search… (Ctrl+K)"
              aria-label="Search pages and commands"
              readOnly
              onFocus={() => setPaletteOpen(true)}
              onClick={() => setPaletteOpen(true)}
            />
          </span>
          <a className="view-site" href="/" target="_blank" rel="noreferrer">
            <Icon name="external" size={14} /> <span>View site</span>
          </a>
          {sites.length > 0 ? (
            <span className="theme-switcher">
              <label htmlFor="site-select">Site</label>
              <select
                id="site-select"
                aria-label="Current site"
                value={String(siteId ?? 1)}
                onChange={(e) => {
                  const id = Number(e.target.value);
                  setSiteIdState(id === 1 ? null : id);
                  setCurrentSite(id === 1 ? null : id);
                  // Reload so settings, posts, media and every other
                  // page re-fetch under the new site.
                  window.location.reload();
                }}
              >
                {sites.map((site) => (
                  <option key={site.id} value={site.id}>
                    {site.title}
                    {site.slug === "" ? "" : ` (/${site.slug})`}
                  </option>
                ))}
              </select>
            </span>
          ) : null}
          <span className="theme-switcher">
            <label htmlFor="theme-select">Theme</label>
            <select
              id="theme-select"
              aria-label="Dashboard theme"
              value={theme}
              onChange={(e) => changeTheme(e.target.value as ThemeId)}
            >
              {THEMES.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name}
                </option>
              ))}
            </select>
            {themePersisted === "local" ? (
              <span
                className="theme-note"
                title="The profile endpoint (PUT /api/users/:id/profile) is not reachable from here yet — your theme is saved in this browser for now."
              >
                Saved locally
              </span>
            ) : null}
          </span>
          <span className="who">
            <span className="avatar light" aria-hidden="true">
              {initials(user.displayName)}
            </span>
            <span className="who-name">{user.login}</span>
          </span>
        </header>
        <main className="content">
          <Suspense
            fallback={
              <div className="spinner-row">
                <span className="spinner" aria-hidden="true" />
                <span>Loading page…</span>
              </div>
            }
          >
            {page}
          </Suspense>
        </main>
      </div>
      {/* P1 phone-first: bottom navigation. Desktop keeps the left nav. */}
      <nav className="bottom-nav" aria-label="Primary">
        {BOTTOM_NAV.map((item) => (
          <a
            key={item.hash}
            href={item.hash}
            className={section === item.hash.replace("#/", "").replace("/new", "") ? "active" : ""}
          >
            <Icon name={item.icon} size={20} />
            {item.label}
          </a>
        ))}
        <button type="button" onClick={() => setNavOpen(true)} aria-label="Open menu">
          <Icon name="menu" size={20} />
          Menu
        </button>
      </nav>
    </div>
    <CommandPalette
      open={paletteOpen}
      onClose={() => setPaletteOpen(false)}
      entries={paletteEntries}
      extraEntries={searchHits}
      onQueryChange={onPaletteQuery}
      placeholder="Search posts, pages, products, courses, users…"
    />
    </ToastProvider>
  );
}

function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return "W";
  const first = parts[0]?.[0] ?? "W";
  const last = parts.length > 1 ? (parts[parts.length - 1]?.[0] ?? "") : "";
  return (first + last).toUpperCase();
}
