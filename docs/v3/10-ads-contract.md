# WORDLESS v3 — 10. Ads Contract

**Status:** Addendum to the plugin contract. **Contract version:** `3.0.0`.
**Date:** 2026-12-05.
**Source:** User requirement (5 Dec 2026): AdSense and similar ad networks must work properly. Nothing for ads existed before this contract.
**Applies to:** the Ads plugin (`crates/wordless-ads`, `plugins/ads/wordless.json`, migration `0030_ads.sql`), the public renderer (`crates/wordless-render`, `crates/wordless-worker/src/routes.rs`, `crates/wordless-worker/src/routes_np.rs`), the first-party client script (`crates/wordless-worker/src/pwa.rs`, `CLIENT_JS`), the Builder palette (`crates/wordless-builder/src/palette.rs`), the Elementor/converter renderer (`crates/wordless-elementor`), the admin Ads page (`admin/src/pages/Ads.tsx`), and the golden fixture (`tests/golden/fixtures/ads.json`).

**The short answer on what this contract promises:** ads render in the right place, labelled, without moving the page, and tracking code only runs after the visitor has agreed — or not at all, if the site owner chooses. Sections 1–7 are what works. Section 9 is what does not work, with the specific case that proves each gap. Nothing in this document claims a reporting number the code does not have.

## 1. Overview

One ad unit is one placement + one network + one slot. The same slot can appear in several placements as separate units. Units are stored in `wl_ads_units` (migration `0030_ads.sql`); site-wide settings live in the `wordless_ads_settings` option (JSON). The plugin is `ads` (slug, 12th first-party plugin), routes under `/api/ads/*`, admin at `#/ads`.

The one rule that shapes everything else: **the server never emits a third-party ad script.** Every slot on a rendered page is a labelled, reserved-space container with `data-wl-ad-*` attributes. The first-party client script (`/wl-client.js`) loads the network code only when the site's consent mode allows it. That keeps the 60 s anonymous page cache safe — a cached page can never run tracking code before consent — and it is why rendered pages assert no inline `<script>` and exactly one `<script src>` (`/wl-client.js`).

## 2. Networks

| Network | What the owner supplies | What happens |
|---|---|---|
| Google AdSense | Publisher ID once in settings (`ca-pub-` + 16 digits); per unit, the slot ID (digits) | Responsive, in-article and in-feed units (§3). Auto ads (§2.1) optional. |
| Media.net | Customer ID (`cid`) once in settings; per unit, the container ID (`crid`) | The client loads `contextual.media.net/dmedianet.js` with the unit's `cid`/`crid` after the container div. |
| Ezoic | Loader script URL (from the Ezoic dashboard) in settings or per unit | The client loads that URL once per page. |
| Adsterra | Zone/key per unit + script URL (from the dashboard) | The client loads the pasted script URL. |
| PropellerAds | Zone ID per unit + script URL (from the dashboard) | Same as Adsterra. |
| Generic (pasted code) | Any network's snippet, pasted as-is | The snippet rides inside an inert `<template data-wl-ad-code>` and is cloned into the slot by the client only after the consent check. It cannot run before that. |
| House ads | Banner image URL, link, short description | First-party: rendered live, no third-party code. Clicks are counted on this site through `/api/ads/click?unit=N`, which redirects (302) to the unit's own stored link only — never to a caller-supplied URL. |

### 2.1 AdSense setup flow

1. The owner pastes the publisher ID once in **Ads → Settings** (`ca-pub-XXXXXXXXXXXXXXXX`). The settings form validates the shape (`ca-pub-` + exactly 16 digits); a unit cannot be saved for AdSense until a valid publisher ID is stored.
2. Each unit carries only its slot ID (the digits from the AdSense ad unit), its format and its placement.
3. **Auto ads** is a toggle in the same form. When on, the client loads `adsbygoogle.js?client=ca-pub-…` once per page (still consent-gated, §5). When off, only placed units load.
4. The publisher ID also rides in the page's `<meta name="wl-ads-config">` whenever it is set, so gadget slots rendered without settings (the Elementor/converter path, §4) get their `data-ad-client` backfilled by the client before activation.

## 3. Placements and formats

| Placement | Where it renders | Notes |
|---|---|---|
| `header` | Above the article on single/page renders, and on the fallback home/archive/search body | Wrapped round the body on both the fallback and the themed path. |
| `in-content` | Inside the article, after every Nth paragraph (`</p>` boundaries) | N is the unit's `after_paragraphs` or the site default (3). If the article has fewer paragraphs than N, the first unit goes after the last paragraph rather than nowhere. Units take turns in creation order. |
| `sidebar` | Appended to the sidebar HTML | A sidebar ad alone is enough to render the sidebar (no widgets needed). |
| `footer` | After the article / below the body | Wrapped round the body on both paths. |
| `in-feed` | Between posts in a list, after every Nth `<li>` in `<ul class="post-list">` | N is the unit's `every_n` or the site default (5). Units are `<li class="wl-ad-feed-item">` so the list stays valid HTML. Auto-injection runs only on the fallback/M2 layout path — block themes must place an `ad` gadget (§4). Pagination is a `<nav>`, never counted. |
| `sticky` | Fixed bar at the bottom of the viewport | Reader can close it (inline SVG × button, not an emoji). |
| `floating` | Fixed 300 px box, bottom-right | Reader can close it. |

AdSense formats: `responsive` (`data-ad-format="auto"` + `data-full-width-responsive="true"`), `in-article` (`data-ad-layout="in-article"`, fluid — in-content placement only), `in-feed` (`data-ad-layout="in-feed"`, fluid, optional `data-ad-layout-key` — in-feed placement only), `fixed` (exact width × height in px, clamped 50–2000 px).

Reserved space (no layout shift): responsive 90 px minimum height; in-article/in-feed 250 px; fixed uses its own height. Every slot carries the label **"Advertisement"** (small grey uppercase). House-ad images use `loading="lazy"`.

`show_on` limits a unit to `all` (default), `posts` or `pages`.

## 4. The `ad` gadget contract (Builder + Layout editor)

The Ad gadget is a first-class builder element and layout gadget with the stable type **`ad`** — the same type in the Builder palette, the Elementor renderer and the Layout editor. Do not invent a second ad type.

- **Schema** (`wordless_ads::gadget::ad_gadget_schema_json()`, mirrored in the Builder palette): `unit_id`, `network` (select), `slot`, `format` (select), `placement` (select), `width`, `height`, `layout_key`, `custom_code` (textarea), `script_url`, `house_image_url`, `house_link_url`, `house_alt`.
- **Resolution** (`wordless_ads::gadget::resolve_gadget_settings()`): a stored unit wins when `unit_id` is set; otherwise the inline spec is used; otherwise the gadget renders nothing. Stored-unit lookup happens where the database is available (worker-side layout rendering), never in the converter.
- **Converter path** (`crates/wordless-converter`, Elementor): stateless, no D1, no settings. An `ad` gadget there renders from its inline spec only; `unit_id` falls back to the inline spec; the publisher id is omitted from the slot and backfilled by the client from the page's `wl-ads-config` meta (§2.1 step 4).
- **Builder palette:** `ad` is a core widget (icon `priceTag`, a proper SVG) with the 13 schema fields above.

## 5. Consent and privacy

There were no consent settings anywhere in WORDLESS before this contract (only privacy-first Analytics, which stores no cookie and needs none). Consent therefore lives in the ads settings (`AdSettings::consent_mode`: `off` | `banner` | `strict`) as the site's first consent surface; Analytics can reuse `ConsentMode` / `ConsentState` later.

- `off` — no banner; ads load straight away. The site owner takes responsibility.
- `banner` (default) — a first-party banner asks first. Tracking ads wait for accept; house ads always show (they set no third-party cookies).
- `strict` — as `banner`, plus house-ad clicks are not counted until the visitor accepts (counting is still measuring; the link itself still works).

Consent is stored as `wl_consent=granted|declined` in localStorage and a 1-year cookie. The worker reads the cookie on every public render and passes the state into the render context; the client reads the same value from the page meta (`consentMode`) and storage. Tracking units whose consent is unknown render with `data-wl-ad-deferred="1"` and are skipped by the client until consent is granted. Generic pasted code is inert until the same check passes.

## 6. Admin and reporting honesty

**Ads → Settings:** publisher ID, auto-ads toggle, consent mode, Media.net customer ID, Ezoic script URL, in-content / in-feed defaults.

**Ads → Ad units:** create / edit / delete, enabled toggle. Validation errors are plain words ("AdSense needs a publisher ID in Settings first — paste it, then add the unit.").

**Ads → Where ads show:** every placement with its units and a one-line summary. Reporting is honest by design: **ad networks do not report impressions or clicks to WORDLESS**, so each unit's line says "Not reported by network — see the [network] dashboard. WORDLESS does not guess numbers." House ads are the exception and show the real counted clicks ("3 clicks counted on this site. Impressions are not counted."). The API (`GET /api/ads/inventory`) returns the same `UnitReporting` rows (`impressions` / `clicks` as `null` unless real).

## 7. Per-page / per-post toggles

A post or page carries its own choice in the `_wl_ads` postmeta (JSON): `{"disabled": true}` turns all ads off for that post, `{"disabled_placements": ["in-content"]}` turns off named placements. An invalid value is ignored — never a 500. The worker applies it in `render_post_page` together with `show_on`. The Ads page notes that the toggle lives in the post editor; the editor surface for it is still to be built (see §9).

## 8. Blogger AdSense round-trip

A Blogger AdSense gadget (`<b:widget type="AdSense">`) maps to a WORDLESS Ad gadget of the stable type `ad`. The importer (parallel work, `crates/wordless-blogger`) calls `wordless_ads::blogger::parse_adsense_gadget(xml)` and `gadget_to_unit(gadget, section, site_id, name)` per widget, and `publisher_id_for_settings()` for the publisher id.

| Blogger `adFormat` | WORDLESS format |
|---|---|
| `auto`, `fluid`, unknown, anything else | `responsive` |
| `in-article` | `in-article` |
| `in-feed` | `in-feed` (plus `adLayoutKey` → layout key) |
| `rectangle` | `fixed` 336×280 |
| `horizontal` | `fixed` 728×90 |
| `vertical` | `fixed` 300×600 |

| Blogger section | WORDLESS placement |
|---|---|
| `header` / `header-*` | `header` |
| `sidebar` / `sidebar-*` (incl. `sidebar-1`, `sidebar-left`, `sidebar-right`) | `sidebar` |
| `footer` / `footer-*` | `footer` |
| anything else, incl. `main` | `in-content` |

- `adClient` → publisher id; `adSlot` → slot. The publisher id is stored in settings **only if none is stored yet** — an import never overwrites an existing different publisher id.
- A gadget with code but no settings, containing `adsbygoogle`, becomes a `generic` unit carrying the code.
- An empty gadget is `Skipped` **with a reason** in the import report — never silently dropped.
- The parser is a hand-rolled scanner for this widget subset only (no XML crate is available offline — the same constraint as the importer's WXR reader).

Verified by test: the golden fixture (`tests/golden/fixtures/ads.json`) carries two real Blogger gadget samples — a `rectangle` gadget in `sidebar-1` mapping to a fixed 336×280 sidebar unit, and an `in-article` gadget in `main` mapping to an in-article in-content unit. The Rust tests (`golden_ads_fixture_blogger_gadgets_map_to_wordless_units`) and the golden harness (§11 of `run.mjs`) both prove the mapping, and the renderer test (`golden_ads_fixture_slot_renders_byte_for_byte`) proves the mapped header slot renders byte-for-byte as the fixture expects.

## 9. Limitations — what does not work yet

- **Per-post toggle surface:** the `_wl_ads` postmeta choice works in the renderer and the worker, but there is no toggle in the post editor yet. The Ads page says where to find it once it exists; until then it is set by writing the postmeta directly.
- **In-feed auto-injection on block themes:** in-feed units auto-inject only on the fallback/M2 layout path. A block theme must place an `ad` gadget where the feed should carry ads.
- **Media.net container id:** if a Media.net tag needs a container id different from the `crid` the unit carries, use a Generic unit with the exact snippet instead.
- **Ezoic needs the loader URL:** Ezoic units need the loader script URL from the Ezoic dashboard (settings or per unit); a unit without one renders an empty slot.
- **No network reporting:** impressions and clicks from AdSense, Media.net, Ezoic, Adsterra and PropellerAds are only visible in those networks' own dashboards. WORDLESS counts house-ad clicks only.
- **No video / native / matched-content units:** formats are display, in-article, in-feed and fixed only.
