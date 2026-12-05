/**
 * Minimal fetch wrapper for the Wordless JSON envelope
 * `{ ok, data, error }`. Same-origin credentials so the session cookie
 * (`wordless_session`) is sent. Throws ApiError on non-OK responses.
 */
import type {
  AgentInfo,
  AiApproval,
  AiApprovalList,
  AiMode,
  AiModeResponse,
  AiProvidersResponse,
  AiTask,
  AiTaskList,
  AltTextSuggestion,
  AnalyticsStatus,
  AnalyticsSummary,
  AdSettings,
  AdUnit,
  AdPlacementInventory,
  CalendarPost,
  ChannelStatus,
  EntityRevision,
  KernelNotification,
  MembershipPlan,
  MembershipSubscription,
  MyMembership,
  BindingStatus,
  ContentCalendar,
  ContentTemplate,
  ConversionJob,
  ConversionJobList,
  ExtensionDetail,
  ExtensionLoadResult,
  ExtensionLogList,
  ExtensionPermissions,
  ExtensionPermissionsResult,
  ExtensionRecord,
  ExtensionRunList,
  ExtensionRuntimeList,
  ExtensionScript,
  ExtensionStatusResult,
  ExtensionUnloadResult,
  FileEntry,
  FileListResult,
  IntegrationInfo,
  MailDnsGuidance,
  MailLogList,
  MailQueueList,
  MailRetryOutcome,
  MailSendOutcome,
  MailSettings,
  MailStatus,
  MailTemplateInfo,
  MarketplaceExtension,
  MediaItem,
  MemoryEntry,
  MemoryList,
  NotFoundList,
  Order,
  OrderList,
  OrderTransitionResult,
  PaymentProviderInfo,
  PluginCompatibilityReport,
  PluginSummary,
  Post,
  PostSeo,
  PreviewToken,
  Product,
  ProductList,
  ProviderInfo,
  RedirectList,
  RedirectRecord,
  RevisionDiff,
  SearchSuggestions,
  SelectedPayment,
  SiteSetupPlan,
  WriterAssistResult,
  CwvBudgets,
  SeoAnalysis,
  SeoAuditRun,
  SeoImportResult,
  SeoJsonLdPreview,
  SeoSitemapFile,
  Settings,
  Site,
  ShippingMethod,
  ShippingZone,
  SiteDomains,
  SubdomainCheck,
  ToggleList,
  ToggleView,
  TaxRate,
  TaxSettings,
  Term,
  TermList,
  ThemeDetail,
  ThemeRecord,
  ThemeVariation,
  User,
  UserProfile,
  V3Activation,
  V3Plugin,
  DomainRecord,
  WebhookLogList,
  WooAttribute,
  WooCustomer,
  WooImportReport,
  WooProduct,
  WooVariation,
  ZoneWithMethods,
  Coupon,
  NewsletterCampaign,
  NewsletterList,
  NewsletterSeries,
  NewsletterStats,
  NewsletterSubscriber,
  WordlessForm,
  FormEntry,
  FormField,
  WordlessPoll,
  PollResults,
  WordlessEvent,
  EventSlot,
  EventBooking,
} from "./types";
import type { BuilderPalette, ExtensionWidget, PreviewResult } from "./builder";
import type { HeaderFooterConfig, LayoutsResponse } from "./layouts";

export class ApiError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

interface Envelope<T> {
  ok: boolean;
  data?: T;
  error?: { code?: string; message?: string };
}

// P12 multisite: the admin acts on one site at a time. The selected
// site id persists in localStorage (`wl_site`) and is sent as the
// `X-Wordless-Site` header on every API call, so the admin context
// follows the selected site everywhere. Null = main site (id 1);
// the header is omitted then, and the server defaults to site 1.
const SITE_STORAGE_KEY = "wl_site";

let currentSiteId: number | null = (() => {
  try {
    const raw = window.localStorage.getItem(SITE_STORAGE_KEY);
    const n = raw === null ? NaN : Number(raw);
    return Number.isInteger(n) && n >= 1 ? n : null;
  } catch {
    return null;
  }
})();

export function getCurrentSiteId(): number | null {
  return currentSiteId;
}

export function setCurrentSite(id: number | null): void {
  currentSiteId = id;
  try {
    if (id === null) window.localStorage.removeItem(SITE_STORAGE_KEY);
    else window.localStorage.setItem(SITE_STORAGE_KEY, String(id));
  } catch {
    // Private mode etc. — the in-memory value still applies this session.
  }
}

import { fetchWithTimeout, isTimeoutError } from "./http";

/** Every API call stops after 15s instead of hanging forever — a
 *  stalled call surfaces an error the page can show (and, for GETs,
 *  one retry) rather than an eternal skeleton. Calls that genuinely
 *  take longer (AI work, sending a campaign, running a conversion)
 *  pass their own `timeoutMs`. */
const DEFAULT_TIMEOUT_MS = 15_000;
const SLOW_TIMEOUT_MS = 120_000;

export interface RequestOptions {
  timeoutMs?: number;
}

async function request<T>(path: string, init?: RequestInit, opts?: RequestOptions): Promise<T> {
  const timeoutMs = opts?.timeoutMs ?? DEFAULT_TIMEOUT_MS;
  const method = init?.method ?? "GET";
  // GETs are safe to repeat; a write is never retried — the first
  // attempt may have landed server-side.
  const attempts = method === "GET" ? 2 : 1;
  let lastError: unknown = null;
  for (let attempt = 0; attempt < attempts; attempt++) {
    try {
      const res = await fetchWithTimeout(
        path,
        {
          credentials: "same-origin",
          headers: {
            "Content-Type": "application/json",
            ...(currentSiteId !== null ? { "X-Wordless-Site": String(currentSiteId) } : {}),
            ...(init?.headers ?? {}),
          },
          ...init,
        },
        timeoutMs,
      );
      let body: Envelope<T>;
      try {
        body = (await res.json()) as Envelope<T>;
      } catch {
        throw new ApiError(res.status, `Request failed (${res.status}).`);
      }
      if (!res.ok || !body.ok) {
        throw new ApiError(res.status, body.error?.message ?? `Request failed (${res.status}).`);
      }
      return body.data as T;
    } catch (err) {
      lastError = err;
      // A server answer (ApiError) is final. A dropped connection or
      // a stall is worth one more try, after a short pause.
      const retryable = err instanceof TypeError || isTimeoutError(err);
      if (attempt + 1 < attempts && retryable) {
        await new Promise((resolve) => setTimeout(resolve, 500));
        continue;
      }
      if (isTimeoutError(err)) {
        throw new ApiError(0, "The server took too long to answer. Check your connection and try again.");
      }
      throw err;
    }
  }
  throw lastError instanceof Error ? lastError : new Error("Request failed.");
}

export const api = {
  get<T>(path: string): Promise<T> {
    return request<T>(path);
  },
  post<T>(path: string, data?: unknown): Promise<T> {
    return request<T>(path, { method: "POST", body: data === undefined ? undefined : JSON.stringify(data) });
  },
  put<T>(path: string, data: unknown): Promise<T> {
    return request<T>(path, { method: "PUT", body: JSON.stringify(data) });
  },
  del<T>(path: string): Promise<T> {
    return request<T>(path, { method: "DELETE" });
  },

  me(): Promise<{ user: User; mustChangePassword?: boolean }> {
    return request<{ user: User; mustChangePassword?: boolean }>("/api/auth/me");
  },
  login(login: string, password: string, totp?: string): Promise<{ user: User; mustChangePassword?: boolean }> {
    return request<{ user: User; mustChangePassword?: boolean }>("/api/auth/login", {
      method: "POST",
      body: JSON.stringify({ login, password, ...(totp !== undefined ? { totp } : {}) }),
    });
  },
  logout(): Promise<{ loggedOut: boolean }> {
    return request<{ loggedOut: boolean }>("/api/auth/logout", { method: "POST" });  },

  // ------------------------------------------------------- P12 sites
  listSites(): Promise<Site[]> {
    return request<Site[]>("/api/sites");
  },
  currentSite(): Promise<Site> {
    return request<Site>("/api/sites/current");
  },
  createSite(slug: string, title: string): Promise<Site> {
    return request<Site>("/api/sites", { method: "POST", body: JSON.stringify({ slug, title }) });
  },
  updateSite(id: number, patch: { title?: string; status?: string }): Promise<Site> {
    return request<Site>(`/api/sites/${id}`, { method: "PUT", body: JSON.stringify(patch) });
  },
  deleteSite(id: number): Promise<{ deleted: boolean; deletedPosts: number }> {
    return request<{ deleted: boolean; deletedPosts: number }>(`/api/sites/${id}`, { method: "DELETE" });
  },
  getSiteOption<T = unknown>(id: number, key: string): Promise<{ key: string; value: T }> {
    return request<{ key: string; value: T }>(`/api/sites/${id}/options/${encodeURIComponent(key)}`);
  },
  /** The active theme's shipped default widget layout (11 §5) — the
   *  Layout editor's starting document on a fresh site. 404s when
   *  the theme ships none (only Azuranook does so far). */
  getDefaultLayout(): Promise<{ theme: string; layout: unknown }> {
    return request<{ theme: string; layout: unknown }>("/api/themes/default-layout");
  },
  setSiteOption(id: number, key: string, value: unknown): Promise<{ key: string; value: unknown }> {
    return request<{ key: string; value: unknown }>(`/api/sites/${id}/options/${encodeURIComponent(key)}`, {
      method: "PUT",
      body: JSON.stringify({ value }),
    });
  },
  deleteSiteOption(id: number, key: string): Promise<{ key: string; deleted: boolean }> {
    return request<{ key: string; deleted: boolean }>(`/api/sites/${id}/options/${encodeURIComponent(key)}`, {
      method: "DELETE",
    });
  },

  /** P4: the signed-in user changes their own password. The API clears
   *  the forced-change flag, revokes every session and clears the
   *  session cookie — the client must sign in again afterwards. */
  changePassword(currentPassword: string, newPassword: string): Promise<{ changed: boolean }> {
    return request<{ changed: boolean }>("/api/auth/change-password", {
      method: "POST",
      body: JSON.stringify({ currentPassword, newPassword }),
    });
  },

  /** P4: full profile for one user (own profile, or any user with
   *  edit_users). Carries bio, avatarId, theme, mustChangePassword. */
  getUserProfile(id: number): Promise<UserProfile> {
    return request<UserProfile>(`/api/users/${id}`);
  },
  /** P4: edit a profile. Only the fields present are changed; avatarId
   *  null clears the avatar. A user may edit their own profile;
   *  editing another user's needs edit_users. */
  updateUserProfile(
    id: number,
    patch: { displayName?: string; email?: string; bio?: string; avatarId?: number | null; theme?: string },
  ): Promise<UserProfile> {
    return request<UserProfile>(`/api/users/${id}/profile`, { method: "PUT", body: JSON.stringify(patch) });
  },

  /** P4: terms. listTerms returns the paginated TermList; setPostTerms
   *  replaces a post's terms in one taxonomy (termIds are
   *  termTaxonomyIds, as returned by listTerms). */
  listTerms(taxonomy: string, page = 1, perPage = 100): Promise<TermList> {
    return request<TermList>(`/api/terms?taxonomy=${encodeURIComponent(taxonomy)}&page=${page}&per_page=${perPage}`);
  },
  createTerm(name: string, taxonomy: string, slug?: string): Promise<Term> {
    return request<Term>("/api/terms", {
      method: "POST",
      body: JSON.stringify({ name, taxonomy, ...(slug !== undefined ? { slug } : {}) }),
    });
  },
  getPostTerms(postId: number, taxonomy?: string): Promise<Term[]> {
    const q = taxonomy !== undefined ? `?taxonomy=${encodeURIComponent(taxonomy)}` : "";
    return request<Term[]>(`/api/posts/${postId}/terms${q}`);
  },
  setPostTerms(postId: number, taxonomy: string, termIds: number[]): Promise<Term[]> {
    return request<Term[]>(`/api/posts/${postId}/terms`, {
      method: "POST",
      body: JSON.stringify({ taxonomy, termIds }),
    });
  },

  /** P4: one media item by id (avatar / featured-image display). */
  getMedia(id: number): Promise<MediaItem> {
    return request<MediaItem>(`/api/media/${id}`);
  },

  /** P1 (04 §5): set or clear a post's featured image through the
   *  dedicated endpoint. `null` clears it (deletes `_thumbnail_id`).
   *  Returns the post with `featuredImageId` attached. */
  setFeaturedImage(postId: number, featuredImageId: number | null): Promise<Post> {
    return request<Post>(`/api/posts/${postId}/featured-image`, {
      method: "PUT",
      body: JSON.stringify({ featuredImageId }),
    });
  },

  /** P4: line diff between two revisions. */
  getRevisionDiff(fromId: number, toId: number): Promise<RevisionDiff> {
    return request<RevisionDiff>(`/api/revisions/${fromId}/diff/${toId}`);
  },

  /** Kernel 3: the single revision history for products and
   *  courses (`wl_entity_revisions` — who changed what and when).
   *  Posts keep the wp_posts history (Writer Studio version
   *  history). */
  listEntityRevisions(kind: "product" | "course", id: number): Promise<EntityRevision[]> {
    return request<EntityRevision[]>(`/api/revisions/${kind}/${id}`);
  },
  /** Kernel 3: restore a product revision. The pre-restore product
   *  is snapshotted server-side, so the restore is itself undoable. */
  restoreEntityRevision(revisionId: number): Promise<Product> {
    return request<Product>(`/api/revisions/entity/${revisionId}/restore`, { method: "POST" });
  },
  /** Kernel 3: course revisions live in the school worker (the main
   *  Worker does not link wordless-school), proxied under the same
   *  origin at /api/school/*. */
  listCourseRevisions(id: number): Promise<EntityRevision[]> {
    return request<EntityRevision[]>(`/api/school/courses/${id}/revisions`);
  },
  restoreCourseRevision(id: number, revisionId: number): Promise<unknown> {
    return request<unknown>(`/api/school/courses/${id}/revisions/${revisionId}/restore`, {
      method: "POST",
    });
  },

  getSettings(): Promise<Settings> {
    return request<Settings>("/api/settings");
  },
  updateSettings(patch: Partial<Settings>): Promise<Settings> {
    return request<Settings>("/api/settings", { method: "PUT", body: JSON.stringify(patch) });
  },

  /** Multipart media upload (no JSON content-type; the browser sets it).
   *  Kernel 3: `decorative` marks the image as needing no alt text —
   *  an explicit opt-in, never inferred. An upload with no alt and no
   *  decorative flag is accepted but flagged `altMissing`. */
  async uploadMedia(file: File, opts?: { title?: string; alt?: string; decorative?: boolean }): Promise<MediaItem> {
    const form = new FormData();
    form.append("file", file);
    if (opts?.title) form.append("title", opts.title);
    if (opts?.alt) form.append("alt", opts.alt);
    if (opts?.decorative) form.append("decorative", "true");
    const res = await fetch("/api/media", { method: "POST", credentials: "same-origin", body: form });
    const body = (await res.json()) as Envelope<MediaItem>;
    if (!res.ok || !body.ok) {
      throw new ApiError(res.status, body.error?.message ?? `Upload failed (${res.status}).`);
    }
    return body.data as MediaItem;
  },

  /** Kernel 3: set (or clear) one media item's alt text. Clearing
   *  it flags the item `altMissing` again — the flag, not a silent
   *  auto-fill, is the enforcement. */
  updateMediaAlt(id: number, alt: string): Promise<MediaItem> {
    return request<MediaItem>(`/api/media/${id}`, {
      method: "PUT",
      body: JSON.stringify({ alt }),
    });
  },

  /** Kernel 3: AI alt-text suggestion for one media item. A
   *  suggestion only — apply it with `updateMediaAlt`. Fails with
   *  503 `ai_not_configured` when no provider is set up. */
  suggestMediaAlt(id: number): Promise<AltTextSuggestion> {
    return request<AltTextSuggestion>(`/api/ai/media/${id}/alt-text`, { method: "POST" });
  },

  /** Kernel 3: search suggestions from the indexed search
   *  (`GET /api/search/suggest`). */
  searchSuggest(q: string): Promise<SearchSuggestions> {
    return request<SearchSuggestions>(`/api/search/suggest?q=${encodeURIComponent(q)}`);
  },

  /** Kernel 3: notification channels (GET /api/mail/channels) —
   *  Mail live, SMS (Termii) and WhatsApp designed (P5). */
  getMailChannels(): Promise<ChannelStatus[]> {
    return request<ChannelStatus[]>("/api/mail/channels");
  },

  /** Conversion jobs (Milestone 4): list, one job, start a fixture job, upload a PHP file. */
  listConversionJobs(): Promise<ConversionJobList> {
    return request<ConversionJobList>("/api/conversion/jobs");
  },
  getConversionJob(id: string): Promise<ConversionJob> {
    return request<ConversionJob>(`/api/conversion/jobs/${encodeURIComponent(id)}`);
  },
  startFixtureJob(fixture: string): Promise<ConversionJob> {
    return request<ConversionJob>("/api/conversion/jobs", {
      method: "POST",
      body: JSON.stringify({ fixture }),
    }, { timeoutMs: SLOW_TIMEOUT_MS });
  },
  async uploadPhpFile(file: File): Promise<ConversionJob> {
    const form = new FormData();
    form.append("file", file);
    const res = await fetch("/api/conversion/jobs", { method: "POST", credentials: "same-origin", body: form });
    const body = (await res.json()) as Envelope<ConversionJob>;
    if (!res.ok || !body.ok) {
      throw new ApiError(res.status, body.error?.message ?? `Conversion failed (${res.status}).`);
    }
    return body.data as ConversionJob;
  },
  listExtensions(): Promise<ExtensionRecord[]> {
    return request<ExtensionRecord[]>("/api/extensions");
  },

  /** P6: the sandboxed extension runtime (GET /api/extensions/runtime).
   *  NOTE: GET /api/extensions itself stays the P3 route (an array of
   *  ExtensionRecord) — the router returns the first matching
   *  registration, so the runtime list lives at /runtime.
   *  route returns `{ loaded, installed }` — loaded instances (with
   *  runtime status + granted permissions) plus installed extensions
   *  that are not loaded yet. `listExtensions()` above is untouched:
   *  it still returns the P3 array from GET /api/extensions. */
  listExtensionRuntime(): Promise<ExtensionRuntimeList> {
    return request<ExtensionRuntimeList>("/api/extensions/runtime");
  },
  /** P6: one loaded instance (GET /api/extensions/:slug). 404 when the
   *  extension is not loaded. */
  getExtension(slug: string): Promise<ExtensionDetail> {
    return request<ExtensionDetail>(`/api/extensions/${encodeURIComponent(slug)}`);
  },
  /** P6: load an extension into the sandbox (POST
   *  /api/extensions/:slug/load) with NO body — the admin never knows
   *  a devUrl; in production the resolver uses the published service
   *  binding or dispatch namespace. A refusal is HTTP 200 with
   *  `loaded: false` plus `reasons` and `blockedFiles`. */
  loadExtension(slug: string): Promise<ExtensionLoadResult> {
    return request<ExtensionLoadResult>(`/api/extensions/${encodeURIComponent(slug)}/load`, {
      method: "POST",
    });
  },
  /** P6: unload an extension (POST /api/extensions/:slug/unload).
   *  Its code stays in R2 and its marketplace record stays installed;
   *  loading again re-runs the gate. */
  unloadExtension(slug: string): Promise<ExtensionUnloadResult> {
    return request<ExtensionUnloadResult>(`/api/extensions/${encodeURIComponent(slug)}/unload`, {
      method: "POST",
    });
  },
  /** P6: the kill switch (POST /api/extensions/:slug/disable and
   *  .../enable). Disabling stops the extension's hooks within one
   *  request; it is distinct from Deactivate (marketplace status). */
  setExtensionStatus(slug: string, status: "disable" | "enable"): Promise<ExtensionStatusResult> {
    return request<ExtensionStatusResult>(`/api/extensions/${encodeURIComponent(slug)}/${status}`, {
      method: "POST",
    });
  },

  /** P11: the builder palette (GET /api/builder/palette) — the full
   *  element and icon libraries plus extension widgets that are
   *  installed AND loaded; the server is the single source of truth. */
  getBuilderPalette(): Promise<BuilderPalette> {
    return request<BuilderPalette>("/api/builder/palette");
  },
  /** P11: render a layout through the P3 renderer (POST
   *  /api/builder/preview). `unsupported` lists widget types that
   *  will not render on the public site. */
  previewBuilderLayout(data: unknown, device: string): Promise<PreviewResult> {
    return request<PreviewResult>("/api/builder/preview", {
      method: "POST",
      body: JSON.stringify({ data, device }),
    });
  },
  /** P11: list registered extension widgets (GET /api/builder/widgets). */
  listBuilderWidgets(): Promise<ExtensionWidget[]> {
    return request<ExtensionWidget[]>("/api/builder/widgets");
  },
  /** P11: read a post's meta map (GET /api/posts/:id/meta) — the
   *  builder reads `_elementor_data` from it. */
  getPostMeta(id: number): Promise<Record<string, string>> {
    return request<Record<string, string>>(`/api/posts/${id}/meta`);
  },
  /** P11: set postmeta keys (PUT /api/posts/:id/meta) — the builder
   *  saves the layout as `_elementor_data`. */
  putPostMeta(id: number, meta: Record<string, string | number | boolean | null>): Promise<Record<string, string>> {
    return request<Record<string, string>>(`/api/posts/${id}/meta`, {
      method: "PUT",
      body: JSON.stringify(meta),
    });
  },
  /** P6: the capability list for one loaded extension (GET
   *  /api/extensions/:slug/permissions). `available` comes from the
   *  server — never hardcode the capability list in the UI. */
  getExtensionPermissions(slug: string): Promise<ExtensionPermissions> {
    return request<ExtensionPermissions>(`/api/extensions/${encodeURIComponent(slug)}/permissions`);
  },
  /** P6: save the granted capabilities (POST
   *  /api/extensions/:slug/permissions, body `{ permissions: string[] }`).
   *  Only send ids from the `available` list — the server rejects
   *  unknown capability ids. */
  setExtensionPermissions(slug: string, permissions: string[]): Promise<ExtensionPermissionsResult> {
    return request<ExtensionPermissionsResult>(`/api/extensions/${encodeURIComponent(slug)}/permissions`, {
      method: "POST",
      body: JSON.stringify({ permissions }),
    });
  },
  /** P6: recent log lines, most recent first (GET
   *  /api/extensions/:slug/logs?limit=50). */
  listExtensionLogs(slug: string, limit = 50): Promise<ExtensionLogList> {
    return request<ExtensionLogList>(`/api/extensions/${encodeURIComponent(slug)}/logs?limit=${limit}`);
  },
  /** P6: recent hook runs, most recent first (GET
   *  /api/extensions/:slug/runs?limit=50). */
  listExtensionRuns(slug: string, limit = 50): Promise<ExtensionRunList> {
    return request<ExtensionRunList>(`/api/extensions/${encodeURIComponent(slug)}/runs?limit=${limit}`);
  },
  /** P6: the generated extension Worker project for one loaded
   *  instance (GET /api/extensions/:slug/script). Not rendered by the
   *  Plugins page — here so a future view can fetch it. */
  getExtensionScript(slug: string): Promise<ExtensionScript> {
    return request<ExtensionScript>(`/api/extensions/${encodeURIComponent(slug)}/script`);
  },

  /** P4: the dedicated Plugins page list (GET /api/plugins) — installed
   *  extensions with active state + compatibility verdict summary.
   *  NOTE: per-plugin settings (GET/PUT /api/plugins/:slug/settings in
   *  doc §0.1 A) do NOT exist server-side — the worker deliberately did
   *  not add them (no settings store exists); the compat report's
   *  carried-over setting defaults are shown instead. Do not invent
   *  a settings endpoint here. */
  listPlugins(): Promise<PluginSummary[]> {
    return request<PluginSummary[]>("/api/plugins");
  },
  setPluginStatus(slug: string, status: "activate" | "deactivate"): Promise<ExtensionRecord> {
    return request<ExtensionRecord>(`/api/plugins/${encodeURIComponent(slug)}/${status}`, { method: "POST" });
  },

  /** Advanced Toggles (Package B, docs/v3/06-toggles-contract.md
   *  §9): the one switch system. GET lists every switch for the
   *  current site (X-Wordless-Site header); PUT flips one (scope
   *  "site" = this site only, "network" = the default every site
   *  without its own value inherits; confirm must be true for
   *  destructive switches); POST reset drops a site override. */
  listToggles(): Promise<ToggleList> {
    return request<ToggleList>("/api/toggles");
  },
  setToggle(id: string, enabled: boolean, scope: "site" | "network", confirm: boolean): Promise<ToggleView> {
    return request<ToggleView>(`/api/toggles/${encodeURIComponent(id)}`, {
      method: "PUT",
      body: JSON.stringify({ enabled, scope, confirm }),
    });
  },
  resetToggle(id: string): Promise<ToggleView> {
    return request<ToggleView>(`/api/toggles/${encodeURIComponent(id)}/reset`, { method: "POST" });
  },

  /** P2: v3 first-party plugins (GET /api/plugins/v3) — the five
   *  kernel-split plugins with per-site activation state and the
   *  approval summary the owner reviews before activating. This is
   *  a distinct namespace from the P3 marketplace routes
   *  (/api/plugins/:slug/activate in routes_p3.rs). */
  listV3Plugins(): Promise<{ plugins: V3Plugin[] }> {
    return request<{ plugins: V3Plugin[] }>("/api/plugins/v3");
  },
  getV3Plugin(slug: string): Promise<V3Plugin> {
    return request<V3Plugin>(`/api/plugins/v3/${encodeURIComponent(slug)}`);
  },
  /** P2: activate — check → approve → migrate → register → activate.
   *  `approved` must be true; the owner must have seen the approval
   *  summary first. */
  activateV3Plugin(slug: string, approved: boolean): Promise<V3Activation> {
    return request<V3Activation>(`/api/plugins/v3/${encodeURIComponent(slug)}/activate`, {
      method: "POST",
      body: JSON.stringify({ approved }),
    });
  },
  /** P2: deactivate — reverses registration, hides pages, keeps data. */
  deactivateV3Plugin(slug: string): Promise<V3Activation> {
    return request<V3Activation>(`/api/plugins/v3/${encodeURIComponent(slug)}/deactivate`, {
      method: "POST",
    });
  },
  /** P2: remove — deletes data only when `deleteData` is true AND
   *  `confirm` is the typed confirmation "REMOVE <slug>". */
  removeV3Plugin(slug: string, deleteData: boolean, confirm: string): Promise<V3Activation> {
    return request<V3Activation>(`/api/plugins/v3/${encodeURIComponent(slug)}/remove`, {
      method: "POST",
      body: JSON.stringify({ deleteData, confirm }),
    });
  },

  /** P2: Domains (Settings > Domains). The site id in the path is the
   *  site being administered; the current site travels in the
   *  X-Wordless-Site header (see request() above). */
  listDomains(siteId: number, opts?: RequestOptions): Promise<SiteDomains> {
    return request<SiteDomains>(`/api/sites/${siteId}/domains`, undefined, opts);
  },
  listAllDomains(opts?: RequestOptions): Promise<DomainRecord[]> {
    return request<DomainRecord[]>("/api/domains", undefined, opts);
  },
  checkSubdomain(siteId: number, label: string): Promise<SubdomainCheck> {
    return request<SubdomainCheck>(`/api/sites/${siteId}/domains/check?label=${encodeURIComponent(label)}`);
  },
  checkCustomDomain(siteId: number, hostname: string): Promise<{ kind: string; hostname: string; valid: boolean; expectedRecord: string }> {
    return request<{ kind: string; hostname: string; valid: boolean; expectedRecord: string }>(
      `/api/sites/${siteId}/domains/check?hostname=${encodeURIComponent(hostname)}`,
    );
  },
  claimSubdomain(siteId: number, label: string): Promise<DomainRecord> {
    return request<DomainRecord>(`/api/sites/${siteId}/domains`, {
      method: "POST",
      body: JSON.stringify({ kind: "subdomain", label }),
    });
  },
  attachCustomDomain(siteId: number, hostname: string): Promise<DomainRecord> {
    return request<DomainRecord>(`/api/sites/${siteId}/domains`, {
      method: "POST",
      body: JSON.stringify({ kind: "custom", hostname }),
    });
  },
  verifyDomain(siteId: number, domainId: number): Promise<DomainRecord> {
    return request<DomainRecord>(`/api/sites/${siteId}/domains/${domainId}/verify`, { method: "POST" });
  },
  renameDomain(siteId: number, domainId: number, label: string): Promise<{ domain: DomainRecord; redirectFrom: DomainRecord }> {
    return request<{ domain: DomainRecord; redirectFrom: DomainRecord }>(
      `/api/sites/${siteId}/domains/${domainId}/rename`,
      { method: "POST", body: JSON.stringify({ label }) },
    );
  },
  deleteDomain(siteId: number, domainId: number): Promise<{ deleted: number }> {
    return request<{ deleted: number }>(`/api/sites/${siteId}/domains/${domainId}`, { method: "DELETE" });
  },

  /** Themes (Milestone 5). */
  listThemes(): Promise<ThemeRecord[]> {
    return request<ThemeRecord[]>("/api/themes");
  },
  getTheme(slug: string): Promise<ThemeDetail> {
    return request<ThemeDetail>(`/api/themes/${encodeURIComponent(slug)}`);
  },
  getActiveTheme(): Promise<ThemeRecord> {
    return request<ThemeRecord>("/api/themes/active");
  },
  async importTheme(file: File): Promise<{ theme: ThemeRecord; kind: "block" | "classic"; warnings: string[] }> {
    // P1 (03 §2.3): the kind is derived from the ZIP by the server —
    // there is no kind input any more. The response states which path
    // was taken ("block" when theme.json was found, "classic" when
    // only style.css was).
    const form = new FormData();
    form.append("file", file);
    const res = await fetch("/api/themes/import", { method: "POST", credentials: "same-origin", body: form });
    const body = (await res.json()) as Envelope<{ theme: ThemeRecord; kind: "block" | "classic"; warnings: string[] }>;
    if (!res.ok || !body.ok || body.data === undefined) {
      throw new ApiError(res.status, body.error?.message ?? `Theme import failed (${res.status}).`);
    }
    return body.data;
  },
  activateTheme(slug: string): Promise<ThemeRecord> {
    return request<ThemeRecord>(`/api/themes/${encodeURIComponent(slug)}/activate`, { method: "POST" });
  },
  deleteTheme(slug: string): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/themes/${encodeURIComponent(slug)}/delete`, { method: "POST" });
  },
  getVariation(slug: string): Promise<ThemeVariation | null> {
    return request<ThemeVariation | null>(`/api/themes/${encodeURIComponent(slug)}/variation`);
  },
  saveVariation(slug: string, name: string, settings: Record<string, unknown>): Promise<ThemeVariation> {
    return request<ThemeVariation>(`/api/themes/${encodeURIComponent(slug)}/variation`, {
      method: "PUT",
      body: JSON.stringify({ name, settings }),
    });
  },
  deleteVariation(slug: string): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/themes/${encodeURIComponent(slug)}/variation`, { method: "DELETE" });
  },
  createPreview(slug: string, settings: Record<string, unknown>): Promise<PreviewToken> {
    return request<PreviewToken>("/api/themes/preview", {
      method: "POST",
      body: JSON.stringify({ slug, settings }),
    });
  },

  /** Layouts (Package B, 05 §9–§10): the active theme's layouts,
   *  active plugin layouts + fallbacks, and the header/footer
   *  config — one call for the picker and the theme page. */
  getLayouts(): Promise<LayoutsResponse> {
    return request<LayoutsResponse>("/api/themes/layouts");
  },
  /** Header/footer builder (05 §8): read the site's `wl_header_footer` config. */
  getHeaderFooter(): Promise<HeaderFooterConfig> {
    return request<HeaderFooterConfig>("/api/appearance/header-footer");
  },
  /** Header/footer builder (05 §8): save the config (validated server-side; a bad value is rejected with the field named). */
  saveHeaderFooter(config: HeaderFooterConfig): Promise<HeaderFooterConfig> {
    return request<HeaderFooterConfig>("/api/appearance/header-footer", {
      method: "PUT",
      body: JSON.stringify(config),
    });
  },

  /** AI command centre (Milestone 6). */
  getAiProviders(): Promise<AiProvidersResponse> {
    return request<AiProvidersResponse>("/api/ai/providers");
  },
  selectAiProvider(provider: string): Promise<AiProvidersResponse> {
    return request<AiProvidersResponse>("/api/ai/providers/select", {
      method: "POST",
      body: JSON.stringify({ provider }),
    });
  },
  testAiProvider(id: string): Promise<{ ok: boolean; message: string }> {
    return request<{ ok: boolean; message: string }>(`/api/ai/providers/${encodeURIComponent(id)}/test`, {
      method: "POST",
    }, { timeoutMs: SLOW_TIMEOUT_MS });
  },
  getAiMode(): Promise<AiModeResponse> {
    return request<AiModeResponse>("/api/ai/mode");
  },
  setAiMode(mode: AiMode): Promise<AiModeResponse> {
    return request<AiModeResponse>("/api/ai/mode", { method: "PUT", body: JSON.stringify({ mode }) });
  },
  listAiAgents(): Promise<AgentInfo[]> {
    return request<AgentInfo[]>("/api/ai/agents");
  },
  createAiTask(input: { agent: string; input: string; mode?: AiMode }): Promise<AiTask> {
    return request<AiTask>("/api/ai/tasks", { method: "POST", body: JSON.stringify(input) }, { timeoutMs: SLOW_TIMEOUT_MS });
  },
  listAiTasks(): Promise<AiTaskList> {
    return request<AiTaskList>("/api/ai/tasks");
  },
  listAiApprovals(status?: string): Promise<AiApprovalList> {
    const q = status !== undefined ? `?status=${encodeURIComponent(status)}` : "";
    return request<AiApprovalList>(`/api/ai/approvals${q}`);
  },
  approveAiApproval(id: string): Promise<AiApproval> {
    return request<AiApproval>(`/api/ai/approvals/${encodeURIComponent(id)}/approve`, { method: "POST" });
  },
  rejectAiApproval(id: string, reason?: string): Promise<AiApproval> {
    return request<AiApproval>(`/api/ai/approvals/${encodeURIComponent(id)}/reject`, {
      method: "POST",
      body: JSON.stringify({ reason: reason ?? "" }),
    });
  },
  getAiMemory(): Promise<MemoryList> {
    return request<MemoryList>("/api/ai/memory");
  },
  addAiMemoryNote(text: string): Promise<MemoryEntry> {
    return request<MemoryEntry>("/api/ai/memory/notes", { method: "POST", body: JSON.stringify({ text }) });
  },
  deleteAiMemoryNote(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/ai/memory/notes/${id}`, { method: "DELETE" });
  },
  rebuildAiMemory(): Promise<{ facts: number; notes: number }> {
    return request<{ facts: number; notes: number }>("/api/ai/memory/rebuild", { method: "POST" }, { timeoutMs: SLOW_TIMEOUT_MS });
  },

  /** Kernel 3: AI writer assistant inside Writer Studio (outline,
   *  rewrite, SEO suggestions). Labelled output, never
   *  auto-published. Fails with 503 `ai_not_configured` when no
   *  provider is set up (SEO still returns its measured checks). */
  writerAssist(
    kind: "outline" | "rewrite" | "seo",
    title: string,
    content: string,
    focusKeyword?: string,
  ): Promise<WriterAssistResult> {
    return request<WriterAssistResult>("/api/ai/writer/assist", {
      method: "POST",
      body: JSON.stringify({ kind, title, content, focusKeyword: focusKeyword ?? "" }),
    }, { timeoutMs: SLOW_TIMEOUT_MS });
  },
  /** Kernel 3: turn writer output into a draft proposal. It waits
   *  in Command Centre approvals — approving it creates the draft.
   *  Nothing here writes a post. */
  proposeWriterDraft(title: string, content: string, summary?: string): Promise<AiApproval> {
    return request<AiApproval>("/api/ai/writer/propose", {
      method: "POST",
      body: JSON.stringify({ title, content, summary: summary ?? "" }),
    }, { timeoutMs: SLOW_TIMEOUT_MS });
  },
  /** Kernel 3: AI site setup — describe the site, get a starter
   *  plan. Nothing is created until the owner approves the plan. */
  siteSetupPlan(description: string): Promise<SiteSetupPlan> {
    return request<SiteSetupPlan>("/api/ai/site-setup", {
      method: "POST",
      body: JSON.stringify({ description }),
    }, { timeoutMs: SLOW_TIMEOUT_MS });
  },
  /** Kernel 3: apply an approved site-setup plan. Pages are created
   *  as drafts only; theme and plugin choices are returned for the
   *  owner to apply, never activated here. */
  applySiteSetup(plan: SiteSetupPlan): Promise<{ created: unknown[]; theme: string; plugins: string[] }> {
    return request<{ created: unknown[]; theme: string; plugins: string[] }>("/api/ai/site-setup/apply", {
      method: "POST",
      body: JSON.stringify(plan),
    }, { timeoutMs: SLOW_TIMEOUT_MS });
  },

  /** SEO (Milestone 7). */
  getPostSeo(id: number): Promise<PostSeo> {
    return request<PostSeo>(`/api/posts/${id}/seo`);
  },
  updatePostSeo(id: number, patch: Partial<PostSeo>): Promise<PostSeo> {
    return request<PostSeo>(`/api/posts/${id}/seo`, { method: "PUT", body: JSON.stringify(patch) });
  },
  getPostSeoAnalysis(id: number): Promise<SeoAnalysis> {
    return request<SeoAnalysis>(`/api/posts/${id}/seo/analysis`);
  },

  getPostJsonLd(id: number): Promise<SeoJsonLdPreview> {
    return request<SeoJsonLdPreview>(`/api/posts/${id}/seo/json-ld`);
  },

  getCwvBudgets(): Promise<CwvBudgets> {
    return request<CwvBudgets>("/api/seo/cwv-budgets");
  },

  updateCwvBudgets(budgets: CwvBudgets): Promise<CwvBudgets> {
    return request<CwvBudgets>("/api/seo/cwv-budgets", { method: "PUT", body: JSON.stringify(budgets) });
  },

  listAuditRuns(limit = 20): Promise<SeoAuditRun[]> {
    return request<SeoAuditRun[]>(`/api/seo/audit-runs?limit=${limit}`);
  },

  recordAuditRun(run: {
    url: string;
    tool?: string;
    seoScore?: number | null;
    accessibilityScore?: number | null;
    performanceScore?: number | null;
    bestPracticesScore?: number | null;
    lcpMs?: number | null;
    inpMs?: number | null;
    clsMilli?: number | null;
    notes?: string;
  }): Promise<SeoAuditRun> {
    return request<SeoAuditRun>("/api/seo/audit-runs", { method: "POST", body: JSON.stringify(run) });
  },

  getSitemapOverview(): Promise<{ files: SeoSitemapFile[] }> {
    return request<{ files: SeoSitemapFile[] }>("/api/seo/sitemap");
  },
  getRobots(): Promise<{ robots: string }> {
    return request<{ robots: string }>("/api/seo/robots");
  },
  updateRobots(robots: string): Promise<{ robots: string }> {
    return request<{ robots: string }>("/api/seo/robots", { method: "PUT", body: JSON.stringify({ robots }) });
  },
  listTemplates(): Promise<ContentTemplate[]> {
    return request<ContentTemplate[]>("/api/seo/templates");
  },
  createFromTemplate(slug: string, title?: string): Promise<{ id: number }> {
    return request<{ id: number }>(`/api/seo/templates/${encodeURIComponent(slug)}/create`, {
      method: "POST",
      body: JSON.stringify({ title: title ?? "" }),
    });
  },
  getCalendar(days = 30): Promise<ContentCalendar> {
    return request<ContentCalendar>(`/api/seo/calendar?days=${days}`);
  },
  importSeo(posts: unknown[]): Promise<SeoImportResult> {
    return request<SeoImportResult>("/api/seo/import", { method: "POST", body: JSON.stringify({ posts }) });
  },
  listRedirects(page = 1): Promise<RedirectList> {
    return request<RedirectList>(`/api/seo/redirects?page=${page}`);
  },
  createRedirect(oldPath: string, newPath: string): Promise<RedirectRecord> {
    return request<RedirectRecord>("/api/seo/redirects", { method: "POST", body: JSON.stringify({ oldPath, newPath }) });
  },
  updateRedirect(id: number, newPath: string): Promise<RedirectRecord> {
    return request<RedirectRecord>(`/api/seo/redirects/${id}`, { method: "PUT", body: JSON.stringify({ newPath }) });
  },
  deleteRedirect(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/seo/redirects/${id}`, { method: "DELETE" });
  },
  listNotFound(page = 1): Promise<NotFoundList> {
    return request<NotFoundList>(`/api/seo/404s?page=${page}`);
  },
  deleteNotFound(path: string): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/seo/404s?path=${encodeURIComponent(path)}`, { method: "DELETE" });
  },

  /** Commerce + integrations (Milestone 8). */
  listProducts(page = 1): Promise<ProductList> {
    return request<ProductList>(`/api/commerce/products?status=all&page=${page}`);
  },
  createProduct(input: {
    name: string;
    slug?: string;
    description?: string;
    priceMinor: number;
    currency?: string;
    stock?: number;
    status?: "draft" | "published";
    featuredImageId?: number;
  }): Promise<Product> {
    return request<Product>("/api/commerce/products", { method: "POST", body: JSON.stringify(input) });
  },
  updateProduct(id: number, patch: Partial<Product>): Promise<Product> {
    return request<Product>(`/api/commerce/products/${id}`, { method: "PUT", body: JSON.stringify(patch) });
  },
  deleteProduct(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/commerce/products/${id}`, { method: "DELETE" });
  },
  /** P8 WooCommerce subset: the Woo delete also removes the product's attributes, variations and imported terms. */
  getWooProduct(id: number): Promise<WooProduct> {
    return request<WooProduct>(`/api/woo/products/${id}`);
  },
  createWooProduct(input: Record<string, unknown>): Promise<WooProduct> {
    return request<WooProduct>("/api/woo/products", { method: "POST", body: JSON.stringify(input) });
  },
  updateWooProduct(id: number, patch: Record<string, unknown>): Promise<WooProduct> {
    return request<WooProduct>(`/api/woo/products/${id}`, { method: "PUT", body: JSON.stringify(patch) });
  },
  deleteWooProduct(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/woo/products/${id}`, { method: "DELETE" });
  },
  listAttributes(productId: number): Promise<WooAttribute[]> {
    return request<WooAttribute[]>(`/api/woo/products/${productId}/attributes`);
  },
  createAttribute(productId: number, input: Record<string, unknown>): Promise<WooAttribute> {
    return request<WooAttribute>(`/api/woo/products/${productId}/attributes`, { method: "POST", body: JSON.stringify(input) });
  },
  updateAttribute(productId: number, attrId: number, input: Record<string, unknown>): Promise<WooAttribute> {
    return request<WooAttribute>(`/api/woo/products/${productId}/attributes/${attrId}`, { method: "PUT", body: JSON.stringify(input) });
  },
  deleteAttribute(productId: number, attrId: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/woo/products/${productId}/attributes/${attrId}`, { method: "DELETE" });
  },
  listVariations(productId: number): Promise<WooVariation[]> {
    return request<WooVariation[]>(`/api/woo/products/${productId}/variations`);
  },
  createVariation(productId: number, input: Record<string, unknown>): Promise<WooVariation> {
    return request<WooVariation>(`/api/woo/products/${productId}/variations`, { method: "POST", body: JSON.stringify(input) });
  },
  updateVariation(productId: number, varId: number, input: Record<string, unknown>): Promise<WooVariation> {
    return request<WooVariation>(`/api/woo/products/${productId}/variations/${varId}`, { method: "PUT", body: JSON.stringify(input) });
  },
  deleteProductVariation(productId: number, varId: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/woo/products/${productId}/variations/${varId}`, { method: "DELETE" });
  },
  listCoupons(): Promise<Coupon[]> {
    return request<Coupon[]>("/api/woo/coupons");
  },
  createCoupon(input: Record<string, unknown>): Promise<Coupon> {
    return request<Coupon>("/api/woo/coupons", { method: "POST", body: JSON.stringify(input) });
  },
  updateCoupon(id: number, input: Record<string, unknown>): Promise<Coupon> {
    return request<Coupon>(`/api/woo/coupons/${id}`, { method: "PUT", body: JSON.stringify(input) });
  },
  deleteCoupon(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/woo/coupons/${id}`, { method: "DELETE" });
  },
  listTaxRates(): Promise<TaxRate[]> {
    return request<TaxRate[]>("/api/woo/tax-rates");
  },
  createTaxRate(input: Record<string, unknown>): Promise<TaxRate> {
    return request<TaxRate>("/api/woo/tax-rates", { method: "POST", body: JSON.stringify(input) });
  },
  updateTaxRate(id: number, input: Record<string, unknown>): Promise<TaxRate> {
    return request<TaxRate>(`/api/woo/tax-rates/${id}`, { method: "PUT", body: JSON.stringify(input) });
  },
  deleteTaxRate(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/woo/tax-rates/${id}`, { method: "DELETE" });
  },
  getTaxSettings(): Promise<TaxSettings> {
    return request<TaxSettings>("/api/woo/tax-settings");
  },
  setTaxSettings(input: TaxSettings): Promise<TaxSettings> {
    return request<TaxSettings>("/api/woo/tax-settings", { method: "PUT", body: JSON.stringify(input) });
  },
  listShippingZones(): Promise<ZoneWithMethods[]> {
    return request<ZoneWithMethods[]>("/api/woo/shipping-zones");
  },
  createShippingZone(input: Record<string, unknown>): Promise<ShippingZone> {
    return request<ShippingZone>("/api/woo/shipping-zones", { method: "POST", body: JSON.stringify(input) });
  },
  updateShippingZone(id: number, input: Record<string, unknown>): Promise<ShippingZone> {
    return request<ShippingZone>(`/api/woo/shipping-zones/${id}`, { method: "PUT", body: JSON.stringify(input) });
  },
  deleteShippingZone(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/woo/shipping-zones/${id}`, { method: "DELETE" });
  },
  createShippingMethod(zoneId: number, input: Record<string, unknown>): Promise<ShippingMethod> {
    return request<ShippingMethod>(`/api/woo/shipping-zones/${zoneId}/methods`, { method: "POST", body: JSON.stringify(input) });
  },
  updateShippingMethod(id: number, zoneId: number, input: Record<string, unknown>): Promise<ShippingMethod> {
    return request<ShippingMethod>(`/api/woo/shipping-methods/${id}`, { method: "PUT", body: JSON.stringify({ ...input, zoneId }) });
  },
  deleteShippingMethod(id: number, zoneId: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/woo/shipping-methods/${id}?zoneId=${zoneId}`, { method: "DELETE" });
  },
  listCustomers(page = 1): Promise<{ customers: WooCustomer[]; total: number; page: number; perPage: number }> {
    return request<{ customers: WooCustomer[]; total: number; page: number; perPage: number }>(`/api/woo/customers?page=${page}`);
  },
  importWoo(kind: "products" | "orders" | "customers", csv: string): Promise<WooImportReport> {
    return request<WooImportReport>("/api/woo/import", { method: "POST", body: JSON.stringify({ kind, csv }) });
  },
  listOrders(page = 1): Promise<OrderList> {
    return request<OrderList>(`/api/commerce/orders?page=${page}`);
  },
  getOrder(id: string): Promise<Order> {
    return request<Order>(`/api/commerce/orders/${encodeURIComponent(id)}`);
  },
  transitionOrder(id: string, status: "paid" | "fulfilled" | "cancelled"): Promise<OrderTransitionResult> {
    return request<OrderTransitionResult>(`/api/commerce/orders/${encodeURIComponent(id)}/transition`, {
      method: "POST",
      body: JSON.stringify({ status }),
    });
  },
  listPaymentProviders(): Promise<PaymentProviderInfo[]> {
    return request<PaymentProviderInfo[]>("/api/commerce/payments/providers");
  },
  getSelectedPayment(): Promise<SelectedPayment> {
    return request<SelectedPayment>("/api/commerce/payments/selected");
  },
  selectPayment(provider: string, mode: "test" | "live"): Promise<SelectedPayment> {
    return request<SelectedPayment>("/api/commerce/payments/select", {
      method: "POST",
      body: JSON.stringify({ provider, mode }),
    });
  },
  listWebhookLog(page = 1): Promise<WebhookLogList> {
    return request<WebhookLogList>(`/api/commerce/webhooks/log?page=${page}`);
  },
  listIntegrations(): Promise<IntegrationInfo[]> {
    return request<IntegrationInfo[]>("/api/integrations");
  },
  getIntegrationConfig(id: string): Promise<Record<string, unknown>> {
    return request<Record<string, unknown>>(`/api/integrations/${encodeURIComponent(id)}/config`);
  },
  updateIntegrationConfig(id: string, config: Record<string, unknown>): Promise<Record<string, unknown>> {
    return request<Record<string, unknown>>(`/api/integrations/${encodeURIComponent(id)}/config`, {
      method: "PUT",
      body: JSON.stringify(config),
    });
  },
  listMailLog(page = 1): Promise<MailLogList> {
    return request<MailLogList>(`/api/integrations/email/log?page=${page}`);
  },
  // Kernel mail service (Package B): Settings > Mail.
  getMailStatus(): Promise<MailStatus> {
    return request<MailStatus>("/api/mail/status");
  },
  getMailSettings(): Promise<MailSettings> {
    return request<MailSettings>("/api/mail/settings");
  },
  updateMailSettings(patch: Record<string, unknown>): Promise<MailSettings> {
    return request<MailSettings>("/api/mail/settings", {
      method: "PUT",
      body: JSON.stringify(patch),
    });
  },
  getMailDns(): Promise<MailDnsGuidance> {
    return request<MailDnsGuidance>("/api/mail/dns");
  },
  listMailTemplates(): Promise<MailTemplateInfo[]> {
    return request<MailTemplateInfo[]>("/api/mail/templates");
  },
  listKernelMailLog(page = 1, q = "", status = ""): Promise<MailLogList> {
    const params = new URLSearchParams({ page: String(page) });
    if (q !== "") params.set("q", q);
    if (status !== "") params.set("status", status);
    return request<MailLogList>(`/api/mail/log?${params.toString()}`);
  },
  listMailQueue(status = ""): Promise<MailQueueList> {
    const params = new URLSearchParams({ page: "1", per_page: "50" });
    if (status !== "") params.set("status", status);
    return request<MailQueueList>(`/api/mail/queue?${params.toString()}`);
  },
  sendMailTest(to: string): Promise<MailSendOutcome> {
    return request<MailSendOutcome>("/api/mail/test", {
      method: "POST",
      body: JSON.stringify({ to }),
    }, { timeoutMs: SLOW_TIMEOUT_MS });
  },
  retryMailDue(): Promise<MailRetryOutcome> {
    return request<MailRetryOutcome>("/api/mail/retry-due", { method: "POST" });
  },
  retryMailQueued(id: number): Promise<MailSendOutcome> {
    return request<MailSendOutcome>(`/api/mail/queue/${id}/retry`, { method: "POST" });
  },
  // ---- New-plugins builder #1: Newsletter / Forms / Events ----
  listNewsletterLists(): Promise<{ lists: NewsletterList[] }> {
    return request<{ lists: NewsletterList[] }>("/api/newsletter/lists");
  },
  createNewsletterList(data: { name: string; slug?: string; description?: string; doubleOptIn?: boolean }): Promise<NewsletterList> {
    return request<NewsletterList>("/api/newsletter/lists", { method: "POST", body: JSON.stringify(data) });
  },
  updateNewsletterList(id: number, data: { name?: string; description?: string; doubleOptIn?: boolean }): Promise<NewsletterList> {
    return request<NewsletterList>(`/api/newsletter/lists/${id}`, { method: "PUT", body: JSON.stringify(data) });
  },
  deleteNewsletterList(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/newsletter/lists/${id}`, { method: "DELETE" });
  },
  listNewsletterSubscribers(listId: number, status = ""): Promise<{ subscribers: NewsletterSubscriber[] }> {
    const q = status === "" ? "" : `?status=${encodeURIComponent(status)}`;
    return request<{ subscribers: NewsletterSubscriber[] }>(`/api/newsletter/lists/${listId}/subscribers${q}`);
  },
  getNewsletterStats(): Promise<NewsletterStats> {
    return request<NewsletterStats>("/api/newsletter/stats");
  },
  listNewsletterCampaigns(): Promise<{ campaigns: NewsletterCampaign[] }> {
    return request<{ campaigns: NewsletterCampaign[] }>("/api/newsletter/campaigns");
  },
  createNewsletterCampaign(data: { listId: number; subject: string; bodyText: string; bodyHtml?: string; scheduledAt?: string }): Promise<NewsletterCampaign> {
    return request<NewsletterCampaign>("/api/newsletter/campaigns", { method: "POST", body: JSON.stringify(data) });
  },
  sendNewsletterCampaign(id: number): Promise<{ sent: boolean; recipients: number; delivered: number; queued: number; note: string }> {
    return request(`/api/newsletter/campaigns/${id}/send`, { method: "POST" }, { timeoutMs: SLOW_TIMEOUT_MS });
  },
  listNewsletterSeries(listId = 0): Promise<{ series: NewsletterSeries[] }> {
    const q = listId > 0 ? `?listId=${listId}` : "";
    return request<{ series: NewsletterSeries[] }>(`/api/newsletter/series${q}`);
  },
  createNewsletterSeries(data: { listId: number; name: string }): Promise<{ id: number }> {
    return request<{ id: number }>("/api/newsletter/series", { method: "POST", body: JSON.stringify(data) });
  },
  addNewsletterSeriesStep(seriesId: number, data: { delayDays: number; subject: string; bodyText: string; position?: number }): Promise<{ id: number }> {
    return request<{ id: number }>(`/api/newsletter/series/${seriesId}/steps`, { method: "POST", body: JSON.stringify(data) });
  },
  processDueNewsletterSeries(): Promise<{ processed: number; sent: number; skipped: number }> {
    return request("/api/newsletter/series/process-due", { method: "POST" }, { timeoutMs: SLOW_TIMEOUT_MS });
  },
  // ---- New-plugins builder #2: Membership / Analytics / Notifications ----
  // The server returns the plans as a bare array in `data`
  // ({"data":[...]}), not {"plans":[...]} — normalise both shapes
  // here so every caller gets { plans: [...] } and never `undefined`.
  listMembershipPlans(): Promise<{ plans: MembershipPlan[] }> {
    return request<{ plans: MembershipPlan[] } | MembershipPlan[]>("/api/membership/plans").then((data) =>
      Array.isArray(data) ? { plans: data } : { plans: data?.plans ?? [] },
    );
  },
  createMembershipPlan(data: { name: string; slug?: string; description?: string; priceMinor: number; currency?: string; interval?: string; durationDays?: number; active?: boolean }): Promise<MembershipPlan> {
    return request<MembershipPlan>("/api/membership/plans", { method: "POST", body: JSON.stringify(data) });
  },
  updateMembershipPlan(id: number, data: { name?: string; description?: string; priceMinor?: number; interval?: string; durationDays?: number; active?: boolean }): Promise<MembershipPlan> {
    return request<MembershipPlan>(`/api/membership/plans/${id}`, { method: "PUT", body: JSON.stringify(data) });
  },
  deleteMembershipPlan(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/membership/plans/${id}`, { method: "DELETE" });
  },
  listMembershipSubscriptions(status = ""): Promise<{ subscriptions: MembershipSubscription[]; activeMembers: number }> {
    const q = status === "" ? "" : `?status=${encodeURIComponent(status)}`;
    return request<{ subscriptions: MembershipSubscription[]; activeMembers: number }>(`/api/membership/subscriptions${q}`);
  },
  cancelMembershipSubscription(id: number): Promise<{ cancelled: boolean }> {
    return request<{ cancelled: boolean }>(`/api/membership/subscriptions/${id}/cancel`, { method: "POST" });
  },
  getMyMembership(): Promise<MyMembership> {
    return request<MyMembership>("/api/membership/me");
  },
  getAnalyticsSummary(days = 30): Promise<AnalyticsSummary> {
    return request<AnalyticsSummary>(`/api/analytics/summary?days=${days}`);
  },
  getAdsSettings(): Promise<AdSettings> {
    return request<AdSettings>("/api/ads/settings");
  },
  saveAdsSettings(patch: Record<string, unknown>): Promise<AdSettings> {
    return request<AdSettings>("/api/ads/settings", { method: "PUT", body: JSON.stringify(patch) });
  },
  listAdUnits(): Promise<AdUnit[]> {
    return request<AdUnit[]>("/api/ads/units");
  },
  createAdUnit(input: Record<string, unknown>): Promise<AdUnit> {
    return request<AdUnit>("/api/ads/units", { method: "POST", body: JSON.stringify(input) });
  },
  updateAdUnit(id: number, patch: Record<string, unknown>): Promise<AdUnit> {
    return request<AdUnit>(`/api/ads/units/${id}`, { method: "PUT", body: JSON.stringify(patch) });
  },
  deleteAdUnit(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/ads/units/${id}`, { method: "DELETE" });
  },
  getAdsInventory(): Promise<AdPlacementInventory[]> {
    return request<AdPlacementInventory[]>("/api/ads/inventory");
  },
  listNotifications(): Promise<{ notifications: KernelNotification[]; unread: number }> {
    return request<{ notifications: KernelNotification[]; unread: number }>("/api/notifications");
  },
  markNotificationRead(id: number): Promise<{ read: boolean }> {
    return request<{ read: boolean }>(`/api/notifications/${id}/read`, { method: "POST" });
  },
  markAllNotificationsRead(): Promise<{ read: number }> {
    return request<{ read: number }>("/api/notifications/read-all", { method: "POST" });
  },
  sendNotificationDigest(): Promise<{ queued: boolean }> {
    return request<{ queued: boolean }>("/api/notifications/digest", { method: "POST" });
  },
  sweepFailedMail(): Promise<{ notified: number }> {
    return request<{ notified: number }>("/api/notifications/sweep-failed-mail", { method: "POST" });
  },
  getPostsCalendar(from = "", to = ""): Promise<{ posts: CalendarPost[] }> {
    const params = new URLSearchParams();
    if (from !== "") params.set("from", from);
    if (to !== "") params.set("to", to);
    const q = params.toString() === "" ? "" : `?${params.toString()}`;
    return request<{ posts: CalendarPost[] }>(`/api/posts/calendar${q}`);
  },
  listForms(): Promise<{ forms: WordlessForm[] }> {
    return request<{ forms: WordlessForm[] }>("/api/forms");
  },
  createForm(data: { name: string; slug?: string; description?: string; fields: FormField[]; notificationEmail?: string; successMessage?: string; status?: string }): Promise<WordlessForm> {
    return request<WordlessForm>("/api/forms", { method: "POST", body: JSON.stringify(data) });
  },
  updateForm(id: number, data: { name?: string; description?: string; fields?: FormField[]; notificationEmail?: string; successMessage?: string; status?: string }): Promise<WordlessForm> {
    return request<WordlessForm>(`/api/forms/${id}`, { method: "PUT", body: JSON.stringify(data) });
  },
  deleteForm(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/forms/${id}`, { method: "DELETE" });
  },
  listFormEntries(formId: number): Promise<{ entries: FormEntry[] }> {
    return request<{ entries: FormEntry[] }>(`/api/forms/${formId}/entries`);
  },
  deleteFormEntry(entryId: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/forms/entries/${entryId}`, { method: "DELETE" });
  },
  listPolls(): Promise<{ polls: WordlessPoll[] }> {
    return request<{ polls: WordlessPoll[] }>("/api/polls");
  },
  createPoll(data: { question: string; description?: string; choice?: string; status?: string; allowChange?: boolean; resultsVisibility?: string; endsAt?: string | null; options: { label: string; description?: string; imageUrl?: string }[] }): Promise<WordlessPoll> {
    return request<WordlessPoll>("/api/polls", { method: "POST", body: JSON.stringify(data) });
  },
  getPoll(id: number): Promise<WordlessPoll> {
    return request<WordlessPoll>(`/api/polls/${id}`);
  },
  updatePoll(id: number, data: { question?: string; description?: string; choice?: string; status?: string; allowChange?: boolean; resultsVisibility?: string; endsAt?: string | null; options?: { label: string; description?: string; imageUrl?: string }[] }): Promise<WordlessPoll> {
    return request<WordlessPoll>(`/api/polls/${id}`, { method: "PUT", body: JSON.stringify(data) });
  },
  deletePoll(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/polls/${id}`, { method: "DELETE" });
  },
  getPollResults(id: number): Promise<PollResults> {
    return request<PollResults>(`/api/polls/${id}/results`);
  },
  closePoll(id: number): Promise<WordlessPoll> {
    return request<WordlessPoll>(`/api/polls/${id}/close`, { method: "POST" });
  },
  reopenPoll(id: number): Promise<WordlessPoll> {
    return request<WordlessPoll>(`/api/polls/${id}/reopen`, { method: "POST" });
  },
  listEvents(): Promise<{ events: WordlessEvent[] }> {
    return request<{ events: WordlessEvent[] }>("/api/events");
  },
  createEvent(data: { title: string; slug?: string; description?: string; venue?: string; startsAt: string; endsAt?: string; capacity?: number; status?: string }): Promise<WordlessEvent> {
    return request<WordlessEvent>("/api/events", { method: "POST", body: JSON.stringify(data) });
  },
  updateEvent(id: number, data: { title?: string; description?: string; venue?: string; startsAt?: string; endsAt?: string; capacity?: number; status?: string }): Promise<WordlessEvent> {
    return request<WordlessEvent>(`/api/events/${id}`, { method: "PUT", body: JSON.stringify(data) });
  },
  deleteEvent(id: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/events/${id}`, { method: "DELETE" });
  },
  listEventSlots(eventId: number): Promise<{ slots: EventSlot[] }> {
    return request<{ slots: EventSlot[] }>(`/api/events/${eventId}/slots`);
  },
  createEventSlot(eventId: number, data: { startsAt: string; endsAt?: string; capacity?: number }): Promise<{ id: number }> {
    return request<{ id: number }>(`/api/events/${eventId}/slots`, { method: "POST", body: JSON.stringify(data) });
  },
  deleteEventSlot(slotId: number): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>(`/api/events/slots/${slotId}`, { method: "DELETE" });
  },
  listEventBookings(eventId: number): Promise<{ bookings: EventBooking[] }> {
    return request<{ bookings: EventBooking[] }>(`/api/events/${eventId}/bookings`);
  },
  remindEventBookings(eventId: number): Promise<{ reminders: number; delivered: number; queued: number }> {
    return request(`/api/events/${eventId}/remind`, { method: "POST" });
  },
  cancelEventBooking(bookingId: number): Promise<{ cancelled: boolean }> {
    return request(`/api/events/bookings/${bookingId}/cancel`, { method: "POST" });
  },
  getAnalyticsStatus(): Promise<AnalyticsStatus> {
    return request<AnalyticsStatus>("/api/integrations/analytics/status");
  },
  getCloudflareBindings(): Promise<BindingStatus[]> {
    return request<BindingStatus[]>("/api/integrations/cloudflare");
  },
  listMarketplace(): Promise<MarketplaceExtension[]> {
    return request<MarketplaceExtension[]>("/api/marketplace");
  },
  getMarketplaceReport(slug: string): Promise<{ slug: string; report: PluginCompatibilityReport | null }> {
    return request<{ slug: string; report: PluginCompatibilityReport | null }>(
      `/api/marketplace/${encodeURIComponent(slug)}/report`,
    );
  },
  async installMarketplaceZip(file: File): Promise<MarketplaceExtension> {
    const form = new FormData();
    form.append("file", file);
    const res = await fetch("/api/marketplace/install", { method: "POST", credentials: "same-origin", body: form });
    const body = (await res.json()) as Envelope<MarketplaceExtension>;
    if (!res.ok || !body.ok) {
      throw new ApiError(res.status, body.error?.message ?? `Install failed (${res.status}).`);
    }
    return body.data as MarketplaceExtension;
  },
  setMarketplaceStatus(slug: string, status: "activate" | "deactivate"): Promise<MarketplaceExtension> {
    return request<MarketplaceExtension>(`/api/marketplace/${encodeURIComponent(slug)}/${status}`, { method: "POST" });
  },
  /* Milestone 11 — file manager. */
  listFiles(prefix = ""): Promise<FileListResult> {
    const q = prefix === "" ? "" : `?prefix=${encodeURIComponent(prefix)}`;
    return request<FileListResult>(`/api/files${q}`);
  },
  async uploadFile(file: File, prefix = ""): Promise<FileEntry> {
    const form = new FormData();
    form.append("file", file);
    form.append("prefix", prefix);
    const res = await fetch("/api/files/upload", { method: "POST", credentials: "same-origin", body: form });
    const body = (await res.json()) as Envelope<FileEntry>;
    if (!res.ok || !body.ok) {
      throw new ApiError(res.status, body.error?.message ?? `Upload failed (${res.status}).`);
    }
    return body.data as FileEntry;
  },
  renameFile(key: string, newName: string): Promise<FileEntry> {
    return request<FileEntry>("/api/files/rename", { method: "POST", body: JSON.stringify({ key, newName }) });
  },
  deleteFile(key: string): Promise<{ deleted: boolean }> {
    return request<{ deleted: boolean }>("/api/files/delete", { method: "POST", body: JSON.stringify({ key }) });
  },
};
