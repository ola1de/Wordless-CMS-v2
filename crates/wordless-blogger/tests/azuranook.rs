//! The real Azuranook template: the exact Blogger XML file the
//! live blog https://myazuranook.blogspot.com/ ("Azura Nook", a
//! Nigerian news blog) runs on, saved as
//! `tests/fixtures/azuranook.xml` (514 KB, 3,512 lines).
//!
//! This is the import path's real-file proof: the template is not
//! hand-built to fit the importer, so it exercises everything the
//! small fixtures do not — an escaped `<head>`, the skin sitting
//! outside the head, an `og:title` instead of a usable `<title>`,
//! logo and link data written in the file, 23 sections, 46 widgets,
//! 878 template-language expressions, and a 155 KB skin with no
//! `<Variable>` definitions at all.
//!
//! The bundled `azuranook` theme in `themes/azuranook/` is the
//! curated replica of this same template; importing this file must
//! produce the same sections, widgets, skin and settings as that
//! theme carries (the import slug is `azura-nook`, from the blog
//! title "Azura Nook", while the curated theme is named
//! "azuranook" — see `docs/v3/11-azuranook-replica.md`).

use wordless_blogger::{export_blogger_xml, import_blogger_theme, parse_blogger_xml};
use wordless_layouts::WidgetKind;

const LOGO_URL: &str = "https://blogger.googleusercontent.com/img/a/AVvXsEgaIyjvVs1pxsDIR7Eo0f__pypBFrBND8a1WJBGJ0G5sL0p6HKLOoqymvw70_TueNIsA5oqUtW37sf-Y-JxFTV1o9NzoZcSUOzBjY7HOqruchq5q57brhPLOLptSouuyaEBhBX44lukuHyPNKcJpnOW-oFPm6u8x62iyJpSBWBv-3JPZk_dorDGX3dN1a8=s550";

/// The same logo, self-hosted: the URL the browser requests for it.
const LOCAL_LOGO: &str = "/assets/images/azura-nook-header.png";

fn parsed() -> wordless_blogger::BloggerTheme {
    let xml = include_str!("fixtures/azuranook.xml");
    parse_blogger_xml(xml).expect("the real Azuranook file parses")
}

#[test]
fn the_real_file_parses_with_its_skin_and_title() {
    let theme = parsed();
    assert_eq!(theme.blogger_version, "2");
    assert!(theme.responsive);
    assert_eq!(theme.sections.len(), 23);
    assert_eq!(theme.all_widgets().len(), 46);
    // The skin survived: 155 KB of CSS, found outside the escaped
    // <head>, with no <Variable> definitions at all.
    assert!(theme.skin_css.len() > 150_000, "{}", theme.skin_css.len());
    assert!(theme.skin_css.contains("#21409A"));
    assert!(theme.skin_css.contains("Montserrat"));
    assert!(theme.variables.is_empty());
    assert!(theme.template_skin_css.is_some());
    // The title comes from og:title — the file's <title> elements
    // are "Page not found" and a <data:blog.pageName/> reference.
    assert_eq!(theme.head_title.as_deref(), Some("Azura Nook"));
    assert!(theme.title_from_og_title);
    // Every template-language expression is counted, none run.
    assert_eq!(theme.expression_count, 878);
    assert!(theme.includable_ids.contains(&"post".to_string()));
    assert!(theme.includable_ids.contains(&"nextprev".to_string()));
    assert!(theme.includable_ids.contains(&"shareButtons".to_string()));
    assert!(theme.includable_ids.contains(&"breadcrumb".to_string()));
    assert!(theme.includable_ids.contains(&"comment-form".to_string()));
    assert!(theme.includable_ids.contains(&"threaded_comments".to_string()));
}

#[test]
fn import_produces_the_azuranook_layout_widgets_and_skin() {
    let imported = import_blogger_theme(&parsed());
    assert_eq!(imported.slug, "azura-nook");
    assert_eq!(imported.name, "Azura Nook");
    let report = &imported.report;
    assert_eq!(report.sections, 23);
    assert_eq!(report.widgets_total, 46);
    assert_eq!(report.supported, 41);
    assert_eq!(report.partial, 5); // Header1, Image1, LinkList x3
    assert_eq!(report.placeholder, 0);
    assert_eq!(report.passthrough, 0);
    // The skin became style.css, variables and all — and it is
    // self-hosted: the Google Fonts URLs are rewritten to local
    // /assets/… paths, the non-latin @font-face blocks are gone
    // (3 latin blocks kept of the original 32 — Rubik's 4 latin
    // blocks are dropped too, since the theme never names Rubik),
    // and nothing in it points at a third party any more.
    assert!(imported.style_css.contains("#21409A"));
    assert!(imported.style_css.contains("Montserrat"));
    assert!(!imported.style_css.contains("<Variable"));
    assert!(!imported.style_css.contains("fonts.gstatic.com"));
    assert!(!imported.style_css.contains("fonts.googleapis.com"));
    assert!(!imported.style_css.contains("maxcdn.bootstrapcdn.com"));
    assert!(!imported.style_css.contains("googlesyndication.com"));
    assert!(imported.style_css.contains("url(/assets/fonts/montserrat-latin-400.woff2)"));
    assert!(imported.style_css.contains("url(/assets/fonts/montserrat-latin-600.woff2)"));
    assert!(imported.style_css.contains("url(/assets/fonts/montserrat-latin-700.woff2)"));
    assert!(!imported.style_css.contains("rubik"));
    assert_eq!(imported.style_css.matches("@font-face").count(), 3);
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("29 @font-face block(s)")),
        "{:?}",
        report.warnings
    );
    // The self-hosted files ship with the generated theme: 3 latin
    // fonts + the logo, with real bytes behind them.
    assert_eq!(report.self_hosted_assets.len(), 4);
    assert_eq!(imported.assets.len(), 4);
    for (path, bytes) in &imported.assets {
        if path.ends_with(".woff2") {
            assert_eq!(&bytes[..4], b"wOF2", "{path}");
        } else {
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{path}");
        }
    }
    // The only external URLs left in the imported data are the
    // "Connect With Us" outbound links — plain links, fetched only
    // if a reader clicks them. Nothing that renders still points
    // at a third party.
    assert_eq!(report.external_assets_remaining.len(), 1);
    assert!(
        report.external_assets_remaining[0].contains("7 external site(s)"),
        "{}",
        report.external_assets_remaining[0]
    );
    assert!(
        !report
            .external_assets_remaining
            .iter()
            .any(|w| w.contains("still points at")),
        "{:?}",
        report.external_assets_remaining
    );
    // Montserrat carried into theme.json.
    let font = imported.theme_json["settings"]["typography"]["fontFamilies"][0]["fontFamily"]
        .as_str()
        .unwrap();
    assert!(font.contains("Montserrat"), "{font}");
    assert_eq!(
        imported.theme_json["wordless"]["blogger"]["titleFromOgTitle"],
        true
    );

    let layout = &imported.layout;
    assert!(layout.validate().is_empty(), "{:?}", layout.validate());
    let section_ids: Vec<&str> = layout
        .sections
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(
        section_ids,
        [
            "custom-css", "running-text", "menu-mobile", "side-mobile",
            "header-logo", "header-ads", "navbar-first", "navbar-second",
            "top-ads", "top-ads-mobile", "top-popular", "indeks", "main",
            "sidebar-desk", "sidebar", "sidebar-post-desk", "sidebar-post",
            "populertab1", "populertab2", "populertab3", "footer1",
            "footer3", "breakingnews",
        ]
    );

    // Header: the logo URL is in the file, so it comes over — as
    // the self-hosted copy, not the blogger.googleusercontent.com
    // original.
    let header = layout
        .find_section("header-logo")
        .unwrap()
        .find_widget("Header1")
        .unwrap();
    assert_eq!(header.kind, WidgetKind::Header);
    assert_eq!(header.settings["imageUrl"], LOCAL_LOGO);
    assert_eq!(header.settings["logoWidth"], 550);
    assert_eq!(header.settings["logoHeight"], 98);
    assert!(header.is_locked());

    // Footer image: same logo file, caption and link carried over.
    let image = layout
        .find_section("footer1")
        .unwrap()
        .find_widget("Image1")
        .unwrap();
    assert_eq!(image.kind, WidgetKind::Image);
    assert_eq!(image.settings["imageUrl"], LOCAL_LOGO);
    assert_eq!(image.settings["caption"], "Azura Nook | Eyes in the Sky");
    assert_eq!(image.settings["linkUrl"], "/");

    // LinkLists: the link-N/text-N pairs became editable links.
    let services = layout
        .find_section("footer3")
        .unwrap()
        .find_widget("LinkList1")
        .unwrap();
    let links = services.settings["links"].as_str().unwrap();
    assert!(links.contains("About Us, /p/about-us.html"), "{links}");
    assert!(links.contains("Privacy Policy, /p/privacy-policy.html"), "{links}");
    assert!(links.contains("Terms and Conditions, /p/terms-and-conditions.html"), "{links}");
    let connect = layout
        .find_section("footer1")
        .unwrap()
        .find_widget("LinkList3")
        .unwrap();
    let connect_links = connect.settings["links"].as_str().unwrap();
    assert!(connect_links.contains("https://www.facebook.com/Azuranook"), "{connect_links}");
    assert!(connect_links.contains("https://www.instagram.com/Azuranook"), "{connect_links}");
    assert!(connect_links.contains("https://twitter.com/Azuranook"), "{connect_links}");
    assert!(connect_links.contains("https://www.linkedin.com/in/azuranook"), "{connect_links}");
    assert!(connect_links.contains("https://www.tiktok.com/azuranook"), "{connect_links}");

    // The three tabbed PopularPosts widgets keep their time ranges.
    for (section, range) in [
        ("populertab1", "LAST_WEEK"),
        ("populertab2", "LAST_MONTH"),
        ("populertab3", "LAST_YEAR"),
    ] {
        let section = layout.find_section(section).unwrap();
        let widget = section.widgets.first().unwrap();
        assert_eq!(widget.kind, WidgetKind::PopularPosts);
        assert_eq!(widget.settings["count"], 10);
        assert_eq!(widget.settings["showThumbnails"], true);
        assert_eq!(widget.settings["showSnippets"], true);
        assert_eq!(widget.settings["timeRange"], range);
    }

    // Blog widget: locked in main, after the slider and tag cloud,
    // with the template's date format and display flags.
    let main = layout.find_section("main").unwrap();
    let main_ids: Vec<&str> = main.widgets.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(main_ids, ["HTML32", "Label8", "Blog1"]);
    let blog = main.find_widget("Blog1").unwrap();
    assert_eq!(blog.kind, WidgetKind::BlogPosts);
    assert!(blog.is_locked());
    assert_eq!(blog.settings["dateFormat"], "MMM d, yyyy");
    assert_eq!(blog.settings["showLabels"], true);
    assert_eq!(blog.settings["showShareButtons"], true);
    assert_eq!(blog.settings["showAuthor"], true);
    assert_eq!(blog.settings["showTimestamp"], true);

    // The label widgets keep their chosen labels.
    let mobile_labels = layout
        .find_section("menu-mobile")
        .unwrap()
        .find_widget("Label7")
        .unwrap();
    assert_eq!(mobile_labels.kind, WidgetKind::Labels);
    assert!(mobile_labels.settings["selectedLabelsList"]
        .as_str()
        .unwrap()
        .contains("Scholarships"));

    // HTML gadgets: the running-text scripts and the custom CSS
    // come over as content, scripts and all.
    let notification = layout
        .find_section("running-text")
        .unwrap()
        .find_widget("HTML77")
        .unwrap();
    assert!(notification.settings["content"]
        .as_str()
        .unwrap()
        .contains("ltsposts"));
    let breaking = layout
        .find_section("breakingnews")
        .unwrap()
        .find_widget("HTML17")
        .unwrap();
    assert!(breaking.settings["content"]
        .as_str()
        .unwrap()
        .contains("runningtext"));
    let custom_css = layout
        .find_section("custom-css")
        .unwrap()
        .find_widget("HTML99")
        .unwrap();
    assert!(custom_css.settings["content"]
        .as_str()
        .unwrap()
        .contains("toc-sidebar"));
}

#[test]
fn generated_templates_mirror_the_blogger_post_structure() {
    let imported = import_blogger_theme(&parsed());
    let get = |path: &str| -> &str {
        imported
            .templates
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, c)| c.as_str())
            .unwrap_or_else(|| panic!("{path} missing"))
    };
    // Home stream: label chip, title, date, thumbnail, excerpt,
    // pagination — the live blog's item order.
    let home = get("templates/home.html");
    assert!(home.contains("wp:query"));
    assert!(home.contains("wp:post-terms"));
    assert!(home.contains("wp:post-title"));
    assert!(home.contains("wp:post-date"));
    assert!(home.contains("wp:post-featured-image"));
    assert!(home.contains("wp:post-excerpt"));
    assert!(home.contains("wp:query-pagination"));
    // Single post: label, title, date, author, body, tags, share,
    // next/prev, related, comments — the `post` includable's order.
    let single = get("templates/single.html");
    assert!(single.contains("wp:post-terms"));
    assert!(single.contains("wp:post-title"));
    assert!(single.contains("wp:post-date"));
    assert!(single.contains("wp:post-author"));
    assert!(single.contains("wp:post-content"));
    assert!(single.contains("wp:post-share"));
    assert!(single.contains("wp:post-navigation"));
    assert!(single.contains("wp:post-related"));
    assert!(single.contains("wp:post-comments"));
}

#[test]
fn layout_and_skin_round_trip_through_export() {
    let imported = import_blogger_theme(&parsed());
    let (xml, report) = export_blogger_xml(&imported);
    assert!(report.lossy_widgets.is_empty(), "{:?}", report.lossy_widgets);
    assert!(report.passthrough_widgets.is_empty());
    let reparsed = parse_blogger_xml(&xml).expect("exported XML parses again");
    assert_eq!(reparsed.sections.len(), 23);
    assert_eq!(reparsed.all_widgets().len(), 46);
    assert!(reparsed.skin_css.contains("#21409A"));
    assert_eq!(reparsed.head_title.as_deref(), Some("Azura Nook"));
    let reimported = import_blogger_theme(&reparsed);
    // The logo URL survives the round-trip — and the re-import
    // self-hosts it again, so the layout still points at the local
    // copy. The export reverses the self-hosting (fonts back to
    // Google Fonts, logo back to its Blogger URL) so the XML still
    // works on Blogger.
    assert!(xml.contains(LOGO_URL));
    assert!(xml.contains("fonts.gstatic.com/s/montserrat/v14/JTUSjIg1_i6t8kCHKm459Wlhyw.woff2"));
    assert!(!xml.contains("/assets/fonts/"));
    let header = reimported
        .layout
        .find_section("header-logo")
        .unwrap()
        .find_widget("Header1")
        .unwrap();
    assert_eq!(header.settings["imageUrl"], LOCAL_LOGO);
    let services = reimported
        .layout
        .find_section("footer3")
        .unwrap()
        .find_widget("LinkList1")
        .unwrap();
    assert!(services.settings["links"]
        .as_str()
        .unwrap()
        .contains("About Us, /p/about-us.html"));
    let blog = reimported
        .layout
        .find_section("main")
        .unwrap()
        .find_widget("Blog1")
        .unwrap();
    assert_eq!(blog.settings["dateFormat"], "MMM d, yyyy");
}
