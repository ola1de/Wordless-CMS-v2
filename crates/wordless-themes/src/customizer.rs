//! Customizer (P2) — port of the variations + preview half of v1
//! `src/modules/themes/service.ts` (+ `types.ts`).
//!
//! Variations are partial theme.json `settings` objects, stored as
//! options (`wl_theme_variation_<slug>`) and merged over the theme's
//! own settings when the stylesheet is generated. Preview tokens are
//! the `wl_theme_preview` option (30-minute expiry): an unsaved
//! variation override for one render, resolved by `resolve_variation`
//! (the `/theme.css` wiring helper — v1 `resolveVariation` in
//! `src/index.ts`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wordless_db::Db;
use wordless_kernel::crypto::random_bytes;
use wordless_kernel::error::{bad_request, WordlessError};
use wordless_kernel::time::{iso_from_ms, ms_from_iso, now_iso, now_ms};

use crate::registry::{delete_option, get_option_json, get_theme, set_option_json};
use crate::themejson::validate_theme_settings;

/// Option key holding the current preview token.
pub const PREVIEW_OPTION: &str = "wl_theme_preview";
/// Preview token lifetime: 30 minutes.
pub const PREVIEW_TTL_MS: u64 = 30 * 60 * 1000;

/// A customizer variation: a partial theme.json `settings` object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThemeVariation {
    pub name: String,
    /// Partial settings, merged over the theme's own settings.
    pub settings: Value,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// A short-lived preview token: unsaved variation overrides for one render.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemePreview {
    pub token: String,
    pub slug: String,
    pub settings: Value,
    #[serde(rename = "expiresAt")]
    pub expires_at: String,
}

/// Option key for a theme's saved variation.
pub fn variation_option_key(slug: &str) -> String {
    format!("wl_theme_variation_{slug}")
}

/// Get a theme's saved variation, or `None` when there is none.
pub async fn get_variation(
    db: &dyn Db,
    site_id: i64,
    slug: &str,
) -> Result<Option<ThemeVariation>, WordlessError> {
    // Throws when the theme is not installed, same as v1.
    get_theme(db, slug).await?;
    match get_option_json(db, site_id, &variation_option_key(slug)).await? {
        Some(value) => Ok(serde_json::from_value(value).ok()),
        None => Ok(None),
    }
}

/// Remove a saved variation (the theme renders with its own theme.json
/// again). Returns true when a variation was stored.
pub async fn delete_variation(db: &dyn Db, site_id: i64, slug: &str) -> Result<bool, WordlessError> {
    get_theme(db, slug).await?;
    delete_option(db, site_id, &variation_option_key(slug)).await
}

/// Save a variation for a block theme. Validates the partial settings
/// with the same rules as theme.json itself.
pub async fn save_variation(
    db: &dyn Db,
    site_id: i64,
    slug: &str,
    name: Option<&str>,
    settings: &Value,
) -> Result<ThemeVariation, WordlessError> {
    let theme = get_theme(db, slug).await?;
    if theme.kind != "block" {
        return Err(bad_request(
            "Variations apply to block themes only (classic themes have no theme.json).",
        ));
    }
    if !settings.is_object() {
        return Err(bad_request("A variation needs a settings object."));
    }
    let errors = validate_theme_settings(settings, 3);
    if !errors.is_empty() {
        let detail = errors
            .iter()
            .map(|e| format!("{}: {}", e.path, e.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(bad_request(&format!(
            "Variation settings are invalid — {detail}"
        )));
    }
    let variation = ThemeVariation {
        name: match name {
            Some(n) if !n.trim().is_empty() => n.trim().to_string(),
            _ => "Custom".to_string(),
        },
        settings: settings.clone(),
        updated_at: now_iso(),
    };
    set_option_json(
        db,
        site_id,
        &variation_option_key(slug),
        &serde_json::to_value(&variation)
            .map_err(|e| WordlessError::new("internal_error", 500, &e.to_string()))?,
    )
    .await?;
    Ok(variation)
}

/// Create a preview token for a block theme's unsaved variation
/// overrides. The token is 16 random bytes as 32 lowercase hex chars
/// (same shape as v1's `crypto.getRandomValues` token).
pub async fn create_preview(
    db: &dyn Db,
    site_id: i64,
    slug: &str,
    settings: &Value,
) -> Result<ThemePreview, WordlessError> {
    let theme = get_theme(db, slug).await?;
    if theme.kind != "block" {
        return Err(bad_request(
            "Previews apply to block themes only (classic themes have no theme.json).",
        ));
    }
    let errors = validate_theme_settings(settings, 3);
    if !errors.is_empty() {
        let detail = errors
            .iter()
            .map(|e| format!("{}: {}", e.path, e.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(bad_request(&format!(
            "Preview settings are invalid — {detail}"
        )));
    }
    let bytes =
        random_bytes(16).map_err(|e| WordlessError::new("internal_error", 500, &e.to_string()))?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let preview = ThemePreview {
        token,
        slug: slug.to_string(),
        settings: settings.clone(),
        expires_at: iso_from_ms(now_ms() + PREVIEW_TTL_MS),
    };
    set_option_json(
        db,
        site_id,
        PREVIEW_OPTION,
        &serde_json::to_value(&preview)
            .map_err(|e| WordlessError::new("internal_error", 500, &e.to_string()))?,
    )
    .await?;
    Ok(preview)
}

/// Resolve a preview token to its (slug, settings), or `None` when
/// missing or expired.
pub async fn get_preview(
    db: &dyn Db,
    site_id: i64,
    token: &str,
) -> Result<Option<(String, Value)>, WordlessError> {
    if token.is_empty() {
        return Ok(None);
    }
    let Some(value) = get_option_json(db, site_id, PREVIEW_OPTION).await? else {
        return Ok(None);
    };
    let Ok(preview) = serde_json::from_value::<ThemePreview>(value) else {
        return Ok(None);
    };
    if preview.token != token {
        return Ok(None);
    }
    let expired = ms_from_iso(&preview.expires_at)
        .map(|exp| exp <= now_ms())
        .unwrap_or(true);
    if expired {
        return Ok(None);
    }
    Ok(Some((preview.slug, preview.settings)))
}

/// Resolve the variation overrides for a render, the way v1's
/// `resolveVariation` does for `/theme.css`: a `?wl_preview=<token>`
/// preview token wins when it resolves; otherwise the active theme's
/// saved variation applies; otherwise there is none.
pub async fn resolve_variation(
    db: &dyn Db,
    site_id: i64,
    preview_token: Option<&str>,
) -> Result<Option<Value>, WordlessError> {
    if let Some(token) = preview_token {
        if !token.is_empty() {
            if let Some((_slug, settings)) = get_preview(db, site_id, token).await? {
                return Ok(Some(settings));
            }
        }
    }
    let slug = crate::registry::get_active_theme_slug(db, site_id).await?;
    match get_variation(db, site_id, &slug).await? {
        Some(variation) => Ok(Some(variation.settings)),
        None => Ok(None),
    }
}

/// One finding from customizer-schema validation (contract 03 §5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomizerIssue {
    pub path: String,
    pub message: String,
}

fn cissue(path: &str, message: &str) -> CustomizerIssue {
    CustomizerIssue {
        path: path.to_string(),
        message: message.to_string(),
    }
}

/// Reserved customizer keys (contract 03 §5.1): kernel-owned, a theme
/// may not redeclare them.
pub const RESERVED_CUSTOMIZER_KEYS: &[&str] = &["logo", "siteTitle", "tagline"];

/// Customizer setting types (contract 03 §5.1).
pub const CUSTOMIZER_TYPES: &[&str] = &[
    "color", "font", "image", "text", "boolean", "select", "number", "range",
];

fn valid_key(key: &str) -> bool {
    let b = key.as_bytes();
    !b.is_empty()
        && b.len() <= 40
        && (b[0].is_ascii_lowercase())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

fn valid_hex_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value[1..].bytes().all(|c| c.is_ascii_hexdigit())
}

/// Validate a theme's `wordless.customizer` schema (contract 03 §5.1–§5.2).
///
/// Pure function over the parsed theme.json: the registry calls it at
/// import time, the golden harness mirrors it in JS, and the admin
/// customizer only renders settings that pass it. A missing
/// `wordless.customizer` array is `theme_customizer_missing` — a theme
/// with no customisable settings declares `"customizer": []`
/// explicitly.
pub fn validate_customizer_schema(theme_json: &Value) -> Vec<CustomizerIssue> {
    let mut issues = Vec::new();
    let Some(wl) = theme_json.get("wordless") else {
        issues.push(cissue(
            "wordless.customizer",
            "theme_customizer_missing: no wordless.customizer array (declare [] when a theme has no customisable settings)",
        ));
        return issues;
    };
    let Some(schema) = wl.get("customizer") else {
        issues.push(cissue(
            "wordless.customizer",
            "theme_customizer_missing: no wordless.customizer array (declare [] when a theme has no customisable settings)",
        ));
        return issues;
    };
    let Some(settings) = schema.as_array() else {
        issues.push(cissue(
            "wordless.customizer",
            "theme_customizer_missing: customizer must be an array (possibly [])",
        ));
        return issues;
    };
    let mut keys: Vec<&str> = Vec::new();
    for (i, s) in settings.iter().enumerate() {
        let base = format!("wordless.customizer[{i}]");
        let Some(obj) = s.as_object() else {
            issues.push(cissue(&base, "theme_customizer_bad_setting: each setting must be an object"));
            continue;
        };
        let key = obj.get("key").and_then(|v| v.as_str()).unwrap_or("");
        if !valid_key(key) {
            issues.push(cissue(&format!("{base}.key"), &format!("theme_customizer_bad_key: \"{key}\"")));
        } else if keys.contains(&key) {
            issues.push(cissue(&format!("{base}.key"), &format!("theme_customizer_duplicate_key: \"{key}\"")));
        } else if RESERVED_CUSTOMIZER_KEYS.contains(&key) {
            issues.push(cissue(&format!("{base}.key"), &format!("theme_customizer_reserved_key: \"{key}\"")));
        }
        keys.push(key);
        let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if !CUSTOMIZER_TYPES.contains(&ty) {
            issues.push(cissue(&format!("{base}.type"), &format!("theme_customizer_bad_type: \"{ty}\"")));
            continue;
        }
        let label = obj.get("label").and_then(|v| v.as_str()).unwrap_or("");
        if label.is_empty() || label.len() > 60 {
            issues.push(cissue(&format!("{base}.label"), "theme_customizer_bad_label: label must be 1-60 chars"));
        }
        let section = obj.get("section").and_then(|v| v.as_str()).unwrap_or("");
        if section.is_empty() || section.len() > 40 {
            issues.push(cissue(&format!("{base}.section"), "theme_customizer_bad_section: section must be 1-40 chars"));
        }
        if let Some(help) = obj.get("help").and_then(|v| v.as_str()) {
            if help.is_empty() || help.len() > 200 {
                issues.push(cissue(&format!("{base}.help"), "theme_customizer_bad_help: help must be 1-200 chars"));
            }
        }
        if let Some(lp) = obj.get("livePreview") {
            if !lp.is_boolean() {
                issues.push(cissue(&format!("{base}.livePreview"), "theme_customizer_bad_live_preview: livePreview must be a boolean"));
            }
        }
        let Some(default) = obj.get("default") else {
            issues.push(cissue(&format!("{base}.default"), &format!("theme_customizer_no_default: \"{key}\"")));
            continue;
        };
        match ty {
            "color" => {
                if !default.as_str().map(valid_hex_color).unwrap_or(false) {
                    issues.push(cissue(&format!("{base}.default"), &format!("theme_customizer_bad_default: \"{key}\" colour must be #RRGGBB")));
                }
            }
            "font" => {
                if !default.is_string() || default.as_str().unwrap().is_empty() {
                    issues.push(cissue(&format!("{base}.default"), &format!("theme_customizer_bad_default: \"{key}\" font must be a font stack string")));
                }
            }
            "image" => {
                if !(default.is_null() || default.is_string()) {
                    issues.push(cissue(&format!("{base}.default"), &format!("theme_customizer_bad_default: \"{key}\" image must be a string or null")));
                }
            }
            "text" => {
                if !default.is_string() || default.as_str().unwrap().len() > 200 {
                    issues.push(cissue(&format!("{base}.default"), &format!("theme_customizer_bad_default: \"{key}\" text must be 0-200 chars")));
                }
            }
            "boolean" => {
                if !default.is_boolean() {
                    issues.push(cissue(&format!("{base}.default"), &format!("theme_customizer_bad_default: \"{key}\" must be a boolean")));
                }
            }
            "select" => {
                let options = obj.get("options").and_then(|v| v.as_array());
                match options {
                    Some(opts) if opts.len() >= 2 && opts.len() <= 20
                        && opts.iter().all(|o| {
                            o.as_str().map(|s| !s.is_empty() && s.len() <= 60).unwrap_or(false)
                        }) =>
                    {
                        let def = default.as_str().unwrap_or("");
                        if !opts.iter().any(|o| o.as_str() == Some(def)) {
                            issues.push(cissue(&format!("{base}.default"), &format!("theme_customizer_bad_default: \"{key}\" default must be one of options")));
                        }
                    }
                    _ => issues.push(cissue(
                        &format!("{base}.options"),
                        &format!("theme_customizer_bad_options: \"{key}\" needs 2-20 options of 1-60 chars"),
                    )),
                }
            }
            "number" | "range" => {
                let (min, max, step) = (
                    obj.get("min").and_then(|v| v.as_f64()),
                    obj.get("max").and_then(|v| v.as_f64()),
                    obj.get("step").and_then(|v| v.as_f64()),
                );
                match (min, max, step) {
                    (Some(lo), Some(hi), Some(st)) if lo < hi && st > 0.0 => {
                        if let Some(n) = default.as_f64() {
                            if !(lo..=hi).contains(&n) {
                                issues.push(cissue(&format!("{base}.default"), &format!("theme_customizer_bad_default: \"{key}\" default outside min/max")));
                            }
                        } else {
                            issues.push(cissue(&format!("{base}.default"), &format!("theme_customizer_bad_default: \"{key}\" must be a number")));
                        }
                    }
                    _ => issues.push(cissue(
                        &format!("{base}.min"),
                        &format!("theme_customizer_bad_range: \"{key}\" needs min < max and step > 0"),
                    )),
                }
            }
            _ => {}
        }
    }
    issues
}

// ------------------------------------------------------- schema -> settings
//
// One mapping for the whole theme set (see themes/README.md): a schema
// setting key + value becomes a concrete theme.json `settings` edit.
// Colours and fonts land on palette / font-family rows; layout choices
// land on `settings.custom` as literal CSS values (the engine emits
// them as `--wp--custom--*` on `:root`, so the theme's style.css can
// consume them with `var()`); content width lands on
// `settings.layout.contentSize`. The admin mirrors this in TS
// (`admin/src/lib/themeCustomizer.ts`) so the live preview and the
// saved variation agree.

fn settings_obj_mut<'a>(settings: &'a mut Value) -> &'a mut serde_json::Map<String, Value> {
    if !settings.is_object() {
        *settings = Value::Object(serde_json::Map::new());
    }
    settings.as_object_mut().unwrap()
}

fn section_mut<'a>(settings: &'a mut Value, section: &str) -> &'a mut serde_json::Map<String, Value> {
    let obj = settings_obj_mut(settings);
    let entry = obj
        .entry(section.to_string())
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(serde_json::Map::new());
    }
    entry.as_object_mut().unwrap()
}

fn set_palette_row(settings: &mut Value, slug: &str, color: &str) {
    let color_section = section_mut(settings, "color");
    let palette = color_section
        .entry("palette".to_string())
        .or_insert_with(|| Value::Array(vec![]));
    let rows = palette.as_array_mut().unwrap();
    if let Some(row) = rows
        .iter_mut()
        .find(|r| r.get("slug").and_then(|s| s.as_str()) == Some(slug))
    {
        row["color"] = Value::String(color.to_string());
    } else {
        rows.push(serde_json::json!({"slug": slug, "color": color, "name": slug}));
    }
}

fn set_font_family(settings: &mut Value, slug: &str, stack: &str) {
    let typo = section_mut(settings, "typography");
    let fams = typo
        .entry("fontFamilies".to_string())
        .or_insert_with(|| Value::Array(vec![]));
    let rows = fams.as_array_mut().unwrap();
    if let Some(row) = rows
        .iter_mut()
        .find(|r| r.get("slug").and_then(|s| s.as_str()) == Some(slug))
    {
        row["fontFamily"] = Value::String(stack.to_string());
    } else {
        rows.push(serde_json::json!({"slug": slug, "fontFamily": stack, "name": slug}));
    }
}

fn set_custom(settings: &mut Value, key: &str, value: Value) {
    section_mut(settings, "custom").insert(key.to_string(), value);
}

/// Apply one customizer schema setting to a theme.json `settings`
/// object, in place. `value` is the setting's new value (already
/// validated against the schema by the caller). Returns an error
/// naming the key when the key is unknown or the value is invalid
/// for it — the variation is never saved half-applied.
pub fn apply_schema_setting(
    settings: &mut Value,
    key: &str,
    value: &Value,
) -> Result<(), String> {
    match key {
        "accent_color" | "primary_color" | "surface_color" | "ink_color" => {
            let color = value.as_str().filter(|s| valid_hex_color(s)).ok_or_else(|| {
                format!("{key} must be a #RRGGBB colour")
            })?;
            let slug = match key {
                "accent_color" => "accent",
                "primary_color" => "primary",
                "surface_color" => "surface",
                _ => "contrast",
            };
            set_palette_row(settings, slug, color);
            Ok(())
        }
        "headline_font" | "body_font" => {
            let stack = value.as_str().filter(|s| !s.is_empty()).ok_or_else(|| {
                format!("{key} must be a font stack string")
            })?;
            set_font_family(settings, if key == "headline_font" { "serif" } else { "base" }, stack);
            Ok(())
        }
        "header_layout" => {
            let (direction, align) = match value.as_str() {
                Some("inline") => ("row", "flex-start"),
                Some("centred") => ("column", "center"),
                Some("stacked") => ("column", "flex-start"),
                _ => return Err("header_layout must be inline, centred or stacked".to_string()),
            };
            set_custom(settings, "header-direction", Value::String(direction.to_string()));
            set_custom(settings, "header-align", Value::String(align.to_string()));
            Ok(())
        }
        "footer_columns" => {
            let n = value.as_str().and_then(|s| s.parse::<u32>().ok()).filter(|n| (1..=4).contains(n)).ok_or_else(|| {
                "footer_columns must be 1, 2, 3 or 4".to_string()
            })?;
            set_custom(settings, "footer-columns", Value::from(n));
            Ok(())
        }
        "show_search" | "show_tagline" => {
            let on = value.as_bool().ok_or_else(|| format!("{key} must be a boolean"))?;
            set_custom(
                settings,
                if key == "show_search" { "show-search" } else { "show-tagline" },
                Value::String(if on { "block" } else { "none" }.to_string()),
            );
            Ok(())
        }
        "sidebar_position" => match value.as_str() {
            Some("right") | Some("left") | Some("none") => {
                set_custom(settings, "sidebar-position", value.clone());
                Ok(())
            }
            _ => Err("sidebar_position must be right, left or none".to_string()),
        },
        "content_width" => {
            let n = value.as_u64().filter(|n| (560..=880).contains(n)).ok_or_else(|| {
                "content_width must be 560-880".to_string()
            })?;
            section_mut(settings, "layout")
                .insert("contentSize".to_string(), Value::String(format!("{n}px")));
            Ok(())
        }
        "section_spacing" => {
            let n = value.as_u64().filter(|n| (16..=64).contains(n)).ok_or_else(|| {
                "section_spacing must be 16-64".to_string()
            })?;
            set_custom(settings, "section-gap", Value::String(format!("{n}px")));
            Ok(())
        }
        _ => Err(format!("unknown customizer setting \"{key}\"")),
    }
}

/// The theme's default sidebar side: the saved variation's
/// `settings.custom.sidebar-position` wins, else the theme.json
/// default; `None` when neither declares one. `variation_settings`
/// is the variation's `settings` object itself (as `resolve_variation`
/// returns it). The worker reads this for layout resolution — a page's
/// stored `_wl_layout` choice still wins over it (contract 05 §5).
pub fn sidebar_position_default(
    theme_json: &Value,
    variation_settings: Option<&Value>,
) -> Option<String> {
    let customs = [
        variation_settings.and_then(|v| v.get("custom")),
        theme_json.get("settings").and_then(|s| s.get("custom")),
    ];
    for custom in customs.into_iter().flatten() {
        if let Some(pos) = custom
            .get("sidebar-position")
            .and_then(|v| v.as_str())
        {
            if ["right", "left", "none"].contains(&pos) {
                return Some(pos.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::DEFAULT_THEME_SLUG;
    use crate::test_support::{FakeDb, FakeStore};
    use futures_executor::block_on;
    use serde_json::json;

    #[test]
    fn saves_loads_and_applies_a_variation() {
        let db = FakeDb::new();
        let store = FakeStore::new();
        let variation = block_on(save_variation(
            &db, 1,
            "wordless-default",
            Some("Red"),
            &json!({ "color": { "palette": [{ "slug": "primary", "color": "#FF0000", "name": "Primary" }] } }),
        ))
        .unwrap();
        assert_eq!(variation.name, "Red");
        assert_eq!(
            block_on(get_variation(&db, 1, "wordless-default"))
                .unwrap()
                .unwrap(),
            variation
        );
        let loaded = block_on(crate::registry::load_active_theme(
            &db, 1,
            &store,
            Some(&variation.settings),
        ))
        .unwrap();
        assert!(
            loaded
                .stylesheet
                .contains("--wp--preset--color--primary: #FF0000;"),
            "{}",
            loaded.stylesheet
        );
        assert!(
            loaded
                .stylesheet
                .contains("--wp--preset--color--base: #FFFFFF;"),
            "{}",
            loaded.stylesheet
        );
        // The stylesheet hash must change with the variation, or the live
        // site's /theme.css?v=<hash> link would keep serving cached CSS.
        let unvaried = block_on(crate::registry::load_active_theme(&db, 1, &store, None)).unwrap();
        assert_ne!(loaded.stylesheet_hash, unvaried.stylesheet_hash);
    }

    #[test]
    fn rejects_invalid_variation() {
        let db = FakeDb::new();
        let err = block_on(save_variation(
            &db, 1,
            "wordless-default",
            None,
            &json!({ "color": { "palette": [{ "slug": "x", "name": "X" }] } }),
        ))
        .unwrap_err();
        assert!(err.message.contains("invalid"), "{}", err.message);
    }

    #[test]
    fn rejects_variation_on_classic_theme() {
        let db = FakeDb::new();
        let store = FakeStore::new();
        // Import a classic theme first (reuse the registry import).
        let zip = {
            use std::io::Write;
            use zip::write::{SimpleFileOptions, ZipWriter};
            let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            writer.start_file("style.css", opts).unwrap();
            writer
                .write_all(b"/*\nTheme Name: Classic Sample\nVersion: 1.0.0\nText Domain: classic-sample\n*/\nbody { background: #fff; }\n")
                .unwrap();
            writer.start_file("index.php", opts).unwrap();
            writer
                .write_all(b"<?php\nget_header();\nthe_content();\nget_footer();\n")
                .unwrap();
            writer.finish().unwrap().into_inner()
        };
        block_on(crate::registry::import_classic_theme(
            &db,
            &store,
            "classic-sample.zip",
            &zip,
            Some(&crate::test_converter::TestConverter),
        ))
        .unwrap();
        let err = block_on(save_variation(&db, 1, "classic-sample", None, &json!({}))).unwrap_err();
        assert!(err.message.contains("block themes only"), "{}", err.message);
    }

    #[test]
    fn creates_preview_token_and_honours_expiry() {
        let db = FakeDb::new();
        let preview = block_on(create_preview(
            &db, 1,
            "wordless-default",
            &json!({ "color": { "palette": [{ "slug": "primary", "color": "#00FF00", "name": "Primary" }] } }),
        ))
        .unwrap();
        assert_eq!(preview.token.len(), 32);
        assert!(preview.token.bytes().all(|b| b.is_ascii_hexdigit()));
        let resolved = block_on(get_preview(&db, 1, &preview.token)).unwrap();
        assert_eq!(
            resolved.as_ref().map(|(s, _)| s.as_str()),
            Some("wordless-default")
        );
        assert!(block_on(get_preview(&db, 1, "deadbeef")).unwrap().is_none());
        // Expire it by hand and confirm it no longer resolves.
        let mut expired = preview.clone();
        expired.expires_at = "2020-01-01T00:00:00.000Z".to_string();
        block_on(set_option_json(
            &db, 1,
            PREVIEW_OPTION,
            &serde_json::to_value(&expired).unwrap(),
        ))
        .unwrap();
        assert!(block_on(get_preview(&db, 1, &preview.token))
            .unwrap()
            .is_none());
    }

    #[test]
    fn resolve_variation_prefers_preview_then_saved_then_none() {
        let db = FakeDb::new();
        assert!(block_on(resolve_variation(&db, 1, None)).unwrap().is_none());
        block_on(save_variation(
            &db, 1,
            "wordless-default",
            Some("Red"),
            &json!({ "color": { "palette": [{ "slug": "primary", "color": "#FF0000", "name": "Primary" }] } }),
        ))
        .unwrap();
        let saved = block_on(resolve_variation(&db, 1, None)).unwrap().unwrap();
        assert_eq!(saved["color"]["palette"][0]["color"], "#FF0000");
        let preview = block_on(create_preview(
            &db, 1,
            "wordless-default",
            &json!({ "color": { "palette": [{ "slug": "primary", "color": "#00FF00", "name": "Primary" }] } }),
        ))
        .unwrap();
        let via_preview = block_on(resolve_variation(&db, 1, Some(&preview.token)))
            .unwrap()
            .unwrap();
        assert_eq!(via_preview["color"]["palette"][0]["color"], "#00FF00");
        // An unknown token falls back to the saved variation.
        let fallback = block_on(resolve_variation(&db, 1, Some("deadbeef")))
            .unwrap()
            .unwrap();
        assert_eq!(fallback["color"]["palette"][0]["color"], "#FF0000");
        assert_eq!(DEFAULT_THEME_SLUG, "wordless-default");
    }

    #[test]
    fn delete_variation_removes_saved_variation() {
        let db = FakeDb::new();
        block_on(save_variation(
            &db, 1,
            "wordless-default",
            None,
            &json!({ "color": { "palette": [{ "slug": "primary", "color": "#FF0000", "name": "Primary" }] } }),
        ))
        .unwrap();
        assert!(block_on(delete_variation(&db, 1, "wordless-default")).unwrap());
        assert!(block_on(get_variation(&db, 1, "wordless-default"))
            .unwrap()
            .is_none());
        assert!(!block_on(delete_variation(&db, 1, "wordless-default")).unwrap());
    }
}

#[cfg(test)]
mod schema_tests {
    use super::*;
    use serde_json::json;

    fn shipped_theme(slug: &str) -> Value {
        let raw = match slug {
            "wordless-default" => crate::registry::DEFAULT_THEME_JSON,
            "journal" => crate::registry::JOURNAL_THEME_JSON,
            "campus" => crate::registry::CAMPUS_THEME_JSON,
            "storefront" => crate::registry::STOREFRONT_THEME_JSON,
            "community" => crate::registry::COMMUNITY_THEME_JSON,
            "portfolio" => crate::registry::PORTFOLIO_THEME_JSON,
            "blank-canvas" => crate::registry::BLANK_CANVAS_THEME_JSON,
            _ => panic!("unknown theme {slug}"),
        };
        serde_json::from_str(raw).unwrap()
    }

    #[test]
    fn every_shipped_theme_declares_a_valid_customizer_schema() {
        for slug in [
            "wordless-default",
            "journal",
            "campus",
            "storefront",
            "community",
            "portfolio",
            "blank-canvas",
        ] {
            let theme = shipped_theme(slug);
            let issues = validate_customizer_schema(&theme);
            assert!(issues.is_empty(), "{slug}: {issues:?}");
            let schema = theme["wordless"]["customizer"].as_array().unwrap();
            assert_eq!(schema.len(), 13, "{slug}");
            // Every declared default must apply cleanly through the
            // mapping, and applying it must be a no-op against the
            // theme's own settings (the defaults agree with theme.json).
            let mut settings = theme["settings"].clone();
            let before = settings.clone();
            for s in schema {
                let key = s["key"].as_str().unwrap();
                apply_schema_setting(&mut settings, key, &s["default"]).unwrap();
            }
            assert_eq!(settings, before, "{slug}: defaults must match theme.json");
        }
    }

    #[test]
    fn schema_validation_names_each_broken_setting() {
        let bad = json!({
            "wordless": {"customizer": [
                {"key": "logo", "type": "color", "label": "Logo",
                 "default": "#FFFFFF", "section": "Colours"},
                {"key": "accent_color", "type": "color", "label": "Accent",
                 "default": "red", "section": "Colours"},
                {"key": "header_layout", "type": "select", "label": "Header",
                 "default": "diagonal", "section": "Header",
                 "options": ["inline", "centred"]},
                {"key": "content_width", "type": "range", "label": "Width",
                 "default": 900, "section": "Layout", "min": 560, "max": 880, "step": 8},
                {"key": "Bad Key", "type": "text", "label": "Bad",
                 "default": "x", "section": "Layout"},
                {"key": "no_default", "type": "boolean", "label": "No default",
                 "section": "Layout"},
            ]}
        });
        let issues = validate_customizer_schema(&bad);
        let msgs: Vec<String> = issues.iter().map(|i| i.message.clone()).collect();
        assert!(msgs.iter().any(|m| m.contains("theme_customizer_reserved_key")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("theme_customizer_bad_default") && m.contains("accent_color")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("theme_customizer_bad_default") && m.contains("header_layout")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("theme_customizer_bad_default") && m.contains("content_width")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("theme_customizer_bad_key")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("theme_customizer_no_default")), "{msgs:?}");
    }

    #[test]
    fn missing_customizer_is_reported_not_panicked() {
        let issues = validate_customizer_schema(&json!({"wordless": {}}));
        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.contains("theme_customizer_missing"), "{:?}", issues[0]);
        let issues = validate_customizer_schema(&json!({"wordless": {"customizer": []}}));
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn apply_maps_each_setting_to_real_settings() {
        let mut settings = json!({
            "color": {"palette": [
                {"slug": "accent", "color": "#111111", "name": "Accent"},
                {"slug": "primary", "color": "#222222", "name": "Primary"},
            ]},
            "typography": {"fontFamilies": [
                {"slug": "base", "fontFamily": "sans", "name": "Base"},
                {"slug": "serif", "fontFamily": "serif", "name": "Serif"},
            ]},
            "layout": {"contentSize": "720px"},
            "custom": {},
        });
        apply_schema_setting(&mut settings, "accent_color", &json!("#1D4ED8")).unwrap();
        assert_eq!(settings["color"]["palette"][0]["color"], "#1D4ED8");
        apply_schema_setting(&mut settings, "headline_font", &json!("Georgia, serif")).unwrap();
        assert_eq!(settings["typography"]["fontFamilies"][1]["fontFamily"], "Georgia, serif");
        apply_schema_setting(&mut settings, "header_layout", &json!("centred")).unwrap();
        assert_eq!(settings["custom"]["header-direction"], "column");
        assert_eq!(settings["custom"]["header-align"], "center");
        apply_schema_setting(&mut settings, "footer_columns", &json!("2")).unwrap();
        assert_eq!(settings["custom"]["footer-columns"], 2);
        apply_schema_setting(&mut settings, "show_search", &json!(false)).unwrap();
        assert_eq!(settings["custom"]["show-search"], "none");
        apply_schema_setting(&mut settings, "sidebar_position", &json!("left")).unwrap();
        assert_eq!(settings["custom"]["sidebar-position"], "left");
        apply_schema_setting(&mut settings, "content_width", &json!(680)).unwrap();
        assert_eq!(settings["layout"]["contentSize"], "680px");
        apply_schema_setting(&mut settings, "section_spacing", &json!(48)).unwrap();
        assert_eq!(settings["custom"]["section-gap"], "48px");
        // Rejects bad values without touching the settings.
        assert!(apply_schema_setting(&mut settings, "accent_color", &json!("red")).is_err());
        assert!(apply_schema_setting(&mut settings, "header_layout", &json!("diagonal")).is_err());
        assert!(apply_schema_setting(&mut settings, "content_width", &json!(900)).is_err());
        assert!(apply_schema_setting(&mut settings, "nope", &json!(1)).is_err());
    }

    #[test]
    fn sidebar_default_prefers_variation_then_theme() {
        let theme = shipped_theme("portfolio");
        // Portfolio declares none in theme.json.
        assert_eq!(sidebar_position_default(&theme, None), Some("none".to_string()));
        let journal = shipped_theme("journal");
        assert_eq!(sidebar_position_default(&journal, None), Some("right".to_string()));
        // A saved variation overrides the theme default.
        let over = sidebar_position_default(
            &journal,
            Some(&json!({"custom": {"sidebar-position": "left"}})),
        );
        assert_eq!(over, Some("left".to_string()));
        // An invalid value in the variation falls through to the theme.
        let bad = sidebar_position_default(
            &journal,
            Some(&json!({"custom": {"sidebar-position": "upside-down"}})),
        );
        assert_eq!(bad, Some("right".to_string()));
    }
}
