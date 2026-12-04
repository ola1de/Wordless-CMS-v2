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
import { renderPage, renderDocumentHtml } from "./render.mjs";
import { checkBudgets } from "./budgets.mjs";

const DIR = dirname(fileURLToPath(import.meta.url));
const UPDATE = process.env.UPDATE_SNAPSHOTS === "1";
const SITES = ["blog", "school", "shop", "portfolio"];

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
  // Validated once, here, for all seven shipped plugins.
  if (site === SITES[0]) {
    for (const slug of ["writer", "edu", "market", "socio", "seo", "membership", "analytics", "newsletter", "forms", "events"]) {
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
    ok("default theme: declares the 6 kernel layouts", dSlugs === "blog-home,landing,not-found,page,search,single-post", dSlugs);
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

  // 3. Determinism: render twice, bytes must be identical.
  ok(`${site}: render deterministic`, renderPage(fx, "home") === home && renderPage(fx, "post") === post);

  // 4. Export-mappability: every block in every document has a defined
  // .docx/PDF mapping (04-document-model.md §4). No block type may be
  // silently dropped by an export. `raw` is in the set because its
  // mapping IS defined: omitted, and listed in the export notice (§4).
  const exportable = new Set(["paragraph", "heading", "image", "gallery", "table", "embed", "quote", "list", "code", "raw"]);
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
    const leak = ["edu", "market", "socio", "wl_edu", "wl_woo", "/school", "/shop", "/members"]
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

console.log(`\n${passed} passed, ${failed} failed (${SITES.length} golden sites)`);
if (failures.length) { console.log("Failures:"); for (const f of failures) console.log(`  - ${f}`); }
if (failed > 0) process.exit(1);
