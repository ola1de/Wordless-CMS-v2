/**
 * Unit tests for the layout widget operations
 * (docs/v3/09-blogger-compatibility.md §2). Pure logic — no network,
 * no DOM. These mirror the Rust tests in
 * `crates/wordless-layouts/src/widgets.rs`: the two sides must agree.
 */
import { describe, expect, it } from "vitest";
import {
  addSection,
  addWidget,
  configureWidget,
  defaultLayoutDocument,
  moveWidget,
  parseLayoutDocument,
  removeSection,
  removeWidget,
  renameSection,
  validateLayoutDocument,
  WIDGET_CATALOG,
  widgetDef,
} from "./layoutWidgets";

describe("defaultLayoutDocument", () => {
  it("has one locked blog widget and validates", () => {
    const doc = defaultLayoutDocument();
    expect(doc.sections).toHaveLength(4);
    expect(validateLayoutDocument(doc)).toEqual([]);
    const blog = doc.sections.flatMap((s) => s.widgets).find((w) => w.kind === "blog-posts");
    expect(blog?.id).toBe("Blog1");
    expect(blog?.locked).toBe(true);
  });
});

describe("addWidget", () => {
  it("appends with a free id and refuses a second blog widget", () => {
    const added = addWidget(defaultLayoutDocument(), "sidebar", "labels");
    expect("error" in added).toBe(false);
    if ("error" in added) return;
    expect(added.widgetId).toBe("Label2");
    expect(added.doc.sections.find((s) => s.id === "sidebar")!.widgets).toHaveLength(3);
    expect("error" in addWidget(defaultLayoutDocument(), "sidebar", "blog-posts")).toBe(true);
  });

  it("respects the section limit", () => {
    const doc = defaultLayoutDocument();
    doc.sections.find((s) => s.id === "sidebar")!.maxWidgets = 2;
    const result = addWidget(doc, "sidebar", "text");
    expect("error" in result).toBe(true);
  });
});

describe("moveWidget", () => {
  it("reorders within a section", () => {
    let doc = defaultLayoutDocument();
    const added = addWidget(doc, "sidebar", "text");
    if ("error" in added) throw new Error("add failed");
    doc = added.doc;
    const moved = moveWidget(doc, "Text1", "sidebar", 0);
    expect("error" in moved).toBe(false);
    if ("error" in moved) return;
    expect(moved.doc.sections.find((s) => s.id === "sidebar")!.widgets.map((w) => w.id)).toEqual([
      "Text1",
      "BlogSearch1",
      "Label1",
    ]);
  });

  it("moves across sections, but not a locked widget", () => {
    const moved = moveWidget(defaultLayoutDocument(), "Label1", "footer", 0);
    expect("error" in moved).toBe(false);
    if ("error" in moved) return;
    expect(moved.doc.sections.find((s) => s.id === "footer")!.widgets.map((w) => w.id)).toEqual(["Label1"]);
    expect("error" in moveWidget(defaultLayoutDocument(), "Blog1", "sidebar", 0)).toBe(true);
  });
});

describe("removeWidget", () => {
  it("removes an ordinary widget but not a locked one", () => {
    const removed = removeWidget(defaultLayoutDocument(), "Label1");
    expect("error" in removed).toBe(false);
    expect("error" in removeWidget(defaultLayoutDocument(), "Blog1")).toBe(true);
  });
});

describe("configureWidget", () => {
  it("accepts known settings and refuses unknown ones", () => {
    const ok = configureWidget(defaultLayoutDocument(), "Label1", "Topics", {
      display: "cloud",
      showCounts: true,
    });
    expect("error" in ok).toBe(false);
    if ("error" in ok) return;
    const label = ok.doc.sections
      .find((s) => s.id === "sidebar")!
      .widgets.find((w) => w.id === "Label1")!;
    expect(label.title).toBe("Topics");
    expect(label.settings.display).toBe("cloud");
    expect("error" in configureWidget(defaultLayoutDocument(), "Label1", null, { nope: 1 })).toBe(true);
  });
});

describe("sections", () => {
  it("adds, renames and removes; refuses to remove a section with a locked widget", () => {
    let doc = defaultLayoutDocument();
    const added = addSection(doc, "extra", "Extra");
    expect("error" in added).toBe(false);
    if ("error" in added) return;
    doc = added.doc;
    expect("error" in addSection(doc, "extra", "Again")).toBe(true);
    const renamed = renameSection(doc, "extra", "More stuff");
    expect("error" in renamed).toBe(false);
    if ("error" in renamed) return;
    expect(renamed.doc.sections.find((s) => s.id === "extra")!.name).toBe("More stuff");
    const removed = removeSection(renamed.doc, "extra");
    expect("error" in removed).toBe(false);
    expect("error" in removeSection(defaultLayoutDocument(), "main")).toBe(true);
  });
});

describe("validateLayoutDocument", () => {
  it("catches a missing blog widget and duplicate ids", () => {
    const noBlog = defaultLayoutDocument();
    noBlog.sections.find((s) => s.id === "main")!.widgets = [];
    expect(validateLayoutDocument(noBlog).some((p) => p.includes("no blog posts widget"))).toBe(true);
    const dup = defaultLayoutDocument();
    const copy = dup.sections[2]!.widgets[0]!;
    dup.sections.find((s) => s.id === "footer")!.widgets.push({ ...copy });
    expect(validateLayoutDocument(dup).some((p) => p.includes("unique"))).toBe(true);
  });
});

describe("parseLayoutDocument", () => {
  it("round-trips JSON and rejects bad JSON", () => {
    const doc = defaultLayoutDocument();
    expect(parseLayoutDocument(JSON.stringify(doc))).toEqual(doc);
    expect(parseLayoutDocument("not json")).toBeNull();
  });
});

describe("WIDGET_CATALOG", () => {
  it("covers every kind with a label, a description and Blogger types that match the Rust table", () => {
    expect(WIDGET_CATALOG).toHaveLength(20);
    for (const def of WIDGET_CATALOG) {
      expect(def.label).toBeTruthy();
      expect(def.description).toBeTruthy();
      expect(widgetDef(def.kind)).toBe(def);
    }
    // Spot-check the Blogger types against the Rust mapping table.
    expect(widgetDef("labels").bloggerTypes).toEqual(["Label"]);
    expect(widgetDef("ad-slot").bloggerTypes).toEqual(["AdSense"]);
    expect(widgetDef("blogger-raw").bloggerTypes).toEqual([]);
  });
});
