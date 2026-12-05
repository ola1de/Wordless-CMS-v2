/**
 * Blogger XML import/export in the browser
 * (docs/v3/09-blogger-compatibility.md).
 *
 * The client-side mirror of `crates/wordless-blogger`: parse a
 * Blogger template XML file into an editable layout document, and
 * export a layout document back to Blogger XML. Parsing uses the
 * browser's own XML parser (`DOMParser`) — never a regex — and the
 * gadget table below is the same table as the Rust
 * `BLOGGER_WIDGET_MAP`, kept in step with it: same gadget types,
 * same statuses, same plain-language notes.
 *
 * The server-side Rust importer stays the authority for a full theme
 * import (theme.json, style.css, block templates). This file covers
 * the layout half — sections and gadgets — which is what the Layout
 * editor works on.
 */
import {
  defaultLayoutDocument,
  widgetDef,
  type LayoutDocument,
  type WidgetInstance,
  type WidgetKind,
  type WidgetSection,
} from "./layoutWidgets";

export type MappingStatus = "supported" | "partial" | "placeholder" | "passthrough";

export interface GadgetMapping {
  bloggerType: string;
  kind: WidgetKind | null;
  status: MappingStatus;
  note: string;
}

/**
 * The gadget table. Keep in step with `BLOGGER_WIDGET_MAP` in
 * `crates/wordless-blogger/src/mapping.rs`.
 */
export const BLOGGER_GADGET_MAP: GadgetMapping[] = [
  { bloggerType: "Blog", kind: "blog-posts", status: "supported", note: "The post list itself. Becomes the site's blog posts widget, locked in the main section, with posts-per-page carried over." },
  { bloggerType: "Header", kind: "header", status: "partial", note: "The site title carries over, and the logo image carries over too when the template file writes displayUrl — the Azuranook template does, so its header logo comes over as the header widget's logo image. When a template has no displayUrl, add the logo again in the editor." },
  { bloggerType: "HTML", kind: "html", status: "supported", note: "Custom HTML carries over as-is. Scripts are stripped on the Wordless site for safety, and the report says so." },
  { bloggerType: "Text", kind: "text", status: "supported", note: "Plain text carries over as-is." },
  { bloggerType: "Image", kind: "image", status: "partial", note: "Image, caption and link carry over when they are written in the template file." },
  { bloggerType: "SingleImage", kind: "image", status: "supported", note: "The older single-image gadget; same as Image." },
  { bloggerType: "LinkList", kind: "link-list", status: "partial", note: "The links carry over when the template file writes them as link-N/text-N pairs — the Azuranook template does, so its Service, Services and Connect With Us links come over as the link list's links. When a template keeps its links in Blogger's settings instead, they do not come over — add them again in the editor." },
  { bloggerType: "Label", kind: "labels", status: "supported", note: "Labels become the site's labels widget (list or cloud, with post counts)." },
  { bloggerType: "PopularPosts", kind: "popular-posts", status: "supported", note: "Most-read posts, with thumbnails when the gadget had them. Counts come from Wordless visits after import, not from Blogger." },
  { bloggerType: "BlogArchive", kind: "blog-archive", status: "supported", note: "Older posts grouped by month, as before." },
  { bloggerType: "BlogSearch", kind: "search", status: "supported", note: "Searches the Wordless site instead of the Blogger blog." },
  { bloggerType: "CustomSearch", kind: "search", status: "partial", note: "Blogger's custom search used Google Custom Search; on Wordless it searches the site itself. The Google search ID is kept for export." },
  { bloggerType: "PageList", kind: "menu", status: "supported", note: "The page list becomes a menu widget." },
  { bloggerType: "BlogList", kind: "recent-posts", status: "partial", note: "A BlogList followed other blogs, but that list lives in Blogger's settings, not in the template file, so it does not come over. On Wordless it shows this site's recent posts instead." },
  { bloggerType: "Profile", kind: "profile", status: "partial", note: "The profile box carries over, but the Google profile photo and link do not — the author photo and bio come from the Wordless profile." },
  { bloggerType: "BlogProfile", kind: "profile", status: "partial", note: "The older profile gadget; same as Profile — Google photo and link do not carry over." },
  { bloggerType: "FeaturedPost", kind: "featured-post", status: "partial", note: "Which post is featured is chosen in Blogger's settings, not in the template file, so it does not come over — pick the post again in the editor." },
  { bloggerType: "Feed", kind: "feed", status: "supported", note: "The feed address carries over; the latest items are read live." },
  { bloggerType: "Followers", kind: "follow", status: "partial", note: "Follower links carry over, but the follower count and the Google Followers list cannot move — Google owns that data. The widget shows follow links without a count." },
  { bloggerType: "FollowByEmail", kind: "follow", status: "partial", note: "Follow-by-email was a Google/FeedBurner service that no longer exists. It becomes a follow-links widget; the email subscription itself cannot move." },
  { bloggerType: "AdSense", kind: "ad-slot", status: "placeholder", note: "Wordless shows no ads, so this renders as an empty space. The AdSense client and slot IDs are kept, so exporting back to Blogger restores the ad." },
  { bloggerType: "Stats", kind: "stats", status: "partial", note: "Visit numbers carry over only as a widget: past Blogger stats stay in Blogger. With the Analytics plugin it shows Wordless visits; without it, a short note." },
  { bloggerType: "ContactForm", kind: "contact-form", status: "partial", note: "The form carries over. Messages go to the site owner's address — set it in the editor. With the Forms plugin it works as before; without it, it shows a link to the contact page." },
  { bloggerType: "Navbar", kind: null, status: "passthrough", note: "Blogger's own top bar (sign in, search, More). Wordless has no Blogger bar, so it is kept as-is and shows nothing here. It comes back unchanged on export." },
  { bloggerType: "Translate", kind: null, status: "passthrough", note: "The Google Translate gadget has no Wordless version. Kept as-is; shows nothing here; comes back unchanged on export." },
  { bloggerType: "VideoBar", kind: null, status: "passthrough", note: "The YouTube video bar has no Wordless version. Kept as-is; shows nothing here; comes back unchanged on export." },
  { bloggerType: "NewsBar", kind: null, status: "passthrough", note: "The Google News bar was a Google service and no longer runs. Kept as-is; shows nothing here; comes back unchanged on export." },
  { bloggerType: "Poll", kind: null, status: "passthrough", note: "Blogger polls have no Wordless version yet. Kept as-is; shows nothing here; comes back unchanged on export." },
  { bloggerType: "Slideshow", kind: null, status: "passthrough", note: "The photo slideshow has no Wordless version yet. Kept as-is; shows nothing here; comes back unchanged on export." },
  { bloggerType: "TextList", kind: "text", status: "partial", note: "A list of text lines; becomes a plain text widget with one line per row." },
  { bloggerType: "Logo", kind: "image", status: "partial", note: "The old Logo gadget becomes an image widget; the link it carried is kept when present." },
  { bloggerType: "BloggerButton", kind: null, status: "passthrough", note: "The 'Powered by Blogger' button. Wordless sites carry their own credit line instead. Kept as-is; shows nothing here; comes back unchanged on export." },
  { bloggerType: "PlusFollowers", kind: "follow", status: "partial", note: "Google+ followers — the service is gone. Becomes a follow-links widget; the old follower list cannot move." },
  { bloggerType: "PlusBadge", kind: null, status: "passthrough", note: "A Google+ badge — the service is gone. Kept as-is; shows nothing here; comes back unchanged on export." },
  { bloggerType: "PlusOne", kind: null, status: "passthrough", note: "The Google+ +1 button — the service is gone. Kept as-is; shows nothing here; comes back unchanged on export." },
  { bloggerType: "Attribution", kind: null, status: "passthrough", note: "The 'Powered by Blogger' credit. Wordless sites carry their own credit line instead. Kept as-is; shows nothing here; comes back unchanged on export." },
];

export function lookupGadget(bloggerType: string): GadgetMapping | undefined {
  return BLOGGER_GADGET_MAP.find((m) => m.bloggerType === bloggerType);
}

/**
 * The Azuranook blog's own header logo, as written in its Header
 * and Image gadgets. The file ships with the replica theme, so the
 * import points the widgets at the local copy instead of
 * blogger.googleusercontent.com — same rule as the Rust importer
 * (`crates/wordless-blogger/src/selfhost.rs`).
 */
const AZURANOOK_LOGO_URL =
  "https://blogger.googleusercontent.com/img/a/AVvXsEgaIyjvVs1pxsDIR7Eo0f__pypBFrBND8a1WJBGJ0G5sL0p6HKLOoqymvw70_TueNIsA5oqUtW37sf-Y-JxFTV1o9NzoZcSUOzBjY7HOqruchq5q57brhPLOLptSouuyaEBhBX44lukuHyPNKcJpnOW-oFPm6u8x62iyJpSBWBv-3JPZk_dorDGX3dN1a8=s550";
const AZURANOOK_LOGO_LOCAL = "/assets/images/azura-nook-header.png";

export interface BloggerWidgetReport {
  bloggerId: string;
  bloggerType: string;
  wordlessKind: string;
  status: MappingStatus;
  note: string;
}

export interface BloggerSkinVariable {
  name: string;
  type: string;
  description: string;
  default: string;
  value: string;
}

export interface BloggerImportReport {
  name: string;
  sections: number;
  widgetsTotal: number;
  supported: number;
  partial: number;
  placeholder: number;
  passthrough: number;
  widgets: BloggerWidgetReport[];
  warnings: string[];
  expressionsNotConverted: number;
  variables: BloggerSkinVariable[];
}

function tagAttr(tag: string, name: string): string {
  const needle = `${name}=`;
  const start = tag.indexOf(needle);
  if (start < 0) return "";
  const rest = tag.slice(start + needle.length);
  const quote = rest[0];
  if (quote !== '"' && quote !== "'") return "";
  const end = rest.indexOf(quote, 1);
  return end < 0 ? "" : rest.slice(1, end);
}

/** Parse the `<Variable …/>` definitions out of `b:skin` CSS text. */
export function parseSkinVariables(skinCss: string): BloggerSkinVariable[] {
  const variables: BloggerSkinVariable[] = [];
  let rest = skinCss;
  for (;;) {
    const start = rest.indexOf("<Variable");
    if (start < 0) break;
    const after = rest.slice(start);
    const end = after.indexOf("/>");
    if (end < 0) break;
    const tag = after.slice(0, end + 2);
    const name = tagAttr(tag, "name");
    if (name) {
      const fallback = tagAttr(tag, "default");
      const value = tagAttr(tag, "value");
      variables.push({
        name,
        type: tagAttr(tag, "type"),
        description: tagAttr(tag, "description"),
        default: fallback,
        value: value || fallback,
      });
    }
    rest = after.slice(end + 2);
  }
  return variables;
}

/** Translate a Blogger setting name to the Wordless setting key. */
function translateSettingName(bloggerType: string, name: string): string {
  const key = `${bloggerType}:${name}`;
  switch (key) {
    case "Label:showFreqNumbers":
      return "showCounts";
    case "PopularPosts:numItemsToShow":
    case "BlogList:numItemsToShow":
    case "Feed:numItemsToShow":
      return "count";
    case "AdSense:adClientId":
      return "clientId";
    case "AdSense:adSlotId":
      return "slotId";
    case "Blog:timestampLabel":
      return "dateFormat";
    case "Header:displayUrl":
      return "imageUrl";
    case "Header:displayWidth":
      return "logoWidth";
    case "Header:displayHeight":
      return "logoHeight";
    case "Image:displayUrl":
      return "imageUrl";
    case "Image:link":
      return "linkUrl";
    default:
      return name;
  }
}

function parseSettingValue(value: string): unknown {
  if (value === "true") return true;
  if (value === "false") return false;
  const n = Number(value);
  return value !== "" && Number.isInteger(n) ? n : value;
}

function childElements(el: Element, tagName: string): Element[] {
  return Array.from(el.children).filter((c) => c.tagName === tagName);
}

function directChild(el: Element, tagName: string): Element | undefined {
  return childElements(el, tagName)[0];
}

/**
 * Parse a Blogger template XML string into an editable layout
 * document plus a report. Returns `{ error }` when the file is not
 * a Blogger template — never a guessed import.
 */
export function parseBloggerXml(
  xml: string,
): { doc: LayoutDocument; report: BloggerImportReport } | { error: string } {
  const parser = new DOMParser();
  const parsed = parser.parseFromString(xml, "text/xml");
  if (parsed.getElementsByTagName("parsererror").length > 0) {
    return { error: "That file is not valid XML, so it cannot be a Blogger template." };
  }
  const root = parsed.documentElement;
  if (!root || root.tagName !== "html") {
    return { error: "Not a Blogger template: the root element is not <html>." };
  }
  const hasBloggerAttr = Array.from(root.attributes).some(
    (a) => a.name.startsWith("b:") || a.name.startsWith("xmlns:b"),
  );
  // Real templates do not always put `b:skin` under `<head>`: the
  // Azuranook template (Dec 2026) has its `<head>` tags escaped as
  // text while `<b:skin>` and `<b:template-skin>` sit as direct
  // children of `<html>`, so a head-only lookup loses the whole
  // skin. Search the whole document instead — same as the Rust
  // importer's `find_anywhere`.
  const skinEl = parsed.getElementsByTagName("b:skin")[0];
  if (!hasBloggerAttr && !skinEl) {
    return {
      error:
        "Not a Blogger template: no Blogger markers found — no b:* attributes and no <b:skin>. This looks like plain HTML.",
    };
  }
  const sectionEls = Array.from(parsed.getElementsByTagName("b:section"));
  if (sectionEls.length === 0) {
    return { error: "Not a Blogger template: no <b:section> found — a template needs at least one section to lay out." };
  }
  // The blog's own title: the `og:title` meta content when the
  // template carries one, else the first literal `<title>` whose
  // text is non-empty and holds no `data:` reference. `og:title`
  // wins because a Blogger template's `<title>` is usually dynamic
  // (`<data:blog.pageTitle/>`) or conditional (an error-page branch
  // titled "Page not found"), while `og:title` is the title the blog
  // owner set for the site. Same rule as the Rust importer.
  let name = "Imported Blogger theme";
  const metas = Array.from(parsed.getElementsByTagName("meta"));
  const ogTitle = metas.find((m) => m.getAttribute("property") === "og:title");
  const ogContent = ogTitle?.getAttribute("content")?.trim();
  if (ogContent) {
    name = ogContent;
  } else {
    const titles = Array.from(parsed.getElementsByTagName("title"));
    const literal = titles.find(
      (t) => {
        const text = t.textContent?.trim() ?? "";
        return text !== "" && !text.includes("data:");
      },
    );
    const literalText = literal?.textContent?.trim();
    if (literalText) name = literalText;
  }

  // Expression inventory: counted, never run.
  let expressions = 0;
  const all = Array.from(parsed.getElementsByTagName("*"));
  for (const el of all) {
    if (el.tagName === "b:if" || el.tagName === "b:loop") expressions += 1;
    if (el.tagName.startsWith("data:")) expressions += 1;
    for (const attr of Array.from(el.attributes)) {
      if (attr.name.startsWith("expr:")) expressions += 1;
    }
  }

  const skinCss = skinEl?.textContent ?? "";
  const variables = parseSkinVariables(skinCss);
  const hasTemplateSkin = parsed.getElementsByTagName("b:template-skin").length > 0;

  const sections: WidgetSection[] = [];
  const widgetReports: BloggerWidgetReport[] = [];
  const warnings: string[] = [];
  let supported = 0;
  let partial = 0;
  let placeholder = 0;
  let passthrough = 0;
  const serializer = new XMLSerializer();

  for (const sectionEl of sectionEls) {
    const widgets: WidgetInstance[] = [];
    for (const widgetEl of childElements(sectionEl, "b:widget")) {
      const id = widgetEl.getAttribute("id") ?? "";
      const bloggerType = widgetEl.getAttribute("type") ?? "";
      const title = widgetEl.getAttribute("title") ?? "";
      const locked = widgetEl.getAttribute("locked") === "true" || widgetEl.getAttribute("locked") === "yes";
      const visible = widgetEl.getAttribute("visible") !== "false";
      const settings: Record<string, unknown> = {};
      const settingsEl = directChild(widgetEl, "b:widget-settings");
      if (settingsEl) {
        // A LinkList's `link-N` / `text-N` pairs are not kept as
        // separate settings: they become the link list's `links`
        // value — one link per line, `title, url` — which is the
        // shape the editor shows. The export expands `links` back
        // into pairs, so the round-trip holds.
        const linkPairs: { n: number; text: string; url: string }[] = [];
        if (bloggerType === "LinkList") {
          const raw: Record<string, string> = {};
          for (const settingEl of childElements(settingsEl, "b:widget-setting")) {
            const settingName = settingEl.getAttribute("name");
            if (settingName) raw[settingName] = settingEl.textContent?.trim() ?? "";
          }
          for (const [settingName, url] of Object.entries(raw)) {
            const match = /^link-(\d+)$/.exec(settingName);
            if (match) {
              linkPairs.push({
                n: Number(match[1]),
                text: raw[`text-${match[1]}`] ?? "",
                url,
              });
            }
          }
          linkPairs.sort((a, b) => a.n - b.n);
        }
        for (const settingEl of childElements(settingsEl, "b:widget-setting")) {
          const settingName = settingEl.getAttribute("name");
          if (settingName) {
            if (
              bloggerType === "LinkList" &&
              (/^link-\d+$/.test(settingName) || /^text-\d+$/.test(settingName))
            ) {
              continue;
            }
            settings[translateSettingName(bloggerType, settingName)] = parseSettingValue(
              settingEl.textContent?.trim() ?? "",
            );
          }
        }
        if (linkPairs.length > 0) {
          settings.links = linkPairs.map((p) => `${p.text}, ${p.url}`).join("\n");
        }
      }
      // Self-hosting rule (Dec 2026): the Azuranook logo is the
      // blog's own header image and ships with the replica theme,
      // so it points at the local copy. Any other remote image
      // still points at a third party — this browser-side import
      // cannot download it, so the report says so below.
      if (
        (bloggerType === "Header" || bloggerType === "Image") &&
        settings.imageUrl === AZURANOOK_LOGO_URL
      ) {
        settings.imageUrl = AZURANOOK_LOGO_LOCAL;
      }
      const mapping = lookupGadget(bloggerType);
      let kind: WidgetKind;
      let status: MappingStatus;
      let note: string;
      if (mapping && mapping.kind) {
        kind = mapping.kind;
        status = mapping.status;
        note = mapping.note;
      } else if (mapping) {
        kind = "blogger-raw";
        status = "passthrough";
        note = mapping.note;
      } else {
        kind = "blogger-raw";
        status = "passthrough";
        note = `"${bloggerType}" is not a gadget Wordless knows — kept as-is, shows nothing here, and comes back unchanged on export.`;
      }
      if (status === "supported") supported += 1;
      else if (status === "partial") partial += 1;
      else if (status === "placeholder") placeholder += 1;
      else passthrough += 1;
      if (kind === "blogger-raw") {
        warnings.push(
          `Gadget "${id}" (${bloggerType}) has no Wordless version — kept as-is in the layout; it shows nothing on the site but comes back on export.`,
        );
      }
      if (
        typeof settings.imageUrl === "string" &&
        /^https?:\/\//.test(settings.imageUrl)
      ) {
        warnings.push(
          `Gadget "${id}" (${bloggerType}) shows an image from ${settings.imageUrl} — the import cannot download it. Download it into Media and update the widget to the local copy.`,
        );
      }
      if (!visible) {
        warnings.push(
          `Gadget "${id}" (${bloggerType}) was hidden in Blogger — it is imported hidden and will not show until you make it visible.`,
        );
      }
      widgetReports.push({
        bloggerId: id,
        bloggerType,
        wordlessKind: kind,
        status,
        note,
      });
      widgets.push({
        id,
        kind,
        title,
        settings,
        locked: locked || kind === "blog-posts",
        bloggerType: bloggerType || undefined,
        bloggerRaw: kind === "blogger-raw" ? serializer.serializeToString(widgetEl) : undefined,
      });
    }
    const maxWidgets = sectionEl.getAttribute("maxwidgets");
    sections.push({
      id: sectionEl.getAttribute("id") ?? "",
      name: sectionEl.getAttribute("name") ?? sectionEl.getAttribute("id") ?? "",
      class: sectionEl.getAttribute("class") ?? undefined,
      maxWidgets: maxWidgets ? Number(maxWidgets) || undefined : undefined,
      showAddElement: sectionEl.getAttribute("showaddelement") !== "no",
      widgets,
    });
  }

  let doc: LayoutDocument = { sections };
  if (!sections.flatMap((s) => s.widgets).some((w) => w.kind === "blog-posts")) {
    warnings.push(
      "This template has no Blog widget, so a blog posts widget was added to the main section — a site needs one to show its posts.",
    );
    const target =
      sections.find((s) => s.id === "main" || s.class === "main") ?? sections[0];
    if (target) {
      target.widgets.unshift({
        id: "Blog1",
        kind: "blog-posts",
        title: "",
        settings: {},
        locked: true,
        bloggerType: "Blog",
      });
    }
  }
  if (expressions > 0) {
    warnings.push(
      `The template contains ${expressions} Blogger expressions (b:if, b:loop, data:…) — none of them were converted. The generated templates use the standard Wordless post loop instead; check the home and single-post pages after import.`,
    );
  }
  if (hasTemplateSkin) {
    warnings.push(
      "The template has a <b:template-skin> block (conditional CSS for Blogger's own layout modes). It was not imported — Wordless layouts use the theme tokens instead.",
    );
  }
  if (sections.flatMap((s) => s.widgets).length === 0) {
    doc = defaultLayoutDocument();
  }

  return {
    doc,
    report: {
      name,
      sections: sections.length,
      widgetsTotal: widgetReports.length,
      supported,
      partial,
      placeholder,
      passthrough,
      widgets: widgetReports,
      warnings,
      expressionsNotConverted: expressions,
      variables,
    },
  };
}

function escapeAttr(value: string): string {
  return value.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function escapeText(value: string): string {
  return value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function bloggerSettingName(kind: WidgetKind, key: string): string {
  switch (`${kind}:${key}`) {
    case "labels:showCounts":
      return "showFreqNumbers";
    case "popular-posts:count":
    case "recent-posts:count":
    case "feed:count":
      return "numItemsToShow";
    case "ad-slot:clientId":
      return "adClientId";
    case "ad-slot:slotId":
      return "adSlotId";
    case "header:imageUrl":
      return "displayUrl";
    case "header:logoWidth":
      return "displayWidth";
    case "header:logoHeight":
      return "displayHeight";
    case "image:imageUrl":
      return "displayUrl";
    case "image:linkUrl":
      return "link";
    case "blog-posts:dateFormat":
      return "timestampLabel";
    default:
      return key;
  }
}

/**
 * Expand a LinkList's `links` value — one link per line, `title,
 * url` — back into Blogger's `link-N` / `text-N` pairs. The import
 * folds the pairs into `links`; the export unfolds them, so a
 * re-import finds the same links. Same rule as the Rust exporter.
 */
function linklistPairs(links: string): { name: string; value: string }[] {
  const out: { name: string; value: string }[] = [];
  links.split("\n").forEach((line, i) => {
    const trimmed = line.trim();
    if (trimmed === "") return;
    const comma = trimmed.indexOf(",");
    const text = comma >= 0 ? trimmed.slice(0, comma).trim() : trimmed;
    const url = comma >= 0 ? trimmed.slice(comma + 1).trim() : "";
    out.push({ name: `text-${i}`, value: text });
    out.push({ name: `link-${i}`, value: url });
  });
  return out;
}

/**
 * Export a layout document back to Blogger XML, with a report of
 * what did not round-trip cleanly. Same rules as the Rust exporter:
 * passthrough widgets go back verbatim; Wordless-native widgets
 * become HTML gadgets holding a comment (lossy, and reported).
 */
export function exportBloggerXml(
  doc: LayoutDocument,
  name: string,
  variables: BloggerSkinVariable[] = [],
  skinCss = "",
): { xml: string; warnings: string[]; lossyWidgets: string[]; passthroughWidgets: string[] } {
  const warnings: string[] = [];
  const lossyWidgets: string[] = [];
  const passthroughWidgets: string[] = [];
  const lines: string[] = [];
  lines.push('<?xml version="1.0" encoding="UTF-8" ?>');
  lines.push("<!DOCTYPE html>");
  lines.push(
    '<html b:version="2" b:layoutsVersion="3" b:defaultwidgetversion="2" b:responsive="true" xmlns:b="http://www.google.com/2005/gml/b" xmlns:data="http://www.google.com/2005/gml/data" xmlns:expr="http://www.google.com/2005/gml/expr">',
  );
  lines.push("<head>");
  lines.push(`<title>${escapeText(name)}</title>`);
  lines.push("<b:skin><![CDATA[");
  for (const v of variables) {
    lines.push(
      `<Variable name="${escapeAttr(v.name)}" description="${escapeAttr(v.description)}" type="${escapeAttr(v.type)}" default="${escapeAttr(v.default)}" value="${escapeAttr(v.value)}"/>`,
    );
  }
  if (skinCss) lines.push(skinCss.replaceAll("]]>", "]]]]><![CDATA[>"));
  lines.push("]]></b:skin>");
  lines.push("</head>");
  lines.push("<body>");
  for (const section of doc.sections) {
    const classAttr = section.class ? ` class="${escapeAttr(section.class)}"` : "";
    lines.push(
      `<b:section id="${escapeAttr(section.id)}" name="${escapeAttr(section.name)}"${classAttr} showaddelement="${section.showAddElement === false ? "no" : "yes"}">`,
    );
    for (const widget of section.widgets) {
      if (widget.bloggerRaw) {
        lines.push(widget.bloggerRaw);
        passthroughWidgets.push(widget.id);
        continue;
      }
      if (widget.bloggerType) {
        lines.push(
          `<b:widget id="${escapeAttr(widget.id)}" type="${escapeAttr(widget.bloggerType)}" locked="${widget.locked ? "true" : "false"}" title="${escapeAttr(widget.title)}">`,
        );
        const entries = Object.entries(widget.settings);
        if (entries.length > 0) {
          lines.push("<b:widget-settings>");
          for (const [key, value] of entries) {
            // A LinkList's `links` unfolds into link-N / text-N
            // pairs; everything else is one setting per line.
            if (widget.kind === "link-list" && key === "links") {
              for (const pair of linklistPairs(String(value))) {
                lines.push(
                  `<b:widget-setting name="${escapeAttr(pair.name)}">${escapeText(pair.value)}</b:widget-setting>`,
                );
              }
              continue;
            }
            // The self-hosted logo goes back to its Blogger URL on
            // export, so the gadget still shows its image there.
            let text = String(value);
            if (key === "imageUrl" && text === AZURANOOK_LOGO_LOCAL) {
              text = AZURANOOK_LOGO_URL;
            }
            lines.push(
              `<b:widget-setting name="${escapeAttr(bloggerSettingName(widget.kind, key))}">${escapeText(text)}</b:widget-setting>`,
            );
          }
          lines.push("</b:widget-settings>");
        }
        lines.push("</b:widget>");
      } else {
        lossyWidgets.push(widget.id);
        lines.push(
          `<b:widget id="${escapeAttr(widget.id)}" type="HTML" locked="false" title="${escapeAttr(widget.title)}">`,
        );
        lines.push("<b:widget-settings>");
        lines.push(
          `<b:widget-setting name="content">${escapeText(
            `<!-- Wordless widget: ${widgetDef(widget.kind).label} "${widget.title}" — exported as an HTML gadget. Its settings did not round-trip to Blogger. -->`,
          )}</b:widget-setting>`,
        );
        lines.push("</b:widget-settings>");
        lines.push("</b:widget>");
      }
    }
    lines.push("</b:section>");
  }
  lines.push("</body>");
  lines.push("</html>");
  if (lossyWidgets.length > 0) {
    warnings.push(
      `${lossyWidgets.length} widget(s) were added in Wordless and have no Blogger gadget, so they exported as HTML gadgets holding a comment (${lossyWidgets.join(", ")}). Their settings did not round-trip.`,
    );
  }
  if (passthroughWidgets.length > 0) {
    warnings.push(
      `${passthroughWidgets.length} gadget(s) with no Wordless version exported back exactly as they came in (${passthroughWidgets.join(", ")}).`,
    );
  }
  warnings.push(
    "The generated Wordless block templates do not export back — Blogger renders from its own template code, which the import never converted. Only the layout (sections and gadgets) and the skin round-trip.",
  );
  return { xml: lines.join("\n") + "\n", warnings, lossyWidgets, passthroughWidgets };
}
