//! Plugin layout registration (05 §9): activating a plugin
//! registers its layouts; deactivating hides them. If the active theme
//! lacks a layout for a plugin kind, the plugin's fallback layout
//! (built on theme tokens) is used and the dashboard says so.
//!
//! The registry is deliberately dumb: it holds what the kernel hands
//! it (manifest `layouts` entries, parsed by `parse_layout`) plus the
//! kernel's built-in fallbacks. The activation lifecycle (02 §6) calls
//! `register`/`unregister`; the layouts API merges the result with the
//! theme set. The plugin builders (P3/P4) supply the manifest entries;
//! this module is the hook they register into.

use crate::model::{Layout, LayoutBreakpoints, LayoutGrid, LayoutWidth, Region};
use serde::{Deserialize, Serialize};

/// One plugin layout as registered: the plugin slug + the layout.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisteredPluginLayout {
    pub plugin: String,
    #[serde(flatten)]
    pub layout: Layout,
}

/// The registry: layouts from active plugins' manifests.
#[derive(Debug, Default)]
pub struct PluginLayoutRegistry {
    layouts: Vec<RegisteredPluginLayout>,
}

impl PluginLayoutRegistry {
    pub fn new() -> Self {
        PluginLayoutRegistry::default()
    }

    /// Register a plugin's manifest layouts (activation). Layouts
    /// already registered for this plugin are replaced, so a
    /// re-activation or update cannot duplicate them.
    pub fn register(&mut self, plugin: &str, layouts: Vec<Layout>) {
        self.layouts.retain(|l| l.plugin != plugin);
        for layout in layouts {
            self.layouts.push(RegisteredPluginLayout {
                plugin: plugin.to_string(),
                layout,
            });
        }
    }

    /// Unregister a plugin's layouts (deactivation). Its pages fall
    /// back per §5 — the registry never holds a deactivated plugin.
    pub fn unregister(&mut self, plugin: &str) {
        self.layouts.retain(|l| l.plugin != plugin);
    }

    /// All registered layouts, in registration order.
    pub fn all(&self) -> &Vec<RegisteredPluginLayout> {
        &self.layouts
    }

    /// Layouts for one kind, in registration order.
    pub fn for_kind(&self, kind: &str) -> Vec<&RegisteredPluginLayout> {
        self.layouts
            .iter()
            .filter(|l| l.layout.kinds.iter().any(|k| k == kind))
            .collect()
    }

    /// The `(plugin, layout)` pairs the resolver takes.
    pub fn as_pairs(&self) -> Vec<(String, Layout)> {
        self.layouts
            .iter()
            .map(|l| (l.plugin.clone(), l.layout.clone()))
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.layouts.is_empty()
    }
}

/// The kernel's built-in fallback layouts for the three first-party
/// plugins (05 §9 table). These are what the layouts API returns with
/// `fallbackInUse: true` when the theme has no layout for the kind —
/// so the fallback rule is provable before the P3/P4 plugin builders
/// ship their own manifest layouts. A plugin's own manifest layout
/// always wins over its fallback (the resolver checks plugin layouts
/// first).
///
/// All three are built on the theme tokens: no plugin-private colours,
/// P0 breakpoints, P0 widths.
pub fn fallback_layout(plugin: &str, kind: &str) -> Option<Layout> {
    let grid = LayoutGrid::default();
    let bp = LayoutBreakpoints::default();
    match (plugin, kind) {
        ("edu", "course") | ("edu", "exam") | ("edu", "profile") => Some(Layout {
            slug: format!("{plugin}-fallback"),
            name: "Campus (Edu fallback)".to_string(),
            kinds: vec!["course".to_string(), "exam".to_string(), "profile".to_string()],
            template: None,
            regions: vec![
                Region::Header,
                Region::Hero,
                Region::Content,
                Region::SidebarRight,
                Region::Footer,
            ],
            grid,
            breakpoints: bp,
            width: LayoutWidth::Wide,
        }),
        ("market", "product") => Some(Layout {
            slug: "market-fallback".to_string(),
            name: "Storefront (Market fallback)".to_string(),
            kinds: vec!["product".to_string()],
            template: None,
            regions: vec![
                Region::Header,
                Region::Content,
                Region::SidebarRight,
                Region::AfterContent,
                Region::Footer,
            ],
            grid,
            breakpoints: bp,
            width: LayoutWidth::Wide,
        }),
        ("socio", "profile") => Some(Layout {
            slug: "socio-fallback".to_string(),
            name: "Community (Socio fallback)".to_string(),
            kinds: vec!["profile".to_string()],
            template: None,
            regions: vec![
                Region::Header,
                Region::Content,
                Region::SidebarLeft,
                Region::AfterContent,
                Region::Footer,
            ],
            grid,
            breakpoints: bp,
            width: LayoutWidth::Wide,
        }),
        _ => None,
    }
}

/// All built-in fallbacks, as `(plugin, layout)` pairs.
pub fn all_fallback_layouts() -> Vec<(String, Layout)> {
    ["edu", "market", "socio"]
        .iter()
        .filter_map(|plugin| {
            let kind = match *plugin {
                "edu" => "course",
                "market" => "product",
                _ => "profile",
            };
            fallback_layout(plugin, kind).map(|l| (plugin.to_string(), l))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::parse_layout;
    use serde_json::json;

    fn storefront_manifest_layout() -> Layout {
        let (layout, issues) = parse_layout(
            &json!({
                "slug": "storefront",
                "name": "Storefront",
                "kinds": ["product"],
                "template": "product.html",
                "regions": ["header", "content", "sidebar-right", "after-content", "footer"],
                "width": "wide"
            }),
            "plugin market",
        );
        assert!(issues.is_empty(), "{issues:?}");
        layout.unwrap()
    }

    #[test]
    fn register_then_unregister_hides_the_layout() {
        let mut reg = PluginLayoutRegistry::new();
        reg.register("market", vec![storefront_manifest_layout()]);
        assert_eq!(reg.for_kind("product").len(), 1);
        assert_eq!(reg.for_kind("product")[0].plugin, "market");
        reg.unregister("market");
        assert!(reg.is_empty());
        assert!(reg.for_kind("product").is_empty());
    }

    #[test]
    fn re_register_replaces_instead_of_duplicating() {
        let mut reg = PluginLayoutRegistry::new();
        reg.register("market", vec![storefront_manifest_layout()]);
        reg.register("market", vec![storefront_manifest_layout()]);
        assert_eq!(reg.all().len(), 1);
    }

    #[test]
    fn fallbacks_cover_campus_storefront_community() {
        let edu = fallback_layout("edu", "course").unwrap();
        assert_eq!(edu.name, "Campus (Edu fallback)");
        assert!(edu.kinds.contains(&"exam".to_string()));
        let market = fallback_layout("market", "product").unwrap();
        assert_eq!(market.slug, "market-fallback");
        assert_eq!(market.sidebar(), crate::model::SidebarSide::Right);
        let socio = fallback_layout("socio", "profile").unwrap();
        assert_eq!(socio.sidebar(), crate::model::SidebarSide::Left);
        // Unknown plugin/kind: no fallback — the kernel default applies.
        assert!(fallback_layout("seo", "home").is_none());
        assert!(fallback_layout("market", "course").is_none());
    }
}
