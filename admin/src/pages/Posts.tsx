/**
 * Posts / Pages list (§6.3 — content lists).
 *
 * Shared-elements rebuild of the v1 list: status filter, search,
 * trash/restore, pagination. Rows are real API data only; the empty
 * state names the filter that produced it so an empty filtered list
 * is never mistaken for an empty site.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatDateTime } from "../lib/format";
import type { CalendarPost, PostList } from "../lib/types";
import { Alert, Badge, Button, Card, EmptyState, Input, Select, Skeleton, Table } from "../components/elements";

const STATUSES = ["publish", "draft", "trash"];

function monthStart(d: Date): Date {
  return new Date(d.getFullYear(), d.getMonth(), 1);
}

function addMonths(d: Date, n: number): Date {
  return new Date(d.getFullYear(), d.getMonth() + n, 1);
}

function isoDate(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function statusTone(status: string): "teal" | "amber" | "red" | "blue" | "grey" {
  if (status === "publish") return "teal";
  if (status === "draft") return "amber";
  if (status === "trash") return "red";
  if (status === "private") return "blue";
  return "grey";
}

export function PostsPage({ type, timezone }: { type: "post" | "page"; timezone: string }): React.ReactElement {
  const [list, setList] = useState<PostList | null>(null);
  const [page, setPage] = useState(1);
  const [status, setStatus] = useState("");
  const [search, setSearch] = useState("");
  const [query, setQuery] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [workingId, setWorkingId] = useState<number | null>(null);
  // Editorial calendar (new-plugins #2): month view of scheduled,
  // draft and published posts, from GET /api/posts/calendar.
  const [view, setView] = useState<"list" | "calendar">("list");
  const [calMonth, setCalMonth] = useState<Date>(() => monthStart(new Date()));
  const [calPosts, setCalPosts] = useState<CalendarPost[] | null>(null);
  const [calError, setCalError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const params = new URLSearchParams({ type, page: String(page), per_page: "20" });
      if (status) params.set("status", status);
      if (query) params.set("search", query);
      setList(await api.get<PostList>(`/api/posts?${params.toString()}`));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load content.");
    }
  }, [type, page, status, query]);

  useEffect(() => {
    void load();
  }, [load]);

  const loadCalendar = useCallback(async (month: Date) => {
    setCalError(null);
    try {
      const from = isoDate(monthStart(month));
      const to = isoDate(new Date(month.getFullYear(), month.getMonth() + 1, 0));
      const r = await api.getPostsCalendar(from, to);
      setCalPosts(r.posts);
    } catch (err) {
      setCalError(err instanceof Error ? err.message : "Failed to load the calendar.");
      setCalPosts([]);
    }
  }, []);

  useEffect(() => {
    if (view === "calendar") void loadCalendar(calMonth);
  }, [view, calMonth, loadCalendar]);

  const trash = async (id: number): Promise<void> => {
    setError(null);
    setWorkingId(id);
    try {
      await api.post(`/api/posts/${id}/trash`);
      setNotice("Moved to trash.");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to trash.");
    } finally {
      setWorkingId(null);
    }
  };

  const restore = async (id: number): Promise<void> => {
    setError(null);
    setWorkingId(id);
    try {
      await api.post(`/api/posts/${id}/restore`);
      setNotice("Restored as draft.");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to restore.");
    } finally {
      setWorkingId(null);
    }
  };

  const label = type === "page" ? "Pages" : "Posts";
  const editBase = type === "page" ? "#/pages" : "#/posts";

  // Calendar grid (Monday-first): leading blanks, then each day of
  // the month with the posts dated on it.
  const calByDay = new Map<string, CalendarPost[]>();
  for (const p of calPosts ?? []) {
    const arr = calByDay.get(p.date) ?? [];
    arr.push(p);
    calByDay.set(p.date, arr);
  }
  const calDaysInMonth = new Date(calMonth.getFullYear(), calMonth.getMonth() + 1, 0).getDate();
  const calLeadBlanks = (monthStart(calMonth).getDay() + 6) % 7;
  const calCells: Array<{ day: number | null; posts: CalendarPost[] }> = [];
  for (let i = 0; i < calLeadBlanks; i += 1) calCells.push({ day: null, posts: [] });
  for (let d = 1; d <= calDaysInMonth; d += 1) {
    const key = isoDate(new Date(calMonth.getFullYear(), calMonth.getMonth(), d));
    calCells.push({ day: d, posts: calByDay.get(key) ?? [] });
  }

  return (
    <div>
      {error !== null ? <Alert tone="err" title="Could not load content" onDismiss={() => setError(null)}>{error}</Alert> : null}
      {notice !== null ? <Alert tone="ok" onDismiss={() => setNotice(null)}>{notice}</Alert> : null}

      <div className="toolbar">
        <Select label="Status filter" value={status} onChange={(e) => { setStatus(e.target.value); setPage(1); }} aria-label="Filter by status">
          <option value="">All statuses</option>
          {STATUSES.map((s) => (
            <option key={s} value={s}>{s}</option>
          ))}
        </Select>
        <Input
          label="Search"
          type="search"
          placeholder={`Search ${label.toLowerCase()}…`}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              setQuery(search.trim());
              setPage(1);
            }
          }}
        />
        <Button icon="search" onClick={() => { setQuery(search.trim()); setPage(1); }}>Search</Button>
        <span className="spacer" />
        <Button variant={view === "list" ? "primary" : "secondary"} onClick={() => setView("list")}>List</Button>
        <Button variant={view === "calendar" ? "primary" : "secondary"} onClick={() => setView("calendar")}>Calendar</Button>
        <Button variant="primary" icon="plus" onClick={() => { window.location.hash = `${editBase}/new`; }}>
          Add new {type === "page" ? "page" : "post"}
        </Button>
      </div>

      {view === "calendar" ? (
        <Card
          title={`Editorial calendar — ${calMonth.toLocaleDateString("en-NG", { month: "long", year: "numeric" })}`}
          sub="Scheduled, draft and published posts, by day. A scheduled post publishes automatically at its time."
        >
          {calError !== null ? <Alert tone="err" title="Could not load the calendar" onDismiss={() => setCalError(null)}>{calError}</Alert> : null}
          <div style={{ display: "flex", gap: 8, marginBottom: 12 }}>
            <Button size="small" onClick={() => setCalMonth(addMonths(calMonth, -1))}>Previous month</Button>
            <Button size="small" onClick={() => setCalMonth(monthStart(new Date()))}>This month</Button>
            <Button size="small" onClick={() => setCalMonth(addMonths(calMonth, 1))}>Next month</Button>
          </div>
          {calPosts === null ? (
            <Skeleton height={180} label="Loading calendar" />
          ) : (
            <div style={{ display: "grid", gridTemplateColumns: "repeat(7, 1fr)", gap: 4 }}>
              {["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map((d) => (
                <div key={d} style={{ fontWeight: 600, fontSize: 12, padding: "4px 6px" }}>{d}</div>
              ))}
              {calCells.map((cell, i) => (
                <div
                  key={i}
                  style={{
                    minHeight: 72,
                    border: "1px solid var(--border, #e5e7eb)",
                    borderRadius: 6,
                    padding: "4px 6px",
                    background: cell.day === new Date().getDate() && calMonth.getMonth() === new Date().getMonth() && calMonth.getFullYear() === new Date().getFullYear() ? "var(--surface-2, #f8fafc)" : undefined,
                  }}
                >
                  {cell.day !== null && (
                    <>
                      <div style={{ fontWeight: 600, fontSize: 12 }}>{cell.day}</div>
                      {cell.posts.map((p) => (
                        <div key={p.id} style={{ fontSize: 12, marginTop: 4 }}>
                          <a href={`${editBase}/${p.id}/edit`}>{p.title || "(untitled)"}</a>{" "}
                          <Badge tone={statusTone(p.status)}>{p.status === "scheduled" ? `scheduled ${p.publishAt !== "" ? new Date(p.publishAt).toLocaleTimeString("en-NG", { hour: "numeric", minute: "2-digit" }) : ""}` : p.status}</Badge>
                          {p.membershipGate !== "" && <span className="muted"> · members</span>}
                        </div>
                      ))}
                    </>
                  )}
                </div>
              ))}
            </div>
          )}
        </Card>
      ) : (
      <Card title={label} sub={list !== null ? `${list.total} total` : undefined}>
        {list === null ? (
          <Skeleton height={180} label={`Loading ${label.toLowerCase()}`} />
        ) : list.posts.length === 0 ? (
          <EmptyState
            icon="posts"
            title={status === "" && query === "" ? `No ${label.toLowerCase()} yet` : `No ${label.toLowerCase()} match`}
            description={status === "" && query === "" ? `Create the first ${type} to get started.` : "Try a different status or search term."}
            action={status === "" && query === "" ? <Button variant="primary" icon="plus" onClick={() => { window.location.hash = `${editBase}/new`; }}>Create the first one</Button> : <Button onClick={() => { setStatus(""); setQuery(""); setSearch(""); setPage(1); }}>Clear filters</Button>}
          />
        ) : (
          <>
            <Table
              caption={`${label} list`}
              columns={[
                { key: "title", label: "Title" },
                { key: "status", label: "Status" },
                { key: "modified", label: "Modified" },
                { key: "actions", label: "Actions" },
              ]}
              rows={list.posts.map((post) => ({
                title: (
                  <span>
                    <a href={`${editBase}/${post.id}/edit`} className="row-title">{post.title || "(untitled)"}</a>
                    <span className="row-sub">/{post.slug}</span>
                  </span>
                ),
                status: <Badge tone={statusTone(post.status)}>{post.status}</Badge>,
                modified: formatDateTime(post.modified, timezone),
                actions:
                  post.status === "trash" ? (
                    <Button size="small" disabled={workingId === post.id} onClick={() => void restore(post.id)}>Restore</Button>
                  ) : (
                    <Button size="small" variant="danger" disabled={workingId === post.id} onClick={() => void trash(post.id)}>Trash</Button>
                  ),
              }))}
            />
            <div className="pagination">
              <Button size="small" icon="chevronLeft" disabled={list.page <= 1} onClick={() => setPage(list.page - 1)}>Previous</Button>
              <span>Page {list.page} of {Math.max(list.totalPages, 1)} ({list.total} total)</span>
              <Button size="small" icon="chevronRight" disabled={list.page >= list.totalPages} onClick={() => setPage(list.page + 1)}>Next</Button>
            </div>
          </>
        )}
      </Card>
      )}
    </div>
  );
}
