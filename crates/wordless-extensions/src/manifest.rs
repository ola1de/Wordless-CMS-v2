//! WORDLESS v3 — plugin manifest (`wordless.json`) validation.
//!
//! Executable form of `docs/v3/02-plugin-manifest.md` §2. A manifest
//! that fails any rule here cannot be installed or activated — the
//! failure names the field and the rule (`manifest_bad_slug`,
//! `manifest_bad_capability`, …), never at runtime.
//!
//! P2 notes (see `docs/v3/P2-COMPLETION.md`):
//! - The contract's "26-icon set" does not exist as a list anywhere;
//!   the admin's real icon set is 104 `IconName` values
//!   (`admin/src/components/icons.tsx`). Validation accepts exactly
//!   those, and the contract gap is recorded in the P2 note.
//! - Route prefixes: the v2 routes predate the slug rule, so the
//!   contract's §4.1 grandfather clause (P2 amendment) allows the
//!   per-slug legacy prefixes in [`GRANDFATHERED_ROUTE_PREFIXES`].
//!   New routes must still use `/api/<slug>/` or `/<slug>/`.
//! - `wl_woo_products` (listed in the P0 contract §3.2) was never
//!   created — P8 extended `wl_products` instead. It is NOT in
//!   [`GRANDFATHERED_TABLES`]; the Market manifest lists the tables
//!   that actually exist.

use serde::{Deserialize, Serialize};
use wordless_kernel::error::WordlessError;

/// The contract version every v3.0 manifest must declare.
pub const CONTRACT_VERSION: &str = "3.0.0";
/// The running kernel version activation checks `requiredKernel` against.
pub const KERNEL_VERSION: &str = "3.0.0";

/// One manifest validation failure: the contract's error code plus a
/// plain-language message naming the field and the rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestError {
    pub code: &'static str,
    pub message: String,
}

impl ManifestError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        ManifestError { code, message: message.into() }
    }
}

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ManifestError {}

impl From<ManifestError> for WordlessError {
    fn from(e: ManifestError) -> Self {
        WordlessError::new(e.code, 400, &e.message)
    }
}

/// The 12 capability ids (contract §5.1 — the v2 set, plus
/// `mail.send`, added by Mail, Package B).
/// `log` is always implied and must NOT be listed in a manifest.
pub const CAPABILITY_IDS: [&str; 12] = [
    "options.read",
    "options.write",
    "hooks.register",
    "posts.read",
    "posts.write.draft",
    "media.read",
    "theme.enqueue",
    "users.read",
    "users.write",
    "network.declared",
    "mail.send",
    "log",
];

/// Role capabilities a route or menu item may require (the v2 roles
/// map as actually used by the route tables, plus the contract-named
/// `read` / `publish_posts` / `edit_pages`).
pub const ROLE_CAPABILITIES: [&str; 14] = [
    "read",
    "publish_posts",
    "edit_posts",
    "delete_posts",
    "edit_pages",
    "manage_options",
    "edit_theme_options",
    "install_plugins",
    "upload_files",
    "moderate_comments",
    "edit_users",
    "manage_categories",
    "manage_links",
    "edit_others_posts",
];

/// Slugs that can never be a plugin slug (contract §2.1).
pub const RESERVED_SLUGS: [&str; 21] = [
    "admin", "api", "shop", "school", "members", "groups", "activity",
    "builder", "search", "feed", "sitemap", "robots.txt", "login",
    "wp-admin", "wp-json", "favicon.ico", "settings", "themes",
    "plugins", "media", "users",
];

/// Tables the v2 migrations created before the `wl_<slug>_*` rule.
/// No NEW table may use a grandfathered-style name.
pub const GRANDFATHERED_TABLES: [&str; 36] = [
    "wl_products", "wl_orders", "wl_order_items", "wl_carts",
    "wl_courses", "wl_lessons", "wl_enrolments", "wl_lesson_progress",
    "wl_question_banks", "wl_questions", "wl_exams", "wl_exam_attempts",
    "wl_exam_answers", "wl_results", "wl_certificates",
    "wl_social_profiles", "wl_friendships", "wl_activity_items",
    "wl_activity_likes", "wl_groups", "wl_group_members",
    "wl_message_threads", "wl_thread_participants", "wl_messages",
    "wl_notifications",
    "wl_woo_attributes", "wl_woo_variations", "wl_woo_product_terms",
    "wl_woo_coupons", "wl_woo_tax_rates", "wl_woo_shipping_zones",
    "wl_woo_shipping_methods", "wl_woo_customers",
    "wl_seo_audit_runs", "wl_redirects", "wl_404_log",
];

/// v2 route prefixes that predate the `/api/<slug>/` rule, per slug
/// (contract §4.1 grandfather clause, P2 amendment). A route is
/// valid when it starts with `/api/<slug>/`, `/<slug>/`, or one of
/// these prefixes for its own slug — never another plugin's. The
/// boolean says whether the prefix is a directory boundary (`true`:
/// the path must equal the prefix or continue with `/`; `false`: a
/// plain prefix, for the well-known public files `/sitemap*.xml`
/// and `/llms*.txt`).
pub const GRANDFATHERED_ROUTE_PREFIXES: [(&str, &[(&str, bool)]); 4] = [
    ("edu", &[("/api/school/", true), ("/school", true)]),
    ("market", &[("/api/woo/", true), ("/api/commerce/", true), ("/shop", true)]),
    ("socio", &[("/api/social/", true), ("/members", true), ("/groups", true), ("/activity", true)]),
    ("seo", &[("/api/seo/", true), ("/api/posts/", true), ("/sitemap", false), ("/robots.txt", true), ("/llms", false)]),
];

/// v2 admin page routes that predate the `/admin/#/<slug>/` rule,
/// per slug (contract §4.2 grandfather clause, P2 amendment). The
/// dashboard's real page routes are `#/school`, `#/commerce` and
/// `#/social`; renaming them would churn every link in the admin,
/// so the manifest declares the real routes and the validator
/// accepts exactly these.
pub const GRANDFATHERED_MENU_PATHS: [(&str, &[&str]); 3] = [
    ("edu", &["/school"]),
    ("market", &["/commerce"]),
    ("socio", &["/social"]),
];

/// Plugin fallback templates (contract 03-theme-contract.md §3.2).
pub const PLUGIN_TEMPLATES: [&str; 8] = [
    "product", "course", "exam", "profile", "newsletter", "form", "event", "membership",
];

/// The admin's real icon set (`admin/src/components/icons.tsx`,
/// `IconName` — 104 values). The contract §4.2 says "the 26-icon
/// set"; no 26-icon list exists, so this is the list that is actually
/// enforced, and the gap is recorded in the P2 note.
pub const ICON_NAMES: [&str; 104] = [
    "home", "fileText", "folder", "pen", "typeHeading", "list", "quote",
    "table", "code", "link", "layout", "layers", "image", "video",
    "music", "microphone", "camera", "film", "headphones", "upload",
    "download", "play", "cart", "shoppingBag", "priceTag", "card",
    "percent", "deliveryTruck", "package", "receipt", "store",
    "banknote", "users", "addUser", "heart", "star", "message", "bell",
    "share", "thumbsUp", "smile", "send", "bookmark", "mail",
    "graduationCap", "book", "award", "clipboardCheck", "target",
    "timer", "search", "settingsGear", "shield", "lock", "eye", "trash",
    "plus", "check", "close", "chevronDown", "arrowRight", "refresh",
    "filter", "calendar", "clock", "globe", "zap", "sparkles", "chart",
    "database", "key", "palette", "activity", "ai", "alert", "backup",
    "checkCircle", "chevronLeft", "chevronRight", "comments",
    "commerce", "conversion", "dashboard", "edit", "external", "file",
    "health", "import", "info", "integrations", "logout", "media",
    "menu", "menus", "pages", "posts", "security", "seo", "settings",
    "studio", "terms", "themes", "user", "x",
];

/// Licences a manifest may declare (contract §2.2).
pub const LICENSES: [&str; 4] = ["proprietary", "GPL-2.0-or-later", "MIT", "Apache-2.0"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestTable {
    pub name: String,
    pub purpose: String,
    #[serde(default = "default_table_scope")]
    pub scope: String,
}

fn default_table_scope() -> String {
    "site".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestRoute {
    pub method: String,
    pub path: String,
    pub handler: String,
    pub auth: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestMenuItem {
    pub label: String,
    pub path: String,
    pub section: String,
    pub capability: String,
    pub icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestMigration {
    pub version: String,
    pub sql: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestDashboard {
    pub section: String,
    #[serde(default)]
    pub widgets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestScheduledJob {
    pub name: String,
    pub schedule: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestPermission {
    pub capability: String,
    #[serde(default)]
    pub description: String,
}

/// One layout entry in a plugin manifest's `layouts` array
/// (05-layout-contract.md §9.1): the §3 layout shape. Unknown fields
/// are rejected, like every other manifest field.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ManifestLayout {
    pub slug: String,
    pub name: String,
    pub kinds: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    pub regions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breakpoints: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
}

/// A `wordless.json` manifest (contract §2). Unknown top-level
/// fields are rejected at parse time.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PluginManifest {
    pub slug: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub author_url: Option<String>,
    pub description: String,
    pub required_kernel: String,
    pub contract_version: String,
    pub capabilities: Vec<String>,
    pub tables: Vec<ManifestTable>,
    pub routes: Vec<ManifestRoute>,
    pub menu: Vec<ManifestMenuItem>,
    pub templates: Vec<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub requires_plugins: Vec<String>,
    #[serde(default)]
    pub conflicts_with: Vec<String>,
    #[serde(default)]
    pub network_hosts: Vec<String>,
    #[serde(default)]
    pub scheduled_jobs: Vec<ManifestScheduledJob>,
    #[serde(default)]
    pub migrations: Vec<ManifestMigration>,
    #[serde(default)]
    pub dashboard: Option<ManifestDashboard>,
    #[serde(default)]
    pub settings: Vec<serde_json::Value>,
    #[serde(default)]
    pub permissions: Option<Vec<ManifestPermission>>,
    #[serde(default)]
    pub text_domain: Option<String>,
    /// Mail templates this plugin sends through the kernel mail
    /// service (contract §2.2, §11). Only with the `mail.send`
    /// capability; each id must start with `<slug>.`.
    #[serde(default)]
    pub mail_templates: Vec<String>,
    /// Layouts this plugin registers while active (05 §9.1). Each
    /// entry is a §3-shaped layout; validated by
    /// `wordless-layouts::parse_layout` in `validate_manifest`.
    #[serde(default)]
    pub layouts: Vec<ManifestLayout>,
}

/// Parse `wordless.json` bytes strictly: bad JSON and unknown fields
/// are both refusals, never silent.
pub fn parse_manifest(json: &str) -> Result<PluginManifest, ManifestError> {
    serde_json::from_str::<PluginManifest>(json).map_err(|e| {
        let msg = e.to_string();
        if let Some(field) = msg
            .strip_prefix("unknown field `")
            .and_then(|rest| rest.split('`').next())
        {
            ManifestError::new(
                "manifest_unknown_field",
                format!("Unknown top-level field `{field}` — a manifest must not carry fields the kernel ignores."),
            )
        } else {
            ManifestError::new("manifest_invalid", format!("wordless.json is not valid JSON: {msg}"))
        }
    })
}

/// A strict `MAJOR.MINOR.PATCH` semver (no pre-release/build suffix
/// in v3.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Semver {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

pub fn parse_semver(s: &str) -> Option<Semver> {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let nums: Vec<u64> = parts
        .iter()
        .map(|p| {
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            p.parse::<u64>().ok()
        })
        .collect::<Option<Vec<u64>>>()?;
    Some(Semver { major: nums[0], minor: nums[1], patch: nums[2] })
}

fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && s.bytes().next().map(|b| b.is_ascii_lowercase() || b.is_ascii_digit()).unwrap_or(false)
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_https_url(s: &str) -> bool {
    s.starts_with("https://") && s.len() > "https://".len() && !s.contains(char::is_whitespace)
}

/// A semver range: exact (`"3.0.0"`), caret (`"^3.0.0"`), tilde
/// (`"~3.0.0"`), or `">=3.0.0 <4.0.0"`. No `*`, no `latest`, no URL,
/// no `||` unions in v3.0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelRange {
    Exact(Semver),
    Caret(Semver),
    Tilde(Semver),
    GteLt(Semver, Semver),
}

pub fn parse_kernel_range(s: &str) -> Option<KernelRange> {
    if let Some(rest) = s.strip_prefix('^') {
        return parse_semver(rest).map(KernelRange::Caret);
    }
    if let Some(rest) = s.strip_prefix('~') {
        return parse_semver(rest).map(KernelRange::Tilde);
    }
    if let Some(rest) = s.strip_prefix(">=") {
        let (lo, hi) = rest.split_once(" <")?;
        return Some(KernelRange::GteLt(parse_semver(lo.trim())?, parse_semver(hi.trim())?));
    }
    parse_semver(s).map(KernelRange::Exact)
}

impl KernelRange {
    pub fn satisfies(&self, kernel: Semver) -> bool {
        match *self {
            KernelRange::Exact(v) => kernel == v,
            KernelRange::Caret(v) => kernel >= v && kernel.major == v.major,
            KernelRange::Tilde(v) => {
                kernel >= v && kernel.major == v.major && kernel.minor == v.minor
            }
            KernelRange::GteLt(lo, hi) => kernel >= lo && kernel < hi,
        }
    }
}

/// Split migration SQL into statements on `;` (manifest DDL has no
/// semicolons inside string literals). `--` comment lines are
/// stripped from the whole SQL FIRST — a comment can contain a `;`,
/// which must not split a statement.
pub fn split_sql_statements(sql: &str) -> Vec<String> {
    let no_comments: String = sql
        .lines()
        .filter(|line| !line.trim_start().starts_with("--"))
        .collect::<Vec<_>>()
        .join("\n");
    no_comments
        .split(';')
        .map(|chunk| chunk.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Additive-only check (contract §3.3): `CREATE TABLE IF NOT
/// EXISTS`, `ALTER TABLE … ADD COLUMN`, `CREATE INDEX IF NOT
/// EXISTS`. Forbidden: `DROP`, `TRUNCATE`, `DELETE`, `RENAME`
/// (covers `ALTER TABLE … RENAME` and `… DROP COLUMN` via `DROP`).
/// The check runs per statement, on SQL with string literals
/// blanked so a word inside a quoted value cannot false-positive.
pub fn check_migration_sql_additive(sql: &str) -> Result<(), ManifestError> {
    for stmt in split_sql_statements(sql) {
        // Blank '...' literals ('' is an escaped quote).
        let mut blanked = String::with_capacity(stmt.len());
        let mut chars = stmt.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\'' {
                blanked.push(' ');
                while let Some(c2) = chars.next() {
                    if c2 == '\'' {
                        if chars.peek() == Some(&'\'') {
                            chars.next();
                            blanked.push_str("  ");
                        } else {
                            break;
                        }
                    } else {
                        blanked.push(' ');
                    }
                }
            } else {
                blanked.push(c);
            }
        }
        let words: Vec<&str> = blanked
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter(|w| !w.is_empty())
            .collect();
        for forbidden in ["DROP", "TRUNCATE", "DELETE", "RENAME"] {
            if words.iter().any(|w| w.eq_ignore_ascii_case(forbidden)) {
                return Err(ManifestError::new(
                    "migration_forbidden_statement",
                    format!("Migration SQL uses forbidden statement `{forbidden}`: {stmt}"),
                ));
            }
        }
        let upper = blanked.to_ascii_uppercase();
        let allowed = upper.starts_with("CREATE TABLE")
            || upper.starts_with("ALTER TABLE")
            || upper.starts_with("CREATE INDEX")
            || upper.starts_with("CREATE UNIQUE INDEX");
        if !allowed {
            return Err(ManifestError::new(
                "migration_forbidden_statement",
                format!("Migration SQL must be additive (CREATE TABLE / ALTER TABLE ADD COLUMN / CREATE INDEX only): {stmt}"),
            ));
        }
    }
    Ok(())
}

fn prefix_matches(path: &str, prefix: &str, boundary: bool) -> bool {
    if path == prefix {
        return true;
    }
    if prefix.ends_with('/') {
        return path.starts_with(prefix);
    }
    if boundary {
        return path.starts_with(&format!("{prefix}/"));
    }
    path.starts_with(prefix)
}

fn route_prefix_ok(slug: &str, path: &str) -> bool {
    if path.starts_with(&format!("/api/{slug}/")) || path.starts_with(&format!("/{slug}/")) {
        return true;
    }
    GRANDFATHERED_ROUTE_PREFIXES
        .iter()
        .find(|(s, _)| *s == slug)
        .map(|(_, prefixes)| {
            prefixes
                .iter()
                .any(|(p, boundary)| prefix_matches(path, p, *boundary))
        })
        .unwrap_or(false)
}

fn menu_fragment_ok(slug: &str, fragment: &str) -> bool {
    if fragment == format!("/{slug}") || fragment.starts_with(&format!("/{slug}/")) {
        return true;
    }
    GRANDFATHERED_MENU_PATHS
        .iter()
        .find(|(s, _)| *s == slug)
        .map(|(_, paths)| {
            paths
                .iter()
                .any(|p| fragment == *p || fragment.starts_with(&format!("{p}/")))
        })
        .unwrap_or(false)
}

/// Validate a parsed manifest against every rule in contract §2.
/// Returns the first failure; a manifest is either fully valid or
/// not installable at all.
pub fn validate_manifest(m: &PluginManifest) -> Result<(), ManifestError> {
    // slug
    if !is_slug(&m.slug) {
        return Err(ManifestError::new(
            "manifest_bad_slug",
            format!("slug \"{}\" must match ^[a-z0-9][a-z0-9-]{{0,62}}$", m.slug),
        ));
    }
    if RESERVED_SLUGS.contains(&m.slug.as_str()) {
        return Err(ManifestError::new(
            "manifest_bad_slug",
            format!("slug \"{}\" is a reserved word", m.slug),
        ));
    }
    // name / author / description
    let name = m.name.trim();
    if name.is_empty() || m.name.len() > 80 {
        return Err(ManifestError::new(
            "manifest_bad_name",
            "name must be 1-80 characters, non-empty",
        ));
    }
    if m.author.trim().is_empty() || m.author.len() > 120 {
        return Err(ManifestError::new(
            "manifest_bad_author",
            "author must be 1-120 characters, non-empty",
        ));
    }
    if let Some(url) = &m.author_url {
        if !is_https_url(url) || url.len() > 200 {
            return Err(ManifestError::new(
                "manifest_bad_author_url",
                "authorUrl must be an https:// URL of at most 200 characters",
            ));
        }
    }
    if m.description.trim().is_empty()
        || m.description.len() > 400
        || m.description.contains('<')
        || m.description.contains('>')
    {
        return Err(ManifestError::new(
            "manifest_bad_description",
            "description must be 1-400 characters of plain text, no HTML",
        ));
    }
    // version
    let version = parse_semver(&m.version).ok_or_else(|| {
        ManifestError::new(
            "manifest_bad_version",
            format!("version \"{}\" must be MAJOR.MINOR.PATCH semver", m.version),
        )
    })?;
    // requiredKernel
    if parse_kernel_range(&m.required_kernel).is_none() {
        return Err(ManifestError::new(
            "manifest_bad_kernel_range",
            format!(
                "requiredKernel \"{}\" must be an exact version, ^x.y.z, ~x.y.z, or \">=x.y.z <a.b.c\"",
                m.required_kernel
            ),
        ));
    }
    // contractVersion
    if m.contract_version != CONTRACT_VERSION {
        return Err(ManifestError::new(
            "manifest_bad_contract",
            format!("contractVersion must be \"{CONTRACT_VERSION}\" in v3.0"),
        ));
    }
    // capabilities
    if m.capabilities.is_empty() {
        return Err(ManifestError::new(
            "manifest_bad_capability",
            "capabilities must be a non-empty list",
        ));
    }
    let mut seen_caps: Vec<&str> = Vec::new();
    for cap in &m.capabilities {
        if cap == "log" {
            return Err(ManifestError::new(
                "manifest_bad_capability",
                "capability \"log\" is always implied and must NOT be listed",
            ));
        }
        if !CAPABILITY_IDS.contains(&cap.as_str()) {
            return Err(ManifestError::new(
                "manifest_bad_capability",
                format!("unknown capability \"{cap}\" — only the 12 ids in contract §5.1 exist"),
            ));
        }
        if seen_caps.contains(&cap.as_str()) {
            return Err(ManifestError::new(
                "manifest_bad_capability",
                format!("duplicate capability \"{cap}\""),
            ));
        }
        seen_caps.push(cap.as_str());
    }
    // license / homepage
    if let Some(license) = &m.license {
        if !LICENSES.contains(&license.as_str()) {
            return Err(ManifestError::new(
                "manifest_bad_license",
                format!("license \"{license}\" must be one of {}", LICENSES.join(", ")),
            ));
        }
    }
    if let Some(url) = &m.homepage {
        if !is_https_url(url) || url.len() > 200 {
            return Err(ManifestError::new(
                "manifest_bad_homepage",
                "homepage must be an https:// URL of at most 200 characters",
            ));
        }
    }
    // requiresPlugins / conflictsWith
    for dep in &m.requires_plugins {
        let (slug, range) = dep.split_once('@').ok_or_else(|| {
            ManifestError::new(
                "manifest_bad_dependency",
                format!("requiresPlugins entry \"{dep}\" must be \"slug@semver-range\""),
            )
        })?;
        if !is_slug(slug) || parse_kernel_range(range).is_none() {
            return Err(ManifestError::new(
                "manifest_bad_dependency",
                format!("requiresPlugins entry \"{dep}\" must be \"slug@semver-range\""),
            ));
        }
    }
    for slug in &m.conflicts_with {
        if !is_slug(slug) {
            return Err(ManifestError::new(
                "manifest_bad_conflict",
                format!("conflictsWith entry \"{slug}\" is not a valid slug"),
            ));
        }
    }
    // networkHosts
    for host in &m.network_hosts {
        if host == "*"
            || host.len() > 253
            || host.contains("://")
            || host.contains('/')
            || host.is_empty()
        {
            return Err(ManifestError::new(
                "manifest_bad_network_host",
                format!("networkHosts entry \"{host}\" must be a bare hostname, no scheme/path, no *"),
            ));
        }
    }
    // scheduledJobs — v3.0 rule: the account is at 5/5 free cron
    // triggers, so any entry fails.
    if !m.scheduled_jobs.is_empty() {
        return Err(ManifestError::new(
            "manifest_cron_budget_exhausted",
            "scheduledJobs must be [] in v3.0 — the account is at 5/5 free cron triggers",
        ));
    }
    // mailTemplates (contract §2.2, §11) — only with the mail.send
    // capability, and every id must start with `<slug>.` (a plugin
    // sends only its own templates). Existence against the kernel
    // template list is the golden harness's check (validate.mjs),
    // which owns the canonical fixture; this validator owns the
    // shape, so a manifest cannot declare another plugin's mail.
    if !m.mail_templates.is_empty() {
        if !m.capabilities.iter().any(|c| c == "mail.send") {
            return Err(ManifestError::new(
                "manifest_bad_mail_template",
                "mailTemplates requires the mail.send capability",
            ));
        }
        let prefix = format!("{}.", m.slug);
        let mut seen: Vec<&str> = Vec::new();
        for id in &m.mail_templates {
            if !id.starts_with(&prefix) {
                return Err(ManifestError::new(
                    "manifest_bad_mail_template",
                    format!(
                        "mail template \"{id}\" does not start with \"{prefix}\" — a plugin declares only its own templates"
                    ),
                ));
            }
            if seen.contains(&id.as_str()) {
                return Err(ManifestError::new(
                    "manifest_bad_mail_template",
                    format!("duplicate mail template \"{id}\""),
                ));
            }
            seen.push(id.as_str());
        }
    }
    // tables
    for table in &m.tables {
        let ok_name = if let Some(rest) = table.name.strip_prefix(&format!("wl_{}_", m.slug)) {
            !rest.is_empty()
                && rest.len() <= 40
                && rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        } else {
            GRANDFATHERED_TABLES.contains(&table.name.as_str())
        };
        if !ok_name {
            return Err(ManifestError::new(
                "manifest_bad_table",
                format!(
                    "table \"{}\" must match ^wl_{}_[a-z0-9_]{{1,40}}$ or be a grandfathered v2 table",
                    table.name, m.slug
                ),
            ));
        }
        if table.purpose.trim().is_empty() || table.purpose.len() > 200 {
            return Err(ManifestError::new(
                "manifest_bad_table",
                format!("table \"{}\" needs a purpose of 1-200 characters", table.name),
            ));
        }
        if table.scope != "site" && table.scope != "network" {
            return Err(ManifestError::new(
                "manifest_bad_table",
                format!("table \"{}\" scope must be \"site\" or \"network\"", table.name),
            ));
        }
    }
    // routes
    for route in &m.routes {
        if !["GET", "POST", "PUT", "PATCH", "DELETE"].contains(&route.method.as_str()) {
            return Err(ManifestError::new(
                "manifest_bad_route",
                format!("route {} {} has an unknown method", route.method, route.path),
            ));
        }
        if !route.path.starts_with('/') || route.path.contains('*') {
            return Err(ManifestError::new(
                "manifest_bad_route",
                format!("route path \"{}\" must start with / and contain no * wildcards", route.path),
            ));
        }
        if !route_prefix_ok(&m.slug, &route.path) {
            return Err(ManifestError::new(
                "manifest_bad_route",
                format!(
                    "route path \"{}\" must start with /api/{}/ or /{}/ (or a grandfathered v2 prefix for this plugin)",
                    route.path, m.slug, m.slug
                ),
            ));
        }
        if route.handler.is_empty()
            || route.handler.len() > 80
            || !route.handler.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(ManifestError::new(
                "manifest_bad_route",
                format!("route handler \"{}\" must be 1-80 [A-Za-z0-9_] characters", route.handler),
            ));
        }
        if route.auth != "public" && !ROLE_CAPABILITIES.contains(&route.auth.as_str()) {
            return Err(ManifestError::new(
                "manifest_bad_route",
                format!("route auth \"{}\" is neither \"public\" nor a role capability", route.auth),
            ));
        }
    }
    // menu
    for item in &m.menu {
        if item.label.trim().is_empty() || item.label.len() > 40 {
            return Err(ManifestError::new(
                "manifest_bad_menu",
                "menu label must be 1-40 characters",
            ));
        }
        if !item.path.starts_with("/admin/#/") {
            return Err(ManifestError::new(
                "manifest_bad_menu",
                format!("menu path \"{}\" must start with /admin/#/", item.path),
            ));
        }
        // The fragment after `#/` (i.e. after "/admin/#") must start
        // with `/<slug>/`, e.g. "/admin/#/market/orders".
        let fragment = &item.path["/admin/#".len()..];
        if !menu_fragment_ok(&m.slug, fragment) {
            return Err(ManifestError::new(
                "manifest_bad_menu",
                format!("menu path \"{}\" must start with /admin/#/{}/ (or a grandfathered v2 page route for this plugin)", item.path, m.slug),
            ));
        }
        if item.section.trim().is_empty() || item.section.len() > 40 {
            return Err(ManifestError::new(
                "manifest_bad_menu",
                "menu section must be 1-40 characters",
            ));
        }
        if !ROLE_CAPABILITIES.contains(&item.capability.as_str()) {
            return Err(ManifestError::new(
                "manifest_bad_menu",
                format!("menu capability \"{}\" is not a role capability", item.capability),
            ));
        }
        if !ICON_NAMES.contains(&item.icon.as_str()) {
            return Err(ManifestError::new(
                "manifest_bad_icon",
                format!("menu icon \"{}\" is not in the admin icon set", item.icon),
            ));
        }
    }
    // templates
    for template in &m.templates {
        if !PLUGIN_TEMPLATES.contains(&template.as_str()) {
            return Err(ManifestError::new(
                "manifest_bad_template",
                format!("template \"{template}\" is not a plugin template (product, course, exam, profile, newsletter, form, event, membership)"),
            ));
        }
    }
    // layouts (05 §9.1): each entry must parse as a layout; the
    // first finding names the field. Duplicate slugs are rejected.
    let mut seen_layouts: Vec<&str> = Vec::new();
    for entry in &m.layouts {
        let value = serde_json::to_value(entry).map_err(|e| {
            ManifestError::new("manifest_bad_layout", format!("layout is not valid JSON: {e}"))
        })?;
        let (parsed, issues) =
            wordless_layouts::parse_layout(&value, &format!("plugin {}", m.slug));
        if let Some(first) = issues.into_iter().next() {
            return Err(ManifestError::new("manifest_bad_layout", first.message));
        }
        let layout = parsed.ok_or_else(|| {
            ManifestError::new(
                "manifest_bad_layout",
                "layout failed validation with no detail".to_string(),
            )
        })?;
        if seen_layouts.contains(&layout.slug.as_str()) {
            return Err(ManifestError::new(
                "manifest_bad_layout",
                format!("duplicate layout slug \"{}\"", layout.slug),
            ));
        }
        seen_layouts.push(entry.slug.as_str());
    }
    // migrations: strictly increasing semver, each <= plugin version,
    // additive-only SQL.
    let mut prev: Option<Semver> = None;
    for mig in &m.migrations {
        let v = parse_semver(&mig.version).ok_or_else(|| {
            ManifestError::new(
                "manifest_bad_migration",
                format!("migration version \"{}\" must be MAJOR.MINOR.PATCH semver", mig.version),
            )
        })?;
        if v > version {
            return Err(ManifestError::new(
                "manifest_bad_migration",
                format!("migration version \"{}\" is greater than the plugin version \"{}\"", mig.version, m.version),
            ));
        }
        if let Some(p) = prev {
            if v <= p {
                return Err(ManifestError::new(
                    "migration_version_reused",
                    format!("migration versions must be strictly increasing ({} after {})", mig.version, format!("{}.{}.{}", p.major, p.minor, p.patch)),
                ));
            }
        }
        prev = Some(v);
        check_migration_sql_additive(&mig.sql)?;
    }
    // dashboard
    if let Some(d) = &m.dashboard {
        if d.section.trim().is_empty() || d.section.len() > 40 {
            return Err(ManifestError::new(
                "manifest_bad_dashboard",
                "dashboard section must be 1-40 characters",
            ));
        }
    }
    // permissions must list exactly the capabilities (same set).
    if let Some(perms) = &m.permissions {
        let mut perm_caps: Vec<&str> = perms.iter().map(|p| p.capability.as_str()).collect();
        perm_caps.sort_unstable();
        let mut caps: Vec<&str> = m.capabilities.iter().map(|c| c.as_str()).collect();
        caps.sort_unstable();
        if perm_caps != caps {
            return Err(ManifestError::new(
                "manifest_permissions_mismatch",
                "permissions must list exactly the capabilities in capabilities (same set)",
            ));
        }
    }
    // textDomain
    if let Some(td) = &m.text_domain {
        if !is_slug(td) {
            return Err(ManifestError::new(
                "manifest_bad_text_domain",
                format!("textDomain \"{td}\" must be a valid slug"),
            ));
        }
    }
    Ok(())
}

/// Check the running kernel satisfies the manifest's
/// `requiredKernel` range; on failure the error names both.
pub fn check_kernel_compatible(m: &PluginManifest) -> Result<(), ManifestError> {
    let range = parse_kernel_range(&m.required_kernel).ok_or_else(|| {
        ManifestError::new(
            "manifest_bad_kernel_range",
            format!("requiredKernel \"{}\" is not a valid range", m.required_kernel),
        )
    })?;
    let kernel = parse_semver(KERNEL_VERSION).expect("KERNEL_VERSION is valid semver");
    if !range.satisfies(kernel) {
        return Err(ManifestError::new(
            "kernel_incompatible",
            format!(
                "plugin \"{}\" requires kernel {} but the running kernel is {KERNEL_VERSION}",
                m.slug, m.required_kernel
            ),
        ));
    }
    Ok(())
}

/// Route collision check (contract §4.1 / §6 step 1): no route may
/// collide with a kernel route or another active plugin's route.
/// `other_routes` is (plugin slug, method, path) for every other
/// active plugin; `kernel_routes` is (method, path) for kernel
/// routes. A path collides when method and the path template match
/// exactly (`:param` segments match by position).
pub fn check_route_collisions(
    m: &PluginManifest,
    other_routes: &[(String, String, String)],
    kernel_routes: &[(&str, &str)],
) -> Result<(), ManifestError> {
    fn same_template(a: &str, b: &str) -> bool {
        let a: Vec<&str> = a.split('/').collect();
        let b: Vec<&str> = b.split('/').collect();
        a.len() == b.len()
            && a.iter().zip(b.iter()).all(|(x, y)| {
                x == y || (x.starts_with(':') || y.starts_with(':'))
            })
    }
    for route in &m.routes {
        for (k_method, k_path) in kernel_routes {
            if route.method == *k_method && same_template(&route.path, k_path) {
                return Err(ManifestError::new(
                    "route_conflict",
                    format!(
                        "route {} {} collides with a kernel route",
                        route.method, route.path
                    ),
                ));
            }
        }
        for (other_slug, o_method, o_path) in other_routes {
            if route.method == *o_method && same_template(&route.path, o_path) {
                return Err(ManifestError::new(
                    "route_conflict",
                    format!(
                        "route {} {} collides with plugin \"{other_slug}\" route {} {}",
                        route.method, route.path, o_method, o_path
                    ),
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_manifest() -> PluginManifest {
        serde_json::from_str(
            r#"{
              "slug": "market", "name": "Market", "version": "1.0.0",
              "author": "Wordless", "authorUrl": "https://wordless.site",
              "description": "Store plugin.", "requiredKernel": "^3.0.0",
              "contractVersion": "3.0.0",
              "capabilities": ["posts.read", "hooks.register"],
              "tables": [{ "name": "wl_market_orders", "purpose": "Orders", "scope": "site" }],
              "routes": [{ "method": "GET", "path": "/api/market/orders", "handler": "listOrders", "auth": "manage_options" }],
              "menu": [{ "label": "Store", "path": "/admin/#/market/orders", "section": "Store", "capability": "manage_options", "icon": "commerce" }],
              "templates": ["product"],
              "migrations": [{ "version": "1.0.0", "sql": "CREATE TABLE IF NOT EXISTS wl_market_orders (id INTEGER PRIMARY KEY);" }]
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn valid_manifest_passes() {
        assert!(validate_manifest(&valid_manifest()).is_ok());
        assert!(check_kernel_compatible(&valid_manifest()).is_ok());
    }

    #[test]
    fn unknown_field_rejected() {
        let err = parse_manifest(r#"{"slug":"x","surprise":true}"#).unwrap_err();
        assert_eq!(err.code, "manifest_unknown_field");
    }

    #[test]
    fn bad_slug_and_reserved_rejected() {
        let mut m = valid_manifest();
        m.slug = "Market!".to_string();
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_bad_slug");
        m.slug = "admin".to_string();
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_bad_slug");
    }

    #[test]
    fn log_capability_must_not_be_listed() {
        let mut m = valid_manifest();
        m.capabilities.push("log".to_string());
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_bad_capability");
        m.capabilities = vec!["nope.read".to_string()];
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_bad_capability");
    }

    #[test]
    fn kernel_range_rules() {
        let k = parse_semver("3.0.0").unwrap();
        assert!(parse_kernel_range("^3.0.0").unwrap().satisfies(k));
        assert!(parse_kernel_range("~3.0.0").unwrap().satisfies(k));
        assert!(parse_kernel_range("3.0.0").unwrap().satisfies(k));
        assert!(parse_kernel_range(">=3.0.0 <4.0.0").unwrap().satisfies(k));
        assert!(!parse_kernel_range("^3.0.0").unwrap().satisfies(parse_semver("4.0.0").unwrap()));
        assert!(!parse_kernel_range("~3.0.0").unwrap().satisfies(parse_semver("3.1.0").unwrap()));
        assert!(parse_kernel_range("*").is_none());
        assert!(parse_kernel_range("latest").is_none());
        let mut m = valid_manifest();
        m.required_kernel = "^4.0.0".to_string();
        assert_eq!(check_kernel_compatible(&m).unwrap_err().code, "kernel_incompatible");
    }

    #[test]
    fn cron_budget_exhausted() {
        let mut m = valid_manifest();
        m.scheduled_jobs = vec![ManifestScheduledJob { name: "sweep".to_string(), schedule: "*/5 * * * *".to_string() }];
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_cron_budget_exhausted");
    }

    #[test]
    fn forbidden_migration_sql_rejected() {
        assert!(check_migration_sql_additive("CREATE TABLE IF NOT EXISTS t (id INTEGER);").is_ok());
        assert!(check_migration_sql_additive("ALTER TABLE t ADD COLUMN x TEXT;").is_ok());
        assert!(check_migration_sql_additive("CREATE INDEX IF NOT EXISTS i ON t (x);").is_ok());
        assert_eq!(
            check_migration_sql_additive("DROP TABLE t;").unwrap_err().code,
            "migration_forbidden_statement"
        );
        assert_eq!(
            check_migration_sql_additive("DELETE FROM t;").unwrap_err().code,
            "migration_forbidden_statement"
        );
        assert_eq!(
            check_migration_sql_additive("ALTER TABLE t DROP COLUMN x;").unwrap_err().code,
            "migration_forbidden_statement"
        );
        // A forbidden word inside a string literal is not a statement.
        assert!(check_migration_sql_additive(
            "CREATE TABLE IF NOT EXISTS t (note TEXT NOT NULL DEFAULT 'do not DROP this');"
        )
        .is_ok());
    }

    #[test]
    fn grandfathered_routes_allowed_only_for_their_plugin() {
        let mut m = valid_manifest();
        // market's grandfathered prefixes cover /api/woo/ and /shop/.
        m.routes = vec![ManifestRoute {
            method: "GET".to_string(),
            path: "/api/woo/products".to_string(),
            handler: "proxy_woo".to_string(),
            auth: "public".to_string(),
        }];
        assert!(validate_manifest(&m).is_ok());
        // …but not another plugin's prefix.
        m.routes[0].path = "/api/school/courses".to_string();
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_bad_route");
        // …and not a kernel route.
        m.routes[0].path = "/api/posts".to_string();
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_bad_route");
    }

    #[test]
    fn route_collision_detected() {
        let m = valid_manifest();
        let others = vec![("socio".to_string(), "GET".to_string(), "/api/market/orders".to_string())];
        assert_eq!(
            check_route_collisions(&m, &others, &[]).unwrap_err().code,
            "route_conflict"
        );
        // :param segments match by position.
        let others = vec![("socio".to_string(), "GET".to_string(), "/api/market/:id".to_string())];
        assert_eq!(
            check_route_collisions(&m, &others, &[]).unwrap_err().code,
            "route_conflict"
        );
        // Different method: no collision.
        let others = vec![("socio".to_string(), "POST".to_string(), "/api/market/orders".to_string())];
        assert!(check_route_collisions(&m, &others, &[]).is_ok());
    }

    #[test]
    fn permissions_must_match_capabilities() {
        let mut m = valid_manifest();
        m.permissions = Some(vec![ManifestPermission {
            capability: "posts.read".to_string(),
            description: "Read posts.".to_string(),
        }]);
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_permissions_mismatch");
        m.permissions = Some(vec![
            ManifestPermission { capability: "posts.read".to_string(), description: String::new() },
            ManifestPermission { capability: "hooks.register".to_string(), description: String::new() },
        ]);
        assert!(validate_manifest(&m).is_ok());
    }

    #[test]
    fn bad_icon_and_bad_template_rejected() {
        let mut m = valid_manifest();
        m.menu[0].icon = "not-an-icon".to_string();
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_bad_icon");
        m.menu[0].icon = "commerce".to_string();
        m.templates = vec!["home".to_string()];
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_bad_template");
    }

    #[test]
    fn contract_version_must_match() {
        let mut m = valid_manifest();
        m.contract_version = "2.0.0".to_string();
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_bad_contract");
    }

    #[test]
    fn migration_versions_strictly_increasing_and_within_plugin_version() {
        let mut m = valid_manifest();
        m.migrations = vec![
            ManifestMigration { version: "1.0.0".to_string(), sql: "CREATE TABLE IF NOT EXISTS a (id INTEGER);".to_string() },
            ManifestMigration { version: "1.0.0".to_string(), sql: "CREATE TABLE IF NOT EXISTS b (id INTEGER);".to_string() },
        ];
        assert_eq!(validate_manifest(&m).unwrap_err().code, "migration_version_reused");
        m.migrations[1].version = "1.0.1".to_string();
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_bad_migration");
    }

    // Layouts (05 §9.1): the manifest `layouts` field.

    fn storefront_layout() -> ManifestLayout {
        serde_json::from_value(serde_json::json!({
            "slug": "storefront", "name": "Storefront", "kinds": ["product"],
            "template": "product.html",
            "regions": ["header", "content", "sidebar-right", "after-content", "footer"],
            "width": "wide"
        }))
        .unwrap()
    }

    #[test]
    fn valid_plugin_layout_passes() {
        let mut m = valid_manifest();
        m.layouts = vec![storefront_layout()];
        assert!(validate_manifest(&m).is_ok());
    }

    #[test]
    fn bad_plugin_layout_is_named() {
        let mut m = valid_manifest();
        let mut bad = storefront_layout();
        bad.regions = vec!["header".to_string(), "content".to_string(), "promo".to_string(), "footer".to_string()];
        m.layouts = vec![bad];
        assert_eq!(validate_manifest(&m).unwrap_err().code, "manifest_bad_layout");
        // Duplicate slugs are rejected.
        let mut m2 = valid_manifest();
        m2.layouts = vec![storefront_layout(), storefront_layout()];
        assert_eq!(validate_manifest(&m2).unwrap_err().code, "manifest_bad_layout");
    }

    #[test]
    fn unknown_layout_field_is_rejected() {
        let err = parse_manifest(
            r#"{"slug":"market","name":"Market","version":"1.0.0","author":"Wordless",
            "description":"Store.","requiredKernel":"^3.0.0","contractVersion":"3.0.0",
            "capabilities":["posts.read"],"tables":[],"routes":[],"menu":[],"templates":[],
            "layouts":[{"slug":"storefront","name":"Storefront","kinds":["product"],
            "regions":["header","content","footer"],"surprise":true}]}"#,
        )
        .unwrap_err();
        assert_eq!(err.code, "manifest_unknown_field");
    }
}
