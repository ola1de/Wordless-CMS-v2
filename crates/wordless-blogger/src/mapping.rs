//! The Blogger gadget → WORDLESS widget mapping table.
//!
//! One row per Blogger gadget type the importer knows. The table is
//! the single source of truth: the Rust importer, the export, the
//! admin editor's picker, and `docs/v3/09-blogger-compatibility.md`
//! all read the same rows, so the docs cannot drift from the code.
//!
//! The honest rule: a gadget is never silently dropped. A gadget
//! with no WORDLESS equivalent becomes a `blogger-raw` widget that
//! renders nothing but is kept verbatim and exports back unchanged,
//! and the import report names it.

use wordless_layouts::WidgetKind;

use crate::model::MappingStatus;

/// One row of the mapping table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WidgetMapping {
    /// The Blogger gadget type, e.g. `"Label"`.
    pub blogger_type: &'static str,
    /// The WORDLESS widget it becomes. `None` means passthrough:
    /// there is no WORDLESS widget for it.
    pub wordless_kind: Option<WidgetKind>,
    pub status: MappingStatus,
    /// Plain-language note for the import report: what carries over,
    /// what changes, what is lost.
    pub note: &'static str,
}

/// The full table, in the order Blogger lists gadgets in its Layout
/// editor (Blog first, then the rest alphabetically).
pub const BLOGGER_WIDGET_MAP: &[WidgetMapping] = &[
    WidgetMapping {
        blogger_type: "Blog",
        wordless_kind: Some(WidgetKind::BlogPosts),
        status: MappingStatus::Supported,
        note: "The post list itself. Becomes the site's blog posts widget, locked in the main section, with posts-per-page carried over.",
    },
    WidgetMapping {
        blogger_type: "Header",
        wordless_kind: Some(WidgetKind::Header),
        status: MappingStatus::Partial,
        note: "The site title carries over, and the logo image carries over too when the template file writes displayUrl — the Azuranook template does, so its header logo comes over as the header widget's logo image. When a template has no displayUrl, add the logo again in the editor.",
    },
    WidgetMapping {
        blogger_type: "HTML",
        wordless_kind: Some(WidgetKind::Html),
        status: MappingStatus::Supported,
        note: "Custom HTML carries over as-is. Scripts are stripped on the Wordless site for safety, and the report says so.",
    },
    WidgetMapping {
        blogger_type: "Text",
        wordless_kind: Some(WidgetKind::Text),
        status: MappingStatus::Supported,
        note: "Plain text carries over as-is.",
    },
    WidgetMapping {
        blogger_type: "Image",
        wordless_kind: Some(WidgetKind::Image),
        status: MappingStatus::Partial,
        note: "Image, caption and link carry over when they are written in the template file.",
    },
    WidgetMapping {
        blogger_type: "SingleImage",
        wordless_kind: Some(WidgetKind::Image),
        status: MappingStatus::Supported,
        note: "The older single-image gadget; same as Image.",
    },
    WidgetMapping {
        blogger_type: "LinkList",
        wordless_kind: Some(WidgetKind::LinkList),
        status: MappingStatus::Partial,
        note: "The links carry over when the template file writes them as link-N/text-N pairs — the Azuranook template does, so its Service, Services and Connect With Us links come over as the link list's links. When a template keeps its links in Blogger's settings instead, they do not come over — add them again in the editor.",
    },
    WidgetMapping {
        blogger_type: "Label",
        wordless_kind: Some(WidgetKind::Labels),
        status: MappingStatus::Supported,
        note: "Labels become the site's labels widget (list or cloud, with post counts).",
    },
    WidgetMapping {
        blogger_type: "PopularPosts",
        wordless_kind: Some(WidgetKind::PopularPosts),
        status: MappingStatus::Supported,
        note: "Most-read posts, with thumbnails when the gadget had them. Counts come from Wordless visits after import, not from Blogger.",
    },
    WidgetMapping {
        blogger_type: "BlogArchive",
        wordless_kind: Some(WidgetKind::BlogArchive),
        status: MappingStatus::Supported,
        note: "Older posts grouped by month, as before.",
    },
    WidgetMapping {
        blogger_type: "BlogSearch",
        wordless_kind: Some(WidgetKind::Search),
        status: MappingStatus::Supported,
        note: "Searches the Wordless site instead of the Blogger blog.",
    },
    WidgetMapping {
        blogger_type: "CustomSearch",
        wordless_kind: Some(WidgetKind::Search),
        status: MappingStatus::Partial,
        note: "Blogger's custom search used Google Custom Search; on Wordless it searches the site itself. The Google search ID is kept for export.",
    },
    WidgetMapping {
        blogger_type: "PageList",
        wordless_kind: Some(WidgetKind::Menu),
        status: MappingStatus::Supported,
        note: "The page list becomes a menu widget.",
    },
    WidgetMapping {
        blogger_type: "BlogList",
        wordless_kind: Some(WidgetKind::RecentPosts),
        status: MappingStatus::Partial,
        note: "A BlogList followed other blogs, but that list lives in Blogger's settings, not in the template file, so it does not come over. On Wordless it shows this site's recent posts instead.",
    },
    WidgetMapping {
        blogger_type: "Profile",
        wordless_kind: Some(WidgetKind::Profile),
        status: MappingStatus::Partial,
        note: "The profile box carries over, but the Google profile photo and link do not — the author photo and bio come from the Wordless profile.",
    },
    WidgetMapping {
        blogger_type: "BlogProfile",
        wordless_kind: Some(WidgetKind::Profile),
        status: MappingStatus::Partial,
        note: "The older profile gadget; same as Profile — Google photo and link do not carry over.",
    },
    WidgetMapping {
        blogger_type: "FeaturedPost",
        wordless_kind: Some(WidgetKind::FeaturedPost),
        status: MappingStatus::Partial,
        note: "Which post is featured is chosen in Blogger's settings, not in the template file, so it does not come over — pick the post again in the editor.",
    },
    WidgetMapping {
        blogger_type: "Feed",
        wordless_kind: Some(WidgetKind::Feed),
        status: MappingStatus::Supported,
        note: "The feed address carries over; the latest items are read live.",
    },
    WidgetMapping {
        blogger_type: "Followers",
        wordless_kind: Some(WidgetKind::Follow),
        status: MappingStatus::Partial,
        note: "Follower links carry over, but the follower count and the Google Followers list cannot move — Google owns that data. The widget shows follow links without a count.",
    },
    WidgetMapping {
        blogger_type: "FollowByEmail",
        wordless_kind: Some(WidgetKind::Follow),
        status: MappingStatus::Partial,
        note: "Follow-by-email was a Google/FeedBurner service that no longer exists. It becomes a follow-links widget; the email subscription itself cannot move.",
    },
    WidgetMapping {
        blogger_type: "AdSense",
        wordless_kind: Some(WidgetKind::AdSlot),
        status: MappingStatus::Placeholder,
        note: "Wordless shows no ads, so this renders as an empty space. The AdSense client and slot IDs are kept, so exporting back to Blogger restores the ad.",
    },
    WidgetMapping {
        blogger_type: "Stats",
        wordless_kind: Some(WidgetKind::Stats),
        status: MappingStatus::Partial,
        note: "Visit numbers carry over only as a widget: past Blogger stats stay in Blogger. With the Analytics plugin it shows Wordless visits; without it, a short note.",
    },
    WidgetMapping {
        blogger_type: "ContactForm",
        wordless_kind: Some(WidgetKind::ContactForm),
        status: MappingStatus::Partial,
        note: "The form carries over. Messages go to the site owner's address — set it in the editor. With the Forms plugin it works as before; without it, it shows a link to the contact page.",
    },
    WidgetMapping {
        blogger_type: "Navbar",
        wordless_kind: None,
        status: MappingStatus::Passthrough,
        note: "Blogger's own top bar (sign in, search, More). Wordless has no Blogger bar, so it is kept as-is and shows nothing here. It comes back unchanged on export.",
    },
    WidgetMapping {
        blogger_type: "Translate",
        wordless_kind: None,
        status: MappingStatus::Passthrough,
        note: "The Google Translate gadget has no Wordless version. Kept as-is; shows nothing here; comes back unchanged on export.",
    },
    WidgetMapping {
        blogger_type: "VideoBar",
        wordless_kind: None,
        status: MappingStatus::Passthrough,
        note: "The YouTube video bar has no Wordless version. Kept as-is; shows nothing here; comes back unchanged on export.",
    },
    WidgetMapping {
        blogger_type: "NewsBar",
        wordless_kind: None,
        status: MappingStatus::Passthrough,
        note: "The Google News bar was a Google service and no longer runs. Kept as-is; shows nothing here; comes back unchanged on export.",
    },
    WidgetMapping {
        blogger_type: "Poll",
        wordless_kind: None,
        status: MappingStatus::Passthrough,
        note: "Blogger polls have no Wordless version yet. Kept as-is; shows nothing here; comes back unchanged on export.",
    },
    WidgetMapping {
        blogger_type: "Slideshow",
        wordless_kind: None,
        status: MappingStatus::Passthrough,
        note: "The photo slideshow has no Wordless version yet. Kept as-is; shows nothing here; comes back unchanged on export.",
    },
    WidgetMapping {
        blogger_type: "TextList",
        wordless_kind: Some(WidgetKind::Text),
        status: MappingStatus::Partial,
        note: "A list of text lines; becomes a plain text widget with one line per row.",
    },
    WidgetMapping {
        blogger_type: "Logo",
        wordless_kind: Some(WidgetKind::Image),
        status: MappingStatus::Partial,
        note: "The old Logo gadget becomes an image widget; the link it carried is kept when present.",
    },
    WidgetMapping {
        blogger_type: "BloggerButton",
        wordless_kind: None,
        status: MappingStatus::Passthrough,
        note: "The 'Powered by Blogger' button. Wordless sites carry their own credit line instead. Kept as-is; shows nothing here; comes back unchanged on export.",
    },
    WidgetMapping {
        blogger_type: "PlusFollowers",
        wordless_kind: Some(WidgetKind::Follow),
        status: MappingStatus::Partial,
        note: "Google+ followers — the service is gone. Becomes a follow-links widget; the old follower list cannot move.",
    },
    WidgetMapping {
        blogger_type: "PlusBadge",
        wordless_kind: None,
        status: MappingStatus::Passthrough,
        note: "A Google+ badge — the service is gone. Kept as-is; shows nothing here; comes back unchanged on export.",
    },
    WidgetMapping {
        blogger_type: "PlusOne",
        wordless_kind: None,
        status: MappingStatus::Passthrough,
        note: "The Google+ +1 button — the service is gone. Kept as-is; shows nothing here; comes back unchanged on export.",
    },
    WidgetMapping {
        blogger_type: "Attribution",
        wordless_kind: None,
        status: MappingStatus::Passthrough,
        note: "The 'Powered by Blogger' credit. Wordless sites carry their own credit line instead. Kept as-is; shows nothing here; comes back unchanged on export.",
    },
];

/// Look a Blogger gadget type up in the table. `None` means the
/// type is unknown to the table at all — the importer still keeps it
/// as a passthrough widget and says so, rather than dropping it.
pub fn lookup(blogger_type: &str) -> Option<&'static WidgetMapping> {
    BLOGGER_WIDGET_MAP.iter().find(|m| m.blogger_type == blogger_type)
}

/// Map one Blogger widget to its WORDLESS widget. Returns the new
/// widget plus the mapping row used (or `None` for an unknown type,
/// which still maps to passthrough).
pub fn map_widget(
    widget: &crate::model::BloggerWidget,
) -> (wordless_layouts::WidgetInstance, Option<&'static WidgetMapping>) {
    use wordless_layouts::WidgetInstance;
    let mapping = lookup(&widget.widget_type);
    match mapping {
        Some(m) => match m.wordless_kind {
            Some(kind) => {
                let mut instance = WidgetInstance::new(&widget.id, kind);
                instance.title = widget.title.clone();
                instance.locked = widget.locked || kind == WidgetKind::BlogPosts;
                instance.blogger_type = Some(widget.widget_type.clone());
                instance.settings = widget_settings_to_json(widget);
                (instance, Some(m))
            }
            None => {
                let mut instance = WidgetInstance::new(&widget.id, WidgetKind::BloggerRaw);
                instance.title = widget.title.clone();
                instance.locked = widget.locked;
                instance.blogger_type = Some(widget.widget_type.clone());
                instance.blogger_raw = Some(widget.raw_xml.clone());
                instance.settings = widget_settings_to_json(widget);
                (instance, Some(m))
            }
        },
        None => {
            let mut instance = WidgetInstance::new(&widget.id, WidgetKind::BloggerRaw);
            instance.title = widget.title.clone();
            instance.locked = widget.locked;
            instance.blogger_type = Some(widget.widget_type.clone());
            instance.blogger_raw = Some(widget.raw_xml.clone());
            instance.settings = widget_settings_to_json(widget);
            (instance, None)
        }
    }
}

/// Carry a Blogger widget's named settings into the WORDLESS
/// widget's settings JSON, translating the setting names the
/// WORDLESS widget understands and keeping the rest verbatim (the
/// export needs them back).
///
/// A LinkList's `link-N` / `text-N` pairs are not kept as separate
/// settings: they become the link list's `links` value — one link
/// per line, `title, url` — which is the shape the editor shows.
/// The export expands `links` back into `link-N` / `text-N` pairs,
/// so the round-trip holds (see `export.rs`).
fn widget_settings_to_json(widget: &crate::model::BloggerWidget) -> serde_json::Value {
    use serde_json::{json, Map, Value};
    let mut out = Map::new();
    // LinkList pairs, collected first so the per-setting loop can
    // skip them (they live in `links`, not in link-N / text-N).
    let mut link_pairs: Vec<(usize, String, String)> = Vec::new();
    if widget.widget_type == "LinkList" {
        for (name, value) in &widget.settings {
            if let Some(n) = name.strip_prefix("link-") {
                if let Ok(i) = n.parse::<usize>() {
                    let text = widget
                        .settings
                        .iter()
                        .find(|(n2, _)| n2 == &format!("text-{i}"))
                        .map(|(_, t)| t.clone())
                        .unwrap_or_default();
                    link_pairs.push((i, text, value.clone()));
                }
            }
        }
        link_pairs.sort_by_key(|(i, _, _)| *i);
    }
    for (name, value) in &widget.settings {
        if widget.widget_type == "LinkList"
            && (name.starts_with("link-") || name.starts_with("text-"))
        {
            continue;
        }
        // Translate the Blogger setting names the widget editor
        // knows; everything else is kept under its Blogger name.
        let key = match (widget.widget_type.as_str(), name.as_str()) {
            ("Blog", "postsPerPage") => "postsPerPage",
            ("Blog", "showComments") => "showComments",
            ("Blog", "timestampLabel") => "dateFormat",
            ("Header", "displayUrl") => "imageUrl",
            ("Header", "displayWidth") => "logoWidth",
            ("Header", "displayHeight") => "logoHeight",
            ("Image", "displayUrl") => "imageUrl",
            ("Image", "link") => "linkUrl",
            ("Label", "display") => "display",
            ("Label", "showFreqNumbers") => "showCounts",
            ("PopularPosts", "numItemsToShow") => "count",
            ("PopularPosts", "showThumbnails") => "showThumbnails",
            ("PopularPosts", "showSnippets") => "showSnippets",
            ("BlogList", "numItemsToShow") => "count",
            ("Feed", "feedUrl") => "feedUrl",
            ("Feed", "numItemsToShow") => "count",
            ("AdSense", "adClientId") => "clientId",
            ("AdSense", "adSlotId") => "slotId",
            ("ContactForm", "emailTo") => "emailTo",
            ("Header", "displayImage") => "showImage",
            _ => name.as_str(),
        };
        let parsed: Value = match value.as_str() {
            "true" => json!(true),
            "false" => json!(false),
            _ => match value.parse::<i64>() {
                Ok(n) => json!(n),
                Err(_) => json!(value),
            },
        };
        out.insert(key.to_string(), parsed);
    }
    if !link_pairs.is_empty() {
        let lines: Vec<String> = link_pairs
            .iter()
            .map(|(_, text, url)| format!("{text}, {url}"))
            .collect();
        out.insert("links".to_string(), json!(lines.join("\n")));
    }
    // The HTML gadget's content is a `content` widget-setting and
    // carries over as-is above, matching the Html widget's own
    // `content` setting; scripts are stripped at render time.
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BloggerWidget;

    fn widget(widget_type: &str) -> BloggerWidget {
        BloggerWidget {
            id: format!("{widget_type}1"),
            widget_type: widget_type.to_string(),
            title: widget_type.to_string(),
            locked: false,
            mobile: None,
            page_type: None,
            visible: true,
            settings: vec![],
            includables: vec![],
            raw_xml: format!("<b:widget id=\"{widget_type}1\" type=\"{widget_type}\"/>"),
        }
    }

    #[test]
    fn every_table_row_has_a_plain_note() {
        for row in BLOGGER_WIDGET_MAP {
            assert!(!row.blogger_type.is_empty());
            assert!(!row.note.is_empty(), "{}", row.blogger_type);
            // Passthrough rows must not name a WORDLESS kind.
            if row.status == MappingStatus::Passthrough {
                assert!(row.wordless_kind.is_none(), "{}", row.blogger_type);
            }
        }
    }

    #[test]
    fn known_gadgets_map_and_unknown_ones_become_passthrough() {
        let (label, row) = map_widget(&widget("Label"));
        assert_eq!(label.kind, WidgetKind::Labels);
        assert_eq!(row.unwrap().status, MappingStatus::Supported);
        let (adsense, row) = map_widget(&widget("AdSense"));
        assert_eq!(adsense.kind, WidgetKind::AdSlot);
        assert_eq!(row.unwrap().status, MappingStatus::Placeholder);
        let (translate, row) = map_widget(&widget("Translate"));
        assert_eq!(translate.kind, WidgetKind::BloggerRaw);
        assert!(translate.blogger_raw.is_some());
        assert_eq!(row.unwrap().status, MappingStatus::Passthrough);
        let (mystery, row) = map_widget(&widget("SomeFutureGadget"));
        assert_eq!(mystery.kind, WidgetKind::BloggerRaw);
        assert!(row.is_none());
    }

    #[test]
    fn the_blog_widget_is_always_locked() {
        let (blog, _) = map_widget(&widget("Blog"));
        assert!(blog.is_locked());
    }

    #[test]
    fn blogger_setting_names_translate() {
        let mut w = widget("Label");
        w.settings = vec![
            ("display".to_string(), "cloud".to_string()),
            ("showFreqNumbers".to_string(), "true".to_string()),
            ("somethingBloggerOnly".to_string(), "kept".to_string()),
        ];
        let (label, _) = map_widget(&w);
        assert_eq!(label.settings["display"], "cloud");
        assert_eq!(label.settings["showCounts"], true);
        assert_eq!(label.settings["somethingBloggerOnly"], "kept");
    }

    #[test]
    fn header_and_image_logo_urls_carry_over() {
        let mut header = widget("Header");
        header.settings = vec![
            ("displayUrl".to_string(), "https://example.com/logo.png".to_string()),
            ("displayWidth".to_string(), "550".to_string()),
            ("displayHeight".to_string(), "98".to_string()),
            ("useImage".to_string(), "true".to_string()),
        ];
        let (mapped, _) = map_widget(&header);
        assert_eq!(mapped.settings["imageUrl"], "https://example.com/logo.png");
        assert_eq!(mapped.settings["logoWidth"], 550);
        assert_eq!(mapped.settings["logoHeight"], 98);
        assert_eq!(mapped.settings["useImage"], true);

        let mut image = widget("Image");
        image.settings = vec![
            ("displayUrl".to_string(), "https://example.com/pic.png".to_string()),
            ("caption".to_string(), "Eyes in the Sky".to_string()),
            ("link".to_string(), "/".to_string()),
        ];
        let (mapped, _) = map_widget(&image);
        assert_eq!(mapped.settings["imageUrl"], "https://example.com/pic.png");
        assert_eq!(mapped.settings["caption"], "Eyes in the Sky");
        assert_eq!(mapped.settings["linkUrl"], "/");
    }

    #[test]
    fn linklist_pairs_become_the_links_setting_in_order() {
        let mut w = widget("LinkList");
        w.settings = vec![
            ("text-1".to_string(), "Privacy Policy".to_string()),
            ("link-1".to_string(), "/p/privacy-policy.html".to_string()),
            ("text-0".to_string(), "About Us".to_string()),
            ("link-0".to_string(), "/p/about-us.html".to_string()),
            ("shownum".to_string(), "3".to_string()),
        ];
        let (mapped, _) = map_widget(&w);
        assert_eq!(
            mapped.settings["links"],
            "About Us, /p/about-us.html\nPrivacy Policy, /p/privacy-policy.html"
        );
        // The raw pairs are replaced by `links`, not duplicated.
        assert!(mapped.settings.get("link-0").is_none());
        assert!(mapped.settings.get("text-1").is_none());
        assert_eq!(mapped.settings["shownum"], 3);
    }

    #[test]
    fn blog_date_format_carries_over() {
        let mut w = widget("Blog");
        w.settings = vec![("timestampLabel".to_string(), "MMM d, yyyy".to_string())];
        let (mapped, _) = map_widget(&w);
        assert_eq!(mapped.settings["dateFormat"], "MMM d, yyyy");
    }
}
