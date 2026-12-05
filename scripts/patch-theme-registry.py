#!/usr/bin/env python3
"""One-off patch: seed Journal / Portfolio / Blank Canvas as built-in
themes in crates/wordless-themes/src/registry.rs, following the exact
pattern of the Campus / Storefront / Community blocks, and bump the
four existing built-in versions to the theme-pack releases.

Run once from the repo root; re-running is a no-op (it checks for the
new constants first). Verifies with `cargo test -p wordless-themes`.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REG = ROOT / "crates/wordless-themes/src/registry.rs"

NEW_THEMES = [
    ("JOURNAL", "journal", "Journal"),
    ("PORTFOLIO", "portfolio", "Portfolio"),
    ("BLANK_CANVAS", "blank-canvas", "Blank Canvas"),
]

TEMPLATE_ORDER = ["404", "archive", "home", "index", "page", "search", "single",
                  "course", "event", "exam", "form", "membership",
                  "newsletter", "product", "profile"]


def files_for(slug):
    d = ROOT / "themes" / slug
    names = []
    for name in TEMPLATE_ORDER:
        if (d / "templates" / f"{name}.html").exists():
            names.append(f"templates/{name}.html")
    for part in ("footer", "header"):
        names.append(f"parts/{part}.html")
    return names


def const_block(prefix, slug, name, version):
    files = files_for(slug)
    lines = [
        f"/// {name} (theme pack): the {name} built-in theme, seeded alongside",
        f"/// the default theme so a site can activate it out of the box. Same",
        f"/// built-in treatment as Campus: embedded with `include_str!`,",
        f"/// served from the bundle (not R2), refreshed only when the bundled",
        f"/// version is newer. It ships all 8 plugin templates, so every suite",
        f"/// page renders natively under it (contract 03 SS3.2/SS3.3).",
        f"pub const {prefix}_THEME_SLUG: &str = \"{slug}\";",
        f"pub const {prefix}_THEME_NAME: &str = \"{name}\";",
        f"pub const {prefix}_THEME_VERSION: &str = \"{version}\";",
        f"pub const {prefix}_THEME_AUTHOR: &str = \"Wordless\";",
        f"pub const {prefix}_THEME_JSON: &str =",
        f"    include_str!(\"../../../themes/{slug}/theme.json\");",
        f"pub const {prefix}_THEME_STYLE_CSS: &str =",
        f"    include_str!(\"../../../themes/{slug}/style.css\");",
        f"pub const {prefix}_THEME_FILES: &[(&str, &str)] = &[",
    ]
    for f in files:
        lines.append("    (")
        lines.append(f"        \"{f}\",")
        lines.append(f"        include_str!(\"../../../themes/{slug}/{f}\"),")
        lines.append("    ),")
    lines.append("];")
    lines.append("")
    return "\n".join(lines)


def row_fn(prefix, slug):
    fn = f"{slug.replace('-', '_')}_theme_row"
    return f"""fn {fn}(now: &str) -> ThemeRow {{
    let theme_json: Value = serde_json::from_str({prefix}_THEME_JSON)
        .expect("bundled {slug} theme.json must parse");
    let parsed = parse_theme_json(&theme_json);
    let generated = generate_theme_css(&parsed);
    let stylesheet = format!("{{generated}}\\n{{{prefix}_THEME_STYLE_CSS}}");
    ThemeRow {{
        slug: {prefix}_THEME_SLUG.to_string(),
        name: {prefix}_THEME_NAME.to_string(),
        version: {prefix}_THEME_VERSION.to_string(),
        author: {prefix}_THEME_AUTHOR.to_string(),
        kind: "block".to_string(),
        status: "active".to_string(),
        theme_json: Some({prefix}_THEME_JSON.to_string()),
        stylesheet: stylesheet.clone(),
        stylesheet_hash: stylesheet_hash(&stylesheet),
        source: "builtin".to_string(),
        report_json: None,
        created_at: now.to_string(),
        updated_at: now.to_string(),
    }}
}}

"""


def load_branch(prefix, slug, name):
    return f"""    if row.slug == {prefix}_THEME_SLUG {{
        // Built-in {name} (theme pack): same bundle treatment.
        let mut files: Vec<(String, String)> = {prefix}_THEME_FILES
            .iter()
            .map(|(p, c)| (p.to_string(), c.to_string()))
            .collect();
        files.push(("style.css".to_string(), {prefix}_THEME_STYLE_CSS.to_string()));
        return Ok(files);
    }}
"""


def main():
    src = REG.read_text()
    if "JOURNAL_THEME_SLUG" in src:
        print("already patched")
        return
    # 1. Version bumps for the four existing built-ins (theme pack).
    for old, new in [
        ('pub const DEFAULT_THEME_VERSION: &str = "0.7.1";',
         'pub const DEFAULT_THEME_VERSION: &str = "0.8.0";'),
        ('pub const CAMPUS_THEME_VERSION: &str = "0.1.0";',
         'pub const CAMPUS_THEME_VERSION: &str = "0.2.0";'),
        ('pub const STOREFRONT_THEME_VERSION: &str = "0.1.0";',
         'pub const STOREFRONT_THEME_VERSION: &str = "0.2.0";'),
        ('pub const COMMUNITY_THEME_VERSION: &str = "0.1.0";',
         'pub const COMMUNITY_THEME_VERSION: &str = "0.2.0";'),
    ]:
        assert old in src, old
        src = src.replace(old, new)
    # 2. Const blocks, before the wl_themes row doc comment.
    anchor = "/// One `wl_themes` row, as the API returns it (v1 `ThemeRecord`)."
    assert anchor in src
    blocks = "".join(const_block(p, s, n, "0.1.0") for p, s, n in NEW_THEMES)
    src = src.replace(anchor, blocks + anchor, 1)
    # 3. Row fns, after community_theme_row's closing (insert before
    # the test-only row seeder comment).
    anchor2 = "/// Test-only row seeder (the refresh tests insert stale rows directly)."
    assert anchor2 in src
    fns = "".join(row_fn(p, s) for p, s, _ in NEW_THEMES)
    src = src.replace(anchor2, fns + anchor2, 1)
    # 4. ensure_default_theme: comment + seed calls.
    old_comment = ("    // Four built-in themes are seeded here: the default theme, Campus\n"
                   "    // (P3, the Edu default), Storefront (P4, the Market default) and\n"
                   "    // Community (P4, the Socio default). Each is inserted when its row\n"
                   "    // is missing and refreshed only when the bundled version is\n"
                   "    // newer — an owner who deleted a built-in theme gets it back,\n"
                   "    // and a stale bundled copy is upgraded, but a newer row is\n"
                   "    // never downgraded.")
    new_comment = ("    // Seven built-in themes are seeded here: the default theme, Campus\n"
                   "    // (P3, the Edu default), Storefront (P4, the Market default),\n"
                   "    // Community (P4, the Socio default), and the theme pack\n"
                   "    // (Journal, Portfolio, Blank Canvas). Each is inserted when its\n"
                   "    // row is missing and refreshed only when the bundled version is\n"
                   "    // newer — an owner who deleted a built-in theme gets it back,\n"
                   "    // and a stale bundled copy is upgraded, but a newer row is\n"
                   "    // never downgraded.")
    assert old_comment in src
    src = src.replace(old_comment, new_comment)
    old_calls = ("    ensure_builtin_theme(db, community_theme_row(&now_iso())).await?;\n"
                 "    Ok(())")
    new_calls = ("    ensure_builtin_theme(db, community_theme_row(&now_iso())).await?;\n"
                 "    ensure_builtin_theme(db, journal_theme_row(&now_iso())).await?;\n"
                 "    ensure_builtin_theme(db, portfolio_theme_row(&now_iso())).await?;\n"
                 "    ensure_builtin_theme(db, blank_canvas_theme_row(&now_iso())).await?;\n"
                 "    Ok(())")
    assert old_calls in src
    src = src.replace(old_calls, new_calls)
    # 5. load_theme_files branches, after the Community branch.
    anchor3 = ("    if row.slug == COMMUNITY_THEME_SLUG {")
    idx = src.index(anchor3)
    # Find the end of that if-block: the closing "    }\n" after the
    # "return Ok(files);" inside it.
    ret = src.index("return Ok(files);", idx)
    end = src.index("\n    }\n", ret) + len("\n    }\n")
    branches = "".join(load_branch(p, s, n) for p, s, n in NEW_THEMES)
    src = src[:end] + branches + src[end:]
    # 6. Seed test: 4 -> 7 themes, slug order.
    old_seed = ("        // Four built-ins are seeded: the default theme, Campus (P3,\n"
                "        // the Edu default), Storefront (P4, the Market default) and\n"
                "        // Community (P4, the Socio default), ordered by slug.\n"
                "        assert_eq!(themes.len(), 4);\n"
                "        assert_eq!(themes[0].slug, \"campus\");\n"
                "        assert_eq!(themes[1].slug, \"community\");\n"
                "        assert_eq!(themes[2].slug, \"storefront\");\n"
                "        assert_eq!(themes[3].slug, \"wordless-default\");\n"
                "        assert_eq!(themes[3].status, \"active\");")
    new_seed = ("        // Seven built-ins are seeded: the default theme, Campus (P3,\n"
                "        // the Edu default), Storefront (P4, the Market default),\n"
                "        // Community (P4, the Socio default), and the theme pack\n"
                "        // (Journal, Portfolio, Blank Canvas), ordered by slug.\n"
                "        assert_eq!(themes.len(), 7);\n"
                "        assert_eq!(themes[0].slug, \"blank-canvas\");\n"
                "        assert_eq!(themes[1].slug, \"campus\");\n"
                "        assert_eq!(themes[2].slug, \"community\");\n"
                "        assert_eq!(themes[3].slug, \"journal\");\n"
                "        assert_eq!(themes[4].slug, \"portfolio\");\n"
                "        assert_eq!(themes[5].slug, \"storefront\");\n"
                "        assert_eq!(themes[6].slug, \"wordless-default\");\n"
                "        assert_eq!(themes[6].status, \"active\");")
    assert old_seed in src, "seed test block not found"
    src = src.replace(old_seed, new_seed)
    # 7. Version + file-count asserts for the three bumped themes.
    for slug_const, files in [("CAMPUS_THEME", 17), ("STOREFRONT_THEME", 17),
                              ("COMMUNITY_THEME", 17)]:
        old_v = f'assert_eq!({slug_const}_VERSION, "0.1.0");'
        new_v = f'assert_eq!({slug_const}_VERSION, "0.2.0");'
        assert old_v in src, old_v
        src = src.replace(old_v, new_v)
        old_c = (f'assert!(CAMPUS_THEME_STYLE_CSS.contains("Version: 0.1.0"));'
                 if slug_const == "CAMPUS_THEME" else
                 f'assert!({slug_const}_STYLE_CSS.contains("Version: 0.1.0"));')
        new_c = old_c.replace("0.1.0", "0.2.0")
        assert old_c in src, old_c
        src = src.replace(old_c, new_c)
    for const, old_n in [("CAMPUS_THEME_FILES.len(), 11", 11),
                         ("STOREFRONT_THEME_FILES.len(), 10", 10),
                         ("COMMUNITY_THEME_FILES.len(), 10", 10)]:
        old = f"assert_eq!({const});"
        assert old in src, old
        src = src.replace(old, f"assert_eq!({const.split(',')[0]}, 17);")
    REG.write_text(src)
    print("registry.rs patched")


if __name__ == "__main__":
    main()
