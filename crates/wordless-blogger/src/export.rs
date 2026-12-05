//! Export a WORDLESS theme back to Blogger XML.
//!
//! Round-trip rules (see `docs/v3/09-blogger-compatibility.md` §6):
//! - Widgets that came from Blogger export back as the same gadget
//!   type, with their settings translated back to Blogger names.
//! - Passthrough (`blogger-raw`) widgets export verbatim — byte for
//!   byte what came in.
//! - WORDLESS-native widgets (added in the Layout editor, never in
//!   Blogger) export as HTML gadgets holding a comment that names
//!   them. That is lossy, and the report says so — an HTML gadget is
//!   the only honest container, and inventing a Blogger gadget for a
//!   WORDLESS widget would be worse.
//! - The skin CSS exports with its `<Variable>` definitions
//!   re-emitted, so a second import finds the same variables.
//! - Generated block templates do NOT export back: Blogger renders
//!   from its own `b:includable` code, which the import never
//!   converted. The export carries the layout (sections + widgets)
//!   and the skin — the parts that round-trip — and the report says
//!   the templates do not.

use serde::{Deserialize, Serialize};

use crate::import::BloggerImport;
use crate::selfhost::{AZURANOOK_LOGO_ASSET, AZURANOOK_LOGO_URL, SELF_HOSTED_FONTS};

/// What the export could not carry over cleanly.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportReport {
    /// Plain-language warnings.
    pub warnings: Vec<String>,
    /// WORDLESS-native widgets exported as HTML gadgets (lossy).
    pub lossy_widgets: Vec<String>,
    /// Passthrough widgets exported verbatim.
    pub passthrough_widgets: Vec<String>,
}

/// Translate a WORDLESS widget setting name back to the Blogger
/// name the import translated it from (see `mapping.rs`).
fn blogger_setting_name(kind: wordless_layouts::WidgetKind, key: &str) -> String {
    use wordless_layouts::WidgetKind;
    match (kind, key) {
        (WidgetKind::Labels, "showCounts") => "showFreqNumbers".to_string(),
        (WidgetKind::PopularPosts, "count") => "numItemsToShow".to_string(),
        (WidgetKind::RecentPosts, "count") => "numItemsToShow".to_string(),
        (WidgetKind::Feed, "count") => "numItemsToShow".to_string(),
        (WidgetKind::AdSlot, "clientId") => "adClientId".to_string(),
        (WidgetKind::AdSlot, "slotId") => "adSlotId".to_string(),
        (WidgetKind::Header, "imageUrl") => "displayUrl".to_string(),
        (WidgetKind::Header, "logoWidth") => "displayWidth".to_string(),
        (WidgetKind::Header, "logoHeight") => "displayHeight".to_string(),
        (WidgetKind::Image, "imageUrl") => "displayUrl".to_string(),
        (WidgetKind::Image, "linkUrl") => "link".to_string(),
        (WidgetKind::BlogPosts, "dateFormat") => "timestampLabel".to_string(),
        _ => key.to_string(),
    }
}

/// Expand a LinkList's `links` value — one link per line, `title,
/// url` — back into Blogger's `link-N` / `text-N` pairs. The
/// import folds the pairs into `links` (see `mapping.rs`); the
/// export unfolds them, so a re-import finds the same links.
fn linklist_pairs(links: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (i, line) in links.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (text, url) = match line.split_once(',') {
            Some((t, u)) => (t.trim().to_string(), u.trim().to_string()),
            None => (line.to_string(), String::new()),
        };
        out.push((format!("text-{i}"), text));
        out.push((format!("link-{i}"), url));
    }
    out
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A CDATA section cannot contain `]]>`. Split it the standard way
/// instead of corrupting the CSS.
fn cdata_safe(text: &str) -> String {
    text.replace("]]>", "]]]]><![CDATA[>")
}

/// The stylesheet without its `/* Theme Name: … */` header comment.
fn skin_css_from_style_css(style_css: &str) -> &str {
    let trimmed = style_css.trim_start();
    if let Some(rest) = trimmed.strip_prefix("/*") {
        if let Some(end) = rest.find("*/") {
            return rest[end + 2..].trim_start_matches(['\r', '\n']);
        }
    }
    trimmed
}

/// Export an imported theme back to Blogger XML, with a report of
/// what did not round-trip cleanly.
pub fn export_blogger_xml(import: &BloggerImport) -> (String, ExportReport) {
    let mut warnings: Vec<String> = Vec::new();
    let mut lossy_widgets: Vec<String> = Vec::new();
    let mut passthrough_widgets: Vec<String> = Vec::new();

    let blogger = import
        .theme_json
        .get("wordless")
        .and_then(|w| w.get("blogger"));

    // Re-emit the <Variable> definitions the import recorded, then
    // the skin CSS.
    let mut skin = String::new();
    if let Some(vars) = blogger.and_then(|b| b.get("variables")).and_then(|v| v.as_array()) {
        for var in vars {
            let name = var.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let vtype = var.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let desc = var.get("description").and_then(|v| v.as_str()).unwrap_or("");
            let default = var.get("default").and_then(|v| v.as_str()).unwrap_or("");
            let value = var.get("value").and_then(|v| v.as_str()).unwrap_or("");
            if name.is_empty() {
                continue;
            }
            skin.push_str(&format!(
                "<Variable name=\"{}\" description=\"{}\" type=\"{}\" default=\"{}\" value=\"{}\"/>\n",
                escape_attr(name),
                escape_attr(desc),
                escape_attr(vtype),
                escape_attr(default),
                escape_attr(value)
            ));
        }
    }
    skin.push_str(skin_css_from_style_css(&import.style_css));
    // Self-hosting runs the other way on export: the local
    // /assets/… font paths go back to the Google Fonts URLs Blogger
    // expects, so a theme exported back to Blogger still loads its
    // fonts. (The font files themselves live in the WORDLESS theme,
    // not in this XML — same as the generated block templates.)
    for (url, asset) in SELF_HOSTED_FONTS {
        let local = format!("/{asset}");
        if skin.contains(&local) {
            skin = skin.replace(&local, url);
        }
    }

    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<!DOCTYPE html>\n");
    out.push_str("<html b:version=\"2\" b:layoutsVersion=\"3\" b:defaultwidgetversion=\"2\" b:responsive=\"true\" xmlns:b=\"http://www.google.com/2005/gml/b\" xmlns:data=\"http://www.google.com/2005/gml/data\" xmlns:expr=\"http://www.google.com/2005/gml/expr\">\n");
    out.push_str("<head>\n");
    out.push_str(&format!("<title>{}</title>\n", escape_text(&import.name)));
    out.push_str("<b:skin><![CDATA[\n");
    out.push_str(&cdata_safe(&skin));
    out.push_str("\n]]></b:skin>\n");
    out.push_str("</head>\n<body>\n");

    for section in &import.layout.sections {
        out.push_str(&format!(
            "<b:section id=\"{}\" name=\"{}\"{} showaddelement=\"{}\">\n",
            escape_attr(&section.id),
            escape_attr(&section.name),
            section
                .class
                .as_ref()
                .map(|c| format!(" class=\"{}\"", escape_attr(c)))
                .unwrap_or_default(),
            if section.show_add_element { "yes" } else { "no" }
        ));
        for widget in &section.widgets {
            if let Some(raw) = &widget.blogger_raw {
                out.push_str(raw);
                out.push('\n');
                passthrough_widgets.push(widget.id.clone());
                continue;
            }
            match &widget.blogger_type {
                Some(blogger_type) => {
                    out.push_str(&format!(
                        "<b:widget id=\"{}\" type=\"{}\" locked=\"{}\" title=\"{}\">\n",
                        escape_attr(&widget.id),
                        escape_attr(blogger_type),
                        if widget.locked { "true" } else { "false" },
                        escape_attr(&widget.title)
                    ));
                    if let Some(settings) = widget.settings.as_object() {
                        if !settings.is_empty() {
                            out.push_str("<b:widget-settings>\n");
                            for (key, value) in settings {
                                // A LinkList's `links` unfolds into
                                // link-N / text-N pairs; everything
                                // else is one setting per line.
                                if widget.kind == wordless_layouts::WidgetKind::LinkList
                                    && key == "links"
                                {
                                    if let serde_json::Value::String(links) = value {
                                        for (name, text) in linklist_pairs(links) {
                                            out.push_str(&format!(
                                                "<b:widget-setting name=\"{}\">{}</b:widget-setting>\n",
                                                escape_attr(&name),
                                                escape_text(&text)
                                            ));
                                        }
                                    }
                                    continue;
                                }
                                let name = blogger_setting_name(widget.kind, key);
                                let mut text = match value {
                                    serde_json::Value::String(s) => s.clone(),
                                    other => other.to_string(),
                                };
                                // The self-hosted logo goes back to
                                // its Blogger URL on export, so the
                                // gadget still shows its image there.
                                if key == "imageUrl"
                                    && text == format!("/{AZURANOOK_LOGO_ASSET}")
                                {
                                    text = AZURANOOK_LOGO_URL.to_string();
                                }
                                out.push_str(&format!(
                                    "<b:widget-setting name=\"{}\">{}</b:widget-setting>\n",
                                    escape_attr(&name),
                                    escape_text(&text)
                                ));
                            }
                            out.push_str("</b:widget-settings>\n");
                        }
                    }
                    out.push_str("</b:widget>\n");
                }
                None => {
                    // WORDLESS-native widget: an HTML gadget holding
                    // a comment is the only honest container.
                    lossy_widgets.push(widget.id.clone());
                    out.push_str(&format!(
                        "<b:widget id=\"{}\" type=\"HTML\" locked=\"false\" title=\"{}\">\n<b:widget-settings>\n<b:widget-setting name=\"content\">{}</b:widget-setting>\n</b:widget-settings>\n</b:widget>\n",
                        escape_attr(&widget.id),
                        escape_attr(&widget.title),
                        escape_text(&format!(
                            "<!-- Wordless widget: {} \"{}\" — exported as an HTML gadget. Its settings did not round-trip to Blogger. -->",
                            widget.kind.label(),
                            widget.title
                        ))
                    ));
                }
            }
        }
        out.push_str("</b:section>\n");
    }
    out.push_str("</body>\n</html>\n");

    if !lossy_widgets.is_empty() {
        warnings.push(format!(
            "{} widget(s) were added in Wordless and have no Blogger gadget, so they exported as HTML gadgets holding a comment ({}). Their settings did not round-trip.",
            lossy_widgets.len(),
            lossy_widgets.join(", ")
        ));
    }
    if !passthrough_widgets.is_empty() {
        warnings.push(format!(
            "{} gadget(s) with no Wordless version exported back exactly as they came in ({}).",
            passthrough_widgets.len(),
            passthrough_widgets.join(", ")
        ));
    }
    warnings.push(
        "The generated Wordless block templates do not export back — Blogger renders from its own template code, which the import never converted. Only the layout (sections and gadgets) and the skin round-trip.".to_string(),
    );

    (
        out,
        ExportReport {
            warnings,
            lossy_widgets,
            passthrough_widgets,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::import_blogger_theme;
    use crate::parse::parse_blogger_xml;

    const XML: &str = r##"<?xml version="1.0" encoding="UTF-8" ?>
<!DOCTYPE html>
<html b:version="2" b:layoutsVersion="3" b:defaultwidgetversion="2" b:responsive="true"
      xmlns:b="http://www.google.com/2005/gml/b" xmlns:data="http://www.google.com/2005/gml/data"
      xmlns:expr="http://www.google.com/2005/gml/expr">
<head><title>Round Trip</title>
<b:skin><![CDATA[
<Variable name="linkColor" description="Link color" type="color" default="#0F766E" value="#0F766E"/>
a { color: $(linkColor); }
]]></b:skin>
</head>
<body>
<b:section class="main" id="main" name="Main" showaddelement="yes">
  <b:widget id="Blog1" type="Blog" locked="true" title="Blog Posts" />
</b:section>
<b:section class="sidebar" id="sidebar" name="Sidebar" showaddelement="yes">
  <b:widget id="Translate1" type="Translate" locked="false" title="Translate" />
</b:section>
</body>
</html>"##;

    #[test]
    fn export_re_emits_sections_widgets_and_variables() {
        let parsed = parse_blogger_xml(XML).expect("parse");
        let imported = import_blogger_theme(&parsed);
        let (xml, report) = export_blogger_xml(&imported);
        assert!(xml.contains("<b:section id=\"main\""), "{xml}");
        assert!(xml.contains("<b:widget id=\"Blog1\" type=\"Blog\""), "{xml}");
        assert!(xml.contains("<Variable name=\"linkColor\""), "{xml}");
        // The Translate gadget comes back verbatim.
        assert!(xml.contains("Translate1"), "{xml}");
        assert_eq!(report.passthrough_widgets, vec!["Translate1"]);
        assert!(report.warnings.iter().any(|w| w.contains("do not export back")));
        // And the export parses again as a Blogger template.
        let reparsed = parse_blogger_xml(&xml).expect("reparse export");
        assert_eq!(reparsed.sections.len(), 2);
        assert_eq!(reparsed.variable("linkColor").unwrap().value, "#0F766E");
    }

    #[test]
    fn native_widgets_export_as_html_gadgets_and_say_so() {
        let parsed = parse_blogger_xml(XML).expect("parse");
        let mut imported = import_blogger_theme(&parsed);
        imported
            .layout
            .add_widget("sidebar", wordless_layouts::WidgetKind::Text, None)
            .expect("add");
        let (xml, report) = export_blogger_xml(&imported);
        assert_eq!(report.lossy_widgets.len(), 1);
        assert!(xml.contains("Wordless widget"), "{xml}");
    }

    #[test]
    fn cdata_safe_splits_a_closing_sequence() {
        assert_eq!(cdata_safe("a]]>b"), "a]]]]><![CDATA[>b");
    }
}
