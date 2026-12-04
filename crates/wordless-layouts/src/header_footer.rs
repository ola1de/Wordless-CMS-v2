//! Header / footer builder configuration (05 §8): editable from
//! Appearance, not code. One site option, `wl_header_footer`.
//!
//! ```json
//! {
//!   "logo": null,
//!   "menuLocation": "primary",
//!   "showSearch": true,
//!   "buttons": [{ "label": "Get started", "url": "/pricing" }],
//!   "announcementBar": { "text": "Admissions open for 2027", "url": "/school/admissions" }
//! }
//! ```
//!
//! Validation rejects bad values with the field named
//! (`header_footer_bad_<field>`); the previous good value stays.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where the primary menu renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MenuLocation {
    Primary,
    Secondary,
    None,
}

impl MenuLocation {
    pub fn parse(s: &str) -> Option<MenuLocation> {
        match s {
            "primary" => Some(MenuLocation::Primary),
            "secondary" => Some(MenuLocation::Secondary),
            "none" => Some(MenuLocation::None),
            _ => None,
        }
    }
}

/// One header button (0–3 allowed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderButton {
    pub label: String,
    pub url: String,
}

/// The announcement bar above the header, or `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnouncementBar {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// The whole header/footer configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaderFooterConfig {
    /// R2 media key or site-relative URL; `None` = site title text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    #[serde(rename = "menuLocation", default = "default_menu_location")]
    pub menu_location: MenuLocation,
    #[serde(rename = "showSearch", default = "default_true")]
    pub show_search: bool,
    #[serde(default)]
    pub buttons: Vec<HeaderButton>,
    #[serde(rename = "announcementBar", default, skip_serializing_if = "Option::is_none")]
    pub announcement_bar: Option<AnnouncementBar>,
}

fn default_menu_location() -> MenuLocation {
    MenuLocation::Primary
}

fn default_true() -> bool {
    true
}

impl Default for HeaderFooterConfig {
    fn default() -> Self {
        HeaderFooterConfig {
            logo: None,
            menu_location: MenuLocation::Primary,
            show_search: true,
            buttons: vec![],
            announcement_bar: None,
        }
    }
}

impl HeaderFooterConfig {
    /// The site option key (05 §8).
    pub const OPTION_KEY: &'static str = "wl_header_footer";
}

/// One validation error: the field and the rule it broke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderFooterError {
    /// e.g. `header_footer_bad_logo`.
    pub code: String,
    pub message: String,
}

fn err(field: &str, message: String) -> HeaderFooterError {
    HeaderFooterError {
        code: format!("header_footer_bad_{field}"),
        message,
    }
}

fn url_ok(url: &str) -> bool {
    // Site-relative (`/…`) or absolute https. No external http, no
    // javascript:, no protocol-relative.
    if let Some(path) = url.strip_prefix('/') {
        return !path.starts_with('/') && !url.contains(char::is_whitespace);
    }
    url.starts_with("https://")
        && url.len() > "https://".len()
        && !url.contains(char::is_whitespace)
}

/// Parse + validate a header/footer config value. Returns the config
/// or the list of errors (all of them, so the editor can show each
/// field's problem at once).
pub fn parse_header_footer(value: &Value) -> Result<HeaderFooterConfig, Vec<HeaderFooterError>> {
    let mut errors = Vec::new();
    let obj = match value.as_object() {
        Some(o) => o,
        None => {
            return Err(vec![err(
                "config",
                "Header/footer settings must be a JSON object.".to_string(),
            )]);
        }
    };
    let mut config = HeaderFooterConfig::default();
    if let Some(logo) = obj.get("logo") {
        match logo {
            Value::Null => config.logo = None,
            Value::String(s) => {
                if s.is_empty() || s.len() > 500 || s.contains(char::is_whitespace) {
                    errors.push(err(
                        "logo",
                        "Logo must be an R2 media key or a site-relative URL (no spaces, under 500 chars).".to_string(),
                    ));
                } else if s.starts_with("http://") || s.starts_with("https://") {
                    errors.push(err(
                        "logo",
                        "Logo must not be an external URL — upload it to the media library instead.".to_string(),
                    ));
                } else {
                    config.logo = Some(s.clone());
                }
            }
            _ => errors.push(err("logo", "Logo must be a string or null.".to_string())),
        }
    }
    if let Some(loc) = obj.get("menuLocation").and_then(|v| v.as_str()) {
        match MenuLocation::parse(loc) {
            Some(m) => config.menu_location = m,
            None => errors.push(err(
                "menuLocation",
                "Menu location must be \"primary\", \"secondary\" or \"none\".".to_string(),
            )),
        }
    }
    if let Some(show) = obj.get("showSearch") {
        match show.as_bool() {
            Some(b) => config.show_search = b,
            None => errors.push(err("showSearch", "showSearch must be true or false.".to_string())),
        }
    }
    if let Some(buttons) = obj.get("buttons") {
        match buttons.as_array() {
            Some(arr) => {
                if arr.len() > 3 {
                    errors.push(err("buttons", "At most 3 header buttons.".to_string()));
                } else {
                    for (i, b) in arr.iter().enumerate() {
                        let label = b.get("label").and_then(|v| v.as_str()).unwrap_or("");
                        let url = b.get("url").and_then(|v| v.as_str()).unwrap_or("");
                        if label.trim().is_empty() || label.len() > 40 {
                            errors.push(err(
                                "buttons",
                                format!("Button {} needs a label of 1–40 chars.", i + 1),
                            ));
                        } else if !url_ok(url) {
                            errors.push(err(
                                "buttons",
                                format!("Button {} needs a site-relative or https URL.", i + 1),
                            ));
                        } else {
                            config.buttons.push(HeaderButton {
                                label: label.to_string(),
                                url: url.to_string(),
                            });
                        }
                    }
                }
            }
            None => errors.push(err("buttons", "buttons must be an array.".to_string())),
        }
    }
    if let Some(bar) = obj.get("announcementBar") {
        match bar {
            Value::Null => config.announcement_bar = None,
            Value::Object(_) => {
                let text = bar.get("text").and_then(|v| v.as_str()).unwrap_or("");
                if text.trim().is_empty() || text.len() > 140 {
                    errors.push(err(
                        "announcementBar",
                        "Announcement text must be 1–140 chars.".to_string(),
                    ));
                } else {
                    let url = bar.get("url").and_then(|v| v.as_str()).map(|s| s.to_string());
                    if let Some(u) = &url {
                        if !url_ok(u) {
                            errors.push(err(
                                "announcementBar",
                                "Announcement URL must be site-relative or https.".to_string(),
                            ));
                        }
                    }
                    if errors.is_empty() {
                        config.announcement_bar = Some(AnnouncementBar {
                            text: text.to_string(),
                            url,
                        });
                    }
                }
            }
            _ => errors.push(err(
                "announcementBar",
                "Announcement bar must be an object or null.".to_string(),
            )),
        }
    }
    if errors.is_empty() {
        Ok(config)
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_are_sane() {
        let c = parse_header_footer(&json!({})).unwrap();
        assert_eq!(c.menu_location, MenuLocation::Primary);
        assert!(c.show_search);
        assert!(c.buttons.is_empty());
        assert!(c.announcement_bar.is_none());
    }

    #[test]
    fn full_config_parses() {
        let c = parse_header_footer(&json!({
            "logo": "2026/12/logo.png",
            "menuLocation": "secondary",
            "showSearch": false,
            "buttons": [{ "label": "Apply", "url": "/school/admissions" }],
            "announcementBar": { "text": "Admissions open", "url": "/school/admissions" }
        }))
        .unwrap();
        assert_eq!(c.logo.as_deref(), Some("2026/12/logo.png"));
        assert_eq!(c.menu_location, MenuLocation::Secondary);
        assert!(!c.show_search);
        assert_eq!(c.buttons.len(), 1);
        assert_eq!(c.announcement_bar.as_ref().unwrap().text, "Admissions open");
    }

    #[test]
    fn bad_values_are_named_per_field() {
        let e = parse_header_footer(&json!({
            "logo": "https://evil.example/logo.png",
            "menuLocation": "top",
            "buttons": [
                { "label": "A", "url": "/ok" },
                { "label": "B", "url": "/ok" },
                { "label": "C", "url": "/ok" },
                { "label": "D", "url": "/ok" }
            ],
            "announcementBar": { "text": "" }
        }))
        .unwrap_err();
        let codes: Vec<&str> = e.iter().map(|x| x.code.as_str()).collect();
        assert!(codes.contains(&"header_footer_bad_logo"));
        assert!(codes.contains(&"header_footer_bad_menuLocation"));
        assert!(codes.contains(&"header_footer_bad_buttons"));
        assert!(codes.contains(&"header_footer_bad_announcementBar"));
    }
}
