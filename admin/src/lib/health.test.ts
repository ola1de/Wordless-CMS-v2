import { describe, expect, it } from "vitest";
import { formatLastChecked, normalizeHealthCheck, normalizeSiteHealth, summarizeHealth } from "./health";

describe("normalizeHealthCheck", () => {
  it("maps the API pass/fail + detail shape to the admin shape", () => {
    expect(normalizeHealthCheck({ name: "database", status: "pass", detail: "D1 responded." })).toEqual({
      name: "database",
      status: "good",
      message: "D1 responded.",
    });
    expect(normalizeHealthCheck({ name: "tables", status: "fail", detail: "Missing tables: x." })).toEqual({
      name: "tables",
      status: "critical",
      message: "Missing tables: x.",
    });
  });

  it("passes an already-normalized check through unchanged", () => {
    expect(normalizeHealthCheck({ name: "a", status: "good", message: "ok" })).toEqual({
      name: "a",
      status: "good",
      message: "ok",
    });
    expect(normalizeHealthCheck({ name: "b", status: "recommended", message: "soon" })).toEqual({
      name: "b",
      status: "recommended",
      message: "soon",
    });
  });

  it("treats an unknown status as recommended, never blank", () => {
    const c = normalizeHealthCheck({ name: "x", status: "weird" });
    expect(c.status).toBe("recommended");
    expect(c.message).toBe("");
  });
});

describe("normalizeSiteHealth", () => {
  it("normalizes every check and stamps the fetch time", () => {
    const before = Date.now();
    const h = normalizeSiteHealth({
      checks: [
        { name: "database", status: "pass", detail: "ok" },
        { name: "tables", status: "fail", detail: "missing" },
      ],
    });
    expect(h).not.toBeNull();
    expect(h?.checks.map((c) => c.status)).toEqual(["good", "critical"]);
    expect(h?.fetchedAt).toBeGreaterThanOrEqual(before);
    expect(h?.fetchedAt).toBeLessThanOrEqual(Date.now());
  });

  it("returns null for a missing or malformed payload", () => {
    expect(normalizeSiteHealth(null)).toBeNull();
    expect(normalizeSiteHealth({})).toBeNull();
    expect(normalizeSiteHealth({ checks: "nope" as never })).toBeNull();
  });
});

describe("summarizeHealth", () => {
  it("counts passing and failing checks from normalized data", () => {
    const s = summarizeHealth([
      { name: "a", status: "good", message: "" },
      { name: "b", status: "good", message: "" },
      { name: "c", status: "critical", message: "Missing tables: x." },
      { name: "d", status: "recommended", message: "Soon." },
    ]);
    expect(s.total).toBe(4);
    expect(s.passing).toBe(2);
    expect(s.critical).toBe(1);
    expect(s.failing.map((c) => c.name)).toEqual(["c", "d"]);
  });
});

describe("formatLastChecked", () => {
  it("says when the report was fetched", () => {
    const out = formatLastChecked(new Date("2026-12-05T14:32:00").getTime());
    expect(out).toMatch(/^last checked /);
    expect(out).toContain(":32");
  });
});
