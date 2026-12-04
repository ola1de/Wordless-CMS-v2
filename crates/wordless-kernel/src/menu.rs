//! Advanced menu shared types (WORDLESS v3, `docs/v3/07-menu-contract.md`).
//!
//! The CMS service (`wordless-cms`) and the public renderer
//! (`wordless-render`) both need the same answers — how a visibility
//! rule is stored and evaluated, what a mega-menu config looks like,
//! which location keys exist — so they live here, in the kernel, and
//! neither crate invents its own copy. Storage stays in the CMS crate
//! (`nav_menu_item` posts + postmeta); this module only owns the
//! values and the rules.

use serde::{Deserialize, Serialize};

/// Postmeta key for an item's visibility rule (§5 of the contract).
pub const VISIBILITY_META_KEY: &str = "_menu_item_visibility";
/// Postmeta key for an item's mega-menu config (§6 of the contract).
pub const MEGA_META_KEY: &str = "_menu_item_mega";

/// Who sees a menu item (contract §5). Serialised as tagged JSON in
/// `_menu_item_visibility`; absent meta means `All`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Visibility {
    /// Everyone, signed in or out (the default).
    All,
    /// Only a signed-in visitor.
    LoggedIn,
    /// Only a signed-out visitor.
    LoggedOut,
    /// Only a signed-in visitor whose role equals `role`.
    Role { role: String },
}

impl Default for Visibility {
    fn default() -> Self {
        Visibility::All
    }
}

impl Visibility {
    /// Parse stored JSON. Anything unparseable is `All` — the builder
    /// shows a warning for such an item; the public renderer never
    /// trusts a rule it cannot parse (see `is_visible`, which treats
    /// an unknown role as matching nobody).
    pub fn parse(raw: Option<&str>) -> Visibility {
        match raw {
            None => Visibility::All,
            Some(s) => serde_json::from_str(s).unwrap_or(Visibility::All),
        }
    }

    /// Is this item visible to a viewer? `logged_in` is whether the
    /// request has a session user; `role` is that user's kernel role
    /// slug (`administrator`, …), or `None` when signed out.
    ///
    /// Fail closed: a `Role` rule whose role is not a kernel role
    /// matches nobody, and a `Role` rule never matches a signed-out
    /// viewer.
    pub fn is_visible(&self, logged_in: bool, role: Option<&str>) -> bool {
        match self {
            Visibility::All => true,
            Visibility::LoggedIn => logged_in,
            Visibility::LoggedOut => !logged_in,
            Visibility::Role { role: wanted } => {
                if !logged_in {
                    return false;
                }
                // Unknown (non-kernel) roles match nobody until the
                // owning plugin registers a resolver (contract §5).
                if crate::capabilities::Role::from_str(wanted).is_none() {
                    return false;
                }
                role == Some(wanted.as_str())
            }
        }
    }
}

/// The featured object of a mega-menu panel (contract §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MegaFeatured {
    /// `post` | `product` | `course`.
    pub kind: String,
    pub object_id: i64,
}

/// Mega-menu config, stored as JSON in `_menu_item_mega` on a
/// top-level item (contract §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MegaConfig {
    pub enabled: bool,
    /// Column count, 1–4 (default 2).
    #[serde(default = "default_mega_columns")]
    pub columns: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub featured: Option<MegaFeatured>,
}

fn default_mega_columns() -> u8 {
    2
}

impl MegaConfig {
    /// Parse stored JSON. Returns `None` when the meta key is absent
    /// or unparseable, or when `enabled` is false.
    pub fn parse(raw: Option<&str>) -> Option<MegaConfig> {
        let parsed: MegaConfig = serde_json::from_str(raw?).ok()?;
        if !parsed.enabled {
            return None;
        }
        Some(MegaConfig {
            enabled: true,
            columns: parsed.columns.clamp(1, 4),
            featured: parsed.featured,
        })
    }
}

/// A menu location the builder offers (contract §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MenuLocationDef {
    pub key: &'static str,
    pub label: &'static str,
    /// Owning plugin slug, or `None` for a core location.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<&'static str>,
    /// `true` when the slot only renders once the plugin's templates
    /// land (P3); core locations are live now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub renders_later: bool,
}

/// Core locations (contract §4.1).
pub const CORE_LOCATIONS: &[MenuLocationDef] = &[
    MenuLocationDef { key: "header", label: "Header", plugin: None, renders_later: false },
    MenuLocationDef { key: "mobile", label: "Mobile", plugin: None, renders_later: false },
    MenuLocationDef { key: "footer", label: "Footer", plugin: None, renders_later: false },
    MenuLocationDef { key: "sidebar", label: "Sidebar", plugin: None, renders_later: false },
];

/// First-party plugin locations (contract §4.3). The suites are v2
/// core, active by definition until P3 registers them as plugin
/// instances; their slots render with the P3 plugin templates.
pub const PLUGIN_LOCATIONS: &[MenuLocationDef] = &[
    MenuLocationDef { key: "edu:school", label: "School (Edu)", plugin: Some("edu"), renders_later: true },
    MenuLocationDef { key: "market:shop", label: "Shop (Market)", plugin: Some("market"), renders_later: true },
    MenuLocationDef { key: "socio:community", label: "Community (Socio)", plugin: Some("socio"), renders_later: true },
];

/// The v2 location key `primary` is a legacy alias for `header`
/// (contract §4.1). New code never writes it; every read maps it.
pub fn canonical_location_key(key: &str) -> std::borrow::Cow<'_, str> {
    let lowered = key.trim().to_lowercase();
    if lowered == "primary" {
        std::borrow::Cow::Borrowed("header")
    } else {
        std::borrow::Cow::Owned(lowered)
    }
}

/// Is this a well-formed location key (contract §4.1)?
pub fn is_valid_location_key(key: &str) -> bool {
    let k = key.trim().to_lowercase();
    !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' || c == ':')
}

/// Split a mega panel's children into `columns` columns, left to
/// right, ceil division (contract §6). Returns one `Vec` per column;
/// no column is empty unless there are fewer children than columns.
pub fn mega_columns<T>(children: &[T], columns: usize) -> Vec<&[T]> {
    let cols = columns.clamp(1, 4);
    if children.is_empty() {
        return Vec::new();
    }
    let per = children.len().div_ceil(cols);
    let mut out: Vec<&[T]> = Vec::new();
    let mut start = 0;
    while start < children.len() {
        let end = (start + per).min(children.len());
        out.push(&children[start..end]);
        start = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_parses_and_fails_closed() {
        assert_eq!(Visibility::parse(None), Visibility::All);
        assert_eq!(
            Visibility::parse(Some(r#"{"kind":"logged_in"}"#)),
            Visibility::LoggedIn
        );
        assert_eq!(
            Visibility::parse(Some(r#"{"kind":"role","role":"subscriber"}"#)),
            Visibility::Role { role: "subscriber".to_string() }
        );
        // Garbage parses as All (builder warns); an unknown role
        // matches nobody on the public side.
        assert_eq!(Visibility::parse(Some("not json")), Visibility::All);
        let student = Visibility::Role { role: "student".to_string() };
        assert!(!student.is_visible(true, Some("student")));
        assert!(!student.is_visible(true, Some("subscriber")));
        assert!(!student.is_visible(false, None));
        let sub = Visibility::Role { role: "subscriber".to_string() };
        assert!(sub.is_visible(true, Some("subscriber")));
        assert!(!sub.is_visible(true, Some("administrator")));
        assert!(!sub.is_visible(false, None));
        assert!(Visibility::LoggedIn.is_visible(true, Some("administrator")));
        assert!(!Visibility::LoggedIn.is_visible(false, None));
        assert!(Visibility::LoggedOut.is_visible(false, None));
        assert!(!Visibility::LoggedOut.is_visible(true, Some("subscriber")));
    }

    #[test]
    fn mega_config_parses_and_clamps() {
        assert_eq!(MegaConfig::parse(None), None);
        let cfg = MegaConfig::parse(Some(
            r#"{"enabled":true,"columns":3,"featured":{"kind":"post","objectId":42}}"#,
        ))
        .unwrap();
        assert_eq!(cfg.columns, 3);
        assert_eq!(cfg.featured.as_ref().unwrap().object_id, 42);
        // Disabled means no mega menu; out-of-range columns clamp.
        assert_eq!(
            MegaConfig::parse(Some(r#"{"enabled":false,"columns":2}"#)),
            None
        );
        let cfg = MegaConfig::parse(Some(r#"{"enabled":true,"columns":9}"#)).unwrap();
        assert_eq!(cfg.columns, 4);
        let cfg = MegaConfig::parse(Some(r#"{"enabled":true}"#)).unwrap();
        assert_eq!(cfg.columns, 2);
        assert!(cfg.featured.is_none());
    }

    #[test]
    fn location_keys() {
        assert_eq!(canonical_location_key("primary"), "header");
        assert_eq!(canonical_location_key("Header"), "header");
        assert_eq!(canonical_location_key("footer"), "footer");
        assert!(is_valid_location_key("edu:school"));
        assert!(is_valid_location_key("mobile"));
        assert!(!is_valid_location_key(""));
        assert!(!is_valid_location_key("Has Space"));
    }

    #[test]
    fn mega_columns_split_evenly() {
        let kids = [1, 2, 3, 4, 5, 6, 7];
        let cols = mega_columns(&kids, 3);
        assert_eq!(cols.len(), 3);
        assert_eq!(cols[0], &[1, 2, 3]);
        assert_eq!(cols[1], &[4, 5, 6]);
        assert_eq!(cols[2], &[7]);
        let cols = mega_columns(&kids, 4);
        assert_eq!(cols.len(), 4);
        assert_eq!(cols[3], &[7]);
        assert!(mega_columns::<i32>(&[], 3).is_empty());
    }
}
