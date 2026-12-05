/**
 * Themes + Customizer (§6.3).
 *
 * Lists installed themes (import, activate, delete) and a customizer
 * for the ACTIVE block theme: colour palette, font sizes, font
 * families, spacing scale, layout, and per-block styles — with a
 * LIVE preview that updates as you type (no save-and-refresh), preset
 * palettes, and one-click reset with undo. Saving writes a variation
 * via the API; the server-side preview token renders the public site
 * with unsaved overrides in an iframe.
 *
 * Theme settings (03 §5): when the active theme declares a
 * `wordless.customizer` schema, its settings render as typed
 * controls (colour, font, select, range, toggle) driven by that
 * schema — applied through the same mapping as the Rust
 * `apply_schema_setting` (`admin/src/lib/themeCustomizer.ts`), so
 * the admin and the server agree. Each installed theme also has a
 * Preview card (palette, layouts, widget areas, suite slots) that
 * shows what the theme ships without activating it — cross-theme
 * iframe preview is not possible (preview tokens apply to the active
 * theme only), so the card previews the theme's tokens and structure
 * instead. The active theme's widget areas are listed with a link to
 * the Layout editor, where they are filled.
 *
 * Full site-template editing is out of scope — templates are edited
 * by importing a new theme version.
 */
import { useEffect, useRef, useState } from "react";
import { api, ApiError } from "../lib/api";
import type { ThemeDetail, ThemeRecord, ThemeVariation } from "../lib/types";
import {
  applyCustomizerSetting,
  customizerSettingValue,
  parseCustomizerSchema,
  themePurpose,
  themeSuiteSlots,
  themeWidgetAreas,
  validateCustomizerSchema,
  type CustomizerSetting,
} from "../lib/themeCustomizer";
import { Alert, Badge, Button, Card, EmptyState, Input, Select, Skeleton, Toggle } from "../components/elements";
import { LayoutDiagram } from "../components/LayoutDiagram";
import type { HeaderFooterConfig, LayoutsResponse } from "../lib/layouts";

type Settings = Record<string, unknown>;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function asArray(value: unknown): Array<Record<string, unknown>> {
  return Array.isArray(value) ? value.filter((v): v is Record<string, unknown> => isRecord(v)) : [];
}

function str(value: unknown, fallback = ""): string {
  return typeof value === "string" ? value : fallback;
}

function mergeSettings(base: Settings, over: Settings): Settings {
  const merged: Settings = { ...base };
  for (const [section, value] of Object.entries(over)) {
    const baseSection = isRecord(merged[section]) ? { ...(merged[section] as Settings) } : {};
    if (!isRecord(value)) {
      merged[section] = value;
      continue;
    }
    const nextSection: Settings = { ...baseSection };
    for (const [key, val] of Object.entries(value)) {
      if (Array.isArray(val)) {
        const baseArr = asArray(baseSection[key]);
        const mergedArr = [...baseArr];
        for (const row of asArray(val)) {
          const slug = str(row.slug);
          const idx = mergedArr.findIndex((r) => str(r.slug) === slug);
          if (idx >= 0) mergedArr[idx] = { ...mergedArr[idx], ...row };
          else mergedArr.push(row);
        }
        nextSection[key] = mergedArr;
      } else {
        nextSection[key] = val;
      }
    }
    merged[section] = nextSection;
  }
  return merged;
}

function sectionOf(settings: Settings, section: string): Record<string, unknown> {
  return isRecord(settings[section]) ? (settings[section] as Record<string, unknown>) : {};
}

function listOf(settings: Settings, section: string, key: string): Array<Record<string, unknown>> {
  return asArray(sectionOf(settings, section)[key]);
}

function setList(settings: Settings, section: string, key: string, rows: Array<Record<string, unknown>>): Settings {
  return { ...settings, [section]: { ...sectionOf(settings, section), [key]: rows } };
}

function setLayout(settings: Settings, key: string, value: string): Settings {
  return { ...settings, layout: { ...sectionOf(settings, "layout"), [key]: value } };
}

/** Set a nested value by path, e.g. ["styles","blocks","core/heading","color","text"]. */
function setNested(settings: Settings, path: string[], value: string): Settings {
  if (path.length === 0) return settings;
  const [head, ...rest] = path as [string, ...string[]];
  if (rest.length === 0) return { ...settings, [head]: value };
  const child = isRecord(settings[head]) ? (settings[head] as Settings) : {};
  return { ...settings, [head]: setNested(child, rest, value) };
}

function getNested(settings: Settings, path: string[]): string {
  let cur: unknown = settings;
  for (const p of path) {
    if (!isRecord(cur)) return "";
    cur = cur[p];
  }
  return typeof cur === "string" ? cur : "";
}

function paletteColour(settings: Settings, slug: string, fallback: string): string {
  const row = listOf(settings, "color", "palette").find((r) => str(r.slug) === slug);
  const c = str(row?.color);
  return /^#[0-9a-fA-F]{6}$/.test(c) ? c : fallback;
}

/** Designed preset palettes — each sets the six theme.json palette slugs. */
const PRESETS: Array<{ name: string; desc: string; colours: Record<string, string> }> = [
  { name: "Deep Teal", desc: "The Wordless signature.", colours: { base: "#FFFFFF", contrast: "#122019", primary: "#0D9488", secondary: "#64748B", accent: "#0F766E", surface: "#F8FAFC" } },
  { name: "Ocean", desc: "Clean corporate blue.", colours: { base: "#FFFFFF", contrast: "#0D1B33", primary: "#2563EB", secondary: "#64748B", accent: "#1D4ED8", surface: "#EFF4FD" } },
  { name: "Forest", desc: "Deep greens, warm paper.", colours: { base: "#FFFFFF", contrast: "#0E2417", primary: "#15803D", secondary: "#64748B", accent: "#166534", surface: "#F0F7F1" } },
  { name: "Sunset", desc: "Warm amber energy.", colours: { base: "#FFFFFF", contrast: "#2B1C07", primary: "#D97706", secondary: "#78716C", accent: "#92400E", surface: "#FDF6EC" } },
];

interface PresetListProps {
  title: string;
  rows: Array<Record<string, unknown>>;
  valueField: "color" | "size" | "fontFamily";
  valueLabel: string;
  onChange: (rows: Array<Record<string, unknown>>) => void;
}

function PresetList({ title, rows, valueField, valueLabel, onChange }: PresetListProps): React.ReactElement {
  const update = (index: number, field: string, value: string): void => {
    onChange(rows.map((row, i) => (i === index ? { ...row, [field]: value } : row)));
  };
  const remove = (index: number): void => onChange(rows.filter((_, i) => i !== index));
  const add = (): void => onChange([...rows, { slug: "", [valueField]: "", name: "" }]);
  return (
    <Card title={title}>
      {rows.length === 0 ? (
        <p className="muted">No entries yet.</p>
      ) : (
        rows.map((row, i) => (
          <div key={i} className="preset-row">
            <Input label="Slug" value={str(row.slug)} onChange={(e) => update(i, "slug", e.target.value)} />
            {valueField === "color" ? (
              <span className="colour-field">
                <input type="color" value={/^#[0-9a-fA-F]{6}$/.test(str(row.color)) ? str(row.color) : "#000000"} onChange={(e) => update(i, "color", e.target.value)} aria-label={`Colour for ${str(row.slug) || `row ${i + 1}`}`} />
              </span>
            ) : null}
            <Input label={valueLabel} value={str(row[valueField])} onChange={(e) => update(i, valueField, e.target.value)} />
            <Input label="Name" value={str(row.name)} onChange={(e) => update(i, "name", e.target.value)} />
            <Button size="small" variant="danger" icon="trash" aria-label={`Remove ${str(row.slug) || "entry"}`} onClick={() => remove(i)}>Remove</Button>
          </div>
        ))
      )}
      <Button size="small" icon="plus" onClick={add}>Add entry</Button>
    </Card>
  );
}

/** One schema-driven settings section (03 §5): typed controls for the
 *  theme's declared `wordless.customizer` settings, grouped by the
 *  schema's own `section`. Values come from `customizerSettingValue`
 *  (the current effective settings) and changes go through
 *  `onApply`, which applies the Rust mapping — the raw palette /
 *  font / spacing lists below stay as the escape hatch. */
function ThemeSettingsCard({
  schema,
  settings,
  fontStacks,
  onApply,
}: {
  schema: CustomizerSetting[];
  settings: Settings;
  fontStacks: string[];
  onApply: (key: string, value: unknown) => void;
}): React.ReactElement {
  const groups: Array<{ section: string; settings: CustomizerSetting[] }> = [];
  for (const s of schema) {
    const section = s.section ?? "Settings";
    const group = groups.find((g) => g.section === section);
    if (group) group.settings.push(s);
    else groups.push({ section, settings: [s] });
  }
  return (
    <>
      {groups.map((group) => (
        <Card key={group.section} title={group.section} sub="Declared by this theme — these are the settings the theme is built to honour.">
          {group.settings.map((s) => {
            const value = customizerSettingValue(settings, s.key, s.default);
            if (s.type === "color") {
              const hex = typeof value === "string" && /^#[0-9a-fA-F]{6}$/.test(value) ? value : "#000000";
              return (
                <div key={s.key} className="field">
                  <label htmlFor={`schema-${s.key}`}>{s.label}</label>
                  <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
                    <input
                      id={`schema-${s.key}`}
                      type="color"
                      value={hex}
                      onChange={(e) => onApply(s.key, e.target.value)}
                      aria-label={s.label}
                    />
                    <Input
                      label={`${s.label} (hex)`}
                      value={hex}
                      onChange={(e) => onApply(s.key, e.target.value)}
                    />
                  </div>
                  {s.help !== undefined ? <span className="hint">{s.help}</span> : null}
                </div>
              );
            }
            if (s.type === "font") {
              const stack = typeof value === "string" ? value : "";
              const options = fontStacks.includes(stack) ? fontStacks : [stack, ...fontStacks].filter((x) => x !== "");
              return (
                <Select key={s.key} label={s.label} value={stack} hint={s.help} onChange={(e) => onApply(s.key, e.target.value)}>
                  {options.map((opt) => (
                    <option key={opt} value={opt}>{opt}</option>
                  ))}
                </Select>
              );
            }
            if (s.type === "select") {
              return (
                <Select key={s.key} label={s.label} value={typeof value === "string" ? value : String(s.default ?? "")} hint={s.help} onChange={(e) => onApply(s.key, e.target.value)}>
                  {(s.options ?? []).map((opt) => (
                    <option key={opt} value={opt}>{opt}</option>
                  ))}
                </Select>
              );
            }
            if (s.type === "range") {
              const num = typeof value === "number" ? value : typeof s.default === "number" ? s.default : s.min ?? 0;
              return (
                <div key={s.key} className="field">
                  <label htmlFor={`schema-${s.key}`}>{s.label} — {num}px</label>
                  <input
                    id={`schema-${s.key}`}
                    type="range"
                    min={s.min}
                    max={s.max}
                    step={s.step ?? 1}
                    value={num}
                    onChange={(e) => onApply(s.key, Number(e.target.value))}
                    aria-label={s.label}
                  />
                  {s.help !== undefined ? <span className="hint">{s.help}</span> : null}
                </div>
              );
            }
            if (s.type === "boolean") {
              return (
                <Toggle key={s.key} label={s.label} checked={value === true} onChange={(checked) => onApply(s.key, checked)} />
              );
            }
            return (
              <Input
                key={s.key}
                label={s.label}
                value={typeof value === "string" || typeof value === "number" ? String(value) : ""}
                hint={s.help}
                onChange={(e) => onApply(s.key, s.type === "number" ? Number(e.target.value) : e.target.value)}
              />
            );
          })}
        </Card>
      ))}
    </>
  );
}

export function ThemeEditorPage(): React.ReactElement {
  const [themes, setThemes] = useState<ThemeRecord[] | null>(null);
  const [activeSlug, setActiveSlug] = useState<string | null>(null);
  const [detail, setDetail] = useState<ThemeDetail | null>(null);
  const [variation, setVariation] = useState<ThemeVariation | null>(null);
  const [settings, setSettings] = useState<Settings>({});
  const [variationName, setVariationName] = useState("Custom");
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [previewExpires, setPreviewExpires] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [working, setWorking] = useState(false);
  const [undoSnapshot, setUndoSnapshot] = useState<Settings | null>(null);
  // Layouts (Package B, 05 §8–§10): the active theme's layouts and
  // the header/footer builder config.
  const [layouts, setLayouts] = useState<LayoutsResponse | null>(null);
  const [headerFooter, setHeaderFooter] = useState<HeaderFooterConfig | null>(null);
  const [hfSaving, setHfSaving] = useState(false);
  // Per-theme preview (03 §5): the detail of the theme being previewed
  // from the list — tokens, layouts and widget areas, without activating.
  const [previewTheme, setPreviewTheme] = useState<ThemeDetail | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);
  const fileRef = useRef<HTMLInputElement | null>(null);

  const load = async (): Promise<void> => {
    try {
      const list = await api.listThemes();
      setThemes(list);
      const active = list.find((t) => t.status === "active") ?? null;
      setActiveSlug(active?.slug ?? null);
      if (active !== null) {
        const [det, varn] = await Promise.all([api.getTheme(active.slug), api.getVariation(active.slug)]);
        setDetail(det);
        setVariation(varn);
        const base = isRecord(det.themeJson) && isRecord(det.themeJson.settings) ? (det.themeJson.settings as Settings) : {};
        setSettings(varn !== null ? mergeSettings(base, varn.settings) : base);
        if (varn !== null) setVariationName(varn.name);
      } else {
        setDetail(null);
        setVariation(null);
        setSettings({});
      }
      // Layouts + header/footer are best-effort: the page stays usable
      // if the (new) endpoints are unavailable.
      try {
        const [lays, hf] = await Promise.all([api.getLayouts(), api.getHeaderFooter()]);
        setLayouts(lays);
        setHeaderFooter(hf);
      } catch {
        setLayouts(null);
        setHeaderFooter(null);
      }
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : "Failed to load themes.");
    }
  };

  useEffect(() => {
    let cancelled = false;
    void load().then(() => { if (!cancelled) { /* load() sets state itself */ } });
    return () => { cancelled = true; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const active = themes?.find((t) => t.slug === activeSlug) ?? null;

  const doImport = async (): Promise<void> => {
    const file = fileRef.current?.files?.[0];
    if (!file) {
      setError("Choose a theme .zip file first.");
      return;
    }
    setError(null);
    setNotice(null);
    setWorking(true);
    try {
      // P1 (03 §2.3): the kind is derived from the ZIP — there is no
      // kind input. The result states which path was taken.
      const { theme, kind } = await api.importTheme(file);
      setNotice(
        kind === "block"
          ? `Imported “${theme.name}” as a block theme. Activate it to use it on the public site.`
          : `Imported “${theme.name}” as a classic theme — theme.json was not found, so the stylesheet was imported and the PHP analysed (never executed). Activate it to use it on the public site.`,
      );
      if (fileRef.current) fileRef.current.value = "";
      await load();
    } catch (err: unknown) {
      setError(err instanceof ApiError ? err.message : "Import failed.");
    } finally {
      setWorking(false);
    }
  };

  const doActivate = async (slug: string): Promise<void> => {
    setError(null);
    setWorking(true);
    try {
      await api.activateTheme(slug);
      setNotice(`Activated “${slug}”. The public site now uses it (stylesheet URL is versioned, so caches bust).`);
      setPreviewUrl(null);
      await load();
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : "Activation failed.");
    } finally {
      setWorking(false);
    }
  };

  const doPreviewTheme = async (slug: string): Promise<void> => {
    if (previewTheme?.slug === slug) {
      setPreviewTheme(null);
      return;
    }
    setError(null);
    setPreviewLoading(true);
    try {
      const det = await api.getTheme(slug);
      setPreviewTheme(det);
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : "Preview failed.");
    } finally {
      setPreviewLoading(false);
    }
  };

  const doDelete = async (slug: string): Promise<void> => {
    if (!window.confirm(`Delete theme “${slug}”? Its files are removed from storage. This cannot be undone.`)) return;
    setError(null);
    setWorking(true);
    try {
      await api.deleteTheme(slug);
      setNotice(`Deleted “${slug}”.`);
      await load();
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : "Delete failed.");
    } finally {
      setWorking(false);
    }
  };

  const doPreview = async (): Promise<void> => {
    if (activeSlug === null) return;
    setError(null);
    setWorking(true);
    try {
      const token = await api.createPreview(activeSlug, settings);
      setPreviewUrl(`${window.location.origin}/?wl_preview=${encodeURIComponent(token.token)}`);
      setPreviewExpires(token.expiresAt);
      setNotice("Preview ready below — it shows the public site with your unsaved changes. The preview link expires in 30 minutes.");
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : "Preview failed.");
    } finally {
      setWorking(false);
    }
  };

  const doSave = async (): Promise<void> => {
    if (activeSlug === null) return;
    setError(null);
    setWorking(true);
    try {
      const saved = await api.saveVariation(activeSlug, variationName, settings);
      setVariation(saved);
      setNotice(`Variation “${saved.name}” saved — the live site now uses these settings on top of the theme.`);
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : "Save failed.");
    } finally {
      setWorking(false);
    }
  };

  const doSaveHeaderFooter = async (): Promise<void> => {
    if (headerFooter === null) return;
    setError(null);
    setHfSaving(true);
    try {
      const saved = await api.saveHeaderFooter(headerFooter);
      setHeaderFooter(saved);
      setNotice("Header & footer saved — the public site uses them on every layout.");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save header & footer.");
    } finally {
      setHfSaving(false);
    }
  };

  const doReset = async (): Promise<void> => {
    if (activeSlug === null) return;
    setUndoSnapshot(settings);
    setError(null);
    setWorking(true);
    try {
      await api.deleteVariation(activeSlug);
      setVariation(null);
      setPreviewUrl(null);
      const det = await api.getTheme(activeSlug);
      setDetail(det);
      const base = isRecord(det.themeJson) && isRecord(det.themeJson.settings) ? (det.themeJson.settings as Settings) : {};
      setSettings(base);
      setNotice("Reset to the theme defaults — the saved variation was removed. Undo brings your edits back.");
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : "Reset failed.");
    } finally {
      setWorking(false);
    }
  };

  const doUndoReset = (): void => {
    if (undoSnapshot === null) return;
    setSettings(undoSnapshot);
    setUndoSnapshot(null);
    setNotice("Your pre-reset edits are back in the editor (not saved yet — save the variation to keep them).");
  };

  const applyPreset = (preset: (typeof PRESETS)[number]): void => {
    const rows = listOf(settings, "color", "palette").map((row) => {
      const slug = str(row.slug);
      return preset.colours[slug] !== undefined ? { ...row, color: preset.colours[slug] } : row;
    });
    for (const [slug, colour] of Object.entries(preset.colours)) {
      if (!rows.some((r) => str(r.slug) === slug)) rows.push({ slug, color: colour, name: slug });
    }
    setSettings(setList(settings, "color", "palette", rows));
    setNotice(`Preset “${preset.name}” applied to the palette — watch the live preview, then save the variation to keep it.`);
  };

  if (themes === null) {
    return <Skeleton height={200} label="Loading themes" />;
  }

  const classicReport = (t: ThemeRecord): { convertible: number; partial: number; blocked: number } | null => {
    if (t.kind !== "classic" || !isRecord(t.report)) return null;
    const r = t.report;
    if (typeof r.convertible !== "number") return null;
    return {
      convertible: r.convertible as number,
      partial: typeof r.partial === "number" ? r.partial : 0,
      blocked: typeof r.blocked === "number" ? r.blocked : 0,
    };
  };

  const conversionSummary = (t: ThemeRecord): { converted: number; partial: number; blocked: number; settingsCarried: number } | null => {
    if (!isRecord(t.report)) return null;
    const c = t.report.conversion;
    if (!isRecord(c)) return null;
    if (typeof c.converted !== "number") return null;
    const s = isRecord(c.settings) ? c.settings : null;
    const carried = s !== null && Array.isArray(s.carriedOver) ? s.carriedOver.length : 0;
    return {
      converted: c.converted as number,
      partial: typeof c.partial === "number" ? (c.partial as number) : 0,
      blocked: typeof c.blocked === "number" ? (c.blocked as number) : 0,
      settingsCarried: carried,
    };
  };

  const primary = paletteColour(settings, "primary", "#0d9488");
  const accent = paletteColour(settings, "accent", "#0f766e");
  const surface = paletteColour(settings, "surface", "#f8fafc");
  const contrast = paletteColour(settings, "contrast", "#122019");
  const headingColour = getNested(settings, ["styles", "blocks", "core/heading", "color", "text"]) || contrast;
  const headingSize = getNested(settings, ["styles", "blocks", "core/heading", "typography", "fontSize"]) || "2rem";
  const paraColour = getNested(settings, ["styles", "blocks", "core/paragraph", "color", "text"]) || contrast;
  const buttonBg = getNested(settings, ["styles", "blocks", "core/button", "color", "background"]) || primary;
  const buttonText = getNested(settings, ["styles", "blocks", "core/button", "color", "text"]) || "#ffffff";

  // Theme settings schema (03 §5): the active theme's declared
  // customizer settings, plus any validation issues to surface.
  const schema = detail !== null ? parseCustomizerSchema(detail.themeJson) : [];
  const rawSchema =
    detail !== null && isRecord(detail.themeJson) && isRecord(detail.themeJson.wordless) && Array.isArray(detail.themeJson.wordless.customizer)
      ? detail.themeJson.wordless.customizer
      : null;
  const schemaIssues = rawSchema === null ? [] : validateCustomizerSchema(rawSchema);
  const fontStacks = [...new Set([
    ...listOf(settings, "typography", "fontFamilies").map((r) => str(r.fontFamily)).filter((s) => s !== ""),
    ...schema.filter((s) => s.type === "font").map((s) => (typeof s.default === "string" ? s.default : "")).filter((s) => s !== ""),
  ])];
  const applySchema = (key: string, value: unknown): void => {
    try {
      setSettings(applyCustomizerSetting(settings, key, value));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Invalid value.");
    }
  };

  return (
    <div>
      {error !== null ? <Alert tone="err" title="Themes" onDismiss={() => setError(null)}>{error}</Alert> : null}
      {notice !== null ? <Alert tone="ok" onDismiss={() => setNotice(null)}>{notice}</Alert> : null}

      <Card title="Import a theme" sub="Upload a theme .zip (max 50 MB). Wordless reads the ZIP and decides: theme.json present means a block theme; style.css without theme.json means a classic theme, imported for its stylesheet plus a per-file conversion report — its PHP templates are analysed, never executed or fully converted. A ZIP with neither file cannot be imported.">
        <div className="toolbar">
          <input ref={fileRef} type="file" accept=".zip" aria-label="Theme ZIP file" />
          <Button variant="primary" icon="upload" disabled={working} onClick={() => void doImport()}>{working ? "Importing…" : "Import"}</Button>
        </div>
      </Card>

      {themes.length === 0 ? (
        <EmptyState icon="themes" title="No themes installed" description="The built-in Wordless default theme is normally seeded on first use." />
      ) : (
        <Card title="Installed themes">
          {themes.map((t) => {
            const report = classicReport(t);
            const conversion = conversionSummary(t);
            return (
              <div key={t.slug} className="theme-row">
                <span className="action-body">
                  <strong>{t.name}</strong> <span className="muted">v{t.version} · by {t.author === "" ? "—" : t.author} · {t.kind} · {t.source} · <code>{t.stylesheetHash.slice(0, 8)}</code></span>
                  {t.status === "active" ? <Badge tone="teal">Active</Badge> : null}
                  {report !== null ? <span className="hint">Classic import — PHP files analysed: {report.convertible} convertible · {report.partial} partial · {report.blocked} blocked. Only the stylesheet is used on the site.</span> : null}
                  {conversion !== null ? <span className="hint">Auto-convert on import — PHP: {conversion.converted} converted · {conversion.partial} partial · {conversion.blocked} blocked; settings carried over: {conversion.settingsCarried}. Converted code is stored, never executed.</span> : null}
                </span>
                <span className="actions">
                  <Button size="small" disabled={working || previewLoading} onClick={() => void doPreviewTheme(t.slug)}>{previewTheme?.slug === t.slug ? "Hide preview" : "Preview"}</Button>
                  {t.status !== "active" ? <Button size="small" variant="primary" disabled={working} onClick={() => void doActivate(t.slug)}>Activate</Button> : null}
                  {t.status !== "active" && t.slug !== "wordless-default" ? <Button size="small" variant="danger" disabled={working} onClick={() => void doDelete(t.slug)}>Delete</Button> : null}
                  {t.slug === "wordless-default" && t.status === "active" ? <span className="muted">Built-in default — cannot be deleted.</span> : null}
                </span>
              </div>
            );
          })}
        </Card>
      )}

      {previewTheme !== null ? (
        <Card
          title={`Preview — ${previewTheme.name}`}
          sub={`${themePurpose(previewTheme.slug)} Cross-theme iframe preview is not possible (preview tokens apply to the active theme only), so this shows what the theme ships: its tokens, layouts and widget areas. Activate it to see it on the live site.`}
        >
          <div className="palette-dots" aria-label={`${previewTheme.name} palette`}>
            {listOf(
              (isRecord(previewTheme.themeJson) && isRecord(previewTheme.themeJson.settings)
                ? (previewTheme.themeJson.settings as Settings)
                : {}) as Settings,
              "color",
              "palette",
            ).map((row) => (
              <span key={str(row.slug)} className="palette-dot" style={{ background: str(row.color) }} title={`${str(row.slug)}: ${str(row.color)}`} />
            ))}
          </div>
          <p className="muted">
            Layouts: {(() => {
              const wl = isRecord(previewTheme.themeJson) ? (previewTheme.themeJson.wordless as Record<string, unknown> | undefined) : undefined;
              const lays = Array.isArray(wl?.layouts) ? (wl.layouts as Array<Record<string, unknown>>) : [];
              return lays.length === 0 ? "none declared (kernel defaults)" : `${lays.length} — ${lays.map((l) => str(l.slug)).join(", ")}`;
            })()}
          </p>
          {themeWidgetAreas(previewTheme.themeJson).map((area) => (
            <p key={area.region} className="muted">
              <strong>{area.region}:</strong> {area.declared ? (area.areas.join(", ") || "no areas") : "not declared by this theme"}
            </p>
          ))}
          {themeSuiteSlots(previewTheme.themeJson).map((slot) => (
            <p key={slot.suite} className="muted">
              <strong>{slot.suite}:</strong> {slot.templates.join(", ")} {slot.areas.length > 0 ? `(${slot.areas.join(", ")})` : ""}
            </p>
          ))}
          <div className="actions">
            {previewTheme.status !== "active" ? (
              <Button variant="primary" disabled={working} onClick={() => void doActivate(previewTheme.slug)}>Activate {previewTheme.name}</Button>
            ) : null}
            <Button variant="ghost" onClick={() => setPreviewTheme(null)}>Close preview</Button>
          </div>
        </Card>
      ) : null}

      <h2>Layouts</h2>
      <p className="hint">Every theme declares its layouts — the arrangements of header, hero, content, sidebar and footer a page can use. The diagrams below are generated from the declared layouts. Plugin layouts appear when their plugin is active; a fallback layout is used (and labelled) when the theme has none for that kind.</p>
      {layouts === null ? (
        <p className="muted">Layouts could not be loaded.</p>
      ) : (
        <>
          {layouts.isKernelDefault ? (
            <Alert tone="warn">This theme declares no layouts — using the kernel defaults.</Alert>
          ) : null}
          {layouts.issues.map((issue, i) => (
            <Alert key={i} tone="warn">{issue.message}</Alert>
          ))}
          {[...layouts.layouts, ...layouts.pluginLayouts].map((layout) => (
            <Card
              key={`${layout.source}-${layout.slug}`}
              title={`${layout.name} (${layout.slug})`}
              sub={`${layout.kinds.join(", ")} · ${layout.source === "theme" ? "theme" : layout.source === "plugin" ? `plugin: ${layout.plugin ?? ""}` : layout.source === "fallback" ? `fallback: ${layout.plugin ?? ""}` : "kernel default"}`}
            >
              {layout.fallbackInUse ? (
                <Alert tone="warn">
                  {layout.name} is the {layout.plugin} fallback layout — your theme does not ship one for {layout.kinds.join(", ")}.
                </Alert>
              ) : null}
              <LayoutDiagram diagram={layout.diagram} />
            </Card>
          ))}
        </>
      )}

      <h2>Widget areas</h2>
      <p className="hint">The widget areas the active theme declares (contract 03 §4) — the places widgets and gadgets can go. A region the theme does not declare has no sidebar there. Fill these areas in the Layout editor; suite areas (course list, featured products, member directory) render only while their plugin is active.</p>
      {detail === null ? (
        <p className="muted">Load an active theme to see its widget areas.</p>
      ) : (
        <Card title={`Widget areas — ${active?.name ?? activeSlug ?? ""}`}>
          {themeWidgetAreas(detail.themeJson).map((area) => (
            <div key={area.region} className="theme-row">
              <span className="action-body">
                <strong>{area.region}</strong>{" "}
                <span className="muted">{area.declared ? (area.areas.join(", ") || "declared, no areas") : "Not declared by this theme — no sidebar here."}</span>
              </span>
            </div>
          ))}
          {themeSuiteSlots(detail.themeJson).map((slot) => (
            <div key={slot.suite} className="theme-row">
              <span className="action-body">
                <strong>{slot.suite} suite</strong>{" "}
                <span className="muted">templates {slot.templates.join(", ")}{slot.areas.length > 0 ? ` · areas ${slot.areas.join(", ")}` : ""}</span>
              </span>
            </div>
          ))}
          <div className="actions">
            <Button variant="primary" icon="external" onClick={() => { window.location.hash = "#/layout-editor"; }}>Open the Layout editor</Button>
          </div>
        </Card>
      )}

      <h2>Header &amp; footer</h2>
      <p className="hint">Site chrome, editable here — not in theme files. Applies to every layout of the active theme. The logo must be a media-library file (site-relative path) or left empty for the site title text.</p>
      {headerFooter === null ? (
        <p className="muted">Header &amp; footer settings could not be loaded.</p>
      ) : (
        <Card title="Header & footer">
          <Input
            label="Logo (site-relative media path, empty for the site title)"
            value={headerFooter.logo ?? ""}
            onChange={(e) => setHeaderFooter({ ...headerFooter, logo: e.target.value.trim() === "" ? null : e.target.value })}
            placeholder="e.g. 2026/12/logo.png"
          />
          <Select
            label="Menu location"
            value={headerFooter.menuLocation}
            onChange={(e) => setHeaderFooter({ ...headerFooter, menuLocation: e.target.value as HeaderFooterConfig["menuLocation"] })}
          >
            <option value="primary">Header (primary)</option>
            <option value="secondary">Footer (secondary)</option>
            <option value="none">No menu</option>
          </Select>
          <Toggle
            label="Show search in the header"
            checked={headerFooter.showSearch}
            onChange={(checked) => setHeaderFooter({ ...headerFooter, showSearch: checked })}
          />
          <Input
            label="Announcement bar text (empty for none)"
            value={headerFooter.announcementBar?.text ?? ""}
            onChange={(e) => {
              const text = e.target.value;
              setHeaderFooter({
                ...headerFooter,
                announcementBar: text.trim() === "" ? null : { text, url: headerFooter.announcementBar?.url },
              });
            }}
            placeholder="e.g. Admissions open for 2027"
            hint="Shown above the header on every layout."
          />
          {headerFooter.announcementBar !== null && headerFooter.announcementBar !== undefined ? (
            <Input
              label="Announcement bar link (optional)"
              value={headerFooter.announcementBar.url ?? ""}
              onChange={(e) => setHeaderFooter({
                ...headerFooter,
                announcementBar: { text: headerFooter.announcementBar?.text ?? "", url: e.target.value.trim() === "" ? undefined : e.target.value },
              })}
              placeholder="e.g. /school/admissions"
            />
          ) : null}
          <div className="field">
            <label>Header buttons (up to 3)</label>
            {headerFooter.buttons.map((btn, i) => (
              <div key={i} style={{ display: "flex", gap: 8, marginBottom: 8 }}>
                <Input
                  label={`Button ${i + 1} label`}
                  value={btn.label}
                  onChange={(e) => setHeaderFooter({
                    ...headerFooter,
                    buttons: headerFooter.buttons.map((b, j) => (j === i ? { ...b, label: e.target.value } : b)),
                  })}
                />
                <Input
                  label={`Button ${i + 1} link`}
                  value={btn.url}
                  onChange={(e) => setHeaderFooter({
                    ...headerFooter,
                    buttons: headerFooter.buttons.map((b, j) => (j === i ? { ...b, url: e.target.value } : b)),
                  })}
                  placeholder="/pricing"
                />
                <Button
                  variant="ghost"
                  size="small"
                  aria-label={`Remove button ${i + 1}`}
                  onClick={() => setHeaderFooter({ ...headerFooter, buttons: headerFooter.buttons.filter((_, j) => j !== i) })}
                >
                  Remove
                </Button>
              </div>
            ))}
            {headerFooter.buttons.length < 3 ? (
              <Button
                variant="secondary"
                size="small"
                onClick={() => setHeaderFooter({ ...headerFooter, buttons: [...headerFooter.buttons, { label: "", url: "/" }] })}
              >
                Add button
              </Button>
            ) : null}
          </div>
          <div className="actions">
            <Button variant="primary" disabled={hfSaving} onClick={() => void doSaveHeaderFooter()}>
              {hfSaving ? "Saving…" : "Save header & footer"}
            </Button>
          </div>
        </Card>
      )}

      <h2>Customizer</h2>
      <p className="hint">Edits the active theme&apos;s theme.json settings. The live preview on this page updates as you type. Full site-template editing is not in v1 — templates are edited by importing a new theme version.</p>
      {active === null ? (
        <EmptyState icon="themes" title="No active theme" />
      ) : active.kind === "classic" ? (
        <Card title="Classic theme active" sub={`The active theme “${active.name}” is a classic theme. Variations apply to block themes only — a classic theme renders with its imported stylesheet as-is. Activate a block theme to use the customizer.`}>
          <p className="muted">Use “Import a theme” above to add a block theme, then activate it.</p>
        </Card>
      ) : detail === null ? (
        <Skeleton height={200} label="Loading customizer" />
      ) : (
        <div className="customizer-layout">
          <div className="customizer-controls">
            <Card title={active.name} sub={variation !== null ? `Variation “${variation.name}” saved` : "No saved variation — editing the theme defaults."}>
              <Input label="Variation name" value={variationName} onChange={(e) => setVariationName(e.target.value)} />
            </Card>

            <Card title="Preset palettes" sub="Designed starting points — pick one, then tweak.">
              <div className="preset-grid">
                {PRESETS.map((p) => (
                  <button key={p.name} type="button" className="preset-card" onClick={() => applyPreset(p)}>
                    <span className="preset-swatches" aria-hidden="true">
                      {Object.values(p.colours).map((c) => (
                        <span key={c} style={{ background: c }} />
                      ))}
                    </span>
                    <strong>{p.name}</strong>
                    <span className="muted">{p.desc}</span>
                  </button>
                ))}
              </div>
            </Card>

            {schema.length > 0 ? (
              <>
                {schemaIssues.length > 0 ? (
                  <Alert tone="warn">This theme&apos;s customizer schema has {schemaIssues.length} issue(s): {schemaIssues.join("; ")} — the controls below still work, but the theme should be fixed.</Alert>
                ) : null}
                <ThemeSettingsCard schema={schema} settings={settings} fontStacks={fontStacks} onApply={applySchema} />
              </>
            ) : null}

            <PresetList title="Colour palette" rows={listOf(settings, "color", "palette")} valueField="color" valueLabel="#rrggbb" onChange={(rows) => setSettings(setList(settings, "color", "palette", rows))} />
            <PresetList title="Font sizes" rows={listOf(settings, "typography", "fontSizes")} valueField="size" valueLabel="Size (e.g. 1.25rem)" onChange={(rows) => setSettings(setList(settings, "typography", "fontSizes", rows))} />
            <PresetList title="Font families" rows={listOf(settings, "typography", "fontFamilies")} valueField="fontFamily" valueLabel="Stack (e.g. Georgia, serif)" onChange={(rows) => setSettings(setList(settings, "typography", "fontFamilies", rows))} />
            <PresetList title="Spacing scale" rows={listOf(settings, "spacing", "spacingSizes")} valueField="size" valueLabel="Size (e.g. 30px)" onChange={(rows) => setSettings(setList(settings, "spacing", "spacingSizes", rows))} />

            <Card title="Layout">
              <Input label="Content width" value={str(sectionOf(settings, "layout").contentSize)} onChange={(e) => setSettings(setLayout(settings, "contentSize", e.target.value))} placeholder="e.g. 680px" />
              <Input label="Wide width" value={str(sectionOf(settings, "layout").wideSize)} onChange={(e) => setSettings(setLayout(settings, "wideSize", e.target.value))} placeholder="e.g. 1080px" />
            </Card>

            <Card title="Per-block styles" sub="Styles for individual blocks, on top of the palette. These stay understandable: one colour and size per block.">
              <Input label="Heading colour" value={headingColour} onChange={(e) => setSettings(setNested(settings, ["styles", "blocks", "core/heading", "color", "text"], e.target.value))} hint="Applies to all headings (core/heading)." />
              <Input label="Heading size" value={headingSize} onChange={(e) => setSettings(setNested(settings, ["styles", "blocks", "core/heading", "typography", "fontSize"], e.target.value))} placeholder="e.g. 2rem" />
              <Input label="Paragraph colour" value={paraColour} onChange={(e) => setSettings(setNested(settings, ["styles", "blocks", "core/paragraph", "color", "text"], e.target.value))} hint="Applies to paragraphs (core/paragraph)." />
              <Input label="Button background" value={buttonBg} onChange={(e) => setSettings(setNested(settings, ["styles", "blocks", "core/button", "color", "background"], e.target.value))} hint="Applies to buttons (core/button)." />
              <Input label="Button text colour" value={buttonText} onChange={(e) => setSettings(setNested(settings, ["styles", "blocks", "core/button", "color", "text"], e.target.value))} />
            </Card>

            <div className="actions">
              <Button variant="primary" icon="eye" disabled={working} onClick={() => void doPreview()}>Preview changes</Button>
              <Button icon="check" disabled={working} onClick={() => void doSave()}>Save variation</Button>
              <Button variant="danger" icon="refresh" disabled={working} onClick={() => void doReset()}>Reset to theme defaults</Button>
              {undoSnapshot !== null ? <Button icon="refresh" onClick={doUndoReset}>Undo reset</Button> : null}
              <Button variant="ghost" icon="external" onClick={() => window.open("/", "_blank")}>View live site</Button>
            </div>

            {previewUrl !== null ? (
              <Card title="Preview (unsaved changes)" sub={`Preview link expires at ${previewExpires !== null ? new Date(previewExpires).toLocaleString() : "—"}. It renders server-side with your unsaved overrides — nothing is injected into the page.`}>
                <iframe title="Theme preview" src={previewUrl} className="theme-preview-frame" />
              </Card>
            ) : null}
          </div>

          <div className="customizer-preview">
            <Card title="Live preview — updates as you type" sub="A sample of the theme with your current settings. This is a local preview; use “Preview changes” for the real site in an iframe.">
              <div className="live-preview" style={{ background: surface }}>
                <span className="live-preview-kicker" style={{ color: accent }}>Wordless · Sample post</span>
                <h3 style={{ color: headingColour, fontSize: headingSize }}>Designing in public</h3>
                <p style={{ color: paraColour }}>This paragraph, the heading above and the button below all follow the palette and per-block styles you are editing right now.</p>
                <span className="live-preview-btn" style={{ background: buttonBg, color: buttonText }}>Read the post</span>
                <span className="live-preview-link" style={{ color: primary }}>A link in the primary colour</span>
              </div>
              <div className="palette-dots" aria-label="Current palette">
                {listOf(settings, "color", "palette").map((row) => (
                  <span key={str(row.slug)} className="palette-dot" style={{ background: str(row.color) }} title={`${str(row.slug)}: ${str(row.color)}`} />
                ))}
              </div>
            </Card>
          </div>
        </div>
      )}
    </div>
  );
}
