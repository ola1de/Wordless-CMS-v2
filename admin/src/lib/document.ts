/**
 * WORDLESS v3 document model for Writer Studio (P1).
 *
 * Implements docs/v3/04-document-model.md in the admin: the v3 document
 * JSON (`{ version: 3, blocks: [...] }`), conversion from the v2
 * block-comment model (`editor/blocks.ts`), inline-marker conversion
 * (HTML <-> `*bold*` / `_italic_` / `` `code` `` / `[label](url)`),
 * client-side validation mirroring the server (same error codes), and
 * word counts. The server is the authority — the client checks only so
 * the writer sees the problem before saving.
 *
 * v2 → v3 cutover (P1 decision, see docs/v3/P1-COMPLETION.md):
 * - v2 separator block → empty paragraph (contract §8.1).
 * - v2 `raw` block (unknown wp:* block or non-wp HTML) → a `"raw"`
 *   preservation block (`attrs.html` verbatim). It renders as nothing
 *   on the public site and is never created by the editor, but it is
 *   never dropped — opening a post cannot lose content.
 */

import { parseBlocks } from "../editor/blocks";
import type { Block as V2Block } from "../editor/blocks";

export type DocBlockType =
  | "paragraph"
  | "heading"
  | "image"
  | "gallery"
  | "table"
  | "embed"
  | "quote"
  | "list"
  | "code"
  | "raw";

export interface DocBlock {
  id: string;
  type: DocBlockType;
  attrs: Record<string, unknown>;
  content: string;
}

export interface V3Document {
  version: 3;
  blocks: DocBlock[];
}

export function newDocBlockId(): string {
  return `b${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
}

export function emptyDocument(): V3Document {
  return { version: 3, blocks: [{ id: newDocBlockId(), type: "paragraph", attrs: {}, content: "" }] };
}

export function emptyParagraphBlock(): DocBlock {
  return { id: newDocBlockId(), type: "paragraph", attrs: {}, content: "" };
}

/** Is `content` stored v3 document JSON? (Same detection as the Rust
 *  renderer: a JSON object whose `version` is exactly 3.) */
export function isV3Document(content: string): boolean {
  const trimmed = content.trimStart();
  if (!trimmed.startsWith("{")) return false;
  try {
    const parsed: unknown = JSON.parse(trimmed);
    return (
      parsed !== null &&
      typeof parsed === "object" &&
      !Array.isArray(parsed) &&
      (parsed as Record<string, unknown>).version === 3
    );
  } catch {
    return false;
  }
}

export function parseDocument(content: string): V3Document | null {
  if (!isV3Document(content)) return null;
  try {
    const parsed = JSON.parse(content.trimStart()) as V3Document;
    if (!Array.isArray(parsed.blocks)) return null;
    return parsed;
  } catch {
    return null;
  }
}

/** Convert v2 blocks (from `parseBlocks`) to a v3 document. Returns
 *  the document and how many blocks were preserved as `raw`. */
export function v2BlocksToDocument(blocks: V2Block[]): { doc: V3Document; rawCount: number } {
  const doc: V3Document = { version: 3, blocks: [] };
  let rawCount = 0;
  for (const b of blocks) {
    switch (b.type) {
      case "paragraph":
        doc.blocks.push({ id: newDocBlockId(), type: "paragraph", attrs: {}, content: htmlToMarkers(b.html ?? "") });
        break;
      case "heading":
        doc.blocks.push({
          id: newDocBlockId(),
          type: "heading",
          attrs: { level: b.level === 3 ? 3 : 2 },
          content: stripMarkers(htmlToMarkers(b.html ?? "")),
        });
        break;
      case "list":
        doc.blocks.push({
          id: newDocBlockId(),
          type: "list",
          attrs: { ordered: b.ordered ?? false, items: (b.items ?? []).map((i) => htmlToMarkers(i)) },
          content: "",
        });
        break;
      case "quote":
        doc.blocks.push({
          id: newDocBlockId(),
          type: "quote",
          attrs: b.cite ? { cite: b.cite } : {},
          content: htmlToMarkers(stripParagraphTags(b.html ?? "")),
        });
        break;
      case "image":
        doc.blocks.push({
          id: newDocBlockId(),
          type: "image",
          attrs: {
            mediaId: b.attachmentId ?? 0,
            alt: b.alt ?? "",
            size: "large",
            align: "center",
          },
          content: b.caption ?? "",
        });
        break;
      case "code":
        doc.blocks.push({ id: newDocBlockId(), type: "code", attrs: {}, content: b.code ?? "" });
        break;
      case "separator":
        // Contract §8.1: the v2 separator becomes an empty paragraph.
        doc.blocks.push(emptyParagraphBlock());
        break;
      case "raw":
      default:
        rawCount += 1;
        doc.blocks.push({
          id: newDocBlockId(),
          type: "raw",
          attrs: { html: b.raw ?? "" },
          content: "",
        });
        break;
    }
  }
  if (doc.blocks.length === 0) doc.blocks.push(emptyParagraphBlock());
  return { doc, rawCount };
}

/** Load stored content into a document: v3 JSON as-is, v2 HTML
 *  converted, empty content as a blank document. */
export function contentToDocument(content: string): { doc: V3Document; convertedFromV2: boolean; rawCount: number } {
  if (content.trim() === "") return { doc: emptyDocument(), convertedFromV2: false, rawCount: 0 };
  const parsed = parseDocument(content);
  if (parsed !== null) return { doc: parsed, convertedFromV2: false, rawCount: parsed.blocks.filter((b) => b.type === "raw").length };
  const { doc, rawCount } = v2BlocksToDocument(parseBlocks(content));
  return { doc, convertedFromV2: true, rawCount };
}

export function documentToStorage(doc: V3Document): string {
  return JSON.stringify(doc);
}

// ------------------------------------------------------------------
// Inline markers (04 §2.3): `*bold*`, `_italic_`, `` `code` ``,
// `[label](url)`. Order matches the renderers: links, code, bold,
// italic. Markers are applied to escaped text so they can never
// inject HTML; unmatched markers render literally.
// ------------------------------------------------------------------

export function escapeHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export function decodeEntities(text: string): string {
  return text
    .replace(/&nbsp;/g, " ")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#0?39;/g, "'")
    .replace(/&amp;/g, "&");
}

export function markersToHtml(text: string): string {
  let out = escapeHtml(text);
  out = out.replace(
    /\[([^\]]+)\]\((https?:\/\/[^)\s]+|\/[^)\s]*)\)/g,
    (_m, label: string, url: string) => `<a href="${escapeHtml(url)}">${label}</a>`,
  );
  out = out.replace(/`([^`]+)`/g, (_m, c: string) => `<code>${c}</code>`);
  out = out.replace(/\*([^*]+)\*/g, (_m, c: string) => `<strong>${c}</strong>`);
  out = out.replace(/_([^_]+)_/g, (_m, c: string) => `<em>${c}</em>`);
  return out;
}

/** Strip inline markers back to plain text (used for headings, which
 *  cannot carry formatting in v3). */
export function stripMarkers(text: string): string {
  return text
    .replace(/\[([^\]]+)\]\([^)\s]+\)/g, "$1")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\*([^*]+)\*/g, "$1")
    .replace(/_([^_]+)_/g, "$1");
}

/** Convert the inner HTML of a contentEditable block back to marker
 *  text. `<strong>`/`<b>` → `*…*`, `<em>`/`<i>` → `_…_`,
 *  `<code>` → `` `…` ``, `<a href>` → `[label](url)`, `<br>` → space,
 *  anything else is stripped to its text. Nested formatting survives
 *  (the conversion recurses into each element's inner HTML). */
export function htmlToMarkers(html: string): string {
  let out = html;
  out = out.replace(/<br\s*\/?>/gi, " ");
  // Block boundaries are word boundaries on BOTH sides of the tag:
  // the browser's Enter inside a contentEditable paragraph inserts
  // an opening <div> (not a closing one), so replacing only the
  // closer glued the two halves together ("works.Second") on commit.
  // The whitespace collapse below keeps a lone <p>…</p> exact.
  out = out.replace(/<\/?(p|div|li|h[1-6]|blockquote)[^>]*>/gi, " ");
  out = inlineHtmlToMarkers(out);
  return decodeEntities(out).replace(/\s+/g, " ").trim();
}

function inlineHtmlToMarkers(html: string): string {
  let out = html;
  out = out.replace(
    /<a\s[^>]*href="([^"]*)"[^>]*>([\s\S]*?)<\/a>/gi,
    (_m, href: string, inner: string) => `[${inlineHtmlToMarkers(inner)}](${href})`,
  );
  out = out.replace(/<(strong|b)>([\s\S]*?)<\/(strong|b)>/gi, (_m, _t, inner: string) => `*${inlineHtmlToMarkers(inner)}*`);
  out = out.replace(/<(em|i)>([\s\S]*?)<\/(em|i)>/gi, (_m, _t, inner: string) => `_${inlineHtmlToMarkers(inner)}_`);
  out = out.replace(/<code>([\s\S]*?)<\/code>/gi, (_m, inner: string) => `\`${inlineHtmlToMarkers(inner)}\``);
  return stripTags(out);
}

function stripTags(html: string): string {
  return html.replace(/<[^>]*>/g, "");
}

function stripParagraphTags(html: string): string {
  return html.replace(/<\/?p[^>]*>/gi, "");
}

// ------------------------------------------------------------------
// Block splitting — Enter in the editor (WordPress behaviour).
// ------------------------------------------------------------------

export interface SplitFocus {
  /** Id of the block to put the caret in after the split. */
  blockId: string;
  /** List item index to focus, when the caret lands in a list item. */
  itemIndex?: number;
}

export interface SplitBlockResult {
  doc: V3Document;
  focus: SplitFocus;
}

/**
 * Split a text block at the caret: the text before the caret stays in
 * the block, the text after it becomes a new block below, and the
 * caret moves into the new block. A heading tail becomes a paragraph
 * (headings are single-line, and a second H1 would fail validation);
 * a paragraph or quote tail keeps its type and attributes. Returns
 * null when the block is not a text block or is not found.
 */
export function splitBlockInDocument(
  doc: V3Document,
  id: string,
  before: string,
  after: string,
): SplitBlockResult | null {
  const idx = doc.blocks.findIndex((b) => b.id === id);
  if (idx < 0) return null;
  const target = doc.blocks[idx];
  if (target === undefined) return null;
  if (target.type !== "paragraph" && target.type !== "heading" && target.type !== "quote") return null;
  const tailType: DocBlockType = target.type === "heading" ? "paragraph" : target.type;
  const tail: DocBlock = {
    id: newDocBlockId(),
    type: tailType,
    // A heading tail is a fresh paragraph: its level must not ride
    // along (an unknown field on a paragraph fails validation).
    attrs: target.type === "heading" ? {} : { ...target.attrs },
    content: after,
  };
  const blocks = [...doc.blocks];
  blocks[idx] = {
    ...target,
    content: target.type === "heading" ? stripMarkers(before) : before,
  };
  blocks.splice(idx + 1, 0, tail);
  return { doc: { ...doc, blocks }, focus: { blockId: tail.id } };
}

export interface SplitListItemResult {
  doc: V3Document;
  focus: SplitFocus;
}

/**
 * Split a list item at the caret (Enter in a list item): the text
 * after the caret becomes a new item below. Enter on an empty item
 * leaves the list — the empty item is removed and a new empty
 * paragraph below takes the caret; when it was the only item, the
 * list block itself becomes that paragraph.
 */
export function splitListItemInDocument(
  doc: V3Document,
  id: string,
  index: number,
  before: string,
  after: string,
): SplitListItemResult | null {
  const idx = doc.blocks.findIndex((b) => b.id === id);
  if (idx < 0) return null;
  const target = doc.blocks[idx];
  if (target === undefined || target.type !== "list") return null;
  const items = [...((target.attrs.items as string[] | undefined) ?? [""])];
  if (index < 0 || index >= items.length) return null;
  if (before === "" && after === "") {
    items.splice(index, 1);
    if (items.length === 0) {
      const blocks = [...doc.blocks];
      blocks[idx] = { id: target.id, type: "paragraph", attrs: {}, content: "" };
      return { doc: { ...doc, blocks }, focus: { blockId: target.id } };
    }
    const tail = emptyParagraphBlock();
    const blocks = [...doc.blocks];
    blocks[idx] = { ...target, attrs: { ...target.attrs, items } };
    blocks.splice(idx + 1, 0, tail);
    return { doc: { ...doc, blocks }, focus: { blockId: tail.id } };
  }
  items[index] = before;
  items.splice(index + 1, 0, after);
  const blocks = [...doc.blocks];
  blocks[idx] = { ...target, attrs: { ...target.attrs, items } };
  return { doc: { ...doc, blocks }, focus: { blockId: target.id, itemIndex: index + 1 } };
}

// ------------------------------------------------------------------
// Counts + client-side validation (mirrors the server codes).
// ------------------------------------------------------------------

/** Plain text of the whole document, for word counts. */
export function plainTextOfDocument(doc: V3Document): string {
  const parts: string[] = [];
  for (const b of doc.blocks) {
    if (b.type === "list") {
      for (const item of (b.attrs.items as string[] | undefined) ?? []) parts.push(stripMarkers(item));
    } else if (b.type === "table") {
      for (const row of (b.attrs.rows as string[][] | undefined) ?? []) parts.push(...row);
    } else if (b.type === "raw") {
      continue;
    } else {
      parts.push(stripMarkers(b.content));
    }
    if (b.type === "image" && b.content) parts.push(b.content);
  }
  return parts.join(" ").replace(/\s+/g, " ").trim();
}

export function wordCountOfDocument(doc: V3Document, title = ""): number {
  const text = `${title} ${plainTextOfDocument(doc)}`.trim();
  return text === "" ? 0 : text.split(/\s+/).length;
}

/** Reading time in whole minutes at ~200 words per minute. */
export function readingTimeMinutes(doc: V3Document, title = ""): number {
  const words = wordCountOfDocument(doc, title);
  return words === 0 ? 0 : Math.max(1, Math.round(words / 200));
}

/** Client-side validation mirroring `wordless-cms::document`
 *  (same error codes). Returns human-readable problems naming the
 *  block id; empty means the server should accept it. This never
 *  replaces the server check. */
export function validateDocumentClient(doc: V3Document): string[] {
  const problems: string[] = [];
  const seen = new Set<string>();
  let h1Seen = false;
  doc.blocks.forEach((b, index) => {
    if (!/^[A-Za-z0-9_-]{1,40}$/.test(b.id)) {
      problems.push(`Block ${b.id}: id must be 1–40 characters of letters, numbers, _ or -.`);
    } else if (seen.has(b.id)) {
      problems.push(`Block ${b.id}: duplicate block id.`);
    }
    seen.add(b.id);
    if (b.content.length > 100_000) problems.push(`Block ${b.id}: content is over the 100,000-character limit.`);
    switch (b.type) {
      case "heading": {
        const level = b.attrs.level as number | undefined;
        if (level !== 1 && level !== 2 && level !== 3) problems.push(`Block ${b.id}: heading level must be 1, 2, or 3.`);
        if (b.content.trim() === "" || b.content.trim().length > 200) problems.push(`Block ${b.id}: a heading needs 1–200 characters.`);
        if (/[*_`[]/.test(b.content)) problems.push(`Block ${b.id}: headings cannot contain inline formatting markers.`);
        if (level === 1) {
          if (h1Seen || index !== 0) problems.push(`Block ${b.id}: there can be only one H1, as the first block.`);
          h1Seen = true;
        }
        break;
      }
      case "paragraph":
      case "quote": {
        const bad = /\[([^\]]+)\]\((javascript|data):/i.exec(b.content);
        if (bad) problems.push(`Block ${b.id}: link uses a forbidden scheme (${bad[2]}:).`);
        break;
      }
      case "image": {
        const mediaId = b.attrs.mediaId as number | undefined;
        if (typeof mediaId !== "number" || mediaId < 1) problems.push(`Block ${b.id}: image needs a media item.`);
        const alt = (b.attrs.alt as string | undefined) ?? "";
        if (alt === "" && b.attrs.decorative !== true) problems.push(`Block ${b.id}: image needs alt text, or mark it decorative.`);
        break;
      }
      case "gallery": {
        const ids = (b.attrs.mediaIds as number[] | undefined) ?? [];
        if (ids.length < 2) problems.push(`Block ${b.id}: a gallery needs at least 2 images.`);
        if (new Set(ids).size !== ids.length) problems.push(`Block ${b.id}: a gallery cannot repeat an image.`);
        break;
      }
      case "table": {
        const rows = (b.attrs.rows as string[][] | undefined) ?? [];
        const width = rows[0]?.length ?? 0;
        if (rows.some((r) => r.length !== width)) problems.push(`Block ${b.id}: every table row needs the same number of cells.`);
        break;
      }
      case "embed": {
        const provider = b.attrs.provider as string | undefined;
        const url = (b.attrs.url as string | undefined) ?? "";
        if (provider !== "youtube" && provider !== "vimeo" && provider !== "dailymotion") {
          problems.push(`Block ${b.id}: video must be YouTube, Vimeo, or Dailymotion.`);
        } else if (!url.startsWith("https://")) {
          problems.push(`Block ${b.id}: video URL must start with https://.`);
        }
        break;
      }
      case "list": {
        const items = (b.attrs.items as string[] | undefined) ?? [];
        if (items.length === 0) problems.push(`Block ${b.id}: a list needs at least one item.`);
        break;
      }
      case "code": {
        if (b.content === "") problems.push(`Block ${b.id}: a code block cannot be empty.`);
        break;
      }
      case "raw":
        break;
      default:
        problems.push(`Block ${b.id}: unknown block type “${b.type}”.`);
        break;
    }
  });
  return problems;
}

// ------------------------------------------------------------------
// Local draft backup (offline writing: the tab-close safety net).
// Every keystroke is mirrored to localStorage; the server autosave
// (every 10 s) is the source of truth once it lands. A local backup
// is only restored when the server has nothing newer.
// ------------------------------------------------------------------

export interface LocalDraft {
  title: string;
  slug: string;
  excerpt: string;
  doc: V3Document;
  savedAt: number;
}

export function localDraftKey(postId: number | null, type: "post" | "page"): string {
  return postId === null ? `wl-draft-new-${type}` : `wl-draft-${postId}`;
}

export function saveLocalDraft(key: string, draft: LocalDraft): void {
  try {
    window.localStorage.setItem(key, JSON.stringify(draft));
  } catch {
    // Private mode / full storage: the server autosave still covers it.
  }
}

export function loadLocalDraft(key: string): LocalDraft | null {
  try {
    const raw = window.localStorage.getItem(key);
    if (raw === null) return null;
    const parsed = JSON.parse(raw) as LocalDraft;
    if (!parsed || !parsed.doc || !Array.isArray(parsed.doc.blocks)) return null;
    return parsed;
  } catch {
    return null;
  }
}

export function clearLocalDraft(key: string): void {
  try {
    window.localStorage.removeItem(key);
  } catch {
    // Ignore.
  }
}
