// Validators implementing the P0 contracts (docs/v3/02, 03, 04) in
// executable form. Pure functions, no I/O. Each returns { errors: string[] }.
// These are the same rules the Rust kernel must enforce at the API boundary
// in P1/P2; the golden harness runs them against fixtures so a contract
// violation in a fixture fails the release here, first.

const RESERVED_SLUGS = ["admin", "api", "shop", "school", "members", "groups",
  "activity", "builder", "search", "feed", "sitemap", "robots.txt", "login",
  "wp-admin", "wp-json", "favicon.ico", "settings", "themes", "plugins",
  "media", "users"];
const CAPABILITIES = ["options.read", "options.write", "hooks.register",
  "posts.read", "posts.write.draft", "media.read", "theme.enqueue",
  "users.read", "users.write", "network.declared", "mail.send", "log"];
const PLUGIN_TEMPLATES = ["product", "course", "exam", "profile", "newsletter", "form", "event"];
const CORE_TEMPLATES = ["home", "single", "page", "archive", "search", "404", "index"];

export function validateManifest(m) {
  const e = [];
  if (!m || typeof m !== "object") return { errors: ["manifest is not an object"] };
  if (typeof m.slug !== "string" || !/^[a-z0-9][a-z0-9-]{0,62}$/.test(m.slug))
    e.push("manifest_bad_slug: slug must match ^[a-z0-9][a-z0-9-]{0,62}$");
  if (RESERVED_SLUGS.includes(m.slug)) e.push(`manifest_bad_slug: "${m.slug}" is reserved`);
  if (typeof m.name !== "string" || m.name.trim().length < 1 || m.name.length > 80)
    e.push("manifest_bad_name");
  if (typeof m.version !== "string" || !/^\d+\.\d+\.\d+$/.test(m.version))
    e.push("manifest_bad_version: must be MAJOR.MINOR.PATCH");
  if (typeof m.author !== "string" || m.author.trim().length < 1 || m.author.length > 120)
    e.push("manifest_bad_author");
  if (typeof m.description !== "string" || m.description.length < 1 || m.description.length > 400)
    e.push("manifest_bad_description");
  if (m.contractVersion !== "3.0.0") e.push("manifest_bad_contract: contractVersion must be 3.0.0");
  if (typeof m.requiredKernel !== "string" ||
      !/^(\^|~)?\d+\.\d+\.\d+$/.test(m.requiredKernel) &&
      !/^>=\d+\.\d+\.\d+ <\d+\.\d+\.\d+$/.test(m.requiredKernel))
    e.push("manifest_bad_kernel_range");
  if (!Array.isArray(m.capabilities) || m.capabilities.length === 0)
    e.push("manifest_bad_capability: capabilities must be a non-empty array");
  else {
    for (const c of m.capabilities) {
      if (!CAPABILITIES.includes(c)) e.push(`manifest_bad_capability: unknown id "${c}"`);
      if (c === "log") e.push('manifest_bad_capability: "log" is always implied and must not be listed');
    }
    if (new Set(m.capabilities).size !== m.capabilities.length)
      e.push("manifest_bad_capability: duplicate capability");
  }
  if (Array.isArray(m.tables)) {
    // Grandfathered v2 tables keep their names (02-plugin-manifest.md §3.1);
    // new tables must be wl_<slug>_*.
    const GRANDFATHERED = ["wl_products", "wl_orders", "wl_order_items", "wl_carts",
      "wl_courses", "wl_lessons", "wl_enrolments", "wl_lesson_progress",
      "wl_question_banks", "wl_questions", "wl_exams", "wl_exam_attempts",
      "wl_exam_answers", "wl_results", "wl_certificates",
      "wl_social_profiles", "wl_friendships", "wl_activity_items", "wl_activity_likes",
      "wl_groups", "wl_group_members", "wl_message_threads", "wl_thread_participants",
      "wl_messages", "wl_notifications",
      "wl_woo_products", "wl_woo_variations", "wl_woo_attributes", "wl_woo_coupons",
      "wl_woo_tax_rates", "wl_woo_shipping_zones", "wl_woo_shipping_methods",
      "wl_woo_customers", "wl_woo_product_terms"];
    for (const t of m.tables) {
      if (!GRANDFATHERED.includes(t.name) && !/^wl_[a-z0-9]+_[a-z0-9_]{1,40}$/.test(t.name || ""))
        e.push(`manifest_bad_table: "${t.name}" must be wl_<slug>_* (or a grandfathered v2 table)`);
      if (typeof t.purpose !== "string" || t.purpose.length < 1 || t.purpose.length > 140)
        e.push(`manifest_bad_table: "${t.name}" purpose must be 1-140 chars`);
    }
  } else e.push("manifest_bad_table: tables must be an array");
  if (Array.isArray(m.routes)) {
    for (const r of m.routes) {
      if (!["GET", "POST", "PUT", "PATCH", "DELETE"].includes(r.method))
        e.push(`manifest_bad_route: bad method "${r.method}"`);
      if (typeof r.path !== "string" || (!r.path.startsWith(`/api/${m.slug}/`) && !r.path.startsWith(`/${m.slug}/`)))
        e.push(`manifest_bad_route: path "${r.path}" must start with /api/${m.slug}/ or /${m.slug}/`);
      if (typeof r.handler !== "string" || !/^[A-Za-z0-9_]{1,80}$/.test(r.handler))
        e.push(`manifest_bad_route: bad handler "${r.handler}"`);
    }
  } else e.push("manifest_bad_route: routes must be an array");
  if (Array.isArray(m.scheduledJobs) && m.scheduledJobs.length > 0)
    e.push("manifest_cron_budget_exhausted: scheduledJobs must be [] — account is at 5/5 free cron triggers");
  if (Array.isArray(m.templates)) {
    for (const t of m.templates)
      if (!PLUGIN_TEMPLATES.includes(t)) e.push(`manifest_bad_template: "${t}" is not a plugin template`);
  }
  if (Array.isArray(m.migrations)) {
    let prev = "";
    for (const mg of m.migrations) {
      if (!/^\d+\.\d+\.\d+$/.test(mg.version || "")) e.push(`migration_bad_version: "${mg.version}"`);
      if (prev && mg.version <= prev) e.push(`migration_version_reused: "${mg.version}" not greater than "${prev}"`);
      prev = mg.version;
      if (/DROP|TRUNCATE/i.test(mg.sql || "")) e.push(`migration_forbidden_statement in ${mg.version}`);
    }
  }
  if (Array.isArray(m.networkHosts)) {
    for (const h of m.networkHosts)
      if (h === "*" || h.includes("/") || h.includes(":")) e.push(`manifest_bad_host: "${h}"`);
  }
  // Mail (Package B, docs/v3/02-plugin-manifest.md §11): mailTemplates
  // list only templates that exist in the kernel list, each starting
  // with this plugin's slug; declaring any requires mail.send.
  if (m.mailTemplates !== undefined) {
    if (!Array.isArray(m.mailTemplates)) {
      e.push("manifest_bad_mail_template: mailTemplates must be an array");
    } else {
      if (m.mailTemplates.length > 0 && !m.capabilities.includes("mail.send"))
        e.push("manifest_bad_mail_template: mailTemplates requires the mail.send capability");
      for (const t of m.mailTemplates) {
        if (typeof t !== "string" || !t.startsWith(`${m.slug}.`))
          e.push(`manifest_bad_mail_template: "${t}" must start with "${m.slug}."`);
        else if (!MAIL_TEMPLATE_IDS.includes(t))
          e.push(`manifest_bad_mail_template: unknown template "${t}"`);
      }
      if (new Set(m.mailTemplates).size !== m.mailTemplates.length)
        e.push("manifest_bad_mail_template: duplicate template");
    }
  }
  return { errors: e };
}

// The 27 kernel mail templates (docs/v3/02-plugin-manifest.md §11.2;
// canonical list: tests/golden/fixtures/mail-templates.json).
export const MAIL_TEMPLATE_IDS = [
  "core.password-reset", "core.new-user", "core.comment-notification",
  "edu.admission-letter", "edu.exam-invite", "edu.result-released",
  "edu.fee-receipt", "edu.attendance-notice",
  "market.order-confirmation", "market.payment-received",
  "market.shipping", "market.refund",
  "socio.welcome", "socio.friend-request", "socio.new-message",
  "socio.comment-reply", "socio.group-invite",
  "newsletter.confirm-subscription", "newsletter.welcome",
  "newsletter.campaign",
  "forms.notification",
  "events.booking-confirmation", "events.reminder",
  "membership.welcome", "membership.payment-received",
  "membership.subscription-ended",
  "core.notification-digest",
];

export function validateMailTemplates(fixture) {
  const e = [];
  if (!fixture || !Array.isArray(fixture.templates)) {
    return { errors: ["mail-templates fixture must have a templates array"] };
  }
  const ids = fixture.templates.map((t) => t.id);
  if (ids.length !== 27) e.push(`mail templates: expected 27, got ${ids.length}`);
  for (const id of MAIL_TEMPLATE_IDS)
    if (!ids.includes(id)) e.push(`mail templates: missing "${id}"`);
  for (const id of ids)
    if (!MAIL_TEMPLATE_IDS.includes(id)) e.push(`mail templates: unknown "${id}"`);
  if (new Set(ids).size !== ids.length) e.push("mail templates: duplicate id");
  for (const t of fixture.templates) {
    if (!Array.isArray(t.variables) || t.variables.length === 0)
      e.push(`mail templates: "${t.id}" must list its variables`);
    if (t.variables.includes("site_name") || t.variables.includes("site_url"))
      e.push(`mail templates: "${t.id}" must not list the always-available site_name/site_url`);
    const plugin = t.id.split(".")[0];
    if (t.plugin !== plugin) e.push(`mail templates: "${t.id}" plugin must be "${plugin}"`);
  }
  return { errors: e };
}

const TOKEN_NAMES = ["--wl-color-accent", "--wl-color-accent-ink", "--wl-color-accent-soft",
  "--wl-color-surface", "--wl-color-surface-muted", "--wl-color-page", "--wl-color-ink",
  "--wl-color-ink-2", "--wl-color-ink-3", "--wl-color-border", "--wl-color-danger",
  "--wl-color-danger-soft", "--wl-color-success", "--wl-color-warning",
  "--wl-text-display", "--wl-text-title", "--wl-text-heading", "--wl-text-body",
  "--wl-text-small", "--wl-text-caption",
  "--wl-space-1", "--wl-space-2", "--wl-space-3", "--wl-space-4", "--wl-space-6",
  "--wl-space-8", "--wl-space-12",
  "--wl-radius-sm", "--wl-radius-md", "--wl-radius-lg", "--wl-radius-full",
  "--wl-shadow-sm", "--wl-shadow-md", "--wl-shadow-none"];

export function validateTheme(t) {
  const e = [];
  if (!t || typeof t !== "object") return { errors: ["theme is not an object"] };
  if (typeof t.slug !== "string" || !/^[a-z0-9][a-z0-9-]{0,62}$/.test(t.slug))
    e.push("theme_bad_slug");
  if (typeof t.version !== "string" || !/^\d+\.\d+\.\d+$/.test(t.version))
    e.push("theme_bad_version");
  // Tokens: every token in 01-design-tokens.md must be present, with
  // light + dark values for every colour token.
  const tokens = t.tokens || {};
  for (const name of TOKEN_NAMES)
    if (!(name in tokens)) e.push(`theme_tokens_missing: ${name}`);
  for (const [name, v] of Object.entries(tokens)) {
    if (name.startsWith("--wl-color-") && (typeof v !== "object" || !v.light || !v.dark))
      e.push(`theme_tokens_dark_missing: ${name} needs light and dark values`);
  }
  if (!/^#[0-9A-Fa-f]{6}$/.test((tokens["--wl-color-accent"] || {}).light || ""))
    e.push("theme_token_invalid: --wl-color-accent.light must be #RRGGBB");
  // Templates: all core templates required.
  const templates = t.templates || [];
  for (const name of CORE_TEMPLATES)
    if (!templates.includes(name)) e.push(`theme_template_missing: ${name}`);
  // Regions: header + footer required; only the four known names.
  const regions = t.regions || {};
  if (!regions.header) e.push("theme_regions_missing: header");
  if (!regions.footer) e.push("theme_regions_missing: footer");
  for (const name of Object.keys(regions))
    if (!["header", "footer", "sidebar", "after-content"].includes(name))
      e.push(`theme_region_unknown: ${name}`);
  // Customizer: must be declared (possibly empty), every setting typed.
  if (!Array.isArray(t.customizer)) e.push("theme_customizer_missing: customizer must be an array (possibly [])");
  else {
    const keys = new Set();
    for (const s of t.customizer) {
      if (!/^[a-z][a-z0-9_]{0,39}$/.test(s.key || "")) e.push(`theme_customizer_bad_key: "${s.key}"`);
      if (keys.has(s.key)) e.push(`theme_customizer_duplicate_key: "${s.key}"`);
      keys.add(s.key);
      if (["logo", "siteTitle", "tagline"].includes(s.key)) e.push(`theme_customizer_reserved_key: "${s.key}"`);
      if (!["color", "font", "image", "text", "boolean", "select", "number", "range"].includes(s.type))
        e.push(`theme_customizer_bad_type: "${s.type}"`);
      if (!("default" in s)) e.push(`theme_customizer_no_default: "${s.key}"`);
      if (s.type === "color" && typeof s.default === "string" && !/^#[0-9A-Fa-f]{6}$/.test(s.default))
        e.push(`theme_customizer_bad_default: "${s.key}" colour must be #RRGGBB`);
    }
  }
  // Layouts (05 §3): when declared, each layout must satisfy the
  // contract — closed region set, exactly one content, header +
  // footer, known kinds, P0 breakpoints. Absent layouts are fine
  // (kernel defaults apply).
  if (Array.isArray(t.layouts)) {
    const l = validateLayoutSet(t.layouts, `theme ${t.slug}`);
    for (const err of l.errors) e.push(err);
  }
  // No gradients / glass / glow in the theme CSS.
  if (/linear-gradient|radial-gradient|backdrop-filter/i.test(t.css || ""))
    e.push("theme_css_forbidden: gradient or glassmorphism in theme css");
  return { errors: e };
}

/** Layout set validation (05 §3.1). Shared by themes and plugin
 *  manifests: `layouts` is an array of §3-shaped layout objects. */
const LAYOUT_KINDS = ["home", "single", "page", "archive", "search", "404", "product", "course", "exam", "profile", "landing"];
const LAYOUT_REGIONS = ["header", "hero", "content", "sidebar-left", "sidebar-right", "sidebar", "after-content", "footer"];

export function validateLayoutSet(layouts, origin) {
  const e = [];
  if (!Array.isArray(layouts)) return { errors: [`layout_not_array: ${origin}`] };
  const seen = new Set();
  for (const l of layouts) {
    const tag = `layout "${l.slug || "?"}" in ${origin}`;
    if (typeof l.slug !== "string" || !/^[a-z0-9][a-z0-9-]{0,62}$/.test(l.slug)) { e.push(`layout_bad_slug: ${tag}`); continue; }
    if (l.slug === "default") e.push(`layout_reserved_slug: ${tag}`);
    if (seen.has(l.slug)) e.push(`layout_duplicate_slug: ${tag}`);
    seen.add(l.slug);
    if (typeof l.name !== "string" || !l.name.trim() || l.name.length > 60) e.push(`layout_bad_name: ${tag}`);
    if (!Array.isArray(l.kinds) || l.kinds.length === 0) e.push(`layout_no_kinds: ${tag}`);
    else for (const k of l.kinds) if (!LAYOUT_KINDS.includes(k)) e.push(`layout_bad_kind: ${tag} kind "${k}"`);
    if (l.template !== undefined && l.template !== null &&
        (typeof l.template !== "string" || !l.template.endsWith(".html") || l.template.includes("/")))
      e.push(`layout_bad_template: ${tag}`);
    if (!Array.isArray(l.regions) || l.regions.length === 0) { e.push(`layout_regions_missing: ${tag}`); continue; }
    for (const r of l.regions) if (!LAYOUT_REGIONS.includes(r)) e.push(`layout_region_unknown: ${tag} region "${r}"`);
    const content = l.regions.filter((r) => r === "content").length;
    if (content !== 1) e.push(`layout_no_content: ${tag} must declare exactly one "content" region`);
    if (!l.regions.includes("header") || !l.regions.includes("footer")) e.push(`layout_regions_missing: ${tag} needs header and footer`);
    if (l.grid !== undefined) {
      if (l.grid.columns !== undefined && (l.grid.columns < 1 || l.grid.columns > 12)) e.push(`layout_bad_columns: ${tag}`);
      for (const key of ["gap", "maxWidth", "wideMaxWidth"]) {
        if (l.grid[key] !== undefined && !/^(0|\d+(\.\d+)?(px|rem|em|%|vw|ch))$/.test(l.grid[key])) e.push(`layout_bad_grid_${key}: ${tag}`);
      }
    }
    if (l.breakpoints !== undefined) {
      if (l.breakpoints.phone !== undefined && l.breakpoints.phone !== 0) e.push(`layout_bad_phone_breakpoint: ${tag} (phone-first: must be 0)`);
      if (l.breakpoints.tablet !== undefined && l.breakpoints.tablet !== 640) e.push(`layout_breakpoint_mismatch: ${tag} tablet ${l.breakpoints.tablet} (expected 640)`);
      if (l.breakpoints.desktop !== undefined && l.breakpoints.desktop !== 1024) e.push(`layout_breakpoint_mismatch: ${tag} desktop ${l.breakpoints.desktop} (expected 1024)`);
    }
    if (l.width !== undefined && !["narrow", "wide", "full"].includes(l.width)) e.push(`layout_bad_width: ${tag}`);
  }
  return { errors: e };
}

const BLOCK_TYPES = ["paragraph", "heading", "image", "gallery", "table", "embed", "quote", "list", "code", "poll", "raw"];

export function validateDocument(doc) {
  const e = [];
  if (!doc || typeof doc !== "object") return { errors: ["document is not an object"] };
  if (doc.version !== 3) e.push(`document_version_unknown: version must be 3, got ${doc.version}`);
  if (!Array.isArray(doc.blocks)) return { errors: ["document blocks must be an array"] };
  if (doc.blocks.length > 10000) e.push("document_too_large: more than 10000 blocks");
  const ids = new Set();
  let h1 = 0;
  for (const b of doc.blocks) {
    if (typeof b.id !== "string" || !/^[A-Za-z0-9_-]{1,40}$/.test(b.id))
      e.push(`block_bad_id: "${b.id}"`);
    if (ids.has(b.id)) e.push(`document_duplicate_block_id: "${b.id}"`);
    ids.add(b.id);
    if (!BLOCK_TYPES.includes(b.type)) { e.push(`block_unknown_type: "${b.type}" (${b.id})`); continue; }
    if (typeof b.attrs !== "object" || b.attrs === null) e.push(`block_bad_attrs: ${b.id}`);
    if (typeof b.content !== "string") e.push(`block_bad_content: ${b.id}`);
    if (b.content && b.content.length > 100000) e.push(`document_too_large: block ${b.id}`);
    const known = { paragraph: ["align"], heading: ["level"], image: ["mediaId", "alt", "size", "align", "link", "decorative"],
      gallery: ["mediaIds", "columns"], table: ["hasHeader", "rows"], embed: ["provider", "url"],
      quote: ["cite"], list: ["ordered", "items"], code: ["language"], poll: ["pollId"], raw: ["html"] };
    for (const k of Object.keys(b.attrs || {}))
      if (!known[b.type].includes(k)) e.push(`block_unknown_field: ${b.id}.${k}`);
    if (b.type === "heading") {
      if (b.attrs.level === 1) { h1++; if (h1 > 1) e.push(`block_second_h1: ${b.id}`); }
      if (![1, 2, 3].includes(b.attrs.level)) e.push(`block_bad_level: ${b.id}`);
      if (!b.content.trim()) e.push(`block_empty_heading: ${b.id}`);
      if (/\*[^*]+\*/.test(b.content) || /_[^_]+_/.test(b.content)) e.push(`block_heading_no_inline: ${b.id}`);
      if (b.content.length > 200) e.push(`block_heading_too_long: ${b.id}`);
    }
    if (b.type === "image") {
      if (!Number.isInteger(b.attrs.mediaId)) e.push(`block_image_unknown_media: ${b.id}`);
      if (b.attrs.alt === "" && b.attrs.decorative !== true) e.push(`block_image_alt_missing: ${b.id}`);
      if (b.attrs.size && !["thumbnail", "medium", "large", "full"].includes(b.attrs.size)) e.push(`block_bad_size: ${b.id}`);
      if (b.content && b.content.length > 200) e.push(`block_caption_too_long: ${b.id}`);
    }
    if (b.type === "gallery") {
      if (!Array.isArray(b.attrs.mediaIds) || b.attrs.mediaIds.length < 2) e.push(`block_gallery_min_two: ${b.id}`);
      if (Array.isArray(b.attrs.mediaIds) && new Set(b.attrs.mediaIds).size !== b.attrs.mediaIds.length)
        e.push(`block_gallery_duplicate: ${b.id}`);
      if (b.content !== "") e.push(`block_gallery_no_content: ${b.id}`);
    }
    if (b.type === "table") {
      const rows = b.attrs.rows;
      if (!Array.isArray(rows) || rows.length < 1 || rows.length > 200) e.push(`block_table_bad_rows: ${b.id}`);
      else if (!rows.every((r) => Array.isArray(r) && r.length === rows[0].length && r.length >= 1 && r.length <= 12))
        e.push(`block_table_ragged: ${b.id}`);
      if (b.content !== "") e.push(`block_table_no_content: ${b.id}`);
    }
    if (b.type === "embed") {
      if (!["youtube", "vimeo", "dailymotion"].includes(b.attrs.provider)) e.push(`block_embed_provider: ${b.id}`);
      if (typeof b.attrs.url !== "string" || !/^https:\/\//.test(b.attrs.url)) e.push(`block_embed_url: ${b.id}`);
    }
    if (b.type === "quote" && (b.content.length < 1 || b.content.length > 5000)) e.push(`block_quote_length: ${b.id}`);
    if (b.type === "poll") {
      if (!Number.isInteger(b.attrs.pollId) || b.attrs.pollId <= 0) e.push(`block_poll_bad_id: ${b.id}`);
      if (b.content !== "") e.push(`block_poll_no_content: ${b.id}`);
    }
    if (b.type === "list") {
      if (!Array.isArray(b.attrs.items) || b.attrs.items.length < 1 || b.attrs.items.length > 500) e.push(`block_list_bad_items: ${b.id}`);
      if (b.content !== "") e.push(`block_list_no_content: ${b.id}`);
    }
    if (b.type === "code" && b.content.length > 50000) e.push(`block_code_too_long: ${b.id}`);
    // P2 (04 §2.2 "raw"): preservation block only. HTML in attrs.html,
    // content must be "", never created by the editor.
    if (b.type === "raw") {
      if (typeof b.attrs.html !== "string") e.push(`block_raw_no_html: ${b.id}`);
      else if (b.attrs.html.length > 100000) e.push(`document_too_large: raw block ${b.id}`);
      if (b.content !== "") e.push(`block_raw_no_content: ${b.id}`);
    }
    if (/(javascript|data):/i.test(b.content || "")) e.push(`block_link_forbidden_scheme: ${b.id}`);
  }
  return { errors: e };
}

// P2 — first-party plugin manifest validation (02-plugin-manifest.md).
// Structural mirror of the strict Rust validator in
// crates/wordless-extensions/src/manifest.rs; that validator is the
// authority, this one keeps the golden harness honest about the five
// shipped manifests in plugins/*/wordless.json.
// `templateFiles` is the list of file names present in the plugin's
// templates/ directory ("" when the plugin has no templates).
const PLUGIN_CAPABILITIES = ["options.read", "options.write", "hooks.register", "posts.read", "posts.write.draft", "media.read", "theme.enqueue", "users.read", "users.write", "network.declared", "mail.send"];
const ROLE_CAPABILITIES = ["read", "publish_posts", "edit_posts", "delete_posts", "edit_pages", "manage_options", "edit_theme_options", "install_plugins", "upload_files", "moderate_comments", "edit_users", "manage_categories", "manage_links", "edit_others_posts"];
const FORBIDDEN_MIGRATION = /\b(DROP\s+TABLE|DROP\s+COLUMN|TRUNCATE\s+TABLE|DELETE\s+FROM)\b/i;

export function validatePluginManifest(m, templateFiles = []) {
  const e = [];
  if (!m || typeof m !== "object") return { errors: ["plugin manifest is not an object"] };
  if (typeof m.slug !== "string" || !/^[a-z][a-z0-9-]{0,30}$/.test(m.slug)) e.push(`plugin_bad_slug: "${m.slug}"`);
  if (typeof m.version !== "string" || !/^\d+\.\d+\.\d+$/.test(m.version)) e.push(`plugin_bad_version: "${m.version}"`);
  if (m.contractVersion !== "3.0.0") e.push(`plugin_contract_version: expected 3.0.0, got "${m.contractVersion}"`);
  if (typeof m.requiredKernel !== "string" || !/^\^3\.0\.0$/.test(m.requiredKernel)) e.push(`plugin_kernel_range: "${m.requiredKernel}"`);
  if (!Array.isArray(m.capabilities)) e.push("plugin_capabilities_missing");
  else for (const c of m.capabilities) {
    if (c === "log") e.push("plugin_capability_log_forbidden: log is a kernel capability, never listed");
    else if (!PLUGIN_CAPABILITIES.includes(c)) e.push(`plugin_capability_unknown: "${c}"`);
  }
  if (!Array.isArray(m.tables)) e.push("plugin_tables_missing");
  else for (const t of m.tables) if (typeof t.name !== "string" || !t.name) e.push("plugin_table_no_name");
  if (!Array.isArray(m.routes)) e.push("plugin_routes_missing");
  else for (const r of m.routes) {
    if (typeof r.path !== "string" || !r.path.startsWith("/")) e.push(`plugin_route_bad_path: "${r.path}"`);
    if (!["GET", "POST", "PUT", "PATCH", "DELETE"].includes(r.method)) e.push(`plugin_route_bad_method: "${r.method}"`);
    if (typeof r.handler !== "string" || !r.handler) e.push(`plugin_route_no_handler: "${r.path}"`);
    if (r.auth !== "public" && !ROLE_CAPABILITIES.includes(r.auth)) e.push(`plugin_route_bad_auth: "${r.auth}"`);
  }
  if (!Array.isArray(m.menu)) e.push("plugin_menu_missing");
  else for (const item of m.menu) {
    if (typeof item.label !== "string" || !item.label) e.push("plugin_menu_no_label");
    if (typeof item.path !== "string" || !item.path.startsWith("/admin/#/")) e.push(`plugin_menu_bad_path: "${item.path}"`);
    if (item.capability && !ROLE_CAPABILITIES.includes(item.capability)) e.push(`plugin_menu_bad_capability: "${item.capability}"`);
  }
  if (!Array.isArray(m.templates)) e.push("plugin_templates_missing");
  else for (const name of m.templates) {
    if (typeof name !== "string" || !name) e.push("plugin_template_no_name");
    else if (!templateFiles.includes(`${name}.html`)) e.push(`plugin_template_missing_file: "${name}.html"`);
  }
  // Migrations may be empty (Writer has none — no tables of its own),
  // but every listed migration must be additive-only.
  if (!Array.isArray(m.migrations)) e.push("plugin_migrations_missing");
  else for (const mig of m.migrations) {
    if (!/^\d+\.\d+\.\d+$/.test(mig.version || "")) e.push(`plugin_migration_bad_version: "${mig.version}"`);
    if (typeof mig.sql !== "string" || !mig.sql.trim()) e.push(`plugin_migration_no_sql: ${mig.version}`);
    else if (FORBIDDEN_MIGRATION.test(mig.sql)) e.push(`plugin_migration_not_additive: ${mig.version}`);
  }
  if (!Array.isArray(m.scheduledJobs)) e.push("plugin_scheduled_jobs_missing");
  // Layouts (05 §9.1): when declared, each entry must satisfy the
  // §3 layout shape (same validator as themes).
  if (Array.isArray(m.layouts)) {
    const l = validateLayoutSet(m.layouts, `plugin ${m.slug}`);
    for (const err of l.errors) e.push(err);
  }
  return { errors: e };
}

// Advanced Toggles (Package B, docs/v3/06-toggles-contract.md §1):
// the catalogue fixture must be well-formed — unique ids matching
// ^[a-z0-9][a-z0-9_]{0,40}$, a known group (the six Toggles screen
// groups), a known kind, and a boolean default. Plugin toggles are
// `plugin_<slug>`; core and delegated toggles never use that prefix.
export function validateToggles(fixture) {
  const e = [];
  if (!fixture || typeof fixture !== "object") return { errors: ["toggles fixture is not an object"] };
  if (fixture.contractVersion !== "3.0.0") e.push("toggles_bad_contract: contractVersion must be 3.0.0");
  if (!Array.isArray(fixture.toggles) || fixture.toggles.length === 0)
    e.push("toggles_bad_list: toggles must be a non-empty array");
  else {
    const GROUPS = ["Content", "Appearance", "Plugins", "Mail", "Security", "Site"];
    const KINDS = ["core", "plugin", "delegated"];
    const seen = new Set();
    for (const t of fixture.toggles) {
      if (typeof t.id !== "string" || !/^[a-z0-9][a-z0-9_]{0,40}$/.test(t.id))
        e.push(`toggles_bad_id: ${JSON.stringify(t.id)}`);
      else if (seen.has(t.id)) e.push(`toggles_duplicate_id: ${t.id}`);
      else seen.add(t.id);
      if (!GROUPS.includes(t.group)) e.push(`toggles_bad_group: ${t.id} group ${JSON.stringify(t.group)}`);
      if (!KINDS.includes(t.kind)) e.push(`toggles_bad_kind: ${t.id} kind ${JSON.stringify(t.kind)}`);
      if (typeof t.default !== "boolean") e.push(`toggles_bad_default: ${t.id} default must be boolean`);
      if (t.kind === "plugin" && !t.id.startsWith("plugin_"))
        e.push(`toggles_bad_plugin_id: ${t.id} must start with "plugin_"`);
      if (t.kind !== "plugin" && t.id.startsWith("plugin_"))
        e.push(`toggles_bad_plugin_prefix: ${t.id} is not kind "plugin"`);
    }
    if (fixture.toggles.length !== 18) e.push(`toggles_bad_count: expected 18 toggles, got ${fixture.toggles.length}`);
  }
  return { errors: e };
}
