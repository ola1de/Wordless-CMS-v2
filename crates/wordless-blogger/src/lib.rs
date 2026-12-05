//! WORDLESS Blogger XML theme compatibility
//! (`docs/v3/09-blogger-compatibility.md`).
//!
//! Blogger import is an ADDITIONAL import path, not a replacement:
//! the v3 theme contract (`docs/v3/03-theme-contract.md`) is
//! unchanged, and what comes out of an import is an ordinary v3
//! theme. The crate is pure logic — no database, no network — so it
//! runs in `cargo test` on native targets.
//!
//! Modules:
//! - `model` — the parsed shape of a Blogger template (sections,
//!   widgets/gadgets, skin variables, expression inventory).
//! - `parse` — Blogger XML → [`model::BloggerTheme`], on top of
//!   `wordless-importer`'s hand-rolled XML reader (no XML crate is
//!   available offline).
//! - `mapping` — the gadget → widget table. One row per Blogger
//!   gadget type, with an honest status (supported / partial /
//!   placeholder / passthrough). Nothing is silently dropped.
//! - `import` — [`model::BloggerTheme`] → a v3 theme
//!   (`theme.json`, `style.css`, block templates) + an editable
//!   [`wordless_layouts::LayoutDocument`] + a full
//!   [`import::ImportReport`].
//! - `export` — the theme back to Blogger XML where feasible
//!   (layout + skin round-trip; generated block templates do not).

pub mod export;
pub mod import;
pub mod mapping;
pub mod model;
pub mod parse;
pub mod selfhost;

pub use export::{export_blogger_xml, ExportReport};
pub use import::{
    import_blogger_theme, mapping_table, slugify, BloggerImport, ImportReport, WidgetReport,
};
pub use mapping::{lookup, map_widget, WidgetMapping, BLOGGER_WIDGET_MAP};
pub use model::{BloggerSection, BloggerTheme, BloggerVariable, BloggerWidget, MappingStatus};
pub use parse::{parse_blogger_xml, BloggerError};
pub use selfhost::{
    original_font_url, self_host_skin_css, self_hosted_font_asset, AZURANOOK_LOGO_ASSET,
    AZURANOOK_LOGO_URL, SELF_HOSTED_FONTS,
};
