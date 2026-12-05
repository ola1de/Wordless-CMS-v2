import { describe, expect, it, vi } from "vitest";
import { api } from "./api";
import type { MembershipPlan } from "./types";

const plan = (overrides: Partial<MembershipPlan> = {}): MembershipPlan => ({
  id: 1,
  name: "Premium",
  slug: "premium",
  description: "Full access.",
  priceMinor: 250000,
  currency: "NGN",
  interval: "monthly",
  durationDays: 0,
  active: true,
  createdAt: "2026-12-04T13:24:29.968Z",
  ...overrides,
});

function stubFetch(data: unknown): void {
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => new Response(JSON.stringify({ ok: true, data, error: null }), { status: 200 })),
  );
}

describe("listMembershipPlans", () => {
  it("accepts the bare-array shape the server actually returns (data: [...])", async () => {
    stubFetch([plan()]);
    await expect(api.listMembershipPlans()).resolves.toEqual({ plans: [plan()] });
  });

  it("accepts the { plans: [...] } shape", async () => {
    stubFetch({ plans: [plan({ id: 2, slug: "basic", name: "Basic" })] });
    await expect(api.listMembershipPlans()).resolves.toEqual({
      plans: [plan({ id: 2, slug: "basic", name: "Basic" })],
    });
  });

  it("treats a missing plans field as an empty list, never undefined", async () => {
    stubFetch({});
    await expect(api.listMembershipPlans()).resolves.toEqual({ plans: [] });
  });
});
