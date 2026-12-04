/**
 * Settings > Notifications (WORDLESS v3, Package B — new-plugins #2).
 *
 * The one in-dashboard inbox for everything: comments awaiting
 * moderation, new orders, new subscriptions, failed mail, and plugin
 * updates. The owner checks one screen instead of five. An email
 * digest of unread items goes out through the Mail kernel — the
 * button below queues one on demand; the same digest is sent
 * automatically (see docs/v3/NEWPLUGINS2-COMPLETION.md).
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type { KernelNotification } from "../lib/types";
import { EmptyState, ErrorBox, Spinner } from "../components/ui";

const KIND_LABEL: Record<string, string> = {
  comment_moderation: "Comment to moderate",
  new_order: "New order",
  new_subscription: "New member",
  failed_mail: "Mail failed",
  plugin_update: "Plugin update",
};

export function NotificationsPage(): React.ReactElement {
  const [items, setItems] = useState<KernelNotification[]>([]);
  const [unread, setUnread] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [sendingDigest, setSendingDigest] = useState(false);

  const load = useCallback(async () => {
    try {
      const r = await api.listNotifications();
      setItems(r.notifications);
      setUnread(r.unread);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load notifications.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function markRead(id: number): Promise<void> {
    try {
      await api.markNotificationRead(id);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to mark as read.");
    }
  }

  async function markAllRead(): Promise<void> {
    try {
      await api.markAllNotificationsRead();
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to mark all as read.");
    }
  }

  async function sendDigest(): Promise<void> {
    setSendingDigest(true);
    setError(null);
    try {
      const r = await api.sendNotificationDigest();
      setNotice(
        r.queued
          ? "Digest queued — it goes out through Mail to the site admin."
          : "Nothing unread, so no digest was sent.",
      );
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to send the digest.");
    } finally {
      setSendingDigest(false);
    }
  }

  async function sweepFailedMail(): Promise<void> {
    try {
      const r = await api.sweepFailedMail();
      setNotice(
        r.notified === 0
          ? "No failed mail waiting — nothing new in the inbox."
          : `${r.notified} failed mail${r.notified === 1 ? "" : "s"} added to the inbox.`,
      );
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to check for failed mail.");
    }
  }

  if (loading) return <Spinner />;

  return (
    <div>
      {error !== null && <ErrorBox message={error} onDismiss={() => setError(null)} />}
      {notice !== null && (
        <p className="notice" role="status">
          {notice} <button type="button" onClick={() => setNotice(null)}>Dismiss</button>
        </p>
      )}

      <p className="muted">
        {unread === 0
          ? "All caught up — nothing unread."
          : `${unread} unread notification${unread === 1 ? "" : "s"}.`}
      </p>
      <p>
        <button type="button" onClick={() => void markAllRead()} disabled={unread === 0}>
          Mark all as read
        </button>{" "}
        <button type="button" onClick={() => void sendDigest()} disabled={sendingDigest || unread === 0}>
          {sendingDigest ? "Sending…" : "Email me a digest"}
        </button>{" "}
        <button type="button" onClick={() => void sweepFailedMail()}>
          Check for failed mail now
        </button>
      </p>

      {items.length === 0 ? (
        <EmptyState>
          Nothing here yet. Comments awaiting moderation, new orders, new members, failed mail and plugin
          updates will all land in this one inbox.
        </EmptyState>
      ) : (
        <table>
          <thead>
            <tr>
              <th>What</th>
              <th>Details</th>
              <th>When</th>
              <th aria-label="Actions" />
            </tr>
          </thead>
          <tbody>
            {items.map((n) => (
              <tr key={n.id} style={n.readAt === "" ? { fontWeight: 600 } : undefined}>
                <td>{KIND_LABEL[n.kind] ?? n.kind}</td>
                <td>
                  {n.link !== "" ? (
                    <a href={n.link}>{n.title}</a>
                  ) : (
                    n.title
                  )}
                  {n.body !== "" && (
                    <>
                      <br />
                      <span className="muted">{n.body}</span>
                    </>
                  )}
                </td>
                <td>{new Date(n.createdAt).toLocaleString("en-NG", { day: "numeric", month: "short", year: "numeric", hour: "numeric", minute: "2-digit" })}</td>
                <td>
                  {n.readAt === "" && (
                    <button type="button" onClick={() => void markRead(n.id)}>
                      Mark read
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}
