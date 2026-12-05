/**
 * Layout widgets (docs/v3/09-blogger-compatibility.md §2).
 *
 * The client-side mirror of `crates/wordless-layouts/src/widgets.rs`:
 * the widget kinds, the editable layout document (sections holding
 * widgets in order), and the pure edit operations the Layout editor
 * uses — add, move (drag-and-drop), remove, configure, add/rename/
 * remove section. No network, no DOM. The two files must agree: same
 * kinds, same labels, same rules (the Blog widget is locked in the
 * main section; locked widgets cannot move sections or be removed).
 *
 * A `LayoutDocument` is stored as one JSON string (a site option);
 * `parseLayoutDocument` is lenient — bad JSON falls back to the
 * default document, never an error page.
 */

export type WidgetKind =
  | "blog-posts"
  | "header"
  | "search"
  | "menu"
  | "recent-posts"
  | "labels"
  | "popular-posts"
  | "link-list"
  | "blog-archive"
  | "html"
  | "text"
  | "image"
  | "feed"
  | "profile"
  | "featured-post"
  | "follow"
  | "ad-slot"
  | "stats"
  | "contact-form"
  | "blogger-raw";

export interface WidgetSettingDef {
  key: string;
  label: string;
  type: "text" | "number" | "boolean" | "url" | "textarea";
  help?: string;
}

export interface WidgetDef {
  kind: WidgetKind;
  label: string;
  description: string;
  /** Blogger gadget types that map to this kind (empty for Wordless-only kinds). */
  bloggerTypes: string[];
  settings: WidgetSettingDef[];
}

function setting(
  key: string,
  label: string,
  type: WidgetSettingDef["type"],
  help: string,
): WidgetSettingDef {
  return { key, label, type, help };
}

/** The full catalog, in picker order. Keep in step with `widget_catalog()` in Rust. */
export const WIDGET_CATALOG: WidgetDef[] = [
  {
    kind: "blog-posts",
    label: "Blog posts",
    description: "The list of posts on the home page. Every site has one, and it cannot be removed.",
    bloggerTypes: ["Blog"],
    settings: [
      setting("postsPerPage", "Posts per page", "number", "How many posts show on the home page."),
      setting("showComments", "Show comment counts", "boolean", "Show how many comments each post has."),
    ],
  },
  {
    kind: "header",
    label: "Header",
    description: "The site title and logo at the top of the page.",
    bloggerTypes: ["Header"],
    settings: [
      setting("showTitle", "Show the site title", "boolean", "Turn off to show only the logo image."),
      setting("imageUrl", "Logo image", "url", "A site image, or leave blank to use text only."),
    ],
  },
  {
    kind: "search",
    label: "Search",
    description: "A box visitors use to search the site.",
    bloggerTypes: ["BlogSearch", "CustomSearch"],
    settings: [],
  },
  {
    kind: "menu",
    label: "Menu",
    description: "A list of pages, shown as links.",
    bloggerTypes: ["PageList"],
    settings: [
      setting("showHome", "Include a Home link", "boolean", "Add a link back to the home page at the top."),
    ],
  },
  {
    kind: "recent-posts",
    label: "Recent posts",
    description: "The newest posts, with links.",
    bloggerTypes: ["BlogList"],
    settings: [setting("count", "How many posts", "number", "Between 1 and 20.")],
  },
  {
    kind: "labels",
    label: "Labels",
    description: "The labels (categories) used on the site, with a post count each.",
    bloggerTypes: ["Label"],
    settings: [
      setting("display", "Show as", "text", 'Either "list" or "cloud".'),
      setting("showCounts", "Show post counts", "boolean", "Show how many posts each label has."),
    ],
  },
  {
    kind: "popular-posts",
    label: "Popular posts",
    description: "The posts visitors read most.",
    bloggerTypes: ["PopularPosts"],
    settings: [
      setting("count", "How many posts", "number", "Between 1 and 10."),
      setting("showThumbnails", "Show thumbnails", "boolean", "Show a small image next to each post."),
    ],
  },
  {
    kind: "link-list",
    label: "Link list",
    description: "A list of links you choose, each with a title.",
    bloggerTypes: ["LinkList"],
    settings: [
      setting("links", "Links", "textarea", "One link per line: title, then the address, separated by a comma."),
    ],
  },
  {
    kind: "blog-archive",
    label: "Blog archive",
    description: "Older posts grouped by month.",
    bloggerTypes: ["BlogArchive"],
    settings: [
      setting("display", "Show as", "text", 'Either "hierarchy" (months under years) or "flat".'),
    ],
  },
  {
    kind: "html",
    label: "HTML",
    description: "Any HTML you paste in — a badge, a bit of code, an embed.",
    bloggerTypes: ["HTML"],
    settings: [
      setting("content", "HTML", "textarea", "The HTML to show. Scripts are stripped for safety."),
    ],
  },
  {
    kind: "text",
    label: "Text",
    description: "A short block of plain text.",
    bloggerTypes: ["Text"],
    settings: [setting("content", "Text", "textarea", "Plain text, shown as written.")],
  },
  {
    kind: "image",
    label: "Image",
    description: "One image, with an optional caption and link.",
    bloggerTypes: ["Image", "SingleImage"],
    settings: [
      setting("imageUrl", "Image", "url", "A site image."),
      setting("caption", "Caption", "text", "Short text under the image."),
      setting("linkUrl", "Link", "url", "Where the image links to, if anywhere."),
    ],
  },
  {
    kind: "feed",
    label: "Feed",
    description: "The latest items from another site's feed.",
    bloggerTypes: ["Feed"],
    settings: [
      setting("feedUrl", "Feed address", "url", "The address of the feed to read."),
      setting("count", "How many items", "number", "Between 1 and 10."),
    ],
  },
  {
    kind: "profile",
    label: "Profile",
    description: "A short box about the author, with a photo.",
    bloggerTypes: ["Profile", "BlogProfile"],
    settings: [
      setting("showPhoto", "Show the photo", "boolean", "Show the author's photo."),
      setting("bio", "Short bio", "textarea", "A sentence or two about the author."),
    ],
  },
  {
    kind: "featured-post",
    label: "Featured post",
    description: "One post you pick to show off.",
    bloggerTypes: ["FeaturedPost"],
    settings: [
      setting("postSlug", "Post", "text", "The address (slug) of the post to feature."),
      setting("showImage", "Show the post image", "boolean", "Show the post's main image."),
    ],
  },
  {
    kind: "follow",
    label: "Follow",
    description: "Links where visitors can follow the site. Follower counts from Blogger do not carry over.",
    bloggerTypes: ["Followers", "FollowByEmail"],
    settings: [
      setting("showCounts", "Show follower counts", "boolean", "Blogger counts do not carry over, so this stays off unless you add your own numbers."),
    ],
  },
  {
    kind: "ad-slot",
    label: "Ad slot",
    description: "A space where an ad would go. Wordless shows no ads, so this stays empty and keeps its settings for export.",
    bloggerTypes: ["AdSense"],
    settings: [
      setting("clientId", "Ad client ID", "text", "Kept as it was in Blogger, so it exports back unchanged."),
      setting("slotId", "Ad slot ID", "text", "Kept as it was in Blogger, so it exports back unchanged."),
    ],
  },
  {
    kind: "stats",
    label: "Site stats",
    description: "How many visits the site gets. Needs the Analytics plugin, otherwise it shows a short note instead.",
    bloggerTypes: ["Stats"],
    settings: [],
  },
  {
    kind: "contact-form",
    label: "Contact form",
    description: "A form visitors use to get in touch. Needs the Forms plugin, otherwise it shows a link to the contact page.",
    bloggerTypes: ["ContactForm"],
    settings: [
      setting("emailTo", "Send messages to", "text", "The address that gets the messages."),
    ],
  },
  {
    kind: "blogger-raw",
    label: "Blogger gadget (kept as-is)",
    description: "A Blogger gadget Wordless has no version of. It shows nothing here, but it is kept whole so it comes back if you export to Blogger again.",
    bloggerTypes: [],
    settings: [],
  },
];

export function widgetDef(kind: WidgetKind): WidgetDef {
  const found = WIDGET_CATALOG.find((d) => d.kind === kind);
  if (!found) throw new Error(`Unknown widget kind "${kind}"`);
  return found;
}

export interface WidgetInstance {
  id: string;
  kind: WidgetKind;
  title: string;
  settings: Record<string, unknown>;
  locked?: boolean;
  bloggerType?: string;
  bloggerRaw?: string;
}

export interface WidgetSection {
  id: string;
  name: string;
  class?: string;
  maxWidgets?: number;
  showAddElement?: boolean;
  widgets: WidgetInstance[];
}

export interface LayoutDocument {
  sections: WidgetSection[];
}

export function defaultLayoutDocument(): LayoutDocument {
  return {
    sections: [
      {
        id: "header",
        name: "Header",
        class: "header",
        widgets: [{ id: "Header1", kind: "header", title: "", settings: {}, locked: false }],
      },
      {
        id: "main",
        name: "Main",
        class: "main",
        widgets: [{ id: "Blog1", kind: "blog-posts", title: "", settings: {}, locked: true }],
      },
      {
        id: "sidebar",
        name: "Sidebar",
        class: "sidebar",
        widgets: [
          { id: "BlogSearch1", kind: "search", title: "", settings: {}, locked: false },
          { id: "Label1", kind: "labels", title: "", settings: {}, locked: false },
        ],
      },
      { id: "footer", name: "Footer", class: "footer", widgets: [] },
    ],
  };
}

export function isLocked(widget: WidgetInstance): boolean {
  return widget.locked === true || widget.kind === "blog-posts";
}

export function widgetDisplayTitle(widget: WidgetInstance): string {
  return widget.title || widgetDef(widget.kind).label;
}

export function parseLayoutDocument(raw: string): LayoutDocument | null {
  try {
    const parsed = JSON.parse(raw) as LayoutDocument;
    if (!parsed || !Array.isArray(parsed.sections)) return null;
    return parsed;
  } catch {
    return null;
  }
}

export function layoutDocumentToJson(doc: LayoutDocument): string {
  return JSON.stringify(doc);
}

/** Every problem with the document, in plain words. Empty means sound. */
export function validateLayoutDocument(doc: LayoutDocument): string[] {
  const problems: string[] = [];
  const blogCount = doc.sections.flatMap((s) => s.widgets).filter((w) => w.kind === "blog-posts").length;
  if (blogCount === 0) {
    problems.push("The layout has no blog posts widget — a site needs one to show its posts.");
  } else if (blogCount > 1) {
    problems.push(`The layout has ${blogCount} blog posts widgets — a site has exactly one.`);
  }
  const seen = new Set<string>();
  for (const section of doc.sections) {
    for (const widget of section.widgets) {
      if (seen.has(widget.id)) problems.push(`Two widgets are called "${widget.id}" — ids must be unique.`);
      seen.add(widget.id);
    }
    if (section.maxWidgets !== undefined && section.widgets.length > section.maxWidgets) {
      problems.push(
        `The "${section.name}" section holds ${section.widgets.length} widgets but its limit is ${section.maxWidgets}.`,
      );
    }
  }
  return problems;
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function nextWidgetId(doc: LayoutDocument, kind: WidgetKind): string {
  const base = widgetDef(kind).bloggerTypes[0] ?? kind;
  const taken = new Set(doc.sections.flatMap((s) => s.widgets.map((w) => w.id)));
  let n = 1;
  while (taken.has(`${base}${n}`)) n += 1;
  return `${base}${n}`;
}

function findSection(doc: LayoutDocument, sectionId: string): WidgetSection | undefined {
  return doc.sections.find((s) => s.id === sectionId);
}

function locate(doc: LayoutDocument, widgetId: string): { section: WidgetSection; index: number } | null {
  for (const section of doc.sections) {
    const index = section.widgets.findIndex((w) => w.id === widgetId);
    if (index >= 0) return { section, index };
  }
  return null;
}

/**
 * Add a widget to a section. Returns the new document plus the new
 * widget's id, or an error in plain words. The blog posts widget
 * cannot be added — a document has exactly one.
 */
export function addWidget(
  doc: LayoutDocument,
  sectionId: string,
  kind: WidgetKind,
  position?: number,
): { doc: LayoutDocument; widgetId: string } | { error: string } {
  if (kind === "blog-posts") {
    return { error: "The blog posts widget already exists — a site has exactly one, in the main section." };
  }
  const next = clone(doc);
  const section = findSection(next, sectionId);
  if (!section) return { error: `No section called "${sectionId}".` };
  if (section.showAddElement === false) {
    return { error: `The "${section.name}" section does not accept new widgets.` };
  }
  if (section.maxWidgets !== undefined && section.widgets.length >= section.maxWidgets) {
    return { error: `The "${section.name}" section already holds its limit of ${section.maxWidgets} widget(s).` };
  }
  const widget: WidgetInstance = {
    id: nextWidgetId(next, kind),
    kind,
    title: "",
    settings: {},
    locked: false,
  };
  const at = position === undefined ? section.widgets.length : Math.min(position, section.widgets.length);
  section.widgets.splice(at, 0, widget);
  return { doc: next, widgetId: widget.id };
}

/**
 * Move a widget — the drag-and-drop operation. `toIndex` is the
 * position in the target section after the move. Locked widgets stay
 * in their section.
 */
export function moveWidget(
  doc: LayoutDocument,
  widgetId: string,
  toSectionId: string,
  toIndex: number,
): { doc: LayoutDocument } | { error: string } {
  const from = locate(doc, widgetId);
  if (!from) return { error: `No widget called "${widgetId}".` };
  const toSection = findSection(doc, toSectionId);
  if (!toSection) return { error: `No section called "${toSectionId}".` };
  const widget = from.section.widgets[from.index]!;
  if (isLocked(widget) && from.section.id !== toSectionId) {
    return {
      error: `The "${widgetDisplayTitle(widget)}" widget is locked in the "${from.section.name}" section — it cannot move to another section.`,
    };
  }
  if (
    toSection.maxWidgets !== undefined &&
    from.section.id !== toSectionId &&
    toSection.widgets.length >= toSection.maxWidgets
  ) {
    return { error: `The "${toSection.name}" section already holds its limit of ${toSection.maxWidgets} widget(s).` };
  }
  const next = clone(doc);
  const fromSection = findSection(next, from.section.id)!;
  const [moved] = fromSection.widgets.splice(from.index, 1);
  const target = findSection(next, toSectionId)!;
  const at =
    from.section.id === toSectionId && toIndex > from.index
      ? Math.min(toIndex - 1, target.widgets.length)
      : Math.min(toIndex, target.widgets.length);
  target.widgets.splice(at, 0, moved!);
  return { doc: next };
}

/** Remove a widget. Locked widgets cannot be removed. */
export function removeWidget(
  doc: LayoutDocument,
  widgetId: string,
): { doc: LayoutDocument; removed: WidgetInstance } | { error: string } {
  const found = locate(doc, widgetId);
  if (!found) return { error: `No widget called "${widgetId}".` };
  if (isLocked(found.section.widgets[found.index]!)) {
    return { error: `The "${widgetDisplayTitle(found.section.widgets[found.index]!)}" widget is locked — it cannot be removed.` };
  }
  const next = clone(doc);
  const section = findSection(next, found.section.id)!;
  const [removed] = section.widgets.splice(found.index, 1);
  return { doc: next, removed: removed! };
}

/**
 * Change a widget's title and settings. Only settings the kind
 * accepts are replaced; anything else stored on the widget (e.g.
 * Blogger settings kept for export) is left alone.
 */
export function configureWidget(
  doc: LayoutDocument,
  widgetId: string,
  title: string | null,
  settings: Record<string, unknown>,
): { doc: LayoutDocument } | { error: string } {
  const found = locate(doc, widgetId);
  if (!found) return { error: `No widget called "${widgetId}".` };
  const widget = found.section.widgets[found.index]!;
  if (title !== null && title.length > 120) {
    return { error: "A widget title can be at most 120 characters." };
  }
  const known = new Set(widgetDef(widget.kind).settings.map((s) => s.key));
  for (const [key, value] of Object.entries(settings)) {
    if (!known.has(key)) {
      return { error: `"${key}" is not a setting for a ${widgetDef(widget.kind).label} widget.` };
    }
    if (typeof value === "string" && value.length > 10_000) {
      return { error: `The "${key}" setting is too long.` };
    }
  }
  const next = clone(doc);
  const located = locate(next, widgetId)!;
  const target = located.section.widgets[located.index]!;
  if (title !== null) target.title = title;
  target.settings = { ...target.settings, ...settings };
  return { doc: next };
}

/** Add an empty section at the end. */
export function addSection(
  doc: LayoutDocument,
  id: string,
  name: string,
): { doc: LayoutDocument } | { error: string } {
  if (!id || id.length > 40 || !/^[A-Za-z0-9_-]+$/.test(id)) {
    return { error: "A section id uses letters, numbers, dashes and underscores only, up to 40 characters." };
  }
  if (findSection(doc, id)) return { error: `There is already a section called "${id}".` };
  if (!name.trim() || name.length > 60) {
    return { error: "A section needs a name of 1–60 characters." };
  }
  const next = clone(doc);
  next.sections.push({ id, name: name.trim(), widgets: [] });
  return { doc: next };
}

/** Remove a section. Refused while it holds a locked widget. */
export function removeSection(
  doc: LayoutDocument,
  sectionId: string,
): { doc: LayoutDocument; removed: WidgetSection } | { error: string } {
  const section = findSection(doc, sectionId);
  if (!section) return { error: `No section called "${sectionId}".` };
  if (section.widgets.some((w) => isLocked(w))) {
    return {
      error: `The "${section.name}" section holds a locked widget, so it cannot be removed. Move the other widgets out first.`,
    };
  }
  const next = clone(doc);
  const index = next.sections.findIndex((s) => s.id === sectionId);
  const [removed] = next.sections.splice(index, 1);
  return { doc: next, removed: removed! };
}

/** Rename a section. */
export function renameSection(
  doc: LayoutDocument,
  sectionId: string,
  name: string,
): { doc: LayoutDocument } | { error: string } {
  if (!name.trim() || name.length > 60) {
    return { error: "A section needs a name of 1–60 characters." };
  }
  const section = findSection(doc, sectionId);
  if (!section) return { error: `No section called "${sectionId}".` };
  const next = clone(doc);
  findSection(next, sectionId)!.name = name.trim();
  return { doc: next };
}
