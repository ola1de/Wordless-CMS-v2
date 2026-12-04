/**
 * Capability Matrix (P4) — compatibility as a written promise
 * (proposal p. 3): what each theme supports, what each plugin
 * provides, and what is planned. The first two sections are read
 * live from the manifests (GET /api/plugins/v3) and the theme files
 * (GET /api/themes/:slug) — nothing here is a hand-written claim
 * about a shipped feature. The Planned section is the roadmap: items
 * the product does not do yet, stated plainly with the reason, not a
 * promise of a date.
 */
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import type { ThemeDetail, ThemeRecord, V3Plugin } from "../lib/types";
import { Alert, Badge, Card, EmptyState, Skeleton, Table } from "../components/elements";

/** Plugin template → owning plugin (contract 03 §3.2). */
const PLUGIN_TEMPLATES: Array<{ name: string; plugin: string }> = [
  { name: "product", plugin: "market" },
  { name: "course", plugin: "edu" },
  { name: "exam", plugin: "edu" },
  { name: "profile", plugin: "socio" },
];

/** Planned — not shipped. Each item names the reason it is not
 *  there yet and where it is recorded; the shipped sections above
 *  are the proof that none of these is quietly claimed. */
const PLANNED: Array<{ area: string; item: string; reason: string; source: string }> = [
  { area: "Market", item: "Payment-received mail (market.payment-received)", reason: "No distinct trigger: the paid event already sends the order-confirmation mail, and sending both would double-mail the customer.", source: "P4-COMPLETION.md" },
  { area: "Market", item: "Refund mail (market.refund)", reason: "There is no refund flow — no refunded order status and no refund endpoint — so nothing can send it.", source: "P4-COMPLETION.md" },
  { area: "Market", item: "Plugin fallback template selected by the renderer", reason: "A theme without product.html renders page.html, not the plugin's fallback template. The fallback is recorded at activation and shown on the Plugins page, but the renderer does not select it yet.", source: "P4-COMPLETION.md" },
  { area: "Market", item: "Shop-manager role", reason: "The dashboard registry maps the role, but it does not exist server-side yet — only administrators manage the store.", source: "P3-COMPLETION.md" },
  { area: "Socio", item: "Welcome mail (socio.welcome)", reason: "No clean join event: profiles are created lazily on first read, and a GET must not send mail.", source: "P4-COMPLETION.md" },
  { area: "Socio", item: "Comment-reply mail (socio.comment-reply)", reason: "Activity has no comments, so nothing can trigger it. Core post comments use core.comment-notification instead.", source: "P4-COMPLETION.md" },
  { area: "Socio", item: "Mail for likes, mentions, accepts and approvals", reason: "Those notifications are in-app only — the kernel ships no template for them.", source: "P4-COMPLETION.md" },
  { area: "Socio", item: "Profile template selected by a renderer", reason: "The public profile page is rendered by the Socio worker through the shared shell (theme stylesheet + profile-header / feed-column hooks), not through the theme's profile.html.", source: "P4-COMPLETION.md" },
  { area: "Edu", item: "Live proctoring for CBT exams", reason: "No webcam, no lockdown browser — the exam page and the Campus template say so.", source: "P3-COMPLETION.md" },
  { area: "Edu", item: "Brute-force rate limit on the result PIN checker", reason: "The PIN is 6 digits with 5 uses, but an attacker can try many PINs across many attempts.", source: "P3-COMPLETION.md" },
  { area: "Edu", item: "Stripe fee webhook", reason: "Paystack / Flutterwave fee webhooks are verified; Stripe has no fee webhook route yet.", source: "P3-COMPLETION.md" },
  { area: "Platform", item: "Per-site isolation of v2 plugin tables", reason: "The v2 tables have no site_id column, so activation gates routes, nav and code, but rows are network-wide.", source: "P2-COMPLETION.md" },
  { area: "Platform", item: "Serving a site on a custom domain", reason: "Custom domains verify DNS, but actually serving on one needs Cloudflare for SaaS (paid) — a decision the user has not made.", source: "P2-COMPLETION.md" },
  { area: "Platform", item: "Phone acceptance and 4G TTFB measurement", reason: "No live browser or phone in this environment; the HTTP checks prove the API and routing the pages read.", source: "P3-COMPLETION.md" },
];

function statusTone(status: string): "teal" | "amber" | "grey" {
  if (status === "active") return "teal";
  if (status === "failed") return "amber";
  return "grey";
}

export function CapabilityMatrixPage(): React.ReactElement {
  const [plugins, setPlugins] = useState<V3Plugin[] | null>(null);
  const [themes, setThemes] = useState<ThemeRecord[] | null>(null);
  const [themeFiles, setThemeFiles] = useState<Record<string, string[]>>({});
  const [activeTheme, setActiveTheme] = useState<ThemeRecord | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const [plist, tlist, active] = await Promise.all([
          api.listV3Plugins(),
          api.listThemes(),
          api.getActiveTheme(),
        ]);
        if (cancelled) return;
        setPlugins(plist.plugins);
        setThemes(tlist);
        setActiveTheme(active);
        // One detail fetch per theme: the file list is what the
        // theme × template grid is built from.
        const details = await Promise.all(
          tlist.map((t) => api.getTheme(t.slug).catch(() => null as ThemeDetail | null)),
        );
        if (cancelled) return;
        const files: Record<string, string[]> = {};
        details.forEach((d, i) => {
          if (d !== null) files[tlist[i]?.slug ?? ""] = Object.keys(d.files);
        });
        setThemeFiles(files);
      } catch (err) {
        if (!cancelled) setError(err instanceof Error ? err.message : "Failed to load the capability matrix.");
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const loading = plugins === null || themes === null;
  const activeSlug = activeTheme?.slug ?? null;

  return (
    <div>
      <Card
        title="Capability matrix"
        sub="Compatibility as a written promise: what each theme supports, what each plugin provides, and what is planned. The shipped sections below come from the live manifests and theme files — not from a document."
      >
        {error !== null ? <Alert tone="err" onDismiss={() => setError(null)}>{error}</Alert> : null}
        {loading ? (
          <Skeleton height={180} label="Loading capability matrix" />
        ) : (
          <>
            <h3>Themes × plugin templates</h3>
            <p className="muted">
              A cell says whether the theme ships the plugin&apos;s template. When it does not, the plugin&apos;s own
              fallback template applies — the Plugins page shows, per plugin, which templates are currently falling back
              on the active theme{activeSlug !== null ? ` (${activeTheme?.name ?? activeSlug})` : ""}.
            </p>
            <Table
              caption="Themes and the plugin templates they ship"
              columns={[
                { key: "theme", label: "Theme" },
                ...PLUGIN_TEMPLATES.map((t) => ({ key: t.name, label: `${t.name} (${t.plugin})` })),
              ]}
              rows={(themes ?? []).map((t) => {
                const files = themeFiles[t.slug] ?? [];
                const row: Record<string, React.ReactNode> = {
                  key: t.slug,
                  theme: (
                    <div>
                      <strong>{t.name}</strong> <span className="muted">v{t.version}</span>
                      {t.slug === activeSlug ? <Badge tone="teal">Active</Badge> : null}
                    </div>
                  ),
                };
                for (const tpl of PLUGIN_TEMPLATES) {
                  const ships = files.includes(`templates/${tpl.name}.html`);
                  row[tpl.name] = ships ? (
                    <Badge tone="teal">Theme</Badge>
                  ) : (
                    <Badge tone="amber">Plugin fallback</Badge>
                  );
                }
                return row;
              })}
              empty={<EmptyState icon="themes" title="No themes found" description="The built-in themes should always be listed here." />}
            />
            {(plugins ?? []).filter((p) => p.activation !== null && Object.keys(p.activation.templates).length > 0).length > 0 ? (
              <p className="muted" style={{ marginTop: 8 }}>
                <strong>Fallback in use right now:</strong>{" "}
                {(plugins ?? [])
                  .filter((p) => p.activation !== null)
                  .flatMap((p) =>
                    Object.entries(p.activation?.templates ?? {})
                      .filter(([, source]) => source !== "theme")
                      .map(([name]) => `${p.name} — ${name}`),
                  )
                  .join("; ") || "none — every active plugin's templates come from the active theme."}
              </p>
            ) : null}

            <h3 style={{ marginTop: 24 }}>Plugins — what each provides</h3>
            <Table
              caption="Plugins and what each provides"
              columns={[
                { key: "plugin", label: "Plugin" },
                { key: "status", label: "Status" },
                { key: "provides", label: "Provides" },
                { key: "mail", label: "Mail (kernel templates)" },
                { key: "dashboard", label: "Dashboard" },
              ]}
              rows={(plugins ?? []).map((p) => ({
                key: p.slug,
                plugin: (
                  <div>
                    <strong>{p.name}</strong> <span className="muted">v{p.version}</span>
                    <div className="muted">{p.description}</div>
                  </div>
                ),
                status: <Badge tone={statusTone(p.status)}>{p.status}</Badge>,
                provides: (
                  <div>
                    <div>{p.routes.length} routes · {p.tables.length} tables</div>
                    <div className="muted">
                      {p.approval.capabilities.length > 0
                        ? p.approval.capabilities.map((c) => c.id).join(", ")
                        : "no capabilities beyond the kernel"}
                    </div>
                    <div className="muted">
                      {p.menu.length > 0 ? `Menu: ${p.menu.map((m) => m.label).join(", ")}` : "No menu section"}
                    </div>
                  </div>
                ),
                mail: p.mailTemplates.length > 0 ? p.mailTemplates.join(", ") : "—",
                dashboard:
                  p.dashboard !== null && p.dashboard.widgets.length > 0
                    ? `${p.dashboard.section}: ${p.dashboard.widgets.join(", ")}`
                    : p.dashboard !== null
                      ? `${p.dashboard.section} (no widgets)`
                      : "—",
              }))}
              empty={<EmptyState icon="package" title="No plugins found" description="The built-in plugin list could not be loaded." />}
            />
            <p className="muted">
              Capabilities are the manifest&apos;s own ids; the plain-language meaning of each is on the Plugins page,
              in the approval summary shown before activation. Mail goes through the kernel mail service only — a plugin
              lists here only the templates it actually sends.
            </p>

            <h3 style={{ marginTop: 24 }}>Planned — not shipped</h3>
            <p className="muted">
              Honest limits, stated in the product. These are not hidden, not promised for a date, and not claimed
              anywhere else on this page.
            </p>
            <Table
              caption="Planned work and honest limits"
              columns={[
                { key: "area", label: "Area" },
                { key: "item", label: "Not shipped" },
                { key: "reason", label: "Why not" },
                { key: "source", label: "Recorded in" },
              ]}
              rows={PLANNED.map((p, i) => ({
                key: `${p.area}-${i}`,
                area: p.area,
                item: p.item,
                reason: p.reason,
                source: p.source,
              }))}
            />
          </>
        )}
      </Card>
    </div>
  );
}
