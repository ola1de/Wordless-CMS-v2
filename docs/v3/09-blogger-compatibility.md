# WORDLESS v3 — 09. Blogger XML Theme Compatibility

**Status:** Addendum to the theme contract. **Contract version:** `3.0.0`.
**Date:** 2026-12-05.
**Source:** User requirement (5 Dec 2026): themes must work as XML files so
Blogger/Blogspot templates are 100% compatible with no issues, and the
theme/layout area should work like Blogger's Layout — edit, drag, add
widgets and gadgets.
**Applies to:** Blogger template import/export (`crates/wordless-blogger`),
the widget model and layout document (`crates/wordless-layouts/src/widgets.rs`),
and the Layout editor (`admin/src/pages/LayoutEditor.tsx`).

**The short answer on "100% compatible": it is not 100%, and this document
says exactly where and why.** Sections 1–4 are what works. Section 5 is
what does not work, with the specific case that proves each gap. Nothing
in this document claims a compatibility the code does not have.

## 1. Blogger import is an additional path, not a replacement

The v3 theme contract (`03-theme-contract.md`) is unchanged. A Blogger
template is a third import path alongside block (`theme.json` present)
and classic (`style.css` only) import (03 §2.3): a Blogger XML file
imports as an ordinary v3 theme — `style.css`, `theme.json` (v3),
`templates/*.html`, `parts/*.html` — plus an editable layout document
and a full import report. The theme it produces passes the same
validation as any other v3 theme (tokens, templates, regions, layouts,
explicit empty customizer).

What the importer does with each part of a Blogger template:

| Blogger part | What happens on import |
|---|---|
| `<b:skin>` CSS | Becomes `style.css`. `<Variable>` definitions are stripped from the CSS and recorded; `$(name)` references are replaced by the variable's value. |
| `<Variable>` colour definitions | The five well-known names (`linkColor`, `visitedLinkColor`, `bgColor`, `textColor`, `titleColor`) become theme palette tokens when they hold a hex colour. Every other variable is recorded under `wordless.blogger.variables` — not guessed into a token. |
| `<b:section>` | Becomes a section in the editable layout document, with its `id`, `name`, `class`, `maxwidgets` limit and `showaddelement` flag. |
| `<b:widget>` | Mapped through the table in §3. Settings translate to the WORDLESS widget's settings; anything the widget does not understand is kept verbatim for export. |
| Blog widget post list | Becomes block templates with a real `wp:query` loop (`home`, `archive`, `single`, `page`, `search`, `404`, `index` all ship). |
| `<b:template-skin>` | Not imported. It is conditional CSS for Blogger's own layout modes; WORDLESS layouts use the theme tokens instead. The report says so. |

## 2. The Layout editor works like Blogger's Layout

Blogger's Layout page shows sections as columns; each section holds
gadgets in order; the owner drags gadgets between sections, adds new
ones from a picker, removes them, and opens each gadget's settings.
The WORDLESS Layout editor (`admin/src/pages/LayoutEditor.tsx`) does
the same thing over the same model:

- Sections render as columns, widgets as draggable cards (HTML5
  drag-and-drop; keyboard move buttons as the fallback for touch and
  keyboard users).
- Add a gadget: the picker lists every widget kind with a plain-language
  description of what it does on the site.
- Move: drag within a section to reorder, across sections to relocate.
  The Blog widget is locked in the main section, exactly as Blogger
  locks it — it cannot move to another section or be removed.
- Remove: any widget except a locked one. Removing a section is refused
  while it holds a locked widget.
- Configure: each widget opens its settings (title plus the settings
  its kind accepts). Settings a widget does not know are never shown as
  editable controls, but they are kept — the export needs them back.
- Live view: the editor shows the layout diagram (generated from the
  resolved layout, 05 §10) and a live preview of the sections and
  widgets as they stand, updating on every edit.
- Import/export: paste Blogger XML to import a layout; export the
  current layout back to Blogger XML (see §6).

The edit rules live in one place — `wordless-layouts::widgets` on the
Rust side, mirrored in `admin/src/lib/layoutWidgets.ts` — so a move the
editor allows, the importer allows, and vice versa. The document is
stored as one JSON string (a site option); an invalid stored value
falls back to the default document, never an error page.

## 3. Widget/gadget mapping table

One row per Blogger gadget type. This table is the code
(`crates/wordless-blogger/src/mapping.rs`, `BLOGGER_WIDGET_MAP`) — the
admin picker reads the same rows, so the docs cannot drift from the
code. Statuses: **Supported** (works the same), **Partial** (works with
a named difference), **Placeholder** (renders as an empty slot or a
short note; settings kept for export), **Passthrough** (no WORDLESS
equivalent; kept verbatim, renders nothing, exports back unchanged).

| Blogger gadget | WORDLESS widget | Status | What carries over / what changes |
|---|---|---|---|
| Blog | Blog posts | Supported | The post list. Locked in the main section; posts-per-page carries over. |
| Header | Header | Partial | The site title carries over. The logo image carries over too when the template file writes `displayUrl` — the Azuranook template does, so its header logo comes over as the header widget's logo image. When a template has no `displayUrl`, the logo lives in Blogger's settings and does not come over. |
| HTML | HTML | Supported | Content carries over as-is. Scripts are stripped on the WORDLESS site for safety. |
| Text | Text | Supported | Plain text carries over as-is. |
| Image / SingleImage | Image | Partial | Image, caption and link carry over when they are written in the template file. |
| LinkList | Link list | Partial | The links carry over when the template file writes them as `link-N`/`text-N` pairs — the Azuranook template does, so its Service, Services and Connect With Us links come over. When a template keeps its links in Blogger's settings instead, they do not come over. |
| Label | Labels | Supported | Display (list/cloud) and post counts carry over; labels themselves come from the site's own posts. |
| PopularPosts | Popular posts | Supported | Count and thumbnails carry over. The numbers come from WORDLESS visits after import, not from Blogger. |
| BlogArchive | Blog archive | Supported | Display (hierarchy/flat) carries over. |
| BlogSearch | Search | Supported | Searches the WORDLESS site instead of the Blogger blog. |
| CustomSearch | Search | Partial | Blogger's custom search used Google Custom Search; on WORDLESS it searches the site itself. The Google search ID is kept for export. |
| PageList | Menu | Supported | The page list becomes a menu widget. |
| BlogList | Recent posts | Partial | The followed blogs live in Blogger's settings, not in the template file, so they do not come over. Shows this site's recent posts instead. |
| Profile / BlogProfile | Profile | Partial | The box carries over, but the Google profile photo and link do not — the author photo and bio come from the WORDLESS profile. |
| FeaturedPost | Featured post | Partial | Which post is featured is chosen in Blogger's settings, not in the template file, so it does not come over — pick it again in the editor. |
| Feed | Feed | Supported | Feed address and item count carry over; items are read live. |
| Followers | Follow | Partial | Follow links carry over, but the follower count and the Google Followers list cannot move — Google owns that data. |
| FollowByEmail | Follow | Partial | Follow-by-email was a Google/FeedBurner service that no longer exists. Becomes a follow-links widget; the email subscription itself cannot move. |
| AdSense | Ad slot | Placeholder | WORDLESS shows no ads, so this renders as an empty space. The AdSense client and slot IDs are kept, so exporting back to Blogger restores the ad. |
| Stats | Site stats | Partial | Past Blogger stats stay in Blogger. With the Analytics plugin it shows WORDLESS visits; without it, a short note. |
| ContactForm | Contact form | Partial | The form carries over. Messages go to the site owner's address, set in the editor. With the Forms plugin it works as before; without it, a link to the contact page. |
| Navbar | — | Passthrough | Blogger's own top bar. WORDLESS has no Blogger bar. |
| Translate | — | Passthrough | The Google Translate gadget has no WORDLESS version. |
| VideoBar | — | Passthrough | The YouTube video bar has no WORDLESS version. |
| NewsBar | — | Passthrough | The Google News bar was a Google service and no longer runs. |
| Poll | — | Passthrough | Blogger polls have no WORDLESS version yet. |
| Slideshow | — | Passthrough | The photo slideshow has no WORDLESS version yet. |
| TextList | Text | Partial | A list of text lines becomes a plain text widget, one line per row. |
| Logo | Image | Partial | The old Logo gadget becomes an image widget; its link is kept when present. |
| BloggerButton | — | Passthrough | The "Powered by Blogger" button. WORDLESS sites carry their own credit line instead. |
| PlusFollowers | Follow | Partial | Google+ followers — the service is gone. Becomes a follow-links widget; the old list cannot move. |
| PlusBadge / PlusOne | — | Passthrough | Google+ is gone. |
| Attribution | — | Passthrough | The "Powered by Blogger" credit. WORDLESS sites carry their own credit line instead. |

An unknown gadget type — one Blogger adds tomorrow, or a third-party
gadget — is not dropped either: it becomes a passthrough widget and the
report names it. The full-blog fixture proves this with `FancyGadget`.

## 4. What the fixtures prove

Fixtures live in `crates/wordless-blogger/tests/fixtures/`; the
integration tests in `tests/import_export.rs` run them end to end
(parse → import → export → parse again). They are hand-built
representative templates modelled on the standard Blogger v2 layout
template structure (verified against Blogger's published structure:
`b:version="2"`, `b:layoutsVersion="3"`, `b:section`/`b:widget`
attributes, `b:skin` with `<Variable>` definitions,
`b:widget-settings`/`b:widget-setting`, `b:defaultmarkups`).

| Fixture | What it covers | Result |
|---|---|---|
| `minimal.xml` | The smallest valid template: main + sidebar, Blog + Search + Label, 2 skin variables, 2 expressions | Imports clean: 3/3 supported, valid v3 theme, all 7 required templates ship |
| `full-blog.xml` | A realistic template: 5 sections, 21 gadgets covering every common type, 7 skin variables, `b:template-skin`, `b:defaultmarkups`, `b:if`/`b:loop`/`data:` expressions | 10 supported, 8 partial, 1 placeholder (AdSense), 2 passthrough (Navbar, Attribution); 5/7 variables mapped to tokens; layout + skin round-trip exactly (same widget ids and types after export → re-import) |
| `unsupported.xml` | Every gadget with no WORDLESS version, plus an unknown type (`FancyGadget`), an AdSense gadget without IDs, and a hidden widget | 8/11 passthrough, none dropped; the unknown gadget keeps its settings verbatim; the hidden widget is flagged in the report; export restores all 11 widgets |
| `variables-and-conditionals.xml` | Non-colour variables, an unknown `$(missingVar)`, a non-colour `linkColor`, `maxwidgets="3"`, a section nested inside a `<div>`, `expr:` attributes | Bad colour value keeps the default with a warning; unknown variable left as-is and named; section limit preserved; nested section found; 6 expressions counted, none converted |
| `malformed.xml` | Mismatched closing tags | Parse fails with a reason, never a half-import |
| `not-a-template.xml` | Plain HTML with no Blogger markers | Fails with "Not a Blogger template", never a guessed import |

## 5. What is NOT compatible, and why (the honest gaps)

These are the cases where "100% compatible" fails. Each is proven by
a specific fixture case, not asserted in general.

### 5.1 Blogger's template language is not executed or converted

**The case:** `full-blog.xml` contains `b:if`, `b:loop`, `data:post.title`
and `expr:href` expressions (10 in total); `variables-and-conditionals.xml`
contains 6 more, including `<b:eval expr="data:blog.title"/>`. The
importer counts them and reports them, but the generated block
templates use the standard WORDLESS post loop instead.

**Why it cannot be 100% on this stack:** Blogger's template language is
a server-side expression language (`data:blog.pageType`,
`data:post.allowComments`, string comparisons, `b:loop` over post data)
evaluated by Blogger's servers against the live blog database. WORDLESS
renders from block templates and its own document model; there is no
Blogger expression engine in the stack, and writing one would mean
re-implementing Blogger's data model (posts, comments, labels, blog
settings, and every `data:` field) inside WORDLESS. The import is
honest about the boundary: the report lists the expression count and
samples, and every generated template carries a comment saying the
Blogger expressions were not converted.

**What still works:** the layout, the widgets, the skin, and the post
list itself. A template whose look comes from its CSS and its gadgets
imports faithfully; a template whose look depends on `b:if` conditions
(e.g. a different header on the home page vs. a post page) will look
the same on every page until the owner adjusts the WORDLESS templates.

### 5.2 Data that lives in Blogger's settings, not in the template file

**The cases:** `full-blog.xml` — the LinkList gadget has no links in
the file, the Followers gadget has no follower list, the FeaturedPost
gadget names no post, the Header gadget names no logo image. These
live in the blog's settings on Blogger's servers; the template XML
only holds the gadget's skeleton and its template-side settings.

**Why:** the import reads the one XML file the owner exports. There is
no Blogger API in this stack that can fetch the blog's settings, and
the task did not ask for one. Every affected gadget's mapping note
(§3) says what did not come over, and the editor is where the owner
adds it back.

**The Azuranook exception:** the Azuranook template writes its logo
and its link lists in the file itself (Header `displayUrl`, LinkList
`link-N`/`text-N` pairs), so that data *does* come over — see
`docs/v3/11-azuranook-replica.md` §6. The §3 rows say so per gadget;
never assume the settings-only rule holds for every file.

**A real file can surprise the parser:** the Azuranook file's
`<head>` tags are escaped as text (`&lt;head&gt;`), its
`<b:skin>`/`<b:template-skin>` sit as direct children of `<html>`,
and its two literal `<title>` elements are "Page not found" and a
`<data:blog.pageName/>` reference — the blog title lives in the
`og:title` meta instead. The parser now finds the skin anywhere in
the tree and takes the title from `og:title` first, so a head-only
lookup no longer loses the whole skin.

### 5.3 Google services behind the gadgets

**The cases:** Followers (Google Followers list and counts), AdSense
(ad serving), FollowByEmail (FeedBurner — the service no longer
exists), Translate (Google Translate), PlusFollowers/PlusBadge/PlusOne
(Google+ — the service is gone), NewsBar (Google News bar — gone),
Stats (Blogger's own visit history).

**Why:** these are Google accounts and services, not template code.
WORDLESS cannot move a Google follower list, serve AdSense ads, or
resurrect a discontinued Google service. AdSense IDs are preserved so
the ad returns on export; follower counts and past stats are not
recoverable from the template file at all.

### 5.4 Blogger-only page chrome

**The cases:** the Navbar gadget (`full-blog.xml`) and the Attribution
gadget. Blogger's top bar (sign in, search, "More") and its "Powered
by Blogger" credit are Blogger's chrome, not the site's content.
WORDLESS has its own chrome and its own credit line. Both gadgets are
kept as passthrough widgets so export restores them, but they render
nothing on a WORDLESS site.

### 5.5 Mobile templates and `b:template-skin`

Blogger's mobile template switching (`mobile="only"` widgets,
`b:template-skin` conditional CSS) has no WORDLESS equivalent:
WORDLESS layouts are phone-first responsive by contract (05 §4), so
there is no separate mobile template to switch to. `mobile="default"`
and `mobile="only"` values are recorded on the parsed widget but do not
change rendering; the report flags `b:template-skin` as not imported.

### 5.6 Round-trip limits

Export round-trips the **layout** (sections and gadgets, including
passthrough widgets verbatim) and the **skin** (CSS plus `<Variable>`
definitions). It does **not** round-trip the generated block templates:
Blogger renders from its own `b:includable` code, which the import
never converted, so there is nothing faithful to write back. The export
report says this in plain words. WORDLESS-native widgets added in the
editor export as HTML gadgets holding a comment that names them — lossy,
and reported as such.

## 6. What "fails" means (summary)

| Failure | When |
|---|---|
| `Not a Blogger template` | The file is not XML, the root is not `<html>`, or it has no Blogger markers and no `<b:skin>` |
| `No <b:section> found` | A Blogger file with no sections has no layout to edit |
| `Invalid XML` | Mismatched tags, unterminated elements — the parse error names the offset |
| `blogger-raw` passthrough | A gadget with no WORDLESS equivalent (kept, never dropped) |
| `ad-slot` placeholder | AdSense: settings kept, renders as an empty space |
| `expressions_not_converted` | (report count) Blogger `b:if`/`b:loop`/`data:`/`expr:` code found and not converted |
| `unknown_variables` | (report list) `$(name)` references in the skin with no matching `<Variable>` |

## 7. Conformance checklist (for this addendum)

- [ ] Import produces a valid v3 theme (03 §1–§7) plus a layout document and a report.
- [ ] Every widget in the file appears in the report; nothing is silently dropped.
- [ ] Unknown gadget types become passthrough widgets, not errors.
- [ ] The layout editor allows add / move / remove / configure with the Blog widget locked, and shows the layout live.
- [ ] Export restores the layout and skin; passthrough widgets come back verbatim; the report names what did not round-trip.
- [ ] The docs name the gaps in §5 with the fixture case that proves each one.
