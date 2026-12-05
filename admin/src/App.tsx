import { Suspense, useEffect, useMemo, useRef, useState } from "react";
import { api, ApiError, getCurrentSiteId, setCurrentSite } from "./lib/api";
import type { Settings, Site, User, V3Plugin } from "./lib/types";
import { NAV, navGroups, readVisitCounts, recordVisit, suiteActive, topFrequent } from "./lib/nav";
import type { NavItem } from "./lib/nav";
import { lazyPage } from "./lib/lazyRetry";
import { PageErrorBoundary } from "./components/ErrorBoundary";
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
const PostsPage = lazyPage(() => import("./pages/Posts").then((m) => ({ default: m.PostsPage })));
const WriterStudioPage = lazyPage(() => import("./pages/WriterStudio").then((m) => ({ default: m.WriterStudioPage })));
const MediaPage = lazyPage(() => import("./pages/Media").then((m) => ({ default: m.MediaPage })));
const TermsPage = lazyPage(() => import("./pages/Terms").then((m) => ({ default: m.TermsPage })));
const CommentsPage = lazyPage(() => import("./pages/Comments").then((m) => ({ default: m.CommentsPage })));
const MenusPage = lazyPage(() => import("./pages/Menus").then((m) => ({ default: m.MenusPage })));
const UsersPage = lazyPage(() => import("./pages/Users").then((m) => ({ default: m.UsersPage })));
const PluginsPage = lazyPage(() => import("./pages/Plugins").then((m) => ({ default: m.PluginsPage })));
const SettingsPage = lazyPage(() => import("./pages/Settings").then((m) => ({ default: m.SettingsPage })));
const DomainsPage = lazyPage(() => import("./pages/Domains").then((m) => ({ default: m.DomainsPage })));
const HealthPage = lazyPage(() => import("./pages/Health").then((m) => ({ default: m.HealthPage })));
const ActivityPage = lazyPage(() => import("./pages/Activity").then((m) => ({ default: m.ActivityPage })));
const ConversionPage = lazyPage(() => import("./pages/Conversion").then((m) => ({ default: m.ConversionPage })));
const ThemeEditorPage = lazyPage(() => import("./pages/ThemeEditor").then((m) => ({ default: m.ThemeEditorPage })));
const LayoutEditorPage = lazyPage(() => import("./pages/LayoutEditor").then((m) => ({ default: m.LayoutEditorPage })));
const CommandCentrePage = lazyPage(() => import("./pages/CommandCentre").then((m) => ({ default: m.CommandCentrePage })));
const SeoPage = lazyPage(() => import("./pages/Seo").then((m) => ({ default: m.SeoPage })));
const StudioPage = lazyPage(() => import("./pages/Studio").then((m) => ({ default: m.StudioPage })));
const CommercePage = lazyPage(() => import("./pages/Commerce").then((m) => ({ default: m.CommercePage })));
const IntegrationsPage = lazyPage(() => import("./pages/Integrations").then((m) => ({ default: m.IntegrationsPage })));
const MailPage = lazyPage(() => import("./pages/Mail").then((m) => ({ default: m.MailPage }))); // Mail (Package B): Settings > Mail, kernel mail service
const NewsletterPage = lazyPage(() => import("./pages/Newsletter").then((m) => ({ default: m.NewsletterPage }))); // New-plugins #1
const FormsPage = lazyPage(() => import("./pages/Forms").then((m) => ({ default: m.FormsPage }))); // New-plugins #1
const PollsPage = lazyPage(() => import("./pages/Polls").then((m) => ({ default: m.PollsPage }))); // Polls plugin
const EventsPage = lazyPage(() => import("./pages/Events").then((m) => ({ default: m.EventsPage }))); // New-plugins #1
const MembershipPage = lazyPage(() => import("./pages/Membership").then((m) => ({ default: m.MembershipPage }))); // New-plugins #2
const AnalyticsPage = lazyPage(() => import("./pages/Analytics").then((m) => ({ default: m.AnalyticsPage }))); // New-plugins #2
const AdsPage = lazyPage(() => import("./pages/Ads").then((m) => ({ default: m.AdsPage }))); // Ads (docs/v3/10-ads-contract.md)
const NotificationsPage = lazyPage(() => import("./pages/Notifications").then((m) => ({ default: m.NotificationsPage }))); // New-plugins #2 (kernel)
const SecurityPage = lazyPage(() => import("./pages/Security").then((m) => ({ default: m.SecurityPage })));
const BackupPage = lazyPage(() => import("./pages/Backup").then((m) => ({ default: m.BackupPage })));
const CapabilityMatrixPage = lazyPage(() => import("./pages/CapabilityMatrix").then((m) => ({ default: m.CapabilityMatrixPage }))); // P4: theme × plugin capability matrix
const ImportPage = lazyPage(() => import("./pages/Import").then((m) => ({ default: m.ImportPage })));
const FilesPage = lazyPage(() => import("./pages/Files").then((m) => ({ default: m.FilesPage })));
const SocialPage = lazyPage(() => import("./pages/Social").then((m) => ({ default: m.SocialPage })));
const SchoolPage = lazyPage(() => import("./pages/School").then((m) => ({ default: m.SchoolPage })));
const BuilderPage = lazyPage(() => import("./pages/Builder").then((m) => ({ default: m.BuilderPage })));
const SitesPage = lazyPage(() => import("./pages/Sites").then((m) => ({ default: m.SitesPage })));

export interface AppSettings {
  timezone: string;
  permalinkStructure: string;
  siteTitle: string;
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

/** Which sidebar groups start collapsed, remembered in this browser. */
const COLLAPSED_KEY = "wl_nav_collapsed";
function readCollapsedGroups(): string[] {
  try {
    const raw = window.localStorage.getItem(COLLAPSED_KEY);
    const parsed: unknown = raw === null ? null : JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.filter((g): g is string => typeof g === "string") : ["Settings"];
  } catch {
    return ["Settings"];
  }
}

function saveCollapsedGroups(groups: string[]): void {
  try {
    window.localStorage.setItem(COLLAPSED_KEY, JSON.stringify(groups));
  } catch {
    // Private mode etc. — collapsing just lasts the session.
  }
}

/** One sidebar row: its own icon in a chip, label, and a filled
 *  active state — not just the old 3px bar. */
function SidebarLink({ item, active }: { item: NavItem; active: boolean }): React.ReactElement {
  return (
    <a href={item.hash} className={active ? "active" : ""} title={item.hint}>
      <span className="nav-ic" aria-hidden="true">
        <Icon name={item.icon} size={18} />
      </span>
      <span className="nav-label">{item.label}</span>
    </a>
  );
}

/** A suite page whose plugin is not active: greyed, tagged, and
 *  pointing at Plugins — the page itself stays gated (see the route
 *  guards), so this link never pretends the page is open. */
function InactiveSidebarLink({ item }: { item: NavItem }): React.ReactElement {
  return (
    <a
      href="#/plugins"
      className="nav-inactive"
      title={`${item.label} is not active on this site — activate it in Plugins`}
    >
      <span className="nav-ic" aria-hidden="true">
        <Icon name={item.icon} size={18} />
      </span>
      <span className="nav-label">{item.label}</span>
      <span className="nav-tag">Inactive</span>
    </a>
  );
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
  const section = route.split("/")[0] ?? "dashboard";
  // Sidebar groups: collapsible, remembered in this browser. Settings
  // starts collapsed — it holds twelve items and the count on its
  // header says so, so nothing is hidden without a signpost.
  const [collapsedGroups, setCollapsedGroups] = useState<string[]>(() => readCollapsedGroups());
  // Often used: the pages this browser opens most, most-visited first.
  const [frequent, setFrequent] = useState<NavItem[]>(() => topFrequent(readVisitCounts()));
  // Phone navigation sheet (replaces the old drawer that dumped the
  // whole desktop list): search, create actions, then the groups.
  const [sheetOpen, setSheetOpen] = useState(false);
  const [sheetQuery, setSheetQuery] = useState("");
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
      setSheetOpen(false);
      setSheetQuery("");
    };
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  // Every page opened is a vote for "Often used" (see lib/nav.ts —
  // counts live in this browser only, and only real nav pages count).
  useEffect(() => {
    recordVisit(`#/${section}`);
    setFrequent(topFrequent(readVisitCounts()));
  }, [section]);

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

  const [, ...rest] = route.split("/");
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
    case "layout-editor":
      page = <LayoutEditorPage />;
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
    case "polls": // Polls plugin
      page = suiteActive("polls", v3Plugins) ? (
        <PollsPage />
      ) : (
        <InactivePluginNotice plugin="Polls" label="Polls" />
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
    case "ads": // Ads (docs/v3/10-ads-contract.md)
      page = suiteActive("ads", v3Plugins) ? (
        <AdsPage />
      ) : (
        <InactivePluginNotice plugin="Ads" label="Ads" />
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

  const toggleGroup = (group: string): void => {
    setCollapsedGroups((prev) => {
      const next = prev.includes(group) ? prev.filter((g) => g !== group) : [...prev, group];
      saveCollapsedGroups(next);
      return next;
    });
  };

  // The grouped navigation, shared by the desktop sidebar and the
  // phone sheet. Groups collapse (with a count on the header, so a
  // closed group still says how much is inside); inactive suite
  // items show greyed with an "Inactive" tag. With a filter query
  // the groups open up and only matching pages show.
  const renderNavGroups = (filter?: string): React.ReactNode => {
    const q = (filter ?? "").trim().toLowerCase();
    const groups = navGroups(v3Plugins, aiOff);
    const matches = (item: NavItem): boolean =>
      q === "" || item.label.toLowerCase().includes(q) || (item.hint ?? "").toLowerCase().includes(q);
    const isActive = (item: NavItem): boolean => section === item.hash.replace("#/", "");
    return (
      <>
        {q === "" && frequent.length > 0 ? (
          <div key="__frequent">
            <div className="nav-section nav-section-static">Often used</div>
            {frequent.map((item) => (
              <SidebarLink key={item.hash} item={item} active={isActive(item)} />
            ))}
          </div>
        ) : null}
        {groups.map((g) => {
          const items = g.items.filter(matches);
          const inactive = g.inactive.filter(matches);
          if (items.length === 0 && inactive.length === 0) return null;
          const collapsed = q === "" && collapsedGroups.includes(g.group);
          const count = g.items.length + g.inactive.length;
          return (
            <div key={g.group}>
              {q === "" ? (
                <button
                  type="button"
                  className="nav-section"
                  aria-expanded={!collapsed}
                  onClick={() => toggleGroup(g.group)}
                >
                  <Icon
                    name="chevronDown"
                    size={14}
                    className={collapsed ? "nav-chevron nav-chevron-collapsed" : "nav-chevron"}
                  />
                  <span className="nav-section-label">{g.group}</span>
                  <span className="nav-count">{count}</span>
                </button>
              ) : (
                <div className="nav-section nav-section-static">{g.group}</div>
              )}
              {collapsed ? null : (
                <>
                  {items.map((item) => (
                    <SidebarLink key={item.hash} item={item} active={isActive(item)} />
                  ))}
                  {inactive.map((item) => (
                    <InactiveSidebarLink key={item.hash} item={item} />
                  ))}
                </>
              )}
            </div>
          );
        })}
      </>
    );
  };

  return (
    <ToastProvider>
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <LogoMark size={40} />
          <div className="wordmark">
            <h1>Wordless</h1>
            <p>{settings?.siteTitle ?? "Admin"}</p>
          </div>
        </div>
        <nav aria-label="Main">{renderNavGroups()}</nav>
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
            onClick={() => setSheetOpen(true)}
          >
            <Icon name="menu" size={20} />
          </button>
          <h2>{pageTitle(route)}</h2>
          <button
            type="button"
            className="topbar-search-btn icon-btn"
            aria-label="Search pages and commands"
            onClick={() => setPaletteOpen(true)}
          >
            <Icon name="search" size={20} />
          </button>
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
          <PageErrorBoundary resetKey={route}>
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
          </PageErrorBoundary>
        </main>
      </div>
      {/* Phone navigation: four everyday jobs on the bottom bar, and a
        Menu button that opens a real sheet — search, create actions,
        often-used pages, then the groups — instead of dumping the
        whole desktop list. */}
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
        <button type="button" onClick={() => setSheetOpen(true)} aria-label="Open menu" aria-expanded={sheetOpen}>
          <Icon name="menu" size={20} />
          Menu
        </button>
      </nav>
      {sheetOpen ? (
        <>
          <button
            type="button"
            className="sheet-scrim"
            aria-label="Close navigation"
            onClick={() => setSheetOpen(false)}
          />
          <div className="mobile-sheet" role="dialog" aria-modal="true" aria-label="Navigation">
            <div className="sheet-grab" aria-hidden="true" />
            <span className="sheet-search input-icon">
              <Icon name="search" size={16} />
              <input
                type="search"
                placeholder="Search pages…"
                aria-label="Search pages"
                value={sheetQuery}
                onChange={(e) => setSheetQuery(e.target.value)}
                autoFocus
              />
            </span>
            <button
              type="button"
              className="sheet-search-all"
              onClick={() => {
                setSheetOpen(false);
                setPaletteOpen(true);
              }}
            >
              <Icon name="search" size={16} /> Search everything — posts, products, users…
            </button>
            <div className="sheet-create">
              <span className="sheet-create-label">Create</span>
              <a href="#/posts/new">
                <Icon name="plus" size={16} /> New post
              </a>
              <a href="#/pages/new">
                <Icon name="fileText" size={16} /> New page
              </a>
              <a href="#/media">
                <Icon name="upload" size={16} /> Upload media
              </a>
            </div>
            {/* View site lives here on phones: the top bar drops it
              below 760 px so the bar fits the screen (mobile-fit fix). */}
            <a className="sheet-search-all" href="/" target="_blank" rel="noreferrer">
              <Icon name="external" size={16} /> View site
            </a>
            <nav className="sheet-nav" aria-label="Main">
              {renderNavGroups(sheetQuery)}
            </nav>
          </div>
        </>
      ) : null}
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
