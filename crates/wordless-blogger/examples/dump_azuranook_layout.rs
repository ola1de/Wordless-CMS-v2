//! One-off generator: print the Azuranook import's layout document as
//! JSON, for `themes/azuranook/layout.json` (the theme's shipped
//! default widget configuration). Not part of the build; run with
//! `cargo run -p wordless-blogger --example dump_azuranook_layout`.
use wordless_blogger::{import_blogger_theme, parse_blogger_xml};

fn main() {
    let xml = include_str!("../tests/fixtures/azuranook.xml");
    let theme = parse_blogger_xml(xml).expect("the real Azuranook file parses");
    let imported = import_blogger_theme(&theme);
    println!(
        "{}",
        serde_json::to_string_pretty(&imported.layout).expect("layout serialises")
    );
}
