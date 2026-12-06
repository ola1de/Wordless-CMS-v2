#!/usr/bin/env python3
"""Regenerate the THEME_FILES embedded arrays in
crates/wordless-themes/src/registry.rs from themes/<slug>/ on disk,
plus the AZURANOOK_THEME_ASSETS array from the Azuranook theme's
self-hosted asset files.

The registry embeds every bundled theme's files with include_str!;
when the theme pack adds templates, these arrays must grow with them.
Run after scripts/gen-theme-pack.py; re-running is a no-op.

TEMPLATE_ORDER must list EVERY template name any bundled theme
ships: the list was missing page-landing and the suite templates
(dashboard-*, account, category, vendor, feed, friends, messages,
notifications), so a regen silently dropped them from the registry
(Dec 2026 — the parallel de-genericise work had to restore them).
If a theme gains a new template name, add it here first.
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REG = ROOT / "crates/wordless-themes/src/registry.rs"

TEMPLATE_ORDER = ["404", "archive", "home", "index", "page", "search", "single",
                  "course", "event", "exam", "form", "membership",
                  "newsletter", "product", "profile", "page-landing",
                  "dashboard", "dashboard-admin", "dashboard-parent",
                  "dashboard-student", "dashboard-tutor", "account",
                  "category", "vendor", "feed", "friends", "messages",
                  "notifications"]


def files_for(slug):
    d = ROOT / "themes" / slug
    names = []
    for name in TEMPLATE_ORDER:
        if (d / "templates" / f"{name}.html").exists():
            names.append(f"templates/{name}.html")
    for part in ("footer", "header", "stories"):
        if (d / "parts" / f"{part}.html").exists():
            names.append(f"parts/{part}.html")
    return names


def assets_for(slug):
    """Self-hosted binary asset files (fonts, images) under
    themes/<slug>/assets/, sorted — the AZURANOOK_THEME_ASSETS array.

    `.js` is excluded on purpose: theme scripts are never served
    from `/assets/` (the route refuses them by design) — the
    Azuranook JS layers (search.js, stories.js) live concatenated
    into the worker's `/wl-client.js` instead, so embedding them
    here would only bloat the binary. `.css` IS included: the
    theme links header-footer.css / category.css separately from
    `/assets/` (the round-2 layers concatenated into /theme.css
    are embedded there too, harmlessly)."""
    d = ROOT / "themes" / slug / "assets"
    if not d.is_dir():
        return []
    return sorted(
        f"assets/{p.relative_to(d).as_posix()}"
        for p in d.rglob("*")
        if p.is_file() and p.suffix != ".js"
    )


def main():
    src = REG.read_text()
    changed = 0
    for slug in ["wordless-default", "campus", "storefront", "community",
                 "journal", "portfolio", "blank-canvas", "azuranook"]:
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
    # The Azuranook self-hosted assets (binary — include_bytes!, not
    # include_str!, so they live in their own array).
    assets = assets_for("azuranook")
    entries = "".join(
        "    (\n"
        f"        \"{f}\",\n"
        f"        include_bytes!(\"../../../themes/azuranook/{f}\"),\n"
        "    ),\n"
        for f in assets
    )
    pattern = re.compile(
        re.escape("pub const AZURANOOK_THEME_ASSETS: &[(&str, &[u8])] = &[")
        + r"\n.*?\n\];?",
        re.DOTALL,
    )
    replacement = (
        "pub const AZURANOOK_THEME_ASSETS: &[(&str, &[u8])] = &[\n" + entries + "];"
    )
    new, n = pattern.subn(lambda m: replacement, src, count=1)
    assert n == 1, "AZURANOOK_THEME_ASSETS block not found"
    if new != src:
        src = new
        changed += 1
        print(f"azuranook assets: {len(assets)} files")
    REG.write_text(src)
    print(f"{changed} arrays regenerated")


if __name__ == "__main__":
    main()
