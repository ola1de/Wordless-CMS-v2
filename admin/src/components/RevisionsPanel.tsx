import { useCallback, useEffect, useState } from "react";
import { api, ApiError } from "../lib/api";
import { t } from "../lib/strings";
import type { EntityRevision } from "../lib/types";

interface RevisionsPanelProps {
  /** "product" or "course" — the single revision history for every
   *  entity kind (Kernel 3). Posts keep the Writer Studio version
   *  history instead. */
  kind: "product" | "course";
  entityId: number;
  /** Called after a successful restore so the parent reloads. */
  onRestored?: () => void;
}

/**
 * One revision history for products and courses: who changed what
 * and when, with one-click restore. Restore snapshots the current
 * version first server-side, so a restore is itself undoable.
 */
export default function RevisionsPanel({ kind, entityId, onRestored }: RevisionsPanelProps) {
  const [revisions, setRevisions] = useState<EntityRevision[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [restoringId, setRestoringId] = useState<number | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const rows =
        kind === "course"
          ? await api.listCourseRevisions(entityId)
          : await api.listEntityRevisions(kind, entityId);
      setRevisions(rows);
    } catch (e) {
      setError(e instanceof ApiError ? e.message : t("revisions.loadFailed"));
    } finally {
      setLoading(false);
    }
  }, [kind, entityId]);

  useEffect(() => {
    void load();
  }, [load]);

  async function restore(rev: EntityRevision) {
    if (!window.confirm(t("revisions.confirmRestore"))) return;
    setRestoringId(rev.id);
    setNotice(null);
    try {
      if (kind === "course") {
        await api.restoreCourseRevision(entityId, rev.id);
      } else {
        await api.restoreEntityRevision(rev.id);
      }
      setNotice(t("revisions.restored"));
      await load();
      onRestored?.();
    } catch (e) {
      setError(e instanceof ApiError ? e.message : t("revisions.restoreFailed"));
    } finally {
      setRestoringId(null);
    }
  }

  if (loading) return <p>{t("revisions.title")}…</p>;

  return (
    <section aria-label={t("revisions.title")}>
      <h3>{t("revisions.title")}</h3>
      {error && <p role="alert">{error}</p>}
      {notice && <p role="status">{notice}</p>}
      {revisions.length === 0 ? (
        <p>{t("revisions.empty")}</p>
      ) : (
        <ul>
          {revisions.map((rev) => (
            <li key={rev.id}>
              <strong>{rev.label}</strong> —{" "}
              <time dateTime={rev.createdAt}>
                {new Date(rev.createdAt).toLocaleString()}
              </time>{" "}
              · {rev.authorId ? `User ${rev.authorId}` : t("revisions.unknownAuthor")}{" "}
              <button
                type="button"
                onClick={() => void restore(rev)}
                disabled={restoringId !== null}
              >
                {restoringId === rev.id ? t("revisions.restoring") : t("revisions.restore")}
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
