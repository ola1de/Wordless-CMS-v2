//! Theme widget areas + suite variant slots (theme pack).
//!
//! A theme declares its fillable areas in `theme.json`:
//! - `wordless.regions`: the four contract regions (03 §4) with their
//!   named `areas` — `header`, `footer`, `sidebar` (may be `null`),
//!   `after-content`. The Layout editor fills these areas; the Themes
//!   page shows them with the layout diagram.
//! - `wordless.suites`: per-suite slots (`edu`, `market`, `socio`) —
//!   which plugin templates the theme ships for the suite and which
//!   named areas the suite's pages offer.
//!
//! Pure functions over the parsed theme.json, so the registry, the
//! golden harness and the admin all read the same declarations.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One fillable widget area inside a region.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetArea {
    /// The contract region (`header`, `footer`, `sidebar`, `after-content`).
    pub region: String,
    /// The area name inside the region (e.g. `notice-board`).
    pub name: String,
}

/// One suite's variant slots: the templates the theme ships for it
/// and the named areas its pages offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiteSlots {
    /// `edu`, `market` or `socio`.
    pub suite: String,
    /// Template files the theme ships for this suite.
    pub templates: Vec<String>,
    /// Named widget areas on the suite's pages.
    pub areas: Vec<String>,
}

/// One finding from widget-area / suite-slot validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeAreaIssue {
    pub path: String,
    pub message: String,
}

/// The contract region names (03 §4). `sidebar` may be `null`.
pub const KNOWN_REGIONS: &[&str] = &["header", "footer", "sidebar", "after-content"];
/// The suite keys in `wordless.suites`.
pub const KNOWN_SUITES: &[&str] = &["edu", "market", "socio"];

/// All widget areas a theme declares, in region order
/// (header, footer, sidebar, after-content).
pub fn theme_widget_areas(theme_json: &Value) -> Vec<WidgetArea> {
    let mut out = Vec::new();
    let Some(regions) = theme_json
        .get("wordless")
        .and_then(|w| w.get("regions"))
        .and_then(|r| r.as_object())
    else {
        return out;
    };
    for region in KNOWN_REGIONS {
        let Some(area_list) = regions
            .get(*region)
            .and_then(|r| r.get("areas"))
            .and_then(|a| a.as_array())
        else {
            continue;
        };
        for area in area_list {
            if let Some(name) = area.as_str() {
                if !name.is_empty() {
                    out.push(WidgetArea {
                        region: region.to_string(),
                        name: name.to_string(),
                    });
                }
            }
        }
    }
    out
}

/// The suite slots a theme declares, in suite order (edu, market, socio).
pub fn theme_suite_slots(theme_json: &Value) -> Vec<SuiteSlots> {
    let mut out = Vec::new();
    let Some(suites) = theme_json
        .get("wordless")
        .and_then(|w| w.get("suites"))
        .and_then(|s| s.as_object())
    else {
        return out;
    };
    for suite in KNOWN_SUITES {
        let Some(entry) = suites.get(*suite) else {
            continue;
        };
        let templates = entry
            .get("templates")
            .and_then(|t| t.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let areas = entry
            .get("areas")
            .and_then(|a| a.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        out.push(SuiteSlots {
            suite: suite.to_string(),
            templates,
            areas,
        });
    }
    out
}

/// Validate a theme's regions + suite slots (contract 03 §4, theme
/// pack). Returns every finding; an empty vec means the theme's areas
/// are well-formed.
pub fn validate_theme_areas(theme_json: &Value) -> Vec<ThemeAreaIssue> {
    let mut issues = Vec::new();
    let issue = |path: &str, message: String| ThemeAreaIssue {
        path: path.to_string(),
        message,
    };
    let Some(wl) = theme_json.get("wordless") else {
        issues.push(issue(
            "wordless.regions",
            "theme_regions_missing: no wordless.regions object".to_string(),
        ));
        return issues;
    };
    match wl.get("regions") {
        Some(regions) if regions.is_object() => {
            let obj = regions.as_object().unwrap();
            for name in obj.keys() {
                if !KNOWN_REGIONS.contains(&name.as_str()) {
                    issues.push(issue(
                        &format!("wordless.regions.{name}"),
                        format!("theme_region_unknown: \"{name}\""),
                    ));
                }
            }
            for required in ["header", "footer"] {
                if obj.get(required).is_none() {
                    issues.push(issue(
                        "wordless.regions",
                        format!("theme_regions_missing: {required}"),
                    ));
                }
            }
            for (name, value) in obj {
                if value.is_null() {
                    if name != "sidebar" && name != "after-content" {
                        issues.push(issue(
                            &format!("wordless.regions.{name}"),
                            format!("theme_regions_missing: {name} may not be null"),
                        ));
                    }
                    continue;
                }
                let Some(region) = value.as_object() else {
                    issues.push(issue(
                        &format!("wordless.regions.{name}"),
                        format!("theme_region_bad: \"{name}\" must be an object or null"),
                    ));
                    continue;
                };
                match region.get("areas") {
                    Some(Value::Array(areas)) => {
                        for area in areas {
                            if !area.as_str().map(|s| !s.is_empty()).unwrap_or(false) {
                                issues.push(issue(
                                    &format!("wordless.regions.{name}.areas"),
                                    "theme_region_bad_area: areas must be non-empty strings".to_string(),
                                ));
                            }
                        }
                    }
                    _ => issues.push(issue(
                        &format!("wordless.regions.{name}.areas"),
                        format!("theme_region_bad_area: \"{name}\" needs an areas array"),
                    )),
                }
            }
        }
        _ => issues.push(issue(
            "wordless.regions",
            "theme_regions_missing: no wordless.regions object".to_string(),
        )),
    }
    if let Some(suites) = wl.get("suites") {
        if let Some(obj) = suites.as_object() {
            for name in obj.keys() {
                if !KNOWN_SUITES.contains(&name.as_str()) {
                    issues.push(issue(
                        &format!("wordless.suites.{name}"),
                        format!("theme_suite_unknown: \"{name}\""),
                    ));
                }
            }
            for (name, entry) in obj {
                let templates = entry
                    .get("templates")
                    .and_then(|t| t.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                if templates == 0 {
                    issues.push(issue(
                        &format!("wordless.suites.{name}.templates"),
                        format!("theme_suite_no_templates: \"{name}\" lists no templates"),
                    ));
                }
                if let Some(ts) = entry.get("templates").and_then(|t| t.as_array()) {
                    for t in ts {
                        if !t.as_str().map(|s| s.ends_with(".html")).unwrap_or(false) {
                            issues.push(issue(
                                &format!("wordless.suites.{name}.templates"),
                                format!("theme_suite_bad_template: {t} must end .html"),
                            ));
                        }
                    }
                }
                let areas = entry
                    .get("areas")
                    .and_then(|a| a.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                if areas == 0 {
                    issues.push(issue(
                        &format!("wordless.suites.{name}.areas"),
                        format!("theme_suite_no_areas: \"{name}\" lists no areas"),
                    ));
                }
            }
        }
    }
    issues
}

#[cfg(test)]
mod tests {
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
    fn every_shipped_theme_declares_areas_and_suite_slots() {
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
            let issues = validate_theme_areas(&theme);
            assert!(issues.is_empty(), "{slug}: {issues:?}");
            let areas = theme_widget_areas(&theme);
            assert!(areas.iter().any(|a| a.region == "header"), "{slug}");
            assert!(areas.iter().any(|a| a.region == "footer"), "{slug}");
            assert!(areas.iter().any(|a| a.name == "search" || a.region == "header"), "{slug}");
            let suites = theme_suite_slots(&theme);
            assert_eq!(suites.len(), 3, "{slug}");
            let edu = suites.iter().find(|s| s.suite == "edu").unwrap();
            assert!(edu.templates.contains(&"course.html".to_string()), "{slug}");
            assert!(edu.templates.contains(&"exam.html".to_string()), "{slug}");
            let market = suites.iter().find(|s| s.suite == "market").unwrap();
            assert!(market.templates.contains(&"product.html".to_string()), "{slug}");
            let socio = suites.iter().find(|s| s.suite == "socio").unwrap();
            assert!(socio.templates.contains(&"profile.html".to_string()), "{slug}");
            // Every suite template the theme claims must be a file the
            // theme actually ships (else the slot is a lie).
            let files: Vec<&str> = match slug {
                "wordless-default" => crate::registry::DEFAULT_THEME_FILES.iter().map(|(p, _)| *p).collect(),
                "journal" => crate::registry::JOURNAL_THEME_FILES.iter().map(|(p, _)| *p).collect(),
                "campus" => crate::registry::CAMPUS_THEME_FILES.iter().map(|(p, _)| *p).collect(),
                "storefront" => crate::registry::STOREFRONT_THEME_FILES.iter().map(|(p, _)| *p).collect(),
                "community" => crate::registry::COMMUNITY_THEME_FILES.iter().map(|(p, _)| *p).collect(),
                "portfolio" => crate::registry::PORTFOLIO_THEME_FILES.iter().map(|(p, _)| *p).collect(),
                "blank-canvas" => crate::registry::BLANK_CANVAS_THEME_FILES.iter().map(|(p, _)| *p).collect(),
                _ => unreachable!(),
            };
            for suite in &suites {
                for t in &suite.templates {
                    assert!(
                        files.contains(&format!("templates/{t}").as_str()),
                        "{slug}: suite {} claims {t} which the theme does not ship",
                        suite.suite
                    );
                }
            }
        }
    }

    #[test]
    fn portfolio_and_blank_canvas_declare_no_sidebar() {
        for slug in ["portfolio", "blank-canvas"] {
            let theme = shipped_theme(slug);
            assert!(theme["wordless"]["regions"]["sidebar"].is_null(), "{slug}");
            let areas = theme_widget_areas(&theme);
            assert!(!areas.iter().any(|a| a.region == "sidebar"), "{slug}");
            assert!(validate_theme_areas(&theme).is_empty(), "{slug}");
        }
    }

    #[test]
    fn area_validation_names_unknown_regions_and_suites() {
        let bad = json!({
            "wordless": {
                "regions": {
                    "header": {"widgets": true, "areas": ["logo"]},
                    "promo": {"widgets": true, "areas": ["sale"]},
                    "sidebar": {"widgets": true, "areas": [""]},
                },
                "suites": {"games": {"templates": [], "areas": []}},
            }
        });
        let issues = validate_theme_areas(&bad);
        let msgs: Vec<String> = issues.iter().map(|i| i.message.clone()).collect();
        assert!(msgs.iter().any(|m| m.contains("theme_regions_missing: footer")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("theme_region_unknown")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("theme_region_bad_area")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("theme_suite_unknown")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("theme_suite_no_templates")), "{msgs:?}");
    }
}
