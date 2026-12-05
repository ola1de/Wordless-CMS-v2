import { describe, expect, it, vi } from "vitest";
import { importWithRetry } from "./lazyRetry";

describe("importWithRetry", () => {
  it("returns the module when the first try works", async () => {
    const mod = { default: "page" };
    await expect(importWithRetry(async () => mod, 2, 1)).resolves.toBe(mod);
  });

  it("retries a failing chunk load and succeeds on the second try", async () => {
    const importFn = vi
      .fn()
      .mockRejectedValueOnce(new Error("chunk failed"))
      .mockResolvedValueOnce({ default: "page" });
    await expect(importWithRetry(importFn, 2, 1)).resolves.toEqual({ default: "page" });
    expect(importFn).toHaveBeenCalledTimes(2);
  });

  it("gives up after the retries and throws the last error", async () => {
    const importFn = vi.fn().mockRejectedValue(new Error("chunk failed"));
    await expect(importWithRetry(importFn, 2, 1)).rejects.toThrow("chunk failed");
    expect(importFn).toHaveBeenCalledTimes(3);
  });
});
