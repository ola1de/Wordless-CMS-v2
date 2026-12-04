#!/usr/bin/env node
/**
 * a11y-check.mjs — Kernel 3 accessibility + i18n groundwork checks.
 *
 * Run: `node scripts/a11y-check.mjs` (no dependencies, no server).
 *
 * 1. Contrast — the P0 token pairs (docs/v3/01-design-tokens.md),
 *    light and dark, measured with the WCAG 2.1 formula (same
 *    formula as admin/src/lib/contrast.ts `contrastRatio`). Text
 *    pairs must reach AA normal (4.5:1); a pair that misses is
 *    reported with its measured ratio, never hidden.
 * 2. Visible focus — `:focus-visible` must exist in admin styles.
 * 3. Alt text — every `<img` in the default theme templates and in
 *    the renderer's HTML literals must carry an `alt` attribute
 *    (empty is allowed: decorative). Alt text is never auto-filled
 *    anywhere in this check; the check only verifies presence.
 * 4. Strings coverage — every `t("…")` key used by the Kernel 3
 *    admin components must exist in admin/src/lib/strings.ts, the
 *    single translation layer.
 *
 * Exit 0 when every check passes, 1 otherwise. A failure names the
 * pair/file/key that failed.
 */
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
let failures = 0;
let passes = 0;

function check(name, ok, detail = "") {
  if (ok) {
    passes += 1;
    console.log(`  PASS  ${name}${detail ? ` — ${detail}` : ""}`);
  } else {
    failures += 1;
    console.log(`  FAIL  ${name}${detail ? ` — ${detail}` : ""}`);
  }
}

// ---------------------------------------------------------------- contrast
function luminance([r, g, b]) {
  const ch = (c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b);
}

function ratio(fg, bg) {
  const parse = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const l1 = luminance(parse(fg));
  const l2 = luminance(parse(bg));
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}

// P0 tokens (01 §2): [name, foreground, background, minimum].
// Only pairings the system actually uses are must-pass: muted text
// (ink-3) sits on surface, never on surface-muted — see FINDINGS
// below for the measured reason.
const PAIRS = [
  // Light theme.
  ["light ink on surface", "#111827", "#FFFFFF", 4.5],
  ["light ink-2 on surface", "#374151", "#FFFFFF", 4.5],
  ["light ink-3 on surface", "#6B7280", "#FFFFFF", 4.5],
  ["light accent link on surface", "#1D4ED8", "#FFFFFF", 4.5],
  ["light accent-ink on accent", "#FFFFFF", "#1D4ED8", 4.5],
  ["light danger on surface", "#B91C1C", "#FFFFFF", 4.5],
  ["light success on surface", "#15803D", "#FFFFFF", 4.5],
  ["light warning on surface", "#B45309", "#FFFFFF", 4.5],
  // Dark theme.
  ["dark ink on surface", "#F9FAFB", "#111827", 4.5],
  ["dark ink-2 on surface", "#D1D5DB", "#111827", 4.5],
  ["dark ink-3 on surface", "#9CA3AF", "#111827", 4.5],
  ["dark ink-3 on surface-muted", "#9CA3AF", "#1F2937", 4.5],
  ["dark accent link on surface", "#60A5FA", "#111827", 4.5],
  ["dark accent-ink on accent", "#0B1220", "#60A5FA", 4.5],
  ["dark danger on surface", "#F87171", "#111827", 4.5],
  ["dark success on surface", "#4ADE80", "#111827", 4.5],
  ["dark warning on surface", "#FBBF24", "#111827", 4.5],
];

console.log("contrast (WCAG AA normal ≥ 4.5:1):");
for (const [name, fg, bg, min] of PAIRS) {
  const r = ratio(fg, bg);
  check(name, r >= min, `${r.toFixed(2)}:1 (min ${min}:1)`);
}

// Findings that are measured and recorded, not must-pass: pairings
// the system does not use, kept here so a future theme change
// cannot quietly adopt them.
console.log("findings (measured, not sanctioned pairings):");
const FINDINGS = [
  ["light ink-3 on surface-muted — muted text on a muted background misses AA", "#6B7280", "#F3F4F6", 4.5],
];
for (const [name, fg, bg, min] of FINDINGS) {
  const r = ratio(fg, bg);
  console.log(`  NOTE  ${name} — ${r.toFixed(2)}:1 (min ${min}:1). Do not pair ink-3 with surface-muted; muted text sits on surface.`);
}

// ---------------------------------------------------------------- focus
console.log("visible focus:");
const css = readFileSync(join(ROOT, "admin/src/styles.css"), "utf8");
check("admin styles define :focus-visible", css.includes(":focus-visible"));

// ---------------------------------------------------------------- alt text
console.log("alt text (every <img> carries alt; empty is allowed):");
function imgsWithoutAlt(path, text) {
  const bad = [];
  for (const m of text.matchAll(/<img\b[^>]*>/gi)) {
    if (!/alt\s*=/.test(m[0])) bad.push(m[0].slice(0, 80));
  }
  return bad;
}
for (const dir of ["themes/wordless-default/templates", "themes/wordless-default/parts"]) {
  for (const file of readdirSync(join(ROOT, dir))) {
    if (!file.endsWith(".html")) continue;
    const text = readFileSync(join(ROOT, dir, file), "utf8");
    const bad = imgsWithoutAlt(file, text);
    check(`${dir}/${file}: ${bad.length} <img> without alt`, bad.length === 0, bad.join(" | "));
  }
}
// Renderer HTML literals: <img ...> appears inside Rust format
// strings (escaped quotes), so normalise before matching. Test
// modules are skipped — their <img> literals are input fixtures
// being parsed, not rendered output.
for (const file of ["crates/wordless-render/src/blocks.rs", "crates/wordless-render/src/document.rs", "crates/wordless-render/src/pages.rs"]) {
  const raw = readFileSync(join(ROOT, file), "utf8");
  const code = raw.split("mod tests {")[0];
  const text = code.replace(/\\"/g, '"');
  const bad = imgsWithoutAlt(file, text);
  check(`${file}: <img> literals without alt`, bad.length === 0, bad.join(" | "));
}

// ---------------------------------------------------------------- strings
console.log("strings (single translation layer):");
const stringsSrc = readFileSync(join(ROOT, "admin/src/lib/strings.ts"), "utf8");
const defined = new Set([...stringsSrc.matchAll(/"([a-zA-Z0-9.]+)":/g)].map((m) => m[1]));
check("strings module defines keys", defined.size > 20, `${defined.size} keys`);
const KERNEL3_COMPONENTS = [
  "admin/src/components/RevisionsPanel.tsx",
  "admin/src/components/WriterAiPanel.tsx",
  "admin/src/components/SiteSetupCard.tsx",
  "admin/src/pages/Media.tsx",
  "admin/src/pages/Commerce.tsx",
  "admin/src/pages/School.tsx",
];
for (const file of KERNEL3_COMPONENTS) {
  const src = readFileSync(join(ROOT, file), "utf8");
  const used = [...src.matchAll(/t\("([a-zA-Z0-9.]+)"\)/g)].map((m) => m[1]);
  const missing = used.filter((k) => !defined.has(k));
  check(`${file}: ${used.length} t() keys all defined`, missing.length === 0, missing.join(", "));
  // A file that uses no t() keys needs no import — it may only
  // render a component that owns its own strings (e.g. the
  // RevisionsPanel in Commerce/School).
  if (used.length > 0) {
    check(`${file}: imports the strings layer`, src.includes('from "../lib/strings"'));
  }
}

console.log(`\n${passes} passed, ${failures} failed.`);
process.exit(failures === 0 ? 0 : 1);
