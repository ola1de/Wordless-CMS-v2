/**
 * Theme customizer — TypeScript mirror of the Rust customizer
 * (`crates/wordless-themes/src/customizer.rs`, contract 03 §5) and
 * the theme-pack mapping (`themes/README.md`).
 *
 * One schema drives the admin: every shipped theme declares the same
 * 13 settings in `theme.json` `wordless.customizer`. This module
 * parses that schema, validates it, applies one setting to a
 * `theme.json` settings object exactly the way the Rust
 * `apply_schema_setting` does, and reads a setting's current value
 * back — so the ThemeEditor controls, the live preview and the
 * server-side variation can never drift apart.
 *
 * The mapping (colours/fonts become palette + font-family rows, the
 * rest become literal CSS values in `settings.custom` because the
 * engine emits those as `--wp--custom--*` variables):
 *   accent_color   → palette row `accent`
 *   primary_color  → palette row `primary`
 *   surface_color  → palette row `surface`
 *   ink_color      → palette row `contrast`
 *   headline_font  → fontFamilies row `serif`
 *   body_font      → fontFamilies row `base`
 *   header_layout  → custom `header-direction` + `header-align`
 *                     (inline=row/flex-start, centred=column/center,
 *                      stacked=column/flex-start)
 *   footer_columns → custom `footer-columns` (number 1–4)
 *   show_search    → custom `show-search` ("block"/"none")
 *   show_tagline   → custom `show-tagline` ("block"/"none")
 *   sidebar_position → custom `sidebar-position` ("right"/"left"/"none";
 *                     the worker also reads this as the site-wide
 *                     default sidebar side — a page's stored layout
 *                     choice still wins, contract 05 §5)
 *   content_width  → layout `contentSize` ("720px")
 *   section_spacing → custom `section-gap` ("32px")
 */

export type CustomizerSettingType =
  | "color"
  | "font"
  | "image"
  | "text"
  | "boolean"
  | "select"
  | "number"
  | "range";

export interface CustomizerSetting {
  key: string;
  type: CustomizerSettingType;
  label: string;
  default: unknown;
  section?: string;
  help?: string;
  options?: string[];
  min?: number;
  max?: number;
  step?: number;
}

export type Settings = Record<string, unknown>;

export const RESERVED_CUSTOMIZER_KEYS = ["logo", "siteTitle", "tagline"] as const;

export const CUSTOMIZER_TYPES: Record<string, CustomizerSettingType> = {
  accent_color: "color",
  primary_color: "color",
  surface_color: "color",
  ink_color: "color",
  headline_font: "font",
  body_font: "font",
  header_layout: "select",
  footer_columns: "select",
  sidebar_position: "select",
  show_search: "boolean",
  show_tagline: "boolean",
  content_width: "range",
  section_spacing: "range",
};

export const SELECT_OPTIONS: Record<string, string[]> = {
  header_layout: ["inline", "centred", "stacked"],
  footer_columns: ["1", "2", "3", "4"],
  sidebar_position: ["right", "left", "none"],
};

/** What each shipped theme is for (themes/README.md). */
export const THEME_PURPOSES: Record<string, string> = {
  "wordless-default": "General blog — the Wordless default.",
  journal: "Editorial blog / news — lead story, rule lines, drop caps.",
  campus: "School — the Edu default: notice board, admissions, results.",
  storefront: "Shop — the Market default: product grid, cart.",
  community: "Social — the Socio default: profiles, feed, members.",
  portfolio: "Portfolio + social — title-led work grid, no sidebar.",
  "blank-canvas": "Minimal starter — no opinionated sections, no sidebar.",
};

export function themePurpose(slug: string): string {
  return THEME_PURPOSES[slug] ?? "Custom theme.";
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * Read the declared customizer schema out of a theme.json object.
 * Returns [] when the theme declares none (a classic theme, or a
 * theme.json without `wordless.customizer`).
 */
export function parseCustomizerSchema(themeJson: unknown): CustomizerSetting[] {
  if (!isRecord(themeJson)) return [];
  const wordless = themeJson.wordless;
  if (!isRecord(wordless)) return [];
  const schema = wordless.customizer;
  if (!Array.isArray(schema)) return [];
  return schema
    .filter((s): s is Record<string, unknown> => isRecord(s) && typeof s.key === "string" && typeof s.type === "string")
    .map((s) => ({
      key: s.key as string,
      type: s.type as CustomizerSettingType,
      label: typeof s.label === "string" ? s.label : (s.key as string),
      default: s.default,
      section: typeof s.section === "string" ? s.section : undefined,
      help: typeof s.help === "string" ? s.help : undefined,
      options: Array.isArray(s.options) ? s.options.filter((o): o is string => typeof o === "string") : undefined,
      min: typeof s.min === "number" ? s.min : undefined,
      max: typeof s.max === "number" ? s.max : undefined,
      step: typeof s.step === "number" ? s.step : undefined,
    }));
}

/**
 * Validate a parsed schema (contract 03 §5.1–§5.2). Returns the list
 * of issues; an empty list means the schema is valid. Mirrors the
 * Rust `validate_customizer_schema` and the golden harness.
 */
export function validateCustomizerSchema(settings: unknown): string[] {
  const issues: string[] = [];
  if (!Array.isArray(settings)) return ["theme_customizer_missing: customizer must be an array (possibly [])"];
  const seen = new Set<string>();
  for (const s of settings) {
    if (!isRecord(s)) {
      issues.push("theme_customizer_bad_setting: setting must be an object");
      continue;
    }
    const key = typeof s.key === "string" ? s.key : "";
    if (!/^[a-z][a-z0-9_]{0,39}$/.test(key)) issues.push(`theme_customizer_bad_key: "${key}"`);
    if (seen.has(key)) issues.push(`theme_customizer_duplicate_key: "${key}"`);
    seen.add(key);
    if ((RESERVED_CUSTOMIZER_KEYS as readonly string[]).includes(key)) issues.push(`theme_customizer_reserved_key: "${key}"`);
    const type = s.type as string;
    if (!["color", "font", "image", "text", "boolean", "select", "number", "range"].includes(type)) {
      issues.push(`theme_customizer_bad_type: "${type}"`);
      continue;
    }
    if (!("default" in s)) {
      issues.push(`theme_customizer_no_default: "${key}"`);
      continue;
    }
    if (type === "color" && (typeof s.default !== "string" || !/^#[0-9A-Fa-f]{6}$/.test(s.default))) {
      issues.push(`theme_customizer_bad_default: "${key}" colour must be #RRGGBB`);
    }
    if (type === "boolean" && typeof s.default !== "boolean") {
      issues.push(`theme_customizer_bad_default: "${key}" boolean must be true/false`);
    }
    if (type === "select" && Array.isArray(s.options) && !s.options.includes(s.default)) {
      issues.push(`theme_customizer_bad_default: "${key}" default is not one of its options`);
    }
    if (type === "range" && typeof s.default === "number") {
      if (typeof s.min === "number" && s.default < s.min) issues.push(`theme_customizer_bad_default: "${key}" default below min`);
      if (typeof s.max === "number" && s.default > s.max) issues.push(`theme_customizer_bad_default: "${key}" default above max`);
    }
  }
  return issues;
}

function cloneSettings(settings: Settings): Settings {
  return JSON.parse(JSON.stringify(settings)) as Settings;
}

function sectionOf(settings: Settings, section: string): Record<string, unknown> {
  const value = settings[section];
  return isRecord(value) ? value : {};
}

function setPaletteRow(settings: Settings, slug: string, color: string): void {
  const colorSection = sectionOf(settings, "color");
  const rows = Array.isArray(colorSection.palette) ? [...(colorSection.palette as Array<Record<string, unknown>>)] : [];
  const idx = rows.findIndex((r) => isRecord(r) && r.slug === slug);
  if (idx >= 0) rows[idx] = { ...rows[idx], color };
  else rows.push({ slug, color, name: slug });
  settings.color = { ...colorSection, palette: rows };
}

function setFontFamily(settings: Settings, slug: string, stack: string): void {
  const typo = sectionOf(settings, "typography");
  const rows = Array.isArray(typo.fontFamilies) ? [...(typo.fontFamilies as Array<Record<string, unknown>>)] : [];
  const idx = rows.findIndex((r) => isRecord(r) && r.slug === slug);
  if (idx >= 0) rows[idx] = { ...rows[idx], fontFamily: stack };
  else rows.push({ slug, fontFamily: stack, name: slug });
  settings.typography = { ...typo, fontFamilies: rows };
}

function setCustom(settings: Settings, key: string, value: unknown): void {
  const custom = sectionOf(settings, "custom");
  settings.custom = { ...custom, [key]: value };
}

/**
 * Apply one customizer setting to a settings object, exactly as the
 * Rust `apply_schema_setting` does. Returns a NEW settings object;
 * the input is never mutated, and a bad key/value throws before
 * anything is applied (never half-applied).
 */
export function applyCustomizerSetting(settings: Settings, key: string, value: unknown): Settings {
  const next = cloneSettings(settings);
  switch (key) {
    case "accent_color":
    case "primary_color":
    case "surface_color":
    case "ink_color": {
      if (typeof value !== "string" || !/^#[0-9A-Fa-f]{6}$/.test(value)) {
        throw new Error(`${key} must be a #RRGGBB colour`);
      }
      const slug = key === "accent_color" ? "accent" : key === "primary_color" ? "primary" : key === "surface_color" ? "surface" : "contrast";
      setPaletteRow(next, slug, value);
      return next;
    }
    case "headline_font":
    case "body_font": {
      if (typeof value !== "string" || value === "") {
        throw new Error(`${key} must be a font stack string`);
      }
      setFontFamily(next, key === "headline_font" ? "serif" : "base", value);
      return next;
    }
    case "header_layout": {
      const pair =
        value === "inline"
          ? ["row", "flex-start"]
          : value === "centred"
            ? ["column", "center"]
            : value === "stacked"
              ? ["column", "flex-start"]
              : null;
      if (pair === null) throw new Error("header_layout must be inline, centred or stacked");
      setCustom(next, "header-direction", pair[0]);
      setCustom(next, "header-align", pair[1]);
      return next;
    }
    case "footer_columns": {
      const n = typeof value === "number" ? value : typeof value === "string" ? parseInt(value, 10) : NaN;
      if (!Number.isInteger(n) || n < 1 || n > 4) throw new Error("footer_columns must be 1, 2, 3 or 4");
      setCustom(next, "footer-columns", n);
      return next;
    }
    case "show_search":
    case "show_tagline": {
      if (typeof value !== "boolean") throw new Error(`${key} must be a boolean`);
      setCustom(next, key === "show_search" ? "show-search" : "show-tagline", value ? "block" : "none");
      return next;
    }
    case "sidebar_position": {
      if (value !== "right" && value !== "left" && value !== "none") {
        throw new Error("sidebar_position must be right, left or none");
      }
      setCustom(next, "sidebar-position", value);
      return next;
    }
    case "content_width": {
      if (typeof value !== "number" || !Number.isInteger(value) || value < 560 || value > 880) {
        throw new Error("content_width must be 560-880");
      }
      next.layout = { ...sectionOf(next, "layout"), contentSize: `${value}px` };
      return next;
    }
    case "section_spacing": {
      if (typeof value !== "number" || !Number.isInteger(value) || value < 16 || value > 64) {
        throw new Error("section_spacing must be 16-64");
      }
      setCustom(next, "section-gap", `${value}px`);
      return next;
    }
    default:
      throw new Error(`unknown customizer setting "${key}"`);
  }
}

function paletteColor(settings: Settings, slug: string): string | undefined {
  const rows = sectionOf(settings, "color").palette;
  if (!Array.isArray(rows)) return undefined;
  const row = rows.find((r): r is Record<string, unknown> => isRecord(r) && r.slug === slug);
  return typeof row?.color === "string" ? row.color : undefined;
}

function fontStack(settings: Settings, slug: string): string | undefined {
  const rows = sectionOf(settings, "typography").fontFamilies;
  if (!Array.isArray(rows)) return undefined;
  const row = rows.find((r): r is Record<string, unknown> => isRecord(r) && r.slug === slug);
  return typeof row?.fontFamily === "string" ? row.fontFamily : undefined;
}

function pxNumber(value: unknown): number | undefined {
  if (typeof value === "number") return value;
  if (typeof value === "string") {
    const n = parseInt(value, 10);
    return Number.isNaN(n) ? undefined : n;
  }
  return undefined;
}

/**
 * Read a setting's current value back out of a settings object (the
 * inverse of `applyCustomizerSetting`). `fallback` is the schema
 * default, used when the settings carry nothing for the key.
 */
export function customizerSettingValue(settings: Settings, key: string, fallback: unknown): unknown {
  const custom = sectionOf(settings, "custom");
  switch (key) {
    case "accent_color":
      return paletteColor(settings, "accent") ?? fallback;
    case "primary_color":
      return paletteColor(settings, "primary") ?? fallback;
    case "surface_color":
      return paletteColor(settings, "surface") ?? fallback;
    case "ink_color":
      return paletteColor(settings, "contrast") ?? fallback;
    case "headline_font":
      return fontStack(settings, "serif") ?? fallback;
    case "body_font":
      return fontStack(settings, "base") ?? fallback;
    case "header_layout": {
      const dir = custom["header-direction"];
      const align = custom["header-align"];
      if (dir === "row" && align === "flex-start") return "inline";
      if (dir === "column" && align === "center") return "centred";
      if (dir === "column" && align === "flex-start") return "stacked";
      return fallback;
    }
    case "footer_columns":
      return typeof custom["footer-columns"] === "number" ? String(custom["footer-columns"]) : fallback;
    case "show_search":
      return custom["show-search"] === undefined ? fallback : custom["show-search"] === "block";
    case "show_tagline":
      return custom["show-tagline"] === undefined ? fallback : custom["show-tagline"] === "block";
    case "sidebar_position":
      return typeof custom["sidebar-position"] === "string" ? custom["sidebar-position"] : fallback;
    case "content_width":
      return pxNumber(sectionOf(settings, "layout").contentSize) ?? fallback;
    case "section_spacing":
      return pxNumber(custom["section-gap"]) ?? fallback;
    default:
      return fallback;
  }
}

export interface ThemeWidgetArea {
  region: string;
  /** Widget-area names the theme declares in this region. */
  areas: string[];
  /** False when the theme explicitly declares no sidebar (`sidebar: null`). */
  declared: boolean;
}

/**
 * The theme's declared widget areas, from `theme.json`
 * `wordless.regions`. A `null` region (portfolio / blank-canvas
 * sidebar) is reported as declared: false with no areas — silence
 * is not a declaration (contract 03 §4).
 */
export function themeWidgetAreas(themeJson: unknown): ThemeWidgetArea[] {
  if (!isRecord(themeJson) || !isRecord(themeJson.wordless)) return [];
  const regions = themeJson.wordless.regions;
  if (!isRecord(regions)) return [];
  return Object.entries(regions).map(([region, value]) => {
    if (value === null) return { region, areas: [], declared: false };
    if (!isRecord(value)) return { region, areas: [], declared: false };
    const areas = Array.isArray(value.areas) ? value.areas.filter((a): a is string => typeof a === "string") : [];
    return { region, areas, declared: true };
  });
}

export interface ThemeSuiteSlot {
  suite: string;
  templates: string[];
  areas: string[];
}

/** Suite-variant slots from `theme.json` `wordless.suites`. */
export function themeSuiteSlots(themeJson: unknown): ThemeSuiteSlot[] {
  if (!isRecord(themeJson) || !isRecord(themeJson.wordless)) return [];
  const suites = themeJson.wordless.suites;
  if (!isRecord(suites)) return [];
  return Object.entries(suites).map(([suite, value]) => {
    if (!isRecord(value)) return { suite, templates: [], areas: [] };
    const templates = Array.isArray(value.templates) ? value.templates.filter((t): t is string => typeof t === "string") : [];
    const areas = Array.isArray(value.areas) ? value.areas.filter((a): a is string => typeof a === "string") : [];
    return { suite, templates, areas };
  });
}

/**
 * The theme's default sidebar side: the variation's
 * `settings.custom.sidebar-position` wins, else the theme.json
 * default; undefined when neither declares one. Mirrors the Rust
 * `sidebar_position_default` — the worker reads this for layout
 * resolution.
 */
export function sidebarPositionDefault(themeJson: unknown, variationSettings?: Settings | null): string | undefined {
  const customs: Array<Record<string, unknown>> = [];
  if (variationSettings) customs.push(sectionOf(variationSettings, "custom"));
  if (isRecord(themeJson) && isRecord(themeJson.settings)) customs.push(sectionOf(themeJson.settings as Settings, "custom"));
  for (const custom of customs) {
    const pos = custom["sidebar-position"];
    if (pos === "right" || pos === "left" || pos === "none") return pos;
  }
  return undefined;
}
