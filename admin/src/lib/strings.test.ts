import { describe, expect, it } from "vitest";
import { allStringKeys, strings, t } from "./strings";

describe("strings (the single translation layer)", () => {
  it("every key has a non-empty English string", () => {
    for (const key of allStringKeys()) {
      expect(strings[key].trim().length, key).toBeGreaterThan(0);
    }
  });

  it("t() returns the English string for a known key", () => {
    expect(t("revisions.title")).toBe("Revision history");
    expect(t("writerAi.notConfigured")).toContain("No AI provider is configured");
  });

  it("t() falls back to the key for an unknown key, never blank", () => {
    // @ts-expect-error deliberate: an unknown key must not render blank.
    expect(t("no.such.key")).toBe("no.such.key");
  });

  it("no key is duplicated and the set is stable enough to translate", () => {
    const keys = allStringKeys();
    expect(new Set(keys).size).toBe(keys.length);
    expect(keys.length).toBeGreaterThan(20);
  });
});
