// WORDLESS v3 P0 — golden-site test harness (reference implementation).
//
// Runs locally with plain Node (>= 20), no dependencies, no network, no
// deploy. It validates the four golden-site fixtures against the P0
// contracts (docs/v3/01..04), renders their pages with the reference
// renderer (render.mjs), and compares the output byte-for-byte against the
// stored snapshots in snapshots/.
//
//   node tests/golden/run.mjs            # run, fail on any mismatch
//   UPDATE_SNAPSHOTS=1 node tests/golden/run.mjs   # regenerate snapshots
//                                                    # (approved change only;
//                                                    # record it in
//                                                    # snapshots/CHANGES.md)
//
// Exit code: 0 when every check passes, 1 otherwise. A release that
// changes a golden page, API response or export without an approved
// snapshot update FAILS here — that is the point (proposal p. 3, the
// test oracle).
//
// What this harness can and cannot do (honest scope):
//   CAN: validate fixtures against the contract schemas; prove the
//     reference renderer is deterministic; prove snapshots match; prove
//     budgets on fixture data; prove inactive plugins leak zero code.
//   CANNOT (without a running Worker): render through the real Rust
//     renderer, hit the live API, or generate a real .docx/PDF. The
//     fixtures carry the canonical document JSON and the expected API
//     envelope so that when the P1/P2 Worker-side golden tests land, they
//     compare against these same fixtures. The harness checks that the
//     fixture documents are export-mappable (every block has a .docx/PDF
//     mapping per 04-document-model.md §4) but does not produce the files.
import { readFileSync, writeFileSync, readdirSync, existsSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { validateManifest, validateTheme, validateDocument, validateMailTemplates, validatePluginManifest, validateLayoutSet, validateToggles } from "./validate.mjs";
import { renderPage, renderSuitePage, renderDocumentHtml } from "./render.mjs";
import { checkBudgets } from "./budgets.mjs";

const DIR = dirname(fileURLToPath(import.meta.url));
const UPDATE = process.env.UPDATE_SNAPSHOTS === "1";
const SITES = ["blog", "school", "shop", "portfolio", "community"];

let passed = 0;
let failed = 0;
const failures = [];
function ok(name, cond, detail = "") {
  if (cond) { passed++; }
  else { failed++; failures.push(`${name}${detail ? ` — ${detail}` : ""}`); console.log(`FAIL ${name}${detail ? ` — ${detail}` : ""}`); }
}
function loadJson(rel) { return JSON.parse(readFileSync(join(DIR, rel), "utf8")); }

function checkSnapshot(name, actual) {
  const path = join(DIR, "snapshots", name);
  if (UPDATE || !existsSync(path)) {
    writeFileSync(path, actual);
    console.log(`SNAPSHOT (re)written: ${name} (${Buffer.byteLength(actual, "utf8")} bytes)`);
    passed++;
    return;
  }
  const expected = readFileSync(path, "utf8");
  ok(`snapshot ${name}`, expected === actual,
    expected === actual ? "" : `expected ${expected.length} chars, got ${actual.length} chars`);
}

for (const site of SITES) {
  const fx = loadJson(`fixtures/${site}.json`);
  console.log(`\n== golden site: ${site} (${fx.site.title}) ==`);

  // 1. Contract validation.
  const m = validateManifest(fx.manifest);
  ok(`${site}: manifest valid`, m.errors.length === 0, m.errors.join("; "));
  const t = validateTheme(fx.theme);
  ok(`${site}: theme valid`, t.errors.length === 0, t.errors.join("; "));
  for (const doc of fx.documents) {
    const d = validateDocument(doc);
    ok(`${site}: document ${doc.slug} valid`, d.errors.length === 0, d.errors.join("; "));
  }
  // 1b. P2 — first-party plugin manifests (02-plugin-manifest.md).
  // Validated once, here, for all eight shipped plugins.
  if (site === SITES[0]) {
    for (const slug of ["writer", "edu", "market", "socio", "seo", "membership", "analytics", "newsletter", "forms", "events", "polls", "ads"]) {
      const plugDir = join(DIR, "..", "..", "plugins", slug);
      const manifest = JSON.parse(readFileSync(join(plugDir, "wordless.json"), "utf8"));
      const tplDir = join(plugDir, "templates");
      const tplFiles = existsSync(tplDir) ? readdirSync(tplDir) : [];
      const p = validatePluginManifest(manifest, tplFiles);
      ok(`plugin ${slug}: manifest valid`, p.errors.length === 0, p.errors.join("; "));
    }

    // 1c. Layouts (05 §3, §10) — the shipped default theme declares
    // the kernel-default layout set in its `wordless.layouts`, the
    // region set satisfies 03 §4, and every layout's regions appear
    // in canonical diagram order (header, hero, content, sidebar,
    // after-content, footer), which is the order the public page
    // renders them (diagram.rs). The Rust crate tests cover the
    // resolver + CSS; this pins the shipped theme file.
    const defaultTheme = JSON.parse(readFileSync(join(DIR, "..", "..", "themes", "wordless-default", "theme.json"), "utf8"));
    const wl = defaultTheme.wordless || {};
    const dl = validateLayoutSet(wl.layouts || [], "themes/wordless-default/theme.json");
    ok("default theme: layouts valid", dl.errors.length === 0, dl.errors.join("; "));
    const dSlugs = (wl.layouts || []).map((l) => l.slug).sort().join(",");
    ok("default theme: declares the 6 kernel layouts + 4 plugin layouts", dSlugs === "blog-home,course,exam,landing,not-found,page,product,profile,search,single-post", dSlugs);
    ok("default theme: regions declare header + footer",
      Boolean(wl.regions && wl.regions.header && wl.regions.footer), JSON.stringify(Object.keys(wl.regions || {})));
    // 1d. Advanced Toggles (06 §1, §9) — the catalogue fixture is
    // well-formed, and every toggle id in it is named in the contract
    // catalogue table, so a toggle added to code without a contract
    // row (or vice versa) fails here. The Rust test
    // registry_matches_golden_fixture pins fixture ↔ registry.
    const togglesFx = loadJson("fixtures/toggles.json");
    const tg = validateToggles(togglesFx);
    ok("toggles: fixture valid", tg.errors.length === 0, tg.errors.join("; "));
    const contract = readFileSync(join(DIR, "..", "..", "docs", "v3", "06-toggles-contract.md"), "utf8");
    const unnamed = togglesFx.toggles.map((t) => t.id).filter((id) => !contract.includes(`\`${id}\``));
    ok("toggles: every fixture id is in the contract catalogue", unnamed.length === 0, unnamed.join(", "));

    const ORDER = ["header", "hero", "content", "sidebar-left", "sidebar", "sidebar-right", "after-content", "footer"];
    const orderBad = (wl.layouts || []).filter((l) => {
      const idx = l.regions.map((r) => ORDER.indexOf(r === "sidebar" ? "sidebar" : r));
      return idx.some((v, i) => i > 0 && v < idx[i - 1]);
    }).map((l) => l.slug);
    ok("default theme: layout regions in diagram order", orderBad.length === 0, orderBad.join(","));

    // 1e. Shipped theme set (03-theme-contract.md §5) — every theme
    // in themes/ is a complete package: 7 core + 8 plugin templates,
    // header/footer parts, the 13-setting customizer schema, layouts
    // covering single + page + home, suite slots that name templates
    // the theme actually ships, and CSS with no gradient/glass/glow
    // or heavy weights. The Rust crate wordless-themes pins the same
    // rules; this pins the shipped files on disk.
    const SHIPPED_THEMES = ["blank-canvas", "campus", "community", "journal", "portfolio", "storefront", "wordless-default"];
    const headerHtmlByTheme = new Map();
    const CORE_TEMPLATES = ["home", "single", "page", "archive", "search", "404", "index"];
    const PLUGIN_TEMPLATES = ["product", "course", "exam", "profile", "membership", "newsletter", "form", "event"];
    const CUSTOMIZER_TYPES = {
      accent_color: "color", primary_color: "color", surface_color: "color", ink_color: "color",
      headline_font: "font", body_font: "font",
      header_layout: "select", footer_columns: "select", sidebar_position: "select",
      show_search: "boolean", show_tagline: "boolean",
      content_width: "range", section_spacing: "range",
    };
    const SELECT_OPTIONS = {
      header_layout: ["inline", "centred", "stacked"],
      footer_columns: ["1", "2", "3", "4"],
      sidebar_position: ["right", "left", "none"],
    };
    for (const slug of SHIPPED_THEMES) {
      const dir = join(DIR, "..", "..", "themes", slug);
      const theme = JSON.parse(readFileSync(join(dir, "theme.json"), "utf8"));
      const wl = theme.wordless || {};
      const css = readFileSync(join(dir, "style.css"), "utf8");
      const tag = `theme ${slug}`;
      // Customizer schema (03 §5.1): exact 13 keys, valid types/defaults.
      const cust = wl.customizer || [];
      const custBad = [];
      if (cust.length !== 13) custBad.push(`expected 13 settings, got ${cust.length}`);
      for (const s of cust) {
        if (CUSTOMIZER_TYPES[s.key] !== s.type) custBad.push(`${s.key}: type ${s.type}`);
        if (s.type === "color" && !/^#[0-9A-Fa-f]{6}$/.test(s.default || "")) custBad.push(`${s.key}: colour default`);
        if (s.type === "select" && !(SELECT_OPTIONS[s.key] || []).includes(s.default)) custBad.push(`${s.key}: select default ${s.default}`);
        if (s.type === "boolean" && typeof s.default !== "boolean") custBad.push(`${s.key}: boolean default`);
        if (s.type === "range" && (typeof s.default !== "number" || s.default < s.min || s.default > s.max)) custBad.push(`${s.key}: range default`);
        if (s.type === "font" && typeof s.default !== "string") custBad.push(`${s.key}: font default`);
      }
      ok(`${tag}: customizer schema (13 settings)`, custBad.length === 0, custBad.join("; "));
      // Regions: header + footer required; sidebar may be null (explicit
      // no-sidebar declaration, 03 §4); only the four known names.
      const regions = wl.regions || {};
      ok(`${tag}: regions header + footer`,
        Boolean(regions.header && Array.isArray(regions.header.areas) && regions.header.areas.length > 0)
        && Boolean(regions.footer && Array.isArray(regions.footer.areas) && regions.footer.areas.length > 0),
        JSON.stringify(regions));
      ok(`${tag}: regions only known names`,
        Object.keys(regions).every((r) => ["header", "footer", "sidebar", "after-content"].includes(r)),
        Object.keys(regions).join(","));
      // Layouts valid and covering single + page + home kinds.
      const ll = validateLayoutSet(wl.layouts || [], `themes/${slug}/theme.json`);
      ok(`${tag}: layouts valid`, ll.errors.length === 0, ll.errors.join("; "));
      const kinds = new Set((wl.layouts || []).flatMap((l) => l.kinds || []));
      ok(`${tag}: layouts cover single + page + home`, ["single", "page", "home"].every((k) => kinds.has(k)), [...kinds].join(","));
      // Templates: all 7 core + 8 plugin files shipped; home/archive
      // carry a query loop; header/footer parts present.
      const tplMissing = [...CORE_TEMPLATES, ...PLUGIN_TEMPLATES].filter((n) => !existsSync(join(dir, "templates", `${n}.html`)));
      ok(`${tag}: ships all 15 templates`, tplMissing.length === 0, tplMissing.join(","));
      const homeTpl = readFileSync(join(dir, "templates", "home.html"), "utf8");
      const archTpl = readFileSync(join(dir, "templates", "archive.html"), "utf8");
      ok(`${tag}: home + archive have a query loop`, homeTpl.includes("wp:query") && archTpl.includes("wp:query"));
      ok(`${tag}: header + footer parts`, existsSync(join(dir, "parts", "header.html")) && existsSync(join(dir, "parts", "footer.html")));
      // Post design (de-genericise, 2026-12-05): the single post
      // carries the full editorial furniture — meta line, author
      // box, share links, related posts, next/prev navigation and
      // the comments section in place — and the landing template
      // exists so pages are not all the same card stack.
      const singleTpl = readFileSync(join(dir, "templates", "single.html"), "utf8");
      const pageTpl = readFileSync(join(dir, "templates", "page.html"), "utf8");
      const missingFurniture = ["wp:post-meta", "wp:post-author", "wp:post-share", "wp:post-related", "wp:post-navigation", "wp:post-comments"]
        .filter((b) => !singleTpl.includes(b));
      ok(`${tag}: single has editorial furniture`, missingFurniture.length === 0, missingFurniture.join(", "));
      ok(`${tag}: ships page-landing template`, existsSync(join(dir, "templates", "page-landing.html")));
      ok(`${tag}: page differs from single`, pageTpl !== singleTpl);
      // The post body has a real measure class in CSS, not the dead
      // .wp-block-post-content selector the renderer never emits.
      ok(`${tag}: css styles .wl-post-body`, css.includes(".wl-post-body") && !css.includes(".wp-block-post-content"));
      headerHtmlByTheme.set(slug, readFileSync(join(dir, "parts", "header.html"), "utf8"));
      // CSS quality bar (01 §6): no gradient/glass/glow, no 800/900.
      // A focus ring (`box-shadow: 0 0 0 3px …`) is not glow: glow is
      // a blurred shadow (`0 0 <blur>px` with a non-zero blur).
      ok(`${tag}: css has no gradient/glass/glow/heavy weight`,
        !/linear-gradient|radial-gradient|backdrop-filter|box-shadow:\s*0\s+0\s+[1-9][0-9]*px|font-weight:\s*(800|900)/i.test(css));
      // Suite slots name templates the theme ships.
      const suites = wl.suites || {};
      const suiteBad = [];
      for (const [suite, slot] of Object.entries(suites)) {
        if (!["edu", "market", "socio"].includes(suite)) suiteBad.push(`unknown suite ${suite}`);
        for (const tpl of slot.templates || []) if (!existsSync(join(dir, "templates", tpl))) suiteBad.push(`${suite}: missing ${tpl}`);
      }
      ok(`${tag}: suite slots reference shipped templates`, Object.keys(suites).length === 3 && suiteBad.length === 0, suiteBad.join("; "));
      // Customizer → settings mapping (the Rust apply_schema_setting
      // mapping): content width, section gap and footer columns in
      // settings must equal the schema defaults.
      const byKey = Object.fromEntries(cust.map((s) => [s.key, s.default]));
      const custom = theme.settings?.custom || {};
      ok(`${tag}: settings match customizer defaults`,
        theme.settings?.layout?.contentSize === `${byKey.content_width}px`
        && custom["section-gap"] === `${byKey.section_spacing}px`
        && custom["footer-columns"] === Number(byKey.footer_columns),
        `contentSize=${theme.settings?.layout?.contentSize} section-gap=${custom["section-gap"]} footer-columns=${custom["footer-columns"]}`);
      // No filler / AI-voice copy anywhere in the theme files.
      const themeCopy = JSON.stringify(theme) + css;
      const copyHit = ["lorem", "Lorem", "Coming soon", "delve", "seamless", "cutting-edge", "unlock the power of"].filter((s) => themeCopy.includes(s));
      ok(`${tag}: no filler/AI-voice copy`, copyHit.length === 0, copyHit.join(", "));
      // Snapshot: deterministic theme card for the set.
      checkSnapshot(`theme-${slug}.json`, JSON.stringify({
        slug,
        version: theme.version,
        layouts: (wl.layouts || []).map((l) => l.slug).sort(),
        regions,
        customizer: Object.fromEntries(cust.map((s) => [s.key, s.default])),
        contentSize: theme.settings?.layout?.contentSize,
        suites: Object.fromEntries(Object.entries(suites).map(([k, v]) => [k, v.templates])),
      }, null, 2) + "\n");
    }
    // Headers are designed per theme, not assembled from one shared
    // part: no two shipped themes may ship a byte-identical header.
    const headerSet = new Set(headerHtmlByTheme.values());
    ok("themes: headers differ across themes", headerSet.size === SHIPPED_THEMES.length,
      `${headerSet.size} distinct headers for ${SHIPPED_THEMES.length} themes`);
  }

  // 2. Render pages + API envelope + canonical document; snapshot them.
  const home = renderPage(fx, "home");
  checkSnapshot(`${site}-home.html`, home);
  const post = renderPage(fx, "post");
  checkSnapshot(`${site}-post.html`, post);
  const plugin = renderPage(fx, "plugin");
  checkSnapshot(`${site}-plugin.html`, plugin);
  const api = JSON.stringify(fx.apiEnvelope, null, 2) + "\n";
  checkSnapshot(`${site}-api.json`, api);
  const docJson = JSON.stringify(fx.documents[0], null, 2) + "\n";
  checkSnapshot(`${site}-document.json`, docJson);

  // 2b. Suite frontends: one golden site per suite frontend. Each
  // page in `frontendPages` renders through renderSuitePage and is
  // snapshotted; its route must live under its own plugin namespace
  // (Edu: /school/*, Market: /shop/*, Socio: /members, /groups,
  // /activity, /socio/*) plus the shared /login; the rendered page
  // must link to itself and must not carry any other suite's route.
  const SUITE_PREFIXES = {
    school: ["/school"],
    shop: ["/shop"],
    community: ["/members", "/groups", "/activity", "/socio"],
  };
  const OTHER_SUITE_ROUTES = ["/school", "/shop", "/members", "/groups", "/activity", "/socio"];
  for (const page of fx.frontendPages || []) {
    const html = renderSuitePage(fx, page);
    checkSnapshot(`${site}-frontend-${page.key}.html`, html);
    const own = (SUITE_PREFIXES[site] || [])
      .some((p) => page.route === p || page.route.startsWith(`${p}/`));
    ok(`${site}: frontend page ${page.key} route is in its own namespace`, own, page.route);
    ok(`${site}: frontend page ${page.key} links to itself`, html.includes(`href="${page.route}"`), page.route);
    const foreign = OTHER_SUITE_ROUTES
      .filter((r) => !(SUITE_PREFIXES[site] || []).some((p) => r === p || r.startsWith(`${p}/`)))
      .filter((r) => html.toLowerCase().includes(r));
    ok(`${site}: frontend page ${page.key} carries no other suite's routes`, foreign.length === 0, foreign.join(", "));
    ok(`${site}: frontend page ${page.key} has a viewport meta (mobile-first)`,
      html.includes('<meta name="viewport" content="width=device-width, initial-scale=1">'));
  }

  // 3. Determinism: render twice, bytes must be identical.
  ok(`${site}: render deterministic`, renderPage(fx, "home") === home && renderPage(fx, "post") === post);

  // 4. Export-mappability: every block in every document has a defined
  // .docx/PDF mapping (04-document-model.md §4). No block type may be
  // silently dropped by an export. `raw` is in the set because its
  // mapping IS defined: omitted, and listed in the export notice (§4).
  // `poll` is in the set because its mapping is defined too: the
  // placeholder renders as the question line in an export.
  const exportable = new Set(["paragraph", "heading", "image", "gallery", "table", "embed", "quote", "list", "code", "poll", "raw"]);
  const bad = fx.documents.flatMap((d) => d.blocks.filter((b) => !exportable.has(b.type)).map((b) => b.id));
  ok(`${site}: all blocks export-mappable`, bad.length === 0, bad.join(", "));
  // 4b. P2 — `raw` renders as nothing: its stored HTML must not appear
  // in any rendered page (04 §2.2).
  const rawHtml = fx.documents.flatMap((d) => d.blocks.filter((b) => b.type === "raw").map((b) => b.attrs.html));
  const rawLeak = rawHtml.filter((h) => (home + post + plugin).includes(h));
  ok(`${site}: raw blocks render as nothing`, rawLeak.length === 0, `leaked: ${rawLeak.join(", ")}`);

  // 5. Budgets on fixture data (budgets.mjs).
  const b = checkBudgets(fx, { home, post, plugin });
  for (const r of b) {
    if (r.informational) { console.log(`INFO ${site}: budget ${r.name} — ${r.detail}`); continue; }
    ok(`${site}: budget ${r.name}`, r.pass, r.detail);
  }

  // 6. Inactive-plugin cost: zero. The blog fixture activates Writer +
  // Themes only; its rendered pages must contain no Edu/Market/Socio
  // asset, class, route or API string.
  if (site === "blog") {
    const joined = home + post + plugin;
    const leak = ["edu", "market", "socio", "wl_edu", "wl_woo", "/school", "/shop", "/members",
      "/school/dashboard", "/shop/category", "/shop/account", "/shop/vendor",
      "/socio/friends", "/socio/messages", "/socio/notifications", "/members/me"]
      .filter((s) => joined.toLowerCase().includes(s));
    ok("blog: inactive plugins ship zero code", leak.length === 0, `leaked: ${leak.join(", ")}`);
  }

  // 7. Anti-AI-look rules (01-design-tokens.md §6, checkable subset).
  const css = fx.theme.css;
  ok(`${site}: no gradients/glass/glow in theme css`,
    !/linear-gradient|radial-gradient|backdrop-filter|box-shadow:\s*0 0/i.test(css));
  const forbiddenCopy = ["lorem", "Lorem", "Coming soon", "Welcome to your dashboard", "delve", "seamless", "cutting-edge", "unlock the power of"];
  const copy = JSON.stringify(fx);
  const hit = forbiddenCopy.filter((s) => copy.includes(s));
  ok(`${site}: no filler/AI-voice copy`, hit.length === 0, `found: ${hit.join(", ")}`);

  // 8. Nigerian formats where money/dates appear (01-design-tokens.md §7).
  const moneyBad = (copy.match(/₦[\d,]*\.\d{2}(?!\d)/g) || []).length; // kobo only when genuine — fixtures use whole naira
  ok(`${site}: money in whole naira unless kobo genuine`, moneyBad === 0 || fx.site.allowsKobo === true, `${moneyBad} kobo amounts`);
  const usDate = (copy.match(/\b\d{2}\/\d{2}\/\d{4}\b/g) || []).length;
  ok(`${site}: no MM/DD/YYYY dates in UI copy`, usDate === 0, `${usDate} found`);
}

// 9. Mail templates (Package B, docs/v3/02-plugin-manifest.md §11):
// the 27 shared templates, ids + variables, matching the Rust
// service (which asserts the same fixture in its own tests).
const mailFixture = loadJson("fixtures/mail-templates.json");
const mt = validateMailTemplates(mailFixture);
ok("mail: 27 shared templates valid", mt.errors.length === 0, mt.errors.join("; "));
for (const site of ["school", "shop"]) {
  const fx = loadJson(`fixtures/${site}.json`);
  const declared = fx.manifest.mailTemplates || [];
  ok(`${site}: manifest declares its mail templates`, declared.length > 0);
  ok(`${site}: every declared mail template exists`,
    declared.every((t) => mailFixture.templates.some((x) => x.id === t)));
}
// 9b. New-plugins builder #1: newsletter / forms / events manifests
// declare exactly the mail templates they send (contract §11.3).
for (const [slug, expected] of [
  ["newsletter", ["newsletter.confirm-subscription", "newsletter.welcome", "newsletter.campaign"]],
  ["forms", ["forms.notification"]],
  ["events", ["events.booking-confirmation", "events.reminder"]],
]) {
  const m = JSON.parse(readFileSync(join(DIR, "..", "..", "plugins", slug, "wordless.json"), "utf8"));
  ok(`${slug}: manifest declares its mail templates`,
    JSON.stringify([...m.mailTemplates].sort()) === JSON.stringify([...expected].sort()),
    `got ${JSON.stringify(m.mailTemplates)}`);
  ok(`${slug}: mail.send capability declared`, (m.capabilities || []).includes("mail.send"));
}

// 9c. New-plugins builder #2: the Membership manifest declares
// exactly the mail templates it sends (contract §11.3).
for (const [slug, expected] of [
  ["membership", ["membership.welcome", "membership.payment-received", "membership.subscription-ended"]],
]) {
  const m = JSON.parse(readFileSync(join(DIR, "..", "..", "plugins", slug, "wordless.json"), "utf8"));
  ok(`${slug}: manifest declares its mail templates`,
    JSON.stringify([...m.mailTemplates].sort()) === JSON.stringify([...expected].sort()),
    `got ${JSON.stringify(m.mailTemplates)}`);
  ok(`${slug}: mail.send capability declared`, (m.capabilities || []).includes("mail.send"));
}

// 10. Builder widgets (P11 expansion): the builder-widgets
// fixture exercises every new widget through the real Rust renderer
// (the Rust test `golden_builder_widgets_fixture_renders` proves it
// renders); this harness proves the fixture only uses widget types
// the palette offers and the renderer supports, and only settings
// keys the palette declares — so a widget added to the fixture
// without a palette entry, or a setting without a schema, fails here.
{
  const fx = loadJson("fixtures/builder-widgets.json");
  const paletteRs = readFileSync(join(DIR, "..", "..", "crates", "wordless-builder", "src", "palette.rs"), "utf8");
  const elementorRs = readFileSync(join(DIR, "..", "..", "crates", "wordless-elementor", "src", "lib.rs"), "utf8");
  // Core widget types + their declared field keys, parsed from palette.rs.
  const coreSection = paletteRs.slice(paletteRs.indexOf("pub const CORE_WIDGETS"), paletteRs.indexOf("pub const ELEMENT_ITEMS"));
  const paletteWidgets = new Map();
  for (const block of coreSection.split("PaletteItem {").slice(1)) {
    const type = block.match(/widget_type: "([^"]+)"/)?.[1];
    if (!type) continue;
    const keys = new Set([...block.matchAll(/f\(\s*"([^"]+)"/g)].map((m) => m[1].split(".")[0]));
    paletteWidgets.set(type, keys);
  }
  const supported = [...elementorRs.match(/SUPPORTED_ELEMENTOR_WIDGETS: &\[&str\] = &\[([\s\S]*?)\];/)[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  // Shared style/responsive keys every widget may carry.
  for (const keys of paletteWidgets.values()) { keys.add("style"); keys.add("responsive"); }
  // Walk the fixture layout.
  const seenTypes = new Set();
  const bad = [];
  const walk = (nodes) => {
    for (const node of nodes) {
      if (node.elType === "widget") {
        seenTypes.add(node.widgetType);
        const keys = paletteWidgets.get(node.widgetType);
        if (!keys) { bad.push(`${node.widgetType}: not in palette`); continue; }
        if (!supported.includes(node.widgetType)) bad.push(`${node.widgetType}: not rendered`);
        for (const key of Object.keys(node.settings ?? {})) {
          if (!keys.has(key)) bad.push(`${node.widgetType}: undeclared setting ${key}`);
        }
      }
      if (node.elements) walk(node.elements);
    }
  };
  walk(fx.layout);
  ok("builder-widgets: every fixture widget is offered by the palette and rendered", bad.length === 0, bad.join("; "));
  const NEW_WIDGETS = ["icon-box", "accordion", "toggle", "testimonial", "counter", "social-icons", "icon", "image-gallery", "image-carousel", "star-rating", "html", "call-to-action", "form", "posts", "slides", "price-table", "countdown", "menu-anchor", "poll", "ad"];
  const missingNew = NEW_WIDGETS.filter((t) => !seenTypes.has(t));
  ok("builder-widgets: fixture exercises every new widget", missingNew.length === 0, `missing: ${missingNew.join(", ")}`);
  ok("builder-widgets: fixture has a container", JSON.stringify(fx.layout).includes('"elType":"container"'));
  ok("builder-widgets: fixture has a styled widget", JSON.stringify(fx.layout).includes('"style":'));
  checkSnapshot("builder-widgets.json", JSON.stringify(fx, null, 2) + "\n");
}

// 11. Ads (docs/v3/10-ads-contract.md): the ads fixture pins the
// settings, the units, the Blogger AdSense mapping and the exact
// slot HTML. This harness proves the fixture is well-formed, that
// the Blogger samples map per the §8 rules (format + section maps),
// and that the expected slot HTML honours the render contract
// (labelled, reserved space, right client/slot, no <script>). The
// Rust tests in wordless-ads prove the real renderer emits exactly
// that HTML and maps those gadgets — this pins the fixture itself.
{
  const fx = loadJson("fixtures/ads.json");
  const placements = new Set(["header", "in-content", "sidebar", "footer", "in-feed", "sticky", "floating"]);
  const networks = new Set(["adsense", "medianet", "ezoic", "adsterra", "propeller", "generic", "house"]);
  const formats = new Set(["responsive", "in-article", "in-feed", "fixed"]);
  const badUnits = fx.units.filter((u) =>
    !placements.has(u.placement) || !networks.has(u.network) || !formats.has(u.format)
    || (u.network === "adsense" && !/^\d+$/.test(u.slot)));
  ok("ads: units use known placements, networks and formats", badUnits.length === 0,
    badUnits.map((u) => u.name).join(", "));
  ok("ads: every placement is covered by at least one unit",
    [...placements].every((p) => fx.units.some((u) => u.placement === p)));
  ok("ads: publisher id is ca-pub- + 16 digits",
    /^ca-pub-\d{16}$/.test(fx.settings.adsense_publisher_id));
  ok("ads: consent mode is a known mode",
    ["off", "banner", "strict"].includes(fx.settings.consent_mode));
  ok("ads: in-content and in-feed defaults are sane",
    fx.settings.default_in_content_after >= 1 && fx.settings.default_in_feed_every >= 1);
  // §8 format map, reimplemented here so the fixture cannot drift
  // from the contract it documents.
  const formatMap = (f) => {
    if (f === "in-article") return { format: "in-article", width: null, height: null };
    if (f === "in-feed") return { format: "in-feed", width: null, height: null };
    if (f === "rectangle") return { format: "fixed", width: 336, height: 280 };
    if (f === "horizontal") return { format: "fixed", width: 728, height: 90 };
    if (f === "vertical") return { format: "fixed", width: 300, height: 600 };
    return { format: "responsive", width: null, height: null };
  };
  const sectionMap = (s) => {
    const lower = String(s).toLowerCase();
    if (lower === "header" || lower.startsWith("header-")) return "header";
    if (lower === "sidebar" || lower.startsWith("sidebar-")) return "sidebar";
    if (lower === "footer" || lower.startsWith("footer-")) return "footer";
    return "in-content";
  };
  const setting = (xml, name) => {
    const m = xml.match(new RegExp(`<b:widget-setting name='${name}'>([^<]*)</b:widget-setting>`));
    return m ? m[1] : "";
  };
  for (const sample of fx.blogger) {
    const got = {
      slot: setting(sample.xml, "adSlot"),
      ...formatMap(setting(sample.xml, "adFormat")),
      placement: sectionMap(sample.section),
    };
    const want = sample.expected;
    const match = got.slot === want.slot && got.format === want.format
      && got.width === want.width && got.height === want.height && got.placement === want.placement;
    ok(`ads: blogger gadget (${sample.section}) maps per §8`, match,
      `got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
    ok(`ads: blogger gadget (${sample.section}) keeps the publisher id`,
      setting(sample.xml, "adClient") === fx.settings.adsense_publisher_id);
  }
  // The rendered-slot contract, on the fixture's expected HTML.
  const slot = fx.expectedSlotHtml;
  ok("ads: slot is labelled Advertisement", slot.includes("Advertisement"));
  ok("ads: slot carries the publisher id and the unit slot",
    slot.includes(`data-ad-client="${fx.settings.adsense_publisher_id}"`)
    && slot.includes(`data-ad-slot="${fx.units[0].slot}"`));
  ok("ads: slot reserves space (min-height)", /min-height:\d+px/.test(slot));
  ok("ads: slot emits no script tag", !slot.includes("<script"));
  ok("ads: slot is responsive display (auto + full-width)",
    slot.includes('data-ad-format="auto"') && slot.includes('data-full-width-responsive="true"'));
  checkSnapshot("ads.json", JSON.stringify(fx, null, 2) + "\n");
}

console.log(`\n${passed} passed, ${failed} failed (${SITES.length} golden sites)`);
if (failures.length) { console.log("Failures:"); for (const f of failures) console.log(`  - ${f}`); }
if (failed > 0) process.exit(1);
