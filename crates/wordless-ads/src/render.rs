//! Public rendering of ad units.
//!
//! The consent rule, in one place (docs/v3/10-ads-contract.md §5):
//! the server NEVER emits a third-party ad script. Every tracking
//! unit renders as a labelled, reserved-space container carrying its
//! details as `data-wl-ad-*` attributes; the first-party client
//! script (`/wl-client.js`) loads the network code only when the
//! consent mode allows it. House ads are first-party and render live.
//! Generic (pasted) code rides inside an inert `<template>` until
//! the client clones it after consent — so a cached page can never
//! run a visitor's tracking code before they have said yes.
//!
//! Every slot is labelled "Advertisement" in plain words, reserves
//! its space with an inline `min-height` (no layout shift), and
//! lazy-loads its image where it has one.

use wordless_kernel::html::escape_html;

use crate::model::{
    AdFormat, AdSettings, AdUnit, AdsPageContext, ConsentMode, ConsentState, Network, Placement,
};

/// The label every slot carries, in plain words.
pub const AD_LABEL: &str = "Advertisement";

/// Inline style for the label: small, grey, uppercase — readable on
/// any theme without a stylesheet.
const LABEL_STYLE: &str = "display:block;font-size:11px;line-height:1.4;letter-spacing:.08em;text-transform:uppercase;color:#6b7280;margin:0 0 4px;text-align:center";

/// A unit's details in the shape the renderer needs. Stored units
/// and `ad`-gadget settings both resolve to this, so the two paths
/// render identically.
#[derive(Debug, Clone)]
pub struct ResolvedUnit {
    pub placement: Placement,
    pub network: Network,
    pub slot: String,
    pub format: AdFormat,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub layout_key: String,
    pub custom_code: String,
    pub script_url: String,
    pub house_image_url: String,
    pub house_link_url: String,
    pub house_alt: String,
    /// The stored unit id, or 0 for an ad-hoc gadget spec.
    pub unit_id: i64,
}

impl From<&AdUnit> for ResolvedUnit {
    fn from(u: &AdUnit) -> Self {
        ResolvedUnit {
            placement: u.placement,
            network: u.network,
            slot: u.slot.clone(),
            format: u.format,
            width: u.width,
            height: u.height,
            layout_key: u.layout_key.clone(),
            custom_code: u.custom_code.clone(),
            script_url: u.script_url.clone(),
            house_image_url: u.house_image_url.clone(),
            house_link_url: u.house_link_url.clone(),
            house_alt: u.house_alt.clone(),
            unit_id: u.id,
        }
    }
}

/// True when this unit's network code must wait for consent under
/// this mode and state. House ads never wait.
pub fn tracking_blocked(network: Network, mode: ConsentMode, consent: ConsentState) -> bool {
    network.is_tracking() && !consent.tracking_allowed(mode)
}

fn wrapper_attrs(unit: &ResolvedUnit, settings: &AdSettings, blocked: bool) -> String {
    let min_height = unit.format.reserved_min_height(unit.height);
    let mut style = format!("min-height:{min_height}px");
    if unit.format == AdFormat::Fixed {
        if let (Some(w), Some(h)) = (unit.width, unit.height) {
            style = format!("width:{w}px;max-width:100%;min-height:{h}px");
        }
    }
    if unit.placement == Placement::Sticky {
        style = format!("{style};position:fixed;left:0;right:0;bottom:0;z-index:60;background:#ffffff;border-top:1px solid #e5e7eb;padding:8px 12px");
    }
    if unit.placement == Placement::Floating {
        style = format!("{style};position:fixed;right:16px;bottom:16px;z-index:60;width:300px;max-width:calc(100vw - 32px);background:#ffffff;border:1px solid #e5e7eb;padding:8px");
    }
    let deferred = if blocked { " data-wl-ad-deferred=\"1\"" } else { "" };
    format!(
        "class=\"wl-ad wl-ad--{}\" data-wl-ad data-wl-ad-network=\"{}\" data-wl-ad-slot=\"{}\" data-wl-ad-format=\"{}\" data-wl-ad-client=\"{}\" data-wl-ad-unit=\"{}\"{} style=\"{}\"",
        unit.placement.name(),
        unit.network.name(),
        escape_html(&unit.slot),
        unit.format.name(),
        escape_html(settings.adsense_publisher_id.trim()),
        unit.unit_id,
        deferred,
        style,
    )
}

fn label_html() -> String {
    format!("<span class=\"wl-ad-label\" style=\"{LABEL_STYLE}\">{AD_LABEL}</span>")
}

fn close_button_html() -> String {
    // Proper SVG, not an emoji: a small × mark.
    "<button type=\"button\" data-wl-ad-close aria-label=\"Close ad\" style=\"position:absolute;top:4px;right:4px;width:24px;height:24px;border:0;background:transparent;cursor:pointer;padding:0\"><svg width=\"14\" height=\"14\" viewBox=\"0 0 14 14\" aria-hidden=\"true\"><path d=\"M1 1l12 12M13 1L1 13\" stroke=\"#6b7280\" stroke-width=\"2\" stroke-linecap=\"round\"/></svg></button>".to_string()
}

/// Render one resolved unit. Never emits a `<script>` tag: tracking
/// networks are activated by the first-party client script.
pub fn render_unit_html(
    unit: &ResolvedUnit,
    settings: &AdSettings,
    consent: ConsentState,
) -> String {
    let blocked = tracking_blocked(unit.network, settings.consent_mode, consent);
    let attrs = wrapper_attrs(unit, settings, blocked);
    let close = if matches!(unit.placement, Placement::Sticky | Placement::Floating) {
        close_button_html()
    } else {
        String::new()
    };
    let inner = match unit.network {
        Network::House => render_house(unit),
        Network::Generic => render_generic(unit),
        Network::Adsense => render_adsense(unit, settings),
        Network::Medianet => render_medianet(unit, settings),
        Network::Ezoic => render_ezoic(unit, settings),
        Network::Adsterra | Network::Propeller => render_script_network(unit),
    };
    format!("<div {attrs}>{close}{label}{inner}</div>", label = label_html())
}

fn render_house(unit: &ResolvedUnit) -> String {
    let img = format!(
        "<img src=\"{}\" alt=\"{}\" loading=\"lazy\" style=\"display:block;max-width:100%;height:auto;margin:0 auto\">",
        escape_html(unit.house_image_url.trim()),
        escape_html(if unit.house_alt.trim().is_empty() {
            "Advertisement"
        } else {
            unit.house_alt.trim()
        }),
    );
    if unit.unit_id > 0 {
        format!(
            "<a href=\"/api/ads/click?unit={}\" rel=\"sponsored\">{img}</a>",
            unit.unit_id
        )
    } else {
        format!(
            "<a href=\"{}\" rel=\"sponsored\">{img}</a>",
            escape_html(unit.house_link_url.trim())
        )
    }
}

/// Pasted code rides in an inert `<template>` — it cannot run until
/// the client clones it after the consent check. (Units are
/// validated to never contain `</template`.)
fn render_generic(unit: &ResolvedUnit) -> String {
    format!(
        "<template data-wl-ad-code>{}</template>",
        unit.custom_code
    )
}

fn render_adsense(unit: &ResolvedUnit, settings: &AdSettings) -> String {
    // The publisher id comes from site settings. The converter
    // Worker (Elementor path) has no settings, so it renders the
    // slot without a client and the client script fills
    // `data-ad-client` from the page's `wl-ads-config` meta before
    // activating — one backfill for every slot on the page.
    let client = settings.adsense_publisher_id.trim();
    let client_attr = if client.is_empty() {
        String::new()
    } else {
        format!(" data-ad-client=\"{}\"", escape_html(client))
    };
    let slot = escape_html(unit.slot.trim());
    match unit.format {
        AdFormat::Responsive => format!(
            "<ins class=\"adsbygoogle\" style=\"display:block\"{client_attr} data-ad-slot=\"{slot}\" data-ad-format=\"auto\" data-full-width-responsive=\"true\"></ins>"
        ),
        AdFormat::InArticle => format!(
            "<ins class=\"adsbygoogle\" style=\"display:block;text-align:center\" data-ad-layout=\"in-article\" data-ad-format=\"fluid\"{client_attr} data-ad-slot=\"{slot}\"></ins>"
        ),
        AdFormat::InFeed => {
            let key = escape_html(unit.layout_key.trim());
            let key_attr = if key.is_empty() {
                String::new()
            } else {
                format!(" data-ad-layout-key=\"{key}\"")
            };
            format!(
                "<ins class=\"adsbygoogle\" style=\"display:block\" data-ad-format=\"fluid\" data-ad-layout=\"in-feed\"{client_attr} data-ad-slot=\"{slot}\"{key_attr}></ins>"
            )
        }
        AdFormat::Fixed => format!(
            "<ins class=\"adsbygoogle\" style=\"display:block\"{client_attr} data-ad-slot=\"{slot}\"></ins>"
        ),
    }
}

fn render_medianet(unit: &ResolvedUnit, settings: &AdSettings) -> String {
    format!(
        "<div id=\"wl-ad-medianet-{}\" data-wl-ad-medianet-cid=\"{}\" data-wl-ad-medianet-crid=\"{}\"></div>",
        unit.unit_id,
        escape_html(settings.medianet_customer_id.trim()),
        escape_html(unit.slot.trim()),
    )
}

fn render_ezoic(unit: &ResolvedUnit, settings: &AdSettings) -> String {
    let script = if unit.script_url.trim().is_empty() {
        settings.ezoic_script_url.trim().to_string()
    } else {
        unit.script_url.trim().to_string()
    };
    format!(
        "<div id=\"ezoic-pub-ad-placeholder-{}\" data-wl-ad-ezoic-script=\"{}\"></div>",
        escape_html(unit.slot.trim()),
        escape_html(&script),
    )
}

fn render_script_network(unit: &ResolvedUnit) -> String {
    format!(
        "<div data-wl-ad-script=\"{}\" data-wl-ad-key=\"{}\"></div>",
        escape_html(unit.script_url.trim()),
        escape_html(unit.slot.trim()),
    )
}

/// The page-head config for the client script: one `<meta>` tag, no
/// script. `None` when there is nothing for the client to do.
pub fn head_config_meta(ctx: &AdsPageContext) -> Option<String> {
    if !ctx.has_anything_to_render() {
        return None;
    }
    let config = serde_json::json!({
        // The publisher id rides along whenever it is set, not only
        // for auto ads: the client script backfills `data-ad-client`
        // on gadget slots rendered without settings (the Elementor /
        // converter path has no settings to read).
        "publisherId": ctx.settings.adsense_publisher_id.trim(),
        "autoAdsClient": if ctx.settings.auto_ads { ctx.settings.adsense_publisher_id.trim() } else { "" },
        "consentMode": ctx.settings.consent_mode.name(),
    });
    let json = serde_json::to_string(&config).unwrap_or_else(|_| "{}".to_string());
    Some(format!(
        "<meta name=\"wl-ads-config\" content=\"{}\">",
        escape_html(&json)
    ))
}

/// Render every enabled unit for one placement, in creation order.
pub fn render_placement(ctx: &AdsPageContext, placement: Placement) -> String {
    ctx.units_for(placement)
        .iter()
        .map(|u| render_unit_html(&ResolvedUnit::from(*u), &ctx.settings, ctx.consent))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Insert in-content units into article HTML after every Nth
/// paragraph (`</p>` boundaries; case-insensitive). Units take turns
/// in creation order. When the article has fewer paragraphs than N,
/// the first unit goes after the last paragraph rather than nowhere
/// — a short post still shows its ad, labelled, at the end.
pub fn inject_in_content(html: &str, units_html: &[String], after_paragraphs: u32) -> String {
    if units_html.is_empty() || html.is_empty() {
        return html.to_string();
    }
    let step = after_paragraphs.max(1) as usize;
    // Byte offsets just after each `</p>` (case-insensitive).
    let lower = html.to_ascii_lowercase();
    let mut ends: Vec<usize> = Vec::new();
    let mut from = 0;
    while let Some(idx) = lower[from..].find("</p>") {
        ends.push(from + idx + 4);
        from += idx + 4;
    }
    if ends.is_empty() {
        // No paragraphs at all: append at the end.
        let mut out = html.to_string();
        out.push_str(&units_html[0]);
        return out;
    }
    let mut out = String::with_capacity(html.len() + 512);
    let mut unit_idx = 0;
    let mut prev = 0;
    for (i, end) in ends.iter().enumerate() {
        let para_no = i + 1;
        out.push_str(&html[prev..*end]);
        prev = *end;
        let is_last = i + 1 == ends.len();
        if (para_no % step == 0 || is_last) && unit_idx < units_html.len() {
            // Insert after this paragraph when it is an Nth one; on
            // the last paragraph only when no earlier slot fired
            // (short article) — never twice for the same paragraph.
            let fired_before = para_no >= step;
            if para_no % step == 0 || !fired_before {
                out.push_str(&units_html[unit_idx]);
                unit_idx += 1;
            }
        }
    }
    out.push_str(&html[prev..]);
    // More units than insertion points: the rest go at the end.
    while unit_idx < units_html.len() {
        out.push_str(&units_html[unit_idx]);
        unit_idx += 1;
    }
    out
}

/// Insert in-feed units into a post list (`<ul class="post-list">`
/// of `<li>` items, as `post_list_html` emits) after every Nth item.
/// Same short-list rule as in-content: fewer items than N puts the
/// first unit after the last item.
pub fn inject_in_feed(list_html: &str, units_html: &[String], every_n: u32) -> String {
    if units_html.is_empty() || list_html.is_empty() {
        return list_html.to_string();
    }
    let step = every_n.max(1) as usize;
    let lower = list_html.to_ascii_lowercase();
    let mut ends: Vec<usize> = Vec::new();
    let mut from = 0;
    while let Some(idx) = lower[from..].find("</li>") {
        ends.push(from + idx + 5);
        from += idx + 5;
    }
    if ends.is_empty() {
        return list_html.to_string();
    }
    let mut out = String::with_capacity(list_html.len() + 512);
    let mut unit_idx = 0;
    let mut prev = 0;
    for (i, end) in ends.iter().enumerate() {
        let item_no = i + 1;
        out.push_str(&list_html[prev..*end]);
        prev = *end;
        let is_last = i + 1 == ends.len();
        if (item_no % step == 0 || is_last) && unit_idx < units_html.len() {
            let fired_before = item_no >= step;
            if item_no % step == 0 || !fired_before {
                // An in-feed unit is a list item itself, so the list
                // stays valid HTML.
                out.push_str(&format!("<li class=\"wl-ad-feed-item\">{}</li>", units_html[unit_idx]));
                unit_idx += 1;
            }
        }
    }
    out.push_str(&list_html[prev..]);
    while unit_idx < units_html.len() {
        out.push_str(&format!("<li class=\"wl-ad-feed-item\">{}</li>", units_html[unit_idx]));
        unit_idx += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AdFormat, AdSettings, ConsentMode, ConsentState, Network, Placement};

    fn settings() -> AdSettings {
        let mut s = AdSettings::default();
        s.adsense_publisher_id = "ca-pub-1234567890123456".to_string();
        s.consent_mode = ConsentMode::Off;
        s
    }

    fn adsense_unit() -> ResolvedUnit {
        ResolvedUnit {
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
            unit_id: 7,
        }
    }

    #[test]
    fn slot_without_a_publisher_id_leaves_room_for_the_client_backfill() {
        // The converter path has no settings: no data-ad-client on
        // the slot, and the client script fills it from the page meta.
        let s = AdSettings::default();
        let html = render_unit_html(&adsense_unit(), &s, ConsentState::Unknown);
        assert!(!html.contains("data-ad-client"));
        assert!(html.contains("data-ad-slot=\"1234567890\""));
        assert!(html.contains("data-wl-ad-deferred=\"1\"")); // default mode is banner
    }

    #[test]
    fn adsense_responsive_renders_the_right_unit() {
        let html = render_unit_html(&adsense_unit(), &settings(), ConsentState::Unknown);
        assert!(html.contains("Advertisement"));
        assert!(html.contains("data-ad-client=\"ca-pub-1234567890123456\""));
        assert!(html.contains("data-ad-slot=\"1234567890\""));
        assert!(html.contains("data-ad-format=\"auto\""));
        assert!(html.contains("data-full-width-responsive=\"true\""));
        assert!(html.contains("min-height:90px"));
        assert!(!html.contains("<script"));
        assert!(html.contains("data-wl-ad-unit=\"7\""));
    }

    #[test]
    fn adsense_in_article_and_in_feed_formats() {
        let mut u = adsense_unit();
        u.format = AdFormat::InArticle;
        u.placement = Placement::InContent;
        let html = render_unit_html(&u, &settings(), ConsentState::Unknown);
        assert!(html.contains("data-ad-layout=\"in-article\""));
        assert!(html.contains("data-ad-format=\"fluid\""));
        assert!(html.contains("min-height:250px"));
        u.format = AdFormat::InFeed;
        u.placement = Placement::InFeed;
        u.layout_key = "abcdef".to_string();
        let html = render_unit_html(&u, &settings(), ConsentState::Unknown);
        assert!(html.contains("data-ad-layout=\"in-feed\""));
        assert!(html.contains("data-ad-layout-key=\"abcdef\""));
    }

    #[test]
    fn fixed_format_reserves_its_own_size() {
        let mut u = adsense_unit();
        u.format = AdFormat::Fixed;
        u.width = Some(300);
        u.height = Some(250);
        let html = render_unit_html(&u, &settings(), ConsentState::Unknown);
        assert!(html.contains("width:300px"));
        assert!(html.contains("min-height:250px"));
    }

    #[test]
    fn tracking_units_are_deferred_until_consent() {
        let mut s = settings();
        s.consent_mode = ConsentMode::Banner;
        let html = render_unit_html(&adsense_unit(), &s, ConsentState::Unknown);
        assert!(html.contains("data-wl-ad-deferred=\"1\""));
        assert!(!html.contains("<script"));
        // Granted: no deferred marker.
        let html = render_unit_html(&adsense_unit(), &s, ConsentState::Granted);
        assert!(!html.contains("data-wl-ad-deferred"));
        // Declined: deferred again.
        let html = render_unit_html(&adsense_unit(), &s, ConsentState::Declined);
        assert!(html.contains("data-wl-ad-deferred=\"1\""));
    }

    #[test]
    fn house_ads_always_render_live_with_click_link() {
        let mut s = settings();
        s.consent_mode = ConsentMode::Strict;
        let mut u = adsense_unit();
        u.network = Network::House;
        u.house_image_url = "https://example.com/banner.png".to_string();
        u.house_link_url = "/courses".to_string();
        u.house_alt = "Our courses".to_string();
        let html = render_unit_html(&u, &s, ConsentState::Unknown);
        assert!(!html.contains("data-wl-ad-deferred"));
        assert!(html.contains("/api/ads/click?unit=7"));
        assert!(html.contains("rel=\"sponsored\""));
        assert!(html.contains("loading=\"lazy\""));
        assert!(html.contains("alt=\"Our courses\""));
    }

    #[test]
    fn generic_code_rides_inert_until_consent() {
        let mut s = settings();
        s.consent_mode = ConsentMode::Banner;
        let mut u = adsense_unit();
        u.network = Network::Generic;
        u.custom_code = "<script src=\"https://example.com/ad.js\"></script>".to_string();
        let html = render_unit_html(&u, &s, ConsentState::Unknown);
        // Inert: inside a template, never executed as served.
        assert!(html.contains("<template data-wl-ad-code>"));
        assert!(html.contains("Advertisement"));
        // The only <script> text sits inside the inert template.
        assert_eq!(html.matches("<script").count(), 1);
        assert!(html.contains("</template>"));
    }

    #[test]
    fn sticky_and_floating_get_a_close_button() {
        let mut u = adsense_unit();
        u.placement = Placement::Sticky;
        let html = render_unit_html(&u, &settings(), ConsentState::Unknown);
        assert!(html.contains("position:fixed"));
        assert!(html.contains("data-wl-ad-close"));
        assert!(html.contains("<svg"));
        assert!(!html.contains("✕") && !html.contains("❌"));
        u.placement = Placement::Floating;
        let html = render_unit_html(&u, &settings(), ConsentState::Unknown);
        assert!(html.contains("right:16px"));
        assert!(html.contains("data-wl-ad-close"));
    }

    #[test]
    fn in_content_inserts_after_n_paragraphs() {
        let html = "<p>One</p><p>Two</p><p>Three</p><p>Four</p><p>Five</p><p>Six</p>";
        let units = vec!["[AD1]".to_string(), "[AD2]".to_string()];
        let out = inject_in_content(html, &units, 3);
        // AD1 after para 3, AD2 after para 6.
        let p3 = out.find("[AD1]").unwrap();
        let after3 = out[..p3].matches("</p>").count();
        assert_eq!(after3, 3);
        let p6 = out.find("[AD2]").unwrap();
        assert_eq!(out[..p6].matches("</p>").count(), 6);
        // Every paragraph survives.
        assert_eq!(out.matches("</p>").count(), 6);
    }

    #[test]
    fn in_content_short_article_puts_the_ad_at_the_end() {
        let html = "<p>One</p><p>Two</p>";
        let out = inject_in_content(html, &["[AD1]".to_string()], 3);
        assert!(out.ends_with("[AD1]"));
        assert_eq!(out.matches("</p>").count(), 2);
    }

    #[test]
    fn in_content_without_paragraphs_appends() {
        let out = inject_in_content("plain text", &["[AD1]".to_string()], 3);
        assert_eq!(out, "plain text[AD1]");
        assert_eq!(inject_in_content("", &["[AD1]".to_string()], 3), "");
        assert_eq!(
            inject_in_content("<p>One</p>", &[], 3),
            "<p>One</p>"
        );
    }

    #[test]
    fn in_feed_inserts_after_n_items() {
        let html = "<ul class=\"post-list\"><li>A</li><li>B</li><li>C</li><li>D</li><li>E</li><li>F</li></ul>";
        let out = inject_in_feed(html, &["[AD1]".to_string()], 3);
        let pos = out.find("[AD1]").unwrap();
        assert_eq!(out[..pos].matches("</li>").count(), 3);
        assert!(out.contains("<li class=\"wl-ad-feed-item\">[AD1]</li>"));
        // Short list: ad after the last item.
        let short = "<ul><li>A</li><li>B</li></ul>";
        let out = inject_in_feed(short, &["[AD1]".to_string()], 5);
        assert!(out.contains("<li>B</li><li class=\"wl-ad-feed-item\">[AD1]</li></ul>"));
    }

    #[test]
    fn golden_ads_fixture_slot_renders_byte_for_byte() {
        // The golden fixture (tests/golden/fixtures/ads.json) pins
        // the exact slot HTML the renderer emits for a responsive
        // AdSense header unit: labelled, reserved space, the right
        // client and slot, no <script>. The fixture's unit is
        // gadget-resolved (no stored id), so unit_id is 0 here.
        let raw = include_str!("../../../tests/golden/fixtures/ads.json");
        let fixture: serde_json::Value =
            serde_json::from_str(raw).expect("ads fixture must be valid JSON");
        let settings: AdSettings = serde_json::from_value(fixture["settings"].clone())
            .expect("fixture settings must match AdSettings");
        let unit: AdUnit = serde_json::from_value(fixture["units"][0].clone())
            .expect("fixture units must match AdUnit");
        let mut resolved = ResolvedUnit::from(&unit);
        resolved.unit_id = 0;
        let html = render_unit_html(&resolved, &settings, ConsentState::Granted);
        assert_eq!(html, fixture["expectedSlotHtml"].as_str().unwrap());
    }

    #[test]
    fn golden_ads_fixture_blogger_gadgets_map_to_wordless_units() {
        // The same fixture's Blogger samples round-trip through the
        // §8 mapping: rectangle in a sidebar section becomes a fixed
        // 336x280 sidebar unit; in-article in main becomes an
        // in-article in-content unit. Both keep the slot and the
        // publisher id for settings.
        let raw = include_str!("../../../tests/golden/fixtures/ads.json");
        let fixture: serde_json::Value =
            serde_json::from_str(raw).expect("ads fixture must be valid JSON");
        for sample in fixture["blogger"].as_array().unwrap() {
            let xml = sample["xml"].as_str().unwrap();
            let expected = &sample["expected"];
            let gadget = crate::blogger::parse_adsense_gadget(xml)
                .expect("fixture gadget must parse");
            let mapped = crate::blogger::gadget_to_unit(
                &gadget,
                sample["section"].as_str().unwrap(),
                1,
                "AdSense",
            );
            match mapped {
                crate::blogger::BloggerMapping::Adsense { unit, publisher_id } => {
                    assert_eq!(unit.network, Network::Adsense);
                    assert_eq!(unit.slot, expected["slot"].as_str().unwrap());
                    assert_eq!(unit.placement.name(), expected["placement"].as_str().unwrap());
                    assert_eq!(unit.format.name(), expected["format"].as_str().unwrap());
                    assert_eq!(unit.width, expected["width"].as_u64().map(|n| n as u32));
                    assert_eq!(unit.height, expected["height"].as_u64().map(|n| n as u32));
                    assert_eq!(publisher_id, "ca-pub-1234567890123456");
                }
                other => panic!("fixture gadget must map to an AdSense unit, got {other:?}"),
            }
        }
    }

    #[test]
    fn head_config_meta_only_when_needed() {
        let empty = AdsPageContext {
            settings: AdSettings {
                consent_mode: ConsentMode::Off,
                ..AdSettings::default()
            },
            units: vec![],
            consent: ConsentState::Unknown,
        };
        assert!(head_config_meta(&empty).is_none());
        let mut s = AdSettings::default();
        s.adsense_publisher_id = "ca-pub-1234567890123456".to_string();
        s.auto_ads = true;
        let ctx = AdsPageContext {
            settings: s,
            units: vec![],
            consent: ConsentState::Unknown,
        };
        let meta = head_config_meta(&ctx).unwrap();
        assert!(meta.contains("wl-ads-config"));
        assert!(meta.contains("ca-pub-1234567890123456"));
        assert!(meta.contains("banner"));
        assert!(!meta.contains("<script"));
    }
}
