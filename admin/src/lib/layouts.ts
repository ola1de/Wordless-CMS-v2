/**
 * Layouts (Package B, docs/v3/05-layout-contract.md).
 *
 * Types for the layouts API (`GET /api/themes/layouts`) and the
 * per-page `_wl_layout` choice, plus the client-side diagram
 * computation. The server is the authority for the diagram of a
 * *declared* layout (it returns one per layout); this file mirrors
 * the same algorithm for a *picker override* (sidebar/width changed
 * but not saved yet), so the live diagram updates as the controls
 * change. The two must agree: same rows, same order, same sidebar
 * side, same width label. The Rust side is
 * `crates/wordless-layouts/src/diagram.rs`.
 */

export type LayoutWidth = "narrow" | "wide" | "full";
export type SidebarSide = "none" | "left" | "right";
export type LayoutSource = "theme" | "plugin" | "fallback" | "kernel";

export interface LayoutGrid {
  columns: number;
  gap: string;
  maxWidth: string;
  wideMaxWidth: string;
}

export interface LayoutBreakpoints {
  phone: number;
  tablet: number;
  desktop: number;
}

export interface Layout {
  slug: string;
  name: string;
  kinds: string[];
  template?: string | null;
  regions: string[];
  grid: LayoutGrid;
  breakpoints: LayoutBreakpoints;
  width: LayoutWidth;
  /** Where this layout came from (theme / plugin / fallback / kernel). */
  source: LayoutSource;
  /** The plugin slug when source is "plugin" or "fallback". */
  plugin?: string;
  /** True when a fallback layout is in use — the dashboard says so. */
  fallbackInUse: boolean;
  /** The diagram for this layout, generated server-side. */
  diagram: LayoutDiagram;
}

export interface DiagramCell {
  region: string;
  label: string;
  span: number;
}

export interface DiagramRow {
  cells: DiagramCell[];
}

export interface LayoutDiagram {
  rows: DiagramRow[];
  columns: number;
  width: string;
  layout: string;
}

export interface LayoutsResponse {
  theme: string;
  /** Layouts of the active theme (kernel defaults when it declares none). */
  layouts: Layout[];
  /** Layouts registered by active plugins, with fallbacks where the theme lacks one. */
  pluginLayouts: Layout[];
  /** True when the active theme declares no layouts. */
  isKernelDefault: boolean;
  /** Non-fatal findings (e.g. a theme layout missing its template). */
  issues: Array<{ code: string; message: string }>;
  headerFooter: HeaderFooterConfig;
}

export interface HeaderButton {
  label: string;
  url: string;
}

export interface AnnouncementBar {
  text: string;
  url?: string;
}

export interface HeaderFooterConfig {
  logo?: string | null;
  menuLocation: "primary" | "secondary" | "none";
  showSearch: boolean;
  buttons: HeaderButton[];
  announcementBar?: AnnouncementBar | null;
}

/** The per-page choice stored in `_wl_layout` postmeta (05 §5). */
export interface PageLayoutChoice {
  layout?: string;
  sidebar?: SidebarSide;
  width?: LayoutWidth;
}

const REGION_LABELS: Record<string, string> = {
  header: "Header",
  hero: "Hero",
  content: "Content",
  "sidebar-left": "Sidebar (left)",
  "sidebar-right": "Sidebar (right)",
  "after-content": "After content",
  footer: "Footer",
};

const REGION_ORDER = ["header", "hero", "content", "sidebar-left", "sidebar-right", "after-content", "footer"];

/**
 * Compute the diagram for a layout with picker overrides applied —
 * the same algorithm as the server (`diagram()` in
 * `crates/wordless-layouts`). `layout` is the declared layout;
 * `sidebar`/`width` are the picker's current values (undefined =
 * the layout's own).
 */
export function diagramForLayout(
  layout: Pick<Layout, "slug" | "regions" | "grid" | "width">,
  sidebar?: SidebarSide,
  width?: LayoutWidth,
): LayoutDiagram {
  const regions = [...layout.regions];
  const sidebarSide: SidebarSide =
    sidebar ??
    (regions.includes("sidebar-left") ? "left" : regions.includes("sidebar-right") ? "right" : "none");
  // Apply the sidebar override to the region list.
  const base = regions.filter((r) => r !== "sidebar-left" && r !== "sidebar-right");
  if (sidebarSide === "left") base.push("sidebar-left");
  if (sidebarSide === "right") base.push("sidebar-right");
  const ordered = REGION_ORDER.filter((r) => base.includes(r));
  const columns = layout.grid.columns;
  const resolvedWidth = width ?? layout.width;
  const widthLabel =
    resolvedWidth === "narrow"
      ? `Narrow ${layout.grid.maxWidth}`
      : resolvedWidth === "wide"
        ? `Wide ${layout.grid.wideMaxWidth}`
        : "Full width";
  const full = (region: string): DiagramRow => ({
    cells: [{ region, label: REGION_LABELS[region] ?? region, span: columns }],
  });
  const rows: DiagramRow[] = [];
  if (ordered.includes("header")) rows.push(full("header"));
  if (ordered.includes("hero")) rows.push(full("hero"));
  const contentSpan = sidebarSide === "none" ? columns : Math.floor((columns * 2) / 3);
  const sidebarSpan = columns - contentSpan;
  const body: DiagramCell[] = [];
  const sidebarCell = (side: "left" | "right"): DiagramCell => ({
    region: `sidebar-${side}`,
    label: REGION_LABELS[`sidebar-${side}`] ?? `Sidebar (${side})`,
    span: sidebarSpan,
  });
  if (sidebarSide === "left") {
    body.push(sidebarCell("left"));
    body.push({ region: "content", label: "Content", span: contentSpan });
  } else if (sidebarSide === "right") {
    body.push({ region: "content", label: "Content", span: contentSpan });
    body.push(sidebarCell("right"));
  } else {
    body.push({ region: "content", label: "Content", span: contentSpan });
  }
  rows.push({ cells: body });
  if (ordered.includes("after-content")) rows.push(full("after-content"));
  if (ordered.includes("footer")) rows.push(full("footer"));
  return { rows, columns, width: widthLabel, layout: layout.slug };
}

/** The region names of a diagram, in render order — for the check that the diagram matches the public page. */
export function diagramRegionOrder(diagram: LayoutDiagram): string[] {
  return diagram.rows.flatMap((row) => row.cells.map((c) => c.region));
}

/** Parse a `_wl_layout` postmeta value leniently (05 §5). Invalid values are ignored, never thrown. */
export function parseLayoutChoice(raw: string | undefined | null): PageLayoutChoice | null {
  if (!raw) return null;
  try {
    const first: unknown = JSON.parse(raw);
    const obj = typeof first === "string" ? (JSON.parse(first) as unknown) : first;
    if (typeof obj !== "object" || obj === null || Array.isArray(obj)) return null;
    const rec = obj as Record<string, unknown>;
    const choice: PageLayoutChoice = {};
    if (typeof rec.layout === "string" && /^[a-z0-9][a-z0-9-]{0,62}$/.test(rec.layout)) {
      choice.layout = rec.layout;
    }
    if (rec.sidebar === "none" || rec.sidebar === "left" || rec.sidebar === "right") {
      choice.sidebar = rec.sidebar;
    }
    if (rec.width === "narrow" || rec.width === "wide" || rec.width === "full") {
      choice.width = rec.width;
    }
    return choice.layout === undefined && choice.sidebar === undefined && choice.width === undefined
      ? null
      : choice;
  } catch {
    return null;
  }
}

/** Serialise a choice for storage in postmeta (a JSON string). */
export function layoutChoiceToMeta(choice: PageLayoutChoice): string {
  return JSON.stringify(choice);
}

/** The layouts that apply to a post/page kind, theme first, then plugins, then kernel. */
export function layoutsForKind(all: Layout[], kind: string): Layout[] {
  return all.filter((l) => l.kinds.includes(kind));
}
