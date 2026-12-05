/**
 * Settings > Mail (WORDLESS v3, Package B — kernel mail service).
 *
 * One provider for core + every plugin. The owner picks a provider,
 * fills in the non-secret settings, and presses Test — no code and
 * no `wrangler` command for the settings themselves. Secrets (API
 * keys, SMTP passwords, Cloudflare tokens) are never typed into a
 * form that stores them: the page shows whether each secret is set
 * and the exact `wrangler secret put` command for the one that is
 * missing. Status is always live: Connected, Ready, Test Mode, or
 * Failed with the exact reason — never a silent "pending".
 *
 * Honest SMTP note, shown on the page itself: Workers have no TCP
 * sockets, so the Worker cannot speak SMTP directly. The SMTP form
 * collects host/port/TLS/credentials plus an HTTP-to-SMTP relay URL;
 * with no relay, SMTP reports Failed with that exact reason.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type {
  MailDnsGuidance,
  MailLogList,
  MailQueueList,
  MailSettings,
  MailStatus,
  MailTemplateInfo,
} from "../lib/types";
import { EmptyState, ErrorBox, Pagination, Spinner } from "../components/ui";

const PROVIDERS: Array<{ id: string; name: string; hint: string }> = [
  { id: "mock", name: "Test Mode (log only)", hint: "Messages are recorded in the log, never delivered. The safe default." },
  { id: "resend", name: "Resend", hint: "Paste a Resend API key. Free tier: 100 emails/day." },
  { id: "sendgrid", name: "SendGrid", hint: "Paste a SendGrid API key. Free tier: 100 emails/day." },
  { id: "mailgun", name: "Mailgun", hint: "Paste a Mailgun API key and your sending domain below." },
  { id: "brevo", name: "Brevo", hint: "Paste a Brevo API key. Free tier: 300 emails/day." },
  { id: "postmark", name: "Postmark", hint: "Paste a Postmark server token. Free tier: 100 emails/month." },
  { id: "generic", name: "Generic HTTP endpoint", hint: "Your own Resend/SendGrid-shaped endpoint URL + key." },
  { id: "cloudflare", name: "Cloudflare Email Sending", hint: "Public beta; needs the Workers Paid plan and a domain on Cloudflare DNS." },
  { id: "smtp", name: "SMTP (via relay)", hint: "Your SMTP account + an HTTP-to-SMTP relay URL. The Worker cannot open SMTP connections directly." },
];

const STATUS_LABEL: Record<string, string> = {
  connected: "Connected",
  ready: "Ready — not yet verified",
  test_mode: "Test Mode",
  failed: "Failed",
  not_configured: "Not configured",
};

export function MailPage(): React.ReactElement {
  const [status, setStatus] = useState<MailStatus | null>(null);
  const [settings, setSettings] = useState<MailSettings | null>(null);
  const [dns, setDns] = useState<MailDnsGuidance | null>(null);
  const [templates, setTemplates] = useState<MailTemplateInfo[]>([]);
  const [log, setLog] = useState<MailLogList | null>(null);
  const [queue, setQueue] = useState<MailQueueList | null>(null);
  const [logPage, setLogPage] = useState(1);
  const [logQuery, setLogQuery] = useState("");
  const [logStatus, setLogStatus] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testTo, setTestTo] = useState("");

  const load = useCallback(async () => {
    try {
      const [st, se, dn, tm] = await Promise.all([
        api.getMailStatus(),
        api.getMailSettings(),
        api.getMailDns(),
        api.listMailTemplates(),
      ]);
      setStatus(st);
      setSettings(se);
      setDns(dn);
      setTemplates(tm);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load mail settings.");
    } finally {
      setLoading(false);
    }
  }, []);

  const loadLog = useCallback(async (page: number, q: string, st: string) => {
    try {
      setLog(await api.listKernelMailLog(page, q, st));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load the mail log.");
    }
  }, []);

  const loadQueue = useCallback(async () => {
    try {
      setQueue(await api.listMailQueue(""));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load the mail queue.");
    }
  }, []);

  useEffect(() => {
    void load();
    void loadQueue();
  }, [load, loadQueue]);
  useEffect(() => {
    void loadLog(logPage, logQuery, logStatus);
  }, [logPage, logQuery, logStatus, loadLog]);

  const fail = (err: unknown): void => {
    setError(err instanceof Error ? err.message : "Something went wrong.");
  };

  const set = <K extends keyof MailSettings>(key: K, value: MailSettings[K]): void => {
    setSettings((s) => (s === null ? s : { ...s, [key]: value }));
  };

  const save = async (e: React.FormEvent): Promise<void> => {
    e.preventDefault();
    if (settings === null) return;
    setError(null);
    setNotice(null);
    setSaving(true);
    try {
      const saved = await api.updateMailSettings({
        provider: settings.provider,
        fromName: settings.fromName,
        fromEmail: settings.fromEmail,
        replyTo: settings.replyTo,
        mailgunDomain: settings.mailgunDomain,
        apiUrl: settings.apiUrl,
        cfAccountId: settings.cfAccountId,
        smtpHost: settings.smtpHost,
        smtpPort: settings.smtpPort,
        smtpTls: settings.smtpTls,
        smtpUser: settings.smtpUser,
        smtpRelayUrl: settings.smtpRelayUrl,
        dailyCap: settings.dailyCap,
        pluginCap: settings.pluginCap,
      });
      setSettings(saved);
      setNotice("Mail settings saved. If the provider needs a secret, set it with the command below — the dashboard never stores secrets.");
      await load();
      await loadQueue();
    } catch (err) {
      fail(err);
    } finally {
      setSaving(false);
    }
  };

  const sendTest = async (e: React.FormEvent): Promise<void> => {
    e.preventDefault();
    setError(null);
    setNotice(null);
    setTesting(true);
    try {
      const out = await api.sendMailTest(testTo.trim());
      if (out.delivered) {
        setNotice(`Test email sent to ${testTo.trim()} — the provider accepted it. Status is now Connected.`);
      } else {
        setError(out.error ?? "The test email did not send. See the queue below for the exact reason.");
      }
      await load();
      await loadQueue();
      void loadLog(1, logQuery, logStatus);
    } catch (err) {
      fail(err);
    } finally {
      setTesting(false);
    }
  };

  const retryDue = async (): Promise<void> => {
    setError(null);
    try {
      const out = await api.retryMailDue();
      setNotice(`Retry run: ${out.attempted} attempted, ${out.sent} sent, ${out.failed} failed, ${out.stillQueued} still queued.`);
      await load();
      await loadQueue();
    } catch (err) {
      fail(err);
    }
  };

  const retryOne = async (id: number): Promise<void> => {
    setError(null);
    try {
      const out = await api.retryMailQueued(id);
      if (out.delivered) setNotice(`Mail #${id} sent.`);
      else setError(out.error ?? `Mail #${id} still did not send.`);
      await load();
      await loadQueue();
    } catch (err) {
      fail(err);
    }
  };

  const confirmDns = async (): Promise<void> => {
    setError(null);
    try {
      await api.updateMailSettings({ dnsVerified: true });
      setNotice("Recorded: you confirmed the DNS records are in place. Wordless does not verify DNS live yet.");
      await load();
    } catch (err) {
      fail(err);
    }
  };

  if (loading || settings === null) return <Spinner />;

  const provider = PROVIDERS.find((p) => p.id === settings.provider) ?? PROVIDERS[0]!;
  const secretCommand =
    status?.secretName === "MAIL_API_KEY"
      ? "wrangler secret put MAIL_API_KEY"
      : status?.secretName === "MAIL_SMTP_PASSWORD"
        ? "wrangler secret put MAIL_SMTP_PASSWORD"
        : status?.secretName === "MAIL_CF_API_TOKEN"
          ? "wrangler secret put MAIL_CF_API_TOKEN"
          : null;

  return (
    <div>
      {error !== null && <ErrorBox message={error} onDismiss={() => setError(null)} />}
      {notice !== null && (
        <p className="notice" role="status">
          {notice}
        </p>
      )}
      <p className="muted">
        One provider for the whole site — core, Edu, Market and Socio all send through it. Switching provider here
        switches all of them at once; no code change, no per-plugin setup.
      </p>

      <h3>Status</h3>
      {status === null ? (
        <Spinner />
      ) : (
        <>
          <p>
            <strong>{STATUS_LABEL[status.status] ?? status.status}</strong> — {status.reason}
          </p>
          <p className="muted">
            Provider: {status.provider} · From: {status.fromEmail || "not set"} · Sent today: {status.sentToday} /{" "}
            {status.dailyCap} · Queued: {status.queued} · Failed: {status.failed}
            {status.lastSentAt !== null && status.lastSentAt !== undefined ? ` · Last sent: ${status.lastSentAt}` : ""}
          </p>
          {status.secretName !== "" && (
            <p className="muted">
              Secret {status.secretName}: {status.secretSet ? "set" : "NOT set"}
              {!status.secretSet && secretCommand !== null && (
                <>
                  {" — set it with "}
                  <code>{secretCommand}</code>
                  {" (or in the Cloudflare dashboard). The dashboard never asks for the secret value and never stores it."}
                </>
              )}
            </p>
          )}
        </>
      )}

      <h3>Provider</h3>
      <form onSubmit={(e) => void save(e)} className="form-grid">
        <label>
          Provider
          <select value={settings.provider} onChange={(e) => set("provider", e.target.value)}>
            {PROVIDERS.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        <p className="muted">{provider.hint}</p>
        <label>
          Sender name
          <input value={settings.fromName} onChange={(e) => set("fromName", e.target.value)} maxLength={200} />
        </label>
        <label>
          Sender email
          <input
            value={settings.fromEmail}
            onChange={(e) => set("fromEmail", e.target.value)}
            type="email"
            maxLength={200}
            placeholder="hello@yourschool.example"
          />
        </label>
        <label>
          Reply-to (optional, defaults to the sender email)
          <input value={settings.replyTo} onChange={(e) => set("replyTo", e.target.value)} type="email" maxLength={200} />
        </label>

        {settings.provider === "mailgun" && (
          <label>
            Mailgun sending domain
            <input
              value={settings.mailgunDomain}
              onChange={(e) => set("mailgunDomain", e.target.value)}
              maxLength={200}
              placeholder="mg.yourschool.example"
            />
          </label>
        )}
        {settings.provider === "generic" && (
          <label>
            API URL (generic HTTP endpoint)
            <input
              value={settings.apiUrl}
              onChange={(e) => set("apiUrl", e.target.value)}
              maxLength={500}
              placeholder="https://api.example.com/send"
            />
          </label>
        )}
        {settings.provider === "cloudflare" && (
          <label>
            Cloudflare account id
            <input value={settings.cfAccountId} onChange={(e) => set("cfAccountId", e.target.value)} maxLength={100} />
          </label>
        )}
        {settings.provider === "smtp" && (
          <>
            <p className="muted">
              Workers have no TCP sockets, so the Worker cannot speak SMTP directly. It POSTs the message to your
              relay URL over HTTPS, and the relay speaks SMTP to the host below. With no relay URL, SMTP reports
              Failed and mail is queued — it never pretends to send.
            </p>
            <label>
              SMTP host
              <input
                value={settings.smtpHost}
                onChange={(e) => set("smtpHost", e.target.value)}
                maxLength={200}
                placeholder="smtp.gmail.com"
              />
            </label>
            <label>
              SMTP port
              <select value={settings.smtpPort} onChange={(e) => set("smtpPort", Number(e.target.value))}>
                <option value={587}>587 (STARTTLS)</option>
                <option value={465}>465 (implicit TLS)</option>
                <option value={25}>25 (usually blocked — use 587)</option>
              </select>
            </label>
            <label>
              TLS mode
              <select value={settings.smtpTls} onChange={(e) => set("smtpTls", e.target.value)}>
                <option value="starttls">STARTTLS (port 587)</option>
                <option value="tls">Implicit TLS (port 465)</option>
              </select>
            </label>
            <label>
              SMTP username
              <input value={settings.smtpUser} onChange={(e) => set("smtpUser", e.target.value)} maxLength={200} />
            </label>
            <label>
              SMTP password — set with `wrangler secret put MAIL_SMTP_PASSWORD`, never typed here
              <input value="" disabled placeholder="Secret is set outside the dashboard" />
            </label>
            <label>
              HTTP-to-SMTP relay URL
              <input
                value={settings.smtpRelayUrl}
                onChange={(e) => set("smtpRelayUrl", e.target.value)}
                maxLength={500}
                placeholder="https://relay.example.com/send"
              />
            </label>
          </>
        )}

        <label>
          Daily cap (all plugins, this site)
          <input
            type="number"
            min={1}
            max={10000}
            value={settings.dailyCap}
            onChange={(e) => set("dailyCap", Number(e.target.value))}
          />
        </label>
        <label>
          Per-plugin daily cap
          <input
            type="number"
            min={1}
            max={10000}
            value={settings.pluginCap}
            onChange={(e) => set("pluginCap", Number(e.target.value))}
          />
        </label>
        <button type="submit" className="btn-primary" disabled={saving}>
          Save mail settings
        </button>
      </form>

      <h3>Test connection</h3>
      <p className="muted">
        Sends a real test email through the configured provider. In Test Mode it is logged, not delivered — the page
        says so.
      </p>
      <form onSubmit={(e) => void sendTest(e)} className="form-grid">
        <label>
          Send the test to
          <input
            value={testTo}
            onChange={(e) => setTestTo(e.target.value)}
            type="email"
            maxLength={200}
            placeholder="you@example.com"
          />
        </label>
        <button type="submit" className="btn-primary" disabled={testing || testTo.trim() === ""}>
          Send test email
        </button>
      </form>

      <h3>SPF / DKIM / DMARC</h3>
      {dns === null ? (
        <Spinner />
      ) : dns.domain === "" ? (
        <p className="muted">Set a sender email above first — the records are built from its domain.</p>
      ) : (
        <>
          <p className="muted">
            {dns.verified
              ? `Domain ${dns.domain} is marked verified (your confirmation — Wordless does not check DNS live yet).`
              : `Domain ${dns.domain} is NOT verified. Mail from an unverified domain is far more likely to land in spam.`}
          </p>
          <div className="table-wrap table-mail">
            <table>
              <thead>
                <tr>
                  <th>Type</th>
                  <th>Host</th>
                  <th>Value</th>
                  <th>Why</th>
                </tr>
              </thead>
              <tbody>
                {dns.records.map((r, i) => (
                  <tr key={i}>
                    <td>{r.recordType}</td>
                    <td>{r.host}</td>
                    <td>
                      <code>{r.value}</code>
                    </td>
                    <td>{r.purpose}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <p className="muted">{dns.note}</p>
          {!dns.verified && (
            <button type="button" className="btn-primary" onClick={() => void confirmDns()}>
              I added these records
            </button>
          )}
        </>
      )}

      <h3>Queue — mail waiting or failed</h3>
      <p className="muted">
        A failed send never breaks the action that triggered it (order, admission, comment). The mail waits here with
        its exact error and retries with backoff — or retry it now. Retries also run every 5 minutes with the
        scheduled-post sweep; no extra cron trigger is used.
      </p>
      <button type="button" onClick={() => void retryDue()}>
        Retry all due mail now
      </button>{" "}
      {queue === null ? (
        <Spinner />
      ) : queue.entries.length === 0 ? (
        <EmptyState>No mail in the queue.</EmptyState>
      ) : (
        <div className="table-wrap table-mail">
          <table>
            <thead>
              <tr>
                <th>To</th>
                <th>Subject</th>
                <th>Plugin</th>
                <th>Status</th>
                <th>Attempts</th>
                <th>Next retry</th>
                <th>Error</th>
                <th></th>
              </tr>
            </thead>
            <tbody>
              {queue.entries.map((q) => (
                <tr key={q.id}>
                  <td>{q.toEmail}</td>
                  <td>{q.subject}</td>
                  <td>{q.pluginSlug}</td>
                  <td>{q.status}</td>
                  <td>{q.attempts}</td>
                  <td>{q.nextRetryAt || "—"}</td>
                  <td>{q.lastError || "—"}</td>
                  <td>
                    {(q.status === "queued" || q.status === "failed") && (
                      <button type="button" onClick={() => void retryOne(q.id)}>
                        Retry
                      </button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      <h3>Mail log</h3>
      <p className="muted">
        “logged” means recorded in Test Mode, not delivered. “sent” means the provider accepted the message. “failed”
        means the provider refused it — the reason is in the row.
      </p>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          setLogPage(1);
          void loadLog(1, logQuery, logStatus);
        }}
        className="form-grid"
      >
        <label>
          Search (recipient, subject, template)
          <input value={logQuery} onChange={(e) => setLogQuery(e.target.value)} maxLength={200} />
        </label>
        <label>
          Status
          <select value={logStatus} onChange={(e) => setLogStatus(e.target.value)}>
            <option value="">All</option>
            <option value="sent">Sent</option>
            <option value="failed">Failed</option>
            <option value="logged">Logged (test mode)</option>
          </select>
        </label>
        <button type="submit" className="btn-primary">
          Search
        </button>
      </form>
      {log === null ? (
        <Spinner />
      ) : log.entries.length === 0 ? (
        <EmptyState>No mail yet.</EmptyState>
      ) : (
        <>
          <div className="table-wrap table-mail">
            <table>
              <thead>
                <tr>
                  <th>To</th>
                  <th>Subject</th>
                  <th>Plugin</th>
                  <th>Template</th>
                  <th>Status</th>
                  <th>Error</th>
                  <th>When</th>
                </tr>
              </thead>
              <tbody>
                {log.entries.map((m) => (
                  <tr key={m.id}>
                    <td>{m.toEmail}</td>
                    <td>{m.subject}</td>
                    <td>{m.pluginSlug}</td>
                    <td>{m.templateId || "—"}</td>
                    <td>{m.status}</td>
                    <td>{m.error || "—"}</td>
                    <td>{m.createdAt}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <Pagination page={log.page} totalPages={log.totalPages} total={log.total} onPage={setLogPage} />
        </>
      )}

      <h3>Templates</h3>
      <p className="muted">
        Shared templates for core and every plugin. Plugins call the kernel with a template id — they never build
        their own mail.
      </p>
      {templates.length === 0 ? (
        <EmptyState>No templates.</EmptyState>
      ) : (
        <div className="table-wrap table-mail">
          <table>
            <thead>
              <tr>
                <th>Template</th>
                <th>Plugin</th>
                <th>When it is sent</th>
                <th>Variables</th>
              </tr>
            </thead>
            <tbody>
              {templates.map((t) => (
                <tr key={t.id}>
                  <td>{t.id}</td>
                  <td>{t.plugin}</td>
                  <td>{t.description}</td>
                  <td>{t.variables.join(", ")}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
