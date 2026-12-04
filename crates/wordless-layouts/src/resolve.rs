//! Layout resolution (05 §5–§6): which layout a page actually gets.
//!
//! Precedence, highest first:
//! 1. the page's stored choice, when its slug resolves in the active
//!    theme or an active plugin layout set;
//! 2. the active theme's first layout whose `kinds` include the page kind;
//! 3. the kernel default layout for the kind.
//! Resolution never fails — the worst case is the kernel default — so a
//! theme switch or a deactivated plugin can never leave a page unstyled.

use crate::model::{
    kernel_default_layouts, Layout, LayoutSet, PageLayoutChoice,
};
use serde::{Deserialize, Serialize};

/// Where the resolved layout came from (05 §6, §9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutSource {
    /// Declared by the active theme.
    Theme,
    /// Declared by an active plugin's manifest.
    Plugin,
    /// The plugin's fallback layout (theme lacks one for the kind).
    Fallback,
    /// The kernel default (§3.2).
    Kernel,
}

/// The outcome of resolving a layout for one page render.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedLayout {
    pub layout: Layout,
    pub source: LayoutSource,
    /// The plugin slug when `source` is `Plugin` or `Fallback`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    /// True when a fallback layout is in use — the dashboard says so.
    #[serde(rename = "fallbackInUse")]
    pub fallback_in_use: bool,
    /// Human-readable notes (e.g. the stored slug was unknown).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl ResolvedLayout {
    /// Serialise the layout the way the layouts API returns it
    /// (layout fields flattened with source metadata).
    pub fn to_value(&self) -> serde_json::Value {
        let mut v = serde_json::to_value(&self.layout).unwrap_or(serde_json::Value::Null);
        if let serde_json::Value::Object(ref mut map) = v {
            map.insert(
                "source".to_string(),
                serde_json::to_value(self.source).unwrap(),
            );
            if let Some(plugin) = &self.plugin {
                map.insert(
                    "plugin".to_string(),
                    serde_json::Value::String(plugin.clone()),
                );
            }
            map.insert(
                "fallbackInUse".to_string(),
                serde_json::Value::Bool(self.fallback_in_use),
            );
        }
        v
    }
}

/// Resolve a layout for one page.
///
/// * `theme` — the active theme's layout set (kernel defaults when the
///   theme declares none).
/// * `plugin_layouts` — layouts registered by active plugins, as
///   `(plugin_slug, layout)` pairs, in activation order.
/// * `fallback_layouts` — the kernel's per-plugin fallback layouts,
///   as `(plugin_slug, layout)` pairs.
/// * `kind` — the page kind (`single`, `page`, `home`, …).
/// * `choice` — the page's stored `_wl_layout` choice, if any.
pub fn resolve_layout(
    theme: &LayoutSet,
    plugin_layouts: &[(String, Layout)],
    fallback_layouts: &[(String, Layout)],
    kind: &str,
    choice: Option<&PageLayoutChoice>,
) -> ResolvedLayout {
    let mut warnings = Vec::new();
    // 1. The stored choice, when its slug resolves somewhere.
    if let Some(choice) = choice {
        if let Some(slug) = &choice.layout {
            if let Some(layout) = theme.find(slug) {
                return ResolvedLayout {
                    layout: layout.with_overrides(choice.sidebar, choice.width),
                    source: LayoutSource::Theme,
                    plugin: None,
                    fallback_in_use: false,
                    warnings,
                };
            }
            if let Some((plugin, layout)) =
                plugin_layouts.iter().find(|(_, l)| &l.slug == slug)
            {
                return ResolvedLayout {
                    layout: layout.with_overrides(choice.sidebar, choice.width),
                    source: LayoutSource::Plugin,
                    plugin: Some(plugin.clone()),
                    fallback_in_use: false,
                    warnings,
                };
            }
            if let Some((plugin, layout)) =
                fallback_layouts.iter().find(|(_, l)| &l.slug == slug)
            {
                return ResolvedLayout {
                    layout: layout.with_overrides(choice.sidebar, choice.width),
                    source: LayoutSource::Fallback,
                    plugin: Some(plugin.clone()),
                    fallback_in_use: true,
                    warnings,
                };
            }
            warnings.push(format!(
                "Layout \"{slug}\" is not available in the active theme — using the {kind} default."
            ));
        }
        // A choice with no slug (only sidebar/width overrides) applies
        // its overrides to whichever layout the kind resolves to below.
        let base = resolve_kind_default(theme, plugin_layouts, fallback_layouts, kind, &mut warnings);
        let mut base = base;
        base.layout = base.layout.with_overrides(choice.sidebar, choice.width);
        base.warnings.extend(warnings);
        return base;
    }
    resolve_kind_default(theme, plugin_layouts, fallback_layouts, kind, &mut warnings)
}

/// Steps 2–3 of the precedence: theme kind layout, then plugin
/// layout, then plugin fallback, then kernel default.
fn resolve_kind_default(
    theme: &LayoutSet,
    plugin_layouts: &[(String, Layout)],
    fallback_layouts: &[(String, Layout)],
    kind: &str,
    warnings: &mut Vec<String>,
) -> ResolvedLayout {
    if let Some(layout) = theme.for_kind(kind) {
        return ResolvedLayout {
            layout: layout.clone(),
            source: LayoutSource::Theme,
            plugin: None,
            fallback_in_use: false,
            warnings: std::mem::take(warnings),
        };
    }
    if let Some((plugin, layout)) = plugin_layouts
        .iter()
        .find(|(_, l)| l.kinds.iter().any(|k| k == kind))
    {
        return ResolvedLayout {
            layout: layout.clone(),
            source: LayoutSource::Plugin,
            plugin: Some(plugin.clone()),
            fallback_in_use: false,
            warnings: std::mem::take(warnings),
        };
    }
    if let Some((plugin, layout)) = fallback_layouts
        .iter()
        .find(|(_, l)| l.kinds.iter().any(|k| k == kind))
    {
        warnings.push(format!(
            "No theme layout covers \"{kind}\" — using the {plugin} fallback layout."
        ));
        return ResolvedLayout {
            layout: layout.clone(),
            source: LayoutSource::Fallback,
            plugin: Some(plugin.clone()),
            fallback_in_use: true,
            warnings: std::mem::take(warnings),
        };
    }
    // Kernel default for the kind; the kernel set always covers the
    // core kinds, and `page` is the last-resort layout for a kind
    // nobody covers (never an unstyled page).
    let defaults = kernel_default_layouts();
    let layout = defaults
        .iter()
        .find(|l| l.kinds.iter().any(|k| k == kind))
        .or_else(|| defaults.iter().find(|l| l.slug == "page"))
        .expect("kernel defaults always include a page layout")
        .clone();
    ResolvedLayout {
        layout,
        source: LayoutSource::Kernel,
        plugin: None,
        fallback_in_use: false,
        warnings: std::mem::take(warnings),
    }
}

/// Pick the block-theme template for a render: the resolved layout's
/// `template` when the theme ships it, else the kind-default
/// candidates in order (05 §6). `available` holds template file names
/// (`single.html`, …) present in the theme.
pub fn select_template(
    kind: &str,
    available: &std::collections::HashSet<String>,
    resolved: &ResolvedLayout,
) -> Option<String> {
    if let Some(template) = &resolved.layout.template {
        if available.contains(template.as_str()) {
            return Some(template.clone());
        }
    }
    let candidates: &[&str] = match kind {
        "home" => &["home.html", "index.html"],
        "single" => &["single.html", "singular.html", "index.html"],
        "page" => &["page.html", "singular.html", "index.html"],
        "archive" => &["archive.html", "index.html"],
        "search" => &["search.html", "archive.html", "index.html"],
        "404" => &["404.html", "index.html"],
        "product" => &["product.html", "index.html"],
        "course" => &["course.html", "index.html"],
        "exam" => &["exam.html", "index.html"],
        "profile" => &["profile.html", "index.html"],
        _ => &["index.html"],
    };
    candidates
        .iter()
        .find(|c| available.contains(**c))
        .map(|c| c.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{kernel_default_set, parse_theme_layouts, LayoutWidth, SidebarSide};
    use serde_json::json;

    fn theme_with_layouts() -> LayoutSet {
        parse_theme_layouts(&json!({
            "wordless": { "layouts": [
                { "slug": "single-post", "name": "Single Post", "kinds": ["single"], "template": "single.html",
                  "regions": ["header", "content", "sidebar-right", "after-content", "footer"] },
                { "slug": "landing", "name": "Landing", "kinds": ["page"], "template": "page.html",
                  "regions": ["header", "hero", "content", "footer"], "width": "full" }
            ]}
        }))
    }

    #[test]
    fn kind_default_comes_from_the_theme() {
        let theme = theme_with_layouts();
        let r = resolve_layout(&theme, &[], &[], "single", None);
        assert_eq!(r.layout.slug, "single-post");
        assert_eq!(r.source, LayoutSource::Theme);
        assert!(!r.fallback_in_use);
    }

    #[test]
    fn stored_choice_wins_and_overrides_apply() {
        let theme = theme_with_layouts();
        let choice = PageLayoutChoice {
            layout: Some("landing".to_string()),
            sidebar: Some(SidebarSide::Right),
            width: Some(LayoutWidth::Narrow),
        };
        let r = resolve_layout(&theme, &[], &[], "page", Some(&choice));
        assert_eq!(r.layout.slug, "landing");
        assert_eq!(r.layout.sidebar(), SidebarSide::Right);
        assert_eq!(r.layout.width, LayoutWidth::Narrow);
    }

    #[test]
    fn unknown_stored_slug_falls_back_to_kind_default_with_warning() {
        let theme = theme_with_layouts();
        let choice = PageLayoutChoice {
            layout: Some("gone-in-a-theme-switch".to_string()),
            sidebar: None,
            width: None,
        };
        let r = resolve_layout(&theme, &[], &[], "single", Some(&choice));
        assert_eq!(r.layout.slug, "single-post");
        assert!(!r.warnings.is_empty());
    }

    #[test]
    fn plugin_layout_then_fallback_then_kernel() {
        use crate::plugins::fallback_layout;
        let theme = kernel_default_set();
        // Theme covers `product`? No — kernel defaults have no product
        // layout, so the plugin layout wins.
        let plugin = fallback_layout("market", "product").unwrap();
        let plugin_layouts = vec![("market".to_string(), plugin.clone())];
        let r = resolve_layout(&theme, &plugin_layouts, &[], "product", None);
        assert_eq!(r.source, LayoutSource::Plugin);
        assert_eq!(r.plugin.as_deref(), Some("market"));
        // No plugin layout registered: the fallback is used and flagged.
        let fallbacks = vec![("market".to_string(), plugin)];
        let r = resolve_layout(&theme, &[], &fallbacks, "product", None);
        assert_eq!(r.source, LayoutSource::Fallback);
        assert!(r.fallback_in_use);
        // Nothing at all: kernel last resort is the page layout.
        let r = resolve_layout(&theme, &[], &[], "product", None);
        assert_eq!(r.source, LayoutSource::Kernel);
        assert_eq!(r.layout.slug, "page");
    }

    #[test]
    fn select_template_prefers_the_layout_template() {
        let theme = theme_with_layouts();
        let r = resolve_layout(&theme, &[], &[], "page", None);
        let mut avail = std::collections::HashSet::new();
        avail.insert("page.html".to_string());
        avail.insert("index.html".to_string());
        assert_eq!(
            select_template("page", &avail, &r).as_deref(),
            Some("page.html")
        );
        // Layout template absent: kind default applies.
        let mut avail2 = std::collections::HashSet::new();
        avail2.insert("index.html".to_string());
        assert_eq!(
            select_template("page", &avail2, &r).as_deref(),
            Some("index.html")
        );
    }
}
