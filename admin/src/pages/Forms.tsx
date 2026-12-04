/**
 * Forms (WORDLESS v3, Package B — new-plugins builder #1).
 *
 * Drag-and-drop is the builder's later phase; this page is the
 * working form builder for v3.0: add fields (text, email, phone,
 * textarea, select, checkbox, number, date), reorder them, publish
 * the form, and read its entries. Submissions are protected by a
 * honeypot, a per-hour rate limit and a simple arithmetic challenge
 * — no paid captcha. A notification mail goes to the form's address
 * through the kernel mail service on every submit. Entries export
 * to CSV.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type { FormEntry, FormField, FormFieldType, WordlessForm } from "../lib/types";
import { EmptyState, ErrorBox, Spinner } from "../components/ui";
import { Card } from "../components/elements";

const FIELD_TYPES: FormFieldType[] = ["text", "email", "phone", "textarea", "select", "checkbox", "number", "date"];

function blankField(): FormField {
  return { key: `field_${Math.floor(Math.random() * 100000)}`, label: "", type: "text", required: false };
}

export function FormsPage(): React.ReactElement {
  const [forms, setForms] = useState<WordlessForm[]>([]);
  const [selected, setSelected] = useState<WordlessForm | null>(null);
  const [entries, setEntries] = useState<FormEntry[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);

  const [newName, setNewName] = useState("");
  const [newSlug, setNewSlug] = useState("");
  const [newNotify, setNewNotify] = useState("");
  const [fields, setFields] = useState<FormField[]>([
    { key: "name", label: "Full name", type: "text", required: true },
    { key: "email", label: "Email address", type: "email", required: true },
    { key: "message", label: "Message", type: "textarea", required: true },
  ]);

  const load = useCallback(async () => {
    try {
      const r = await api.listForms();
      setForms(r.forms);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load forms.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const selectForm = useCallback(async (form: WordlessForm) => {
    setSelected(form);
    try {
      const r = await api.listFormEntries(form.id);
      setEntries(r.entries);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load entries.");
    }
  }, []);

  const moveField = (index: number, dir: -1 | 1): void => {
    setFields((prev) => {
      const next = [...prev];
      const to = index + dir;
      if (to < 0 || to >= next.length) return prev;
      const [moved] = next.splice(index, 1);
      if (moved) next.splice(to, 0, moved);
      return next;
    });
  };

  const createForm = async (): Promise<void> => {
    if (newName.trim() === "") return;
    const cleaned = fields.filter((f) => f.label.trim() !== "");
    if (cleaned.length === 0) {
      setError("Add at least one field with a label.");
      return;
    }
    setBusy(true);
    try {
      const form = await api.createForm({
        name: newName.trim(),
        slug: newSlug.trim() === "" ? undefined : newSlug.trim(),
        fields: cleaned,
        notificationEmail: newNotify.trim() === "" ? undefined : newNotify.trim(),
        status: "published",
      });
      setNewName("");
      setNewSlug("");
      setNewNotify("");
      setNotice(`Form “${form.name}” published at /forms/${form.slug}.`);
      await load();
      await selectForm(form);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create form.");
    } finally {
      setBusy(false);
    }
  };

  const publishToggle = async (form: WordlessForm): Promise<void> => {
    try {
      const updated = await api.updateForm(form.id, { status: form.status === "published" ? "draft" : "published" });
      setNotice(`Form “${updated.name}” is now ${updated.status}.`);
      await load();
      if (selected?.id === form.id) await selectForm(updated);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to update form.");
    }
  };

  const downloadCsv = async (form: WordlessForm): Promise<void> => {
    try {
      const res = await fetch(`/api/forms/${form.id}/entries.csv`, { credentials: "same-origin" });
      if (!res.ok) throw new Error(`CSV export failed (${res.status}).`);
      const blob = await res.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `form-${form.slug}-entries.csv`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to export CSV.");
    }
  };

  const deleteEntry = async (entryId: number): Promise<void> => {
    if (!selected) return;
    try {
      await api.deleteFormEntry(entryId);
      await selectForm(selected);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to delete entry.");
    }
  };

  if (loading) return <Spinner />;

  return (
    <div>
      <h1>Forms</h1>
      <p>Build contact, admission, order and survey forms. Spam protection is a honeypot, a per-hour rate limit and a simple arithmetic challenge — no paid captcha. Every submit notifies the form’s email address through the kernel mail service.</p>
      {error !== null && <ErrorBox message={error} onDismiss={() => setError(null)} />}
      {notice !== null && <p role="status">{notice}</p>}

      <Card title="Forms">
        {forms.length === 0 ? (
          <EmptyState>No forms yet — build your first one below.</EmptyState>
        ) : (
          <table>
            <thead><tr><th>Name</th><th>Slug</th><th>Status</th><th>Fields</th><th></th><th></th></tr></thead>
            <tbody>
              {forms.map((f) => (
                <tr key={f.id}>
                  <td>{f.name}</td>
                  <td>{f.slug}</td>
                  <td>{f.status}</td>
                  <td>{f.fields.length}</td>
                  <td><button type="button" onClick={() => void selectForm(f)}>Entries</button></td>
                  <td>
                    <button type="button" onClick={() => void publishToggle(f)}>
                      {f.status === "published" ? "Unpublish" : "Publish"}
                    </button>{" "}
                    <a href={`/forms/${encodeURIComponent(f.slug)}`} target="_blank" rel="noreferrer">View</a>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>

      <Card title="New form">
        <label>Name<input value={newName} onChange={(e) => setNewName(e.target.value)} maxLength={120} placeholder="Contact us" /></label>
        <label>Slug (optional)<input value={newSlug} onChange={(e) => setNewSlug(e.target.value)} maxLength={80} placeholder="contact" /></label>
        <label>Notify this email on every submit<input value={newNotify} onChange={(e) => setNewNotify(e.target.value)} type="email" maxLength={200} placeholder="hello@example.com" /></label>
        <h3>Fields (use ↑ ↓ to reorder)</h3>
        {fields.map((f, i) => (
          <div key={f.key} style={{ display: "flex", gap: 8, alignItems: "center", marginBottom: 8 }}>
            <input
              value={f.label}
              onChange={(e) => setFields((prev) => prev.map((x, xi) => (xi === i ? { ...x, label: e.target.value } : x)))}
              placeholder="Label"
              maxLength={80}
              aria-label="Field label"
            />
            <select
              value={f.type}
              onChange={(e) => setFields((prev) => prev.map((x, xi) => (xi === i ? { ...x, type: e.target.value as FormFieldType } : x)))}
              aria-label="Field type"
            >
              {FIELD_TYPES.map((t) => <option key={t} value={t}>{t}</option>)}
            </select>
            <label>
              <input
                type="checkbox"
                checked={f.required ?? false}
                onChange={(e) => setFields((prev) => prev.map((x, xi) => (xi === i ? { ...x, required: e.target.checked } : x)))}
              /> Required
            </label>
            <button type="button" onClick={() => moveField(i, -1)} aria-label="Move field up">↑</button>
            <button type="button" onClick={() => moveField(i, 1)} aria-label="Move field down">↓</button>
            <button type="button" onClick={() => setFields((prev) => prev.filter((_, xi) => xi !== i))}>Remove</button>
          </div>
        ))}
        <button type="button" onClick={() => setFields((prev) => [...prev, blankField()])}>Add field</button>{" "}
        <button type="button" className="btn-primary" disabled={busy || newName.trim() === ""} onClick={() => void createForm()}>
          Create and publish form
        </button>
      </Card>

      {selected !== null && (
        <Card title={`Entries: ${selected.name}`}>
          <p>
            Public page: <a href={`/forms/${encodeURIComponent(selected.slug)}`} target="_blank" rel="noreferrer">/forms/{selected.slug}</a>{" "}
            <button type="button" onClick={() => void downloadCsv(selected)}>Export CSV</button>
          </p>
          {entries.length === 0 ? (
            <EmptyState>No entries yet.</EmptyState>
          ) : (
            <table>
              <thead>
                <tr>
                  <th>Submitted</th>
                  {selected.fields.map((f) => <th key={f.key}>{f.label}</th>)}
                  <th></th>
                </tr>
              </thead>
              <tbody>
                {entries.map((en) => (
                  <tr key={en.id}>
                    <td>{en.createdAt.slice(0, 19).replace("T", " ")}</td>
                    {selected.fields.map((f) => <td key={f.key}>{en.data[f.key] ?? "—"}</td>)}
                    <td><button type="button" onClick={() => void deleteEntry(en.id)}>Delete</button></td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </Card>
      )}
    </div>
  );
}
