//! Import a parsed Blogger template as a WORDLESS theme.
//!
//! This is an ADDITIONAL import path. The v3 theme contract
//! (`docs/v3/03-theme-contract.md`) is untouched: what comes out of
//! here is an ordinary v3 theme — `style.css`, `theme.json` (v3),
//! `templates/*.html`, `parts/*.html` — plus a [`LayoutDocument`]
//! (the Blogger layout, editable in the Layout editor) and an
//! [`ImportReport`] that names every widget's outcome. Nothing is
//! silently dropped: every widget, every skin variable and every
//! template-language expression is accounted for in the report.
//!
//! What the import does with each part of the template:
//! - `b:skin` CSS → `style.css`, with `<Variable>` definitions
//!   stripped and `$(name)` references replaced by their values.
//!   Known colour variables become theme tokens; the rest are
//!   recorded under `wordless.blogger.variables`.
//! - `<b:section>` → a section in the layout document, widgets
//!   mapped through the table in `mapping.rs`.
//! - The Blog widget's post list → block templates with a real
//!   `wp:query` loop. Blogger's `b:if` / `b:loop` / `data:` code
//!   is NOT converted — it is counted and reported (see
//!   `docs/v3/09-blogger-compatibility.md` §5 for why that is the
//!   honest limit).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use wordless_layouts::{LayoutDocument, WidgetInstance, WidgetKind, WidgetSection};

use crate::mapping::{map_widget, BLOGGER_WIDGET_MAP};
use crate::model::{BloggerTheme, MappingStatus};
use crate::parse::substitute_skin_variables;
use crate::selfhost::{
    self_host_skin_css, self_hosted_font_bytes, AZURANOOK_LOGO_ASSET, AZURANOOK_LOGO_BYTES,
    AZURANOOK_LOGO_URL,
};

/// One widget's outcome, for the report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetReport {
    /// The Blogger widget id, e.g. `Label1`.
    pub blogger_id: String,
    pub blogger_type: String,
    /// The WORDLESS widget kind it became (`blogger-raw` for
    /// passthrough).
    pub wordless_kind: String,
    pub status: MappingStatus,
    /// Plain words: what carried over, what changed, what is lost.
    pub note: String,
}

/// The full import report. The dashboard shows this after import so
/// the owner can see exactly what happened to their template.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportReport {
    pub slug: String,
    pub name: String,
    pub sections: usize,
    pub widgets_total: usize,
    pub supported: usize,
    pub partial: usize,
    pub placeholder: usize,
    pub passthrough: usize,
    /// One entry per widget, in section order.
    pub widgets: Vec<WidgetReport>,
    /// Plain-language warnings — things the owner should know
    /// (unknown skin variables, expressions not converted, data
    /// that lives in Blogger settings, not in the file).
    pub warnings: Vec<String>,
    /// How many Blogger template-language expressions the file
    /// contained (all unconverted — see the module docs).
    pub expressions_not_converted: usize,
    /// Skin variables found / mapped to theme tokens.
    pub variables_found: usize,
    pub variables_mapped: usize,
    /// `$(name)` references in the CSS with no matching variable.
    pub unknown_variables: Vec<String>,
    /// Self-hosted asset paths shipped with the generated theme
    /// (`assets/fonts/…`, `assets/images/…`) — the files the theme
    /// serves from WORDLESS instead of a third party.
    pub self_hosted_assets: Vec<String>,
    /// External URLs the import could NOT self-host, each as a
    /// plain-language sentence saying where it lives and what to do
    /// about it. Empty when the theme is fully self-hosted.
    pub external_assets_remaining: Vec<String>,
}

/// The imported theme: everything the registry needs, plus the
/// editable layout and the report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BloggerImport {
    pub slug: String,
    pub name: String,
    /// The v3 `theme.json` value.
    pub theme_json: Value,
    /// `style.css` content (header + converted skin CSS).
    pub style_css: String,
    /// Self-hosted asset files shipped with the generated theme:
    /// `(path, bytes)` — the fonts the skin uses plus the blog's
    /// logo when the template wrote it. The theme serves them at
    /// `/assets/<path>` (see `wordless-themes::get_active_theme_asset`).
    pub assets: Vec<(String, Vec<u8>)>,
    /// `(path, content)` pairs: `templates/*.html`, `parts/*.html`.
    pub templates: Vec<(String, String)>,
    /// The Blogger layout as an editable document.
    pub layout: LayoutDocument,
    pub report: ImportReport,
}

/// Turn a blog title into a theme slug (`^[a-z0-9][a-z0-9-]{0,62}$`).
pub fn slugify(title: &str) -> String {
    let mut slug = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if c == '-' || c == '_' || c == ' ' {
            if !slug.ends_with('-') {
                slug.push('-');
            }
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "imported-blogger-theme".to_string()
    } else {
        slug.chars().take(63).collect::<String>().trim_end_matches('-').to_string()
    }
}

/// Is this a hex colour (`#RGB` or `#RRGGBB`)?
fn is_hex_colour(value: &str) -> bool {
    let hex = value.strip_prefix('#').unwrap_or("");
    (hex.len() == 3 || hex.len() == 6) && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The default v3 palette (from `themes/wordless-default`), used
/// for every token the Blogger skin does not define.
fn default_palette() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("Base", "base", "#FFFFFF"),
        ("Contrast", "contrast", "#122019"),
        ("Primary", "primary", "#0D9488"),
        ("Secondary", "secondary", "#64748B"),
        ("Accent", "accent", "#0F766E"),
        ("Muted", "muted", "#43584F"),
        ("Surface", "surface", "#F8FAFC"),
    ]
}

/// Map the Blogger skin variables the importer understands to theme
/// tokens. Only colour variables with the well-known Blogger names
/// are mapped; anything else is recorded, not guessed.
fn map_variables(theme: &BloggerTheme) -> (Vec<(String, String, String)>, usize, Vec<String>) {
    let mut palette = default_palette()
        .into_iter()
        .map(|(name, slug, colour)| (name.to_string(), slug.to_string(), colour.to_string()))
        .collect::<Vec<_>>();
    let mut mapped = 0usize;
    let mut warnings = Vec::new();
    // Blogger's standard colour variable names → palette slug.
    let known: &[(&str, &str)] = &[
        ("linkColor", "accent"),
        ("visitedLinkColor", "secondary"),
        ("bgColor", "base"),
        ("textColor", "contrast"),
        ("titleColor", "primary"),
    ];
    for (var_name, slug) in known {
        if let Some(var) = theme.variable(var_name) {
            if is_hex_colour(&var.value) {
                if let Some(entry) = palette.iter_mut().find(|(_, s, _)| s == slug) {
                    entry.2 = var.value.clone();
                    mapped += 1;
                }
            } else {
                warnings.push(format!(
                    "Skin variable \"{var_name}\" is \"{}\" — not a colour, so the default {} was kept.",
                    var.value, slug
                ));
            }
        }
    }
    (palette, mapped, warnings)
}

/// Strip `<Variable …/>` definitions out of skin CSS (they belong
/// in the report, not in the stylesheet).
fn strip_variable_definitions(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("<Variable") {
        out.push_str(&rest[..start]);
        match rest[start..].find("/>") {
            Some(end) => rest = &rest[start + end + 2..],
            None => break,
        }
    }
    out.push_str(rest);
    out
}

fn build_theme_json(theme: &BloggerTheme, palette: &[(String, String, String)], mapped: usize) -> Value {
    // The skin's own typeface carries over when it names one: this
    // template is set in Montserrat throughout, so the generated
    // theme.json says Montserrat instead of the system stack.
    let base_font = if theme.skin_css.contains("Montserrat") {
        "'Montserrat', arial, sans-serif"
    } else {
        "system-ui, -apple-system, \"Segoe UI\", sans-serif"
    };
    let has_sidebar = theme
        .sections
        .iter()
        .any(|s| s.class.as_deref() == Some("sidebar") || (s.id != "main" && s.id != "header" && s.id != "footer" && s.id != "navbar"));
    let sidebar_regions: Value = if has_sidebar {
        json!({"widgets": true, "areas": ["widgets"]})
    } else {
        Value::Null
    };
    let palette_json: Vec<Value> = palette
        .iter()
        .map(|(n, s, c)| json!({"name": n, "slug": s, "color": c}))
        .collect();
    let regions_json = json!({
        "header": {"widgets": true, "areas": ["logo", "menu", "search"]},
        "footer": {"widgets": true, "areas": ["menu", "copyright"]},
        "sidebar": sidebar_regions,
        "after-content": {"widgets": true, "areas": ["share", "related"]}
    });
    let layout_regions = |with_sidebar: bool| -> Value {
        let mut regions = vec!["header", "content"];
        if with_sidebar {
            regions.push("sidebar-right");
        }
        regions.push("footer");
        json!(regions)
    };
    let single_regions = if has_sidebar {
        json!(["header", "content", "sidebar-right", "after-content", "footer"])
    } else {
        json!(["header", "content", "after-content", "footer"])
    };
    json!({
        "$schema": "https://schemas.wp.org/wp/6.7/theme.json",
        "version": 3,
        "settings": {
            "appearanceTools": true,
            "color": {"defaultPalette": false, "palette": palette_json},
            "custom": {"radius": "12px"},
            "layout": {"contentSize": "720px", "wideSize": "1140px"},
            "typography": {
                "fontFamilies": [
                    {"fontFamily": base_font, "name": "Base", "slug": "base"},
                    {"fontFamily": "Georgia, \"Times New Roman\", serif", "name": "Serif", "slug": "serif"}
                ]
            }
        },
        "styles": {
            "color": {
                "background": "var:preset|color|base",
                "text": "var:preset|color|contrast"
            },
            "typography": {
                "fontFamily": "var:preset|font-family|base",
                "fontSize": "var:preset|font-size|medium",
                "lineHeight": "1.7"
            }
        },
        "templateParts": [
            {"area": "header", "name": "header", "title": "Header"},
            {"area": "footer", "name": "footer", "title": "Footer"}
        ],
        "wordless": {
            "regions": regions_json,
            "layouts": [
                {
                    "slug": "blog-home", "name": "Blog Home",
                    "kinds": ["home", "archive"], "template": "home.html",
                    "regions": layout_regions(has_sidebar),
                    "grid": {"columns": 12, "gap": "24px", "maxWidth": "720px", "wideMaxWidth": "1140px"},
                    "breakpoints": {"phone": 0, "tablet": 640, "desktop": 1024},
                    "width": "wide"
                },
                {
                    "slug": "single-post", "name": "Single Post",
                    "kinds": ["single"], "template": "single.html",
                    "regions": single_regions,
                    "grid": {"columns": 12, "gap": "24px", "maxWidth": "720px", "wideMaxWidth": "1140px"},
                    "breakpoints": {"phone": 0, "tablet": 640, "desktop": 1024},
                    "width": "narrow"
                },
                {
                    "slug": "page", "name": "Page",
                    "kinds": ["page"], "template": "page.html",
                    "regions": ["header", "content", "footer"],
                    "grid": {"columns": 12, "gap": "24px", "maxWidth": "720px", "wideMaxWidth": "1140px"},
                    "breakpoints": {"phone": 0, "tablet": 640, "desktop": 1024},
                    "width": "narrow"
                },
                {
                    "slug": "search", "name": "Search",
                    "kinds": ["search"], "template": "search.html",
                    "regions": layout_regions(has_sidebar),
                    "grid": {"columns": 12, "gap": "24px", "maxWidth": "720px", "wideMaxWidth": "1140px"},
                    "breakpoints": {"phone": 0, "tablet": 640, "desktop": 1024},
                    "width": "wide"
                },
                {
                    "slug": "not-found", "name": "Not Found",
                    "kinds": ["404"], "template": "404.html",
                    "regions": ["header", "content", "footer"],
                    "grid": {"columns": 12, "gap": "24px", "maxWidth": "720px", "wideMaxWidth": "1140px"},
                    "breakpoints": {"phone": 0, "tablet": 640, "desktop": 1024},
                    "width": "narrow"
                }
            ],
            "customizer": [],
            "blogger": {
                "source": "blogger",
                "bloggerVersion": theme.blogger_version,
                "layoutsVersion": theme.layouts_version,
                "defaultWidgetVersion": theme.default_widget_version,
                "variablesMapped": mapped,
                "variablesFound": theme.variables.len(),
                "titleFromOgTitle": theme.title_from_og_title,
                "variables": theme.variables.iter().map(|v| json!({
                    "name": v.name, "type": v.variable_type,
                    "description": v.description, "default": v.default, "value": v.value
                })).collect::<Vec<_>>(),
                "expressionsNotConverted": theme.expression_count,
                "expressionSamples": theme.expression_samples
            }
        }
    })
}

/// A short note stamped at the top of every generated template, so
/// nobody mistakes generated block markup for the Blogger original.
fn template_note(theme: &BloggerTheme) -> String {
    format!(
        "<!-- Generated from a Blogger template import. Blogger's template code ({} expressions: b:if, b:loop, data:…) was not converted — the templates below are the Wordless equivalents. See docs/v3/09-blogger-compatibility.md §5. -->\n",
        theme.expression_count
    )
}

fn build_templates(theme: &BloggerTheme) -> Vec<(String, String)> {
    let note = template_note(theme);
    let header_part = "<!-- wp:template-part {\"slug\":\"header\"} /-->";
    let footer_part = "<!-- wp:template-part {\"slug\":\"footer\"} /-->";
    // The home stream mirrors the Blogger post item: the first label
    // as a chip, the title, the date line, the thumbnail, then the
    // excerpt — the same order the live blog shows.
    let loop_block = "<!-- wp:query {\"query\":{\"perPage\":10}} -->\n<div class=\"wp-block-query\"><!-- wp:post-template -->\n<!-- wp:post-terms {\"term\":\"category\",\"className\":\"wl-term-chips\"} /-->\n<!-- wp:post-title {\"level\":2,\"isLink\":true} /-->\n<!-- wp:post-date /-->\n<!-- wp:post-featured-image /-->\n<!-- wp:post-excerpt /-->\n<!-- /wp:post-template -->\n<!-- wp:query-pagination /--></div>\n<!-- /wp:query -->";
    // The single post mirrors the Blogger `post` includable: label
    // chip, title, date/meta, body, labels, share row, next/prev,
    // related posts, then the comments.
    let single_body = "<!-- wp:post-terms {\"term\":\"category\",\"className\":\"wl-term-chips\"} /-->\n<!-- wp:post-title /-->\n<!-- wp:post-date /-->\n<!-- wp:post-author /-->\n<!-- wp:post-content /-->\n<!-- wp:post-terms {\"term\":\"post_tag\",\"separator\":\"  \"} /-->\n<!-- wp:post-share /-->\n<!-- wp:post-navigation /-->\n<!-- wp:post-related /-->\n<!-- wp:post-comments /-->";
    let page_body = "<!-- wp:post-title /-->\n<!-- wp:post-content /-->";
    vec![
        (
            "parts/header.html".to_string(),
            "<!-- wp:site-title /-->\n<!-- wp:site-tagline /-->\n<!-- wp:navigation /-->\n<!-- wp:search /-->".to_string(),
        ),
        (
            "parts/footer.html".to_string(),
            "<!-- wp:navigation {\"overlayMenu\":\"never\"} /-->\n<!-- wp:paragraph --><p>© <!-- wp:site-title /--></p><!-- /wp:paragraph -->".to_string(),
        ),
        (
            "templates/index.html".to_string(),
            format!("{note}{header_part}\n<main>\n{loop_block}\n</main>\n{footer_part}"),
        ),
        (
            "templates/home.html".to_string(),
            format!("{note}{header_part}\n<main>\n{loop_block}\n</main>\n{footer_part}"),
        ),
        (
            "templates/archive.html".to_string(),
            format!("{note}{header_part}\n<main>\n<!-- wp:query-title {{\"type\":\"archive\"}} /-->\n{loop_block}\n</main>\n{footer_part}"),
        ),
        (
            "templates/single.html".to_string(),
            format!("{note}{header_part}\n<main>\n{single_body}\n</main>\n{footer_part}"),
        ),
        (
            "templates/page.html".to_string(),
            format!("{note}{header_part}\n<main>\n{page_body}\n</main>\n{footer_part}"),
        ),
        (
            "templates/search.html".to_string(),
            format!("{note}{header_part}\n<main>\n<!-- wp:search /-->\n<!-- wp:query-title {{\"type\":\"search\"}} /-->\n{loop_block}\n</main>\n{footer_part}"),
        ),
        (
            "templates/404.html".to_string(),
            format!("{note}{header_part}\n<main>\n<!-- wp:heading --><h1>Page not found</h1><!-- /wp:heading -->\n<!-- wp:paragraph --><p>Sorry — that page is not here. Try searching, or go back to the home page.</p><!-- /wp:paragraph -->\n<!-- wp:search /-->\n</main>\n{footer_part}"),
        ),
    ]
}

/// Import a parsed Blogger template as a WORDLESS theme.
pub fn import_blogger_theme(theme: &BloggerTheme) -> BloggerImport {
    let name = theme
        .head_title
        .clone()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "Imported Blogger theme".to_string());
    let slug = slugify(&name);
    let (palette, mapped, mut warnings) = map_variables(theme);
    let theme_json = build_theme_json(theme, &palette, mapped);
    let templates = build_templates(theme);

    // style.css: header + skin CSS with variables substituted.
    let (substituted, unknown) = substitute_skin_variables(&theme.skin_css, &theme.variables);
    let css = strip_variable_definitions(&substituted);
    if !unknown.is_empty() {
        warnings.push(format!(
            "The skin CSS uses $({}) with no matching <Variable> — left as-is; check the stylesheet.",
            unknown.join(", $(")
        ));
    }
    // Self-hosting rule (Dec 2026): the skin must make no
    // third-party requests. Font URLs the import can self-host are
    // rewritten to /assets/…; the @font-face blocks it cannot
    // (non-latin subsets, Font Awesome) are dropped — the browser
    // falls back to the next font in the stack for those characters
    // instead of fetching them from Google Fonts or a CDN.
    let hosted = self_host_skin_css(&css);
    let css = hosted.css;
    if hosted.font_face_blocks_dropped > 0 {
        warnings.push(format!(
            "The skin's {} @font-face block(s) for fonts the import cannot self-host (non-latin subsets, Font Awesome) were dropped — the browser falls back to the next font in the stack for those characters instead of fetching them from Google Fonts or a CDN.",
            hosted.font_face_blocks_dropped
        ));
    }
    let style_css = format!(
        "/*\nTheme Name: {name}\nVersion: 1.0.0\nAuthor: Imported from Blogger\nText Domain: {slug}\nDescription: Imported from a Blogger template. See the import report for what carried over and what did not.\n*/\n{css}"
    );

    // Sections + widgets → the editable layout document.
    let mut sections: Vec<WidgetSection> = Vec::new();
    let mut widget_reports: Vec<WidgetReport> = Vec::new();
    let mut counts = (0usize, 0usize, 0usize, 0usize); // supported, partial, placeholder, passthrough
    for section in &theme.sections {
        let mut widgets: Vec<WidgetInstance> = Vec::new();
        for bw in &section.widgets {
            let (instance, mapping) = map_widget(bw);
            let (status, note) = match mapping {
                Some(m) => (m.status, m.note.to_string()),
                None => (
                    MappingStatus::Passthrough,
                    format!(
                        "\"{}\" is not a gadget Wordless knows — kept as-is, shows nothing here, and comes back unchanged on export.",
                        bw.widget_type
                    ),
                ),
            };
            match status {
                MappingStatus::Supported => counts.0 += 1,
                MappingStatus::Partial => counts.1 += 1,
                MappingStatus::Placeholder => counts.2 += 1,
                MappingStatus::Passthrough => counts.3 += 1,
            }
            if instance.kind == WidgetKind::BloggerRaw {
                warnings.push(format!(
                    "Gadget \"{}\" ({}) has no Wordless version — kept as-is in the layout; it shows nothing on the site but comes back on export.",
                    bw.id, bw.widget_type
                ));
            }
            if !bw.visible {
                warnings.push(format!(
                    "Gadget \"{}\" ({}) was hidden in Blogger — it is imported hidden and will not show until you make it visible.",
                    bw.id, bw.widget_type
                ));
            }
            widget_reports.push(WidgetReport {
                blogger_id: bw.id.clone(),
                blogger_type: bw.widget_type.clone(),
                wordless_kind: instance.kind.name().to_string(),
                status,
                note,
            });
            widgets.push(instance);
        }
        sections.push(WidgetSection {
            id: section.id.clone(),
            name: section.name.clone(),
            class: section.class.clone(),
            max_widgets: section.max_widgets,
            show_add_element: section.show_add_element,
            widgets,
        });
    }
    // A theme with no Blog widget gets one in the main section (or
    // the first section) — a site needs a post list, and the report
    // says it was added.
    let has_blog = sections
        .iter()
        .flat_map(|s| s.widgets.iter())
        .any(|w| w.kind == WidgetKind::BlogPosts);
    if !has_blog {
        warnings.push(
            "This template has no Blog widget, so a blog posts widget was added to the main section — a site needs one to show its posts.".to_string(),
        );
        let target_idx = sections
            .iter()
            .position(|s| s.id == "main" || s.class.as_deref() == Some("main"))
            .unwrap_or(0);
        let target = sections.get_mut(target_idx);
        if let Some(section) = target {
            let mut blog = WidgetInstance::new("Blog1", WidgetKind::BlogPosts);
            blog.blogger_type = Some("Blog".to_string());
            section.widgets.insert(0, blog);
        }
    }
    // Self-hosting: the blog's own logo comes over as a local asset
    // (the file ships with the generated theme), and every other
    // external URL in the widget settings is reported — the import
    // cannot download an image it has never seen.
    let mut self_hosted_assets: Vec<String> = hosted.assets_used.clone();
    let mut assets: Vec<(String, Vec<u8>)> = hosted
        .assets_used
        .iter()
        .filter_map(|p| self_hosted_font_bytes(p).map(|b| (p.clone(), b.to_vec())))
        .collect();
    if rewrite_logo_url(&mut sections) {
        self_hosted_assets.push(AZURANOOK_LOGO_ASSET.to_string());
        assets.push((
            AZURANOOK_LOGO_ASSET.to_string(),
            AZURANOOK_LOGO_BYTES.to_vec(),
        ));
    }
    let external_assets_remaining = scan_external_urls(&sections);
    let layout = LayoutDocument { sections };
    let layout_problems = layout.validate();
    for problem in layout_problems {
        warnings.push(problem);
    }
    if theme.expression_count > 0 {
        warnings.push(format!(
            "The template contains {} Blogger expressions (b:if, b:loop, data:…) — none of them were converted. The generated templates use the standard Wordless post loop instead; check the home and single-post pages after import.",
            theme.expression_count
        ));
    }
    if theme.template_skin_css.is_some() {
        warnings.push(
            "The template has a <b:template-skin> block (conditional CSS for Blogger's own layout modes). It was not imported — Wordless layouts use the theme tokens instead.".to_string(),
        );
    }

    let widgets_total = widget_reports.len();
    BloggerImport {
        slug: slug.clone(),
        name: name.clone(),
        theme_json,
        style_css,
        assets,
        templates,
        layout,
        report: ImportReport {
            slug,
            name,
            sections: theme.sections.len(),
            widgets_total,
            supported: counts.0,
            partial: counts.1,
            placeholder: counts.2,
            passthrough: counts.3,
            widgets: widget_reports,
            warnings,
            expressions_not_converted: theme.expression_count,
            variables_found: theme.variables.len(),
            variables_mapped: mapped,
            unknown_variables: unknown,
            self_hosted_assets,
            external_assets_remaining,
        },
    }
}

/// Point any Header/Image widget whose logo is the Azuranook logo
/// at the self-hosted copy. True when at least one widget was
/// rewritten.
fn rewrite_logo_url(sections: &mut [WidgetSection]) -> bool {
    let mut rewritten = false;
    for section in sections.iter_mut() {
        for widget in section.widgets.iter_mut() {
            let current = widget
                .settings
                .get("imageUrl")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            if current.as_deref() == Some(AZURANOOK_LOGO_URL) {
                if let Some(settings) = widget.settings.as_object_mut() {
                    settings.insert(
                        "imageUrl".to_string(),
                        json!(format!("/{AZURANOOK_LOGO_ASSET}")),
                    );
                    rewritten = true;
                }
            }
        }
    }
    rewritten
}

/// Every external URL left in the widget settings, as a
/// plain-language sentence saying where it lives and what to do
/// about it. Classified so the owner can tell a fetch from a plain
/// link:
/// - LinkList `links` and image `linkUrl` values are outbound
///   links — fetched only if a reader clicks them.
/// - URLs inside an HTML gadget's `content` never load: scripts are
///   stripped when the page renders.
/// - Anything else (an image a widget shows) still points at a
///   third party and needs downloading into Media.
fn scan_external_urls(sections: &[WidgetSection]) -> Vec<String> {
    let mut outbound: Vec<String> = Vec::new();
    let mut in_html: Vec<String> = Vec::new();
    let mut still_remote: Vec<String> = Vec::new();
    for section in sections {
        for widget in &section.widgets {
            let Some(settings) = widget.settings.as_object() else {
                continue;
            };
            for (key, value) in settings {
                let Value::String(text) = value else {
                    continue;
                };
                if key == "links" {
                    for line in text.lines() {
                        if let Some((_, url)) = line.split_once(',') {
                            let url = url.trim();
                            if is_external(url) && !outbound.iter().any(|u| u == url) {
                                outbound.push(url.to_string());
                            }
                        }
                    }
                } else if key == "content" {
                    for url in extract_urls(text) {
                        if !in_html.iter().any(|u| u == &url) {
                            in_html.push(url);
                        }
                    }
                } else if is_external(text) {
                    if key == "linkUrl" || key == "link" {
                        if !outbound.iter().any(|u| u == text) {
                            outbound.push(text.clone());
                        }
                    } else {
                        still_remote.push(format!(
                            "Gadget \"{}\" ({}) setting \"{}\" still points at {} — the import cannot download it. Download it into Media and update the widget to the local copy.",
                            widget.id,
                            widget.blogger_type.as_deref().unwrap_or(""),
                            key,
                            text
                        ));
                    }
                }
            }
        }
    }
    let mut out = still_remote;
    if !outbound.is_empty() {
        out.push(format!(
            "The link lists link out to {} external site(s) ({}) — those are plain links, fetched only if a reader clicks them.",
            outbound.len(),
            outbound.join(", ")
        ));
    }
    if !in_html.is_empty() {
        out.push(format!(
            "HTML gadget content contains {} external URL(s) ({}) — scripts are stripped when the page renders, so nothing loads from there; the URLs stay in the gadget's content for export.",
            in_html.len(),
            in_html.join(", ")
        ));
    }
    out
}

fn is_external(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// Every `http(s)://…` URL in `text` (bare URLs and quoted ones),
/// in order.
fn extract_urls(text: &str) -> Vec<String> {
    let mut urls = Vec::new();
    for prefix in ["http://", "https://"] {
        let mut rest = text;
        while let Some(at) = rest.find(prefix) {
            let after = &rest[at..];
            let end = after
                .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '<' || c == '>')
                .unwrap_or(after.len());
            urls.push(after[..end].to_string());
            rest = &after[end.min(after.len())..];
        }
    }
    urls
}

/// The mapping table, for the docs and the admin picker — so the
/// table in `docs/v3/09-blogger-compatibility.md` can be checked
/// against the code.
pub fn mapping_table() -> &'static [crate::mapping::WidgetMapping] {
    BLOGGER_WIDGET_MAP
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_blogger_xml;

    const XML: &str = r##"<?xml version="1.0" encoding="UTF-8" ?>
<!DOCTYPE html>
<html b:version="2" b:layoutsVersion="3" b:defaultwidgetversion="2" b:responsive="true"
      xmlns:b="http://www.google.com/2005/gml/b" xmlns:data="http://www.google.com/2005/gml/data"
      xmlns:expr="http://www.google.com/2005/gml/expr">
<head><title>My Test Blog</title>
<b:skin><![CDATA[
<Variable name="linkColor" description="Link color" type="color" default="#0F766E" value="#0F766E"/>
<Variable name="bgColor" description="Background" type="color" default="#FFFFFF" value="#FFFFFF"/>
body { color: #333; } a { color: $(linkColor); }
]]></b:skin>
</head>
<body>
<b:section class="main" id="main" name="Main" showaddelement="yes">
  <b:widget id="Blog1" type="Blog" locked="true" title="Blog Posts">
    <b:widget-settings><b:widget-setting name="postsPerPage">7</b:widget-setting></b:widget-settings>
  </b:widget>
</b:section>
<b:section class="sidebar" id="sidebar" name="Sidebar" showaddelement="yes">
  <b:widget id="Label1" type="Label" locked="false" title="Labels" />
  <b:widget id="AdSense1" type="AdSense" locked="false" title="Ads">
    <b:widget-settings>
      <b:widget-setting name="adClientId">pub-123</b:widget-setting>
      <b:widget-setting name="adSlotId">456</b:widget-setting>
    </b:widget-settings>
  </b:widget>
  <b:widget id="Translate1" type="Translate" locked="false" title="Translate" />
</b:section>
</body>
</html>"##;

    #[test]
    fn import_produces_a_v3_theme_and_a_report() {
        let parsed = parse_blogger_xml(XML).expect("parse");
        let imported = import_blogger_theme(&parsed);
        assert_eq!(imported.slug, "my-test-blog");
        assert_eq!(imported.report.widgets_total, 4);
        assert_eq!(imported.report.supported, 2); // Blog + Label
        assert_eq!(imported.report.placeholder, 1); // AdSense
        assert_eq!(imported.report.passthrough, 1); // Translate
        assert_eq!(imported.report.variables_found, 2);
        assert_eq!(imported.report.variables_mapped, 2);
        // theme.json is a v3 theme: version 3, regions, layouts, empty customizer.
        assert_eq!(imported.theme_json["version"], 3);
        assert!(imported.theme_json["wordless"]["regions"]["header"].is_object());
        assert!(imported.theme_json["wordless"]["layouts"].as_array().unwrap().len() >= 5);
        assert_eq!(imported.theme_json["wordless"]["customizer"], json!([]));
        // The sidebar section made the layouts carry a sidebar.
        let single = imported.theme_json["wordless"]["layouts"]
            .as_array().unwrap().iter()
            .find(|l| l["slug"] == "single-post").unwrap();
        assert!(single["regions"].as_array().unwrap().iter().any(|r| r == "sidebar-right"));
        // All seven required templates ship.
        let paths: Vec<&str> = imported.templates.iter().map(|(p, _)| p.as_str()).collect();
        for needed in ["templates/home.html", "templates/single.html", "templates/page.html", "templates/archive.html", "templates/search.html", "templates/404.html", "templates/index.html"] {
            assert!(paths.contains(&needed), "{needed} missing in {paths:?}");
        }
        // The skin CSS lost its <Variable> lines and gained the values.
        assert!(!imported.style_css.contains("<Variable"));
        assert!(imported.style_css.contains("#0F766E"));
        assert!(imported.style_css.contains("Text Domain: my-test-blog"));
        // AdSense settings survived for the round-trip.
        let adsense = imported.layout.find_section("sidebar").unwrap()
            .find_widget("AdSense1").unwrap();
        assert_eq!(adsense.settings["clientId"], "pub-123");
        // Translate is kept verbatim.
        let translate = imported.layout.find_section("sidebar").unwrap()
            .find_widget("Translate1").unwrap();
        assert_eq!(translate.kind, WidgetKind::BloggerRaw);
        assert!(translate.blogger_raw.as_ref().unwrap().contains("Translate1"));
    }

    #[test]
    fn a_template_without_a_blog_widget_gets_one_and_says_so() {
        let xml = XML.replace(
            "<b:widget id=\"Blog1\" type=\"Blog\" locked=\"true\" title=\"Blog Posts\">\n    <b:widget-settings><b:widget-setting name=\"postsPerPage\">7</b:widget-setting></b:widget-settings>\n  </b:widget>",
            "",
        );
        let parsed = parse_blogger_xml(&xml).expect("parse");
        let imported = import_blogger_theme(&parsed);
        assert!(imported.layout.validate().is_empty());
        assert!(imported.report.warnings.iter().any(|w| w.contains("no Blog widget")));
    }

    #[test]
    fn slugify_handles_titles_and_empty_titles() {
        assert_eq!(slugify("My Test Blog"), "my-test-blog");
        assert_eq!(slugify("Café & Co.!"), "caf-co");
        assert_eq!(slugify("!!!"), "imported-blogger-theme");
    }

    #[test]
    fn strip_variable_definitions_keeps_the_css() {
        let css = "/* hi */\n<Variable name=\"a\" type=\"color\" default=\"#fff\"/>\nbody { color: red; }";
        let stripped = strip_variable_definitions(css);
        assert!(!stripped.contains("Variable"));
        assert!(stripped.contains("body { color: red; }"));
    }
}
