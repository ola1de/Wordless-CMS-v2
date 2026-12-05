import { describe, expect, it } from "vitest";
import {
  contentToDocument,
  documentToStorage,
  emptyDocument,
  htmlToMarkers,
  isV3Document,
  markersToHtml,
  plainTextOfDocument,
  splitBlockInDocument,
  splitListItemInDocument,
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

describe("Enter in the editor", () => {
  it("keeps a space at a <div> block boundary on commit (the Enter div)", () => {
    // Chromium's Enter inside a contentEditable <p> inserts a <div>;
    // the opening tag is the boundary — dropping it glued the two
    // halves together ("works.Second") when the blur commit ran.
    expect(htmlToMarkers("First sentence.<div>Second sentence.</div>")).toBe(
      "First sentence. Second sentence.",
    );
    expect(htmlToMarkers("<p>One</p><p>Two</p>")).toBe("One Two");
    expect(htmlToMarkers("One<br>Two")).toBe("One Two");
    expect(htmlToMarkers("<p>Hello <strong>world</strong></p>")).toBe("Hello *world*");
  });

  it("splits a paragraph at the caret into two paragraphs", () => {
    const doc = emptyDocument();
    doc.blocks = [{ id: "b01", type: "paragraph", attrs: { align: "center" }, content: "First half. Second half." }];
    const result = splitBlockInDocument(doc, "b01", "First half.", "Second half.");
    expect(result).not.toBeNull();
    expect(result?.doc.blocks.map((b) => b.type)).toEqual(["paragraph", "paragraph"]);
    expect(result?.doc.blocks[0]?.content).toBe("First half.");
    expect(result?.doc.blocks[1]?.content).toBe("Second half.");
    // The tail keeps the paragraph's attributes; the caret lands in it.
    expect(result?.doc.blocks[1]?.attrs).toEqual({ align: "center" });
    expect(result?.focus.blockId).toBe(result?.doc.blocks[1]?.id);
    // The original document is untouched.
    expect(doc.blocks).toHaveLength(1);
  });

  it("splits a heading into a heading and a paragraph, never two headings", () => {
    const doc = emptyDocument();
    doc.blocks = [{ id: "b01", type: "heading", attrs: { level: 1 }, content: "Title part" }];
    const result = splitBlockInDocument(doc, "b01", "Title *bold* part", "rest of it");
    expect(result?.doc.blocks.map((b) => b.type)).toEqual(["heading", "paragraph"]);
    expect(result?.doc.blocks[0]?.content).toBe("Title bold part");
    expect(result?.doc.blocks[0]?.attrs).toEqual({ level: 1 });
    expect(result?.doc.blocks[1]?.content).toBe("rest of it");
    expect(result?.doc.blocks[1]?.attrs).toEqual({});
    expect(validateDocumentClient(result?.doc ?? doc)).toEqual([]);
  });

  it("splits a quote into two quotes and refuses other block types", () => {
    const doc = emptyDocument();
    doc.blocks = [
      { id: "b01", type: "quote", attrs: {}, content: "To be, or not to be." },
      { id: "b02", type: "image", attrs: { mediaId: 7 }, content: "" },
    ];
    const quote = splitBlockInDocument(doc, "b01", "To be,", "or not to be.");
    expect(quote?.doc.blocks.map((b) => b.type)).toEqual(["quote", "quote", "image"]);
    expect(splitBlockInDocument(doc, "b02", "", "")).toBeNull();
    expect(splitBlockInDocument(doc, "missing", "", "")).toBeNull();
  });

  it("splits a list item at the caret into two items", () => {
    const doc = emptyDocument();
    doc.blocks = [{ id: "b01", type: "list", attrs: { ordered: false, items: ["First item", "Second"] }, content: "" }];
    const result = splitListItemInDocument(doc, "b01", 0, "First", "item");
    expect(result?.doc.blocks[0]?.attrs.items).toEqual(["First", "item", "Second"]);
    expect(result?.focus).toEqual({ blockId: "b01", itemIndex: 1 });
  });

  it("leaves the list on Enter in an empty item", () => {
    const doc = emptyDocument();
    doc.blocks = [{ id: "b01", type: "list", attrs: { ordered: false, items: ["One", ""] }, content: "" }];
    const result = splitListItemInDocument(doc, "b01", 1, "", "");
    expect(result?.doc.blocks.map((b) => b.type)).toEqual(["list", "paragraph"]);
    expect(result?.doc.blocks[0]?.attrs.items).toEqual(["One"]);
    expect(result?.doc.blocks[1]?.content).toBe("");
    expect(result?.focus.blockId).toBe(result?.doc.blocks[1]?.id);
  });

  it("turns a one-item list into a paragraph on Enter in its empty item", () => {
    const doc = emptyDocument();
    doc.blocks = [{ id: "b01", type: "list", attrs: { ordered: false, items: [""] }, content: "" }];
    const result = splitListItemInDocument(doc, "b01", 0, "", "");
    expect(result?.doc.blocks.map((b) => b.type)).toEqual(["paragraph"]);
    expect(result?.focus).toEqual({ blockId: "b01" });
    expect(splitListItemInDocument(doc, "b01", 5, "", "")).toBeNull();
  });
});
