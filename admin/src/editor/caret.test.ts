// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { focusEditable, splitEditableAtCaret } from "./caret";
import { htmlToMarkers } from "../lib/document";

/** Put the caret at `offset` inside `node` (a text node or element). */
function placeCaret(node: Node, offset: number): void {
  const range = document.createRange();
  range.setStart(node, offset);
  range.collapse(true);
  const sel = window.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(range);
}

function editable(html: string): HTMLElement {
  const el = document.createElement("p");
  el.contentEditable = "true";
  el.innerHTML = html;
  document.body.appendChild(el);
  return el;
}

afterEach(() => {
  document.body.innerHTML = "";
});

describe("splitEditableAtCaret (Enter in a contentEditable block)", () => {
  it("splits plain text at the caret", () => {
    const el = editable("Jjx hello world");
    placeCaret(el.firstChild as Node, 4); // after "Jjx "
    const split = splitEditableAtCaret(el);
    expect(split).not.toBeNull();
    expect(htmlToMarkers(split?.beforeHtml ?? "")).toBe("Jjx");
    expect(htmlToMarkers(split?.afterHtml ?? "")).toBe("hello world");
    expect(el.innerHTML).toBe("Jjx ");
  });

  it("splits inside bold without losing the formatting either side", () => {
    const el = editable("Hello <strong>bold world</strong> tail");
    const strong = el.querySelector("strong") as HTMLElement;
    placeCaret(strong.firstChild as Node, 4); // after "bold"
    const split = splitEditableAtCaret(el);
    expect(htmlToMarkers(split?.beforeHtml ?? "")).toBe("Hello *bold*");
    expect(htmlToMarkers(split?.afterHtml ?? "")).toBe("* world* tail");
  });

  it("returns an empty tail at the end and an empty head at the start", () => {
    const atEnd = editable("Jjx hello");
    placeCaret(atEnd, atEnd.childNodes.length);
    const endSplit = splitEditableAtCaret(atEnd);
    expect(htmlToMarkers(endSplit?.beforeHtml ?? "")).toBe("Jjx hello");
    expect(htmlToMarkers(endSplit?.afterHtml ?? "")).toBe("");

    const atStart = editable("Jjx hello");
    placeCaret(atStart.firstChild as Node, 0);
    const startSplit = splitEditableAtCaret(atStart);
    expect(htmlToMarkers(startSplit?.beforeHtml ?? "")).toBe("");
    expect(htmlToMarkers(startSplit?.afterHtml ?? "")).toBe("Jjx hello");
  });

  it("removes a selected range and splits at its start", () => {
    const el = editable("Jjx hello world");
    const text = el.firstChild as Node;
    const range = document.createRange();
    range.setStart(text, 4); // start of "hello"
    range.setEnd(text, 9); // end of "hello"
    const sel = window.getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
    const split = splitEditableAtCaret(el);
    expect(htmlToMarkers(split?.beforeHtml ?? "")).toBe("Jjx");
    expect(htmlToMarkers(split?.afterHtml ?? "")).toBe("world");
  });

  it("returns null with no selection inside the element", () => {
    const el = editable("Jjx hello");
    window.getSelection()?.removeAllRanges();
    expect(splitEditableAtCaret(el)).toBeNull();
    const other = editable("elsewhere");
    placeCaret(other.firstChild as Node, 2);
    expect(splitEditableAtCaret(el)).toBeNull();
  });
});

describe("focusEditable", () => {
  it("puts the caret at the start or the end", () => {
    const el = editable("Jjx hello");
    // jsdom does not move document.activeElement to a contentEditable
    // element, so only the selection is asserted here; real-browser
    // focus is covered by the headless-browser verification.
    focusEditable(el, "start");
    const sel = window.getSelection();
    expect(sel?.isCollapsed).toBe(true);
    // selectNodeContents + collapse puts the caret at the element
    // boundary: start is (el, 0), end is (el, childNodes.length).
    expect(sel?.anchorNode).toBe(el);
    expect(sel?.anchorOffset).toBe(0);
    focusEditable(el, "end");
    expect(sel?.isCollapsed).toBe(true);
    expect(sel?.anchorNode).toBe(el);
    expect(sel?.anchorOffset).toBe(el.childNodes.length);
  });
});
