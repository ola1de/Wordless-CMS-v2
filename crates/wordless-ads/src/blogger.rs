//! Blogger AdSense gadget → WORDLESS Ad unit (docs/v3/10-ads-contract.md §8).
//!
//! The Blogger importer (built in parallel, `wordless-blogger`)
//! extracts `<b:widget type="AdSense">` blocks from a Blogspot
//! template and hands each block here. This module maps it to a
//! stored [`AdUnit`] with the stable `ad` gadget type — the same
//! type the builder palette and the Layout editor use — so a Blogger
//! AdSense gadget round-trips into a WORDLESS ad unit instead of
//! being dropped.
//!
//! Mapping (Blogger → WORDLESS):
//! * widget `type="AdSense"` → network `adsense`.
//! * `<b:widget-setting name="adClient">` → publisher id (settings).
//! * `<b:widget-setting name="adSlot">` → unit slot.
//! * `<b:widget-setting name="adFormat">` → format: `auto` / `fluid`
//!   → `responsive`; `in-article` → `in-article`; `in-feed` →
//!   `in-feed`; `rectangle` → fixed 336×280; `horizontal` → fixed
//!   728×90; `vertical` → fixed 300×600.
//! * `<b:widget-setting name="adLayoutKey">` → layout key.
//! * The section the widget sat in → placement: `header` → header,
//!   `sidebar` / `sidebar-left` / `sidebar-right` → sidebar,
//!   `footer` → footer, anything else (main content) → in-content.
//! * A gadget with no widget-settings but an `<b:includable>` that
//!   holds an AdSense snippet becomes a `generic` unit carrying the
//!   snippet as-is, so nothing is silently lost.
//!
//! Parsing is a small hand-rolled scanner for this widget subset
//! only (no XML crate is available offline — the same constraint as
//! `wordless-importer`'s WXR reader). It is not a general XML parser
//! and makes no claim to be one.

use crate::model::{AdFormat, AdSettings, AdUnit, Network, Placement};

/// One parsed Blogger AdSense gadget, before it becomes a unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BloggerAdsenseGadget {
    /// The widget id, e.g. `AdSense1`.
    pub widget_id: String,
    /// The widget title, e.g. `AdSense` (may be empty).
    pub title: String,
    /// `adClient` setting, e.g. `ca-pub-1234567890123456`.
    pub ad_client: String,
    /// `adSlot` setting.
    pub ad_slot: String,
    /// `adFormat` setting, as written in the template.
    pub ad_format: String,
    /// `adLayoutKey` setting (in-feed only).
    pub ad_layout_key: String,
    /// Raw code from `<b:includable>`, when the gadget carries its
    /// ad code there instead of settings.
    pub includable_code: String,
}

/// Parse one `<b:widget … type="AdSense" …>…</b:widget>` block.
/// Returns `None` when the block is not an AdSense widget at all
/// (wrong type, or no widget tag found).
pub fn parse_adsense_gadget(xml: &str) -> Option<BloggerAdsenseGadget> {
    let start = find_widget_open(xml)?;
    let (open_tag, body_start) = start;
    if !is_adsense_widget(&open_tag) {
        return None;
    }
    let body_end = xml[body_start..]
        .find("</b:widget>")
        .map(|i| body_start + i)
        .unwrap_or(xml.len());
    let body = &xml[body_start..body_end];
    let settings = widget_settings(body);
    let get = |name: &str| {
        settings
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    Some(BloggerAdsenseGadget {
        widget_id: attr_value(&open_tag, "id"),
        title: attr_value(&open_tag, "title"),
        ad_client: get("adClient"),
        ad_slot: get("adSlot"),
        ad_format: get("adFormat"),
        ad_layout_key: get("adLayoutKey"),
        includable_code: includable_text(body),
    })
}

/// Find the opening `<b:widget …>` tag. Returns the tag text and
/// the byte offset just after it.
fn find_widget_open(xml: &str) -> Option<(String, usize)> {
    let idx = xml.find("<b:widget")?;
    let after = xml[idx..].find('>')?;
    Some((xml[idx..idx + after + 1].to_string(), idx + after + 1))
}

fn is_adsense_widget(open_tag: &str) -> bool {
    attr_value(open_tag, "type") == "AdSense"
}

/// One `name="value"` / `name='value'` attribute from a tag.
fn attr_value(tag: &str, name: &str) -> String {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(idx) = tag.find(&needle) {
            let rest = &tag[idx + needle.len()..];
            if let Some(end) = rest.find(quote) {
                return rest[..end].to_string();
            }
        }
    }
    String::new()
}

/// All `<b:widget-setting name="…">value</b:widget-setting>` pairs.
/// The search needs the space after the tag name: the container
/// `<b:widget-settings>` shares the prefix and must not match.
fn widget_settings(body: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(idx) = body[from..].find("<b:widget-setting ") {
        let tag_start = from + idx;
        let Some(tag_end) = body[tag_start..].find('>') else {
            break;
        };
        let tag = &body[tag_start..tag_start + tag_end + 1];
        let name = attr_value(tag, "name");
        let value_start = tag_start + tag_end + 1;
        let Some(close) = body[value_start..].find("</b:widget-setting>") else {
            break;
        };
        let value = body[value_start..value_start + close].trim().to_string();
        if !name.is_empty() {
            out.push((name, value));
        }
        from = value_start + close + "</b:widget-setting>".len();
    }
    out
}

/// The text of the first `<b:includable …>…</b:includable>` block
/// (CDATA unwrapped). Empty when there is none.
fn includable_text(body: &str) -> String {
    let Some(idx) = body.find("<b:includable") else {
        return String::new();
    };
    let Some(tag_end) = body[idx..].find('>') else {
        return String::new();
    };
    let start = idx + tag_end + 1;
    let Some(close) = body[start..].find("</b:includable>") else {
        return String::new();
    };
    let raw = body[start..start + close].trim();
    raw.strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
        .unwrap_or(raw)
        .trim()
        .to_string()
}

/// Map a Blogger `adFormat` value to a WORDLESS format (+ fixed size
/// where the Blogger format implies one).
pub fn map_ad_format(blogger_format: &str) -> (AdFormat, Option<u32>, Option<u32>) {
    match blogger_format {
        "in-article" => (AdFormat::InArticle, None, None),
        "in-feed" => (AdFormat::InFeed, None, None),
        "rectangle" => (AdFormat::Fixed, Some(336), Some(280)),
        "horizontal" => (AdFormat::Fixed, Some(728), Some(90)),
        "vertical" => (AdFormat::Fixed, Some(300), Some(600)),
        // "auto", "fluid", "" and anything unknown: responsive.
        _ => (AdFormat::Responsive, None, None),
    }
}

/// Map the Blogger section a widget sat in to a WORDLESS placement.
pub fn map_section_to_placement(section: &str) -> Placement {
    // Blogger section ids are often numbered (`sidebar-1`,
    // `footer-2`) — match the prefix, not just the bare name.
    let s = section.trim().to_ascii_lowercase();
    if s == "header" || s.starts_with("header-") || s.starts_with("header_") {
        Placement::Header
    } else if s == "sidebar" || s.starts_with("sidebar-") || s.starts_with("sidebar_") {
        Placement::Sidebar
    } else if s == "footer" || s.starts_with("footer-") || s.starts_with("footer_") {
        Placement::Footer
    } else {
        // Main content and anything unknown: between paragraphs.
        Placement::InContent
    }
}

/// The outcome of mapping one gadget: either a ready-to-store
/// AdSense unit (with the publisher id to put in settings), a
/// generic unit carrying pasted code, or a reason it was skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BloggerMapping {
    /// A normal AdSense unit. `publisher_id` goes in settings; the
    /// unit itself carries the slot.
    Adsense {
        unit: AdUnit,
        publisher_id: String,
    },
    /// The gadget carried code, not settings — kept as a generic unit.
    Generic { unit: AdUnit },
    /// Nothing usable in the gadget (no slot, no code). Skipped, with
    /// the reason for the import report — never silently dropped.
    Skipped { reason: String },
}

/// Map one parsed gadget to a unit. `section` is the Blogger section
/// id the widget sat in; `site_id` and `name` are the new unit's.
pub fn gadget_to_unit(
    gadget: &BloggerAdsenseGadget,
    section: &str,
    site_id: i64,
    name: &str,
) -> BloggerMapping {
    let placement = map_section_to_placement(section);
    let base = |network: Network, slot: &str, format: AdFormat, w: Option<u32>, h: Option<u32>| {
        AdUnit {
            id: 0,
            site_id,
            name: if name.trim().is_empty() {
                format!("Imported AdSense ({})", gadget.widget_id)
            } else {
                name.to_string()
            },
            placement,
            network,
            slot: slot.to_string(),
            format,
            width: w,
            height: h,
            layout_key: gadget.ad_layout_key.clone(),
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
    };
    if !gadget.ad_slot.trim().is_empty() {
        let (format, w, h) = map_ad_format(gadget.ad_format.trim());
        return BloggerMapping::Adsense {
            unit: base(
                Network::Adsense,
                gadget.ad_slot.trim(),
                format,
                w,
                h,
            ),
            publisher_id: gadget.ad_client.trim().to_string(),
        };
    }
    if !gadget.includable_code.trim().is_empty()
        && gadget.includable_code.contains("adsbygoogle")
    {
        let mut unit = base(
            Network::Generic,
            "",
            AdFormat::Responsive,
            None,
            None,
        );
        unit.custom_code = gadget.includable_code.trim().to_string();
        return BloggerMapping::Generic { unit };
    }
    BloggerMapping::Skipped {
        reason: format!(
            "AdSense gadget {} has no ad slot and no ad code — nothing to import.",
            gadget.widget_id
        ),
    }
}

/// The settings update a mapped gadget implies: when the gadget
/// carried a publisher id the site does not have yet, the importer
/// stores it in settings (never overwriting a different id that is
/// already there — that would be the owner's choice to make).
pub fn publisher_id_for_settings(
    current: &AdSettings,
    mapped_publisher_id: &str,
) -> Option<String> {
    let mapped = mapped_publisher_id.trim();
    if mapped.is_empty() {
        return None;
    }
    if current.adsense_publisher_id.trim().is_empty() {
        return Some(mapped.to_string());
    }
    if current.adsense_publisher_id.trim() == mapped {
        return None;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const GADGET_XML: &str = r#"<b:widget id='AdSense1' locked='false' title='AdSense' type='AdSense' version='2'>
  <b:widget-settings>
    <b:widget-setting name='adClient'>ca-pub-1234567890123456</b:widget-setting>
    <b:widget-setting name='adSlot'>1234567890</b:widget-setting>
    <b:widget-setting name='adFormat'>auto</b:widget-setting>
  </b:widget-settings>
  <b:includable id='main'>&lt;data:adCode/&gt;</b:includable>
</b:widget>"#;

    #[test]
    fn parses_a_realistic_adsense_gadget() {
        let g = parse_adsense_gadget(GADGET_XML).unwrap();
        assert_eq!(g.widget_id, "AdSense1");
        assert_eq!(g.title, "AdSense");
        assert_eq!(g.ad_client, "ca-pub-1234567890123456");
        assert_eq!(g.ad_slot, "1234567890");
        assert_eq!(g.ad_format, "auto");
    }

    #[test]
    fn non_adsense_widgets_are_not_parsed() {
        let xml = "<b:widget id='Blog1' type='Blog' title='Blog Posts'></b:widget>";
        assert!(parse_adsense_gadget(xml).is_none());
        assert!(parse_adsense_gadget("no widget here").is_none());
    }

    #[test]
    fn gadget_maps_to_the_ad_unit() {
        let g = parse_adsense_gadget(GADGET_XML).unwrap();
        let mapped = gadget_to_unit(&g, "sidebar", 1, "Sidebar AdSense");
        match mapped {
            BloggerMapping::Adsense { unit, publisher_id } => {
                assert_eq!(unit.network, Network::Adsense);
                assert_eq!(unit.slot, "1234567890");
                assert_eq!(unit.placement, Placement::Sidebar);
                assert_eq!(unit.format, AdFormat::Responsive);
                assert_eq!(unit.name, "Sidebar AdSense");
                assert_eq!(publisher_id, "ca-pub-1234567890123456");
                // And the unit validates against settings carrying it.
                let mut s = AdSettings::default();
                s.adsense_publisher_id = publisher_id;
                assert!(unit.validation_error(&s).is_none());
            }
            other => panic!("unexpected mapping: {other:?}"),
        }
    }

    #[test]
    fn format_mapping_covers_blogger_values() {
        assert_eq!(map_ad_format("auto").0, AdFormat::Responsive);
        assert_eq!(map_ad_format("fluid").0, AdFormat::Responsive);
        assert_eq!(map_ad_format("").0, AdFormat::Responsive);
        assert_eq!(map_ad_format("in-article").0, AdFormat::InArticle);
        assert_eq!(map_ad_format("in-feed").0, AdFormat::InFeed);
        let (f, w, h) = map_ad_format("rectangle");
        assert_eq!((f, w, h), (AdFormat::Fixed, Some(336), Some(280)));
        let (f, w, h) = map_ad_format("horizontal");
        assert_eq!((f, w, h), (AdFormat::Fixed, Some(728), Some(90)));
        let (f, w, h) = map_ad_format("vertical");
        assert_eq!((f, w, h), (AdFormat::Fixed, Some(300), Some(600)));
    }

    #[test]
    fn section_mapping() {
        assert_eq!(map_section_to_placement("header"), Placement::Header);
        assert_eq!(map_section_to_placement("sidebar"), Placement::Sidebar);
        assert_eq!(map_section_to_placement("footer"), Placement::Footer);
        assert_eq!(map_section_to_placement("main"), Placement::InContent);
        assert_eq!(map_section_to_placement("unknown"), Placement::InContent);
    }

    #[test]
    fn gadget_with_code_but_no_settings_becomes_generic() {
        let xml = r#"<b:widget id='AdSense2' type='AdSense' title='AdSense'>
  <b:includable id='main'><![CDATA[<ins class="adsbygoogle" data-ad-slot="999"></ins><script async src="https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js"></script>]]></b:includable>
</b:widget>"#;
        let g = parse_adsense_gadget(xml).unwrap();
        match gadget_to_unit(&g, "main", 1, "") {
            BloggerMapping::Generic { unit } => {
                assert_eq!(unit.network, Network::Generic);
                assert!(unit.custom_code.contains("adsbygoogle"));
                assert_eq!(unit.placement, Placement::InContent);
            }
            other => panic!("unexpected mapping: {other:?}"),
        }
    }

    #[test]
    fn empty_gadget_is_skipped_with_a_reason() {
        let xml = "<b:widget id='AdSense3' type='AdSense' title='AdSense'></b:widget>";
        let g = parse_adsense_gadget(xml).unwrap();
        match gadget_to_unit(&g, "main", 1, "") {
            BloggerMapping::Skipped { reason } => {
                assert!(reason.contains("AdSense3"));
            }
            other => panic!("unexpected mapping: {other:?}"),
        }
    }

    #[test]
    fn publisher_id_never_overwrites_an_existing_one() {
        let mut s = AdSettings::default();
        assert_eq!(
            publisher_id_for_settings(&s, "ca-pub-1234567890123456"),
            Some("ca-pub-1234567890123456".to_string())
        );
        s.adsense_publisher_id = "ca-pub-9999999999999999".to_string();
        assert_eq!(publisher_id_for_settings(&s, "ca-pub-1234567890123456"), None);
        s.adsense_publisher_id = "ca-pub-1234567890123456".to_string();
        assert_eq!(publisher_id_for_settings(&s, "ca-pub-1234567890123456"), None);
    }
}
