// Generates tests/golden/fixtures/{blog,school,shop,portfolio}.json.
// Deterministic: run it again and the files are byte-identical.
// The token set is shared (01-design-tokens.md §2-§4); each site differs
// in theme, active plugins, documents and copy. Re-run after editing:
//   node tests/golden/gen-fixtures.mjs
import { writeFileSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const DIR = join(dirname(fileURLToPath(import.meta.url)), "fixtures");

const TOKENS = {
  "--wl-color-accent": { light: "#1D4ED8", dark: "#60A5FA" },
  "--wl-color-accent-ink": { light: "#FFFFFF", dark: "#0B1220" },
  "--wl-color-accent-soft": { light: "#DBEAFE", dark: "#1E3A5F" },
  "--wl-color-surface": { light: "#FFFFFF", dark: "#111827" },
  "--wl-color-surface-muted": { light: "#F3F4F6", dark: "#1F2937" },
  "--wl-color-page": { light: "#F9FAFB", dark: "#0B1220" },
  "--wl-color-ink": { light: "#111827", dark: "#F9FAFB" },
  "--wl-color-ink-2": { light: "#374151", dark: "#D1D5DB" },
  "--wl-color-ink-3": { light: "#6B7280", dark: "#9CA3AF" },
  "--wl-color-border": { light: "#D1D5DB", dark: "#374151" },
  "--wl-color-danger": { light: "#B91C1C", dark: "#F87171" },
  "--wl-color-danger-soft": { light: "#FEE2E2", dark: "#450A0A" },
  "--wl-color-success": { light: "#15803D", dark: "#4ADE80" },
  "--wl-color-warning": { light: "#B45309", dark: "#FBBF24" },
  "--wl-text-display": "32px", "--wl-text-title": "24px", "--wl-text-heading": "20px",
  "--wl-text-body": "16px", "--wl-text-small": "14px", "--wl-text-caption": "12px",
  "--wl-space-1": "4px", "--wl-space-2": "8px", "--wl-space-3": "12px",
  "--wl-space-4": "16px", "--wl-space-6": "24px", "--wl-space-8": "32px",
  "--wl-space-12": "48px",
  "--wl-radius-sm": "4px", "--wl-radius-md": "8px", "--wl-radius-lg": "12px",
  "--wl-radius-full": "999px",
  "--wl-shadow-sm": "0 1px 2px rgba(17,24,39,0.08)",
  "--wl-shadow-md": "0 4px 12px rgba(17,24,39,0.12)",
  "--wl-shadow-none": "none",
};

const CSS = [
  "body { background: var(--wl-color-page); color: var(--wl-color-ink);",
  "  font-family: -apple-system, \"Segoe UI\", Roboto, Arial, sans-serif;",
  "  font-size: var(--wl-text-body); line-height: 1.6; margin: 0; }",
  "header, footer { background: var(--wl-color-surface);",
  "  border-bottom: 1px solid var(--wl-color-border); padding: var(--wl-space-4); }",
  "footer { border-bottom: 0; border-top: 1px solid var(--wl-color-border); }",
  "main { max-width: 720px; margin: 0 auto; padding: var(--wl-space-6); }",
  "h1 { font-size: var(--wl-text-display); line-height: 1.2; }",
  "h2 { font-size: var(--wl-text-title); line-height: 1.25; }",
  "h3 { font-size: var(--wl-text-heading); line-height: 1.3; }",
  "a { color: var(--wl-color-accent); }",
  "blockquote { border-left: 3px solid var(--wl-color-accent);",
  "  padding-left: var(--wl-space-4); margin-left: 0; }",
  "table { width: 100%; border-collapse: collapse; }",
  "td, th { border: 1px solid var(--wl-color-border);",
  "  padding: var(--wl-space-2); text-align: left; }",
  "pre { background: var(--wl-color-surface-muted);",
  "  padding: var(--wl-space-3); border-radius: var(--wl-radius-md);",
  "  overflow-x: auto; }",
  "figure { margin: var(--wl-space-6) 0; }",
  "img { max-width: 100%; border-radius: var(--wl-radius-md); }",
].join("\n");

// Dashboard first load, transferred (gzip), measured 2026-12-04:
// admin/dist index.html 411 B, JS 144,801 B gz, CSS 9,659 B gz;
// uncompressed JS 505,430 B, CSS 45,229 B.
const DASHBOARD = {
  dashboardGzip: { html: 411, js: 144801, css: 9659, htmlRaw: 411, jsRaw: 505430, cssRaw: 45229 },
};

const CORE_TEMPLATES = ["home", "single", "page", "archive", "search", "404", "index"];

function theme(slug, version, templates, customizer) {
  return {
    slug, version, kind: "block",
    tokens: TOKENS, templates,
    regions: {
      header: { widgets: true, areas: ["logo", "menu", "search"] },
      footer: { widgets: true, areas: ["menu", "copyright"] },
      sidebar: { widgets: true, areas: ["widgets"], templates: ["single", "page"] },
      "after-content": { widgets: true, areas: ["share", "related"] },
    },
    customizer, css: CSS,
  };
}

function writerManifest() {
  return {
    slug: "writer", name: "Writer Studio", version: "3.0.0", author: "Wordless",
    description: "The word-processor writer: ribbon, page canvas, autosave, exports.",
    requiredKernel: "^3.0.0", contractVersion: "3.0.0",
    capabilities: ["posts.read", "posts.write.draft", "media.read", "hooks.register"],
    tables: [], routes: [
      { method: "GET", path: "/api/writer/documents", handler: "listDocuments", auth: "edit_posts" },
    ],
    menu: [{ label: "Write", path: "/admin/#/writer/new", section: "Content", capability: "edit_posts", icon: "edit" }],
    templates: [], scheduledJobs: [], migrations: [], networkHosts: [],
  };
}

const blog = {
  site: { title: "The Lagos Notebook", description: "Notes on building things in Lagos.", year: 2026 },
  theme: theme("journal", "3.0.0", CORE_TEMPLATES, [
    { key: "headline_font", type: "select", label: "Headline font", default: "serif", section: "Typography", options: ["serif", "sans"] },
    { key: "show_author", type: "boolean", label: "Show author byline", default: true, section: "Posts" },
  ]),
  manifest: writerManifest(),
  assets: { jsBytes: 0, images: [{ key: "lagos-street.jpg", bytes: 48000 }], ...DASHBOARD },
  documents: [
    {
      slug: "why-i-keep-a-notebook", title: "Why I keep a notebook", version: 3,
      blocks: [
        { id: "b01", type: "heading", attrs: { level: 1 }, content: "Why I keep a notebook" },
        { id: "b02", type: "paragraph", attrs: {}, content: "I started this notebook on 12 Dec 2026, on a bus from Ikeja to Yaba. *Paper* is slow, and slow is the point." },
        { id: "b03", type: "paragraph", attrs: {}, content: "Three rules I follow, and nothing else:" },
        { id: "b04", type: "list", attrs: { ordered: false, items: ["Write the date first", "One idea per page", "Review it on Sunday"] }, content: "" },
        { id: "b05", type: "quote", attrs: { cite: "My grandmother" }, content: "What you write down, you remember twice." },
        { id: "b06", type: "image", attrs: { mediaId: 42, alt: "A busy Lagos street at dusk", size: "large", align: "center", link: null }, content: "Allen Avenue, Ikeja, at dusk." },
        // P2: a v2 widget block preserved verbatim at the cutover as a
        // `raw` block (04 §2.2). Renders as nothing, never dropped.
        { id: "b07", type: "raw", attrs: { html: "<div class=\"v2-widget\">Old sidebar widget</div>" }, content: "" },
      ],
    },
    {
      slug: "a-short-post-about-code", title: "A short post about code", version: 3,
      blocks: [
        { id: "c01", type: "heading", attrs: { level: 1 }, content: "A short post about code" },
        { id: "c02", type: "paragraph", attrs: {}, content: "The smallest program I trust is one I can read in full. Here it is:" },
        { id: "c03", type: "code", attrs: { language: "rust" }, content: "fn main() {\n    println!(\"hello\");\n}" },
        { id: "c04", type: "paragraph", attrs: {}, content: "Read the [Wordless docs](/docs) before you change it." },
      ],
    },
  ],
  apiEnvelope: { ok: true, data: { slug: "why-i-keep-a-notebook", title: "Why I keep a notebook", status: "publish", type: "post", categories: ["Notes"], tags: ["lagos", "writing"] }, error: null },
};

const school = {
  site: { title: "Faith and Love College", description: "Admissions, classes, results and fees for Faith and Love College, Ode-Ekiti.", year: 2026 },
  theme: theme("campus", "3.0.0", [...CORE_TEMPLATES, "course", "exam", "profile"], [
    { key: "notice_board", type: "boolean", label: "Show notice board on home page", default: true, section: "School" },
    { key: "accent", type: "color", label: "School colour", default: "#1D4ED8", section: "Colours" },
  ]),
  manifest: {
    slug: "edu", name: "Edu School Portal", version: "3.0.0", author: "Wordless",
    description: "Admissions, classes, results, fees and CBT exams for a school.",
    requiredKernel: "^3.0.0", contractVersion: "3.0.0",
    capabilities: ["posts.read", "posts.write.draft", "media.read", "users.read", "hooks.register", "mail.send"],
    tables: [
      { name: "wl_edu_students", purpose: "Student records for one school site" },
      { name: "wl_edu_fees", purpose: "Fee schedules per class and term" },
      { name: "wl_edu_payments", purpose: "Fee payments with server-side verification" },
    ],
    routes: [
      { method: "GET", path: "/api/edu/students", handler: "listStudents", auth: "edit_posts" },
      { method: "POST", path: "/api/edu/admissions", handler: "submitAdmission", auth: "public" },
    ],
    menu: [{ label: "Students", path: "/admin/#/edu/students", section: "School", capability: "edit_posts", icon: "users" }],
    templates: ["course", "exam", "profile"], scheduledJobs: [],
    // P2 fix: the committed fixtures declared these mail templates and
    // run.mjs §9 requires them; the generator must emit them, not rely
    // on a hand edit after generation.
    mailTemplates: ["edu.admission-letter", "edu.exam-invite", "edu.result-released", "edu.fee-receipt", "edu.attendance-notice"],
    migrations: [{ version: "3.0.0", sql: "CREATE TABLE IF NOT EXISTS wl_edu_students (id INTEGER PRIMARY KEY, site_id INTEGER NOT NULL DEFAULT 1, full_name TEXT NOT NULL);" }],
    networkHosts: [],
  },
  assets: { jsBytes: 0, images: [{ key: "school-gate.jpg", bytes: 60000 }], ...DASHBOARD },
  documents: [
    {
      slug: "admissions-open-2027", title: "Admissions open for 2027", version: 3,
      blocks: [
        { id: "s01", type: "heading", attrs: { level: 1 }, content: "Admissions open for 2027" },
        { id: "s02", type: "paragraph", attrs: {}, content: "Applications for JSS 1 and SSS 1 close on 18 Dec 2026. Bring your birth certificate and last term result." },
        { id: "s03", type: "table", attrs: { hasHeader: true, rows: [["Class", "First term fee"], ["JSS 1", "₦25,000"], ["JSS 2", "₦22,500"], ["SSS 1", "₦28,000"]] }, content: "" },
        { id: "s04", type: "paragraph", attrs: {}, content: "Fees are payable at the bursary or by transfer. Call the school office on 0803 123 4567 with questions." },
      ],
    },
    {
      slug: "mathematics-jss1", title: "Mathematics — JSS 1", version: 3,
      blocks: [
        { id: "t01", type: "heading", attrs: { level: 1 }, content: "Mathematics — JSS 1" },
        { id: "t02", type: "paragraph", attrs: {}, content: "This course covers numbers, fractions and basic algebra for the first term." },
        { id: "t03", type: "embed", attrs: { provider: "youtube", url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ" }, content: "" },
        { id: "t04", type: "list", attrs: { ordered: true, items: ["Whole numbers", "Fractions", "Introduction to algebra"] }, content: "" },
      ],
    },
  ],
  pluginPage: { title: "Mathematics — JSS 1", body: "Course page for JSS 1 Mathematics. 3 subjects in this class, first term starts 12 Jan 2027." },
  apiEnvelope: { ok: true, data: { slug: "admissions-open-2027", title: "Admissions open for 2027", status: "publish", type: "post" }, error: null },
};

const shop = {
  site: { title: "Ado Market Store", description: "Grains, garri and provisions from Ado-Ekiti, delivered.", year: 2026 },
  theme: theme("storefront", "3.0.0", [...CORE_TEMPLATES, "product"], [
    { key: "show_prices", type: "boolean", label: "Show prices on the shop list", default: true, section: "Shop" },
  ]),
  manifest: {
    slug: "market", name: "Market Store", version: "3.0.0", author: "Wordless",
    description: "Products, cart, checkout, orders and coupons.",
    requiredKernel: "^3.0.0", contractVersion: "3.0.0",
    capabilities: ["posts.read", "media.read", "hooks.register", "mail.send"],
    tables: [
      { name: "wl_products", purpose: "Products with integer minor-unit prices (grandfathered v2 table)" },
      { name: "wl_orders", purpose: "Orders pending to fulfilled (grandfathered v2 table)" },
    ],
    routes: [
      { method: "GET", path: "/api/market/products", handler: "listProducts", auth: "public" },
      { method: "POST", path: "/api/market/checkout", handler: "checkout", auth: "public" },
    ],
    menu: [{ label: "Products", path: "/admin/#/market/products", section: "Store", capability: "edit_posts", icon: "bag" }],
    templates: ["product"], scheduledJobs: [], migrations: [], networkHosts: [],
    // P2 fix: same as school above — the committed fixtures declared
    // these and run.mjs §9 requires them.
    mailTemplates: ["market.order-confirmation", "market.payment-received", "market.shipping", "market.refund"],
  },
  assets: { jsBytes: 0, images: [{ key: "garri.jpg", bytes: 85000 }], ...DASHBOARD },
  documents: [
    {
      slug: "garri-ijebu-5kg", title: "Garri Ijebu — 5 kg bag", version: 3,
      blocks: [
        { id: "p01", type: "heading", attrs: { level: 1 }, content: "Garri Ijebu — 5 kg bag" },
        { id: "p02", type: "paragraph", attrs: {}, content: "Crunchy white garri, sieved twice. Price: ₦12,500 per 5 kg bag. Delivery in Ado-Ekiti is ₦1,500." },
        { id: "p03", type: "gallery", attrs: { mediaIds: [51, 52], columns: 2 }, content: "" },
        { id: "p04", type: "table", attrs: { hasHeader: true, rows: [["Size", "Price"], ["2 kg", "₦5,200"], ["5 kg", "₦12,500"], ["10 kg", "₦24,000"]] }, content: "" },
      ],
    },
    {
      slug: "how-delivery-works", title: "How delivery works", version: 3,
      blocks: [
        { id: "q01", type: "heading", attrs: { level: 1 }, content: "How delivery works" },
        { id: "q02", type: "paragraph", attrs: {}, content: "Order before 9:30 am and your bag leaves the same day. Pay on delivery or by transfer." },
      ],
    },
  ],
  pluginPage: { title: "Garri Ijebu — 5 kg bag", body: "In stock. ₦12,500. 3 bags sold this week." },
  apiEnvelope: { ok: true, data: { slug: "garri-ijebu-5kg", title: "Garri Ijebu — 5 kg bag", priceMinor: 1250000, currency: "NGN", stock: 14 }, error: null },
};

const portfolio = {
  site: { title: "Olawande — Photography", description: "Portraits and street photography from Ekiti and Lagos.", year: 2026 },
  theme: theme("blank-canvas", "3.0.0", CORE_TEMPLATES, []),
  manifest: writerManifest(),
  assets: { jsBytes: 0, images: [{ key: "portrait-1.jpg", bytes: 95000 }], ...DASHBOARD },
  documents: [
    {
      slug: "street-portraits", title: "Street portraits", version: 3,
      blocks: [
        { id: "r01", type: "heading", attrs: { level: 1 }, content: "Street portraits" },
        { id: "r02", type: "paragraph", attrs: {}, content: "Faces from Oja Oba, Ado-Ekiti, taken between 9:00 am and 12:00 pm on market days." },
        { id: "r03", type: "gallery", attrs: { mediaIds: [61, 62, 63], columns: 3 }, content: "" },
        { id: "r04", type: "image", attrs: { mediaId: 64, alt: "A trader arranging yams at her stall", size: "large", align: "center", link: null }, content: "Yam seller, Oja Oba." },
      ],
    },
    {
      slug: "about", title: "About", version: 3,
      blocks: [
        { id: "r05", type: "heading", attrs: { level: 1 }, content: "About" },
        { id: "r06", type: "paragraph", attrs: {}, content: "I photograph people at work. Contact me on 0803 123 4567." },
      ],
    },
  ],
  apiEnvelope: { ok: true, data: { slug: "street-portraits", title: "Street portraits", status: "publish", type: "page" }, error: null },
};

for (const [name, fx] of [["blog", blog], ["school", school], ["shop", shop], ["portfolio", portfolio]]) {
  writeFileSync(join(DIR, `${name}.json`), JSON.stringify(fx, null, 2) + "\n");
  console.log(`wrote ${name}.json`);
}
