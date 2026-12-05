//! WORDLESS v3 layouts (Package B) — the layout contract
//! (`docs/v3/05-layout-contract.md`) as pure, cargo-testable code.
//!
//! Modules:
//! - `model` — layout/region/grid types, theme.json parsing, kernel
//!   defaults, the per-page `_wl_layout` choice.
//! - `resolve` — which layout a page gets (theme → plugin → fallback
//!   → kernel), plus block-template selection.
//! - `diagram` — the live layout diagram, generated from the resolved
//!   layout (05 §10).
//! - `css` — phone-first layout CSS, tokens only, under 2 KB.
//! - `regions` — undeclared-region flagging (§2, §7).
//! - `header_footer` — the Appearance header/footer builder config (§8).
//! - `plugins` — plugin layout registration + the Campus / Storefront /
//!   Community fallback layouts (§9).
//! - `widgets` — the widget kinds, the Blogger-style editable layout
//!   document (sections holding widgets), and the pure edit operations
//!   the Layout editor uses (add / move / remove / configure).

pub mod css;
pub mod diagram;
pub mod header_footer;
pub mod model;
pub mod plugins;
pub mod regions;
pub mod resolve;
pub mod widgets;

pub use css::{layout_css, shell_classes, undeclared_region_comment};
pub use diagram::{diagram, LayoutDiagram};
pub use header_footer::{
    parse_header_footer, AnnouncementBar, HeaderButton, HeaderFooterConfig, HeaderFooterError,
    MenuLocation,
};
pub use model::{
    kernel_default_layouts, kernel_default_set, parse_layout, parse_theme_layouts, Layout,
    LayoutBreakpoints, LayoutGrid, LayoutIssue, LayoutSet, LayoutWidth, PageLayoutChoice, Region,
    SidebarSide, LAYOUT_KINDS,
};
pub use plugins::{all_fallback_layouts, fallback_layout, PluginLayoutRegistry};
pub use regions::{flag_undeclared_regions, RegionFlag};
pub use resolve::{resolve_layout, select_template, LayoutSource, ResolvedLayout};
pub use widgets::{
    settings_for, widget_catalog, LayoutDocument, WidgetEditError, WidgetInstance, WidgetKind,
    WidgetSection, WidgetSettingDef,
};
