import { describe, expect, it } from "vitest";
import type { MenuItem } from "./types";
import {
  buildReorder,
  depthMap,
  flattenMenu,
  indentItem,
  indentWouldBreakMega,
  moveItem,
  moveNodeTo,
  outdentItem,
  updateItem,
} from "./menuTree";

function item(id: number, title: string, parentId = 0, children?: MenuItem[]): MenuItem {
  return {
    id,
    menuId: 1,
    title,
    url: `/${title.toLowerCase()}`,
    type: "custom",
    objectId: 0,
    objectType: "",
    parentId,
    position: id,
    visibility: { kind: "all" },
    children,
  };
}

describe("menuTree", () => {
  it("flattens depth-first, parent before children", () => {
    const tree = [
      item(1, "Home"),
      item(2, "Shop", 0, [item(3, "Cart", 2), item(4, "Checkout", 2, [item(5, "Thanks", 4)])]),
    ];
    expect(flattenMenu(tree).map((i) => i.id)).toEqual([1, 2, 3, 4, 5]);
    expect(depthMap(tree).get(5)).toBe(2);
  });

  it("builds the reorder payload from the tree", () => {
    const tree = [item(2, "Shop", 0, [item(3, "Cart", 2)]), item(1, "Home")];
    expect(buildReorder(tree)).toEqual([
      { id: 2, parentId: 0 },
      { id: 3, parentId: 2 },
      { id: 1, parentId: 0 },
    ]);
  });

  it("moves an item up and down among its siblings", () => {
    const tree = [item(1, "A"), item(2, "B"), item(3, "C")];
    expect(moveItem(tree, 2, "up").map((i) => i.id)).toEqual([2, 1, 3]);
    expect(moveItem(tree, 2, "down").map((i) => i.id)).toEqual([1, 3, 2]);
    expect(moveItem(tree, 1, "up").map((i) => i.id)).toEqual([1, 2, 3]);
  });

  it("indents under the previous sibling and outdents back", () => {
    const tree = [item(1, "A"), item(2, "B"), item(3, "C")];
    const indented = indentItem(tree, 2);
    expect(indented[0]?.children?.map((i) => i.id)).toEqual([2]);
    expect(indented[0]?.children?.[0]?.parentId).toBe(1);
    expect(indented.map((i) => i.id)).toEqual([1, 3]);
    const outdented = outdentItem(indented, 2);
    expect(outdented.map((i) => i.id)).toEqual([1, 2, 3]);
    expect(outdented[1]?.parentId).toBe(0);
  });

  it("indent is a no-op for the first sibling", () => {
    const tree = [item(1, "A"), item(2, "B")];
    expect(indentItem(tree, 1)).toEqual(tree);
  });

  it("flags a mega item before indenting", () => {
    const mega = item(1, "Shop");
    mega.mega = { enabled: true, columns: 2 };
    expect(indentWouldBreakMega([mega, item(2, "B")], 1)).toBe(true);
    expect(indentWouldBreakMega([item(2, "B")], 2)).toBe(false);
  });

  it("updates one item without touching the rest", () => {
    const tree = [item(1, "A", 0, [item(2, "B", 1)])];
    const next = updateItem(tree, 2, { title: "Bee", visibility: { kind: "logged_in" } });
    expect(next[0]?.children?.[0]?.title).toBe("Bee");
    expect(next[0]?.children?.[0]?.visibility).toEqual({ kind: "logged_in" });
    expect(next[0]?.title).toBe("A");
    expect(tree[0]?.children?.[0]?.title).toBe("B");
  });

  it("drags an item before, after, and inside another", () => {
    const tree = [item(1, "A"), item(2, "B"), item(3, "C")];
    expect(moveNodeTo(tree, 3, 1, "before").map((i) => i.id)).toEqual([3, 1, 2]);
    expect(moveNodeTo(tree, 1, 3, "after").map((i) => i.id)).toEqual([2, 3, 1]);
    const inside = moveNodeTo(tree, 3, 1, "inside");
    expect(inside[0]?.children?.map((i) => i.id)).toEqual([3]);
    expect(inside[0]?.children?.[0]?.parentId).toBe(1);
  });

  it("refuses a drop into the dragged item's own subtree", () => {
    const tree = [item(1, "A", 0, [item(2, "B", 1)])];
    expect(moveNodeTo(tree, 1, 2, "inside")).toEqual(tree);
  });

  it("refuses nesting a mega item under a parent", () => {
    const mega = item(1, "Shop");
    mega.mega = { enabled: true, columns: 2 };
    const tree = [mega, item(2, "Home")];
    expect(moveNodeTo(tree, 1, 2, "inside")).toEqual(tree);
  });
});
