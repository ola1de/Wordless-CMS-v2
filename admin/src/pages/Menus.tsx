/**
 * Menus (07-menu-contract §9) — the advanced menu builder.
 *
 * Drag-and-drop (plus keyboard) reordering and nesting to any depth,
 * items from pages, posts, categories, products, courses, plugin
 * pages and custom links, per-location assignment with a live
 * preview of which menu is where, mega-menu panels, and per-item
 * visibility (everyone / signed-in / signed-out / one role).
 *
 * The tree is edited locally and saved with one bulk reorder call
 * (PUT /api/menus/:id/items/reorder); item settings save through
 * PUT /api/menus/:id/items/:itemId. Nothing here touches the public
 * site directly — the public site renders from the same API.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type {
  ExtensionRecord,
  KnownLocation,
  Menu,
  MenuItem,
  MenuVisibility,
  PostList,
  ProductList,
  SchoolCourseList,
  TermList,
} from "../lib/types";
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
} from "../lib/menuTree";
import { Alert, Button, Card, EmptyState, Input, Select, Skeleton, Tabs, Toggle } from "../components/elements";

const ROLES = ["administrator", "editor", "author", "contributor", "subscriber", "teacher"] as const;

const VISIBILITY_LABELS: Record<MenuVisibility["kind"], string> = {
  all: "Everyone",
  logged_in: "Signed-in only",
  logged_out: "Signed-out only",
  role: "One role",
};

function visibilityHint(v: MenuVisibility): string {
  switch (v.kind) {
    case "all":
      return "Everyone sees this item.";
    case "logged_in":
      return "Only visitors who are signed in see this item.";
    case "logged_out":
      return "Only visitors who are signed out see this item.";
    case "role":
      return `Only visitors signed in as ${v.role} see this item.`;
  }
}

/** First-party plugin pages (07 §4). Third-party plugins add their
    own root page below, from the extensions list. */
const PLUGIN_PAGES: { plugin: string; label: string; path: string }[] = [
  { plugin: "edu", label: "School home", path: "/school" },
  { plugin: "edu", label: "Courses", path: "/school/courses" },
  { plugin: "edu", label: "Exams", path: "/school/exams" },
  { plugin: "market", label: "Shop", path: "/shop" },
  { plugin: "market", label: "Cart", path: "/shop/cart" },
  { plugin: "market", label: "Checkout", path: "/shop/checkout" },
  { plugin: "socio", label: "Members", path: "/members" },
  { plugin: "socio", label: "Groups", path: "/groups" },
  { plugin: "socio", label: "Activity", path: "/activity" },
];

/** Where "View site" points for each location. */
function locationPreviewUrl(key: string): string {
  if (key === "edu:school") return "/school";
  if (key === "market:shop") return "/shop";
  if (key === "socio:community") return "/members";
  return "/";
}

type AddTab = "pages" | "posts" | "categories" | "products" | "courses" | "plugins" | "custom";

const ADD_TABS: { id: AddTab; label: string }[] = [
  { id: "pages", label: "Pages" },
  { id: "posts", label: "Posts" },
  { id: "categories", label: "Categories" },
  { id: "products", label: "Products" },
  { id: "courses", label: "Courses" },
  { id: "plugins", label: "Plugin pages" },
  { id: "custom", label: "Custom link" },
];

type SaveState = "idle" | "saving" | "saved" | "error";

interface EditorDraft {
  title: string;
  url: string;
  visibilityKind: MenuVisibility["kind"];
  role: string;
  megaEnabled: boolean;
  megaColumns: number;
  featuredKind: "post" | "product" | "course";
  featuredId: number | null;
}

interface PickerEntry {
  id: number;
  title: string;
}

export function MenusPage(): React.ReactElement {
  const [menus, setMenus] = useState<Menu[] | null>(null);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [items, setItems] = useState<MenuItem[] | null>(null);
  const [knownLocations, setKnownLocations] = useState<KnownLocation[]>([]);
  const [extensions, setExtensions] = useState<ExtensionRecord[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [newMenuName, setNewMenuName] = useState("");
  const [confirmDeleteMenu, setConfirmDeleteMenu] = useState(false);
  const [saveState, setSaveState] = useState<SaveState>("idle");
  const [addTab, setAddTab] = useState<AddTab>("pages");
  const [customTitle, setCustomTitle] = useState("");
  const [customUrl, setCustomUrl] = useState("");
  const [dragId, setDragId] = useState<number | null>(null);
  const [dropTarget, setDropTarget] = useState<{ id: number; where: "before" | "after" | "inside" } | null>(null);
  const [editingId, setEditingId] = useState<number | null>(null);
  const [draft, setDraft] = useState<EditorDraft | null>(null);
  const [pages, setPages] = useState<PickerEntry[] | null>(null);
  const [posts, setPosts] = useState<PickerEntry[] | null>(null);
  const [categories, setCategories] = useState<PickerEntry[] | null>(null);
  const [products, setProducts] = useState<PickerEntry[] | null>(null);
  const [courses, setCourses] = useState<PickerEntry[] | null>(null);

  const loadMenus = useCallback(async () => {
    try {
      const [m, locs, exts] = await Promise.all([
        api.get<Menu[]>("/api/menus"),
        api.get<KnownLocation[]>("/api/menus/known-locations"),
        api.listExtensions(),
      ]);
      setMenus(m);
      setKnownLocations(locs);
      setExtensions(exts);
      if (m.length > 0 && selectedId === null) setSelectedId(m[0]?.id ?? null);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load menus.");
    }
  }, [selectedId]);

  useEffect(() => {
    void loadMenus();
  }, [loadMenus]);

  const loadItems = useCallback(async (menuId: number) => {
    try {
      setItems(await api.get<MenuItem[]>(`/api/menus/${menuId}/items`));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load menu items.");
    }
  }, []);

  useEffect(() => {
    if (selectedId === null) {
      setItems(null);
      return;
    }
    setEditingId(null);
    setDraft(null);
    void loadItems(selectedId);
  }, [selectedId, loadItems]);

  const loadAddSource = useCallback(
    async (tab: AddTab) => {
      try {
        if (tab === "pages" && pages === null) {
          const list = await api.get<PostList>("/api/posts?type=page&per_page=100");
          setPages(list.posts.map((p) => ({ id: p.id, title: p.title })));
        } else if (tab === "posts" && posts === null) {
          const list = await api.get<PostList>("/api/posts?type=post&per_page=100");
          setPosts(list.posts.map((p) => ({ id: p.id, title: p.title })));
        } else if (tab === "categories" && categories === null) {
          const list: TermList = await api.listTerms("category");
          setCategories(list.terms.map((t) => ({ id: t.id, title: t.name })));
        } else if (tab === "products" && products === null) {
          const list: ProductList = await api.listProducts(1);
          setProducts(list.products.map((p) => ({ id: p.id, title: p.name })));
        } else if (tab === "courses" && courses === null) {
          const list = await api.get<SchoolCourseList>("/api/school/courses?page=1&per_page=20");
          setCourses(list.items.map((c) => ({ id: c.id, title: c.title })));
        }
      } catch (err) {
        setError(err instanceof Error ? err.message : "Failed to load that list.");
      }
    },
    [pages, posts, categories, products, courses],
  );

  useEffect(() => {
    void loadAddSource(addTab);
  }, [addTab, loadAddSource]);

  const selected = menus?.find((m) => m.id === selectedId) ?? null;
  const flatItems = items === null ? [] : flattenMenu(items);
  const depths = items === null ? new Map<number, number>() : depthMap(items);
  const editingItem = editingId === null ? null : flatItems.find((i) => i.id === editingId) ?? null;

  const openEditor = (item: MenuItem): void => {
    setEditingId(item.id);
    const featured = item.mega?.featured;
    setDraft({
      title: item.title,
      url: item.url,
      visibilityKind: item.visibility.kind,
      role: item.visibility.kind === "role" ? item.visibility.role : "subscriber",
      megaEnabled: item.mega?.enabled ?? false,
      megaColumns: item.mega?.columns ?? 2,
      featuredKind: featured?.kind ?? "post",
      featuredId: featured?.objectId ?? null,
    });
  };

  /** Save a restructured tree (reorder / nest / move) in one call. */
  const saveTree = async (next: MenuItem[]): Promise<void> => {
    if (selectedId === null) return;
    setItems(next);
    setSaveState("saving");
    try {
      const saved = await api.put<MenuItem[]>(`/api/menus/${selectedId}/items/reorder`, {
        items: buildReorder(next),
      });
      setItems(saved);
      setSaveState("saved");
    } catch (err) {
      setSaveState("error");
      setError(err instanceof Error ? err.message : "Could not save the new order — the menu was reloaded.");
      await loadItems(selectedId);
    }
  };

  const applyTreeChange = (next: MenuItem[], refusedNote?: string): void => {
    if (next === items) {
      if (refusedNote !== undefined) setNotice(refusedNote);
      return;
    }
    void saveTree(next);
  };

  const createMenu = async (): Promise<void> => {
    setError(null);
    try {
      const menu = await api.post<Menu>("/api/menus", { name: newMenuName.trim() });
      setNotice(`Menu “${menu.name}” created.`);
      setNewMenuName("");
      await loadMenus();
      setSelectedId(menu.id);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Create failed.");
    }
  };

  const deleteMenu = async (): Promise<void> => {
    if (selectedId === null) return;
    try {
      await api.del(`/api/menus/${selectedId}`);
      setNotice(`Menu “${selected?.name ?? selectedId}” deleted.`);
      setConfirmDeleteMenu(false);
      setSelectedId(null);
      await loadMenus();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Delete failed.");
    }
  };

  const addItem = async (input: {
    title: string;
    type: string;
    url?: string;
    objectId?: number;
    object?: string;
  }): Promise<void> => {
    if (selectedId === null) return;
    setError(null);
    try {
      await api.post<MenuItem>(`/api/menus/${selectedId}/items`, input);
      setNotice(`“${input.title}” added to ${selected?.name ?? "the menu"}.`);
      setCustomTitle("");
      setCustomUrl("");
      await loadItems(selectedId);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Add item failed.");
    }
  };

  const removeItem = async (itemId: number): Promise<void> => {
    if (selectedId === null) return;
    try {
      await api.del(`/api/menus/${selectedId}/items/${itemId}`);
      if (editingId === itemId) {
        setEditingId(null);
        setDraft(null);
      }
      await loadItems(selectedId);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Remove failed.");
    }
  };

  const saveItemSettings = async (): Promise<void> => {
    if (selectedId === null || editingItem === null || draft === null) return;
    setError(null);
    const visibility: MenuVisibility =
      draft.visibilityKind === "role" ? { kind: "role", role: draft.role } : { kind: draft.visibilityKind };
    const isTopLevel = (depths.get(editingItem.id) ?? 0) === 0;
    try {
      const saved = await api.put<MenuItem>(`/api/menus/${selectedId}/items/${editingItem.id}`, {
        title: draft.title.trim(),
        url: draft.url.trim(),
        visibility,
        mega:
          isTopLevel && draft.megaEnabled
            ? {
                enabled: true,
                columns: draft.megaColumns,
                featured:
                  draft.featuredId === null
                    ? undefined
                    : { kind: draft.featuredKind, objectId: draft.featuredId },
              }
            : null,
      });
      // Patch only the edited fields: the single-item payload carries
      // no children, so spreading it would wipe this item's subtree.
      setItems((prev) =>
        prev === null
          ? prev
          : updateItem(prev, saved.id, {
              title: saved.title,
              url: saved.url,
              visibility: saved.visibility,
              mega: saved.mega,
            }),
      );
      setNotice(`“${saved.title}” updated.`);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Save failed.");
    }
  };

  const setLocationMenu = async (locationKey: string, menuId: number | null): Promise<void> => {
    setError(null);
    try {
      await api.post<Record<string, number>>("/api/menus/locations", {
        location: locationKey,
        menuId,
      });
      setKnownLocations(await api.get<KnownLocation[]>("/api/menus/known-locations"));
      setNotice(
        menuId === null
          ? `Location “${locationKey}” cleared.`
          : `“${menus?.find((m) => m.id === menuId)?.name ?? menuId}” is now live at “${locationKey}”.`,
      );
    } catch (err) {
      setError(err instanceof Error ? err.message : "Assign failed.");
    }
  };

  const dropZone = (e: React.DragEvent, id: number): "before" | "after" | "inside" => {
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const y = (e.clientY - rect.top) / rect.height;
    if (y < 0.25) return "before";
    if (y > 0.75) return "after";
    return "inside";
  };

  const keyboardMove = (item: MenuItem, key: string): boolean => {
    if (items === null) return false;
    if (key === "ArrowUp") {
      applyTreeChange(moveItem(items, item.id, "up"));
      return true;
    }
    if (key === "ArrowDown") {
      applyTreeChange(moveItem(items, item.id, "down"));
      return true;
    }
    if (key === "ArrowRight") {
      applyTreeChange(
        indentItem(items, item.id),
        "That move isn't allowed — a mega-menu item stays at the top level.",
      );
      return true;
    }
    if (key === "ArrowLeft") {
      applyTreeChange(outdentItem(items, item.id));
      return true;
    }
    return false;
  };

  const renderRows = (list: MenuItem[]): React.ReactElement[] =>
    list.map((item) => {
      const depth = depths.get(item.id) ?? 0;
      const isTopLevel = depth === 0;
      const isEditing = editingId === item.id;
      const dropClass = dropTarget?.id === item.id ? ` menu-drop-${dropTarget.where}` : "";
      const visibilityNote = item.visibility.kind === "all" ? null : VISIBILITY_LABELS[item.visibility.kind];
      return (
        <li
          key={item.id}
          className={`menu-item${isEditing ? " menu-item-editing" : ""}${dropClass}`}
          style={{ marginLeft: depth * 20 }}
          draggable
          onKeyDown={(e) => {
            if (e.altKey && keyboardMove(item, e.key)) e.preventDefault();
          }}
          onDragStart={(e) => {
            e.dataTransfer.setData("text/plain", String(item.id));
            setDragId(item.id);
          }}
          onDragOver={(e) => {
            e.preventDefault();
            if (dragId !== null && dragId !== item.id) {
              setDropTarget({ id: item.id, where: dropZone(e, item.id) });
            }
          }}
          onDragLeave={() => {
            if (dropTarget?.id === item.id) setDropTarget(null);
          }}
          onDrop={(e) => {
            e.preventDefault();
            const from = dragId ?? Number(e.dataTransfer.getData("text/plain"));
            const where = dropTarget?.id === item.id ? dropTarget.where : dropZone(e, item.id);
            setDragId(null);
            setDropTarget(null);
            if (items !== null && from !== item.id) {
              applyTreeChange(
                moveNodeTo(items, from, item.id, where),
                "That move isn't allowed — a mega-menu item stays at the top level.",
              );
            }
          }}
          onDragEnd={() => {
            setDragId(null);
            setDropTarget(null);
          }}
        >
          <div className="menu-item-row">
            <span className="menu-drag-handle" aria-hidden="true" title="Drag to move">
              ⠿
            </span>
            <button
              type="button"
              className="menu-item-title"
              onClick={() => openEditor(item)}
              aria-label={`Edit ${item.title}`}
            >
              {item.title}
            </button>
            <span className="muted menu-item-meta">
              {item.type}
              {visibilityNote !== null ? ` · ${visibilityNote}` : ""}
              {item.mega?.enabled === true ? " · Mega menu" : ""}
            </span>
            <span className="menu-item-url muted">{item.url}</span>
            <span className="menu-item-actions">
              <Button size="small" aria-label={`Move ${item.title} up`} onClick={() => items !== null && applyTreeChange(moveItem(items, item.id, "up"))}>
                ↑
              </Button>
              <Button size="small" aria-label={`Move ${item.title} down`} onClick={() => items !== null && applyTreeChange(moveItem(items, item.id, "down"))}>
                ↓
              </Button>
              <Button
                size="small"
                aria-label={`Nest ${item.title} under the item above it`}
                disabled={indentWouldBreakMega(items ?? [], item.id)}
                onClick={() =>
                  items !== null &&
                  applyTreeChange(
                    indentItem(items, item.id),
                    "That move isn't allowed — a mega-menu item stays at the top level.",
                  )
                }
              >
                →
              </Button>
              <Button
                size="small"
                aria-label={`Lift ${item.title} one level up`}
                disabled={isTopLevel}
                onClick={() => items !== null && applyTreeChange(outdentItem(items, item.id))}
              >
                ←
              </Button>
              <Button size="small" variant="danger" icon="trash" aria-label={`Remove ${item.title}`} onClick={() => void removeItem(item.id)}>
                Remove
              </Button>
            </span>
          </div>
          {item.children !== undefined && item.children.length > 0 ? (
            <ul className="menu-list">{renderRows(item.children)}</ul>
          ) : null}
        </li>
      );
    });

  const featuredOptions =
    draft === null
      ? []
      : draft.featuredKind === "post"
        ? (posts ?? [])
        : draft.featuredKind === "product"
          ? (products ?? [])
          : (courses ?? []);

  const activeExtensions = extensions.filter((e) => ["active", "loaded", "enabled"].includes(e.status.toLowerCase()));
  const pluginPages = [
    ...PLUGIN_PAGES,
    ...activeExtensions
      .filter((e) => !PLUGIN_PAGES.some((p) => p.plugin === e.slug))
      .map((e) => ({ plugin: e.slug, label: `${e.name} home`, path: `/${e.slug}` })),
  ];
  const mobileLocation = knownLocations.find((l) => l.key === "mobile");
  const mobileMenuName =
    mobileLocation?.menuName ?? knownLocations.find((l) => l.key === "header")?.menuName ?? null;

  const pickerList: PickerEntry[] | null =
    addTab === "pages"
      ? pages
      : addTab === "posts"
        ? posts
        : addTab === "categories"
          ? categories
          : addTab === "products"
            ? products
            : addTab === "courses"
              ? courses
              : null;
  const pickerType: "page" | "post" | "term" | "product" | "course" =
    addTab === "pages"
      ? "page"
      : addTab === "posts"
        ? "post"
        : addTab === "categories"
          ? "term"
          : addTab === "products"
            ? "product"
            : "course";

  return (
    <div>
      {error !== null ? <Alert tone="err" title="Menus" onDismiss={() => setError(null)}>{error}</Alert> : null}
      {notice !== null ? <Alert tone="ok" onDismiss={() => setNotice(null)}>{notice}</Alert> : null}

      <Card title="Create a menu">
        <div className="form-grid">
          <Input label="Menu name" id="menu-name" value={newMenuName} onChange={(e) => setNewMenuName(e.target.value)} />
        </div>
        <Button variant="primary" icon="plus" disabled={newMenuName.trim() === ""} onClick={() => void createMenu()}>
          Create menu
        </Button>
      </Card>

      {menus === null ? (
        <Skeleton height={160} label="Loading menus" />
      ) : menus.length === 0 ? (
        <EmptyState icon="menus" title="No menus yet" description="Create one above." />
      ) : (
        <>
          <div className="toolbar">
            <Select
              label="Menu"
              value={String(selectedId ?? "")}
              onChange={(e) => setSelectedId(Number(e.target.value))}
              aria-label="Select menu"
            >
              {menus.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.name}
                </option>
              ))}
            </Select>
            <span className="muted">
              {saveState === "saving"
                ? "Saving…"
                : saveState === "saved"
                  ? "Saved."
                  : saveState === "error"
                    ? "Couldn't save — the menu was reloaded."
                    : ""}
            </span>
            {confirmDeleteMenu ? (
              <span>
                <Button size="small" variant="danger" onClick={() => void deleteMenu()}>
                  Confirm delete “{selected?.name}”
                </Button>{" "}
                <Button size="small" onClick={() => setConfirmDeleteMenu(false)}>
                  Keep it
                </Button>
              </span>
            ) : (
              <Button size="small" variant="danger" icon="trash" onClick={() => setConfirmDeleteMenu(true)}>
                Delete menu
              </Button>
            )}
          </div>

          <Card
            title={`Items — ${selected?.name ?? ""}`}
            sub="Drag items to reorder or nest them (drop in the middle of a row to nest under it). Keyboard: focus a row, then Alt + ↑ / ↓ to move, Alt + → to nest, Alt + ← to lift. Tap an item's title to edit it."
          >
            {items === null ? (
              <Skeleton height={120} label="Loading menu items" />
            ) : items.length === 0 ? (
              <EmptyState
                icon="menus"
                title="No items in this menu yet"
                description="Add one below — pages, posts, categories, products, courses, plugin pages or a custom link."
              />
            ) : (
              <ul className="menu-list" aria-label={`Items in ${selected?.name ?? "menu"}`}>
                {renderRows(items)}
              </ul>
            )}

            <h3>Add items</h3>
            <Tabs tabs={ADD_TABS} value={addTab} onChange={(id) => setAddTab(id as AddTab)} ariaLabel="Add menu items from" />
            {addTab === "custom" ? (
              <div className="form-grid">
                <Input label="Title" id="custom-title" value={customTitle} onChange={(e) => setCustomTitle(e.target.value)} />
                <Input
                  label="URL"
                  id="custom-url"
                  value={customUrl}
                  onChange={(e) => setCustomUrl(e.target.value)}
                  placeholder="https://example.com/page or /about"
                />
                <Button
                  variant="primary"
                  icon="plus"
                  disabled={customTitle.trim() === "" || customUrl.trim() === ""}
                  onClick={() => void addItem({ title: customTitle.trim(), type: "custom", url: customUrl.trim() })}
                >
                  Add custom link
                </Button>
              </div>
            ) : addTab === "plugins" ? (
              <ul className="menu-picker-list">
                {pluginPages.map((p) => (
                  <li key={`${p.plugin}:${p.path}`}>
                    <span className="row-title">{p.label}</span>{" "}
                    <span className="muted">
                      {p.plugin} · {p.path}
                    </span>{" "}
                    <Button
                      size="small"
                      onClick={() => void addItem({ title: p.label, type: "plugin", url: p.path, object: p.plugin })}
                    >
                      Add
                    </Button>
                  </li>
                ))}
              </ul>
            ) : (
              <ul className="menu-picker-list">
                {pickerList === null ? (
                  <li className="muted">Loading…</li>
                ) : pickerList.length === 0 ? (
                  <li className="muted">Nothing here yet.</li>
                ) : (
                  pickerList.map((entry) => (
                    <li key={entry.id}>
                      <span className="row-title">{entry.title}</span>{" "}
                      <Button
                        size="small"
                        onClick={() => void addItem({ title: entry.title, type: pickerType, objectId: entry.id })}
                      >
                        Add
                      </Button>
                    </li>
                  ))
                )}
              </ul>
            )}
          </Card>

          {editingItem !== null && draft !== null ? (
            <Card title={`Edit — ${editingItem.title}`}>
              <div className="form-grid">
                <Input label="Title" id="edit-title" value={draft.title} onChange={(e) => setDraft({ ...draft, title: e.target.value })} />
                <Input
                  label="URL"
                  id="edit-url"
                  value={draft.url}
                  disabled={editingItem.type !== "custom" && editingItem.type !== "plugin"}
                  hint={
                    editingItem.type === "custom" || editingItem.type === "plugin"
                      ? undefined
                      : "This item links to its page, post, product or course — the address follows it if it moves."
                  }
                  onChange={(e) => setDraft({ ...draft, url: e.target.value })}
                />
                <Select
                  label="Who sees this item"
                  id="edit-visibility"
                  value={draft.visibilityKind}
                  onChange={(e) => setDraft({ ...draft, visibilityKind: e.target.value as MenuVisibility["kind"] })}
                >
                  {(Object.keys(VISIBILITY_LABELS) as MenuVisibility["kind"][]).map((k) => (
                    <option key={k} value={k}>
                      {VISIBILITY_LABELS[k]}
                    </option>
                  ))}
                </Select>
                {draft.visibilityKind === "role" ? (
                  <Select label="Role" id="edit-role" value={draft.role} onChange={(e) => setDraft({ ...draft, role: e.target.value })}>
                    {ROLES.map((r) => (
                      <option key={r} value={r}>
                        {r}
                      </option>
                    ))}
                  </Select>
                ) : null}
              </div>
              <p className="muted">
                {visibilityHint(
                  draft.visibilityKind === "role" ? { kind: "role", role: draft.role } : { kind: draft.visibilityKind },
                )}
              </p>
              {(depths.get(editingItem.id) ?? 0) === 0 ? (
                <>
                  <Toggle
                    label="Mega menu panel"
                    checked={draft.megaEnabled}
                    onChange={(checked) => setDraft({ ...draft, megaEnabled: checked })}
                  />
                  {draft.megaEnabled ? (
                    <div className="form-grid">
                      <Select
                        label="Columns"
                        id="edit-mega-columns"
                        value={String(draft.megaColumns)}
                        onChange={(e) => setDraft({ ...draft, megaColumns: Number(e.target.value) })}
                      >
                        {[1, 2, 3, 4].map((n) => (
                          <option key={n} value={n}>
                            {n}
                          </option>
                        ))}
                      </Select>
                      <Select
                        label="Featured kind"
                        id="edit-mega-featured-kind"
                        value={draft.featuredKind}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            featuredKind: e.target.value as "post" | "product" | "course",
                            featuredId: null,
                          })
                        }
                      >
                        <option value="post">Post</option>
                        <option value="product">Product</option>
                        <option value="course">Course</option>
                      </Select>
                      <Select
                        label="Featured item"
                        id="edit-mega-featured"
                        value={draft.featuredId === null ? "" : String(draft.featuredId)}
                        onChange={(e) => setDraft({ ...draft, featuredId: e.target.value === "" ? null : Number(e.target.value) })}
                      >
                        <option value="">None</option>
                        {featuredOptions.map((o) => (
                          <option key={o.id} value={o.id}>
                            {o.title}
                          </option>
                        ))}
                      </Select>
                    </div>
                  ) : null}
                  <p className="muted">
                    The panel shows this item's children as columns, left to right, plus the featured item above.
                    Only top-level items can open a mega menu.
                  </p>
                </>
              ) : (
                <p className="muted">Only top-level items can open a mega menu — lift this item to the top level first.</p>
              )}
              <div className="toolbar">
                <Button variant="primary" onClick={() => void saveItemSettings()}>
                  Save item
                </Button>
                <Button
                  onClick={() => {
                    setEditingId(null);
                    setDraft(null);
                  }}
                >
                  Done
                </Button>
              </div>
            </Card>
          ) : null}

          <Card
            title="Locations — which menu is live where"
            sub="One menu per location. The public site renders the menu assigned here; change a menu and the site follows within about two minutes for signed-out visitors (public cache window)."
          >
            <ul className="menu-location-list">
              {knownLocations.map((loc) => (
                <li key={loc.key}>
                  <span className="row-title">{loc.label}</span>{" "}
                  <span className="muted">{loc.key}</span>
                  <Select
                    label={`Menu at ${loc.label}`}
                    value={loc.menuId === undefined ? "" : String(loc.menuId)}
                    onChange={(e) => void setLocationMenu(loc.key, e.target.value === "" ? null : Number(e.target.value))}
                    aria-label={`Menu at ${loc.label}`}
                  >
                    <option value="">— None —</option>
                    {menus.map((m) => (
                      <option key={m.id} value={m.id}>
                        {m.name}
                      </option>
                    ))}
                  </Select>
                  {loc.rendersLater ? (
                    <span className="muted">Stored. Renders when the {loc.plugin ?? "plugin"} templates land (P3).</span>
                  ) : (
                    <a href={locationPreviewUrl(loc.key)} target="_blank" rel="noreferrer">
                      View site
                    </a>
                  )}
                </li>
              ))}
            </ul>
            {mobileLocation !== undefined && mobileLocation.menuId === undefined ? (
              <p className="muted">
                Mobile: no menu assigned — phones show the Header menu
                {mobileMenuName !== null ? ` (“${mobileMenuName}”)` : ""} in the bottom-sheet drawer.
              </p>
            ) : null}
          </Card>
        </>
      )}
    </div>
  );
}
