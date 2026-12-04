/**
 * Unit tests for the layouts picker logic (docs/v3/05-layout-contract.md
 * §5, §10). Pure logic — no network, no DOM.
 *
 * The diagram contract: `diagramForLayout` must produce the same rows,
 * in the same order, as the server's `crates/wordless-layouts/src/diagram.rs`
 * and as the public page renders — header, hero, body (content + sidebar
 * on the chosen side), after-content, footer. The call shape mirrors
 * WriterStudio (`diagramForLayout(layout, sidebar, width)`).
 */
import { describe, expect, it } from "vitest";
import {
  diagramForLayout,
  layoutChoiceToMeta,
  layoutsForKind,
  parseLayoutChoice,
  type Layout,
  type PageLayoutChoice,
} from "./layouts";

function layout(overrides: Partial<Layout>): Layout {
  return {
    slug: "page",
    name: "Page",
    kinds: ["page"],
    template: null,
    regions: ["header", "content", "sidebar-right", "footer"],
    grid: { columns: 12, gap: "1rem", maxWidth: "720px", wideMaxWidth: "1120px" },
    breakpoints: { phone: 0, tablet: 640, desktop: 1024 },
    width: "narrow",
    source: "theme",
    fallbackInUse: false,
    diagram: { rows: [], columns: 12, width: "Narrow 720px", layout: "page" },
    ...overrides,
  };
}

describe("diagramForLayout", () => {
  it("orders header, body (content + right sidebar), footer", () => {
    const d = diagramForLayout(layout({}), undefined, undefined);
    expect(d.rows.map((r) => r.cells.map((c) => c.region).join("+"))).toEqual([
      "header",
      "content+sidebar-right",
      "footer",
    ]);
    expect(d.width).toBe("Narrow 720px");
  });

  it("puts the sidebar on the left when the override says so", () => {
    const d = diagramForLayout(layout({}), "left", "narrow");
    expect(d.rows[1]!.cells.map((c) => c.region)).toEqual(["sidebar-left", "content"]);
  });

  it("drops the sidebar cell when the override hides it", () => {
    const d = diagramForLayout(layout({}), "none", "wide");
    expect(d.rows[1]!.cells.map((c) => c.region)).toEqual(["content"]);
    expect(d.width).toBe("Wide 1120px");
  });

  it("includes hero and after-content rows when the layout declares them", () => {
    const d = diagramForLayout(
      layout({
        slug: "blog-home",
        regions: ["header", "hero", "content", "after-content", "footer"],
      }),
      undefined,
      undefined,
    );
    expect(d.rows.map((r) => r.cells.map((c) => c.region).join("+"))).toEqual([
      "header",
      "hero",
      "content",
      "after-content",
      "footer",
    ]);
  });
});

describe("layout choice meta round-trip", () => {
  it("serialises to the _wl_layout JSON string and parses back", () => {
    const choice: PageLayoutChoice = { layout: "single-post", sidebar: "right", width: "full" };
    const meta = layoutChoiceToMeta(choice);
    expect(parseLayoutChoice(meta)).toEqual(choice);
  });

  it("is lenient: garbage is null, an unknown sidebar is dropped, the rest kept", () => {
    expect(parseLayoutChoice("not json")).toBeNull();
    expect(parseLayoutChoice(JSON.stringify({ layout: "page", sidebar: "up", width: "narrow" }))).toEqual({
      layout: "page",
      width: "narrow",
    });
    expect(parseLayoutChoice(null)).toBeNull();
  });
});

describe("layoutsForKind", () => {
  it("keeps only layouts that cover the kind", () => {
    const all = [
      layout({ slug: "a", kinds: ["page"] }),
      layout({ slug: "b", kinds: ["single", "page"] }),
      layout({ slug: "c", kinds: ["single"] }),
    ];
    expect(layoutsForKind(all, "page").map((l) => l.slug)).toEqual(["a", "b"]);
    expect(layoutsForKind(all, "product")).toEqual([]);
  });
});
