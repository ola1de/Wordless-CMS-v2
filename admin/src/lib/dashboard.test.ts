/**
 * Unit tests for the dashboard registry, role defaults, layout
 * persistence and urgency sort (docs/v3/08-dashboard-contract.md).
 * Pure logic — no network, no DOM. Storage is an in-memory fake.
 */
import { describe, expect, it } from "vitest";
import {
  addWidget,
  addableWidgets,
  attentionItems,
  defaultLayout,
  emptyDashboardData,
  loadLayout,
  moveWidget,
  quickActions,
  removeWidget,
  roleDefaultWidgets,
  saveLayout,
  visibleWidgets,
  widgetAllowed,
  widgetById,
  type DashboardData,
  type DashboardLayout,
  type LayoutStorage,
} from "./dashboard";

function memoryStorage(initial: Record<string, string> = {}): LayoutStorage & { store: Map<string, string> } {
  const store = new Map<string, string>(Object.entries(initial));
  return {
    store,
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => { store.set(k, v); },
    removeItem: (k: string) => { store.delete(k); },
  };
}

const NO_PLUGINS = { edu: false, market: false, socio: false };
const ALL_PLUGINS = { edu: true, market: true, socio: true };

describe("role defaults (contract §7.1)", () => {
  it("admin sees everything; editor sees content, not shop or school", () => {
    const admin = roleDefaultWidgets("administrator");
    expect(admin).toContain("orders");
    expect(admin).toContain("enrolments-exams");
    expect(admin).toContain("analytics");
    const editor = roleDefaultWidgets("editor");
    expect(editor).toContain("content-queue");
    expect(editor).toContain("comments");
    expect(editor).not.toContain("orders");
    expect(editor).not.toContain("enrolments-exams");
    expect(editor).not.toContain("analytics");
  });

  it("teacher sees Edu, not the shop", () => {
    const teacher = roleDefaultWidgets("teacher");
    expect(teacher).toContain("enrolments-exams");
    expect(teacher).not.toContain("orders");
    expect(teacher).not.toContain("analytics");
    expect(teacher).not.toContain("comments");
  });

  it("shop manager sees Market, not Edu", () => {
    const shop = roleDefaultWidgets("shop-manager");
    expect(shop).toContain("orders");
    expect(shop).toContain("mail-failures");
    expect(shop).not.toContain("enrolments-exams");
    expect(shop).not.toContain("site-health");
  });

  it("subscriber gets the smallest dashboard", () => {
    expect(roleDefaultWidgets("subscriber")).toEqual(["recent-posts", "recent-activity"]);
  });

  it("every default widget exists in the registry and allows its role", () => {
    for (const role of ["administrator", "editor", "author", "contributor", "subscriber", "teacher", "shop-manager", "student"] as const) {
      for (const id of roleDefaultWidgets(role)) {
        const def = widgetById(id);
        expect(def, `${role} default ${id} must be a registered widget`).toBeDefined();
        expect(def?.roles).toContain(role);
      }
    }
  });
});

describe("plugin gating (contract §2.1)", () => {
  it("orders is hidden while Market is inactive, visible when active", () => {
    const orders = widgetById("orders")!;
    expect(widgetAllowed(orders, "administrator", NO_PLUGINS)).toBe(false);
    expect(widgetAllowed(orders, "administrator", ALL_PLUGINS)).toBe(true);
  });

  it("enrolments-exams is hidden while Edu is inactive", () => {
    const edu = widgetById("enrolments-exams")!;
    expect(widgetAllowed(edu, "teacher", NO_PLUGINS)).toBe(false);
    expect(widgetAllowed(edu, "teacher", ALL_PLUGINS)).toBe(true);
  });

  it("community is hidden while Socio is inactive, visible when active", () => {
    const community = widgetById("community")!;
    expect(widgetAllowed(community, "administrator", NO_PLUGINS)).toBe(false);
    expect(widgetAllowed(community, "administrator", ALL_PLUGINS)).toBe(true);
    expect(roleDefaultWidgets("administrator")).toContain("community");
    expect(roleDefaultWidgets("editor")).not.toContain("community");
  });

  it("core widgets need no plugin", () => {
    expect(widgetAllowed(widgetById("content-queue")!, "editor", NO_PLUGINS)).toBe(true);
  });
});

describe("layout persistence (contract §6)", () => {
  it("round-trips a rearranged layout for one user and not another", () => {
    const storage = memoryStorage();
    const layout: DashboardLayout = { version: 1, columns: 3, order: ["recent-posts", "content-queue", "quick-actions"], hidden: ["comments"] };
    expect(saveLayout(7, layout, storage)).toBe(true);
    const loaded = loadLayout(7, "editor", NO_PLUGINS, storage);
    // The saved order is kept first; role-default widgets that are in
    // neither order nor hidden are appended (contract §6).
    expect(loaded.order).toEqual(["recent-posts", "content-queue", "quick-actions", "next-actions", "site-health", "recent-activity"]);
    expect(loaded.columns).toBe(3);
    expect(loaded.hidden).toEqual(["comments"]);
    // Another user gets the role default, not user 7's layout.
    expect(loadLayout(8, "editor", NO_PLUGINS, storage).order).toEqual(roleDefaultWidgets("editor"));
  });

  it("a rearranged layout survives a reload: order is exactly what was saved", () => {
    const storage = memoryStorage();
    const moved = moveWidget(defaultLayout("editor"), "content-queue", -1);
    expect(moved.order[0]).toBe("content-queue");
    saveLayout(3, moved, storage);
    expect(loadLayout(3, "editor", NO_PLUGINS, storage).order).toEqual(moved.order);
  });

  it("corrupt stored JSON falls back to the role default", () => {
    const storage = memoryStorage({ "wl_dashboard_layout:5": "{not json" });
    expect(loadLayout(5, "editor", NO_PLUGINS, storage).order).toEqual(roleDefaultWidgets("editor"));
  });

  it("unknown widget ids are dropped, role-forbidden widgets are dropped", () => {
    const storage = memoryStorage({
      "wl_dashboard_layout:5": JSON.stringify({ version: 1, columns: 2, order: ["content-queue", "made-up-widget", "orders"], hidden: [] }),
    });
    const loaded = loadLayout(5, "editor", NO_PLUGINS, storage);
    expect(loaded.order).not.toContain("made-up-widget");
    expect(loaded.order).not.toContain("orders");
    expect(loaded.order).toContain("content-queue");
  });

  it("a plugin widget returns to the layout when its plugin activates", () => {
    const storage = memoryStorage();
    saveLayout(9, defaultLayout("administrator"), storage);
    // Market inactive: orders drops out of the loaded layout.
    const before = loadLayout(9, "administrator", NO_PLUGINS, storage);
    expect(before.order).not.toContain("orders");
    // Market activates: the role-default widget is appended, the user's
    // arrangement otherwise intact.
    const after = loadLayout(9, "administrator", ALL_PLUGINS, storage);
    expect(after.order).toContain("orders");
    expect(after.order[0]).toBe("next-actions");
  });

  it("columns outside 1-4 fall back to 2", () => {
    const storage = memoryStorage({
      "wl_dashboard_layout:5": JSON.stringify({ version: 1, columns: 9, order: ["recent-posts"], hidden: [] }),
    });
    expect(loadLayout(5, "editor", NO_PLUGINS, storage).columns).toBe(2);
  });

  it("remove + add round-trips through hidden", () => {
    let layout = defaultLayout("editor");
    layout = removeWidget(layout, "comments");
    expect(layout.order).not.toContain("comments");
    expect(layout.hidden).toContain("comments");
    layout = addWidget(layout, "comments");
    expect(layout.order).toContain("comments");
    expect(layout.hidden).not.toContain("comments");
  });

  it("moveWidget does nothing at the ends", () => {
    const layout = defaultLayout("editor");
    expect(moveWidget(layout, layout.order[0]!, -1)).toEqual(layout);
    expect(moveWidget(layout, layout.order[layout.order.length - 1]!, 1)).toEqual(layout);
  });
});

describe("conditional widgets (contract §4.2)", () => {
  it("mail-failures hides at zero waiting mail, shows above zero", () => {
    const layout = defaultLayout("administrator");
    expect(visibleWidgets(layout, "administrator", NO_PLUGINS, 0)).not.toContain("mail-failures");
    expect(visibleWidgets(layout, "administrator", NO_PLUGINS, 2)).toContain("mail-failures");
  });

  it("addable widgets exclude what is already visible and what the role may not see", () => {
    const layout = removeWidget(defaultLayout("editor"), "recent-activity");
    const addable = addableWidgets(layout, "editor", NO_PLUGINS).map((w) => w.id);
    expect(addable).toContain("recent-activity");
    expect(addable).not.toContain("content-queue");
    expect(addable).not.toContain("orders");
    expect(addable).not.toContain("enrolments-exams");
  });
});

describe("urgency sort (contract §5)", () => {
  function data(patch: Partial<DashboardData>): DashboardData {
    return { ...emptyDashboardData(), ...patch };
  }

  it("critical health outranks warnings; warnings outrank drafts", () => {
    const items = attentionItems(data({
      health: [{ name: "x", status: "critical", message: "bad" }],
      pendingCommentTotal: 4,
      draftTotal: 9,
    }));
    expect(items.map((i) => i.id)).toEqual(["health", "comments", "drafts"]);
  });

  it("inside one severity the larger count comes first", () => {
    const items = attentionItems(data({ pendingCommentTotal: 2, pendingApprovals: 5 }));
    expect(items.map((i) => i.id)).toEqual(["approvals", "comments"]);
  });

  it("failed mail is critical; queued mail is a warning", () => {
    const items = attentionItems(data({ mailFailed: 1, mailQueued: 3, pendingApprovals: 1 }));
    expect(items[0]?.id).toBe("mail-failed");
    expect(items.map((i) => i.id)).toContain("mail-queued");
  });

  it("caps at five items and shows nothing on a fresh site", () => {
    const full = attentionItems(data({
      health: [{ name: "x", status: "critical", message: "bad" }],
      mailFailed: 1, pendingApprovals: 2, pendingCommentTotal: 3,
      mailQueued: 4, pendingOrderTotal: 5, gradingQueue: 6, draftTotal: 7,
    }));
    expect(full).toHaveLength(5);
    expect(full[0]?.severity).toBe("critical");
    expect(attentionItems(data({}))).toEqual([]);
  });
});

describe("quick actions (contract §2.2)", () => {
  it("editor gets Write but not Add product without Market; admin gets newsletter", () => {
    expect(quickActions("editor", NO_PLUGINS).map((a) => a.id)).toEqual(["write", "view-site"]);
    expect(quickActions("editor", ALL_PLUGINS).map((a) => a.id)).toEqual(["write", "product", "exam", "view-site"]);
    expect(quickActions("administrator", ALL_PLUGINS).map((a) => a.id)).toEqual(["write", "product", "exam", "newsletter", "view-site"]);
  });

  it("subscriber only gets View site", () => {
    expect(quickActions("subscriber", ALL_PLUGINS).map((a) => a.id)).toEqual(["view-site"]);
  });

  it("teacher gets Write and Add exam with Edu, never Add product", () => {
    const ids = quickActions("teacher", ALL_PLUGINS).map((a) => a.id);
    expect(ids).toContain("write");
    expect(ids).toContain("exam");
    expect(ids).not.toContain("product");
  });
});
