/**
 * Site health — one place that translates the API's contract into the
 * admin's. The worker sends `status: "pass" | "fail"` and a `detail`
 * string (crates/wordless-worker/src/health.rs); the admin renders
 * `status: "good" | "recommended" | "critical"` and a `message`. Every
 * consumer (Health page, dashboard widget, attention list) goes
 * through `normalizeSiteHealth`, so a check can never again render as
 * blank with counts stuck at zero. Unknown shapes pass through
 * untouched rather than crashing the page.
 */
import type { HealthCheck } from "./types";

/** One check exactly as GET /api/site-health returns it. */
export interface RawHealthCheck {
  name: string;
  status: string;
  detail?: string;
  message?: string;
}

/** One check in the shape the admin renders. */
export type NormalizedHealth = HealthCheck;

export function normalizeHealthCheck(raw: RawHealthCheck): HealthCheck {
  let status: HealthCheck["status"];
  if (raw.status === "pass" || raw.status === "good") status = "good";
  else if (raw.status === "fail" || raw.status === "critical") status = "critical";
  else if (raw.status === "recommended") status = "recommended";
  else status = "recommended";
  const message = raw.detail ?? raw.message ?? "";
  return { name: raw.name, status, message };
}

export interface NormalizedSiteHealth {
  checks: HealthCheck[];
  /** When this admin fetched the report (client clock) — the API
   *  sends no timestamp, so "last checked" is the fetch time. */
  fetchedAt: number;
}

export function normalizeSiteHealth(raw: { checks?: RawHealthCheck[] } | null): NormalizedSiteHealth | null {
  if (raw === null || raw === undefined || !Array.isArray(raw.checks)) return null;
  return { checks: raw.checks.map(normalizeHealthCheck), fetchedAt: Date.now() };
}

export interface HealthSummary {
  total: number;
  passing: number;
  failing: HealthCheck[];
  critical: number;
}

export function summarizeHealth(checks: HealthCheck[]): HealthSummary {
  const failing = checks.filter((c) => c.status !== "good");
  return {
    total: checks.length,
    passing: checks.filter((c) => c.status === "good").length,
    failing,
    critical: failing.filter((c) => c.status === "critical").length,
  };
}

/** "last checked 14:32" — short, local time, no date clutter. */
export function formatLastChecked(fetchedAt: number): string {
  return `last checked ${new Date(fetchedAt).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`;
}
