import { describe, expect, it } from "vitest";
import { fetchWithTimeout, isTimeoutError, TimeoutError } from "./http";

describe("fetchWithTimeout", () => {
  it("returns the response when the server answers in time", async () => {
    const res = new Response(JSON.stringify({ ok: true }), { status: 200 });
    const out = await fetchWithTimeout("/api/x", undefined, 1000, async () => res);
    expect(out).toBe(res);
  });

  it("aborts a request that never answers, with a TimeoutError", async () => {
    // A fetch stub that only settles when its signal aborts.
    const stub: typeof fetch = async (_input, init) => {
      return new Promise<Response>((_resolve, reject) => {
        init?.signal?.addEventListener("abort", () => reject((init?.signal as AbortSignal).reason));
      });
    };
    await expect(fetchWithTimeout("/api/x", undefined, 50, stub)).rejects.toBeInstanceOf(TimeoutError);
  });

  it("lets a caller abort pass through as the caller's error", async () => {
    const controller = new AbortController();
    const stub: typeof fetch = async (_input, init) => {
      return new Promise<Response>((_resolve, reject) => {
        init?.signal?.addEventListener("abort", () => reject((init?.signal as AbortSignal).reason));
      });
    };
    const p = fetchWithTimeout("/api/x", { signal: controller.signal }, 5000, stub);
    controller.abort(new Error("caller gave up"));
    await expect(p).rejects.toThrow("caller gave up");
  });
});

describe("isTimeoutError", () => {
  it("recognises TimeoutError by class and by name", () => {
    expect(isTimeoutError(new TimeoutError(1000))).toBe(true);
    const named = new Error("x");
    named.name = "TimeoutError";
    expect(isTimeoutError(named)).toBe(true);
    expect(isTimeoutError(new Error("nope"))).toBe(false);
  });
});
