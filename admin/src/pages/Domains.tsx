/**
 * Domains (P2, Settings > Domains) — claim a subdomain on the
 * platform domain, rename it (the old name redirects for 90 days),
 * or attach a custom domain with live DNS verification.
 *
 * What works free, and what does not (proposal p10 vs the 20 Nov Q14
 * decision — do not hide this): subdomains on the platform domain
 * work fully — claim one and the site is live at
 * `<name>.wordless.site` on the next request. A custom domain's DNS
 * can be verified here (the record to add is shown, and a failed
 * check names the record that is actually there), but the domain
 * does not SERVE the site until the platform mapping exists — that
 * needs Cloudflare for SaaS, which is paid and undecided. A verified
 * custom domain therefore reads "DNS verified — not serving yet",
 * never "Live". See docs/v3/P2-COMPLETION.md.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type { DomainRecord, DomainStatus, SiteDomains, SubdomainCheck } from "../lib/types";
import { Alert, Badge, Button, Card, Input, Skeleton, Table } from "../components/elements";

function statusTone(status: DomainStatus): "teal" | "amber" | "red" | "grey" {
  switch (status) {
    case "active":
    case "dns_verified":
      return "teal";
    case "pending_verification":
      return "amber";
    case "failed":
      return "red";
    case "redirect":
    default:
      return "grey";
  }
}

function statusLabel(d: DomainRecord): string {
  switch (d.status) {
    case "active":
      return "Live";
    case "pending_verification":
      return "Waiting for DNS";
    case "dns_verified":
      return "DNS verified — not serving yet";
    case "failed":
      return "DNS check failed";
    case "redirect":
      return "Redirecting (90 days)";
    default:
      return d.status;
  }
}

function formatDate(iso: string | null): string {
  if (!iso) return "—";
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString();
}

export function DomainsPage({ siteId }: { siteId: number }): React.ReactElement {
  const [data, setData] = useState<SiteDomains | null>(null);
  const [allDomains, setAllDomains] = useState<DomainRecord[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [label, setLabel] = useState("");
  const [check, setCheck] = useState<SubdomainCheck | null>(null);
  const [checking, setChecking] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [customHost, setCustomHost] = useState("");
  const [customInfo, setCustomInfo] = useState<{ valid: boolean; expectedRecord: string } | null>(null);
  const [renameLabel, setRenameLabel] = useState("");
  const [deletingId, setDeletingId] = useState<number | null>(null);

  // 15s ceiling with one retry (see lib/api.ts): a stalled call
  // surfaces an error with a Retry button instead of leaving this
  // page on its skeleton forever.
  const load = useCallback(async () => {
    setError(null);
    try {
      setData(await api.listDomains(siteId, { timeoutMs: 15_000 }));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load domains.");
    }
    // Network list: only network admins see it; anyone else gets a
    // 403 and the section simply stays hidden.
    try {
      setAllDomains(await api.listAllDomains({ timeoutMs: 15_000 }));
    } catch {
      setAllDomains(null);
    }
  }, [siteId]);

  useEffect(() => {
    void load();
  }, [load]);

  // Live availability check, debounced while the owner types.
  useEffect(() => {
    const value = label.trim().toLowerCase();
    if (value === "") {
      setCheck(null);
      return;
    }
    const t = window.setTimeout(() => {
      setChecking(true);
      void api
        .checkSubdomain(siteId, value)
        .then((c) => {
          setCheck(c);
          setChecking(false);
        })
        .catch(() => setChecking(false));
    }, 400);
    return () => window.clearTimeout(t);
  }, [label, siteId]);

  const platformDomain =
    data?.currentSubdomain?.split(".").slice(1).join(".") ||
    check?.hostname?.split(".").slice(1).join(".") ||
    "wordless.site";

  const claim = async (): Promise<void> => {
    if (!check?.available) return;
    setError(null);
    setNotice(null);
    setBusy("claim");
    try {
      const d = await api.claimSubdomain(siteId, label.trim().toLowerCase());
      setNotice(`Your site is now live at ${d.hostname}.`);
      setLabel("");
      setCheck(null);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to claim the subdomain.");
    } finally {
      setBusy(null);
    }
  };

  const rename = async (domainId: number): Promise<void> => {
    setError(null);
    setNotice(null);
    setBusy("rename");
    try {
      const { domain, redirectFrom } = await api.renameDomain(siteId, domainId, renameLabel.trim().toLowerCase());
      setNotice(
        `Your site is now live at ${domain.hostname}. ${redirectFrom.hostname} redirects to it until ${formatDate(redirectFrom.redirectUntil)} (90 days).`,
      );
      setRenameLabel("");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to rename the subdomain.");
    } finally {
      setBusy(null);
    }
  };

  const checkCustom = async (): Promise<void> => {
    setError(null);
    setBusy("custom-check");
    try {
      setCustomInfo(await api.checkCustomDomain(siteId, customHost.trim().toLowerCase()));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to check the domain.");
    } finally {
      setBusy(null);
    }
  };

  const attach = async (): Promise<void> => {
    setError(null);
    setNotice(null);
    setBusy("custom-attach");
    try {
      const d = await api.attachCustomDomain(siteId, customHost.trim().toLowerCase());
      setNotice(`“${d.hostname}” is attached. Add the DNS record below, then press Verify — the status updates on this page.`);
      setCustomHost("");
      setCustomInfo(null);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to attach the domain.");
    } finally {
      setBusy(null);
    }
  };

  const verify = async (d: DomainRecord): Promise<void> => {
    setError(null);
    setNotice(null);
    setBusy(`verify-${d.id}`);
    try {
      const updated = await api.verifyDomain(siteId, d.id);
      if (updated.status === "dns_verified") {
        setNotice(
          `DNS for “${updated.hostname}” is correct. It is not serving the site yet — that needs the platform mapping (Cloudflare for SaaS, paid, undecided).`,
        );
      } else if (updated.status === "failed") {
        setError(
          `DNS for “${updated.hostname}” is wrong: it points to ${updated.dnsFound ?? "nothing"} — the record must be ${updated.dnsExpected ?? "a CNAME to " + platformDomain}. Fix the record at your registrar, then press Verify again.`,
        );
      } else if (updated.checkError) {
        setError(`The DNS check could not run: ${updated.checkError}`);
      }
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to verify the domain.");
    } finally {
      setBusy(null);
    }
  };

  const remove = async (d: DomainRecord): Promise<void> => {
    if (deletingId !== d.id) {
      setDeletingId(d.id);
      return;
    }
    setError(null);
    setNotice(null);
    setBusy(`delete-${d.id}`);
    try {
      await api.deleteDomain(siteId, d.id);
      setNotice(`“${d.hostname}” was removed${d.status === "redirect" ? " — the redirect ends now" : ""}.`);
      setDeletingId(null);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to remove the domain.");
    } finally {
      setBusy(null);
    }
  };

  if (data === null && error === null) {
    return <Skeleton height={220} label="Loading domains" />;
  }

  if (data === null) {
    return (
      <div>
        <Alert tone="err" title="Domains couldn't load" onDismiss={() => setError(null)}>
          {error ?? "Failed to load domains."} Nothing was changed — try again.
        </Alert>
        <Button variant="primary" onClick={() => void load()}>
          Try again
        </Button>
      </div>
    );
  }

  const domains = data?.domains ?? [];
  const current = domains.find((d) => d.kind === "subdomain" && d.status === "active") ?? null;
  const customs = domains.filter((d) => d.kind === "custom");
  const redirects = domains.filter((d) => d.status === "redirect");
  const others = (allDomains ?? []).filter((d) => d.siteId !== siteId);

  return (
    <div>
      {error !== null ? <Alert tone="err" onDismiss={() => setError(null)}>{error}</Alert> : null}
      {notice !== null ? <Alert tone="ok" onDismiss={() => setNotice(null)}>{notice}</Alert> : null}

      <Card title="Your subdomain" sub={`Your site's address on the platform domain (${platformDomain}). Claim a name and the site is live at it on the next request.`}>
        {current ? (
          <div>
            <p style={{ marginTop: 0 }}>
              Live at <strong>{current.hostname}</strong> <Badge tone="teal">Live</Badge>
            </p>
            <Input
              label="Rename to"
              value={renameLabel}
              onChange={(e) => setRenameLabel(e.target.value)}
              placeholder="new-name"
              hint={`The old address ${current.hostname} will redirect to the new one for 90 days, so links and bookmarks keep working.`}
            />
            <Button variant="secondary" disabled={busy === "rename" || renameLabel.trim() === ""} onClick={() => void rename(current.id)}>
              {busy === "rename" ? "Renaming…" : "Rename subdomain"}
            </Button>
          </div>
        ) : (
          <div>
            <p className="muted" style={{ marginTop: 0 }}>This site has no subdomain yet — it is reached by its path or the main domain.</p>
            <Input
              label="Claim a subdomain"
              value={label}
              onChange={(e) => setLabel(e.target.value)}
              placeholder="yourschool"
              hint={`Lowercase letters, numbers and hyphens, 1–63 characters. The site will be live at <name>.${platformDomain}.`}
            />
            {checking ? <p className="muted">Checking…</p> : null}
            {check !== null && !checking ? (
              <p className="muted" style={{ marginTop: 0 }}>
                {check.valid === false ? (
                  <>“{check.label}” is not a valid name — use lowercase letters, numbers and hyphens, no leading or trailing hyphen.</>
                ) : check.available ? (
                  <>✓ <strong>{check.hostname}</strong> is available.</>
                ) : (
                  <>{check.reason ?? `“${check.label}” is taken.`}</>
                )}
              </p>
            ) : null}
            <Button variant="primary" disabled={busy === "claim" || check?.available !== true} onClick={() => void claim()}>
              {busy === "claim" ? "Claiming…" : "Claim subdomain"}
            </Button>
          </div>
        )}
      </Card>

      {redirects.length > 0 ? (
        <Card title="Redirects from old subdomains" sub="Old names redirect to the current subdomain for 90 days after a rename, then free up.">
          <Table
            caption="Redirects"
            className="table-domains"
            columns={[
              { key: "from", label: "Old address" },
              { key: "to", label: "Redirects to" },
              { key: "until", label: "Until" },
              { key: "actions", label: "" },
            ]}
            rows={redirects.map((d) => ({
              key: String(d.id),
              from: d.hostname,
              to: d.redirectTo ?? "—",
              until: formatDate(d.redirectUntil),
              actions: (
                <Button
                  variant="ghost"
                  size="small"
                  disabled={busy === `delete-${d.id}`}
                  onClick={() => void remove(d)}
                >
                  {deletingId === d.id ? "Press again to end the redirect now" : "End redirect"}
                </Button>
              ),
            }))}
          />
        </Card>
      ) : null}

      <Card
        title="Custom domain"
        sub="Attach your own domain (for example example.org). You add one DNS record at your registrar; Wordless checks it live on this page."
      >
        <p className="muted" style={{ marginTop: 0 }}>
          A custom domain whose DNS verifies is <strong>not live yet</strong>: serving a custom domain needs the
          platform mapping (Cloudflare for SaaS), which is paid and has not been decided. Verification here proves
          your DNS is right, so the domain works the moment the mapping is switched on.
        </p>
        <Input
          label="Your domain"
          value={customHost}
          onChange={(e) => {
            setCustomHost(e.target.value);
            setCustomInfo(null);
          }}
          placeholder="example.org"
        />
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <Button variant="secondary" disabled={busy === "custom-check" || customHost.trim() === ""} onClick={() => void checkCustom()}>
            {busy === "custom-check" ? "Checking…" : "Show the DNS record to add"}
          </Button>
          <Button variant="primary" disabled={busy === "custom-attach" || customInfo?.valid !== true} onClick={() => void attach()}>
            {busy === "custom-attach" ? "Attaching…" : "Attach domain"}
          </Button>
        </div>
        {customInfo !== null ? (
          customInfo.valid ? (
            <p style={{ marginBottom: 0 }}>
              Add this one record at your registrar: <code>CNAME {customHost.trim().toLowerCase()} → {platformDomain}</code>
              <br />
              <span className="muted">Then press Attach above, and Verify once the record has propagated.</span>
            </p>
          ) : (
            <p style={{ marginBottom: 0 }}>“{customHost.trim()}” is not a valid domain name.</p>
          )
        ) : null}
        {customs.length > 0 ? (
          <div style={{ marginTop: 16 }}>
            <Table
              caption="Attached custom domains"
              className="table-domains"
              columns={[
                { key: "domain", label: "Domain" },
                { key: "status", label: "Status" },
                { key: "record", label: "DNS record" },
                { key: "actions", label: "" },
              ]}
              rows={customs.map((d) => ({
                key: String(d.id),
                domain: d.hostname,
                status: (
                  <span>
                    <Badge tone={statusTone(d.status)}>{statusLabel(d)}</Badge>
                    {d.status === "failed" && d.dnsFound ? (
                      <div className="muted" style={{ marginTop: 4 }}>
                        It points to {d.dnsFound} — the record must be {d.dnsExpected ?? "a CNAME to " + platformDomain}.
                      </div>
                    ) : null}
                    {d.checkError ? <div className="muted" style={{ marginTop: 4 }}>{d.checkError}</div> : null}
                    {d.lastCheckedAt ? (
                      <div className="muted" style={{ marginTop: 4 }}>Last checked {formatDate(d.lastCheckedAt)}</div>
                    ) : null}
                  </span>
                ),
                record: <code>{d.dnsExpected ?? "—"}</code>,
                actions: (
                  <span style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                    <Button variant="secondary" size="small" disabled={busy === `verify-${d.id}`} onClick={() => void verify(d)}>
                      {busy === `verify-${d.id}` ? "Verifying…" : "Verify now"}
                    </Button>
                    <Button variant="ghost" size="small" disabled={busy === `delete-${d.id}`} onClick={() => void remove(d)}>
                      {deletingId === d.id ? "Press again to remove" : "Remove"}
                    </Button>
                  </span>
                ),
              }))}
            />
          </div>
        ) : null}
      </Card>

      {others.length > 0 ? (
        <Card title="All sites' domains" sub="Network-admin view: every site's domains on this network.">
          <Table
            caption="All domains"
            className="table-domains"
            columns={[
              { key: "site", label: "Site" },
              { key: "hostname", label: "Hostname" },
              { key: "kind", label: "Kind" },
              { key: "status", label: "Status" },
            ]}
            rows={others.map((d) => ({
              key: String(d.id),
              site: String(d.siteId),
              hostname: d.hostname,
              kind: d.kind,
              status: <Badge tone={statusTone(d.status)}>{statusLabel(d)}</Badge>,
            }))}
          />
        </Card>
      ) : null}
    </div>
  );
}
