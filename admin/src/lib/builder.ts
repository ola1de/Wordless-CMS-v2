/**
 * Visual Builder (P11) — layout model and helpers.
 *
 * A layout IS Elementor-compatible JSON: an array of sections, each
 * holding columns, each holding widgets — the same `_elementor_data`
 * the P3 renderer displays. The builder edits that JSON directly, so
 * there is no second format to drift: what the builder saves is what
 * the public site renders. An Elementor layout imported from
 * WordPress opens here with its sections and widgets intact; widget
 * types this renderer does not know are shown as unsupported blocks
 * (kept in the layout, never silently dropped).
 */
import type { IconName } from "../components/icons";

export type BuilderNodeType = "section" | "column" | "container" | "widget";

export interface BuilderNode {
  id: string;
  elType: BuilderNodeType;
  /** Widget nodes only: the widgetType from the palette. */
  widgetType?: string;
  settings?: Record<string, unknown>;
  elements?: BuilderNode[];
}

export type BuilderLayout = BuilderNode[];

export interface PaletteField {
  key: string;
  label: string;
  kind: "text" | "textarea" | "url" | "media" | "color" | "number" | "checkbox" | "select" | "list-text" | "list-object" | "rows";
  options: string[];
  placeholder: string;
}

export interface PaletteItem {
  type: string;
  label: string;
  icon: IconName;
  description: string;
  sourceExport: string;
  fields: PaletteField[];
  /** Style tab fields (shared schema, `style.*` keys). */
  styleFields?: PaletteField[];
  /** Responsive tab fields (shared schema, `responsive.*` keys). */
  responsiveFields?: PaletteField[];
}

export interface PaletteIcon {
  name: IconName;
  group: string;
}

export interface PaletteDevice {
  id: string;
  label: string;
  width: number;
}

export interface ExtensionWidget {
  extensionSlug: string;
  type: string;
  label: string;
  icon: IconName;
  description: string;
  fields: unknown;
  rendersPublicly: boolean;
  extensionStatus?: string;
}

export interface BuilderPalette {
  widgets: PaletteItem[];
  elements: PaletteItem[];
  /** Admin-UI primitives (Toast, Skeleton, …): renderable, but shown
   *  under their own tab, not as page content. */
  adminComponents: PaletteItem[];
  icons: PaletteIcon[];
  devices: PaletteDevice[];
  extensionWidgets: ExtensionWidget[];
}

export interface PreviewResult {
  html: string;
  unsupported: string[];
  device: string;
  deviceWidth: number;
}

let idCounter = 0;
export function newNodeId(): string {
  idCounter += 1;
  return `wl-${Date.now().toString(36)}-${idCounter}-${Math.floor(Math.random() * 1e6).toString(36)}`;
}

export function createSection(columns = 1): BuilderNode {
  const cols: BuilderNode[] = [];
  for (let i = 0; i < Math.max(1, Math.min(6, columns)); i++) {
    cols.push({ id: newNodeId(), elType: "column", elements: [] });
  }
  return { id: newNodeId(), elType: "section", elements: cols };
}

/** A container: Elementor's flexible holder — widgets, sections,
 *  columns and containers may all nest inside one. */
export function createContainer(): BuilderNode {
  return { id: newNodeId(), elType: "container", elements: [] };
}

/** A section holding a single container (the "Add container" path). */
export function createContainerSection(): BuilderNode {
  return { id: newNodeId(), elType: "section", elements: [createContainer()] };
}

/** True for nodes that can hold widgets directly (columns and
 *  containers). */
export function isHolder(node: BuilderNode): boolean {
  return node.elType === "column" || node.elType === "container";
}

/** The last widget holder in the layout (deepest last), or null. */
export function lastHolderId(layout: BuilderLayout): string | null {
  let found: string | null = null;
  const walk = (nodes: BuilderNode[]): void => {
    for (const node of nodes) {
      if (isHolder(node)) found = node.id;
      if (node.elements) walk(node.elements);
    }
  };
  walk(layout);
  return found;
}

export function createWidgetNode(widgetType: string, settings: Record<string, unknown> = {}): BuilderNode {
  return { id: newNodeId(), elType: "widget", widgetType, settings };
}

export function createEmptyLayout(): BuilderLayout {
  return [createSection(1)];
}

/** Find a node anywhere in the layout (sections, columns, widgets). */
export function findNode(layout: BuilderLayout, id: string): BuilderNode | null {
  for (const node of layout) {
    if (node.id === id) return node;
    if (node.elements) {
      const found = findNode(node.elements, id);
      if (found) return found;
    }
  }
  return null;
}

/** Map over every node, returning a new layout (immutable update). */
export function mapNodes(layout: BuilderLayout, fn: (n: BuilderNode) => BuilderNode): BuilderLayout {
  return layout.map((node) => {
    const next = fn(node);
    if (next.elements) {
      return { ...next, elements: mapNodes(next.elements, fn) };
    }
    return next;
  });
}

/** Append a widget to a column or container (by holder id). */
export function addWidgetToColumn(layout: BuilderLayout, columnId: string, widget: BuilderNode): BuilderLayout {
  return mapNodes(layout, (node) => {
    if (node.id === columnId && isHolder(node)) {
      return { ...node, elements: [...(node.elements ?? []), widget] };
    }
    return node;
  });
}

/** Remove a node (and its children) from the layout. */
export function removeNode(layout: BuilderLayout, id: string): BuilderLayout {
  return layout
    .filter((node) => node.id !== id)
    .map((node) => (node.elements ? { ...node, elements: removeNode(node.elements, id) } : node));
}

/** Move a widget one step within its parent, or to a neighbouring parent. */
export function moveWidget(layout: BuilderLayout, widgetId: string, direction: -1 | 1): BuilderLayout {
  const moveIn = (nodes: BuilderNode[]): BuilderNode[] => {
    const idx = nodes.findIndex((n) => n.id === widgetId);
    if (idx >= 0) {
      const next = idx + direction;
      if (next < 0 || next >= nodes.length) return nodes;
      const copy = [...nodes];
      const item = copy.splice(idx, 1)[0];
      if (item === undefined) return nodes;
      copy.splice(next, 0, item);
      return copy;
    }
    return nodes.map((n) =>
      n.elements ? { ...n, elements: moveIn(n.elements) } : n,
    );
  };
  return moveIn(layout);
}

/**
 * Move a widget into a target column, before a given sibling (or at
 * the end when `beforeId` is null). Used by drag-and-drop; a no-op
 * when the widget or the column is not found.
 */
export function moveWidgetTo(
  layout: BuilderLayout,
  widgetId: string,
  targetColumnId: string,
  beforeId: string | null,
): BuilderLayout {
  const widget = findNode(layout, widgetId);
  if (!widget || widget.elType !== "widget") return layout;
  const without = removeNode(layout, widgetId);
  return mapNodes(without, (node) => {
    if (node.id === targetColumnId && isHolder(node)) {
      const children = [...(node.elements ?? [])];
      const at = beforeId ? children.findIndex((c) => c.id === beforeId) : -1;
      if (at >= 0) children.splice(at, 0, widget);
      else children.push(widget);
      return { ...node, elements: children };
    }
    return node;
  });
}

/** Replace a node's settings wholesale (the settings panel commits). */
export function updateNodeSettings(
  layout: BuilderLayout,
  id: string,
  settings: Record<string, unknown>,
): BuilderLayout {
  return mapNodes(layout, (node) => (node.id === id ? { ...node, settings } : node));
}

/** Read a dotted setting (`image.url`, `space.size`). */
export function getSetting(node: BuilderNode, key: string): unknown {
  const parts = key.split(".");
  let cur: unknown = node.settings ?? {};
  for (const part of parts) {
    if (typeof cur !== "object" || cur === null) return undefined;
    cur = (cur as Record<string, unknown>)[part];
  }
  return cur;
}

/** Set a dotted setting, returning a new settings object. */
export function setSetting(
  settings: Record<string, unknown>,
  key: string,
  value: unknown,
): Record<string, unknown> {
  const parts = key.split(".");
  const next: Record<string, unknown> = { ...settings };
  let cur: Record<string, unknown> = next;
  for (let i = 0; i < parts.length - 1; i++) {
    const part = parts[i];
    if (part === undefined) return next;
    const child =
      typeof cur[part] === "object" && cur[part] !== null
        ? { ...(cur[part] as Record<string, unknown>) }
        : {};
    cur[part] = child;
    cur = child;
  }
  const last = parts[parts.length - 1];
  if (last === undefined) return next;
  cur[last] = value;
  return next;
}

/** Parse a stored `_elementor_data` meta value into a layout. */
export function parseLayout(raw: string | null | undefined): { layout: BuilderLayout; warnings: string[] } {
  if (!raw || !raw.trim()) return { layout: createEmptyLayout(), warnings: [] };
  try {
    const data: unknown = JSON.parse(raw);
    if (!Array.isArray(data) || data.length === 0) {
      return { layout: createEmptyLayout(), warnings: ["The stored layout was empty, so a blank section was started."] };
    }
    return { layout: data as BuilderLayout, warnings: [] };
  } catch {
    return { layout: createEmptyLayout(), warnings: ["The stored layout could not be read, so a blank section was started."] };
  }
}

/** The widget types this renderer knows, from a palette payload. */
export function knownWidgetTypes(palette: BuilderPalette | null): Set<string> {
  const out = new Set<string>();
  if (!palette) return out;
  for (const item of palette.widgets) out.add(item.type);
  for (const item of palette.elements) out.add(item.type);
  for (const item of palette.adminComponents ?? []) out.add(item.type);
  for (const item of palette.extensionWidgets) out.add(item.type);
  return out;
}

/** Widget types in a layout that no palette entry covers. */
export function unsupportedInLayout(layout: BuilderLayout, known: Set<string>): string[] {
  const found: string[] = [];
  const walk = (nodes: BuilderNode[]): void => {
    for (const node of nodes) {
      if (node.elType === "widget" && node.widgetType && !known.has(node.widgetType)) {
        if (!found.includes(node.widgetType)) found.push(node.widgetType);
      }
      if (node.elements) walk(node.elements);
    }
  };
  walk(layout);
  return found;
}

/** Default settings for a palette item (empty strings / first option / false). */
export function defaultSettings(item: PaletteItem): Record<string, unknown> {
  const settings: Record<string, unknown> = {};
  for (const field of item.fields) {
    const value: unknown =
      field.kind === "checkbox"
        ? false
        : field.kind === "number"
          ? field.placeholder === ""
            ? 0
            : Number(field.placeholder) || 0
          : field.kind === "select"
            ? field.options[0] ?? ""
            : field.kind === "list-text" || field.kind === "list-object" || field.kind === "rows"
              ? []
              : field.placeholder;
    settings[field.key] = value;
  }
  // Un-flatten dotted keys (image.url → { image: { url } }).
  let out: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(settings)) {
    out = setSetting(out, key, value);
  }
  return out;
}

/* ------------------------------------------------------------------ */
/* Section templates                                                   */
/* ------------------------------------------------------------------ */

/** One starter section (or set of sections) an author can drop onto
 *  a blank canvas instead of starting from a single empty column. */
export interface SectionTemplate {
  id: string;
  label: string;
  description: string;
  /** Fresh nodes on every call (new ids), so a template can be
   *  inserted twice without duplicate ids. */
  build: () => BuilderLayout;
}

function templateWidget(type: string, settings: Record<string, unknown> = {}): BuilderNode {
  return createWidgetNode(type, settings);
}

export const SECTION_TEMPLATES: SectionTemplate[] = [
  {
    id: "hero",
    label: "Hero",
    description: "A headline, one short paragraph and a button.",
    build: () => {
      const section = createSection(1);
      const col = section.elements?.[0];
      if (col) {
        col.elements = [
          templateWidget("heading", { title: "A page worth reading", header_size: "h1", align: "center" }),
          templateWidget("text-editor", { editor: "<p>Short, plain words about what this page is for.</p>" }),
          templateWidget("button", { text: "Get started", link: { url: "/" }, align: "center" }),
        ];
      }
      return [section];
    },
  },
  {
    id: "features",
    label: "Three features",
    description: "Three icon boxes side by side.",
    build: () => {
      const section = createSection(3);
      const boxes: Record<string, unknown>[] = [
        { icon: "star", title_text: "Fast", description_text: "Pages load before you finish the sentence." },
        { icon: "check", title_text: "Well built", description_text: "Every part does one job, and does it plainly." },
        { icon: "heart", title_text: "Made with care", description_text: "Written by a person, for people." },
      ];
      (section.elements ?? []).forEach((col, i) => {
        col.elements = [templateWidget("icon-box", boxes[i] as Record<string, unknown>)];
      });
      return [section];
    },
  },
  {
    id: "testimonials",
    label: "Testimonials",
    description: "Two quotes with names and star ratings.",
    build: () => {
      const section = createSection(2);
      const quotes: Record<string, unknown>[] = [
        { name: "Ada Lovelace", title: "Author", content: "The builder stays out of the way and the page still looks right.", rating: 5 },
        { name: "Alan Turing", title: "Reader", content: "I found what I came for in under a minute.", rating: 5 },
      ];
      (section.elements ?? []).forEach((col, i) => {
        col.elements = [templateWidget("testimonial", quotes[i] as Record<string, unknown>)];
      });
      return [section];
    },
  },
  {
    id: "pricing",
    label: "Pricing",
    description: "Three plans, the middle one featured.",
    build: () => {
      const section = createSection(3);
      const plans: Record<string, unknown>[] = [
        { title: "Starter", price: "5000", currency: "₦", period: "/month", features: ["One site", "Email support"], button_text: "Choose" },
        { title: "Growth", price: "12000", currency: "₦", period: "/month", features: ["Three sites", "Priority support", "Custom domain"], button_text: "Choose", featured: true },
        { title: "Pro", price: "25000", currency: "₦", period: "/month", features: ["Unlimited sites", "Phone support", "Everything in Growth"], button_text: "Choose" },
      ];
      (section.elements ?? []).forEach((col, i) => {
        col.elements = [templateWidget("price-table", plans[i] as Record<string, unknown>)];
      });
      return [section];
    },
  },
  {
    id: "call-to-action",
    label: "Call to action",
    description: "One boxed prompt with a button.",
    build: () => {
      const section = createSection(1);
      const col = section.elements?.[0];
      if (col) {
        col.elements = [
          templateWidget("call-to-action", { title: "Ready when you are", description: "One short letter a week, no noise.", button_text: "Sign up", link: { url: "/" } }),
        ];
      }
      return [section];
    },
  },
  {
    id: "gallery",
    label: "Gallery",
    description: "A three-column photo grid — add your own photos.",
    build: () => {
      const section = createSection(1);
      const col = section.elements?.[0];
      if (col) col.elements = [templateWidget("image-gallery", { images: [], columns: 3 })];
      return [section];
    },
  },
  {
    id: "contact",
    label: "Contact",
    description: "Words on the left, a short form on the right.",
    build: () => {
      const section = createSection(2);
      (section.elements ?? []).forEach((col, i) => {
        col.elements =
          i === 0
            ? [
                templateWidget("heading", { title: "Talk to us", header_size: "h2" }),
                templateWidget("text-editor", { editor: "<p>We read every message and reply within a day.</p>" }),
              ]
            : [
                templateWidget("form", {
                  fields: [
                    { label: "Name", type: "text", placeholder: "Your name", required: true },
                    { label: "Email", type: "email", placeholder: "you@example.test", required: true },
                    { label: "Message", type: "textarea", placeholder: "Say hello", required: false },
                  ],
                  button_text: "Send message",
                }),
              ];
      });
      return [section];
    },
  },
  {
    id: "announcement",
    label: "Announcement",
    description: "A headline with a countdown to a date.",
    build: () => {
      const section = createSection(1);
      const col = section.elements?.[0];
      if (col) {
        col.elements = [
          templateWidget("heading", { title: "Something is coming", header_size: "h2", align: "center" }),
          templateWidget("countdown", { target_date: "2026-12-25", label: "Christmas" }),
          templateWidget("button", { text: "Tell me more", link: { url: "/" }, align: "center" }),
        ];
      }
      return [section];
    },
  },
];

/** Insert a template's sections at the end of a layout. */
export function applyTemplate(layout: BuilderLayout, templateId: string): BuilderLayout {
  const template = SECTION_TEMPLATES.find((t) => t.id === templateId);
  if (!template) return layout;
  return [...layout, ...template.build()];
}
