import type { MenuItem, ReorderEntry } from "./types";

/**
 * Pure tree helpers for the menu builder (07 §9). The API returns a
 * nested tree (`children`); the builder edits that tree locally and
 * only sends the flat reorder payload to the server, so every helper
 * here is pure and unit-tested — no network, no DOM.
 */

export function cloneTree(items: MenuItem[]): MenuItem[] {
  return items.map((item) => ({
    ...item,
    visibility: { ...item.visibility },
    mega: item.mega === undefined ? undefined : { ...item.mega, featured: item.mega.featured === undefined ? undefined : { ...item.mega.featured } },
    children: item.children === undefined ? undefined : cloneTree(item.children),
  }));
}

/** Depth-first flatten, parent before children — the order the
    reorder payload (and the public site) reads the menu in. */
export function flattenMenu(items: MenuItem[]): MenuItem[] {
  const out: MenuItem[] = [];
  const walk = (list: MenuItem[]): void => {
    for (const item of list) {
      out.push(item);
      if (item.children !== undefined) walk(item.children);
    }
  };
  walk(items);
  return out;
}

/** Depth of each item id (top level = 0). */
export function depthMap(items: MenuItem[]): Map<number, number> {
  const map = new Map<number, number>();
  const walk = (list: MenuItem[], depth: number): void => {
    for (const item of list) {
      map.set(item.id, depth);
      if (item.children !== undefined) walk(item.children, depth + 1);
    }
  };
  walk(items, 0);
  return map;
}

/** The bulk reorder payload for the current tree (07 §8.3). */
export function buildReorder(items: MenuItem[]): ReorderEntry[] {
  return flattenMenu(items).map((item) => ({ id: item.id, parentId: item.parentId }));
}

type PathStep = { list: MenuItem[]; index: number };

/** Chain of (list, index) steps from the top level down to `id`. */
function findPath(items: MenuItem[], id: number): PathStep[] | null {
  const walk = (list: MenuItem[], trail: PathStep[]): PathStep[] | null => {
    for (let i = 0; i < list.length; i += 1) {
      const current = list[i];
      if (current === undefined) continue;
      const step: PathStep = { list, index: i };
      if (current.id === id) return [...trail, step];
      const children = current.children;
      if (children !== undefined) {
        const found = walk(children, [...trail, step]);
        if (found !== null) return found;
      }
    }
    return null;
  };
  return walk(items, []);
}

function withChildren(item: MenuItem): MenuItem[] {
  if (item.children === undefined) item.children = [];
  return item.children;
}

/** Move `id` one step up or down among its siblings. No-op at the ends. */
export function moveItem(items: MenuItem[], id: number, direction: "up" | "down"): MenuItem[] {
  const next = cloneTree(items);
  const path = findPath(next, id);
  if (path === null) return next;
  const step = path[path.length - 1];
  if (step === undefined) return next;
  const { list, index } = step;
  const target = direction === "up" ? index - 1 : index + 1;
  if (target < 0 || target >= list.length) return next;
  const [moved] = list.splice(index, 1);
  if (moved === undefined) return next;
  list.splice(target, 0, moved);
  return next;
}

/** Nest `id` under its previous sibling. No-op when it has none. */
export function indentItem(items: MenuItem[], id: number): MenuItem[] {
  const next = cloneTree(items);
  const path = findPath(next, id);
  if (path === null) return next;
  const step = path[path.length - 1];
  if (step === undefined) return next;
  const { list, index } = step;
  if (index === 0) return next;
  const [moved] = list.splice(index, 1);
  if (moved === undefined) return next;
  const newParent = list[index - 1];
  if (newParent === undefined) return next;
  moved.parentId = newParent.id;
  withChildren(newParent).push(moved);
  return next;
}

/** Lift `id` one level: it becomes the next sibling of its parent.
    A mega-menu item keeps its config but the server refuses a mega
    item under a parent, so outdenting is the only way a mega item
    moves — indenting a mega item is refused here too. No-op at the
    top level. */
export function outdentItem(items: MenuItem[], id: number): MenuItem[] {
  const next = cloneTree(items);
  const path = findPath(next, id);
  if (path === null || path.length < 2) return next;
  const step = path[path.length - 1];
  const parentStep = path[path.length - 2];
  if (step === undefined || parentStep === undefined) return next;
  const { list, index } = step;
  const parent = parentStep.list[parentStep.index];
  if (parent === undefined) return next;
  const [moved] = list.splice(index, 1);
  if (moved === undefined) return next;
  moved.parentId = parent.parentId;
  parentStep.list.splice(parentStep.index + 1, 0, moved);
  return next;
}

/** True when indenting `id` would put a mega-menu item under a parent. */
export function indentWouldBreakMega(items: MenuItem[], id: number): boolean {
  const flat = flattenMenu(items);
  const item = flat.find((i) => i.id === id);
  return item !== undefined && item.mega !== undefined && item.mega.enabled;
}

/**
 * Drag-and-drop move: drop `dragId` before / after / inside
 * `targetId`. Returns the original tree unchanged when the drop is
 * illegal — dropping into the dragged item's own subtree, or
 * nesting a mega-menu item under a parent (07 §6: mega is
 * top-level only).
 */
export function moveNodeTo(
  items: MenuItem[],
  dragId: number,
  targetId: number,
  where: "before" | "after" | "inside",
): MenuItem[] {
  if (dragId === targetId) return items;
  const next = cloneTree(items);
  const dragPath = findPath(next, dragId);
  if (dragPath === null) return items;
  const dragStep = dragPath[dragPath.length - 1];
  if (dragStep === undefined) return items;
  const [moved] = dragStep.list.splice(dragStep.index, 1);
  if (moved === undefined) return items;
  const targetPath = findPath(next, targetId);
  if (targetPath === null) return items;
  const targetStep = targetPath[targetPath.length - 1];
  if (targetStep === undefined) return items;
  const target = targetStep.list[targetStep.index];
  if (target === undefined) return items;
  if (where === "inside") {
    if (moved.mega !== undefined && moved.mega.enabled) return items;
    moved.parentId = target.id;
    withChildren(target).push(moved);
    return next;
  }
  let parentId = 0;
  const grandparentStep = targetPath[targetPath.length - 2];
  if (grandparentStep !== undefined) {
    const grandparent = grandparentStep.list[grandparentStep.index];
    if (grandparent !== undefined) parentId = grandparent.id;
  }
  moved.parentId = parentId;
  targetStep.list.splice(where === "before" ? targetStep.index : targetStep.index + 1, 0, moved);
  return next;
}

/** Apply a partial patch to one item, immutably. */
export function updateItem(items: MenuItem[], id: number, patch: Partial<MenuItem>): MenuItem[] {
  return items.map((item) => {
    if (item.id === id) return { ...item, ...patch };
    if (item.children !== undefined) return { ...item, children: updateItem(item.children, id, patch) };
    return item;
  });
}
