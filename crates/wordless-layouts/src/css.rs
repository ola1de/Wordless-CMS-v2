//! Layout CSS (05 §4): phone-first, tokens only, under 2 KB.
//!
//! Base styles (no media query) are the phone layout: one column,
//! regions stacked, sidebar below the content. At the desktop
//! breakpoint the grid applies (content 8 / sidebar 4 of 12 by
//! default). Colours, type and spacing come from the theme's `--wl-*`
//! tokens and stylesheet — this CSS only does arrangement.

use crate::model::{Layout, LayoutWidth, Region, SidebarSide};

/// The CSS class for the layout shell (`wl-layout--sidebar-right`,
/// `wl-layout--width-narrow`, …).
pub fn shell_classes(layout: &Layout) -> String {
    let mut classes = vec!["wl-layout".to_string()];
    classes.push(format!("wl-layout--sidebar-{}", layout.sidebar().name()));
    classes.push(format!("wl-layout--width-{}", layout.width.name()));
    classes.join(" ")
}

/// Generate the layout CSS for one resolved layout. `max_width_px`
/// is the resolved cap in px (narrow → grid.max_width, wide →
/// grid.wide_max_width, full → none); the theme's own length strings
/// are used verbatim so a theme's `settings.layout` values flow
/// through.
pub fn layout_css(layout: &Layout) -> String {
    let desktop = layout.breakpoints.desktop;
    let gap = &layout.grid.gap;
    let cap = match layout.width {
        LayoutWidth::Narrow => Some(layout.grid.max_width.clone()),
        LayoutWidth::Wide => Some(layout.grid.wide_max_width.clone()),
        LayoutWidth::Full => None,
    };
    let max_width_rule = match &cap {
        Some(w) => format!("max-width:{w};margin-left:auto;margin-right:auto;"),
        None => String::new(),
    };
    let sidebar = layout.sidebar();
    let grid_rule = match sidebar {
        SidebarSide::None => String::new(),
        SidebarSide::Left => format!(
            "@media (min-width:{desktop}px){{.wl-layout{{display:grid;grid-template-columns:1fr 2fr;gap:{gap};align-items:start}} .wl-layout>.wl-sidebar{{order:-1}}}}\n",
        ),
        SidebarSide::Right => format!(
            "@media (min-width:{desktop}px){{.wl-layout{{display:grid;grid-template-columns:2fr 1fr;gap:{gap};align-items:start}}}}\n",
        ),
    };
    // Phone-first: base is a single column; the sidebar is below the
    // content because it follows <main> in the DOM. The only
    // phone-width rule is the cap + padding.
    format!(
        ".wl-layout{{{max_width_rule}padding-left:var(--wl-space-4,24px);padding-right:var(--wl-space-4,24px);box-sizing:border-box}}\n\
         .wl-layout>main{{min-width:0}}\n\
         .wl-sidebar{{min-width:0}}\n\
         {grid_rule}\
         .wl-announcement{{text-align:center;padding:8px 16px;background:var(--wl-color-surface,#f8fafc);color:var(--wl-color-ink,#122019);font-size:14px}}\n\
         .wl-header-buttons{{display:flex;gap:8px;flex-wrap:wrap}}\n"
    )
}

/// The HTML comment flag for an undeclared region (05 §2, §7).
pub fn undeclared_region_comment(region: &str, template: &str, layout_slug: &str) -> String {
    format!(
        "<!-- wordless-layout: undeclared region \"{region}\" in template \"{template}\" (layout \"{layout_slug}\") -->"
    )
}

/// CSS for the admin layout diagram preview (kept tiny; the admin
/// component carries the rest of its own styling).
pub fn has_sidebar(layout: &Layout) -> bool {
    layout.has_region(Region::SidebarLeft) || layout.has_region(Region::SidebarRight)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::kernel_default_layouts;

    #[test]
    fn css_is_phone_first_with_desktop_grid() {
        let layouts = kernel_default_layouts();
        let layout = layouts.iter().find(|l| l.slug == "single-post").unwrap();
        let css = layout_css(layout);
        // No media query before the desktop one: the base is the phone layout.
        let first_media = css.find("@media").expect("a desktop media query");
        assert!(!css[..first_media].contains("grid-template-columns"));
        assert!(css.contains("@media (min-width:1024px)"));
        assert!(css.contains("max-width:720px"));
        assert!(css.contains("grid-template-columns:2fr 1fr"));
        assert!(css.len() < 2048, "layout CSS must stay under 2 KB, got {}", css.len());
    }

    #[test]
    fn full_width_layout_has_no_cap_and_left_sidebar_mirrors() {
        let layouts = kernel_default_layouts();
        let landing = layouts.iter().find(|l| l.slug == "landing").unwrap();
        let css = layout_css(landing);
        assert!(!css.contains("max-width:"));
        assert!(!css.contains("@media"));
        let mut left = landing.clone();
        left.regions = vec![
            Region::Header,
            Region::SidebarLeft,
            Region::Content,
            Region::Footer,
        ];
        let css = layout_css(&left);
        assert!(css.contains("grid-template-columns:1fr 2fr"));
        assert!(css.contains("order:-1"));
    }

    #[test]
    fn shell_classes_name_sidebar_and_width() {
        let layouts = kernel_default_layouts();
        let layout = layouts.iter().find(|l| l.slug == "single-post").unwrap();
        assert_eq!(
            shell_classes(layout),
            "wl-layout wl-layout--sidebar-right wl-layout--width-narrow"
        );
    }
}
