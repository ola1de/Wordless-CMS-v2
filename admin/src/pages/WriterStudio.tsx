/**
 * Writer Studio (P1) — the Word-style writer replacing the v2 editor.
 *
 * Built on the v3 document model (docs/v3/04-document-model.md):
 * document JSON in `post_content`, ribbon (Home / Insert / Review),
 * theme-width page canvas, one-click styles from theme tokens,
 * autosave every 10 s with a visible save state, full version history
 * with one-click restore, and a local-storage draft backup so closing
 * the tab mid-draft loses nothing. Post and page are one tool — the
 * difference is a setting (`type` prop), not a different editor.
 *
 * Ribbon tools operate on blocks, never on raw HTML. Per-block font
 * and size do not exist in the v3 document model (type comes from the
 * theme's tokens via Styles); the Home tab's size control is canvas
 * zoom (a view preference, like Word's zoom — it never changes the
 * document). Spelling has no provider yet: the Review tab says so
 * honestly instead of inventing a score (04 §8.7).
 */
import { useEffect, useRef, useState } from "react";
import { api, ApiError } from "../lib/api";
import { formatDateTime } from "../lib/format";
import {
  diagramForLayout,
  layoutChoiceToMeta,
  layoutsForKind,
  parseLayoutChoice,
} from "../lib/layouts";
import type { Layout, LayoutsResponse, PageLayoutChoice, SidebarSide, LayoutWidth } from "../lib/layouts";
import { LayoutDiagram } from "../components/LayoutDiagram";
import WriterAiPanel from "../components/WriterAiPanel";
import { postUrl } from "../lib/permalinks";
import type { MediaItem, MediaList, MembershipPlan, Post, PostSeo, Revision, RevisionDiff, SeoAnalysis, Term } from "../lib/types";
import { Alert, Badge, Button, Card, EmptyState, Input, Modal, Select, Skeleton, Table } from "../components/elements";
import { Icon } from "../components/icons";
import {
  clearLocalDraft,
  contentToDocument,
  documentToStorage,
  emptyDocument,
  emptyParagraphBlock,
  htmlToMarkers,
  loadLocalDraft,
  localDraftKey,
  markersToHtml,
  newDocBlockId,
  plainTextOfDocument,
  readingTimeMinutes,
  saveLocalDraft,
  splitBlockInDocument,
  splitListItemInDocument,
  stripMarkers,
  validateDocumentClient,
  wordCountOfDocument,
} from "../lib/document";
import { focusEditable, splitEditableAtCaret } from "../editor/caret";
import type { DocBlock, LocalDraft, V3Document } from "../lib/document";

export interface WriterSettings {
  timezone: string;
  permalinkStructure: string;
}

type RibbonTab = "home" | "insert" | "review";

const SLASHABLE: Array<{ type: DocBlock["type"]; label: string }> = [
  { type: "paragraph", label: "Paragraph" },
  { type: "heading", label: "Heading" },
  { type: "list", label: "List" },
  { type: "quote", label: "Quote" },
  { type: "image", label: "Image" },
  { type: "code", label: "Code" },
  { type: "table", label: "Table" },
  { type: "embed", label: "Video embed" },
];

function blankBlock(type: DocBlock["type"]): DocBlock {
  switch (type) {
    case "heading":
      return { id: newDocBlockId(), type, attrs: { level: 2 }, content: "" };
    case "list":
      return { id: newDocBlockId(), type, attrs: { ordered: false, items: [""] }, content: "" };
    case "quote":
      return { id: newDocBlockId(), type, attrs: {}, content: "" };
    case "image":
      return { id: newDocBlockId(), type, attrs: { mediaId: 0, alt: "", size: "large", align: "center" }, content: "" };
    case "code":
      return { id: newDocBlockId(), type, attrs: {}, content: "" };
    case "table":
      return {
        id: newDocBlockId(),
        type,
        attrs: { hasHeader: true, rows: [["", ""], ["", ""]] },
        content: "",
      };
    case "embed":
      return { id: newDocBlockId(), type, attrs: { provider: "youtube", url: "" }, content: "" };
    case "gallery":
      return { id: newDocBlockId(), type, attrs: { mediaIds: [], columns: 3 }, content: "" };
    case "raw":
      return { id: newDocBlockId(), type, attrs: { html: "" }, content: "" };
    case "paragraph":
    default:
      return emptyParagraphBlock();
  }
}

function toLocalInputValue(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const pad = (n: number): string => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function fromLocalInputValue(value: string): string | null {
  const d = new Date(value);
  return Number.isNaN(d.getTime()) ? null : d.toISOString();
}

/** "9:41 am" — the Nigerian 12-hour display format (01 §7). */
function saveTime(date: Date): string {
  return date.toLocaleTimeString("en-NG", { hour: "numeric", minute: "2-digit" });
}

/** Media picker modal: pick one image, or several for a gallery. */
function MediaPicker({
  title,
  multi,
  onSelect,
  onSelectMany,
  onClose,
}: {
  title: string;
  multi?: boolean;
  onSelect: (item: MediaItem) => void;
  onSelectMany?: (items: MediaItem[]) => void;
  onClose: () => void;
}): React.ReactElement {
  const [list, setList] = useState<MediaList | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [uploading, setUploading] = useState(false);
  const [selected, setSelected] = useState<MediaItem[]>([]);

  const load = async (): Promise<void> => {
    try {
      setList(await api.get<MediaList>("/api/media?per_page=24"));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load media.");
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const upload = async (file: File): Promise<void> => {
    setUploading(true);
    setError(null);
    try {
      const item = await api.uploadMedia(file);
      await load();
      if (multi) setSelected((prev) => [...prev, item]);
      else onSelect(item);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Upload failed.");
    } finally {
      setUploading(false);
    }
  };

  const toggle = (item: MediaItem): void => {
    if (!multi) {
      onSelect(item);
      return;
    }
    setSelected((prev) =>
      prev.some((s) => s.id === item.id) ? prev.filter((s) => s.id !== item.id) : [...prev, item],
    );
  };

  return (
    <Modal title={title} onClose={onClose}>
      {error ? <Alert tone="err" onDismiss={() => setError(null)}>{error}</Alert> : null}
      <Input
        label="Upload a new image"
        type="file"
        accept="image/*,.pdf"
        disabled={uploading}
        onChange={(e) => {
          const file = e.target.files?.[0];
          if (file) void upload(file);
        }}
      />
      {uploading ? <p className="muted">Uploading…</p> : null}
      {!list ? (
        <Skeleton label="Loading media" />
      ) : list.media.length === 0 ? (
        <EmptyState icon="image" title="No media yet" description="Upload an image above." />
      ) : (
        <div className="media-grid">
          {list.media
            .filter((m) => m.mimeType.startsWith("image/"))
            .map((item) => {
              const picked = multi && selected.some((s) => s.id === item.id);
              return (
                <button
                  key={item.id}
                  type="button"
                  className="media-card"
                  aria-pressed={multi ? picked : undefined}
                  onClick={() => toggle(item)}
                  style={picked ? { outline: "2px solid var(--wl-color-accent)", outlineOffset: 2 } : { padding: 0, textAlign: "left" }}
                >
                  <span className="thumb">
                    <img src={item.url} alt={item.alt || item.filename} />
                  </span>
                  <span className="meta">
                    <span className="name">{item.filename}</span>
                    {picked ? <span className="sub">Selected</span> : null}
                  </span>
                </button>
              );
            })}
        </div>
      )}
      <div className="actions">
        {multi ? (
          <Button
            variant="primary"
            disabled={selected.length < 2}
            onClick={() => onSelectMany?.(selected)}
          >
            Insert gallery ({selected.length} images)
          </Button>
        ) : null}
        <Button variant="ghost" onClick={onClose}>Cancel</Button>
      </div>
    </Modal>
  );
}

type AutosaveState =
  | { kind: "idle" }
  | { kind: "dirty" }
  | { kind: "saving" }
  | { kind: "saved"; at: string }
  | { kind: "failed"; message: string };

export function WriterStudioPage({
  type,
  postId,
  settings,
  onDone,
}: {
  type: "post" | "page";
  postId?: number;
  settings: WriterSettings;
  onDone: () => void;
}): React.ReactElement {
  const [post, setPost] = useState<Post | null>(null);
  const [title, setTitle] = useState("");
  const [slug, setSlug] = useState("");
  const [status, setStatus] = useState("draft");
  const [excerpt, setExcerpt] = useState("");
  const [doc, setDoc] = useState<V3Document>(() => emptyDocument());
  const [docEpoch, setDocEpoch] = useState(0);
  const [loading, setLoading] = useState(postId !== undefined);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [pickerFor, setPickerFor] = useState<string | null>(null);
  const [pickerMulti, setPickerMulti] = useState(false);
  const [revisions, setRevisions] = useState<Revision[] | null>(null);
  const [autosave, setAutosave] = useState<AutosaveState>({ kind: "idle" });
  const [seo, setSeo] = useState<PostSeo | null>(null);
  const [seoDraft, setSeoDraft] = useState<PostSeo | null>(null);
  const [analysis, setAnalysis] = useState<SeoAnalysis | null>(null);
  const [seoSaving, setSeoSaving] = useState(false);
  const [allCategories, setAllCategories] = useState<Term[]>([]);
  const [allTags, setAllTags] = useState<Term[]>([]);
  const [termsError, setTermsError] = useState<string | null>(null);
  const [selectedCategoryIds, setSelectedCategoryIds] = useState<number[]>([]);
  const [selectedTagIds, setSelectedTagIds] = useState<number[]>([]);
  const [newCategoryName, setNewCategoryName] = useState("");
  const [tagInput, setTagInput] = useState("");
  const [tagSaving, setTagSaving] = useState(false);
  const [featuredImageId, setFeaturedImageId] = useState<number | null>(null);
  const [featuredImage, setFeaturedImage] = useState<MediaItem | null>(null);
  // Layouts (Package B, 05 §5): the per-page layout choice, stored in
  // `_wl_layout` postmeta. `null` = the kind default.
  const [layouts, setLayouts] = useState<LayoutsResponse | null>(null);
  const [layoutsError, setLayoutsError] = useState<string | null>(null);
  const [layoutChoice, setLayoutChoice] = useState<PageLayoutChoice | null>(null);
  const [savedLayoutMeta, setSavedLayoutMeta] = useState<string | null>(null);
  const [publishAt, setPublishAt] = useState<string | null>(null);
  const [scheduleInput, setScheduleInput] = useState("");
  // Membership (new-plugins #2): the post's gate — "" = open to
  // everyone, "members" = any active subscription, or one plan slug.
  // `plans === null` means the Membership plugin is not active on
  // this site, so the gate card stays hidden.
  const [membershipPlans, setMembershipPlans] = useState<MembershipPlan[] | null>(null);
  const [membershipGate, setMembershipGate] = useState("");
  const [slash, setSlash] = useState<{ blockId: string; query: string } | null>(null);
  const [draggedId, setDraggedId] = useState<string | null>(null);
  const [dropTargetId, setDropTargetId] = useState<string | null>(null);
  const [diff, setDiff] = useState<{ fromId: number; toId: number; diff: RevisionDiff } | null>(null);
  const [diffLoading, setDiffLoading] = useState(false);
  const [ribbonTab, setRibbonTab] = useState<RibbonTab>("home");
  const [activeBlockId, setActiveBlockId] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [zoom, setZoom] = useState(100);
  const [embedUrl, setEmbedUrl] = useState("");
  const [tableRows, setTableRows] = useState(2);
  const [tableCols, setTableCols] = useState(3);
  const [linkDialog, setLinkDialog] = useState(false);
  const [linkUrl, setLinkUrl] = useState("https://");
  const [convertedNote, setConvertedNote] = useState<string | null>(null);
  const [mediaCache, setMediaCache] = useState<Record<number, MediaItem>>({});
  const dirtyRef = useRef(false);
  // After an Enter split, the caret moves into the new block (or the
  // next list item). The focus effect below applies this once the
  // re-render that mounts the new block has run.
  const pendingFocusRef = useRef<{ blockId: string; itemIndex?: number } | null>(null);
  // The keyboard handler is registered once; it calls through this ref
  // so Ctrl+S always saves the latest state, not first-render state.
  const saveRef = useRef<(mode: "draft" | "publish" | "schedule") => Promise<void>>(async () => {});
  const stateRef = useRef({ title, slug, status, excerpt, doc, post, featuredImageId });
  stateRef.current = { title, slug, status, excerpt, doc, post, featuredImageId };
  const localKey = localDraftKey(postId ?? null, type);
  const localSaveTimer = useRef<number | null>(null);
  const savedRangeRef = useRef<Range | null>(null);

  const markDirty = (): void => {
    dirtyRef.current = true;
    setAutosave((prev) => (prev.kind === "saved" || prev.kind === "idle" ? { kind: "dirty" } : prev));
  };

  const updateDoc = (next: V3Document): void => {
    markDirty();
    setDoc(next);
  };

  const updateBlock = (id: string, patch: Partial<DocBlock> | ((b: DocBlock) => DocBlock)): void => {
    markDirty();
    setDoc((prev) => ({
      ...prev,
      blocks: prev.blocks.map((b) =>
        b.id === id ? (typeof patch === "function" ? patch(b) : { ...b, ...patch }) : b,
      ),
    }));
  };

  const cacheMedia = (item: MediaItem): void => {
    setMediaCache((prev) => ({ ...prev, [item.id]: item }));
  };

  // Mirror every edit to a local draft backup (debounced). The server
  // autosave is the source of truth once it lands; this backup is the
  // net for a tab closed inside the 10-second window.
  useEffect(() => {
    if (localSaveTimer.current !== null) window.clearTimeout(localSaveTimer.current);
    localSaveTimer.current = window.setTimeout(() => {
      const s = stateRef.current;
      const draft: LocalDraft = {
        title: s.title,
        slug: s.slug,
        excerpt: s.excerpt,
        doc: s.doc,
        savedAt: Date.now(),
      };
      saveLocalDraft(localKey, draft);
    }, 300);
    return () => {
      if (localSaveTimer.current !== null) window.clearTimeout(localSaveTimer.current);
    };
  }, [doc, title, slug, excerpt, localKey]);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const [cats, tags] = await Promise.all([api.listTerms("category"), api.listTerms("post_tag")]);
        if (cancelled) return;
        setAllCategories(cats.terms);
        setAllTags(tags.terms);
      } catch (err) {
        if (!cancelled) setTermsError(err instanceof Error ? err.message : "Failed to load categories and tags.");
      }
    })();
    // Layouts (05 §5, §10): the picker lists come from the server —
    // theme layouts first, then active plugin layouts + fallbacks.
    void (async () => {
      try {
        const data = await api.getLayouts();
        if (!cancelled) setLayouts(data);
      } catch (err) {
        if (!cancelled) setLayoutsError(err instanceof Error ? err.message : "Failed to load layouts.");
      }
    })();
    // Membership (new-plugins #2): the gate picker lists the site's
    // plans. A 404 means the plugin is not active here — the card
    // stays hidden instead of erroring.
    void (async () => {
      try {
        const data = await api.listMembershipPlans();
        // Defensive: accept either shape — the api layer normalises
        // to { plans }, but never store `undefined` here: an undefined
        // value passes the `!== null` render guard and crashes .filter.
        if (!cancelled) setMembershipPlans(Array.isArray(data) ? data : (data?.plans ?? []));
      } catch {
        if (!cancelled) setMembershipPlans(null);
      }
    })();
    if (postId === undefined) {
      // A brand-new post: restore the local draft backup if one exists
      // (a tab closed before the first autosave).
      const backup = loadLocalDraft(localKey);
      if (backup) {
        setTitle(backup.title);
        setSlug(backup.slug);
        setExcerpt(backup.excerpt);
        setDoc(backup.doc);
        setDocEpoch((n) => n + 1);
        setNotice(`Restored an unsaved draft from this browser (saved ${saveTime(new Date(backup.savedAt))}). Nothing was lost.`);
      }
      return;
    }
    (async () => {
      try {
        const loaded = await api.get<Post>(`/api/posts/${postId}`);
        if (cancelled) return;
        setPost(loaded);
        setTitle(loaded.title);
        setSlug(loaded.slug);
        setStatus(loaded.status);
        setExcerpt(loaded.excerpt ?? "");
        setPublishAt(loaded.publishAt ?? null);
        setScheduleInput(loaded.publishAt ? toLocalInputValue(loaded.publishAt) : "");
        setMembershipGate(loaded.membershipGate ?? "");
        // The server autosave is a revision row, not the post row
        // (WordPress semantics: an autosave never overwrites the saved
        // post). Fetch the list now so a newer autosave can win over
        // the saved copy on open — without this, edits made on another
        // device would sit in the revision list but never load.
        const revs = await api.get<Revision[]>(`/api/posts/${postId}/revisions`).catch(() => [] as Revision[]);
        if (cancelled) return;
        setRevisions(revs);
        const autosave = revs
          .filter((r) => r.isAutosave)
          .sort((a, b) => Date.parse(b.date) - Date.parse(a.date))[0];
        const { doc: parsed, convertedFromV2, rawCount } = contentToDocument(loaded.content || "");
        // A local backup newer than the server copy wins (tab closed
        // inside the autosave window); otherwise the server copy wins.
        const backup = loadLocalDraft(localKey);
        const serverTime = Date.parse(loaded.modified || "") || 0;
        const autosaveIsNewer =
          autosave !== undefined && (Date.parse(autosave.date) || 0) > serverTime && autosave.content !== loaded.content;
        const conversionNote = (converted: boolean, raw: number): string | null =>
          converted
            ? raw > 0
              ? `This ${type} was written in the old editor, so it was converted to the new document format. ${raw} block${raw === 1 ? "" : "s"} came from another editor and ${raw === 1 ? "is" : "are"} kept exactly as stored (shown below, renders as nothing on the site).`
              : `This ${type} was written in the old editor, so it was converted to the new document format. Save to keep the new format.`
            : raw > 0
              ? `${raw} block${raw === 1 ? "" : "s"} in this ${type} came from another editor and ${raw === 1 ? "is" : "are"} kept exactly as stored (shown below, renders as nothing on the site).`
              : null;
        if (backup && backup.savedAt > serverTime && documentToStorage(backup.doc) !== documentToStorage(parsed)) {
          setTitle(backup.title);
          setSlug(backup.slug);
          setExcerpt(backup.excerpt);
          setDoc(backup.doc);
          setNotice(`Restored unsaved edits from this browser (saved ${saveTime(new Date(backup.savedAt))}) — newer than the server copy. Save to keep them.`);
          markDirty();
        } else if (autosaveIsNewer && autosave !== undefined) {
          // A newer autosave from this or another device: load it, say
          // so plainly, and leave it dirty so the next autosave keeps
          // it (a save makes it permanent).
          const auto = contentToDocument(autosave.content);
          setTitle(autosave.title);
          setExcerpt(autosave.excerpt ?? "");
          setDoc(auto.doc);
          const note = conversionNote(auto.convertedFromV2, auto.rawCount);
          if (note) setConvertedNote(note);
          setNotice(`Restored the autosave from ${saveTime(new Date(autosave.date))} — newer than the last saved version. Save to keep it.`);
          markDirty();
        } else {
          setDoc(parsed);
          const note = conversionNote(convertedFromV2, rawCount);
          if (note) setConvertedNote(note);
        }
        setDocEpoch((n) => n + 1);
        // Resolve media ids the document references, for the canvas.
        const ids = new Set<number>();
        for (const b of parsed.blocks) {
          const mediaId = b.attrs.mediaId as number | undefined;
          if (typeof mediaId === "number" && mediaId > 0) ids.add(mediaId);
          for (const mid of (b.attrs.mediaIds as number[] | undefined) ?? []) if (mid > 0) ids.add(mid);
        }
        if (loaded.featuredImageId) ids.add(loaded.featuredImageId);
        for (const id of ids) {
          try {
            const item = await api.getMedia(id);
            if (!cancelled) cacheMedia(item);
          } catch {
            // A missing attachment renders as nothing; the validator
            // will flag it on save.
          }
        }
        if (loaded.featuredImageId) {
          setFeaturedImageId(loaded.featuredImageId);
          try {
            setFeaturedImage(await api.getMedia(loaded.featuredImageId));
          } catch {
            // Stale id: shown as missing in the panel, cleared on save.
          }
        }
        const [cats, tags] = await Promise.all([
          api.getPostTerms(postId, "category"),
          api.getPostTerms(postId, "post_tag"),
        ]);
        if (cancelled) return;
        setSelectedCategoryIds(cats.map((t) => t.termTaxonomyId));
        setSelectedTagIds(tags.map((t) => t.termTaxonomyId));
        // Revisions were already fetched above (the autosave check).
        const seoFields = await api.getPostSeo(postId);
        if (cancelled) return;
        setSeo(seoFields);
        setSeoDraft(seoFields);
        setAnalysis(await api.getPostSeoAnalysis(postId));
        // Layouts (05 §5): the stored `_wl_layout` choice. An invalid
        // value is ignored (kind default applies) — never an error.
        try {
          const meta = await api.getPostMeta(postId);
          if (!cancelled) {
            const raw = meta._wl_layout ?? null;
            setSavedLayoutMeta(raw);
            setLayoutChoice(parseLayoutChoice(raw));
          }
        } catch {
          if (!cancelled) setSavedLayoutMeta(null);
        }
      } catch (err) {
        if (!cancelled) setError(err instanceof Error ? err.message : "Failed to load the content.");
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [postId]);

  // Autosave every 10 s after the last edit (04 §5). For a new post
  // the first autosave creates the draft, so a tab closed at any
  // point after typing has a server copy. Autosave stores the draft
  // as-is (the revisions endpoint does not validate); the publish
  // save validates and refuses with the block id and rule.
  useEffect(() => {
    if (!dirtyRef.current) return;
    const timer = window.setTimeout(() => {
      if (!dirtyRef.current) return;
      const s = stateRef.current;
      const content = documentToStorage(s.doc);
      setAutosave({ kind: "saving" });
      const run = async (): Promise<void> => {
        let id = s.post?.id;
        if (id === undefined) {
          const created = await api.post<Post>("/api/posts", {
            title: s.title,
            content,
            slug: s.slug.trim() || undefined,
            status: "draft",
            excerpt: s.excerpt,
            type,
            featuredImageId: s.featuredImageId ?? undefined,
          });
          id = created.id;
          setPost(created);
          window.location.hash = `#/${type === "page" ? "pages" : "posts"}/${created.id}/edit`;
        } else {
          await api.post<Revision>(`/api/posts/${id}/autosave`, { title: s.title, content });
        }
        dirtyRef.current = false;
        setAutosave({ kind: "saved", at: saveTime(new Date()) });
        const revs = await api.get<Revision[]>(`/api/posts/${id}/revisions`);
        setRevisions(revs);
      };
      void run().catch(() => {
        setAutosave({ kind: "failed", message: "Autosave failed — your latest edits are not saved yet. The local backup is still in this browser; save manually." });
      });
    }, 10000);
    return () => window.clearTimeout(timer);
  }, [doc, title, excerpt, slug, type]);

  // Enter-split focus: after the document re-renders with the new
  // block, put the caret at the start of it (or of the next list
  // item). Runs only when a split asked for it — every other edit
  // leaves focus exactly where the writer put it.
  useEffect(() => {
    const pending = pendingFocusRef.current;
    if (!pending) return;
    pendingFocusRef.current = null;
    const selector =
      pending.itemIndex === undefined
        ? `[data-block-id="${pending.blockId}"] [contenteditable]`
        : `[data-block-id="${pending.blockId}"] [contenteditable][data-item-index="${pending.itemIndex}"]`;
    const el = document.querySelector<HTMLElement>(selector);
    if (el) focusEditable(el, "start");
  }, [doc]);

  // Keyboard-first (04 §6): Ctrl/Cmd+B bold, Ctrl/Cmd+I italic,
  // Ctrl/Cmd+K link, Ctrl/Cmd+S save a revision (a draft save).
  useEffect(() => {
    const onKey = (e: KeyboardEvent): void => {
      if (!(e.ctrlKey || e.metaKey)) return;
      const key = e.key.toLowerCase();
      if (key === "s") {
        e.preventDefault();
        void saveRef.current("draft");
      } else if (key === "b" || key === "i") {
        const el = document.activeElement as HTMLElement | null;
        if (el?.isContentEditable) {
          e.preventDefault();
          document.execCommand(key === "b" ? "bold" : "italic", false);
          markDirty();
        }
      } else if (key === "k") {
        const el = document.activeElement as HTMLElement | null;
        const sel = window.getSelection();
        if (el?.isContentEditable && sel && !sel.isCollapsed) {
          e.preventDefault();
          savedRangeRef.current = sel.getRangeAt(0).cloneRange();
          setLinkUrl("https://");
          setLinkDialog(true);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const applyLink = (): void => {
    const range = savedRangeRef.current;
    if (!range) {
      setLinkDialog(false);
      return;
    }
    const sel = window.getSelection();
    if (sel) {
      sel.removeAllRanges();
      sel.addRange(range);
    }
    document.execCommand("createLink", false, linkUrl.trim());
    savedRangeRef.current = null;
    setLinkDialog(false);
    markDirty();
  };

  const insertBlockAfter = (afterId: string | null, block: DocBlock): void => {
    markDirty();
    setDoc((prev) => {
      const blocks = [...prev.blocks];
      const idx = afterId === null ? blocks.length - 1 : blocks.findIndex((b) => b.id === afterId);
      blocks.splice(idx + 1, 0, block);
      return { ...prev, blocks };
    });
    setActiveBlockId(block.id);
  };

  /** Enter in a text block splits it at the caret (WordPress
   *  behaviour): the text after the caret becomes a new block below
   *  and the caret moves into it. `before`/`after` are the marker
   *  text either side of the caret, converted from the live DOM. */
  const splitBlock = (id: string, before: string, after: string): void => {
    const result = splitBlockInDocument(stateRef.current.doc, id, before, after);
    if (!result) return;
    markDirty();
    setDoc(result.doc);
    setActiveBlockId(result.focus.blockId);
    pendingFocusRef.current = result.focus;
  };

  /** Enter in a list item splits the item, or leaves the list when
   *  the item is empty. */
  const splitListItem = (id: string, index: number, before: string, after: string): void => {
    const result = splitListItemInDocument(stateRef.current.doc, id, index, before, after);
    if (!result) return;
    markDirty();
    setDoc(result.doc);
    setActiveBlockId(result.focus.blockId);
    pendingFocusRef.current = result.focus;
  };

  const replaceBlock = (id: string, type: DocBlock["type"]): void => {
    markDirty();
    setSlash(null);
    setDoc((prev) => ({
      ...prev,
      blocks: prev.blocks.map((b) => (b.id === id ? { ...blankBlock(type), id } : b)),
    }));
  };

  const moveBlock = (id: string, dir: -1 | 1): void => {
    markDirty();
    setDoc((prev) => {
      const idx = prev.blocks.findIndex((b) => b.id === id);
      const to = idx + dir;
      if (idx < 0 || to < 0 || to >= prev.blocks.length) return prev;
      const blocks = [...prev.blocks];
      const [moved] = blocks.splice(idx, 1);
      if (moved) blocks.splice(to, 0, moved);
      return { ...prev, blocks };
    });
  };

  const moveBlockTo = (fromId: string, toId: string): void => {
    if (fromId === toId) return;
    markDirty();
    setDoc((prev) => {
      const from = prev.blocks.findIndex((b) => b.id === fromId);
      const to = prev.blocks.findIndex((b) => b.id === toId);
      if (from < 0 || to < 0) return prev;
      const blocks = [...prev.blocks];
      const [moved] = blocks.splice(from, 1);
      if (!moved) return prev;
      blocks.splice(to, 0, moved);
      return { ...prev, blocks };
    });
  };

  const deleteBlock = (id: string): void => {
    markDirty();
    setDoc((prev) => (prev.blocks.length <= 1 ? prev : { ...prev, blocks: prev.blocks.filter((b) => b.id !== id) }));
  };

  const activeBlock = doc.blocks.find((b) => b.id === activeBlockId) ?? doc.blocks[doc.blocks.length - 1] ?? null;

  const applyStyle = (style: "normal" | "h1" | "h2" | "quote" | "caption"): void => {
    if (!activeBlock) return;
    if (style === "caption") {
      if (activeBlock.type !== "image") {
        setNotice("Caption applies to an image — select an image block first.");
        return;
      }
      document.getElementById(`cap-${activeBlock.id}`)?.focus();
      return;
    }
    if (style === "h1" && doc.blocks[0]?.id !== activeBlock.id) {
      setNotice("Heading 1 is the document title — only the first block can be Heading 1.");
      return;
    }
    markDirty();
    setDoc((prev) => ({
      ...prev,
      blocks: prev.blocks.map((b) => {
        if (b.id !== activeBlock.id) return b;
        switch (style) {
          case "normal":
            return { ...b, type: "paragraph", attrs: {}, content: b.content };
          case "h1":
            return { ...b, type: "heading", attrs: { level: 1 }, content: stripMarkers(b.content) };
          case "h2":
            return { ...b, type: "heading", attrs: { level: 2 }, content: stripMarkers(b.content) };
          case "quote":
            return { ...b, type: "quote", attrs: {}, content: b.content };
          default:
            return b;
        }
      }),
    }));
  };

  const styleOf = (b: DocBlock | null): string => {
    if (!b) return "normal";
    if (b.type === "heading") return b.attrs.level === 1 ? "h1" : "h2";
    if (b.type === "quote") return "quote";
    if (b.type === "image") return "caption";
    return "normal";
  };

  const setAlignment = (align: string): void => {
    if (!activeBlock || activeBlock.type !== "paragraph") {
      setNotice("Alignment applies to a paragraph — select a paragraph block first.");
      return;
    }
    updateBlock(activeBlock.id, (b) => ({ ...b, attrs: { ...b.attrs, align } }));
  };

  const convertToList = (ordered: boolean): void => {
    if (!activeBlock) return;
    if (activeBlock.type === "list") {
      updateBlock(activeBlock.id, (b) => ({ ...b, attrs: { ...b.attrs, ordered } }));
      return;
    }
    const text = activeBlock.type === "paragraph" || activeBlock.type === "quote" ? activeBlock.content : "";
    updateBlock(activeBlock.id, {
      type: "list",
      attrs: { ordered, items: [text] },
      content: "",
    });
  };

  const pickImage = (item: MediaItem): void => {
    cacheMedia(item);
    if (pickerFor === "__og__") {
      setSeoDraft((prev) => (prev ? { ...prev, ogImageId: item.id } : prev));
    } else if (pickerFor === "__featured__") {
      void setFeaturedImagePick(item);
    } else if (pickerFor === "__new__") {
      insertBlockAfter(activeBlockId, {
        id: newDocBlockId(),
        type: "image",
        attrs: { mediaId: item.id, alt: item.alt, size: "large", align: "center" },
        content: "",
      });
    } else if (pickerFor) {
      updateBlock(pickerFor, (b) => ({ ...b, attrs: { ...b.attrs, mediaId: item.id, alt: item.alt } }));
    }
    setPickerFor(null);
  };

  const pickGallery = (items: MediaItem[]): void => {
    for (const item of items) cacheMedia(item);
    insertBlockAfter(activeBlockId, {
      id: newDocBlockId(),
      type: "gallery",
      attrs: { mediaIds: items.map((i) => i.id), columns: 3 },
      content: "",
    });
    setPickerFor(null);
  };

  /** Featured image: persists immediately through the dedicated
   *  endpoint on a saved post (04 §5); on a new post it rides with
   *  the first save. The pick is never UI-only any more. */
  const setFeaturedImagePick = async (item: MediaItem | null): Promise<void> => {
    setFeaturedImage(item);
    setFeaturedImageId(item ? item.id : null);
    markDirty();
    if (post) {
      try {
        await api.setFeaturedImage(post.id, item ? item.id : null);
        setAutosave({ kind: "saved", at: saveTime(new Date()) });
      } catch (err) {
        setError(err instanceof Error ? err.message : "Failed to save the featured image.");
      }
    }
  };

  const insertEmbed = (): void => {
    const url = embedUrl.trim();
    const provider = url.includes("youtube.com") || url.includes("youtu.be")
      ? "youtube"
      : url.includes("vimeo.com")
        ? "vimeo"
        : url.includes("dailymotion.com")
          ? "dailymotion"
          : null;
    if (provider === null || !url.startsWith("https://")) {
      setError("Video must be a YouTube, Vimeo, or Dailymotion https:// URL.");
      return;
    }
    setError(null);
    insertBlockAfter(activeBlockId, {
      id: newDocBlockId(),
      type: "embed",
      attrs: { provider, url },
      content: "",
    });
    setEmbedUrl("");
  };

  const insertTable = (): void => {
    const rows = Math.max(1, Math.min(20, tableRows));
    const cols = Math.max(1, Math.min(12, tableCols));
    insertBlockAfter(activeBlockId, {
      id: newDocBlockId(),
      type: "table",
      attrs: { hasHeader: true, rows: Array.from({ length: rows }, () => Array.from({ length: cols }, () => "")) },
      content: "",
    });
  };

  const toggleCategory = (termTaxonomyId: number): void => {
    markDirty();
    setSelectedCategoryIds((prev) =>
      prev.includes(termTaxonomyId) ? prev.filter((id) => id !== termTaxonomyId) : [...prev, termTaxonomyId],
    );
  };

  const addNewCategory = async (): Promise<void> => {
    const name = newCategoryName.trim();
    if (name === "") return;
    setError(null);
    try {
      const created = await api.createTerm(name, "category");
      setAllCategories((prev) => [...prev, created].sort((a, b) => a.name.localeCompare(b.name)));
      setSelectedCategoryIds((prev) => [...prev, created.termTaxonomyId]);
      setNewCategoryName("");
      markDirty();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to add the category.");
    }
  };

  const removeTag = (termTaxonomyId: number): void => {
    markDirty();
    setSelectedTagIds((prev) => prev.filter((id) => id !== termTaxonomyId));
  };

  const addTag = async (name: string): Promise<void> => {
    const clean = name.trim().toLowerCase();
    if (clean === "") return;
    setError(null);
    setTagSaving(true);
    try {
      const existing = allTags.find((t) => t.name.toLowerCase() === clean || t.slug === clean);
      const term = existing ?? (await api.createTerm(clean, "post_tag"));
      if (!existing) setAllTags((prev) => [...prev, term].sort((a, b) => a.name.localeCompare(b.name)));
      setSelectedTagIds((prev) => (prev.includes(term.termTaxonomyId) ? prev : [...prev, term.termTaxonomyId]));
      setTagInput("");
      markDirty();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to add the tag.");
    } finally {
      setTagSaving(false);
    }
  };

  const tagSuggestions =
    tagInput.trim() === ""
      ? []
      : allTags
          .filter(
            (t) =>
              !selectedTagIds.includes(t.termTaxonomyId) &&
              (t.name.toLowerCase().includes(tagInput.trim().toLowerCase()) ||
                t.slug.includes(tagInput.trim().toLowerCase())),
          )
          .slice(0, 6);

  const saveTerms = async (id: number): Promise<string | null> => {
    try {
      await api.setPostTerms(id, "category", selectedCategoryIds);
      await api.setPostTerms(id, "post_tag", selectedTagIds);
      return null;
    } catch (err) {
      return err instanceof Error ? err.message : "Failed to save categories and tags.";
    }
  };

  // Layouts (05 §5): persist the `_wl_layout` choice after the post
  // itself saves. A null choice deletes the key (kind default). A
  // layout failure never fails the post save — it is reported.
  const saveLayout = async (id: number): Promise<string | null> => {
    const next = layoutChoice === null ? null : layoutChoiceToMeta(layoutChoice);
    if (next === savedLayoutMeta) return null;
    try {
      await api.putPostMeta(id, { _wl_layout: next });
      setSavedLayoutMeta(next);
      return null;
    } catch (err) {
      return err instanceof Error ? err.message : "Failed to save the layout choice.";
    }
  };

  const save = async (mode: "draft" | "publish" | "schedule"): Promise<void> => {
    setError(null);
    setNotice(null);
    const problems = validateDocumentClient(doc);
    if (problems.length > 0) {
      setError(`This ${type} cannot be saved yet: ${problems.slice(0, 3).join(" ")}${problems.length > 3 ? ` (and ${problems.length - 3} more)` : ""}`);
      return;
    }
    let publishAtValue: string | null | undefined;
    if (mode === "schedule") {
      const iso = fromLocalInputValue(scheduleInput);
      if (iso === null || new Date(iso).getTime() <= Date.now()) {
        setError("Choose a future date and time to schedule this post.");
        return;
      }
      publishAtValue = iso;
    } else if (mode === "publish") {
      publishAtValue = null;
    }
    setSaving(true);
    const content = documentToStorage(doc);
    const nextStatus = mode === "publish" ? "publish" : mode === "schedule" ? "draft" : status === "publish" ? "publish" : "draft";
    try {
      let saved: Post;
      const body: Record<string, unknown> = {
        title,
        content,
        slug: slug.trim() || undefined,
        status: nextStatus,
        excerpt,
        featuredImageId,
      };
      if (publishAtValue !== undefined) body.publishAt = publishAtValue;
      // Membership (new-plugins #2): the gate rides on the same save
      // as the post — a post setting, not a different editor. Only
      // sent while the Membership plugin is active here.
      if (membershipPlans != null) body.membershipGate = membershipGate;
      if (post) {
        saved = await api.put<Post>(`/api/posts/${post.id}`, body);
      } else {
        saved = await api.post<Post>("/api/posts", { ...body, type });
        window.location.hash = `#/${type === "page" ? "pages" : "posts"}/${saved.id}/edit`;
      }
      const termsErrorMsg = await saveTerms(saved.id);
      const layoutErrorMsg = await saveLayout(saved.id);
      setPost(saved);
      setStatus(saved.status);
      setPublishAt(saved.publishAt ?? null);
      setScheduleInput(saved.publishAt ? toLocalInputValue(saved.publishAt) : "");
      setMembershipGate(saved.membershipGate ?? membershipGate);
      setRevisions(await api.get<Revision[]>(`/api/posts/${saved.id}/revisions`));
      dirtyRef.current = false;
      clearLocalDraft(localKey);
      setAutosave({ kind: "saved", at: saveTime(new Date()) });
      if (termsErrorMsg !== null) {
        setNotice(`Saved, but categories/tags could not be saved: ${termsErrorMsg}`);
      } else if (layoutErrorMsg !== null) {
        setNotice(`Saved, but the layout choice could not be saved: ${layoutErrorMsg}`);
      } else if (mode === "schedule") {
        setNotice(`Scheduled for ${saved.publishAt ? new Date(saved.publishAt).toLocaleString() : scheduleInput}. It will publish automatically at that time.`);
      } else {
        setNotice(mode === "publish" ? "Published." : "Draft saved.");
      }
    } catch (err) {
      setError(err instanceof ApiError ? err.message : "Save failed.");
    } finally {
      setSaving(false);
    }
  };
  saveRef.current = save;

  const clearSchedule = async (): Promise<void> => {
    if (!post) return;    setError(null);
    try {
      const saved = await api.put<Post>(`/api/posts/${post.id}`, { publishAt: null });
      setPost(saved);
      setPublishAt(saved.publishAt ?? null);
      setScheduleInput("");
      setNotice("Schedule cleared.");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to clear the schedule.");
    }
  };

  const updateSeo = (patch: Partial<PostSeo>): void => {
    setSeoDraft((prev) => (prev ? { ...prev, ...patch } : prev));
  };

  const saveSeo = async (): Promise<void> => {
    if (postId === undefined || !seoDraft) return;
    setError(null);
    setNotice(null);
    setSeoSaving(true);
    try {
      const saved = await api.updatePostSeo(postId, seoDraft);
      setSeo(saved);
      setSeoDraft(saved);
      setAnalysis(await api.getPostSeoAnalysis(postId));
      setNotice("SEO fields saved.");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save SEO fields.");
    } finally {
      setSeoSaving(false);
    }
  };

  const restoreRevision = async (revId: number): Promise<void> => {
    setError(null);
    try {
      const restored = await api.post<Post>(`/api/revisions/${revId}/restore`);
      setPost(restored);
      setTitle(restored.title);
      setSlug(restored.slug);
      setStatus(restored.status);
      setExcerpt(restored.excerpt ?? "");
      const { doc: parsed, rawCount } = contentToDocument(restored.content || "");
      setDoc(parsed);
      setDocEpoch((n) => n + 1);
      if (restored.featuredImageId) {
        setFeaturedImageId(restored.featuredImageId);
        try {
          setFeaturedImage(await api.getMedia(restored.featuredImageId));
        } catch {
          setFeaturedImage(null);
        }
      }
      setNotice(`Revision restored.${rawCount > 0 ? ` ${rawCount} preserved block${rawCount === 1 ? "" : "s"} kept as stored.` : ""}`);
      setRevisions(await api.get<Revision[]>(`/api/posts/${restored.id}/revisions`));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Restore failed.");
    }
  };

  const showDiff = async (revId: number): Promise<void> => {
    if (!revisions || revisions.length === 0) return;
    const latestId = revisions[0]?.id;
    if (latestId === undefined || latestId === revId) return;
    setDiff(null);
    setDiffLoading(true);
    try {
      const d = await api.getRevisionDiff(revId, latestId);
      setDiff({ fromId: revId, toId: latestId, diff: d });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load the diff.");
    } finally {
      setDiffLoading(false);
    }
  };

  if (loading) return <Skeleton label="Loading writer" height={220} />;

  const previewUrl = post && post.status === "publish" ? postUrl(post, settings.permalinkStructure) : null;
  const wordCount = wordCountOfDocument(doc, title);
  const readingMinutes = readingTimeMinutes(doc, title);
  const selectedCategories = allCategories.filter((t) => selectedCategoryIds.includes(t.termTaxonomyId));
  const selectedTags = allTags.filter((t) => selectedTagIds.includes(t.termTaxonomyId));
  const autosaveText =
    autosave.kind === "saved"
      ? `Saved ${autosave.at}`
      : autosave.kind === "saving"
        ? "Saving…"
        : autosave.kind === "failed"
          ? autosave.message
          : autosave.kind === "dirty"
            ? "Unsaved changes"
            : "No unsaved changes";

  const execOnSelection = (command: "bold" | "italic"): void => {
    const el = document.activeElement as HTMLElement | null;
    if (el?.isContentEditable) {
      document.execCommand(command, false);
      markDirty();
    } else {
      setNotice("Click into the text first, then use Bold or Italic.");
    }
  };

  const openLinkDialog = (): void => {
    const el = document.activeElement as HTMLElement | null;
    const sel = window.getSelection();
    if (el?.isContentEditable && sel && !sel.isCollapsed) {
      savedRangeRef.current = sel.getRangeAt(0).cloneRange();
      setLinkUrl("https://");
      setLinkDialog(true);
    } else {
      setNotice("Select the text to link first, then press Ctrl+K.");
    }
  };

  // Layouts (05 §5, §10): the picker resolves the stored choice
  // against the layouts the server returned; an unknown stored slug
  // falls back to the kind default and the card says so.
  const kindForLayout = type === "post" ? "single" : "page";
  const allLayouts: Layout[] = layouts ? [...layouts.layouts, ...layouts.pluginLayouts] : [];
  const kindLayouts = layoutsForKind(allLayouts, kindForLayout);
  const selectedLayout: Layout | null =
    kindLayouts.find((l) => l.slug === layoutChoice?.layout) ?? kindLayouts[0] ?? null;
  const storedSlugUnknown =
    layoutChoice?.layout !== undefined &&
    layoutChoice.layout !== null &&
    !kindLayouts.some((l) => l.slug === layoutChoice.layout);
  const selectedSidebar: SidebarSide =
    layoutChoice?.sidebar ??
    (selectedLayout === null
      ? "none"
      : selectedLayout.regions.includes("sidebar-left")
        ? "left"
        : selectedLayout.regions.includes("sidebar-right")
          ? "right"
          : "none");
  const selectedWidth: LayoutWidth = layoutChoice?.width ?? selectedLayout?.width ?? "narrow";
  const layoutDiagram =
    selectedLayout === null
      ? null
      : diagramForLayout(selectedLayout, selectedSidebar, selectedWidth);
  const setLayoutSlug = (slug: string): void => {
    setLayoutChoice((prev) => ({ ...prev, layout: slug, sidebar: undefined, width: undefined }));
    markDirty();
  };
  const setLayoutSidebar = (sidebar: SidebarSide): void => {
    setLayoutChoice((prev) => ({
      layout: prev?.layout ?? selectedLayout?.slug,
      sidebar,
      width: prev?.width,
    }));
    markDirty();
  };
  const setLayoutWidth = (width: LayoutWidth): void => {
    setLayoutChoice((prev) => ({
      layout: prev?.layout ?? selectedLayout?.slug,
      sidebar: prev?.sidebar,
      width,
    }));
    markDirty();
  };

  const settingsPanel = (
    <>
      <Card title="Status & scheduling">
        <p style={{ marginTop: 0 }}>
          Status: <Badge tone={status === "publish" ? "teal" : status === "draft" ? "amber" : "blue"}>{status}</Badge>{" "}
          {publishAt ? (
            <span className="muted">Scheduled for {new Date(publishAt).toLocaleString()}.</span>
          ) : (
            <span className="muted">Not scheduled.</span>
          )}
        </p>
        <Input
          label="Schedule for (your local time)"
          type="datetime-local"
          value={scheduleInput}
          onChange={(e) => setScheduleInput(e.target.value)}
          hint="A future time saves the post as a draft with a scheduled publish time. Publishing now clears any schedule."
        />
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          <Button variant="secondary" disabled={saving || scheduleInput.trim() === ""} onClick={() => void save("schedule")}>
            Schedule
          </Button>
          {publishAt ? (
            <Button variant="ghost" disabled={saving} onClick={() => void clearSchedule()}>
              Clear schedule
            </Button>
          ) : null}
        </div>
      </Card>

      {type === "post" && membershipPlans != null ? (
        <Card title="Membership">
          <p style={{ marginTop: 0 }} className="muted">
            Gate this post to members. Non-members see an excerpt and a paywall, never the full post.
          </p>
          <Select
            label="Who can read this post?"
            value={membershipGate}
            onChange={(e) => setMembershipGate(e.target.value)}
          >
            <option value="">Everyone — no gate</option>
            <option value="members">Members only (any plan)</option>
            {membershipPlans
              .filter((p) => p.active)
              .map((p) => (
                <option key={p.slug} value={p.slug}>
                  {p.name} plan only
                </option>
              ))}
          </Select>
        </Card>
      ) : null}

      {type === "post" ? (
        <Card title="Categories">
          {termsError ? <Alert tone="err" onDismiss={() => setTermsError(null)}>{termsError}</Alert> : null}
          {allCategories.length === 0 ? (
            <p className="muted">No categories yet — add one below.</p>
          ) : (
            <div role="group" aria-label="Categories">
              {allCategories.map((term) => (
                <label key={term.termTaxonomyId} style={{ display: "flex", gap: 8, alignItems: "center", padding: "4px 0" }}>
                  <input
                    type="checkbox"
                    checked={selectedCategoryIds.includes(term.termTaxonomyId)}
                    onChange={() => toggleCategory(term.termTaxonomyId)}
                    style={{ width: "auto" }}
                  />
                  {term.name} <span className="muted">({term.count})</span>
                </label>
              ))}
            </div>
          )}
          <div style={{ display: "flex", gap: 8, alignItems: "flex-end", flexWrap: "wrap", marginTop: 8 }}>
            <div style={{ flex: "1 1 160px" }}>
              <Input
                label="Add new category"
                value={newCategoryName}
                onChange={(e) => setNewCategoryName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    void addNewCategory();
                  }
                }}
                placeholder="Category name"
              />
            </div>
            <Button variant="secondary" disabled={newCategoryName.trim() === ""} onClick={() => void addNewCategory()}>
              Add
            </Button>
          </div>
        </Card>
      ) : null}

      {type === "post" ? (
        <Card title="Tags">
          {termsError ? <Alert tone="err" onDismiss={() => setTermsError(null)}>{termsError}</Alert> : null}
          {selectedTags.length > 0 ? (
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginBottom: 8 }}>
              {selectedTags.map((term) => (
                <span key={term.termTaxonomyId} style={{ display: "inline-flex", gap: 4, alignItems: "center" }}>
                  <Badge tone="teal">{term.name}</Badge>
                  <Button iconOnly icon="x" aria-label={`Remove tag ${term.name}`} variant="ghost" size="small" onClick={() => removeTag(term.termTaxonomyId)} />
                </span>
              ))}
            </div>
          ) : (
            <p className="muted">No tags yet.</p>
          )}
          <Input
            label="Add a tag"
            value={tagInput}
            onChange={(e) => setTagInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void addTag(tagInput);
              }
            }}
            placeholder="Type a tag, press Enter"
            hint="Suggestions appear as you type; Enter creates the tag if it does not exist yet."
          />
          {tagSuggestions.length > 0 ? (
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }} role="listbox" aria-label="Tag suggestions">
              {tagSuggestions.map((term) => (
                <Button key={term.termTaxonomyId} variant="ghost" size="small" disabled={tagSaving} onClick={() => void addTag(term.name)}>
                  {term.name}
                </Button>
              ))}
            </div>
          ) : null}
        </Card>
      ) : null}

      <Card title="Featured image">
        <p className="muted" style={{ marginTop: 0 }}>
          Stored as <code>_thumbnail_id</code> in postmeta (the WordPress convention).
        </p>
        {featuredImage ? (
          <div>
            <img src={featuredImage.url} alt={featuredImage.alt || featuredImage.filename} style={{ maxWidth: "100%", borderRadius: 8 }} />
            <p className="muted">{featuredImage.filename}</p>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <Button variant="secondary" size="small" onClick={() => { setPickerMulti(false); setPickerFor("__featured__"); }}>Replace</Button>
              <Button variant="ghost" size="small" onClick={() => void setFeaturedImagePick(null)}>Remove</Button>
            </div>
          </div>
        ) : (
          <Button variant="secondary" onClick={() => { setPickerMulti(false); setPickerFor("__featured__"); }}>Choose from media library</Button>
        )}
      </Card>

      <Card title="Layout">
        {layoutsError !== null ? (
          <Alert tone="err" onDismiss={() => setLayoutsError(null)}>{layoutsError}</Alert>
        ) : null}
        {selectedLayout === null ? (
          <p className="muted">No layouts available — the site will use the kernel default layout.</p>
        ) : (
          <>
            <Select
              label="Layout"
              value={selectedLayout.slug}
              onChange={(e) => setLayoutSlug(e.target.value)}
              hint="The layout decides the regions, sidebar and width. Switching theme re-resolves it — a page never renders unstyled."
            >
              {kindLayouts.map((l) => (
                <option key={l.slug} value={l.slug}>
                  {l.name}
                  {l.source === "plugin" ? ` (${l.plugin})` : ""}
                  {l.source === "fallback" ? ` (${l.plugin} fallback)` : ""}
                  {l.source === "kernel" ? " (kernel default)" : ""}
                </option>
              ))}
            </Select>
            <Select
              label="Sidebar"
              value={selectedSidebar}
              onChange={(e) => setLayoutSidebar(e.target.value as SidebarSide)}
            >
              <option value="none">None</option>
              <option value="left">Left</option>
              <option value="right">Right</option>
            </Select>
            <Select
              label="Width"
              value={selectedWidth}
              onChange={(e) => setLayoutWidth(e.target.value as LayoutWidth)}
            >
              <option value="narrow">Narrow</option>
              <option value="wide">Wide</option>
              <option value="full">Full</option>
            </Select>
            {storedSlugUnknown ? (
              <Alert tone="warn">
                Layout “{layoutChoice?.layout}” is not available in the active theme — using {selectedLayout.name} instead.
              </Alert>
            ) : null}
            {selectedLayout.fallbackInUse && selectedLayout.plugin ? (
              <Alert tone="warn">
                {selectedLayout.name} is the {selectedLayout.plugin} fallback layout — your theme does not ship one for this kind.
              </Alert>
            ) : null}
            {layouts?.isKernelDefault ? (
              <p className="muted">This theme declares no layouts — using the kernel defaults.</p>
            ) : null}
            {layoutDiagram !== null ? <LayoutDiagram diagram={layoutDiagram} /> : null}
            <p className="muted" style={{ marginBottom: 0 }}>
              The diagram shows where header, content, sidebar and footer sit on the public page. It updates as you change the controls.
            </p>
          </>
        )}
      </Card>

      <Card title="Excerpt">
        <div className="field">
          <label htmlFor="writer-excerpt">Excerpt ({excerpt.length}/10,000)</label>
          <textarea
            id="writer-excerpt"
            value={excerpt}
            onChange={(e) => {
              setExcerpt(e.target.value);
              markDirty();
            }}
            rows={3}
            placeholder="A short summary, shown on archive pages and used as the fallback meta description."
          />
        </div>
      </Card>

      {postId === undefined ? (
        <Card title="SEO">
          <p className="muted">Save this {type} first — SEO fields are set on the saved {type}.</p>
        </Card>
      ) : seoDraft ? (
        <Card title={`SEO${analysis ? ` — score ${analysis.score}/100` : ""}`}>
          <Input
            label={`SEO title (${seoDraft.title.length}/70)`}
            value={seoDraft.title}
            onChange={(e) => updateSeo({ title: e.target.value })}
            placeholder="Defaults to the post title"
          />
          <div className="field">
            <label htmlFor="seo-description">Meta description ({seoDraft.description.length}/160)</label>
            <textarea
              id="seo-description"
              value={seoDraft.description}
              onChange={(e) => updateSeo({ description: e.target.value })}
              rows={2}
              placeholder="Defaults to the excerpt"
            />
          </div>
          <Input
            label={`Focus keyword (${seoDraft.focusKeyword.length}/100)`}
            value={seoDraft.focusKeyword}
            onChange={(e) => updateSeo({ focusKeyword: e.target.value })}
            placeholder="e.g. winter training"
          />
          <Input
            label="Canonical URL (optional)"
            value={seoDraft.canonical}
            onChange={(e) => updateSeo({ canonical: e.target.value })}
            placeholder="https://example.com/this-post"
          />
          <div className="field">
            <label>
              <input
                type="checkbox"
                checked={seoDraft.noindex}
                onChange={(e) => updateSeo({ noindex: e.target.checked })}
                style={{ width: "auto" }}
              />{" "}
              Noindex — ask search engines not to index this {type}
            </label>
          </div>
          <div className="field">
            <label>Open Graph image</label>
            <p>
              {seoDraft.ogImageId > 0 ? `Attachment #${seoDraft.ogImageId}` : "No image set."}{" "}
              <Button variant="secondary" size="small" onClick={() => { setPickerMulti(false); setPickerFor("__og__"); }}>Choose image</Button>{" "}
              {seoDraft.ogImageId > 0 ? (
                <Button variant="ghost" size="small" onClick={() => updateSeo({ ogImageId: 0 })}>Remove</Button>
              ) : null}
            </p>
          </div>
          <Button variant="primary" disabled={seoSaving} onClick={() => void saveSeo()}>
            {seoSaving ? "Saving…" : "Save SEO fields"}
          </Button>
          {analysis ? (
            <div style={{ marginTop: 16 }}>
              <p className="muted">
                {analysis.wordCount} words · {analysis.internalLinks} internal link(s) · {analysis.externalLinks}{" "}
                external link(s) · {analysis.images} image(s), {analysis.imagesMissingAlt} without alt text
                {analysis.readingEase !== null
                  ? ` · readability (Flesch estimate) ${analysis.readingEase}`
                  : " · readability estimate unavailable (under 10 words)"}
                .
              </p>
            </div>
          ) : null}
        </Card>
      ) : null}
    </>
  );

  const reviewPanel = (
    <Card title="Review">
      <div className="writer-review-grid">
        <div>
          <div className="stat-num">{wordCount}</div>
          <div className="stat-lbl">words</div>
        </div>
        <div>
          <div className="stat-num">{readingMinutes === 0 ? "—" : `${readingMinutes} min`}</div>
          <div className="stat-lbl">reading time</div>
        </div>
        <div>
          <div className="stat-num">{analysis ? `${analysis.score}/100` : "—"}</div>
          <div className="stat-lbl">SEO score</div>
        </div>
        <div>
          <div className="stat-num">{analysis?.readingEase ?? "—"}</div>
          <div className="stat-lbl">readability (Flesch estimate)</div>
        </div>
      </div>
      <p className="muted" style={{ marginTop: 12 }}>
        Spelling check is not available yet — Wordless does not guess at spelling. Readability is the
        Flesch estimate from the SEO analysis, shown only when the text is long enough to measure.
      </p>
      {/* Kernel 3: AI writing assistant — labelled output, never
          auto-published, through the approvals flow. */}
      <WriterAiPanel title={title} content={plainTextOfDocument(doc)} />
      {revisions && revisions.length > 0 ? (
        <div style={{ marginTop: 16 }}>
          <h4>Version history ({revisions.length})</h4>
          <Table
            caption="Post revisions"
            columns={[
              { key: "date", label: "Date" },
              { key: "title", label: "Title" },
              { key: "actions", label: "Actions" },
            ]}
            rows={revisions.slice(0, 10).map((rev, i) => ({
              date: formatDateTime(rev.date, settings.timezone),
              title: rev.title || "(untitled)",
              actions: (
                <span style={{ display: "inline-flex", gap: 6 }}>
                  <Button variant="secondary" size="small" onClick={() => void restoreRevision(rev.id)}>
                    Restore
                  </Button>
                  <Button
                    variant="ghost"
                    size="small"
                    disabled={i === 0 || diffLoading}
                    onClick={() => void showDiff(rev.id)}
                    title={i === 0 ? "This is the latest revision" : "Compare with the latest revision"}
                  >
                    Changes
                  </Button>
                </span>
              ),
            }))}
          />
          {diff ? (
            <div style={{ marginTop: 12 }}>
              <h4>
                Changes in revision #{diff.fromId} vs latest (#{diff.toId}) — {diff.diff.added} added,{" "}
                {diff.diff.removed} removed{diff.diff.exact ? "" : " (approximate diff)"}
              </h4>
              {diff.diff.addedLines.length > 0 ? (
                <div>
                  <strong>Added</strong>
                  <pre style={{ whiteSpace: "pre-wrap", background: "var(--good-bg)", padding: 8, borderRadius: 8 }}>
                    {diff.diff.addedLines.map((l) => `+ ${l}`).join("\n")}
                  </pre>
                </div>
              ) : null}
              {diff.diff.removedLines.length > 0 ? (
                <div>
                  <strong>Removed</strong>
                  <pre style={{ whiteSpace: "pre-wrap", background: "var(--danger-bg)", padding: 8, borderRadius: 8 }}>
                    {diff.diff.removedLines.map((l) => `− ${l}`).join("\n")}
                  </pre>
                </div>
              ) : (
                <p className="muted">No differing lines in the first 10.</p>
              )}
              <Button variant="ghost" size="small" onClick={() => setDiff(null)}>
                Hide diff
              </Button>
            </div>
          ) : null}
        </div>
      ) : (
        <p className="muted">No revisions yet — save once and the history starts here.</p>
      )}
    </Card>
  );

  return (
    <div className="writer">
      {error ? <Alert tone="err" onDismiss={() => setError(null)}>{error}</Alert> : null}
      {notice ? <Alert tone="ok" onDismiss={() => setNotice(null)}>{notice}</Alert> : null}
      {convertedNote ? <Alert tone="info" onDismiss={() => setConvertedNote(null)}>{convertedNote}</Alert> : null}
      {post?.hasElementorData === true && (
        <Card title="Elementor content">
          <p style={{ margin: 0 }}>
            This {type === "page" ? "page" : "post"} was built with Elementor. Wordless renders the Elementor layout
            on the public site; the Elementor drag-and-drop editor itself is not included. Edits below change the
            stored block content — the public site keeps showing the Elementor layout while its data is present.
          </p>
        </Card>
      )}

      <div className="writer-topbar">
        <Button variant="ghost" onClick={onDone}>← Back</Button>
        <strong>{type === "page" ? "Page" : "Post"}</strong>
        <Badge tone={status === "publish" ? "teal" : status === "draft" ? "amber" : "blue"}>{status}</Badge>
        <span className={`save-state${autosave.kind === "failed" ? " failed" : ""}`} aria-live="polite">{autosaveText}</span>
        <Button variant="secondary" className="settings-sheet-btn" onClick={() => setSettingsOpen(true)}>
          Settings
        </Button>
        {previewUrl ? (
          <a href={previewUrl} target="_blank" rel="noreferrer">
            <Button variant="ghost">Preview ↗</Button>
          </a>
        ) : null}
        <Button variant="secondary" disabled={saving} onClick={() => void save("draft")}>
          {saving ? "Saving…" : "Save draft"}
        </Button>
        <Button variant="primary" disabled={saving} onClick={() => void save("publish")}>
          {saving ? "Saving…" : status === "publish" ? "Update" : "Publish"}
        </Button>
      </div>

      <div className="ribbon-mobile" role="toolbar" aria-label="Writing tools">
        <button type="button" className="tool-btn" title="Bold (Ctrl+B)" onClick={() => execOnSelection("bold")}><b>B</b></button>
        <button type="button" className="tool-btn" title="Italic (Ctrl+I)" onClick={() => execOnSelection("italic")}><i>I</i></button>
        <button type="button" className="tool-btn" title="Link (Ctrl+K)" onClick={openLinkDialog}><Icon name="link" size={16} /></button>
        <button type="button" className="tool-btn" title="Heading 2" onClick={() => applyStyle("h2")}>H2</button>
        <button type="button" className="tool-btn" title="Bullet list" onClick={() => convertToList(false)}><Icon name="list" size={16} /></button>
        <button type="button" className="tool-btn" title="Insert image" onClick={() => { setPickerMulti(false); setPickerFor("__new__"); }}><Icon name="image" size={16} /></button>
      </div>

      <div className="ribbon">
        <div className="ribbon-tabs" role="tablist" aria-label="Writer tabs">
          {(["home", "insert", "review"] as RibbonTab[]).map((tab) => (
            <button
              key={tab}
              type="button"
              role="tab"
              aria-selected={ribbonTab === tab}
              onClick={() => setRibbonTab(tab)}
            >
              {tab === "home" ? "Home" : tab === "insert" ? "Insert" : "Review"}
            </button>
          ))}
        </div>
        {ribbonTab === "home" ? (
          <div className="ribbon-tools">
            <span className="tool-group">
              <span className="tool-label">Style</span>
              <Select
                value={styleOf(activeBlock)}
                onChange={(e) => applyStyle(e.target.value as "normal" | "h1" | "h2" | "quote" | "caption")}
                aria-label="Block style"
              >
                <option value="normal">Normal</option>
                <option value="h1">Heading 1</option>
                <option value="h2">Heading 2</option>
                <option value="quote">Quote</option>
                <option value="caption">Caption</option>
              </Select>
            </span>
            <span className="tool-group">
              <button type="button" className="tool-btn" title="Bold (Ctrl+B)" onClick={() => execOnSelection("bold")}><b>B</b></button>
              <button type="button" className="tool-btn" title="Italic (Ctrl+I)" onClick={() => execOnSelection("italic")}><i>I</i></button>
              <button type="button" className="tool-btn" title="Link (Ctrl+K)" onClick={openLinkDialog}><Icon name="link" size={16} /></button>
            </span>
            <span className="tool-group">
              <span className="tool-label">Align</span>
              {(["left", "center", "right", "justify"] as const).map((a) => (
                <button
                  key={a}
                  type="button"
                  className="tool-btn"
                  aria-pressed={activeBlock?.type === "paragraph" && (activeBlock.attrs.align as string | undefined ?? "left") === a}
                  title={`Align ${a}`}
                  onClick={() => setAlignment(a)}
                >
                  {a === "left" ? "Left" : a === "center" ? "Centre" : a === "right" ? "Right" : "Justify"}
                </button>
              ))}
            </span>
            <span className="tool-group">
              <button type="button" className="tool-btn" title="Bullet list" onClick={() => convertToList(false)}><Icon name="list" size={16} /> Bullets</button>
              <button type="button" className="tool-btn" title="Numbered list" onClick={() => convertToList(true)}>1. List</button>
            </span>
            <span className="tool-group">
              <span className="tool-label">Zoom</span>
              <Select value={String(zoom)} onChange={(e) => setZoom(Number(e.target.value))} aria-label="Canvas zoom">
                <option value="100">100%</option>
                <option value="125">125%</option>
                <option value="150">150%</option>
              </Select>
            </span>
            <span className="muted">
              {wordCount} words · {readingMinutes === 0 ? "less than a minute" : `${readingMinutes} min read`}
            </span>
          </div>
        ) : null}
        {ribbonTab === "insert" ? (
          <div className="ribbon-tools">
            <button type="button" className="tool-btn" onClick={() => { setPickerMulti(false); setPickerFor("__new__"); }}><Icon name="image" size={16} /> Image</button>
            <button type="button" className="tool-btn" onClick={() => { setPickerMulti(true); setPickerFor("__new__"); }}><Icon name="image" size={16} /> Gallery</button>
            <span className="tool-group">
              <span className="tool-label">Table</span>
              <Select value={String(tableRows)} onChange={(e) => setTableRows(Number(e.target.value))} aria-label="Table rows">
                {[2, 3, 4, 5].map((n) => <option key={n} value={n}>{n} rows</option>)}
              </Select>
              <Select value={String(tableCols)} onChange={(e) => setTableCols(Number(e.target.value))} aria-label="Table columns">
                {[2, 3, 4].map((n) => <option key={n} value={n}>{n} cols</option>)}
              </Select>
              <button type="button" className="tool-btn" onClick={insertTable}><Icon name="table" size={16} /> Insert</button>
            </span>
            <span className="tool-group">
              <span className="tool-label">Video</span>
              <input
                type="url"
                value={embedUrl}
                onChange={(e) => setEmbedUrl(e.target.value)}
                placeholder="https://www.youtube.com/watch?v=…"
                aria-label="Video URL"
                style={{ width: 220 }}
              />
              <button type="button" className="tool-btn" onClick={insertEmbed}><Icon name="video" size={16} /> Embed</button>
            </span>
            <button type="button" className="tool-btn" title="v3 has no divider block — inserts an empty paragraph" onClick={() => insertBlockAfter(activeBlockId, emptyParagraphBlock())}>Divider</button>
            <button
              type="button"
              className="tool-btn"
              title="Inserts a paragraph with a link — v3 has no button block"
              onClick={() => insertBlockAfter(activeBlockId, { id: newDocBlockId(), type: "paragraph", attrs: {}, content: "[Button text](https://example.com)" })}
            >
              Button
            </button>
            <button type="button" className="tool-btn" onClick={() => insertBlockAfter(activeBlockId, blankBlock("quote"))}><Icon name="quote" size={16} /> Quote</button>
            <button
              type="button"
              className="tool-btn"
              title="Subscribe block (Newsletter plugin): inserts a call-to-action paragraph linking to the public subscribe page. The full inline form lives on that page and in Newsletter > Subscribe block."
              onClick={() => insertBlockAfter(activeBlockId, { id: newDocBlockId(), type: "paragraph", attrs: {}, content: "Subscribe to our letter — [join the mailing list](/newsletter/subscribe)" })}
            >
              <Icon name="mail" size={16} /> Subscribe
            </button>
          </div>
        ) : null}
        {ribbonTab === "review" ? (
          <div className="ribbon-tools">
            <span className="muted">
              {wordCount} words · {readingMinutes === 0 ? "less than a minute" : `${readingMinutes} min read`}
              {analysis ? ` · SEO ${analysis.score}/100` : " · SEO score after first save"}
              {analysis?.readingEase !== null && analysis?.readingEase !== undefined
                ? ` · readability (Flesch estimate) ${analysis.readingEase}`
                : " · readability estimate unavailable (under 10 words)"}
            </span>
            <span className="muted">Spelling check is not available yet.</span>
          </div>
        ) : null}
      </div>

      <div className="writer-layout">
        <div className="writer-canvas-wrap">
          <div className="writer-canvas" style={{ fontSize: `${zoom}%` }}>
            <input
              className="writer-title"
              value={title}
              onChange={(e) => {
                setTitle(e.target.value);
                markDirty();
              }}
              placeholder={type === "page" ? "Page title" : "Post title"}
              aria-label={type === "page" ? "Page title" : "Post title"}
            />
            <Input
              label="Slug (leave blank to generate from the title)"
              value={slug}
              onChange={(e) => {
                setSlug(e.target.value);
                markDirty();
              }}
              placeholder="my-post-slug"
              hint={post ? "Changing the slug keeps the old URL working — a redirect is created automatically." : undefined}
            />
            <h2 className="writer-content-heading">Content</h2>
            <div className="block-list">
              {doc.blocks.map((block, idx) => (
                <DocBlockView
                  key={`${block.id}:${docEpoch}`}
                  block={block}
                  isFirst={idx === 0}
                  isLast={idx === doc.blocks.length - 1}
                  isDropTarget={dropTargetId === block.id}
                  mediaCache={mediaCache}
                  onFocus={() => setActiveBlockId(block.id)}
                  onCommitHtml={(html) => {
                    const markers = htmlToMarkers(html);
                    updateBlock(block.id, (b) => ({
                      ...b,
                      content: b.type === "heading" ? stripMarkers(markers) : markers,
                    }));
                  }}
                  onSplitBlock={splitBlock}
                  onSplitListItem={splitListItem}
                  onChange={(patch) => updateBlock(block.id, patch)}
                  onMove={(dir) => moveBlock(block.id, dir)}
                  onDelete={() => deleteBlock(block.id)}
                  onPickImage={() => { setPickerMulti(false); setPickerFor(block.id); }}
                  onPickGallery={() => { setPickerMulti(true); setPickerFor(block.id); }}
                  onDragStart={() => setDraggedId(block.id)}
                  onDragOver={() => setDropTargetId(block.id)}
                  onDragLeave={() => setDropTargetId((prev) => (prev === block.id ? null : prev))}
                  onDrop={() => {
                    if (draggedId) moveBlockTo(draggedId, block.id);
                    setDraggedId(null);
                    setDropTargetId(null);
                  }}
                  onDragEnd={() => {
                    setDraggedId(null);
                    setDropTargetId(null);
                  }}
                  slashQuery={slash?.blockId === block.id ? slash.query : null}
                  onSlashOpen={(query) => setSlash({ blockId: block.id, query })}
                  onSlashClose={() => setSlash((prev) => (prev?.blockId === block.id ? null : prev))}
                  onSlashSelect={(t) => replaceBlock(block.id, t)}
                />
              ))}
            </div>
            <div className="add-block">
              <Button variant="secondary" onClick={() => insertBlockAfter(activeBlockId, emptyParagraphBlock())}>
                + Add paragraph
              </Button>
              <Button variant="secondary" onClick={() => { setPickerMulti(false); setPickerFor("__new__"); }}>
                Insert image from library
              </Button>
            </div>
          </div>
          <p className="hint">
            Type <kbd>/</kbd> in an empty paragraph to insert a block, or drag a block by its handle to reorder it.
            Autosave runs every 10 seconds and always says whether it worked. Closing the tab loses nothing — the
            draft is saved on the server and backed up in this browser.
          </p>
          {ribbonTab === "review" ? reviewPanel : null}
        </div>
        <aside className="writer-panel" aria-label="Post settings">{settingsPanel}</aside>
      </div>

      {settingsOpen ? (
        <div className="sheet-backdrop" role="dialog" aria-label="Post settings" onClick={() => setSettingsOpen(false)}>
          <div className="sheet" onClick={(e) => e.stopPropagation()}>
            <div className="sheet-head">
              <h3>Settings</h3>
              <Button variant="ghost" onClick={() => setSettingsOpen(false)}>Done</Button>
            </div>
            <div className="writer-panel">{settingsPanel}</div>
          </div>
        </div>
      ) : null}

      {pickerFor ? (
        <MediaPicker
          title={pickerFor === "__featured__" ? "Choose featured image" : pickerFor === "__og__" ? "Choose Open Graph image" : pickerMulti ? "Choose images for the gallery" : "Insert image"}
          multi={pickerMulti}
          onSelect={pickImage}
          onSelectMany={pickGallery}
          onClose={() => setPickerFor(null)}
        />
      ) : null}

      {linkDialog ? (
        <Modal title="Add a link" onClose={() => setLinkDialog(false)}>
          <Input label="Link URL" type="url" value={linkUrl} onChange={(e) => setLinkUrl(e.target.value)} placeholder="https://example.com" />
          <div className="actions">
            <Button variant="primary" disabled={!linkUrl.startsWith("https://") && !linkUrl.startsWith("/")} onClick={applyLink}>
              Add link
            </Button>
            <Button variant="ghost" onClick={() => setLinkDialog(false)}>Cancel</Button>
          </div>
        </Modal>
      ) : null}
    </div>
  );
}

/** One editable block. contentEditable edits commit on blur to keep the
 *  caret stable; the stored content is marker text (04 §2.3). */
function DocBlockView({
  block,
  isFirst,
  isLast,
  isDropTarget,
  mediaCache,
  onFocus,
  onCommitHtml,
  onSplitBlock,
  onSplitListItem,
  onChange,
  onMove,
  onDelete,
  onPickImage,
  onPickGallery,
  onDragStart,
  onDragOver,
  onDragLeave,
  onDrop,
  onDragEnd,
  slashQuery,
  onSlashOpen,
  onSlashClose,
  onSlashSelect,
}: {
  block: DocBlock;
  isFirst: boolean;
  isLast: boolean;
  isDropTarget: boolean;
  mediaCache: Record<number, MediaItem>;
  onFocus: () => void;
  onCommitHtml: (html: string) => void;
  onSplitBlock: (id: string, before: string, after: string) => void;
  onSplitListItem: (id: string, index: number, before: string, after: string) => void;
  onChange: (patch: Partial<DocBlock>) => void;
  onMove: (dir: -1 | 1) => void;
  onDelete: () => void;
  onPickImage: () => void;
  onPickGallery: () => void;
  onDragStart: () => void;
  onDragOver: () => void;
  onDragLeave: () => void;
  onDrop: () => void;
  onDragEnd: () => void;
  slashQuery: string | null;
  onSlashOpen: (query: string) => void;
  onSlashClose: () => void;
  onSlashSelect: (type: DocBlock["type"]) => void;
}): React.ReactElement {
  const slashMatches =
    slashQuery === null
      ? []
      : SLASHABLE.filter((a) => a.label.toLowerCase().includes(slashQuery.toLowerCase()) || a.type.startsWith(slashQuery.toLowerCase()));

  // Enter in a text block splits it at the caret (WordPress
  // behaviour). Without this the browser inserts a <div> inside the
  // <p> — invalid HTML the blur commit then flattened back into one
  // paragraph, so a writer could never have two paragraphs. Shift,
  // Ctrl, Cmd and Alt+Enter are left to the browser: Shift+Enter is
  // a soft break inside the paragraph (it flattens to a space on
  // commit, as the single-line marker model requires).
  const onTextKeyDown = (e: React.KeyboardEvent<HTMLElement>): void => {
    if (e.key !== "Enter" || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return;
    e.preventDefault();
    if (slashQuery !== null) {
      // The / menu is open: Enter picks its first match instead of
      // splitting the block.
      const first = slashMatches[0];
      if (first) onSlashSelect(first.type);
      else onSlashClose();
      return;
    }
    const split = splitEditableAtCaret(e.currentTarget);
    if (!split) return;
    onSplitBlock(block.id, htmlToMarkers(split.beforeHtml), htmlToMarkers(split.afterHtml));
  };

  const onTextInput = (e: React.FormEvent<HTMLElement>): void => {
    if (block.type !== "paragraph" && block.type !== "heading" && block.type !== "quote") return;
    const text = e.currentTarget.innerText ?? "";
    if (text.startsWith("/")) {
      onSlashOpen(text.slice(1));
    } else if (slashQuery !== null) {
      onSlashClose();
    }
  };

  const tools = (
    <div className="block-tools">
      <span
        className="kind"
        draggable
        onDragStart={(e) => {
          e.dataTransfer.effectAllowed = "move";
          onDragStart();
        }}
        onDragEnd={onDragEnd}
        title="Drag to reorder"
        aria-label={`Drag ${block.type} block to reorder`}
        style={{ cursor: "grab", display: "inline-flex", alignItems: "center", gap: 4 }}
      >
        <Icon name="menu" size={14} />
        {block.type}
      </span>
      {block.type === "heading" ? (
        <select
          value={(block.attrs.level as number | undefined) ?? 2}
          onChange={(e) => onChange({ attrs: { ...block.attrs, level: Number(e.target.value) } })}
          aria-label="Heading level"
          style={{ width: "auto" }}
        >
          {isFirst ? <option value={1}>H1</option> : null}
          <option value={2}>H2</option>
          <option value={3}>H3</option>
        </select>
      ) : null}
      {block.type === "list" ? (
        <label style={{ display: "inline-flex", alignItems: "center", gap: 4, fontWeight: 400 }}>
          <input
            type="checkbox"
            checked={(block.attrs.ordered as boolean | undefined) ?? false}
            onChange={(e) => onChange({ attrs: { ...block.attrs, ordered: e.target.checked } })}
            style={{ width: "auto" }}
          />
          Numbered
        </label>
      ) : null}
      <span className="spacer" />
      <Button variant="ghost" size="small" disabled={isFirst} onClick={() => onMove(-1)} aria-label="Move up">
        ↑
      </Button>
      <Button variant="ghost" size="small" disabled={isLast} onClick={() => onMove(1)} aria-label="Move down">
        ↓
      </Button>
      <Button variant="danger" size="small" onClick={onDelete} aria-label="Delete block">
        Delete
      </Button>
    </div>
  );

  const slashMenu =
    slashQuery !== null ? (
      <div role="listbox" aria-label="Insert block" style={{ display: "flex", gap: 6, flexWrap: "wrap", marginTop: 8 }}>
        {slashMatches.length === 0 ? (
          <span className="muted">No block matches “/{slashQuery}”.</span>
        ) : (
          slashMatches.map((a) => (
            <Button key={a.type} variant="secondary" size="small" onClick={() => onSlashSelect(a.type)}>
              {a.label}
            </Button>
          ))
        )}
        <Button variant="ghost" size="small" onClick={onSlashClose} aria-label="Close block menu">
          Cancel
        </Button>
      </div>
    ) : null;

  const wrapProps = {
    className: "block",
    "data-block-id": block.id,
    onDragOver: (e: React.DragEvent) => {
      e.preventDefault();
      onDragOver();
    },
    onDragLeave,
    onDrop: (e: React.DragEvent) => {
      e.preventDefault();
      onDrop();
    },
    style: isDropTarget ? { outline: "2px dashed var(--wl-color-accent)", outlineOffset: 4 } : undefined,
  };

  switch (block.type) {
    case "paragraph":
    case "heading":
    case "quote": {
      const level = (block.attrs.level as number | undefined) ?? 2;
      const Tag =
        block.type === "heading" ? (level === 1 ? "h1" : level === 3 ? "h3" : "h2") : block.type === "quote" ? "blockquote" : "p";
      return (
        <div {...wrapProps}>
          {tools}
          <Tag
            contentEditable
            suppressContentEditableWarning
            dangerouslySetInnerHTML={{ __html: markersToHtml(block.content) }}
            onInput={onTextInput}
            onKeyDown={onTextKeyDown}
            onFocus={onFocus}
            onBlur={(e) => onCommitHtml(e.currentTarget.innerHTML)}
            data-placeholder={block.type === "paragraph" ? "Write… (type / for blocks)" : ""}
          />
          {slashMenu}
          {block.type === "quote" ? (
            <div className="field" style={{ marginTop: 8, marginBottom: 0 }}>
              <label htmlFor={`cite-${block.id}`}>Citation (optional)</label>
              <input
                id={`cite-${block.id}`}
                value={(block.attrs.cite as string | undefined) ?? ""}
                onChange={(e) => onChange({ attrs: { ...block.attrs, cite: e.target.value } })}
                onFocus={onFocus}
                placeholder="Author or source"
              />
            </div>
          ) : null}
        </div>
      );
    }
    case "list": {
      const items = (block.attrs.items as string[] | undefined) ?? [""];
      const ordered = (block.attrs.ordered as boolean | undefined) ?? false;
      return (
        <div {...wrapProps}>
          {tools}
          {items.map((item, i) => (
            <div key={i} style={{ display: "flex", gap: 8, alignItems: "flex-start" }}>
              <span className="muted">{ordered ? `${i + 1}.` : "•"}</span>
              <div
                style={{ flex: 1 }}
                contentEditable
                suppressContentEditableWarning
                dangerouslySetInnerHTML={{ __html: markersToHtml(item) }}
                data-item-index={i}
                onFocus={onFocus}
                onKeyDown={(e) => {
                  if (e.key !== "Enter" || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return;
                  e.preventDefault();
                  const split = splitEditableAtCaret(e.currentTarget);
                  if (!split) return;
                  onSplitListItem(block.id, i, htmlToMarkers(split.beforeHtml), htmlToMarkers(split.afterHtml));
                }}
                onBlur={(e) => {
                  const next = [...items];
                  next[i] = htmlToMarkers(e.currentTarget.innerHTML);
                  onChange({ attrs: { ...block.attrs, items: next } });
                }}
              />
              <Button
                iconOnly
                icon="x"
                aria-label="Remove list item"
                variant="ghost"
                size="small"
                onClick={() => {
                  const next = items.filter((_, j) => j !== i);
                  onChange({ attrs: { ...block.attrs, items: next.length > 0 ? next : [""] } });
                }}
              />
            </div>
          ))}
          <Button
            variant="secondary"
            size="small"
            onClick={() => onChange({ attrs: { ...block.attrs, items: [...items, ""] } })}
          >
            + Add item
          </Button>
        </div>
      );
    }
    case "image": {
      const mediaId = (block.attrs.mediaId as number | undefined) ?? 0;
      const media = mediaId > 0 ? mediaCache[mediaId] : undefined;
      return (
        <div {...wrapProps}>
          {tools}
          {media ? (
            <img src={media.url} alt={(block.attrs.alt as string | undefined) ?? ""} />
          ) : mediaId > 0 ? (
            <p className="muted">Media #{mediaId} could not be loaded — the image will render as nothing until it is replaced.</p>
          ) : (
            <p className="muted">No image selected.</p>
          )}
          <div className="field">
            <label htmlFor={`alt-${block.id}`}>Alt text</label>
            <input
              id={`alt-${block.id}`}
              value={(block.attrs.alt as string | undefined) ?? ""}
              onChange={(e) => onChange({ attrs: { ...block.attrs, alt: e.target.value } })}
              onFocus={onFocus}
              placeholder="Describe the image, or tick decorative below"
            />
          </div>
          <div className="field">
            <label>
              <input
                type="checkbox"
                checked={(block.attrs.decorative as boolean | undefined) ?? false}
                onChange={(e) => onChange({ attrs: { ...block.attrs, decorative: e.target.checked } })}
                style={{ width: "auto" }}
              />{" "}
              Decorative — no alt text needed
            </label>
          </div>
          <div className="field">
            <label htmlFor={`cap-${block.id}`}>Caption (optional)</label>
            <input
              id={`cap-${block.id}`}
              value={block.content}
              onChange={(e) => onChange({ content: e.target.value })}
              onFocus={onFocus}
              placeholder="Caption shown under the image"
            />
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <Button variant="secondary" size="small" onClick={onPickImage}>
              {mediaId > 0 ? "Replace image" : "Choose image"}
            </Button>
            <Select
              value={(block.attrs.size as string | undefined) ?? "large"}
              onChange={(e) => onChange({ attrs: { ...block.attrs, size: e.target.value } })}
              aria-label="Image size"
            >
              <option value="thumbnail">Thumbnail</option>
              <option value="medium">Medium</option>
              <option value="large">Large</option>
              <option value="full">Full</option>
            </Select>
          </div>
        </div>
      );
    }
    case "gallery": {
      const ids = (block.attrs.mediaIds as number[] | undefined) ?? [];
      return (
        <div {...wrapProps}>
          {tools}
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            {ids.map((id) => {
              const media = mediaCache[id];
              return media ? (
                <img key={id} src={media.url} alt="" style={{ width: 96, height: 96, objectFit: "cover", borderRadius: 8 }} />
              ) : (
                <span key={id} className="muted">Media #{id} could not be loaded.</span>
              );
            })}
          </div>
          <p className="muted">{ids.length} image{ids.length === 1 ? "" : "s"} · {((block.attrs.columns as number | undefined) ?? 3)} columns</p>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <Button variant="secondary" size="small" onClick={onPickGallery}>Replace gallery</Button>
            <Select
              value={String((block.attrs.columns as number | undefined) ?? 3)}
              onChange={(e) => onChange({ attrs: { ...block.attrs, columns: Number(e.target.value) } })}
              aria-label="Gallery columns"
            >
              <option value="2">2 columns</option>
              <option value="3">3 columns</option>
              <option value="4">4 columns</option>
            </Select>
          </div>
        </div>
      );
    }
    case "table": {
      const rows = (block.attrs.rows as string[][] | undefined) ?? [[""]];
      return (
        <div {...wrapProps}>
          {tools}
          <div style={{ overflowX: "auto" }}>
            <table>
              <tbody>
                {rows.map((row, r) => (
                  <tr key={r}>
                    {row.map((cell, c) => (
                      <td key={c} style={{ padding: 4 }}>
                        <input
                          value={cell}
                          aria-label={`Row ${r + 1}, column ${c + 1}`}
                          onFocus={onFocus}
                          onChange={(e) => {
                            const next = rows.map((rr) => [...rr]);
                            if (next[r]) next[r]![c] = e.target.value;
                            onChange({ attrs: { ...block.attrs, rows: next } });
                          }}
                        />
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <label style={{ display: "inline-flex", alignItems: "center", gap: 4, fontWeight: 400 }}>
            <input
              type="checkbox"
              checked={(block.attrs.hasHeader as boolean | undefined) ?? false}
              onChange={(e) => onChange({ attrs: { ...block.attrs, hasHeader: e.target.checked } })}
              style={{ width: "auto" }}
            />
            First row is a header
          </label>
          <div style={{ display: "flex", gap: 8, marginTop: 8 }}>
            <Button
              variant="secondary"
              size="small"
              onClick={() => {
                const width = rows[0]?.length ?? 1;
                onChange({ attrs: { ...block.attrs, rows: [...rows, Array.from({ length: width }, () => "")] } });
              }}
            >
              + Row
            </Button>
            <Button
              variant="secondary"
              size="small"
              onClick={() => onChange({ attrs: { ...block.attrs, rows: rows.map((rr) => [...rr, ""]) } })}
            >
              + Column
            </Button>
          </div>
        </div>
      );
    }
    case "embed": {
      const provider = (block.attrs.provider as string | undefined) ?? "youtube";
      return (
        <div {...wrapProps}>
          {tools}
          <p style={{ marginTop: 0 }}>
            <strong>{provider === "youtube" ? "YouTube" : provider === "vimeo" ? "Vimeo" : "Dailymotion"}</strong>{" "}
            <span className="muted">— embeds privacy-enhanced, lazy-loaded, never autoplayed.</span>
          </p>
          <div className="field">
            <label htmlFor={`embed-${block.id}`}>Video URL</label>
            <input
              id={`embed-${block.id}`}
              type="url"
              value={(block.attrs.url as string | undefined) ?? ""}
              onChange={(e) => {
                const url = e.target.value;
                const nextProvider = url.includes("vimeo.com")
                  ? "vimeo"
                  : url.includes("dailymotion.com")
                    ? "dailymotion"
                    : "youtube";
                onChange({ attrs: { ...block.attrs, url, provider: nextProvider } });
              }}
              onFocus={onFocus}
              placeholder="https://www.youtube.com/watch?v=…"
            />
          </div>
          {(block.attrs.url as string | undefined) ? (
            <p>
              <a href={block.attrs.url as string} target="_blank" rel="noreferrer">
                Open video ↗
              </a>
            </p>
          ) : null}
        </div>
      );
    }
    case "code":
      return (
        <div {...wrapProps}>
          {tools}
          <div className="field">
            <label htmlFor={`lang-${block.id}`}>Language (optional)</label>
            <input
              id={`lang-${block.id}`}
              value={(block.attrs.language as string | undefined) ?? ""}
              onChange={(e) => onChange({ attrs: { ...block.attrs, language: e.target.value } })}
              onFocus={onFocus}
              placeholder="e.g. rust"
            />
          </div>
          <textarea
            value={block.content}
            onChange={(e) => onChange({ content: e.target.value })}
            onFocus={onFocus}
            aria-label="Code"
            spellCheck={false}
          />
        </div>
      );
    case "raw":
    default:
      return (
        <div {...wrapProps}>
          {tools}
          <Alert tone="warn">
            This block comes from a plugin or editor that is not active. It is kept exactly as stored and renders
            as nothing on the public site — it will never be deleted by opening this {block.type === "raw" ? "post" : "page"}.
          </Alert>
          <details>
            <summary className="muted">Stored source (read-only)</summary>
            <pre style={{ whiteSpace: "pre-wrap", fontSize: 12 }}>{(block.attrs.html as string | undefined) ?? ""}</pre>
          </details>
        </div>
      );
  }
}
