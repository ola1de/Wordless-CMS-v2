import { describe, expect, it } from "vitest";
import {
  contentToDocument,
  documentToStorage,
  emptyDocument,
  htmlToMarkers,
  isV3Document,
  markersToHtml,
  plainTextOfDocument,
  stripMarkers,
  v2BlocksToDocument,
  validateDocumentClient,
  wordCountOfDocument,
} from "./document";
import { parseBlocks } from "../editor/blocks";

describe("v3 document detection", () => {
  it("detects v3 JSON and nothing else", () => {
    expect(isV3Document('{"version": 3, "blocks": []}')).toBe(true);
    expect(isV3Document('  {"version":3,"blocks":[]}')).toBe(true);
    expect(isV3Document('{"version": 2, "blocks": []}')).toBe(false);
    expect(isV3Document("<!-- wp:paragraph --><p>Hi</p><!-- /wp:paragraph -->")).toBe(false);
    expect(isV3Document("")).toBe(false);
  });
});

describe("inline markers", () => {
  it("round-trips bold, italic, code and links", () => {
    const text = "Hello *bold* and _italic_ and `code` and [label](https://example.com/x).";
    expect(markersToHtml(text)).toBe(
      'Hello <strong>bold</strong> and <em>italic</em> and <code>code</code> and <a href="https://example.com/x">label</a>.',
    );
    expect(htmlToMarkers(markersToHtml(text))).toBe(text);
  });

  it("escapes raw HTML and leaves unmatched markers literal", () => {
    expect(markersToHtml("<script>alert(1)</script>")).toBe("&lt;script&gt;alert(1)&lt;/script&gt;");
    expect(markersToHtml("a * b")).toBe("a * b");
    expect(htmlToMarkers("<p>Hello <strong>world</strong></p>")).toBe("Hello *world*");
    expect(htmlToMarkers("<p><strong>bold <em>and italic</em></strong></p>")).toBe("*bold _and italic_*");
  });

  it("strips markers for headings", () => {
    expect(stripMarkers("A *bold* [link](https://example.com) heading")).toBe("A bold link heading");
  });
});

describe("v2 → v3 conversion", () => {
  it("converts known blocks, separator to empty paragraph, raw preserved", () => {
    const v2 = parseBlocks(
      `<!-- wp:paragraph -->\n<p>Hello <strong>world</strong>.</p>\n<!-- /wp:paragraph -->\n<!-- wp:separator -->\n<hr/>\n<!-- /wp:separator -->\n<!-- wp:foo -->\n<p>Unknown</p>\n<!-- /wp:foo -->`,
    );
    const { doc, rawCount } = v2BlocksToDocument(v2);
    expect(doc.version).toBe(3);
    expect(doc.blocks[0]?.type).toBe("paragraph");
    expect(doc.blocks[0]?.content).toBe("Hello *world*.");
    expect(doc.blocks[1]?.type).toBe("paragraph");
    expect(doc.blocks[1]?.content).toBe("");
    expect(doc.blocks[2]?.type).toBe("raw");
    expect((doc.blocks[2]?.attrs.html as string) ?? "").toContain("wp:foo");
    expect(rawCount).toBe(1);
  });

  it("loads v3 JSON as-is and v2 HTML converted", () => {
    const doc = emptyDocument();
    const stored = documentToStorage(doc);
    const loaded = contentToDocument(stored);
    expect(loaded.convertedFromV2).toBe(false);
    expect(loaded.doc.blocks.length).toBe(1);
    const legacy = contentToDocument("<!-- wp:paragraph --><p>Hi</p><!-- /wp:paragraph -->");
    expect(legacy.convertedFromV2).toBe(true);
    expect(legacy.doc.blocks[0]?.content).toBe("Hi");
  });
});

describe("counts and client validation", () => {
  it("counts words across blocks and lists", () => {
    const doc = emptyDocument();
    doc.blocks = [
      { id: "b01", type: "paragraph", attrs: {}, content: "Hello *world*." },
      { id: "b02", type: "list", attrs: { ordered: false, items: ["One", "Two three"] }, content: "" },
    ];
    expect(wordCountOfDocument(doc)).toBe(5);
    expect(plainTextOfDocument(doc)).toBe("Hello world. One Two three");
  });

  it("flags a second H1, heading markers and a forbidden link", () => {
    const doc = emptyDocument();
    doc.blocks = [
      { id: "b01", type: "heading", attrs: { level: 1 }, content: "Title" },
      { id: "b02", type: "heading", attrs: { level: 1 }, content: "Again *bold*" },
      { id: "b03", type: "paragraph", attrs: {}, content: "See [x](javascript:alert(1))" },
    ];
    const problems = validateDocumentClient(doc);
    expect(problems.some((p) => p.includes("b02") && p.includes("H1"))).toBe(true);
    expect(problems.some((p) => p.includes("b02") && p.includes("markers"))).toBe(true);
    expect(problems.some((p) => p.includes("b03") && p.includes("forbidden"))).toBe(true);
  });

  it("accepts a valid document", () => {
    const doc = emptyDocument();
    doc.blocks = [
      { id: "b01", type: "heading", attrs: { level: 1 }, content: "Title" },
      { id: "b02", type: "paragraph", attrs: {}, content: "Body text." },
    ];
    expect(validateDocumentClient(doc)).toEqual([]);
  });
});
