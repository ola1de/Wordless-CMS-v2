// Builder library tests (P11 expansion): sections up to 6 columns,
// containers, templates, and the palette split. Run with:
//   npx vitest run src/lib/builder.test.ts
import { describe, expect, it } from "vitest";
import {
  addWidgetToColumn,
  applyTemplate,
  createContainer,
  createContainerSection,
  createSection,
  createWidgetNode,
  defaultSettings,
  getSetting,
  isHolder,
  knownWidgetTypes,
  lastHolderId,
  moveWidgetTo,
  SECTION_TEMPLATES,
  setSetting,
  type BuilderLayout,
  type BuilderNode,
  type BuilderPalette,
} from "./builder";

function widgetTypes(layout: BuilderLayout): string[] {
  const out: string[] = [];
  const walk = (nodes: BuilderNode[]): void => {
    for (const node of nodes) {
      if (node.elType === "widget" && node.widgetType) out.push(node.widgetType);
      if (node.elements) walk(node.elements);
    }
  };
  walk(layout);
  return out;
}

function nodeIds(layout: BuilderLayout): string[] {
  const out: string[] = [];
  const walk = (nodes: BuilderNode[]): void => {
    for (const node of nodes) {
      out.push(node.id);
      if (node.elements) walk(node.elements);
    }
  };
  walk(layout);
  return out;
}

/** Sections hold columns/containers; columns and containers hold
 *  widgets (or, for containers, sections/columns too). */
function structurallyValid(layout: BuilderLayout): boolean {
  const check = (node: BuilderNode): boolean => {
    const kids = node.elements ?? [];
    if (node.elType === "section") {
      return kids.every((k) => (k.elType === "column" || k.elType === "container") && check(k));
    }
    if (node.elType === "column") {
      return kids.every((k) => k.elType === "widget" && check(k));
    }
    if (node.elType === "container") {
      return kids.every((k) => check(k));
    }
    return node.elType === "widget";
  };
  return layout.length > 0 && layout.every(check);
}

describe("sections and containers", () => {
  it("caps sections at 6 columns, floors at 1", () => {
    expect(createSection(6).elements?.length).toBe(6);
    expect(createSection(7).elements?.length).toBe(6);
    expect(createSection(0).elements?.length).toBe(1);
    expect(createSection(3).elements?.length).toBe(3);
  });

  it("builds a container section with one container holder", () => {
    const section = createContainerSection();
    expect(section.elType).toBe("section");
    expect(section.elements?.length).toBe(1);
    const container = section.elements?.[0];
    expect(container?.elType).toBe("container");
    expect(isHolder(container as BuilderNode)).toBe(true);
    expect(isHolder(createContainer())).toBe(true);
    expect(isHolder(createWidgetNode("heading"))).toBe(false);
  });

  it("adds and moves widgets into containers as well as columns", () => {
    const layout = [createContainerSection()];
    const containerId = layout[0]?.elements?.[0]?.id as string;
    const widget = createWidgetNode("heading", { title: "Hi" });
    const withWidget = addWidgetToColumn(layout, containerId, widget);
    expect(widgetTypes(withWidget)).toEqual(["heading"]);
    expect(lastHolderId(withWidget)).toBe(containerId);
    // Move it into a fresh column section.
    const target = createSection(1);
    const columnId = target.elements?.[0]?.id as string;
    const moved = moveWidgetTo([...withWidget, target], widget.id, columnId, null);
    expect(widgetTypes(moved)).toEqual(["heading"]);
    expect(lastHolderId(moved)).toBe(columnId);
  });

  it("finds the last holder across sections and containers", () => {
    const layout = [createSection(2), createContainerSection()];
    const container = layout[1]?.elements?.[0];
    expect(lastHolderId(layout)).toBe(container?.id);
    expect(lastHolderId([])).toBe(null);
  });
});

describe("palette", () => {
  const palette: BuilderPalette = {
    widgets: [
      { type: "heading", label: "Heading", icon: "typeHeading", description: "", sourceExport: "", fields: [] },
      { type: "accordion", label: "Accordion", icon: "chevronDown", description: "", sourceExport: "", fields: [] },
    ],
    elements: [
      { type: "wordless-badge", label: "Badge", icon: "star", description: "", sourceExport: "Badge", fields: [] },
    ],
    adminComponents: [
      { type: "wordless-toast", label: "Toast", icon: "bell", description: "", sourceExport: "Toast", fields: [] },
    ],
    icons: [],
    devices: [],
    extensionWidgets: [],
  };

  it("knownWidgetTypes covers widgets, elements and admin components", () => {
    const known = knownWidgetTypes(palette);
    expect(known.has("heading")).toBe(true);
    expect(known.has("accordion")).toBe(true);
    expect(known.has("wordless-badge")).toBe(true);
    expect(known.has("wordless-toast")).toBe(true);
    expect(known.has("nope")).toBe(false);
    expect(knownWidgetTypes(null).size).toBe(0);
  });

  it("defaultSettings fills select, checkbox, number, media and color kinds", () => {
    const settings = defaultSettings({
      type: "accordion",
      label: "Accordion",
      icon: "chevronDown",
      description: "",
      sourceExport: "",
      fields: [
        { key: "header_size", label: "Size", kind: "select", options: ["h1", "h2"], placeholder: "" },
        { key: "featured", label: "Featured", kind: "checkbox", options: [], placeholder: "" },
        { key: "rating", label: "Rating", kind: "number", options: [], placeholder: "5" },
        { key: "image.url", label: "Image", kind: "media", options: [], placeholder: "https://…" },
        { key: "style.color", label: "Colour", kind: "color", options: [], placeholder: "" },
      ],
    });
    expect(settings).toEqual({
      header_size: "h1",
      featured: false,
      rating: 5,
      image: { url: "https://…" },
      style: { color: "" },
    });
  });

  it("reads and writes dotted style keys", () => {
    const node = createWidgetNode("heading", {});
    const next = setSetting(node.settings ?? {}, "style.color", "#123456");
    expect(getSetting({ ...node, settings: next }, "style.color")).toBe("#123456");
    expect(getSetting({ ...node, settings: next }, "style.font_size")).toBe(undefined);
  });
});

describe("section templates", () => {
  it("ships 8 templates with unique ids and labels", () => {
    expect(SECTION_TEMPLATES.length).toBe(8);
    const ids = SECTION_TEMPLATES.map((t) => t.id);
    expect(new Set(ids).size).toBe(ids.length);
    const labels = SECTION_TEMPLATES.map((t) => t.label);
    expect(new Set(labels).size).toBe(labels.length);
    for (const t of SECTION_TEMPLATES) {
      expect(t.description.trim().length).toBeGreaterThan(0);
    }
  });

  it("every template builds a structurally valid layout with fresh ids", () => {
    const known = new Set([
      "heading", "text-editor", "button", "icon-box", "testimonial",
      "price-table", "call-to-action", "image-gallery", "form", "countdown",
    ]);
    for (const template of SECTION_TEMPLATES) {
      const first = template.build();
      const second = template.build();
      expect(structurallyValid(first)).toBe(true);
      for (const type of widgetTypes(first)) {
        expect(known.has(type)).toBe(true);
      }
      const ids = [...nodeIds(first), ...nodeIds(second)];
      expect(new Set(ids).size).toBe(ids.length);
    }
  });

  it("applyTemplate appends, and ignores unknown ids", () => {
    const base = [createSection(1)];
    const grown = applyTemplate(base, "pricing");
    expect(grown.length).toBe(2);
    expect(widgetTypes(grown)).toEqual(["price-table", "price-table", "price-table"]);
    expect(applyTemplate(base, "no-such-template")).toBe(base);
    // The hero template renders a heading, text and button.
    expect(widgetTypes(applyTemplate(base, "hero"))).toEqual(["heading", "text-editor", "button"]);
  });
});
