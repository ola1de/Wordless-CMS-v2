//! Layout model: the contract types in `docs/v3/05-layout-contract.md`
//! §2–§3, parsed from `theme.json` (`wordless.layouts` /
//! `wordless.regions`) or from a plugin manifest (`layouts`).
//!
//! Pure data + parsing only — resolution lives in `resolve`, the diagram
//! in `diagram`, the CSS in `css`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One validation finding from parsing a layout declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutIssue {
    /// Machine code, e.g. `layout_region_unknown`.
    pub code: String,
    pub message: String,
}

fn issue(code: &str, message: String) -> LayoutIssue {
    LayoutIssue {
        code: code.to_string(),
        message,
    }
}

/// A region name from the closed set (05 §2). `Sidebar` is the v2/03 §4
/// alias for `SidebarRight` and is normalised on parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Region {
    Header,
    Hero,
    Content,
    SidebarLeft,
    SidebarRight,
    AfterContent,
    Footer,
}

impl Region {
    /// Parse one region name; `sidebar` is the 03 §4 alias for
    /// `sidebar-right`. Returns `None` for anything outside §2.
    pub fn parse(name: &str) -> Option<Region> {
        match name {
            "header" => Some(Region::Header),
            "hero" => Some(Region::Hero),
            "content" => Some(Region::Content),
            "sidebar-left" => Some(Region::SidebarLeft),
            "sidebar-right" | "sidebar" => Some(Region::SidebarRight),
            "after-content" => Some(Region::AfterContent),
            "footer" => Some(Region::Footer),
            _ => None,
        }
    }

    /// The canonical JSON name.
    pub fn name(self) -> &'static str {
        match self {
            Region::Header => "header",
            Region::Hero => "hero",
            Region::Content => "content",
            Region::SidebarLeft => "sidebar-left",
            Region::SidebarRight => "sidebar-right",
            Region::AfterContent => "after-content",
            Region::Footer => "footer",
        }
    }

    /// The human label used in the live diagram.
    pub fn label(self) -> &'static str {
        match self {
            Region::Header => "Header",
            Region::Hero => "Hero",
            Region::Content => "Content",
            Region::SidebarLeft => "Sidebar (left)",
            Region::SidebarRight => "Sidebar (right)",
            Region::AfterContent => "After content",
            Region::Footer => "Footer",
        }
    }

    /// The template-part slug that references this region in a block
    /// template (`wp:template-part {"slug": …}`). The sidebar alias
    /// means a part named `sidebar` counts as `sidebar-right`.
    pub fn template_part_slug(self) -> &'static str {
        match self {
            Region::SidebarRight => "sidebar",
            other => other.name(),
        }
    }
}

/// A template kind a layout applies to (05 §3.1 `kinds`).
pub const LAYOUT_KINDS: &[&str] = &[
    "home", "single", "page", "archive", "search", "404", "product", "course", "exam",
    "profile", "landing",
];

/// The content width of the resolved layout (05 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutWidth {
    Narrow,
    Wide,
    Full,
}

impl LayoutWidth {
    pub fn parse(s: &str) -> Option<LayoutWidth> {
        match s {
            "narrow" => Some(LayoutWidth::Narrow),
            "wide" => Some(LayoutWidth::Wide),
            "full" => Some(LayoutWidth::Full),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LayoutWidth::Narrow => "narrow",
            LayoutWidth::Wide => "wide",
            LayoutWidth::Full => "full",
        }
    }

    /// The label shown in the diagram (05 §10).
    pub fn diagram_label(self, max_width: &str, wide_max_width: &str) -> String {
        match self {
            LayoutWidth::Narrow => format!("Narrow {max_width}"),
            LayoutWidth::Wide => format!("Wide {wide_max_width}"),
            LayoutWidth::Full => "Full width".to_string(),
        }
    }
}

/// Where a sidebar sits, or nowhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SidebarSide {
    None,
    Left,
    Right,
}

impl SidebarSide {
    pub fn parse(s: &str) -> Option<SidebarSide> {
        match s {
            "none" => Some(SidebarSide::None),
            "left" => Some(SidebarSide::Left),
            "right" => Some(SidebarSide::Right),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SidebarSide::None => "none",
            SidebarSide::Left => "left",
            SidebarSide::Right => "right",
        }
    }
}

/// The grid (05 §4). Lengths are kept as the theme's own strings
/// (`"720px"`, `"24px"`) so a theme's `settings.layout` values flow
/// through unchanged; the CSS emitter validates the shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutGrid {
    pub columns: u8,
    pub gap: String,
    #[serde(rename = "maxWidth")]
    pub max_width: String,
    #[serde(rename = "wideMaxWidth")]
    pub wide_max_width: String,
}

impl Default for LayoutGrid {
    fn default() -> Self {
        LayoutGrid {
            columns: 12,
            gap: "24px".to_string(),
            max_width: "720px".to_string(),
            wide_max_width: "1140px".to_string(),
        }
    }
}

/// Breakpoints (05 §3.1). Phone is always 0 — phone-first, no
/// media query for the base styles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutBreakpoints {
    pub phone: u16,
    pub tablet: u16,
    pub desktop: u16,
}

impl Default for LayoutBreakpoints {
    fn default() -> Self {
        LayoutBreakpoints {
            phone: 0,
            tablet: 640,
            desktop: 1024,
        }
    }
}

/// One declared layout (05 §3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    pub slug: String,
    pub name: String,
    /// Template kinds this layout applies to (subset of LAYOUT_KINDS).
    pub kinds: Vec<String>,
    /// Block-theme template this layout selects, if any (§6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// Regions in declaration order; the renderer enforces §2 order.
    pub regions: Vec<Region>,
    #[serde(default)]
    pub grid: LayoutGrid,
    #[serde(default)]
    pub breakpoints: LayoutBreakpoints,
    #[serde(default = "default_width")]
    pub width: LayoutWidth,
}

fn default_width() -> LayoutWidth {
    LayoutWidth::Narrow
}

impl Layout {
    /// The sidebar side this layout declares, if any.
    pub fn sidebar(&self) -> SidebarSide {
        if self.regions.contains(&Region::SidebarLeft) {
            SidebarSide::Left
        } else if self.regions.contains(&Region::SidebarRight) {
            SidebarSide::Right
        } else {
            SidebarSide::None
        }
    }

    pub fn has_region(&self, region: Region) -> bool {
        self.regions.contains(&region)
    }

    /// Regions in canonical render order (05 §2): header, hero,
    /// content/sidebar, after-content, footer — regardless of the
    /// order they were declared in.
    pub fn ordered_regions(&self) -> Vec<Region> {
        const ORDER: &[Region] = &[
            Region::Header,
            Region::Hero,
            Region::Content,
            Region::SidebarLeft,
            Region::SidebarRight,
            Region::AfterContent,
            Region::Footer,
        ];
        ORDER
            .iter()
            .copied()
            .filter(|r| self.regions.contains(r))
            .collect()
    }

    /// A copy of this layout with the per-page overrides applied
    /// (05 §5): sidebar side and width. `None` for an override means
    /// "keep the layout's own value".
    pub fn with_overrides(
        &self,
        sidebar: Option<SidebarSide>,
        width: Option<LayoutWidth>,
    ) -> Layout {
        let mut out = self.clone();
        if let Some(side) = sidebar {
            out.regions.retain(|r| {
                *r != Region::SidebarLeft && *r != Region::SidebarRight
            });
            match side {
                SidebarSide::None => {}
                SidebarSide::Left => out.regions.push(Region::SidebarLeft),
                SidebarSide::Right => out.regions.push(Region::SidebarRight),
            }
        }
        if let Some(w) = width {
            out.width = w;
        }
        out
    }
}

/// A theme's declared layouts, plus where they came from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutSet {
    /// Layouts in declaration order.
    pub layouts: Vec<Layout>,
    /// True when the theme declared no layouts and these are the
    /// kernel defaults (§3.2) — the dashboard says so.
    #[serde(rename = "isKernelDefault")]
    pub is_kernel_default: bool,
    /// Non-fatal findings from parsing (warnings, not refusals).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<LayoutIssue>,
}

impl LayoutSet {
    pub fn find(&self, slug: &str) -> Option<&Layout> {
        self.layouts.iter().find(|l| l.slug == slug)
    }

    /// First layout whose `kinds` include `kind`.
    pub fn for_kind(&self, kind: &str) -> Option<&Layout> {
        self.layouts
            .iter()
            .find(|l| l.kinds.iter().any(|k| k == kind))
    }
}

/// The kernel default layouts (05 §3.2) — the same set the default
/// theme declares in its own `theme.json`.
pub fn kernel_default_layouts() -> Vec<Layout> {
    let grid = LayoutGrid::default();
    let bp = LayoutBreakpoints::default();
    vec![
        Layout {
            slug: "blog-home".to_string(),
            name: "Blog Home".to_string(),
            kinds: vec!["home".to_string(), "archive".to_string()],
            template: Some("home.html".to_string()),
            regions: vec![
                Region::Header,
                Region::Hero,
                Region::Content,
                Region::Footer,
            ],
            grid: grid.clone(),
            breakpoints: bp.clone(),
            width: LayoutWidth::Wide,
        },
        Layout {
            slug: "single-post".to_string(),
            name: "Single Post".to_string(),
            kinds: vec!["single".to_string()],
            template: Some("single.html".to_string()),
            regions: vec![
                Region::Header,
                Region::Content,
                Region::SidebarRight,
                Region::AfterContent,
                Region::Footer,
            ],
            grid: grid.clone(),
            breakpoints: bp.clone(),
            width: LayoutWidth::Narrow,
        },
        Layout {
            slug: "page".to_string(),
            name: "Page".to_string(),
            kinds: vec!["page".to_string()],
            template: Some("page.html".to_string()),
            regions: vec![Region::Header, Region::Content, Region::Footer],
            grid: grid.clone(),
            breakpoints: bp.clone(),
            width: LayoutWidth::Narrow,
        },
        Layout {
            slug: "landing".to_string(),
            name: "Landing".to_string(),
            kinds: vec!["page".to_string()],
            template: Some("page.html".to_string()),
            regions: vec![
                Region::Header,
                Region::Hero,
                Region::Content,
                Region::Footer,
            ],
            grid: grid.clone(),
            breakpoints: bp.clone(),
            width: LayoutWidth::Full,
        },
        Layout {
            slug: "search".to_string(),
            name: "Search".to_string(),
            kinds: vec!["search".to_string()],
            template: Some("search.html".to_string()),
            regions: vec![Region::Header, Region::Content, Region::Footer],
            grid: grid.clone(),
            breakpoints: bp.clone(),
            width: LayoutWidth::Wide,
        },
        Layout {
            slug: "not-found".to_string(),
            name: "Not Found".to_string(),
            kinds: vec!["404".to_string()],
            template: Some("404.html".to_string()),
            regions: vec![Region::Header, Region::Content, Region::Footer],
            grid: grid.clone(),
            breakpoints: bp.clone(),
            width: LayoutWidth::Narrow,
        },
    ]
}

pub fn kernel_default_set() -> LayoutSet {
    LayoutSet {
        layouts: kernel_default_layouts(),
        is_kernel_default: true,
        issues: vec![],
    }
}

fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && s
            .bytes()
            .next()
            .map(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            .unwrap_or(false)
        && s
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn css_length_ok(s: &str) -> bool {
    // A CSS length: digits (optionally one dot) + a unit. `0` bare is fine.
    let s = s.trim();
    if s == "0" {
        return true;
    }
    let (num, unit) = s.split_at(s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len()));
    !num.is_empty()
        && num
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.')
        && matches!(unit, "px" | "rem" | "em" | "%" | "vw" | "ch")
}

/// Parse one layout object (theme.json or manifest entry). `origin`
/// names the source for error messages (`"theme"` or `"plugin
/// <slug>"`). Returns the layout plus any findings; a layout with a
/// fatal finding (bad slug, unknown region, no content, no
/// header/footer) is returned as `None` with the finding recorded.
pub fn parse_layout(value: &Value, origin: &str) -> (Option<Layout>, Vec<LayoutIssue>) {
    let mut issues = Vec::new();
    let obj = match value.as_object() {
        Some(o) => o,
        None => {
            issues.push(issue(
                "manifest_bad_layout",
                format!("Layout in {origin} must be an object."),
            ));
            return (None, issues);
        }
    };
    let slug = obj
        .get("slug")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if !is_slug(&slug) {
        issues.push(issue(
            "manifest_bad_layout",
            format!("Layout in {origin} has a bad slug {slug:?} — expected ^[a-z0-9][a-z0-9-]{{0,62}}$."),
        ));
        return (None, issues);
    }
    if slug == "default" {
        issues.push(issue(
            "manifest_bad_layout",
            format!("Layout slug \"default\" in {origin} is reserved for the kernel."),
        ));
        return (None, issues);
    }
    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() || name.len() > 60 {
        issues.push(issue(
            "manifest_bad_layout",
            format!("Layout \"{slug}\" in {origin} needs a name of 1–60 chars."),
        ));
        return (None, issues);
    }
    let kinds: Vec<String> = obj
        .get("kinds")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    if kinds.is_empty() {
        issues.push(issue(
            "manifest_bad_layout",
            format!("Layout \"{slug}\" in {origin} declares no kinds."),
        ));
        return (None, issues);
    }
    for kind in &kinds {
        if !LAYOUT_KINDS.contains(&kind.as_str()) {
            issues.push(issue(
                "manifest_bad_layout",
                format!("Layout \"{slug}\" in {origin} has unknown kind \"{kind}\"."),
            ));
            return (None, issues);
        }
    }
    let template = obj
        .get("template")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if let Some(t) = &template {
        if t.is_empty() || !t.ends_with(".html") || t.contains('/') || t.contains('\\') {
            issues.push(issue(
                "manifest_bad_layout",
                format!("Layout \"{slug}\" in {origin} has a bad template {t:?} — expected a file name like \"single.html\"."),
            ));
            return (None, issues);
        }
    }
    let region_names: Vec<String> = obj
        .get("regions")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    if region_names.is_empty() {
        issues.push(issue(
            "layout_regions_missing",
            format!("Layout \"{slug}\" in {origin} declares no regions."),
        ));
        return (None, issues);
    }
    let mut regions: Vec<Region> = Vec::new();
    for name in &region_names {
        match Region::parse(name) {
            Some(r) => {
                if !regions.contains(&r) {
                    regions.push(r);
                }
            }
            None => {
                issues.push(issue(
                    "layout_region_unknown",
                    format!("Layout \"{slug}\" in {origin} declares unknown region \"{name}\"."),
                ));
                return (None, issues);
            }
        }
    }
    let content_count = regions.iter().filter(|r| **r == Region::Content).count();
    if content_count != 1 {
        issues.push(issue(
            "layout_no_content",
            format!("Layout \"{slug}\" in {origin} must declare exactly one \"content\" region."),
        ));
        return (None, issues);
    }
    if !regions.contains(&Region::Header) || !regions.contains(&Region::Footer) {
        issues.push(issue(
            "layout_regions_missing",
            format!("Layout \"{slug}\" in {origin} must declare \"header\" and \"footer\" regions."),
        ));
        return (None, issues);
    }
    let mut grid = LayoutGrid::default();
    if let Some(g) = obj.get("grid").and_then(|v| v.as_object()) {
        if let Some(c) = g.get("columns").and_then(|v| v.as_u64()) {
            if c < 1 || c > 12 {
                issues.push(issue(
                    "manifest_bad_layout",
                    format!("Layout \"{slug}\" in {origin}: grid.columns must be 1–12."),
                ));
                return (None, issues);
            }
            grid.columns = c as u8;
        }
        for (key, field) in [
            ("gap", &mut grid.gap),
            ("maxWidth", &mut grid.max_width),
            ("wideMaxWidth", &mut grid.wide_max_width),
        ] {
            if let Some(s) = g.get(key).and_then(|v| v.as_str()) {
                if !css_length_ok(s) {
                    issues.push(issue(
                        "manifest_bad_layout",
                        format!("Layout \"{slug}\" in {origin}: grid.{key} {s:?} is not a CSS length."),
                    ));
                    return (None, issues);
                }
                *field = s.to_string();
            }
        }
    }
    let mut breakpoints = LayoutBreakpoints::default();
    if let Some(b) = obj.get("breakpoints").and_then(|v| v.as_object()) {
        if let Some(p) = b.get("phone").and_then(|v| v.as_u64()) {
            if p != 0 {
                issues.push(issue(
                    "manifest_bad_layout",
                    format!("Layout \"{slug}\" in {origin}: breakpoints.phone must be 0 (phone-first)."),
                ));
                return (None, issues);
            }
            breakpoints.phone = 0;
        }
        if let Some(t) = b.get("tablet").and_then(|v| v.as_u64()) {
            if t != 640 {
                issues.push(issue(
                    "layout_breakpoint_mismatch",
                    format!("Layout \"{slug}\" in {origin}: breakpoints.tablet is {t}, expected 640 (P0 token)."),
                ));
            }
            breakpoints.tablet = t as u16;
        }
        if let Some(d) = b.get("desktop").and_then(|v| v.as_u64()) {
            if d != 1024 {
                issues.push(issue(
                    "layout_breakpoint_mismatch",
                    format!("Layout \"{slug}\" in {origin}: breakpoints.desktop is {d}, expected 1024 (P0 token)."),
                ));
            }
            breakpoints.desktop = d as u16;
        }
    }
    let mut width = LayoutWidth::Narrow;
    if let Some(w) = obj.get("width").and_then(|v| v.as_str()) {
        match LayoutWidth::parse(w) {
            Some(parsed) => width = parsed,
            None => {
                issues.push(issue(
                    "manifest_bad_layout",
                    format!("Layout \"{slug}\" in {origin}: width {w:?} must be narrow, wide or full."),
                ));
                return (None, issues);
            }
        }
    }
    (
        Some(Layout {
            slug,
            name,
            kinds,
            template,
            regions,
            grid,
            breakpoints,
            width,
        }),
        issues,
    )
}

/// Parse a theme's `wordless.layouts` from its parsed `theme.json`
/// value. A theme with no `wordless.layouts` (or an empty array) gets
/// the kernel defaults with a `theme_layouts_missing` warning issue —
/// never a refusal (05 §12).
pub fn parse_theme_layouts(theme_json: &Value) -> LayoutSet {
    let wordless = theme_json
        .get("wordless")
        .and_then(|v| v.as_object());
    let declared = wordless
        .and_then(|w| w.get("layouts"))
        .and_then(|v| v.as_array());
    let Some(declared) = declared else {
        let mut set = kernel_default_set();
        set.issues.push(issue(
            "theme_layouts_missing",
            "This theme declares no layouts — using the kernel defaults.".to_string(),
        ));
        return set;
    };
    if declared.is_empty() {
        let mut set = kernel_default_set();
        set.issues.push(issue(
            "theme_layouts_missing",
            "This theme declares an empty layouts list — using the kernel defaults.".to_string(),
        ));
        return set;
    }
    let mut layouts = Vec::new();
    let mut issues = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for entry in declared {
        let (parsed, mut entry_issues) = parse_layout(entry, "theme");
        issues.append(&mut entry_issues);
        if let Some(layout) = parsed {
            if seen.contains(&layout.slug) {
                issues.push(issue(
                    "manifest_bad_layout",
                    format!("Duplicate layout slug \"{}\" in theme.", layout.slug),
                ));
                continue;
            }
            seen.push(layout.slug.clone());
            layouts.push(layout);
        }
    }
    if layouts.is_empty() {
        // Every declared layout failed: fall back to the kernel
        // defaults rather than leaving the site with no layout at all.
        let mut set = kernel_default_set();
        set.issues.extend(issues);
        set.issues.push(issue(
            "theme_layouts_missing",
            "No declared layout was valid — using the kernel defaults.".to_string(),
        ));
        return set;
    }
    // Warning, not a refusal: no declared layout covers single/page.
    let covers_single = layouts.iter().any(|l| l.kinds.iter().any(|k| k == "single"));
    let covers_page = layouts.iter().any(|l| l.kinds.iter().any(|k| k == "page"));
    if !covers_single || !covers_page {
        issues.push(issue(
            "layout_kind_uncovered",
            format!(
                "No declared layout covers {} — the kernel default covers it.",
                if !covers_single && !covers_page {
                    "single or page"
                } else if !covers_single {
                    "single"
                } else {
                    "page"
                }
            ),
        ));
    }
    // Warning when a layout's narrow width disagrees with the theme's
    // own contentSize (05 §3.1).
    if let Some(content_size) = theme_json
        .pointer("/settings/layout/contentSize")
        .and_then(|v| v.as_str())
    {
        for layout in &layouts {
            if layout.grid.max_width != content_size {
                issues.push(issue(
                    "layout_width_mismatch",
                    format!(
                        "Layout \"{}\" grid.maxWidth is {}, but the theme contentSize is {}.",
                        layout.slug, layout.grid.max_width, content_size
                    ),
                ));
            }
        }
    }
    LayoutSet {
        layouts,
        is_kernel_default: false,
        issues,
    }
}

/// The per-page layout choice stored in `_wl_layout` postmeta
/// (05 §5). Serialised as a JSON string by the admin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageLayoutChoice {
    /// Layout slug, or `None` for "the kind default".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// Sidebar override; `None` = the layout's own sidebar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar: Option<SidebarSide>,
    /// Width override; `None` = the layout's own width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<LayoutWidth>,
}

impl Default for PageLayoutChoice {
    fn default() -> Self {
        PageLayoutChoice {
            layout: None,
            sidebar: None,
            width: None,
        }
    }
}

impl PageLayoutChoice {
    /// Parse the `_wl_layout` postmeta value leniently: an invalid
    /// value is `None` (kind default applies, never a 500 — 05 §5).
    /// Accepts a JSON object, or a JSON string holding one (the meta
    /// endpoint stores strings, so the admin double-encodes).
    pub fn parse_lenient(raw: &str) -> Option<PageLayoutChoice> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let first: Value = serde_json::from_str(trimmed).ok()?;
        let obj = match &first {
            Value::Object(_) => first,
            Value::String(s) => serde_json::from_str::<Value>(s).ok()?,
            _ => return None,
        };
        let parsed: PageLayoutChoice = serde_json::from_value(obj).ok()?;
        // Reject a choice that names nothing at all.
        if parsed.layout.is_none() && parsed.sidebar.is_none() && parsed.width.is_none() {
            return None;
        }
        // A layout slug must be slug-shaped; anything else is ignored.
        if let Some(slug) = &parsed.layout {
            if !is_slug(slug) {
                return None;
            }
        }
        Some(parsed)
    }

    /// Serialise for storage in postmeta (a JSON string).
    pub fn to_meta_value(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_layout() -> Value {
        json!({
            "slug": "single-post",
            "name": "Single Post",
            "kinds": ["single"],
            "template": "single.html",
            "regions": ["header", "content", "sidebar-right", "after-content", "footer"],
            "grid": { "columns": 12, "gap": "24px", "maxWidth": "720px", "wideMaxWidth": "1140px" },
            "breakpoints": { "phone": 0, "tablet": 640, "desktop": 1024 },
            "width": "narrow"
        })
    }

    #[test]
    fn parses_a_well_formed_layout() {
        let (layout, issues) = parse_layout(&sample_layout(), "theme");
        assert!(issues.is_empty(), "{issues:?}");
        let layout = layout.expect("layout");
        assert_eq!(layout.slug, "single-post");
        assert_eq!(layout.sidebar(), SidebarSide::Right);
        assert_eq!(layout.width, LayoutWidth::Narrow);
        assert_eq!(
            layout.ordered_regions(),
            vec![
                Region::Header,
                Region::Content,
                Region::SidebarRight,
                Region::AfterContent,
                Region::Footer
            ]
        );
    }

    #[test]
    fn sidebar_alias_normalises_to_right() {
        let mut v = sample_layout();
        v["regions"] = json!(["header", "content", "sidebar", "footer"]);
        let (layout, _) = parse_layout(&v, "theme");
        assert_eq!(layout.unwrap().sidebar(), SidebarSide::Right);
    }

    #[test]
    fn unknown_region_is_a_fatal_finding() {
        let mut v = sample_layout();
        v["regions"] = json!(["header", "content", "promo", "footer"]);
        let (layout, issues) = parse_layout(&v, "theme");
        assert!(layout.is_none());
        assert!(issues.iter().any(|i| i.code == "layout_region_unknown"));
    }

    #[test]
    fn missing_content_and_missing_header_fail() {
        let mut v = sample_layout();
        v["regions"] = json!(["header", "footer"]);
        let (_, issues) = parse_layout(&v, "theme");
        assert!(issues.iter().any(|i| i.code == "layout_no_content"));
        let mut v2 = sample_layout();
        v2["regions"] = json!(["content", "footer"]);
        let (_, issues) = parse_layout(&v2, "theme");
        assert!(issues.iter().any(|i| i.code == "layout_regions_missing"));
    }

    #[test]
    fn phone_breakpoint_must_be_zero() {
        let mut v = sample_layout();
        v["breakpoints"]["phone"] = json!(320);
        let (_, issues) = parse_layout(&v, "theme");
        assert!(issues.iter().any(|i| i.code == "manifest_bad_layout"));
    }

    #[test]
    fn non_p0_breakpoints_are_warnings_not_refusals() {
        let mut v = sample_layout();
        v["breakpoints"]["tablet"] = json!(768);
        let (layout, issues) = parse_layout(&v, "theme");
        assert!(layout.is_some());
        assert!(issues.iter().any(|i| i.code == "layout_breakpoint_mismatch"));
    }

    #[test]
    fn theme_without_layouts_gets_kernel_defaults_with_warning() {
        let set = parse_theme_layouts(&json!({"version": 3}));
        assert!(set.is_kernel_default);
        assert_eq!(set.layouts.len(), 6);
        assert!(set.issues.iter().any(|i| i.code == "theme_layouts_missing"));
    }

    #[test]
    fn theme_with_an_invalid_layout_falls_back_to_defaults() {
        let set = parse_theme_layouts(&json!({
            "wordless": { "layouts": [{ "slug": "bad slug!", "name": "Bad", "kinds": ["single"], "regions": ["header", "content", "footer"] }] }
        }));
        assert!(set.is_kernel_default);
        assert!(set.issues.iter().any(|i| i.code == "manifest_bad_layout"));
    }

    #[test]
    fn overrides_replace_sidebar_and_width() {
        let (layout, _) = parse_layout(&sample_layout(), "theme");
        let layout = layout.unwrap();
        let over = layout.with_overrides(Some(SidebarSide::Left), Some(LayoutWidth::Full));
        assert_eq!(over.sidebar(), SidebarSide::Left);
        assert_eq!(over.width, LayoutWidth::Full);
        assert!(!over.regions.contains(&Region::SidebarRight));
        let none = layout.with_overrides(Some(SidebarSide::None), None);
        assert_eq!(none.sidebar(), SidebarSide::None);
        assert_eq!(none.width, LayoutWidth::Narrow);
    }

    #[test]
    fn page_layout_choice_parses_leniently() {
        let c = PageLayoutChoice::parse_lenient(
            r#"{"layout":"landing","sidebar":"right","width":"wide"}"#,
        )
        .unwrap();
        assert_eq!(c.layout.as_deref(), Some("landing"));
        assert_eq!(c.sidebar, Some(SidebarSide::Right));
        assert_eq!(c.width, Some(LayoutWidth::Wide));
        // Double-encoded (what the meta endpoint stores).
        let double = serde_json::to_string(&c.to_meta_value()).unwrap();
        assert!(PageLayoutChoice::parse_lenient(&double).is_some());
        // Garbage never panics and never resolves.
        assert!(PageLayoutChoice::parse_lenient("not json").is_none());
        assert!(PageLayoutChoice::parse_lenient(r#"{"layout":"BAD SLUG"}"#).is_none());
        assert!(PageLayoutChoice::parse_lenient("{}").is_none());
    }
}
