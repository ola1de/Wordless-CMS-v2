/**
 * Unit tests for the theme customizer logic (docs/v3/03-theme-contract.md
 * §5). Pure logic — no network, no DOM. The mapping assertions mirror
 * the Rust tests in `crates/wordless-themes/src/customizer.rs`, so the
 * admin and the server can never drift apart silently.
 */
import { describe, expect, it } from "vitest";
import {
  applyCustomizerSetting,
  customizerSettingValue,
  parseCustomizerSchema,
  sidebarPositionDefault,
  themeSuiteSlots,
  themeWidgetAreas,
  validateCustomizerSchema,
  type Settings,
} from "./themeCustomizer";

/** A journal-like theme.json fragment: the 13 shipped settings. */
function themeJson() {
  return {
    version: 3,
    settings: {
      layout: { contentSize: "680px" },
      color: {
        palette: [
          { slug: "accent", color: "#7C2D12", name: "Accent" },
          { slug: "primary", color: "#9A3412", name: "Primary" },
        ],
      },
      custom: {
        "header-direction": "column",
        "header-align": "center",
        "footer-columns": 2,
        "show-search": "block",
        "show-tagline": "block",
        "sidebar-position": "right",
        "section-gap": "32px",
      },
    },
    wordless: {
      regions: {
        header: { widgets: true, areas: ["logo", "menu", "search"] },
        footer: { widgets: true, areas: ["menu", "about", "copyright"] },
        sidebar: { widgets: true, areas: ["widgets"] },
        "after-content": { widgets: true, areas: ["share", "related", "author"] },
      },
      suites: {
        edu: { templates: ["course.html", "exam.html"], areas: ["course-list"] },
        market: { templates: ["product.html"], areas: ["featured-products"] },
        socio: { templates: ["profile.html"], areas: ["member-directory"] },
      },
      customizer: [
        { key: "accent_color", type: "color", label: "Accent colour", default: "#7C2D12", section: "Colours" },
        { key: "primary_color", type: "color", label: "Primary colour", default: "#9A3412", section: "Colours" },
        { key: "surface_color", type: "color", label: "Surface colour", default: "#FDFCF8", section: "Colours" },
        { key: "ink_color", type: "color", label: "Ink colour", default: "#1C1917", section: "Colours" },
        { key: "headline_font", type: "font", label: "Headline font", default: "Georgia, serif", section: "Typography" },
        { key: "body_font", type: "font", label: "Body font", default: "system-ui, sans-serif", section: "Typography" },
        { key: "header_layout", type: "select", label: "Header layout", default: "centred", section: "Header & footer", options: ["inline", "centred", "stacked"] },
        { key: "footer_columns", type: "select", label: "Footer columns", default: "2", section: "Header & footer", options: ["1", "2", "3", "4"] },
        { key: "show_search", type: "boolean", label: "Show search", default: true, section: "Header & footer" },
        { key: "show_tagline", type: "boolean", label: "Show tagline", default: true, section: "Header & footer" },
        { key: "sidebar_position", type: "select", label: "Sidebar position", default: "right", section: "Layout", options: ["right", "left", "none"] },
        { key: "content_width", type: "range", label: "Content width (px)", default: 680, section: "Layout", min: 560, max: 880, step: 8 },
        { key: "section_spacing", type: "range", label: "Section spacing (px)", default: 32, section: "Layout", min: 16, max: 64, step: 4 },
      ],
    },
  };
}

function baseSettings(): Settings {
  const t = themeJson();
  return JSON.parse(JSON.stringify(t.settings)) as Settings;
}

describe("parseCustomizerSchema", () => {
  it("reads the 13 shipped settings from theme.json", () => {
    const schema = parseCustomizerSchema(themeJson());
    expect(schema.map((s) => s.key)).toEqual([
      "accent_color", "primary_color", "surface_color", "ink_color",
      "headline_font", "body_font", "header_layout", "footer_columns",
      "show_search", "show_tagline", "sidebar_position", "content_width", "section_spacing",
    ]);
    expect(schema.find((s) => s.key === "content_width")).toMatchObject({ type: "range", min: 560, max: 880, step: 8 });
  });

  it("returns [] when the theme declares no customizer", () => {
    expect(parseCustomizerSchema({})).toEqual([]);
    expect(parseCustomizerSchema({ wordless: {} })).toEqual([]);
    expect(parseCustomizerSchema(null)).toEqual([]);
  });
});

describe("validateCustomizerSchema", () => {
  it("accepts the shipped schema", () => {
    expect(validateCustomizerSchema(parseCustomizerSchema(themeJson()))).toEqual([]);
  });

  it("names each failure", () => {
    const bad = parseCustomizerSchema(themeJson());
    (bad[0] as { key: string }).key = "Bad Key";
    (bad[1] as { default: string }).default = "red";
    (bad[6] as { default: string }).default = "sideways";
    (bad[11] as { default: number }).default = 900;
    const issues = validateCustomizerSchema(bad);
    expect(issues.join(" ")).toContain("theme_customizer_bad_key");
    expect(issues.join(" ")).toContain("theme_customizer_bad_default");
    expect(issues.some((i) => i.includes("900") || i.includes("above max"))).toBe(true);
  });

  it("rejects reserved keys and a missing schema", () => {
    expect(validateCustomizerSchema([{ key: "logo", type: "image", default: "" }]).join(" ")).toContain("reserved");
    expect(validateCustomizerSchema(undefined)).toEqual(["theme_customizer_missing: customizer must be an array (possibly [])"]);
  });
});

describe("applyCustomizerSetting", () => {
  it("maps colours to palette rows", () => {
    const next = applyCustomizerSetting(baseSettings(), "accent_color", "#123456");
    const rows = (next.color as { palette: Array<{ slug: string; color: string }> }).palette;
    expect(rows.find((r) => r.slug === "accent")?.color).toBe("#123456");
    expect(rows.find((r) => r.slug === "primary")?.color).toBe("#9A3412");
  });

  it("maps fonts to font-family rows", () => {
    const next = applyCustomizerSetting(baseSettings(), "headline_font", "Georgia, serif");
    const rows = (next.typography as { fontFamilies: Array<{ slug: string; fontFamily: string }> }).fontFamilies;
    expect(rows.find((r) => r.slug === "serif")?.fontFamily).toBe("Georgia, serif");
  });

  it("maps header_layout to direction + align pairs", () => {
    const inline = applyCustomizerSetting(baseSettings(), "header_layout", "inline");
    expect((inline.custom as Record<string, unknown>)["header-direction"]).toBe("row");
    expect((inline.custom as Record<string, unknown>)["header-align"]).toBe("flex-start");
    const stacked = applyCustomizerSetting(baseSettings(), "header_layout", "stacked");
    expect((stacked.custom as Record<string, unknown>)["header-direction"]).toBe("column");
    expect((stacked.custom as Record<string, unknown>)["header-align"]).toBe("flex-start");
  });

  it("maps footer columns, search/tagline, sidebar, width and spacing", () => {
    let s = applyCustomizerSetting(baseSettings(), "footer_columns", "3");
    expect((s.custom as Record<string, unknown>)["footer-columns"]).toBe(3);
    s = applyCustomizerSetting(s, "show_search", false);
    expect((s.custom as Record<string, unknown>)["show-search"]).toBe("none");
    s = applyCustomizerSetting(s, "show_tagline", true);
    expect((s.custom as Record<string, unknown>)["show-tagline"]).toBe("block");
    s = applyCustomizerSetting(s, "sidebar_position", "left");
    expect((s.custom as Record<string, unknown>)["sidebar-position"]).toBe("left");
    s = applyCustomizerSetting(s, "content_width", 720);
    expect((s.layout as Record<string, unknown>).contentSize).toBe("720px");
    s = applyCustomizerSetting(s, "section_spacing", 48);
    expect((s.custom as Record<string, unknown>)["section-gap"]).toBe("48px");
  });

  it("throws on unknown keys and bad values without mutating the input", () => {
    const before = baseSettings();
    const snapshot = JSON.stringify(before);
    expect(() => applyCustomizerSetting(before, "nope", "x")).toThrow('unknown customizer setting "nope"');
    expect(() => applyCustomizerSetting(before, "accent_color", "red")).toThrow("#RRGGBB");
    expect(() => applyCustomizerSetting(before, "footer_columns", "9")).toThrow("1, 2, 3 or 4");
    expect(() => applyCustomizerSetting(before, "content_width", 100)).toThrow("560-880");
    expect(() => applyCustomizerSetting(before, "show_search", "yes")).toThrow("boolean");
    expect(JSON.stringify(before)).toBe(snapshot);
  });

  it("round-trips through customizerSettingValue", () => {
    let s = baseSettings();
    s = applyCustomizerSetting(s, "header_layout", "stacked");
    expect(customizerSettingValue(s, "header_layout", "inline")).toBe("stacked");
    s = applyCustomizerSetting(s, "content_width", 760);
    expect(customizerSettingValue(s, "content_width", 720)).toBe(760);
    s = applyCustomizerSetting(s, "show_search", false);
    expect(customizerSettingValue(s, "show_search", true)).toBe(false);
    s = applyCustomizerSetting(s, "accent_color", "#010203");
    expect(customizerSettingValue(s, "accent_color", "#000000")).toBe("#010203");
  });
});

describe("themeWidgetAreas / themeSuiteSlots", () => {
  it("lists every declared area", () => {
    const areas = themeWidgetAreas(themeJson());
    expect(areas.find((a) => a.region === "header")?.areas).toEqual(["logo", "menu", "search"]);
    expect(areas.find((a) => a.region === "after-content")?.areas).toEqual(["share", "related", "author"]);
  });

  it("reports a null sidebar as explicitly undeclared", () => {
    const t = themeJson();
    (t.wordless.regions as Record<string, unknown>).sidebar = null;
    const areas = themeWidgetAreas(t);
    expect(areas.find((a) => a.region === "sidebar")).toEqual({ region: "sidebar", areas: [], declared: false });
  });

  it("lists suite slots with their templates", () => {
    const slots = themeSuiteSlots(themeJson());
    expect(slots.find((s) => s.suite === "edu")?.templates).toEqual(["course.html", "exam.html"]);
    expect(slots.find((s) => s.suite === "market")?.areas).toEqual(["featured-products"]);
  });
});

describe("sidebarPositionDefault", () => {
  it("prefers the variation, then the theme default", () => {
    expect(sidebarPositionDefault(themeJson(), { custom: { "sidebar-position": "left" } })).toBe("left");
    expect(sidebarPositionDefault(themeJson())).toBe("right");
    expect(sidebarPositionDefault(themeJson(), { custom: {} })).toBe("right");
    expect(sidebarPositionDefault({})).toBeUndefined();
  });
});
