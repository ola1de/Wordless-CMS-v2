# WORDLESS v3 — 04. Document Model

**Status:** P0 contract. **Contract version:** `3.0.0`. **Date:** 2026-12-04.
**Source:** Transformation Proposal v3, p. 7 (Writer Studio, document model
underneath); v2 facts: `admin/src/pages/Editor.tsx` (blocks paragraph /
heading / list / quote / image / code / separator, slash-command insert,
drag reorder, autosave, serialises blocks to post content),
`crates/wordless-cms` (posts, revisions, terms, comments), `wp_posts` /
`wp_postmeta` (`_thumbnail_id`, `_wl_seo_*`), diagnosis 2026-11-21
(editor placeholder has no CSS rule and no "Content" heading; featured
image has UI state but no API endpoint).
**Applies to:** Writer Studio (P1), the public renderer, and the .docx/PDF
exporters. One document model, three outputs (public HTML, .docx, PDF) —
all generated from the same source, so a post can leave WORDLESS intact.

## 1. The document

### 1.1 Shape

A document is a JSON object, stored as `post_content` in `wp_posts`
(replacing the v2 Gutenberg block-comment HTML at the P1 cutover; the
migration path is a P1 decision — see §8.3):

```json
{
  "version": 3,
  "blocks": [
    { "id": "b01", "type": "paragraph", "attrs": {}, "content": "…" },
    { "id": "b02", "type": "heading", "attrs": { "level": 2 }, "content": "…" }
  ]
}
```

| Field | Type | Required | Validation |
|---|---|---|---|
| `version` | integer | Yes | Must be `3` in v3.0. A document with `version` 1 or 2 is a v2 document and is read through the v2 block-comment parser, never silently rewritten. A document with an unknown `version` (> 3) fails to open with `document_version_unknown` and is offered read-only as its stored HTML. |
| `blocks` | array | Yes | 0–10,000 blocks. Empty array is a valid (empty) document. Each entry is a block (§2). |

- **Block ids:** `id` is a string, 1–40 chars, `[A-Za-z0-9_-]+`, unique
  within the document. Ids are stable across edits (autosave, reorder,
  undo) so revisions can diff by block. A duplicate id fails validation
  with `document_duplicate_block_id`.
- **Determinism:** rendering is a pure function of the document + the
  active theme's tokens. Same document + same theme = byte-identical HTML.
  The golden tests assert this (render twice, compare bytes).
- **Size limits:** a single document ≤ 1,000,000 chars of serialised JSON;
  a single block's `content` ≤ 100,000 chars. Larger input fails the save
  with `document_too_large`, naming the limit.

### 1.2 Post and page are one tool

Post and page are the same document type and the same editor. The
difference is a **setting**, not a different editor:

| Setting | Post (`post_type: "post"`) | Page (`post_type: "page"`) |
|---|---|---|
| Appears in listings (home, archive, feed, sitemap) | Yes | No |
| Date shown | Yes (published date, §7 format) | No |
| Comments | Per site setting (`default_comment_status`) | Off by default; may be enabled per page |
| URL | `/<slug>` | `/<slug>` (top-level; nested pages are a P1 question, §8.3) |
| Categories/tags | Yes | No (panel hides them) |

- `post_type` is a column on `wp_posts` (v2 rule, unchanged), not a
  document field. Changing a post to a page (or back) changes only the
  setting and the listing behaviour; the document is untouched.
- Custom post types (products, courses, exams, profiles) are documents too:
  their body is a document; their structured fields live in the owning
  plugin's tables (see `02-plugin-manifest.md` §3.2) and are edited in the
  plugin's own panel, not as blocks.

## 2. Blocks

### 2.1 Common rules

- Every block has exactly `{ "id", "type", "attrs", "content" }`.
  `attrs` is always an object (possibly `{}`); `content` is always a
  string for text blocks, and a string for media blocks too (the caption —
  see each block). Unknown fields on a block fail validation with
  `block_unknown_field`, naming the field. There are no free-form blocks.
- **Each block validates its own content.** A block that fails validation
  fails the *save* with the block id and the rule — it never saves broken
  and it never breaks the page. The renderer never receives an invalid
  block: invalid documents are refused at the API boundary, and the
  renderer asserts validity (defence in depth) and renders an empty
  string for a block that somehow fails at render time, logging the id.
- **Unknown block types** (e.g. a block from a deactivated plugin) are
  preserved verbatim in storage and rendered as nothing on the public
  site, with a notice in the editor ("This block comes from a plugin
  that is not active. Activate it to see this block."). They are never
  deleted by opening the document. This is the v2 unknown-block
  preservation rule, unchanged.
- **HTML in content:** block `content` is plain text with inline
  formatting markers (see §2.3), never raw HTML. Raw HTML tags in
  `content` are escaped on render. There is no "custom HTML" block in
  v3.0 — authors cannot write raw HTML (recorded as a P1 question in
  `P0-COMPLETION.md`). The only exception is the `raw` preservation
  block (§2.2), which the *cutover* creates from v2 unknown blocks; it
  is never created by the editor and renders as nothing.

### 2.2 Block types

#### paragraph

```json
{ "id": "b01", "type": "paragraph", "attrs": { "align": "left" }, "content": "Text with *bold* and _italic_ and [link](https://example.com)." }
```

| Field | Type | Required | Validation |
|---|---|---|---|
| `content` | string | Yes | 0–100,000 chars; may be empty (an empty paragraph renders as nothing on the public site but is kept in the editor as the writing position) |
| `attrs.align` | string | No (default `"left"`) | One of `left`, `center`, `right`, `justify` |

Renders as `<p>` with `--wl-text-body`. Alignment maps to
`text-align`. The empty-paragraph placeholder ("Write… (type / for
blocks)") is editor UI, not content — it must never be saved as content.

#### heading

```json
{ "id": "b02", "type": "heading", "attrs": { "level": 2 }, "content": "Section title" }
```

| Field | Type | Required | Validation |
|---|---|---|---|
| `content` | string | Yes | 1–200 chars, non-empty after trim; no inline formatting (a heading with `*bold*` markers fails with `block_heading_no_inline`) |
| `attrs.level` | integer | Yes | `1`, `2`, or `3` only. Level 1 is the document title and may appear **at most once**, as the first block; a second H1 fails with `block_second_h1`. Levels 4–6 do not exist in v3.0 — use H3. |

Renders as `<h1>`/`<h2>`/`<h3>` mapped to tokens
(`--wl-text-display` / `--wl-text-title` / `--wl-text-heading`).
Skipped levels (H1 → H3) warn in the SEO analysis (v2 rule, unchanged)
but are not a save failure.

#### image

```json
{ "id": "b03", "type": "image", "attrs": { "mediaId": 42, "alt": "Students in class", "size": "large", "align": "center", "link": null }, "content": "Caption text" }
```

| Field | Type | Required | Validation |
|---|---|---|---|
| `attrs.mediaId` | integer | Yes | Must reference an existing row in `wl_media` (or the media store of record); a missing id fails the save with `block_image_unknown_media` — a document must never point at media that does not exist |
| `attrs.alt` | string | Yes | 0–200 chars; may be empty **only** when the image is decorative — decorative is declared explicitly with `"decorative": true`, otherwise empty `alt` fails with `block_image_alt_missing` |
| `attrs.size` | string | No (default `"large"`) | One of `thumbnail`, `medium`, `large`, `full` — the media service resolves these to real derivatives; when the Images binding is unbound, the original is served and the admin says so (v2 M9 rule) |
| `attrs.align` | string | No (default `"center"`) | One of `left`, `center`, `right`, `full` |
| `attrs.link` | string \| null | No (default `null`) | `null`, or an `https://` URL, or a site-relative path starting with `/` |
| `content` | string | No (default `""`) | 0–200 chars — the caption; rendered as `<figcaption>` |

Renders as `<figure>` + `<img loading="lazy" decoding="async">` +
`<figcaption>` when a caption exists. Images are lazy-loaded and
auto-resized to modern formats by the media service; a plugin or theme
may not ship a 4 MB hero image by accident (budget rule, proposal p. 12).
`width`/`height` attributes come from the media record (prevents layout
shift, CLS < 0.1).

#### gallery

```json
{ "id": "b04", "type": "gallery", "attrs": { "mediaIds": [42, 43], "columns": 3 }, "content": "" }
```

| Field | Type | Required | Validation |
|---|---|---|---|
| `attrs.mediaIds` | integer[] | Yes | 2–20 ids, each an existing media row (same rule as `image`); 1 id fails with `block_gallery_min_two` (use an `image` block); duplicates fail with `block_gallery_duplicate` |
| `attrs.columns` | integer | No (default `3`) | `2`, `3`, or `4` |
| `content` | string | No | Must be `""` — a gallery has no caption field in v3.0 (captions live on the individual images) |

Renders as a `<figure class="wl-gallery">` grid of lazy-loaded images,
columns from `attrs.columns`, collapsing to 1 column below 640 px.

#### table

```json
{ "id": "b05", "type": "table", "attrs": { "hasHeader": true }, "content": "" }
```

Table data lives in `attrs`, not `content` (the only block where this is
true), because a table is structure, not prose:

```json
"attrs": { "hasHeader": true,
  "rows": [["Subject", "Score"], ["Mathematics", "92"], ["English", "88"]] }
```

| Field | Type | Required | Validation |
|---|---|---|---|
| `attrs.rows` | string[][] | Yes | 1–200 rows; every row the same length (1–12 columns); every cell 0–500 chars; ragged rows fail with `block_table_ragged` |
| `attrs.hasHeader` | boolean | No (default `false`) | When `true`, the first row renders as `<th>` |
| `content` | string | No | Must be `""` |

Renders as `<table>` with the design-system table style (see
`01-design-tokens.md` §5, component 9); on phones the table becomes
cards (same rule as dashboard tables). Numbers in tables are **not**
mono; amounts use tabular figures (§3.1 of `01-design-tokens.md`).

#### embed

```json
{ "id": "b06", "type": "embed", "attrs": { "provider": "youtube", "url": "https://www.youtube.com/watch?v=…" }, "content": "" }
```

| Field | Type | Required | Validation |
|---|---|---|---|
| `attrs.provider` | string | Yes | One of `youtube`, `vimeo`, `dailymotion` (the v2 Elementor video allowlist, unchanged). Any other provider fails with `block_embed_provider` |
| `attrs.url` | string | Yes | `https://` URL whose host matches the provider (`youtube.com`/`youtu.be`, `vimeo.com`, `dailymotion.com`); anything else fails with `block_embed_url` |
| `content` | string | No | Must be `""` |

Renders as a local card (`.wl-embed`): the host is named and the
video is a plain link out — no `<iframe>` is ever emitted, so no
request goes to YouTube / Vimeo / Dailymotion on page view (2026-12-05
self-hosting rule). The reader opens the video by clicking the link.
A URL that cannot be embedded renders as a plain link to the URL,
never as a broken frame.

#### quote

```json
{ "id": "b07", "type": "quote", "attrs": { "cite": "Olamide, YBNL" }, "content": "Quoted words." }
```

| Field | Type | Required | Validation |
|---|---|---|---|
| `content` | string | Yes | 1–5,000 chars |
| `attrs.cite` | string | No (default `""`) | 0–200 chars — the attribution; rendered as `<cite>` |

Renders as `<blockquote>` with the theme's quote style (left accent
border in `--wl-color-accent`, never a giant decorative quote mark).

#### list

```json
{ "id": "b08", "type": "list", "attrs": { "ordered": false }, "content": "" }
```

List items live in `attrs.items` (same structure rule as `table`):

```json
"attrs": { "ordered": false, "items": ["First item", "Second item"] }
```

| Field | Type | Required | Validation |
|---|---|---|---|
| `attrs.items` | string[] | Yes | 1–500 items; each 0–500 chars; an item may contain inline formatting markers (§2.3) |
| `attrs.ordered` | boolean | No (default `false`) | `true` → `<ol>`, `false` → `<ul>` |
| `content` | string | No | Must be `""` |

No nested lists in v3.0 (a nested list fails with
`block_list_no_nesting`); nesting is a P1 question (§8.3).

#### code

```json
{ "id": "b09", "type": "code", "attrs": { "language": "rust" }, "content": "fn main() {}" }
```

| Field | Type | Required | Validation |
|---|---|---|---|
| `content` | string | Yes | 1–50,000 chars; raw text — inline markers are NOT parsed inside code |
| `attrs.language` | string | No (default `""` = plain text) | `^[a-z0-9+#-]{0,20}$`; used only as a `data-language` attribute and a label — no syntax highlighting runs on the public page (highlighting would cost JS budget) |

Renders as `<pre><code>` in `--wl-font-mono` on
`--wl-color-surface-muted`, with horizontal scroll, never wrapping that
breaks indentation.

#### raw — preservation block (ratified P2)

```json
{ "id": "b10", "type": "raw", "attrs": { "html": "<div class=\"old-widget\">…</div>" }, "content": "" }
```

**Decision (P2, 4 Dec 2026): ratified, not removed.** P1 left a `raw`
block implemented in code (`wordless-cms` validator, `wordless-render`,
`admin/src/lib/document.ts`) but absent from this contract. The
decision is to keep it as a *preservation-only* block, because the v2
cutover must not silently delete content it cannot understand (a v2
unknown `wp:*` block, or non-`wp` HTML, becomes one `raw` block
holding the original HTML verbatim — see `admin/src/lib/document.ts`
`v2BlocksToDocument`). It is not a "custom HTML" block and must never
be offered as one:

| Field | Type | Required | Validation |
|---|---|---|---|
| `attrs.html` | string | Yes | The original v2 HTML, verbatim, 0–100,000 chars (the §1.1 per-block cap applies to `attrs.html` for this type, since `content` is empty) |
| `content` | string | No | Must be `""` — the HTML lives in `attrs.html`, never in `content` |
| `attrs` | object | Yes | Only `html`; any other attr fails with `block_unknown_field` |

- **Never created by the editor.** The block toolbar, slash commands
  and paste handling never offer or create `raw`. Only the v2 cutover
  (and a future import of v2 content) creates it.
- **Renders as nothing** on the public site (the renderer returns `""`
  for it, same as for an unknown type). Its HTML is never executed,
  never escaped-into-view, never injected — it is stored data only.
- **Never dropped.** Opening, editing, saving or re-rendering a
  document keeps `raw` blocks verbatim. The editor shows a notice
  ("This content was preserved from the old editor and is not shown on
  the site") with a delete button the author can use explicitly.
- **Exports:** omitted from .docx/PDF; the export notice lists how many
  `raw` blocks were omitted (§4).
- A document containing a `raw` block is otherwise a normal v3
  document. If the author deletes every `raw` block, the document is
  indistinguishable from one that never had any.

### 2.3 Inline formatting

Text blocks (`paragraph`, `list` items) support exactly these markers,
parsed in this order: `**bold**` is NOT supported — bold is `*bold*`
(single asterisks, matching the v2 editor's convention), italic is
`_italic_`, inline code is `` `code` ``, links are
`[label](https://…)` or `[label](/relative/path)`.

- A link URL must be `https://`, `http://` (warns, not fails), or
  site-relative starting with `/`. `javascript:` and `data:` URLs fail
  the save with `block_link_forbidden_scheme`.
- Unmatched markers (an odd `*`) render literally — they are never an
  error, and they never eat surrounding text.
- Markers inside `heading`, `code`, `table` cells and `quote` `cite`
  are not parsed (headings: forbidden, §2.2; code/table: literal text).

### 2.4 Blocks NOT in v3.0

Separator/divider, button, video (use `embed`), audio, spacer, and
columns exist in v2 or in the proposal's ribbon sketch but are **not**
v3.0 document blocks. A document containing one fails validation with
`block_unknown_type` (they are not silently dropped — the editor must
offer the author a conversion, e.g. divider → empty paragraph, at P1).
The v2 separator block is migrated to an empty paragraph at the P1
cutover (§8.3).

## 3. Rendering (public HTML)

- Rendering is server-side, in the Worker, through the active theme's
  templates (`03-theme-contract.md` §3). The document renders into the
  template's content region; the theme never re-implements block
  rendering.
- Escaping: all text content is HTML-escaped (`<`, `>`, `&`, `"`, `'`);
  URLs are validated (§2.3) and escaped. A document can never inject a
  `<script>` — the v2 rule ("`<script>` stripped, title escaped") is
  strengthened to "never present in the first place".
- The rendered page carries the SEO head from the v2 SEO engine
  (title/meta/OG/Twitter/JSON-LD Article + BreadcrumbList) computed from
  the document and the right-hand panel (§5).
- **Determinism:** see §1.1. The golden tests render each golden
  document twice and compare bytes.

## 4. Exports: .docx and PDF from the same source

- Both exports are generated **from the document JSON**, never from the
  rendered HTML. The HTML page and the exports therefore cannot drift
  apart: same blocks, same order, same text.
- **.docx:** Word-compatible document. Mapping: heading levels → Word
  Heading 1–3 styles; paragraph → Normal; quote → Quote; list → List
  Bullet / List Number; table → Word table with header row when
  `hasHeader`; image → embedded image at the `size` resolution; code →
  monospace paragraph style; embed → the URL as a hyperlink with the
  provider name (a video cannot be embedded in a .docx). Document
  properties carry title, author (display name), and created date.
- **PDF:** same mapping, paginated, with the theme's body font and the
  site name in the footer. Generated server-side; the mechanism (pure-Rust
  PDF vs. a render service) is a P1 decision — the contract only fixes the
  *content* mapping, so either mechanism produces the same document.
  Until the mechanism lands, export offers .docx only and says so
  honestly ("PDF export is not available yet") — it never pretends to
  export and returns an empty file.
- **Fidelity rule:** every block type in §2.2 has a defined export
  mapping above. A block with no mapping cannot exist (§2.4). An export
  that drops a block silently is a defect; if a block cannot be exported
  (embed video), the export substitutes the defined fallback (hyperlink)
  and lists the substitution in the export notice. The one exception is
  `raw` (§2.2): it is omitted from both exports by design, and the
  export notice lists how many `raw` blocks were omitted — that is a
  defined mapping, not a silent drop.
- **Filenames:** `<slug>.docx` / `<slug>.pdf`, slug from §5.

## 5. The right-hand panel (settings, not blocks)

One panel, the way WordPress users expect. Every field writes through
the API and survives a reload (v2 P4 acceptance rule, unchanged).

| Field | Stored as | Type / validation |
|---|---|---|
| Categories | `wp_term_relationships` + `wp_terms`/`wp_term_taxonomy` (`category`) | 0+ existing category ids; a post with no category gets the default category (id 1); pages hide this field |
| Tags | Same tables, taxonomy `post_tag` | 0+ tag names; new tags are created on save (lowercased, slugified); max 50 tags per post; pages hide this field |
| Featured image | `wp_postmeta` `_thumbnail_id` → media id (WordPress convention) | Integer media id, or `null`. **v2 gap (diagnosed 2026-11-21, still open): the editor holds the pick in UI state only — there is no API endpoint that persists it.** P1 must add `PUT /api/posts/:id/featured-image` (or extend the post update to accept `featuredImageId`, which `admin/src/lib/api.ts:636` already declares) and the golden tests must publish a post with a featured image end-to-end. Until then the field is specified here and marked unimplemented. |
| Excerpt | `wp_posts.post_excerpt` | 0–300 chars; when empty, the renderer derives it from the first paragraph (plain text, 160 chars) — the derived excerpt is never stored |
| Slug | `wp_posts.post_name` | `^[a-z0-9][a-z0-9-]{0,190}$`; unique per `post_type` + site; changing it writes a `wl_redirects` row from the old URL (v2 M2 rule) |
| SEO title | `wp_postmeta` `_wl_seo_title` | 0–70 chars (v2 validator, unchanged) |
| SEO description | `wp_postmeta` `_wl_seo_description` | 0–160 chars |
| Focus keyword | `wp_postmeta` `_wl_seo_keyword` | 0–100 chars |
| Canonical URL | `wp_postmeta` `_wl_seo_canonical` | Empty or `https://` URL |
| Noindex | `wp_postmeta` `_wl_seo_noindex` | Boolean |
| OG/Twitter image | `wp_postmeta` `_wl_seo_og_image` | Media id, must exist (same rule as featured image) |
| Status | `wp_posts.post_status` | `draft` \| `publish` \| `private` \| `trash`; `future` (scheduled) is a P1 item — it needs the scheduled-post sweep, and no new cron trigger may be added (§7 of `02-plugin-manifest.md`) |
| Publish date | `wp_posts.post_date` | UTC ISO-8601; future dates are the schedule (see Status) |
| Author | `wp_posts.post_author` | User id; changeable by admins only |

- **Autosave (Writer Studio, proposal p. 7):** every 10 seconds to a
  draft revision, visible save state ("Saved 09:41"), offline writing
  with sync on reconnect, full version history with one-click restore.
  A revision is a full document snapshot (not a diff) with author and
  timestamp; restoring creates a new revision, never overwrites history.
  Closing the tab mid-sentence loses nothing — the golden tests assert a
  draft survives a simulated tab close (autosave + restore).

## 6. Writer Studio behaviour (the contract the UI must satisfy)

- **Ribbon:** three tabs — Home (font, size, bold, alignment, lists,
  styles), Insert (image, gallery, table, video embed, divider, button,
  quote), Review (word count, readability, spelling, version history).
  Tools not in use stay one tab away. The ribbon operates on blocks (§2),
  never on raw HTML.
- **Page canvas:** the writing surface matches the published width of the
  active theme (`--wl-content-width`) with the theme's real fonts and
  spacing. What the writer sees is what the visitor gets.
- **Styles, not manual formatting:** Heading 1/2, Quote, Caption and
  Normal are one click each and come from the theme's tokens. Changing
  the theme restyles every post without reformatting.
- **Keyboard-first:** `Ctrl+B` bold, `Ctrl+K` link, `Ctrl+S` save a
  revision; slash commands (`/`) insert blocks; full operation without a
  mouse.
- **Mobile writing:** the ribbon collapses to the six tools writers use
  on phones; the canvas stays full width; the settings panel (§5) becomes
  a bottom sheet.
- **v2 editor gaps this contract closes (diagnosed 2026-11-21):** the
  empty-paragraph placeholder must be visible — the admin CSS must
  contain `[data-placeholder]:empty::before { content:
  attr(data-placeholder); color: var(--wl-color-ink-3); }` (tokens, not
  the v2 `--ink3` name) — and a labelled "Content" heading must sit above
  the block list, so the body has a visible name before anything is typed.

## 7. What "fails" means (summary)

| Failure | When |
|---|---|
| `document_version_unknown` | `version` > 3 (offer read-only stored HTML) |
| `document_duplicate_block_id` | Two blocks share an id |
| `document_too_large` | Serialised JSON > 1,000,000 chars or a block > 100,000 chars |
| `block_unknown_type` / `block_unknown_field` | Type not in §2.2, or extra field on a block |
| `block_second_h1` | More than one H1, or H1 not first |
| `block_heading_no_inline` | Inline markers in a heading |
| `block_image_unknown_media` / `block_image_alt_missing` | Media id missing, or empty alt without `decorative: true` |
| `block_gallery_min_two` / `block_gallery_duplicate` | Gallery rules (§2.2) |
| `block_table_ragged` | Table rows of unequal length |
| `block_embed_provider` / `block_embed_url` | Embed provider/host rules (§2.2) |
| `block_link_forbidden_scheme` | `javascript:` / `data:` link |
| `block_list_no_nesting` | Nested list attempted |
| `document_featured_image_unimplemented` | Featured-image save attempted before the P1 endpoint lands (temporary; removed when the endpoint ships) |

Every failure names the block id and the rule, and the save is refused
as a whole — a document is never half-saved.

## 8. Open items for P1 (not settled in P0)

1. **v2 → v3 content migration:** how block-comment HTML becomes document
   JSON (converter, one-off migration, or lazy on open). The v2 parser
   exists (`wordless-cms` block editor); the mapping of each v2 block to
   §2.2, and the fate of the v2 separator block (→ empty paragraph), is a
   P1 decision.
2. **Featured-image endpoint** (§5) — the API gap is specified, the
   endpoint is P1 work.
3. **Nested pages** (URL structure for child pages) — undecided.
4. **Nested lists, custom HTML block, divider/button blocks** (§2.4) —
   undecided; each needs a defined render + export mapping before it can
   be added.
5. **PDF generation mechanism** (§4) — content mapping is fixed here;
   the mechanism is P1.
6. **Scheduled (`future`) posts** — needs the sweep; no new cron trigger
   may be added, so the mechanism (existing sweep callback vs. lazy
   publish on read) is a P1 decision.
7. **Spelling/readability engines** (Review tab) — the Review tab shows
   word count (deterministic, from the document) in P1; spelling and
   readability providers are undecided and must never fabricate a score.

## 9. Conformance checklist (for P1 builders)

- [ ] Save validates every block (§2) and refuses the whole document on
      any failure, naming block id + rule.
- [ ] Render is deterministic; golden tests render twice and compare bytes.
- [ ] One H1 max; images always have alt or `decorative: true`; media ids
      always exist.
- [ ] Post/page differ only by settings (§1.2).
- [ ] Right-hand panel fields persist through the API and survive reload.
- [ ] Export (.docx, and PDF when the mechanism lands) comes from the
      document JSON, never from rendered HTML.
- [ ] Placeholder visible, "Content" heading present (§6).
- [ ] Autosave every 10 s; tab close loses nothing.
