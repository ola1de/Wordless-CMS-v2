#!/usr/bin/env python3
"""Regenerate the THEME_FILES embedded arrays in
crates/wordless-themes/src/registry.rs from themes/<slug>/ on disk.

The registry embeds every bundled theme's files with include_str!;
when the theme pack adds templates, these arrays must grow with them.
Run after scripts/gen-theme-pack.py; re-running is a no-op.
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REG = ROOT / "crates/wordless-themes/src/registry.rs"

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
        if (d / "parts" / f"{part}.html").exists():
            names.append(f"parts/{part}.html")
    return names


def main():
    src = REG.read_text()
    changed = 0
    for slug in ["wordless-default", "campus", "storefront", "community",
                 "journal", "portfolio", "blank-canvas"]:
        prefix = {"wordless-default": "DEFAULT"}.get(slug, slug.upper().replace("-", "_"))
        files = files_for(slug)
        entries = "".join(
            "    (\n"
            f"        \"{f}\",\n"
            f"        include_str!(\"../../../themes/{slug}/{f}\"),\n"
            "    ),\n"
            for f in files
        )
        pattern = re.compile(
            re.escape(f"pub const {prefix}_THEME_FILES: &[(&str, &str)] = &[")
            + r"\n.*?\n\];?",
            re.DOTALL,
        )
        replacement = (
            f"pub const {prefix}_THEME_FILES: &[(&str, &str)] = &[\n" + entries + "];"
        )
        new, n = pattern.subn(lambda m: replacement, src, count=1)
        assert n == 1, f"{prefix}_THEME_FILES block not found"
        if new != src:
            src = new
            changed += 1
            print(f"{slug}: {len(files)} files")
    REG.write_text(src)
    print(f"{changed} arrays regenerated")


if __name__ == "__main__":
    main()
