//! Integration tests: real Blogger template fixtures in
//! `tests/fixtures/`, end to end — parse → import → export →
//! parse again. These are the evidence behind the coverage table in
//! `docs/v3/09-blogger-compatibility.md`.

use wordless_blogger::{export_blogger_xml, import_blogger_theme, parse_blogger_xml};

fn fixture(name: &str) -> &'static str {
    match name {
        "minimal" => include_str!("fixtures/minimal.xml"),
        "full-blog" => include_str!("fixtures/full-blog.xml"),
        "unsupported" => include_str!("fixtures/unsupported.xml"),
        "variables-and-conditionals" => include_str!("fixtures/variables-and-conditionals.xml"),
        "malformed" => include_str!("fixtures/malformed.xml"),
        "not-a-template" => include_str!("fixtures/not-a-template.xml"),
        _ => panic!("no fixture {name}"),
    }
}

fn widget_ids_and_types(xml: &str) -> Vec<(String, String)> {
    let theme = parse_blogger_xml(xml).expect("parse in helper");
    theme
        .sections
        .iter()
        .flat_map(|s| {
            s.widgets
                .iter()
                .map(|w| (w.id.clone(), w.widget_type.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn minimal_template_imports_cleanly() {
    let parsed = parse_blogger_xml(fixture("minimal")).expect("parse minimal");
    assert_eq!(parsed.sections.len(), 2);
    assert_eq!(parsed.all_widgets().len(), 3);
    let imported = import_blogger_theme(&parsed);
    assert_eq!(imported.slug, "minimal-blog");
    assert_eq!(imported.report.widgets_total, 3);
    assert_eq!(imported.report.supported, 3);
    assert_eq!(imported.report.passthrough, 0);
    // The only warning is the honest one about the 2 template
    // expressions (b:loop + data:post.title) that were not converted.
    assert_eq!(imported.report.warnings.len(), 1, "{:?}", imported.report.warnings);
    assert!(imported.report.warnings[0].contains("Blogger expressions"));
    assert!(imported.layout.validate().is_empty());
    // A real v3 theme: version 3, regions, layouts, explicit empty customizer.
    assert_eq!(imported.theme_json["version"], 3);
    assert!(imported.theme_json["wordless"]["regions"]["header"].is_object());
    assert!(imported.theme_json["wordless"]["layouts"].as_array().unwrap().len() == 5);
    assert_eq!(
        imported.theme_json["wordless"]["customizer"],
        serde_json::json!([])
    );
    // Posts-per-page carried over onto the blog widget.
    let blog = imported.layout.find_section("main").unwrap().find_widget("Blog1").unwrap();
    assert_eq!(blog.settings["postsPerPage"], 5);
}

#[test]
fn full_blog_maps_every_common_gadget_with_no_silent_drops() {
    let parsed = parse_blogger_xml(fixture("full-blog")).expect("parse full-blog");
    assert_eq!(parsed.all_widgets().len(), 21);
    let imported = import_blogger_theme(&parsed);
    let r = &imported.report;
    assert_eq!(r.widgets_total, 21);
    // 10 supported, 8 partial, 1 placeholder (AdSense), 2 passthrough (Navbar, Attribution).
    assert_eq!(r.supported, 10, "{r:?}");
    assert_eq!(r.partial, 8, "{r:?}");
    assert_eq!(r.placeholder, 1, "{r:?}");
    assert_eq!(r.passthrough, 2, "{r:?}");
    assert_eq!(r.supported + r.partial + r.placeholder + r.passthrough, 21);
    // Every widget appears in the report exactly once.
    assert_eq!(r.widgets.len(), 21);
    // The five colour variables mapped to tokens; font/length ones recorded, not guessed.
    assert_eq!(r.variables_found, 7);
    assert_eq!(r.variables_mapped, 5);
    assert_eq!(
        imported.theme_json["settings"]["color"]["palette"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["slug"] == "accent")
            .unwrap()["color"],
        "#1155CC"
    );
    // The template language was inventoried, not converted.
    assert!(r.expressions_not_converted > 5, "{}", r.expressions_not_converted);
    assert!(r.warnings.iter().any(|w| w.contains("Blogger expressions")));
    assert!(r.warnings.iter().any(|w| w.contains("template-skin")));
    // The layout document is sound and editable.
    assert!(imported.layout.validate().is_empty());
    assert_eq!(imported.layout.sections.len(), 5);
}

#[test]
fn full_blog_round_trips_layout_and_skin() {
    let parsed = parse_blogger_xml(fixture("full-blog")).expect("parse");
    let imported = import_blogger_theme(&parsed);
    let (xml, report) = export_blogger_xml(&imported);
    assert_eq!(report.passthrough_widgets.len(), 2);
    assert!(report.passthrough_widgets.contains(&"Navbar1".to_string()));
    assert!(report.passthrough_widgets.contains(&"Attribution1".to_string()));
    assert!(report.lossy_widgets.is_empty());
    // Parse the export again: same sections, same widgets, same types.
    let before = widget_ids_and_types(fixture("full-blog"));
    let after = widget_ids_and_types(&xml);
    assert_eq!(before, after, "\nbefore: {before:?}\nafter: {after:?}");
    // The skin variables survived the round-trip.
    let reparsed = parse_blogger_xml(&xml).expect("reparse export");
    assert_eq!(reparsed.variable("linkColor").unwrap().value, "#1155CC");
    assert_eq!(reparsed.variable("bgColor").unwrap().value, "#FAFAF7");
    // AdSense ids survived (translated out and back).
    let adsense = reparsed
        .sections
        .iter()
        .flat_map(|s| s.widgets.iter())
        .find(|w| w.id == "AdSense1")
        .unwrap();
    assert_eq!(adsense.setting("adClientId"), "pub-1234567890123456");
    // Importing the export a second time gives the same counts.
    let imported2 = import_blogger_theme(&reparsed);
    assert_eq!(imported2.report.widgets_total, 21);
    assert_eq!(imported2.report.passthrough, 2);
}

#[test]
fn unsupported_gadgets_are_kept_not_dropped() {
    let parsed = parse_blogger_xml(fixture("unsupported")).expect("parse unsupported");
    let imported = import_blogger_theme(&parsed);
    let r = &imported.report;
    assert_eq!(r.widgets_total, 11);
    assert_eq!(r.passthrough, 8, "{r:?}");
    assert_eq!(r.placeholder, 1); // AdSense without ids
    assert_eq!(r.supported, 2); // Blog + the hidden HTML box
    // The unknown future gadget is kept verbatim, settings and all.
    let fancy = imported
        .layout
        .find_section("sidebar")
        .unwrap()
        .find_widget("FancyGadget1")
        .unwrap();
    assert_eq!(
        fancy.kind,
        wordless_layouts::WidgetKind::BloggerRaw
    );
    assert!(fancy.blogger_raw.as_ref().unwrap().contains("FancyGadget1"));
    assert_eq!(fancy.settings["fancyLevel"], 11);
    // The hidden widget is flagged in the warnings.
    assert!(r.warnings.iter().any(|w| w.contains("Hidden1") && w.contains("hidden")));
    // Export restores every passthrough gadget verbatim.
    let (xml, report) = export_blogger_xml(&imported);
    assert_eq!(report.passthrough_widgets.len(), 8);
    let after = widget_ids_and_types(&xml);
    let before = widget_ids_and_types(fixture("unsupported"));
    assert_eq!(before, after);
}

#[test]
fn variables_and_conditionals_are_reported_honestly() {
    let parsed = parse_blogger_xml(fixture("variables-and-conditionals")).expect("parse");
    assert_eq!(parsed.variables.len(), 4);
    let imported = import_blogger_theme(&parsed);
    // linkColor is "not-a-colour": the default is kept and the report says so.
    assert!(imported
        .report
        .warnings
        .iter()
        .any(|w| w.contains("linkColor") && w.contains("not a colour")));
    // $(missingVar) has no variable: left as-is and named.
    assert_eq!(imported.report.unknown_variables, vec!["missingVar"]);
    assert!(imported.style_css.contains("$(missingVar)"));
    // The section limit from maxwidgets survived.
    assert_eq!(
        imported.layout.find_section("main").unwrap().max_widgets,
        Some(3)
    );
    // The section was nested inside a <div> and still found.
    assert_eq!(imported.layout.sections.len(), 1);
    // Expressions were counted, not converted.
    assert!(imported.report.expressions_not_converted >= 5);
}

#[test]
fn broken_and_non_blogger_files_fail_with_a_reason() {
    let malformed = parse_blogger_xml(fixture("malformed"));
    assert!(malformed.is_err(), "mismatched tags must fail: {malformed:?}");
    let plain = parse_blogger_xml(fixture("not-a-template"));
    assert!(plain.is_err(), "plain HTML must fail: {plain:?}");
    assert!(plain.unwrap_err().to_string().contains("Not a Blogger template"));
}

#[test]
fn minimal_round_trips_twice_with_the_same_widget_set() {
    let parsed = parse_blogger_xml(fixture("minimal")).expect("parse");
    let imported = import_blogger_theme(&parsed);
    let (xml, _) = export_blogger_xml(&imported);
    let reparsed = parse_blogger_xml(&xml).expect("reparse");
    let imported2 = import_blogger_theme(&reparsed);
    assert_eq!(imported.report.widgets_total, imported2.report.widgets_total);
    assert_eq!(imported.layout, imported2.layout);
}
