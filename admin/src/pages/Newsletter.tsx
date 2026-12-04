/**
 * Newsletter (WORDLESS v3, Package B — new-plugins builder #1).
 *
 * Lists, subscribers (double opt-in), campaigns (sent through the
 * kernel mail service), and the autoresponder welcome series. Open
 * and click tracking is privacy-first by design: the pixel and the
 * click redirect carry only the campaign id, so the dashboard shows
 * aggregate opens/clicks per day — never who opened, never an IP,
 * never a cookie. The subscribe block for Writer Studio is the
 * public subscribe page (`/newsletter/subscribe?list=<slug>`) plus
 * the embed snippet shown below; paste it into any post as an HTML
 * block.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type {
  NewsletterCampaign,
  NewsletterList,
  NewsletterSeries,
  NewsletterStats,
  NewsletterSubscriber,
} from "../lib/types";
import { EmptyState, ErrorBox, Spinner } from "../components/ui";
import { Card, StatCard } from "../components/elements";

export function NewsletterPage(): React.ReactElement {
  const [stats, setStats] = useState<NewsletterStats | null>(null);
  const [lists, setLists] = useState<NewsletterList[]>([]);
  const [selected, setSelected] = useState<NewsletterList | null>(null);
  const [subscribers, setSubscribers] = useState<NewsletterSubscriber[]>([]);
  const [campaigns, setCampaigns] = useState<NewsletterCampaign[]>([]);
  const [series, setSeries] = useState<NewsletterSeries[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState<string | null>(null);

  const [newName, setNewName] = useState("");
  const [newSlug, setNewSlug] = useState("");
  const [newDesc, setNewDesc] = useState("");
  const [campSubject, setCampSubject] = useState("");
  const [campBody, setCampBody] = useState("");
  const [seriesName, setSeriesName] = useState("");
  const [stepSubject, setStepSubject] = useState("");
  const [stepBody, setStepBody] = useState("");
  const [stepDelay, setStepDelay] = useState(1);

  const load = useCallback(async () => {
    try {
      const [st, ls, cp] = await Promise.all([
        api.getNewsletterStats(),
        api.listNewsletterLists(),
        api.listNewsletterCampaigns(),
      ]);
      setStats(st);
      setLists(ls.lists);
      setCampaigns(cp.campaigns);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load newsletter.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const selectList = useCallback(async (list: NewsletterList) => {
    setSelected(list);
    try {
      const [subs, sr] = await Promise.all([
        api.listNewsletterSubscribers(list.id),
        api.listNewsletterSeries(list.id),
      ]);
      setSubscribers(subs.subscribers);
      setSeries(sr.series);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load subscribers.");
    }
  }, []);

  const createList = async (): Promise<void> => {
    if (newName.trim() === "") return;
    setBusy("create-list");
    try {
      const list = await api.createNewsletterList({
        name: newName.trim(),
        slug: newSlug.trim() === "" ? undefined : newSlug.trim(),
        description: newDesc.trim(),
      });
      setNewName("");
      setNewSlug("");
      setNewDesc("");
      setNotice(`List “${list.name}” created.`);
      await load();
      await selectList(list);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create list.");
    } finally {
      setBusy(null);
    }
  };

  const sendCampaign = async (): Promise<void> => {
    if (!selected || campSubject.trim() === "" || campBody.trim() === "") return;
    setBusy("send-campaign");
    try {
      const campaign = await api.createNewsletterCampaign({
        listId: selected.id,
        subject: campSubject.trim(),
        bodyText: campBody.trim(),
      });
      const result = await api.sendNewsletterCampaign(campaign.id);
      setCampSubject("");
      setCampBody("");
      setNotice(
        `Campaign sent to ${result.recipients} confirmed subscriber${result.recipients === 1 ? "" : "s"} — ${result.delivered} delivered, ${result.queued} queued in Mail.`,
      );
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to send campaign.");
    } finally {
      setBusy(null);
    }
  };

  const createSeries = async (): Promise<void> => {
    if (!selected || seriesName.trim() === "") return;
    setBusy("create-series");
    try {
      const { id } = await api.createNewsletterSeries({ listId: selected.id, name: seriesName.trim() });
      if (stepSubject.trim() !== "" && stepBody.trim() !== "") {
        await api.addNewsletterSeriesStep(id, {
          delayDays: stepDelay,
          subject: stepSubject.trim(),
          bodyText: stepBody.trim(),
          position: 0,
        });
      }
      setSeriesName("");
      setStepSubject("");
      setStepBody("");
      setNotice("Welcome series created. The first step (delay 0) goes out with the welcome mail; later steps are sent by “Send due steps”.");
      await selectList(selected);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create series.");
    } finally {
      setBusy(null);
    }
  };

  const processDue = async (): Promise<void> => {
    setBusy("process-due");
    try {
      const r = await api.processDueNewsletterSeries();
      setNotice(`Welcome series: ${r.sent} step${r.sent === 1 ? "" : "s"} sent, ${r.skipped} skipped (unsubscribed or missing).`);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to process due steps.");
    } finally {
      setBusy(null);
    }
  };

  if (loading) return <Spinner />;
  const confirmed = subscribers.filter((s) => s.status === "confirmed").length;
  const pending = subscribers.filter((s) => s.status === "pending").length;

  return (
    <div>
      <h1>Newsletter</h1>
      <p>Lists, subscribers and campaigns. Mail goes through the kernel mail service — see Settings &gt; Mail for the provider, queue and log. Opens and clicks are counted in aggregate only: no per-person tracking, no cookies.</p>
      {error !== null && <ErrorBox message={error} onDismiss={() => setError(null)} />}
      {notice !== null && <p role="status">{notice}</p>}
      {stats !== null && (
        <div style={{ display: "flex", gap: 12, flexWrap: "wrap" }}>
          <StatCard label="Lists" value={String(stats.lists)} />
          <StatCard label="Subscribers" value={String(stats.subscribers)} />
          <StatCard label="Confirmed" value={String(stats.confirmed)} />
          <StatCard label="Campaigns sent" value={String(stats.sentCampaigns)} />
          <StatCard label="Opens (aggregate)" value={String(stats.opens)} />
          <StatCard label="Clicks (aggregate)" value={String(stats.clicks)} />
        </div>
      )}

      <Card title="Lists">
        {lists.length === 0 ? (
          <EmptyState>No lists yet — create your first list below.</EmptyState>
        ) : (
          <table>
            <thead>
              <tr><th>Name</th><th>Slug</th><th>Double opt-in</th><th></th></tr>
            </thead>
            <tbody>
              {lists.map((l) => (
                <tr key={l.id}>
                  <td>{l.name}</td>
                  <td>{l.slug}</td>
                  <td>{l.doubleOptIn ? "Yes" : "No"}</td>
                  <td><button type="button" onClick={() => void selectList(l)}>Open</button></td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <h3>New list</h3>
        <label>Name<input value={newName} onChange={(e) => setNewName(e.target.value)} maxLength={120} /></label>
        <label>Slug (optional)<input value={newSlug} onChange={(e) => setNewSlug(e.target.value)} maxLength={80} placeholder="weekly-letter" /></label>
        <label>Description<input value={newDesc} onChange={(e) => setNewDesc(e.target.value)} maxLength={400} /></label>
        <button type="button" className="btn-primary" disabled={busy === "create-list" || newName.trim() === ""} onClick={() => void createList()}>
          Create list
        </button>
      </Card>

      {selected !== null && (
        <Card title={`List: ${selected.name}`}>
          <p>
            {confirmed} confirmed · {pending} waiting to confirm ·{" "}
            <a href={`/newsletter/subscribe?list=${encodeURIComponent(selected.slug)}`} target="_blank" rel="noreferrer">
              Public subscribe page
            </a>
          </p>
          <h3>Subscribe block (Writer Studio)</h3>
          <p>Paste this into a post as an HTML block, or link to the subscribe page above.</p>
          <pre>{`<form action="/api/newsletter/subscribe" method="post">\n  <input type="email" name="email" placeholder="Your email" required>\n  <input type="hidden" name="listSlug" value="${selected.slug}">\n  <button type="submit">Subscribe</button>\n</form>`}</pre>
          <h3>Subscribers</h3>
          {subscribers.length === 0 ? (
            <EmptyState>No subscribers yet.</EmptyState>
          ) : (
            <table>
              <thead><tr><th>Email</th><th>Name</th><th>Status</th><th>Joined</th></tr></thead>
              <tbody>
                {subscribers.map((s) => (
                  <tr key={s.id}><td>{s.email}</td><td>{s.name}</td><td>{s.status}</td><td>{s.createdAt.slice(0, 10)}</td></tr>
                ))}
              </tbody>
            </table>
          )}
          <h3>New campaign</h3>
          <label>Subject<input value={campSubject} onChange={(e) => setCampSubject(e.target.value)} maxLength={200} /></label>
          <label>Letter (plain text)<textarea value={campBody} onChange={(e) => setCampBody(e.target.value)} rows={6} /></label>
          <p>Sent only to confirmed subscribers. Each letter carries its own unsubscribe link.</p>
          <button type="button" className="btn-primary" disabled={busy === "send-campaign" || campSubject.trim() === "" || campBody.trim() === ""} onClick={() => void sendCampaign()}>
            Send campaign now
          </button>
          <h3>Welcome series (autoresponder)</h3>
          {series.length === 0 ? (
            <EmptyState>No welcome series for this list yet.</EmptyState>
          ) : (
            series.map((s) => (
              <div key={s.id}>
                <strong>{s.name}</strong>
                <ul>
                  {s.steps.map((st) => (
                    <li key={st.id}>Day {st.delayDays}: {st.subject}</li>
                  ))}
                </ul>
              </div>
            ))
          )}
          <label>Series name<input value={seriesName} onChange={(e) => setSeriesName(e.target.value)} maxLength={120} placeholder="Welcome series" /></label>
          <label>First step subject<input value={stepSubject} onChange={(e) => setStepSubject(e.target.value)} maxLength={200} /></label>
          <label>First step body<textarea value={stepBody} onChange={(e) => setStepBody(e.target.value)} rows={4} /></label>
          <label>First step delay (days)<input value={stepDelay} onChange={(e) => setStepDelay(Number(e.target.value) || 0)} type="number" min={0} max={365} /></label>
          <button type="button" className="btn-primary" disabled={busy === "create-series" || seriesName.trim() === ""} onClick={() => void createSeries()}>
            Create series
          </button>{" "}
          <button type="button" disabled={busy === "process-due"} onClick={() => void processDue()}>
            Send due steps
          </button>
        </Card>
      )}

      <Card title="Campaigns">
        {campaigns.length === 0 ? (
          <EmptyState>No campaigns yet.</EmptyState>
        ) : (
          <table>
            <thead><tr><th>Subject</th><th>Status</th><th>Sent</th><th>Opens</th><th>Clicks</th><th>Sent at</th></tr></thead>
            <tbody>
              {campaigns.map((c) => (
                <tr key={c.id}>
                  <td>{c.subject}</td><td>{c.status}</td><td>{c.sentCount}</td>
                  <td>{c.openCount}</td><td>{c.clickCount}</td><td>{c.sentAt === "" ? "—" : c.sentAt.slice(0, 10)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>
    </div>
  );
}
