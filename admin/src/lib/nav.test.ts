import { describe, expect, it } from "vitest";
import { NAV, navGroups, topFrequent } from "./nav";

describe("NAV labels and icons", () => {
  it("uses plain words — no jargon labels survive", () => {
    const labels = NAV.map((item) => item.label);
    for (const jargon of ["Capability matrix", "Conversion", "Content Studio", "AI", "Sites"]) {
      expect(labels).not.toContain(jargon);
    }
    expect(labels).toContain("Compatibility");
    expect(labels).toContain("Convert PHP code");
    expect(labels).toContain("Content planner");
    expect(labels).toContain("AI assistant");
    expect(labels).toContain("All sites");
  });

  it("gives every item its own icon", () => {
    const icons = NAV.map((item) => item.icon);
    const dupes = icons.filter((icon, i) => icons.indexOf(icon) !== i);
    expect(dupes).toEqual([]);
  });

  it("keeps every route — renaming labels never renames a hash", () => {
    const hashes = NAV.map((item) => item.hash);
    for (const hash of ["#/dashboard", "#/posts", "#/domains", "#/sites", "#/capability-matrix", "#/conversion", "#/ai", "#/studio"]) {
      expect(hashes).toContain(hash);
    }
    expect(new Set(hashes).size).toBe(hashes.length);
  });

  it("explains the lookalikes — Sites vs Domains, AI vs Content planner", () => {
    const byHash = new Map(NAV.map((item) => [item.hash, item]));
    expect(byHash.get("#/sites")?.hint).toMatch(/network/);
    expect(byHash.get("#/domains")?.hint).toMatch(/subdomain/);
    expect(byHash.get("#/ai")?.hint).toMatch(/draft/);
    expect(byHash.get("#/studio")?.hint).toMatch(/Calendar/);
  });
});

describe("navGroups", () => {
  it("hides suite items entirely while the plugin list is still loading", () => {
    const groups = navGroups(null, false);
    const all = groups.flatMap((g) => [...g.items, ...g.inactive]);
    expect(all.some((i) => i.suite !== undefined)).toBe(false);
    expect(groups.map((g) => g.group)).not.toContain("School");
  });

  it("shows an inactive suite greyed, not hidden, once the list loads", () => {
    const groups = navGroups([], false);
    const plugins = groups.find((g) => g.group === "Plugins");
    expect(plugins?.inactive.map((i) => i.label)).toEqual(
      expect.arrayContaining(["Newsletter", "Forms", "Events", "Membership", "Analytics"]),
    );
    const school = groups.find((g) => g.group === "School");
    expect(school?.items).toEqual([]);
    expect(school?.inactive.map((i) => i.label)).toEqual(["School"]);
  });

  it("shows an active suite as a normal item", () => {
    const groups = navGroups([{ slug: "edu", status: "active" } as never], false);
    const school = groups.find((g) => g.group === "School");
    expect(school?.items.map((i) => i.label)).toEqual(["School"]);
    expect(school?.inactive).toEqual([]);
  });

  it("hides the AI item while the AI switch is off", () => {
    const groups = navGroups([], true);
    expect(groups.flatMap((g) => g.items).some((i) => i.hash === "#/ai")).toBe(false);
  });
});

describe("topFrequent", () => {
  it("returns the most-visited items first, capped, and only real pages", () => {
    const top = topFrequent({ "#/posts": 9, "#/media": 4, "#/nope": 99, "#/dashboard": 12 }, 3);
    expect(top.map((i) => i.hash)).toEqual(["#/dashboard", "#/posts", "#/media"]);
  });

  it("returns nothing when nothing has been visited", () => {
    expect(topFrequent({})).toEqual([]);
  });
});
