/**
 * Layout editor (docs/v3/09-blogger-compatibility.md §2).
 *
 * Works like Blogger's Layout page: sections render as columns, each
 * holding gadgets in order. Drag a gadget to move it — within its
 * section to reorder, across sections to relocate — or use the
 * up/down buttons (keyboard and touch). Add a gadget from the picker,
 * open a gadget to change its title and settings, remove any gadget
 * that is not locked. The Blog widget is locked in the main section,
 * exactly as Blogger locks it.
 *
 * The layout is the document from `lib/layoutWidgets.ts`, stored as
 * the `wl_layout_document` site option through the existing generic
 * site-options API — no new endpoint. Blogger XML import/export runs
 * in the browser (`lib/bloggerXml.ts`): paste a Blogger template to
 * import its layout, or export the current layout back to Blogger
 * XML. The full theme import (theme.json, style.css, templates)
 * stays server-side in `crates/wordless-blogger`; this page is the
 * layout half.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { api, ApiError, getCurrentSiteId } from "../lib/api";
import { Alert, Button, Card, Input, Toggle } from "../components/elements";
import {
  addSection,
  addWidget,
  configureWidget,
  defaultLayoutDocument,
  isLocked,
  layoutDocumentToJson,
  moveWidget,
  parseLayoutDocument,
  removeSection,
  removeWidget,
  renameSection,
  validateLayoutDocument,
  widgetDef,
  widgetDisplayTitle,
  WIDGET_CATALOG,
  type LayoutDocument,
  type WidgetInstance,
  type WidgetKind,
  type WidgetSettingDef,
} from "../lib/layoutWidgets";
import {
  exportBloggerXml,
  parseBloggerXml,
  type BloggerImportReport,
} from "../lib/bloggerXml";

const LAYOUT_OPTION = "wl_layout_document";

function fileDownload(filename: string, text: string, mime: string): void {
  const blob = new Blob([text], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  URL.revokeObjectURL(url);
}

export function LayoutEditorPage(): React.ReactElement {
  const [doc, setDoc] = useState<LayoutDocument>(() => defaultLayoutDocument());
  const [loading, setLoading] = useState(true);
  const [saved, setSaved] = useState(true);
  const [notice, setNotice] = useState<{ kind: "ok" | "error"; text: string } | null>(null);
  const [pickerSection, setPickerSection] = useState<string | null>(null);
  const [editing, setEditing] = useState<WidgetInstance | null>(null);
  const [editTitle, setEditTitle] = useState("");
  const [editSettings, setEditSettings] = useState<Record<string, unknown>>({});
  const [dragWidget, setDragWidget] = useState<string | null>(null);
  const [dropTarget, setDropTarget] = useState<string | null>(null);
  const [importText, setImportText] = useState("");
  const [importOpen, setImportOpen] = useState(false);
  const [importReport, setImportReport] = useState<BloggerImportReport | null>(null);
  const [exportWarnings, setExportWarnings] = useState<string[] | null>(null);
  const [newSectionId, setNewSectionId] = useState("");
  const [newSectionName, setNewSectionName] = useState("");
  const [renameTarget, setRenameTarget] = useState<string | null>(null);
  const [renameName, setRenameName] = useState("");
  const fileRef = useRef<HTMLInputElement>(null);

  const siteId = getCurrentSiteId();

  useEffect(() => {
    if (siteId === null) {
      setLoading(false);
      setNotice({ kind: "error", text: "No site is selected, so the layout cannot be loaded or saved yet." });
      return;
    }
    let cancelled = false;
    const load = async () => {
      try {
        const { value } = await api.getSiteOption<string>(siteId, LAYOUT_OPTION);
        if (cancelled) return;
        const parsed = typeof value === "string" ? parseLayoutDocument(value) : null;
        if (parsed) {
          setDoc(parsed);
          setNotice(null);
          return;
        }
      } catch (err: unknown) {
        if (cancelled) return;
        // A missing option is "no saved layout", not a failure —
        // fall through to the theme default below.
        if (!(err instanceof ApiError && err.status === 404)) {
          setNotice({ kind: "error", text: "The saved layout could not be loaded — starting from the default layout." });
          return;
        }
      }
      // No saved layout yet: start from the active theme's shipped
      // default (11 §5 — Azuranook ships its Blogger layout, so a
      // fresh activation looks like the live blog out of the box);
      // a theme that ships none (404) falls back to the generic
      // default instead.
      try {
        const { layout } = await api.getDefaultLayout();
        if (cancelled) return;
        const parsed = parseLayoutDocument(
          typeof layout === "string" ? layout : JSON.stringify(layout),
        );
        if (parsed) {
          setDoc(parsed);
          setNotice({
            kind: "ok",
            text: "No saved layout yet — starting from this theme's default layout. Save to keep your changes.",
          });
          return;
        }
      } catch {
        // A theme with no shipped default is not an error.
      }
      if (!cancelled) {
        setNotice({
          kind: "ok",
          text: "No saved layout yet — starting from the default layout. Save to keep your changes.",
        });
      }
    };
    void load().finally(() => {
      if (!cancelled) setLoading(false);
    });
    return () => {
      cancelled = true;
    };
  }, [siteId]);

  const apply = useCallback((next: LayoutDocument) => {
    setDoc(next);
    setSaved(false);
    setNotice(null);
  }, []);

  const fail = useCallback((error: string) => {
    setNotice({ kind: "error", text: error });
  }, []);

  const save = useCallback(async () => {
    if (siteId === null) {
      fail("No site is selected, so the layout cannot be saved.");
      return;
    }
    try {
      await api.setSiteOption(siteId, LAYOUT_OPTION, layoutDocumentToJson(doc));
      setSaved(true);
      setNotice({ kind: "ok", text: "Layout saved." });
    } catch {
      fail("The layout could not be saved. Your changes are still here — try again.");
    }
  }, [doc, fail, siteId]);

  const problems = validateLayoutDocument(doc);

  const openEditor = (widget: WidgetInstance) => {
    setEditing(widget);
    setEditTitle(widget.title);
    setEditSettings({ ...widget.settings });
  };

  const saveEditor = () => {
    if (!editing) return;
    const result = configureWidget(doc, editing.id, editTitle, editSettings);
    if ("error" in result) {
      fail(result.error);
      return;
    }
    apply(result.doc);
    setEditing(null);
  };

  const doMove = (widgetId: string, toSectionId: string, toIndex: number) => {
    const result = moveWidget(doc, widgetId, toSectionId, toIndex);
    if ("error" in result) fail(result.error);
    else apply(result.doc);
  };

  const doImport = () => {
    const result = parseBloggerXml(importText);
    if ("error" in result) {
      fail(result.error);
      return;
    }
    apply(result.doc);
    setImportReport(result.report);
    setImportOpen(false);
    setNotice({
      kind: "ok",
      text: `Imported "${result.report.name}" — ${result.report.supported} gadget(s) work the same, ${result.report.partial} work with a difference, ${result.report.placeholder} kept as an empty slot, ${result.report.passthrough} kept as-is. Save to keep it.`,
    });
  };

  const doExport = () => {
    const exported = exportBloggerXml(doc, "Wordless layout");
    fileDownload("layout.xml", exported.xml, "text/xml");
    setExportWarnings(exported.warnings);
  };

  const onFile = async (file: File) => {
    setImportText(await file.text());
    setImportOpen(true);
  };

  const renderSettingControl = (def: WidgetSettingDef) => {
    const value = editSettings[def.key];
    const set = (next: unknown) => setEditSettings((s) => ({ ...s, [def.key]: next }));
    if (def.type === "boolean") {
      return (
        <Toggle
          label={def.label}
          checked={value === true}
          onChange={(checked) => set(checked)}
        />
      );
    }
    if (def.type === "number") {
      return (
        <Input
          label={def.label}
          type="number"
          value={typeof value === "number" ? String(value) : ""}
          onChange={(e) => set(e.target.value === "" ? "" : Number(e.target.value))}
          hint={def.help}
        />
      );
    }
    if (def.type === "textarea") {
      return (
        <div className="field">
          <label>{def.label}</label>
          <textarea
            rows={4}
            value={typeof value === "string" ? value : ""}
            onChange={(e) => set(e.target.value)}
          />
          {def.help ? <div className="hint">{def.help}</div> : null}
        </div>
      );
    }
    return (
      <Input
        label={def.label}
        type={def.type === "url" ? "url" : "text"}
        value={typeof value === "string" ? value : ""}
        onChange={(e) => set(e.target.value)}
        hint={def.help}
      />
    );
  };

  if (loading) {
    return (
      <div className="page-head">
        <h2>Layout</h2>
        <p className="muted">Loading the layout…</p>
      </div>
    );
  }

  return (
    <div>
      <div className="page-head">
        <h2>Layout</h2>
        <p className="muted">
          Arrange the site the way Blogger&rsquo;s Layout page does: sections in columns, gadgets
          inside them. Drag a gadget to move it, add new ones, open one to change its settings.
        </p>
      </div>

      {notice ? <Alert tone={notice.kind === "ok" ? "ok" : "err"}>{notice.text}</Alert> : null}
      {problems.length > 0 ? (
        <Alert tone="warn">
          {problems.map((p) => (
            <div key={p}>{p}</div>
          ))}
        </Alert>
      ) : null}

      <div className="card" style={{ marginBottom: 16 }}>
        <div className="card-head">
          <div>
            <h3>Live layout</h3>
            <div className="card-sub">
              {doc.sections.length} section(s), {doc.sections.flatMap((s) => s.widgets).length} gadget(s)
              {saved ? " — saved" : " — unsaved changes"}
            </div>
          </div>
          <div className="card-actions">
            <Button variant="primary" onClick={save} disabled={saved}>
              Save layout
            </Button>
            <Button variant="secondary" onClick={() => setImportOpen((v) => !v)}>
              Import Blogger XML
            </Button>
            <Button variant="secondary" onClick={doExport}>
              Export Blogger XML
            </Button>
            <Button
              variant="secondary"
              onClick={() => fileDownload("layout.json", layoutDocumentToJson(doc), "application/json")}
            >
              Download JSON
            </Button>
          </div>
        </div>
        {exportWarnings ? (
          <Alert tone="warn">
            {exportWarnings.map((w) => (
              <div key={w}>{w}</div>
            ))}
          </Alert>
        ) : null}
        {importReport ? (
          <div className="muted" style={{ fontSize: 13, marginBottom: 12 }}>
            Last import: {importReport.supported} work the same · {importReport.partial} work with a
            difference · {importReport.placeholder} empty slot(s) · {importReport.passthrough} kept
            as-is · {importReport.expressionsNotConverted} Blogger expression(s) not converted.
            {importReport.warnings.slice(0, 3).map((w) => (
              <div key={w}>{w}</div>
            ))}
          </div>
        ) : null}

        <div className="layout-editor-columns">
          {doc.sections.map((section) => (
            <section
              key={section.id}
              className={`layout-editor-section${dropTarget === section.id ? " layout-editor-section--drop" : ""}`}
              aria-label={`Section ${section.name}`}
              onDragOver={(e) => {
                e.preventDefault();
                setDropTarget(section.id);
              }}
              onDragLeave={() => setDropTarget((t) => (t === section.id ? null : t))}
              onDrop={(e) => {
                e.preventDefault();
                setDropTarget(null);
                const widgetId = e.dataTransfer.getData("text/plain");
                if (widgetId) doMove(widgetId, section.id, section.widgets.length);
                setDragWidget(null);
              }}
            >
              <div className="layout-editor-section-head">
                <strong>{section.name}</strong>
                <span className="muted">
                  {section.widgets.length} gadget(s)
                  {section.maxWidgets !== undefined ? ` · limit ${section.maxWidgets}` : ""}
                </span>
                <span className="layout-editor-section-actions">
                  <button
                    type="button"
                    className="link-button"
                    onClick={() => {
                      setRenameTarget(section.id);
                      setRenameName(section.name);
                    }}
                  >
                    Rename
                  </button>
                  <button
                    type="button"
                    className="link-button"
                    onClick={() => {
                      const result = removeSection(doc, section.id);
                      if ("error" in result) fail(result.error);
                      else apply(result.doc);
                    }}
                  >
                    Remove
                  </button>
                </span>
              </div>
              {renameTarget === section.id ? (
                <div className="layout-editor-rename">
                  <Input label="Section name" value={renameName} onChange={(e) => setRenameName(e.target.value)} />
                  <Button
                    onClick={() => {
                      const result = renameSection(doc, section.id, renameName);
                      if ("error" in result) fail(result.error);
                      else {
                        apply(result.doc);
                        setRenameTarget(null);
                      }
                    }}
                  >
                    Rename
                  </Button>
                </div>
              ) : null}
              {section.widgets.map((widget, index) => {
                const def = widgetDef(widget.kind);
                const locked = isLocked(widget);
                return (
                  <article
                    key={widget.id}
                    className={`layout-editor-widget${dragWidget === widget.id ? " layout-editor-widget--dragging" : ""}`}
                    draggable={!locked || widget.kind !== "blog-posts"}
                    onDragStart={(e) => {
                      e.dataTransfer.setData("text/plain", widget.id);
                      setDragWidget(widget.id);
                    }}
                    onDragEnd={() => {
                      setDragWidget(null);
                      setDropTarget(null);
                    }}
                    onDragOver={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                    }}
                    onDrop={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      setDropTarget(null);
                      const widgetId = e.dataTransfer.getData("text/plain");
                      if (widgetId && widgetId !== widget.id) doMove(widgetId, section.id, index);
                      setDragWidget(null);
                    }}
                  >
                    <div className="layout-editor-widget-head">
                      <button type="button" className="link-button layout-editor-widget-title" onClick={() => openEditor(widget)}>
                        {widgetDisplayTitle(widget)}
                      </button>
                      {locked ? <span className="muted">Locked</span> : null}
                      {widget.kind === "blogger-raw" ? <span className="muted">Kept as-is</span> : null}
                    </div>
                    <div className="muted layout-editor-widget-kind">
                      {def.label}
                      {widget.bloggerType ? ` · from Blogger ${widget.bloggerType}` : ""}
                    </div>
                    <div className="layout-editor-widget-actions">
                      <button
                        type="button"
                        className="link-button"
                        disabled={index === 0}
                        onClick={() => doMove(widget.id, section.id, index - 1)}
                      >
                        Move up
                      </button>
                      <button
                        type="button"
                        className="link-button"
                        disabled={index === section.widgets.length - 1}
                        onClick={() => doMove(widget.id, section.id, index + 2)}
                      >
                        Move down
                      </button>
                      <button type="button" className="link-button" onClick={() => openEditor(widget)}>
                        Settings
                      </button>
                      {!locked ? (
                        <button
                          type="button"
                          className="link-button"
                          onClick={() => {
                            const result = removeWidget(doc, widget.id);
                            if ("error" in result) fail(result.error);
                            else apply(result.doc);
                          }}
                        >
                          Remove
                        </button>
                      ) : null}
                    </div>
                  </article>
                );
              })}
              {section.widgets.length === 0 ? (
                <p className="muted">Empty — drag a gadget here or add one below.</p>
              ) : null}
              {section.showAddElement !== false ? (
                <Button
                  variant="secondary"
                  onClick={() => setPickerSection(pickerSection === section.id ? null : section.id)}
                >
                  {pickerSection === section.id ? "Close gadget picker" : "Add a gadget"}
                </Button>
              ) : (
                <p className="muted">This section does not accept new gadgets.</p>
              )}
              {pickerSection === section.id ? (
                <div className="layout-editor-picker">
                  {WIDGET_CATALOG.filter((d) => d.kind !== "blog-posts" && d.kind !== "blogger-raw").map((def) => (
                    <button
                      key={def.kind}
                      type="button"
                      className="layout-editor-picker-item"
                      onClick={() => {
                        const result = addWidget(doc, section.id, def.kind);
                        if ("error" in result) fail(result.error);
                        else {
                          apply(result.doc);
                          setPickerSection(null);
                        }
                      }}
                    >
                      <strong>{def.label}</strong>
                      <span className="muted">{def.description}</span>
                    </button>
                  ))}
                </div>
              ) : null}
            </section>
          ))}
        </div>

        <div className="layout-editor-add-section">
          <Input label="New section id" value={newSectionId} onChange={(e) => setNewSectionId(e.target.value)} />
          <Input label="New section name" value={newSectionName} onChange={(e) => setNewSectionName(e.target.value)} />
          <Button
            variant="secondary"
            onClick={() => {
              const result = addSection(doc, newSectionId.trim(), newSectionName.trim());
              if ("error" in result) fail(result.error);
              else {
                apply(result.doc);
                setNewSectionId("");
                setNewSectionName("");
              }
            }}
          >
            Add section
          </Button>
        </div>
      </div>

      {editing ? (
        <Card>
          <div className="card-head">
            <div>
              <h3>{widgetDisplayTitle(editing)} — settings</h3>
              <div className="card-sub">
                {widgetDef(editing.kind).label}
                {editing.bloggerType ? ` · from Blogger ${editing.bloggerType}` : ""}
              </div>
            </div>
            <div className="card-actions">
              <Button onClick={saveEditor}>Done</Button>
              <Button variant="secondary" onClick={() => setEditing(null)}>
                Cancel
              </Button>
            </div>
          </div>
          <Input label="Title shown above the gadget" value={editTitle} onChange={(e) => setEditTitle(e.target.value)} />
          {widgetDef(editing.kind).description ? (
            <p className="muted">{widgetDef(editing.kind).description}</p>
          ) : null}
          {widgetDef(editing.kind).settings.length === 0 ? (
            <p className="muted">This gadget has no settings to change.</p>
          ) : (
            widgetDef(editing.kind).settings.map((def) => (
              <div key={def.key}>{renderSettingControl(def)}</div>
            ))
          )}
          {editing.kind === "blogger-raw" ? (
            <p className="muted">
              This Blogger gadget has no Wordless version. It shows nothing on the site, but it is
              kept whole so it comes back if you export to Blogger again.
            </p>
          ) : null}
        </Card>
      ) : null}

      {importOpen ? (
        <Card>
          <div className="card-head">
            <div>
              <h3>Import Blogger XML</h3>
              <div className="card-sub">
                Paste a Blogger template, or open its XML file. Only the layout — sections and
                gadgets — is imported here. The full theme import (colours, templates) runs
                server-side.
              </div>
            </div>
            <div className="card-actions">
              <Button variant="secondary" onClick={() => fileRef.current?.click()}>
                Open XML file
              </Button>
              <Button onClick={doImport} disabled={!importText.trim()}>
                Import layout
              </Button>
              <Button variant="secondary" onClick={() => setImportOpen(false)}>
                Close
              </Button>
            </div>
          </div>
          <input
            ref={fileRef}
            type="file"
            accept=".xml,text/xml"
            hidden
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (file) void onFile(file);
              e.target.value = "";
            }}
          />
          <div className="field">
            <label>Blogger template XML</label>
            <textarea
              rows={10}
              value={importText}
              onChange={(e) => setImportText(e.target.value)}
              placeholder={"<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<!DOCTYPE html>\n<html b:version=\"2\" …>"}
            />
          </div>
          <p className="muted">
            Gadgets with no Wordless version are kept as-is and show nothing on the site — the
            import report lists them. Blogger&rsquo;s template code (b:if, b:loop, data:…) is not
            converted; the report counts it.
          </p>
        </Card>
      ) : null}

      <div className="card">
        <h3>What the layout can and cannot do</h3>
        <p className="muted">
          Sections and gadgets round-trip to Blogger XML. What does not round-trip: the Wordless
          block templates (Blogger renders from its own template code, which the import never
          converts), follower counts and past stats (they live with Google, not in the template
          file), and links or settings that live in Blogger&rsquo;s settings rather than in the
          template file — the import report names each one. See docs/v3/09-blogger-compatibility.md
          for the full list.
        </p>
      </div>
    </div>
  );
}
