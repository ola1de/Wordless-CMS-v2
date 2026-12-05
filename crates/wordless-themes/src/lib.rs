//! WORDLESS v2 themes (P2).
//!
//! theme.json engine v1–v3, theme registry, ZIP import, customizer,
//! patterns, classic-theme analysis. Port of the v1 module under
//! `src/modules/themes/` in the v1.1.0 TypeScript repo (read-only
//! reference — same engine semantics, same registry tables, same caps:
//! 10,000 files / 50 MB per ZIP; the bundled default theme is
//! `themes/wordless-default/` in the v1 repo, copied to
//! `wordless-rust/themes/wordless-default/` and embedded with
//! `include_str!`).
//!
//! Modules:
//! - `themejson` — pure theme.json v1–v3 → CSS, cargo-testable.
//! - `zip` — ZIP reading via the `zip` crate, in-memory Cursor.
//! - `registry` — wl_themes rows, import/activate/delete, built-in
//!   theme refresh, active-theme loading.
//! - `customizer` — variations + preview tokens, the v3 customizer
//!   schema (contract 03 §5) and the schema → settings mapping.
//! - `areas` — theme widget areas + suite variant slots
//!   (`wordless.regions` / `wordless.suites`).
//! - `patterns` — wp:pattern file helpers + the allowlisted literal
//!   PHP evaluator (no PHP execution, same rule as v1). The template
//!   renderer that *uses* these lives in `wordless-render`.
//! - `classic` — style.css header parsing + template-tag scan for
//!   classic themes (stylesheet + analysis report only).
//!
//! Service functions take `db: &dyn Db` (and `store: &dyn
//! ObjectStore` where the v1 flow stores ZIP bytes in R2) plus plain
//! parameters and return `Result<_, WordlessError>` (typed results);
//! route handlers live in `wordless-worker` and are wired by the
//! P2 coordinator.
//!
//! Honest P2 gaps (see the crate report): v1's M11 auto-convert
//! (PHP → TypeScript + option-default carry-over) is a P3
//! `wordless-conversion` integration point — import reports carry
//! `"conversion": null`; classic per-file convertibility verdicts are
//! `partial` until the P3 analyser exists.

pub mod areas;
pub mod classic;
pub mod customizer;
pub mod patterns;
pub mod registry;
pub mod themejson;
pub mod zip;

#[cfg(test)]
pub(crate) mod test_support;

#[cfg(test)]
pub(crate) mod test_converter;

pub use classic::{
    analyze_classic_theme, find_template_tags, parse_style_css_header, render_classic_report,
    ClassicFileReport, ClassicReport, StyleCssHeader, TEMPLATE_TAGS,
};
pub use areas::{
    theme_suite_slots, theme_widget_areas, validate_theme_areas, SuiteSlots, ThemeAreaIssue,
    WidgetArea, KNOWN_REGIONS, KNOWN_SUITES,
};
pub use customizer::{
    apply_schema_setting, create_preview, delete_variation, get_preview, get_variation,
    resolve_variation, save_variation, sidebar_position_default, validate_customizer_schema,
    variation_option_key, CustomizerIssue, ThemePreview, ThemeVariation, CUSTOMIZER_TYPES,
    PREVIEW_OPTION, PREVIEW_TTL_MS, RESERVED_CUSTOMIZER_KEYS,
};
pub use patterns::{
    escape_html, evaluate_pattern_php, extract_pattern_html, find_pattern_file, kses_post,
    pattern_file_name,
};
pub use registry::{
    activate_theme, delete_theme, ensure_default_theme, get_active_stylesheet,
    get_active_theme_asset, get_active_theme_slug, get_theme, get_theme_detail, import_classic_theme, import_theme,
    import_theme_auto, list_themes, load_active_theme, ActiveStylesheet, AutoImportResult,
    ClassicImportResult, ImportResult, LoadedTheme, ThemeAsset, ThemeDetail, ThemeRecord,
    THEME_ASSET_EXTENSIONS,
    ACTIVE_THEME_OPTION, DEFAULT_THEME_AUTHOR, DEFAULT_THEME_FILES, DEFAULT_THEME_JSON,
    DEFAULT_THEME_NAME, DEFAULT_THEME_SLUG, DEFAULT_THEME_STYLE_CSS, DEFAULT_THEME_VERSION,
    CAMPUS_THEME_AUTHOR, CAMPUS_THEME_FILES, CAMPUS_THEME_JSON, CAMPUS_THEME_NAME,
    CAMPUS_THEME_SLUG, CAMPUS_THEME_STYLE_CSS, CAMPUS_THEME_VERSION,
    JOURNAL_THEME_AUTHOR, JOURNAL_THEME_FILES, JOURNAL_THEME_JSON, JOURNAL_THEME_NAME,
    JOURNAL_THEME_SLUG, JOURNAL_THEME_STYLE_CSS, JOURNAL_THEME_VERSION,
    PORTFOLIO_THEME_AUTHOR, PORTFOLIO_THEME_FILES, PORTFOLIO_THEME_JSON,
    PORTFOLIO_THEME_NAME, PORTFOLIO_THEME_SLUG, PORTFOLIO_THEME_STYLE_CSS,
    PORTFOLIO_THEME_VERSION, BLANK_CANVAS_THEME_AUTHOR, BLANK_CANVAS_THEME_FILES,
    BLANK_CANVAS_THEME_JSON, BLANK_CANVAS_THEME_NAME, BLANK_CANVAS_THEME_SLUG,
    BLANK_CANVAS_THEME_STYLE_CSS, BLANK_CANVAS_THEME_VERSION,
    AZURANOOK_THEME_AUTHOR, AZURANOOK_THEME_FILES, AZURANOOK_THEME_JSON,
    AZURANOOK_THEME_NAME, AZURANOOK_THEME_SLUG, AZURANOOK_THEME_STYLE_CSS,
    AZURANOOK_THEME_VERSION, AZURANOOK_THEME_ASSETS, AZURANOOK_DEFAULT_LAYOUT_JSON,
    theme_default_layout_json,
};
pub use themejson::{
    generate_theme_css, generate_theme_css_with_variation, merge_theme_settings, parse_theme_json,
    resolve_preset_value, stylesheet_hash, validate_theme_settings, ParsedThemeJson,
    ThemeJsonIssue, ThemeJsonVersion,
};
pub use zip::{
    extract_theme_zip, zip_text_file, zip_text_files_under, ExtractedThemeZip,
    ALLOWED_THEME_EXTENSIONS, MAX_THEME_FILES, MAX_THEME_ZIP_BYTES,
};
