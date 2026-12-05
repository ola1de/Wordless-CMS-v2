//! The `ad` gadget: the first-class builder element and Layout
//! gadget (docs/v3/10-ads-contract.md §4).
//!
//! ONE stable type — `ad` — is shared by the Visual Builder palette,
//! the Blogger-style Layout editor (built in parallel; it hosts this
//! gadget in any section), and the Blogger AdSense import (§8).
//! A gadget's settings are either a reference to a stored unit
//! (`unit_id`) or an inline spec (network + slot + format). A stored
//! unit wins when `unit_id` names one; otherwise the inline spec
//! renders. This keeps the Layout editor simple (drop the gadget,
//! pick a unit or fill in the fields) and the renderer single-pathed.

use serde_json::{json, Value};

use crate::model::{AdFormat, Network, Placement};
use crate::render::ResolvedUnit;

/// The stable widget/gadget type. Do not rename: the builder
/// palette, the Layout editor, the Elementor renderer and the
/// Blogger importer all key on this string.
pub const AD_WIDGET_TYPE: &str = "ad";

/// The settings schema for the `ad` gadget, in the same shape as
/// the builder palette `fields` (see `wordless-builder::palette`):
/// a JSON object with a `fields` array. The admin settings panel
/// renders from this — no per-widget UI code.
pub fn ad_gadget_schema_json() -> Value {
    json!({
        "type": AD_WIDGET_TYPE,
        "label": "Ad",
        "icon": "priceTag",
        "description": "An ad slot: pick a saved ad unit, or fill in a network and slot here.",
        "fields": [
            { "key": "unit_id", "label": "Saved ad unit (optional — leave empty to fill in below)", "kind": "text", "options": [], "placeholder": "e.g. 12" },
            { "key": "network", "label": "Network", "kind": "select", "options": ["adsense", "medianet", "ezoic", "adsterra", "propeller", "generic", "house"], "placeholder": "" },
            { "key": "slot", "label": "Ad slot / unit ID", "kind": "text", "options": [], "placeholder": "AdSense slot, Media.net unit ID, zone ID…" },
            { "key": "format", "label": "Format", "kind": "select", "options": ["responsive", "in-article", "in-feed", "fixed"], "placeholder": "" },
            { "key": "placement", "label": "Placement (where this gadget sits)", "kind": "select", "options": ["header", "sidebar", "footer", "in-content", "in-feed", "sticky", "floating"], "placeholder": "" },
            { "key": "width", "label": "Width (px, fixed size only)", "kind": "number", "options": [], "placeholder": "300" },
            { "key": "height", "label": "Height (px, fixed size only)", "kind": "number", "options": [], "placeholder": "250" },
            { "key": "layout_key", "label": "In-feed layout key (optional)", "kind": "text", "options": [], "placeholder": "" },
            { "key": "custom_code", "label": "Pasted ad code (other networks only)", "kind": "textarea", "options": [], "placeholder": "Paste the network's ad code here" },
            { "key": "script_url", "label": "Script URL (Adsterra / PropellerAds / Ezoic)", "kind": "url", "options": [], "placeholder": "https://…" },
            { "key": "house_image_url", "label": "House ad image URL", "kind": "url", "options": [], "placeholder": "https://…" },
            { "key": "house_link_url", "label": "House ad link", "kind": "url", "options": [], "placeholder": "https://…" },
            { "key": "house_alt", "label": "House ad alt text", "kind": "text", "options": [], "placeholder": "What the banner shows" },
        ],
    })
}

/// Resolve gadget settings (a JSON object) to a [`ResolvedUnit`).
/// Returns `None` when the settings name neither a usable unit id
/// nor a usable inline spec. `stored` is called with the `unit_id`
/// when one is set, and should return the stored unit for it.
pub fn resolve_gadget_settings<F>(settings: &Value, stored: F) -> Option<ResolvedUnit>
where
    F: Fn(i64) -> Option<crate::model::AdUnit>,
{
    if let Some(id) = settings
        .get("unit_id")
        .and_then(|v| v.as_str())
        .and_then(|s| s.trim().parse::<i64>().ok())
        .filter(|id| *id > 0)
    {
        if let Some(unit) = stored(id) {
            return Some(ResolvedUnit::from(&unit));
        }
        // An unknown unit id falls through to the inline spec rather
        // than rendering nothing — the author still sees their ad.
    }
    let network = settings
        .get("network")
        .and_then(|v| v.as_str())
        .and_then(Network::parse)
        .unwrap_or(Network::Adsense);
    let format = settings
        .get("format")
        .and_then(|v| v.as_str())
        .and_then(AdFormat::parse)
        .unwrap_or(AdFormat::Responsive);
    let placement = settings
        .get("placement")
        .and_then(|v| v.as_str())
        .and_then(Placement::parse)
        .unwrap_or(Placement::Sidebar);
    let slot = settings
        .get("slot")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let custom_code = settings
        .get("custom_code")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let house_image_url = settings
        .get("house_image_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    // A gadget with nothing to show renders nothing.
    let has_spec = match network {
        Network::House => !house_image_url.trim().is_empty(),
        Network::Generic => !custom_code.trim().is_empty(),
        _ => !slot.trim().is_empty(),
    };
    if !has_spec {
        return None;
    }
    let num = |key: &str| {
        settings
            .get(key)
            .and_then(|v| v.as_u64())
            .map(|n| n as u32)
            .or_else(|| {
                settings
                    .get(key)
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.trim().parse::<u32>().ok())
            })
    };
    Some(ResolvedUnit {
        placement,
        network,
        slot,
        format,
        width: num("width"),
        height: num("height"),
        layout_key: settings
            .get("layout_key")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        custom_code,
        script_url: settings
            .get("script_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        house_image_url,
        house_link_url: settings
            .get("house_link_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        house_alt: settings
            .get("house_alt")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        unit_id: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AdSettings, AdUnit};

    fn stored_unit() -> AdUnit {
        AdUnit {
            id: 12,
            site_id: 1,
            name: "Sidebar display".to_string(),
            placement: Placement::Sidebar,
            network: Network::Adsense,
            slot: "1234567890".to_string(),
            format: AdFormat::Responsive,
            width: None,
            height: None,
            layout_key: String::new(),
            custom_code: String::new(),
            script_url: String::new(),
            house_image_url: String::new(),
            house_link_url: String::new(),
            house_alt: String::new(),
            after_paragraphs: None,
            every_n: None,
            show_on: "all".to_string(),
            enabled: true,
            house_clicks: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn schema_is_stable_and_well_formed() {
        let schema = ad_gadget_schema_json();
        assert_eq!(schema["type"], "ad");
        assert_eq!(schema["label"], "Ad");
        let fields = schema["fields"].as_array().unwrap();
        assert!(fields.iter().any(|f| f["key"] == "unit_id"));
        assert!(fields.iter().any(|f| f["key"] == "network"));
        assert!(fields.iter().any(|f| f["key"] == "slot"));
        assert!(fields.iter().any(|f| f["key"] == "format"));
        assert!(fields.iter().any(|f| f["key"] == "placement"));
        // Every field has the keys the admin panel reads.
        for f in fields {
            assert!(f.get("key").is_some(), "{f:?}");
            assert!(f.get("label").is_some(), "{f:?}");
            assert!(f.get("kind").is_some(), "{f:?}");
        }
    }

    #[test]
    fn gadget_resolves_a_stored_unit_first() {
        let settings = json!({ "unit_id": "12", "network": "house" });
        let resolved = resolve_gadget_settings(&settings, |id| {
            if id == 12 {
                Some(stored_unit())
            } else {
                None
            }
        })
        .unwrap();
        assert_eq!(resolved.unit_id, 12);
        assert_eq!(resolved.network, Network::Adsense);
        assert_eq!(resolved.slot, "1234567890");
    }

    #[test]
    fn gadget_falls_back_to_the_inline_spec() {
        let settings = json!({
            "unit_id": "99",
            "network": "adsense",
            "slot": "555",
            "format": "in-article",
            "placement": "in-content",
        });
        let resolved = resolve_gadget_settings(&settings, |_| None).unwrap();
        assert_eq!(resolved.unit_id, 0);
        assert_eq!(resolved.slot, "555");
        assert_eq!(resolved.format, AdFormat::InArticle);
        assert_eq!(resolved.placement, Placement::InContent);
    }

    #[test]
    fn gadget_with_nothing_to_show_resolves_to_none() {
        assert!(resolve_gadget_settings(&json!({}), |_| None).is_none());
        assert!(
            resolve_gadget_settings(&json!({ "network": "adsense", "slot": "" }), |_| None)
                .is_none()
        );
        // A house gadget needs an image; a generic one needs code.
        assert!(resolve_gadget_settings(
            &json!({ "network": "house", "house_image_url": "" }),
            |_| None
        )
        .is_none());
        assert!(resolve_gadget_settings(
            &json!({ "network": "generic", "custom_code": "" }),
            |_| None
        )
        .is_none());
        let _ = AdSettings::default();
    }
}
