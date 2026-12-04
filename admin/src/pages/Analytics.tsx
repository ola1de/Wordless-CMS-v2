/**
 * Plugins > Analytics (WORDLESS v3, Package B — new-plugins #2).
 *
 * Privacy-first analytics: page views, referrers, top pages, posts
 * and products. No cookies, no third-party script, no IP or
 * user-agent is stored — the worker records a view when it renders
 * a public page, per site. The public site makes no external
 * request for analytics.
 *
 * Honest count note, shown on the page itself: a page served from
 * the 60 s public cache is not counted, so these are rendered
 * pages, not cache hits.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type { AnalyticsSummary } from "../lib/types";
import { EmptyState, ErrorBox, Spinner } from "../components/ui";

export function AnalyticsPage(): React.ReactElement {
  const [summary, setSummary] = useState<AnalyticsSummary | null>(null);
  const [days, setDays] = useState(30);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  const load = useCallback(async (d: number) => {
    setLoading(true);
    try {
      setSummary(await api.getAnalyticsSummary(d));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load analytics.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load(days);
  }, [days, load]);

  if (loading && summary === null) return <Spinner />;

  const maxDay = summary === null ? 0 : Math.max(1, ...summary.daily.map((s) => s.views));

  return (
    <div>
      {error !== null && <ErrorBox message={error} onDismiss={() => setError(null)} />}
      <p className="muted">
        Privacy-first: no cookies, no third-party script, no IP address stored. Counts are rendered pages —
        a page served from the 60-second public cache is not counted.
      </p>

      <label>
        Period
        <select value={days} onChange={(e) => setDays(Number(e.target.value))}>
          <option value={7}>Last 7 days</option>
          <option value={30}>Last 30 days</option>
          <option value={90}>Last 90 days</option>
        </select>
      </label>

      {summary === null ? (
        <EmptyState>No analytics yet.</EmptyState>
      ) : (
        <>
          <section>
            <h2>Overview</h2>
            <p>
              <strong>{summary.totalViews.toLocaleString("en-NG")}</strong> views in the last{" "}
              {summary.days} days · <strong>{summary.viewsToday.toLocaleString("en-NG")}</strong> today
            </p>
            <table>
              <thead>
                <tr>
                  <th>Day</th>
                  <th>Views</th>
                  <th aria-label="Bar" />
                </tr>
              </thead>
              <tbody>
                {summary.daily.map((s) => (
                  <tr key={s.day}>
                    <td>{new Date(`${s.day}T00:00:00`).toLocaleDateString("en-NG", { day: "numeric", month: "short" })}</td>
                    <td>{s.views.toLocaleString("en-NG")}</td>
                    <td>
                      <span
                        aria-hidden="true"
                        style={{
                          display: "inline-block",
                          height: "10px",
                          width: `${Math.max(2, Math.round((s.views / maxDay) * 120))}px`,
                          background: "#1d4ed8",
                        }}
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>

          <section>
            <h2>Top pages</h2>
            {summary.topPaths.length === 0 ? (
              <EmptyState>No page views recorded yet.</EmptyState>
            ) : (
              <table>
                <thead>
                  <tr>
                    <th>Page</th>
                    <th>Views</th>
                  </tr>
                </thead>
                <tbody>
                  {summary.topPaths.map((p) => (
                    <tr key={p.path}>
                      <td>
                        {p.title}
                        <br />
                        <span className="muted">{p.path}</span>
                      </td>
                      <td>{p.views.toLocaleString("en-NG")}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>

          <section>
            <h2>Top posts</h2>
            {summary.topPosts.length === 0 ? (
              <EmptyState>No post views recorded yet.</EmptyState>
            ) : (
              <table>
                <thead>
                  <tr>
                    <th>Post</th>
                    <th>Views</th>
                  </tr>
                </thead>
                <tbody>
                  {summary.topPosts.map((p) => (
                    <tr key={p.postId}>
                      <td>{p.title}</td>
                      <td>{p.views.toLocaleString("en-NG")}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>

          {summary.topProducts.length > 0 && (
            <section>
              <h2>Top products</h2>
              <table>
                <thead>
                  <tr>
                    <th>Product</th>
                    <th>Views</th>
                  </tr>
                </thead>
                <tbody>
                  {summary.topProducts.map((p) => (
                    <tr key={p.productId}>
                      <td>{p.name}</td>
                      <td>{p.views.toLocaleString("en-NG")}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </section>
          )}

          <section>
            <h2>Top referrers</h2>
            {summary.topReferrers.length === 0 ? (
              <EmptyState>No external referrers recorded yet — most readers arrive directly or from a search.</EmptyState>
            ) : (
              <table>
                <thead>
                  <tr>
                    <th>Site</th>
                    <th>Views</th>
                  </tr>
                </thead>
                <tbody>
                  {summary.topReferrers.map((r) => (
                    <tr key={r.host}>
                      <td>{r.host}</td>
                      <td>{r.views.toLocaleString("en-NG")}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>
        </>
      )}
    </div>
  );
}
