/**
 * Dashboard widgets — presentational cards for the registry in
 * lib/dashboard.ts (docs/v3/08-dashboard-contract.md).
 *
 * Rule, enforced by construction: every widget renders only what its
 * props carry. A count of zero renders the real empty state with a
 * next action (contract §4.1); a `null` prop means the source failed
 * to load, and the Dashboard page hides the widget instead of
 * rendering this component at all. Nothing here invents a number.
 */
import type { ReactNode } from "react";
import { formatDateTime } from "../lib/format";
import { formatLastChecked, summarizeHealth } from "../lib/health";
import type { AttentionItem, QuickAction } from "../lib/dashboard";
import type {
  ActivityItem,
  AnalyticsStatus,
  CommunityDashboardStats,
  HealthCheck,
  Order,
  Post,
  SchoolCourse,
  SchoolDashboardStats,
  WpComment,
} from "../lib/types";
import { Button, Card, EmptyState, StatCard } from "./elements";
import { Icon } from "./icons";

function go(hash: string): void {
  window.location.hash = hash;
}

/** Naira, contract §7 of 01-design-tokens.md: ₦, thousands
 *  separators, no decimals for whole-naira amounts. Amounts are
 *  stored as integer kobo. */
export function formatNaira(minor: number): string {
  const naira = Math.trunc(minor / 100);
  const kobo = Math.abs(minor % 100);
  const whole = `₦${naira.toLocaleString("en-NG")}`;
  return kobo === 0 ? whole : `${whole}.${String(kobo).padStart(2, "0")}`;
}

function WidgetCard({
  title,
  sub,
  controls,
  children,
}: {
  title: string;
  sub: string;
  controls?: ReactNode;
  children: ReactNode;
}): React.ReactElement {
  return (
    <Card title={title} sub={sub} actions={controls}>
      {children}
    </Card>
  );
}

/* ------------------------------------------------------------------ */
/* What needs attention (contract §5)                                  */
/* ------------------------------------------------------------------ */

export function NextActionsWidget({
  items,
  controls,
}: {
  items: AttentionItem[];
  controls?: ReactNode;
}): React.ReactElement {
  return (
    <WidgetCard
      title="What needs attention"
      sub="The most urgent real queues on this site, most urgent first."
      controls={controls}
    >
      {items.length === 0 ? (
        <EmptyState
          icon="checkCircle"
          title="Nothing needs you right now"
          description="No drafts waiting, no comments to moderate, no AI approvals pending, no critical health issues, no failed mail."
          action={<Button variant="primary" icon="plus" onClick={() => go("#/posts/new")}>Write a new post</Button>}
        />
      ) : (
        <ul className="action-list">
          {items.map((a) => (
            <li key={a.id} className="action-row">
              <span className={`action-icon tone-${a.severity === "critical" ? "danger" : a.severity === "warn" ? "warn" : "blue"}`} aria-hidden="true">
                <Icon name={a.icon} size={18} />
              </span>
              <span className="action-body">
                <strong>{a.label}</strong>
                <span className="muted">{a.detail}</span>
              </span>
              <Button variant="secondary" size="small" icon="arrowRight" onClick={() => go(a.href)}>
                Open
              </Button>
            </li>
          ))}
        </ul>
      )}
    </WidgetCard>
  );
}

/* ------------------------------------------------------------------ */
/* Content queue                                                       */
/* ------------------------------------------------------------------ */

export function ContentQueueWidget({
  drafts,
  draftTotal,
  timezone,
  controls,
}: {
  drafts: Post[];
  draftTotal: number;
  timezone: string;
  controls?: ReactNode;
}): React.ReactElement {
  return (
    <WidgetCard title="Content queue" sub={`${draftTotal} draft${draftTotal === 1 ? "" : "s"} waiting to be finished.`} controls={controls}>
      {draftTotal === 0 ? (
        <EmptyState
          icon="posts"
          title="No drafts yet"
          description="Write your first post to get the site started."
          action={<Button variant="primary" icon="plus" onClick={() => go("#/posts/new")}>Write a post</Button>}
        />
      ) : (
        <ul className="row-list">
          {drafts.slice(0, 5).map((post) => (
            <li key={post.id}>
              <a href={`#/posts/${post.id}/edit`}>{post.title || "(untitled)"}</a>
              <span className="muted">Draft · {formatDateTime(post.modified, timezone)}</span>
            </li>
          ))}
        </ul>
      )}
      {draftTotal > 0 ? (
        <div className="actions" style={{ marginTop: 12 }}>
          <Button variant="secondary" size="small" onClick={() => go("#/posts")}>All posts</Button>
        </div>
      ) : null}
    </WidgetCard>
  );
}

/* ------------------------------------------------------------------ */
/* Orders (Market)                                                     */
/* ------------------------------------------------------------------ */

export function OrdersWidget({
  orders,
  orderTotal,
  pendingTotal,
  controls,
}: {
  orders: Order[];
  orderTotal: number;
  pendingTotal: number;
  controls?: ReactNode;
}): React.ReactElement {
  return (
    <WidgetCard title="Orders" sub={`${pendingTotal} pending of ${orderTotal} total orders.`} controls={controls}>
      {orderTotal === 0 ? (
        <EmptyState
          icon="commerce"
          title="No orders yet"
          description="Orders will appear here when customers buy."
          action={<Button variant="primary" icon="plus" onClick={() => go("#/commerce")}>Add a product</Button>}
        />
      ) : (
        <ul className="row-list">
          {orders.slice(0, 5).map((order) => (
            <li key={order.id}>
              <a href="#/commerce">
                {order.id} · {order.customerName || "Customer"}
              </a>
              <span className="muted">
                {order.status} · {formatNaira(order.totalMinor)}
              </span>
            </li>
          ))}
        </ul>
      )}
      {orderTotal > 0 ? (
        <div className="actions" style={{ marginTop: 12 }}>
          <Button variant="secondary" size="small" onClick={() => go("#/commerce")}>All orders</Button>
        </div>
      ) : null}
    </WidgetCard>
  );
}

/* ------------------------------------------------------------------ */
/* Enrolments & exams (Edu)                                            */
/* ------------------------------------------------------------------ */

export function EnrolmentsWidget({
  courses,
  enrolmentTotal,
  gradingQueue,
  schoolStats,
  controls,
}: {
  courses: SchoolCourse[];
  enrolmentTotal: number;
  gradingQueue: number;
  /** P3: real numbers from GET /api/school/dashboard — students,
   *  pending applications, unpaid fees, pending payments. Null
   *  when the source failed; the widget then shows only the
   *  course/grading numbers it already has. */
  schoolStats: SchoolDashboardStats | null;
  controls?: ReactNode;
}): React.ReactElement {
  return (
    <WidgetCard
      title="Enrolments & exams"
      sub={`${enrolmentTotal} enrolment${enrolmentTotal === 1 ? "" : "s"} across ${courses.length} course${courses.length === 1 ? "" : "s"}.`}
      controls={controls}
    >
      {courses.length === 0 ? (
        <EmptyState
          icon="book"
          title="No courses yet"
          description="Create a course and enrolments will appear here."
          action={<Button variant="primary" icon="plus" onClick={() => go("#/school")}>Open School</Button>}
        />
      ) : (
        <>
          <div className="grid" style={{ marginBottom: 12 }}>
            <StatCard label="Enrolments" value={String(enrolmentTotal)} icon="users" />
            <StatCard
              label="Answers awaiting grading"
              value={String(gradingQueue)}
              icon="clipboardCheck"
              tone={gradingQueue > 0 ? "warn" : undefined}
            />
            {schoolStats !== null ? (
              <>
                <StatCard label="Students" value={String(schoolStats.students)} icon="users" />
                <StatCard
                  label="Applications pending"
                  value={String(schoolStats.pendingApplications)}
                  icon="mail"
                  tone={schoolStats.pendingApplications > 0 ? "warn" : undefined}
                />
                <StatCard
                  label="Fees outstanding"
                  value={formatNaira(schoolStats.outstandingFeesKobo)}
                  icon="banknote"
                  tone={schoolStats.outstandingFeesKobo > 0 ? "warn" : undefined}
                />
                <StatCard
                  label="Payments pending verification"
                  value={String(schoolStats.pendingPayments)}
                  icon="clock"
                  tone={schoolStats.pendingPayments > 0 ? "warn" : undefined}
                />
              </>
            ) : null}
          </div>
          <ul className="row-list">
            {courses.slice(0, 5).map((course) => (
              <li key={course.id}>
                <a href="#/school">{course.title}</a>
                <span className="muted">
                  {course.enrolmentCount} enrolled · {course.lessonCount} lessons
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
      {courses.length > 0 ? (
        <div className="actions" style={{ marginTop: 12 }}>
          <Button variant="secondary" size="small" onClick={() => go("#/school")}>Open School</Button>
        </div>
      ) : null}
    </WidgetCard>
  );
}

/* ------------------------------------------------------------------ */
/* Community (Socio)                                                   */
/* ------------------------------------------------------------------ */

export function CommunityWidget({
  stats,
  controls,
}: {
  /** P4: real numbers from GET /api/social/dashboard. Null when the
   *  source failed; the Dashboard page hides the widget then. */
  stats: CommunityDashboardStats;
  controls?: ReactNode;
}): React.ReactElement {
  return (
    <WidgetCard
      title="Community"
      sub={`${stats.members} member${stats.members === 1 ? "" : "s"} · ${stats.posts} visible post${stats.posts === 1 ? "" : "s"} · ${stats.groups} group${stats.groups === 1 ? "" : "s"}.`}
      controls={controls}
    >
      {stats.members === 0 ? (
        <EmptyState
          icon="users"
          title="No members yet"
          description="Members appear here once they complete a profile. Hidden posts never count."
          action={<Button variant="primary" icon="plus" onClick={() => go("#/social")}>Open Community</Button>}
        />
      ) : (
        <>
          <div className="grid" style={{ marginBottom: 12 }}>
            <StatCard label="Members" value={String(stats.members)} icon="users" />
            <StatCard label="Visible posts" value={String(stats.posts)} icon="activity" />
            <StatCard label="Groups" value={String(stats.groups)} icon="users" />
            <StatCard label="Direct messages" value={String(stats.messages)} icon="mail" />
          </div>
          <div className="actions">
            <Button variant="secondary" size="small" onClick={() => go("#/social")}>Open Community</Button>
          </div>
        </>
      )}
    </WidgetCard>
  );
}

/* ------------------------------------------------------------------ */
/* Comments awaiting moderation                                        */
/* ------------------------------------------------------------------ */

export function CommentsWidget({
  comments,
  total,
  timezone,
  controls,
}: {
  comments: WpComment[];
  total: number;
  timezone: string;
  controls?: ReactNode;
}): React.ReactElement {
  return (
    <WidgetCard title="Comments awaiting moderation" sub={`${total} comment${total === 1 ? "" : "s"} waiting for a decision.`} controls={controls}>
      {total === 0 ? (
        <EmptyState
          icon="comments"
          title="No comments waiting"
          description="New comments will wait here for moderation."
        />
      ) : (
        <ul className="row-list">
          {comments.slice(0, 5).map((c) => (
            <li key={c.id}>
              <span>
                {c.author} on post #{c.postId}
              </span>
              <span className="muted">{c.content.slice(0, 90)}{c.content.length > 90 ? "…" : ""} · {formatDateTime(c.date, timezone)}</span>
            </li>
          ))}
        </ul>
      )}
      {total > 0 ? (
        <div className="actions" style={{ marginTop: 12 }}>
          <Button variant="secondary" size="small" onClick={() => go("#/comments")}>Moderate comments</Button>
        </div>
      ) : null}
    </WidgetCard>
  );
}

/* ------------------------------------------------------------------ */
/* Mail queue (conditional — only renders above zero)                   */
/* ------------------------------------------------------------------ */

export function MailFailuresWidget({
  queued,
  failed,
  controls,
}: {
  queued: number;
  failed: number;
  controls?: ReactNode;
}): React.ReactElement {
  return (
    <WidgetCard title="Mail queue" sub={`${queued} waiting to retry, ${failed} failed.`} controls={controls}>
      {queued + failed === 0 ? (
        <EmptyState icon="mail" title="No mail waiting to retry" description="Mail that fails is queued here with its exact reason." />
      ) : (
        <>
          <div className="grid" style={{ marginBottom: 12 }}>
            <StatCard label="Waiting to retry" value={String(queued)} icon="mail" tone={queued > 0 ? "warn" : undefined} />
            <StatCard label="Failed" value={String(failed)} icon="alert" tone={failed > 0 ? "danger" : undefined} />
          </div>
          <div className="actions">
            <Button variant="secondary" size="small" onClick={() => go("#/mail")}>Open Mail queue</Button>
          </div>
        </>
      )}
    </WidgetCard>
  );
}

/* ------------------------------------------------------------------ */
/* Site health                                                         */
/* ------------------------------------------------------------------ */

export function SiteHealthWidget({
  health,
  fetchedAt,
  controls,
}: {
  health: HealthCheck[];
  /** When the report was fetched — shown so "all clear" is a real
   *  reading, not a permanent default. */
  fetchedAt?: number | null;
  controls?: ReactNode;
}): React.ReactElement {
  const summary = summarizeHealth(health);
  const { critical, failing } = summary;
  const recommended = health.filter((c) => c.status === "recommended").length;
  const checkedLine = fetchedAt !== null && fetchedAt !== undefined ? formatLastChecked(fetchedAt) : null;
  return (
    <WidgetCard
      title="Site health"
      sub={
        critical > 0
          ? `${critical} critical, ${recommended} recommended.`
          : recommended > 0
            ? `${recommended} recommended fix${recommended === 1 ? "" : "es"} outstanding.`
            : checkedLine !== null
              ? `${summary.passing} of ${summary.total} checks passed · ${checkedLine}.`
              : `${summary.passing} of ${summary.total} checks passed.`
      }
      controls={controls}
    >
      {failing.length === 0 ? (
        <EmptyState
          icon="checkCircle"
          title={`${summary.passing} of ${summary.total} checks passed`}
          description={
            checkedLine !== null
              ? `Nothing needs attention right now — ${checkedLine}.`
              : "No critical or recommended health issues on this site."
          }
        />
      ) : (
        <ul className="row-list">
          {failing.slice(0, 5).map((c) => (
            <li key={c.name}>
              <span>
                {c.status === "critical" ? "Critical: " : "Recommended: "}
                {c.name}
              </span>
              <span className="muted">{c.message}</span>
            </li>
          ))}
        </ul>
      )}
      <div className="actions" style={{ marginTop: 12 }}>
        <Button variant="secondary" size="small" onClick={() => go("#/health")}>Full health report</Button>
      </div>
    </WidgetCard>
  );
}

/* ------------------------------------------------------------------ */
/* Analytics (configuration state only — no invented traffic)          */
/* ------------------------------------------------------------------ */

export function AnalyticsWidget({
  analytics,
  controls,
}: {
  analytics: AnalyticsStatus;
  controls?: ReactNode;
}): React.ReactElement {
  return (
    <WidgetCard
      title="Analytics"
      sub={analytics.configured ? `Connected via ${analytics.provider}.` : "Not connected for this site."}
      controls={controls}
    >
      {analytics.configured ? (
        <p>
          Analytics is connected{analytics.measurementId !== "" ? ` (${analytics.measurementId})` : ""}. Visitor
          numbers are not shown here — Wordless does not collect traffic figures, so this dashboard never invents
          them.
        </p>
      ) : (
        <EmptyState
          icon="chart"
          title="Analytics is not connected"
          description="Connect Google Analytics in Integrations to see it here."
          action={<Button variant="primary" icon="plus" onClick={() => go("#/integrations")}>Open Integrations</Button>}
        />
      )}
    </WidgetCard>
  );
}

/* ------------------------------------------------------------------ */
/* Quick actions                                                       */
/* ------------------------------------------------------------------ */

export function QuickActionsWidget({
  actions,
  controls,
}: {
  actions: QuickAction[];
  controls?: ReactNode;
}): React.ReactElement {
  return (
    <WidgetCard title="Quick actions" sub="The next thing you probably want to do." controls={controls}>
      <div className="actions">
        {actions.map((a) =>
          a.external === true ? (
            <Button key={a.id} variant="secondary" icon={a.icon} onClick={() => window.open(a.href, "_blank", "noreferrer")}>
              {a.label}
            </Button>
          ) : (
            <Button key={a.id} variant={a.id === "write" ? "primary" : "secondary"} icon={a.icon} onClick={() => go(a.href)}>
              {a.label}
            </Button>
          ),
        )}
      </div>
    </WidgetCard>
  );
}

/* ------------------------------------------------------------------ */
/* Recent posts / recent activity                                      */
/* ------------------------------------------------------------------ */

export function RecentPostsWidget({
  posts,
  timezone,
  controls,
}: {
  posts: Post[];
  timezone: string;
  controls?: ReactNode;
}): React.ReactElement {
  return (
    <WidgetCard title="Recent posts" sub="Latest content, newest first." controls={controls}>
      {posts.length === 0 ? (
        <EmptyState
          icon="posts"
          title="No posts yet"
          description="Write your first post to get the site started."
          action={<Button variant="primary" icon="plus" onClick={() => go("#/posts/new")}>Write a post</Button>}
        />
      ) : (
        <ul className="row-list">
          {posts.slice(0, 5).map((post) => (
            <li key={post.id}>
              <a href={`#/posts/${post.id}/edit`}>{post.title || "(untitled)"}</a>
              <span className="muted">{post.status} · {formatDateTime(post.modified, timezone)}</span>
            </li>
          ))}
        </ul>
      )}
      <div className="actions" style={{ marginTop: 12 }}>
        <Button variant="ghost" size="small" onClick={() => go("#/posts")}>All posts</Button>
      </div>
    </WidgetCard>
  );
}

export function RecentActivityWidget({
  activity,
  timezone,
  controls,
}: {
  activity: ActivityItem[];
  timezone: string;
  controls?: ReactNode;
}): React.ReactElement {
  return (
    <WidgetCard title="Recent activity" sub="What changed on the site." controls={controls}>
      {activity.length === 0 ? (
        <EmptyState icon="activity" title="No activity recorded yet" description="Changes to posts, settings and orders will appear here." />
      ) : (
        <ul className="row-list">
          {activity.slice(0, 8).map((item) => (
            <li key={item.id}>
              <span>
                {item.action}
                {item.objectType !== null ? ` (${item.objectType}${item.objectId !== null ? ` #${item.objectId}` : ""})` : ""}
              </span>
              <span className="muted">{formatDateTime(item.createdAt, timezone)}</span>
            </li>
          ))}
        </ul>
      )}
      <div className="actions" style={{ marginTop: 12 }}>
        <Button variant="ghost" size="small" onClick={() => go("#/activity")}>Full log</Button>
      </div>
    </WidgetCard>
  );
}
