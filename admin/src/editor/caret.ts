/**
 * Caret helpers for Writer Studio's contentEditable blocks.
 *
 * The editor commits on blur and stores marker text, so the DOM is the
 * source of truth only while a block has focus. These helpers do the
 * two DOM operations the editor needs — split an editable at the caret
 * (Enter) and put the caret back after a re-render — using the
 * browser's own Range, which understands nested inline formatting
 * (`<strong>`, links) that a string split would mangle.
 */

/**
 * Split an editable element's HTML at the caret: everything from the
 * caret to the end of the element is extracted (a selected range is
 * removed with it, as if it had been deleted first) and returned as
 * HTML, and the element keeps only what was before the caret. Returns
 * null when there is no selection inside the element.
 */
export function splitEditableAtCaret(el: HTMLElement): { beforeHtml: string; afterHtml: string } | null {
  const sel = window.getSelection();
  if (!sel || sel.rangeCount === 0) return null;
  const range = sel.getRangeAt(0);
  if (!el.contains(range.startContainer)) return null;
  // A selected range is deleted first, exactly as typing would
  // replace it; the split then happens at the collapsed caret. (Without
  // this the selected text rode along into the new block.)
  // extractContents both deletes the selection and collapses the
  // range to its start; deleteFromDocument would do the same in a
  // browser but is not implemented in jsdom.
  if (!range.collapsed) range.extractContents();
  const tail = document.createRange();
  tail.setStart(range.startContainer, range.startOffset);
  tail.setEnd(el, el.childNodes.length);
  const frag = tail.extractContents();
  const holder = document.createElement("div");
  holder.appendChild(frag);
  return { beforeHtml: el.innerHTML, afterHtml: holder.innerHTML };
}

/** Focus an editable element and put the caret at its start or end. */
export function focusEditable(el: HTMLElement, at: "start" | "end"): void {
  el.focus();
  const range = document.createRange();
  range.selectNodeContents(el);
  range.collapse(at === "start");
  const sel = window.getSelection();
  if (!sel) return;
  sel.removeAllRanges();
  sel.addRange(range);
}
