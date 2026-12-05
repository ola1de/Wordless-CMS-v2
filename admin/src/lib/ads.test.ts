import { describe, expect, it } from "vitest";
import { inventorySummary, networkLabel, placementLabel, reportingLine } from "./ads";
import type { AdPlacementInventory, AdUnitReporting } from "./types";

describe("ads labels", () => {
  it("labels every placement and network in plain words", () => {
    expect(placementLabel("in-content")).toBe("Inside articles");
    expect(placementLabel("in-feed")).toBe("Between posts");
    expect(placementLabel("sticky")).toBe("Sticky bar");
    expect(networkLabel("adsense")).toBe("Google AdSense");
    expect(networkLabel("house")).toBe("House ad");
    expect(networkLabel("generic")).toBe("Pasted code");
  });

  it("passes unknown values through instead of crashing", () => {
    expect(placementLabel("mystery")).toBe("mystery");
    expect(networkLabel("mystery")).toBe("mystery");
  });
});

describe("ads reporting honesty", () => {
  const reporting: AdUnitReporting[] = [
    { unit_id: 1, impressions: null, clicks: null, note: "Not reported by network — see the Google AdSense dashboard." },
    { unit_id: 2, impressions: null, clicks: 3, note: "House ad — 3 click(s) counted on this site." },
  ];

  it("says 'not reported' for network units instead of inventing numbers", () => {
    expect(reportingLine(reporting, 1)).toContain("Not reported by network");
  });

  it("shows the real counted clicks for house ads", () => {
    expect(reportingLine(reporting, 2)).toContain("3 clicks counted on this site");
  });

  it("returns null for a unit with no reporting row", () => {
    expect(reportingLine(reporting, 99)).toBeNull();
  });
});

describe("ads inventory summary", () => {
  const row = (units: number, live: number, counted: number): AdPlacementInventory => ({
    placement: "header",
    units: Array.from({ length: units }, (_, i) => ({
      id: i + 1,
      site_id: 1,
      name: `Unit ${i + 1}`,
      placement: "header",
      network: "adsense",
      slot: "123",
      format: "responsive",
      width: null,
      height: null,
      layout_key: "",
      custom_code: "",
      script_url: "",
      house_image_url: "",
      house_link_url: "",
      house_alt: "",
      after_paragraphs: null,
      every_n: null,
      show_on: "all",
      enabled: i < live,
      house_clicks: 0,
      created_at: "",
      updated_at: "",
    })),
    reporting: Array.from({ length: counted }, (_, i) => ({
      unit_id: i + 1,
      impressions: null,
      clicks: 0,
      note: "",
    })),
  });

  it("says so when a placement is empty", () => {
    expect(inventorySummary(row(0, 0, 0))).toBe("No ad units here yet.");
  });

  it("counts live units and says when nothing is reported", () => {
    expect(inventorySummary(row(2, 1, 0))).toBe("2 units (1 live), no numbers reported by the network.");
  });

  it("notes how many units have real click counts", () => {
    expect(inventorySummary(row(2, 2, 1))).toBe("2 units (all live), 1 with real click counts.");
  });
});
