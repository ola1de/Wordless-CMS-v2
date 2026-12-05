#!/usr/bin/env python3
"""WORDLESS v3 theme pack generator.

Builds/updates the shipped theme set under themes/:

  wordless-default  general blog (existing)
  journal           editorial blog / news (new)
  campus            school / Edu (existing)
  storefront        shop / Market (existing)
  community         social / Socio (existing)
  portfolio         portfolio + social (new)
  blank-canvas      minimal starter (new)

Every theme ships the same contract surface (docs/v3/03-theme-contract.md):
  - theme.json v3: full token palette, wordless.regions (named widget
    areas), wordless.layouts (core + product/course/exam/profile),
    wordless.customizer (12 settings, contract 03 SS5.1), wordless.suites
    (named widget areas + templates per suite: edu / market / socio).
  - style.css: hand layer on the generated stylesheet. Colours come
    from preset vars only; no gradients, no glass (backdrop-filter),
    no glow, one accent family, weights 400/600/700 only.
  - parts/header.html + parts/footer.html: header carries the search
    box in its own widget area; footer is a column grid whose column
    count follows the footer_columns customizer setting.
  - templates/*.html: the 7 core templates + all 8 plugin templates
    (product, course, exam, profile, membership, newsletter, form,
    event), so every theme renders every suite natively and no suite
    page ever needs the plugin fallback template.

Customizer mapping (also in themes/README.md, mirrored in Rust
`wordless-themes::customizer::apply_schema_setting` and in
admin/src/lib/themeCustomizer.ts):
  accent_color / primary_color / surface_color / ink_color
      -> color.palette rows accent / primary / surface / contrast
  headline_font / body_font
      -> typography.fontFamilies rows serif / base
  header_layout (inline | centred | stacked)
      -> settings.custom header-direction + header-align, as CSS values
         (row/flex-start, column/center, column/flex-start)
  footer_columns (1..4) -> settings.custom footer-columns (number)
  show_search / show_tagline (boolean)
      -> settings.custom show-search / show-tagline ("block" | "none")
  sidebar_position (right | left | none)
      -> settings.custom sidebar-position; the worker also reads it as
         the site-wide default sidebar side for layout resolution
         (a page's stored _wl_layout choice still wins).
  content_width (range 560..880) -> settings.layout.contentSize
  section_spacing (range 16..64) -> settings.custom section-gap ("32px")

Usage: python3 scripts/gen-theme-pack.py [--check]
  --check only reports what would change, without writing.
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
THEMES = ROOT / "themes"

SANS = 'system-ui, -apple-system, "Segoe UI", sans-serif'
SERIF = 'Georgia, "Times New Roman", serif'

# ---------------------------------------------------------------- spec

# palette: base, contrast, primary, secondary, accent, muted, surface
SPECS = {
    "wordless-default": {
        "name": "Wordless", "version": "0.8.0",
        "purpose": "General blog — the default theme. Clean, fast, readable.",
        "palette": {"base": "#FFFFFF", "contrast": "#122019", "primary": "#0D9488",
                    "secondary": "#64748B", "accent": "#0F766E", "muted": "#43584F",
                    "surface": "#F8FAFC"},
        "content_size": "720px", "wide_size": "1140px",
        "headline_font": SERIF, "body_font": SANS,
        "footer_columns": "3", "sidebar_position": "right",
        "home_slug": "blog-home", "home_name": "Blog Home",
        "home_kinds": ["home", "archive"],
        "regions": {
            "header": ["logo", "menu", "search"],
            "footer": ["menu", "about", "copyright"],
            "sidebar": ["widgets", "newsletter"],
            "after-content": ["share", "related", "author"],
        },
        "suites": {
            "edu": ["course-list"],
            "market": ["featured-products"],
            "socio": ["member-directory"],
        },
    },
    "journal": {
        "name": "Journal", "version": "0.1.0",
        "purpose": "Editorial blog / news — a newspaper front page: lead story, rule lines, serif headlines, datelines.",
        "palette": {"base": "#FDFCF8", "contrast": "#1C1917", "primary": "#9A3412",
                    "secondary": "#57534E", "accent": "#7C2D12", "muted": "#78716C",
                    "surface": "#FFFFFF"},
        "content_size": "680px", "wide_size": "1140px",
        "headline_font": SERIF, "body_font": SANS,
        "footer_columns": "2", "sidebar_position": "right",
        "home_slug": "journal-home", "home_name": "Journal Home",
        "home_kinds": ["home", "archive"],
        "regions": {
            "header": ["logo", "menu", "search"],
            "footer": ["menu", "about", "copyright"],
            "sidebar": ["widgets", "newsletter"],
            "after-content": ["share", "related", "author"],
        },
        "suites": {
            "edu": ["course-list"],
            "market": ["featured-products"],
            "socio": ["member-directory"],
        },
    },
    "campus": {
        "name": "Campus", "version": "0.2.0",
        "purpose": "School — the Edu default. Notice board, admissions banner, results-checker entry point.",
        "palette": {"base": "#FFFFFF", "contrast": "#14261C", "primary": "#1D6B45",
                    "secondary": "#64748B", "accent": "#14532D", "muted": "#43584F",
                    "surface": "#F8FAFC"},
        "content_size": "720px", "wide_size": "1140px",
        "headline_font": SERIF, "body_font": SANS,
        "footer_columns": "3", "sidebar_position": "right",
        "home_slug": "school-home", "home_name": "School Home",
        "home_kinds": ["home", "archive"],
        "regions": {
            "header": ["logo", "menu", "search"],
            "footer": ["menu", "about", "copyright"],
            "sidebar": ["notice-board", "widgets"],
            "after-content": ["share", "related", "author"],
        },
        "suites": {
            "edu": ["notice-board", "results-checker", "course-list"],
            "market": ["featured-products"],
            "socio": ["member-directory"],
        },
    },
    "storefront": {
        "name": "Storefront", "version": "0.2.0",
        "purpose": "Shop — the Market default. Product grid, cart page, checkout clarity.",
        "palette": {"base": "#FFFFFF", "contrast": "#111827", "primary": "#1D4ED8",
                    "secondary": "#374151", "accent": "#1E40AF", "muted": "#64748B",
                    "surface": "#F8FAFC"},
        "content_size": "720px", "wide_size": "1140px",
        "headline_font": SERIF, "body_font": SANS,
        "footer_columns": "3", "sidebar_position": "right",
        "home_slug": "store-home", "home_name": "Store Home",
        "home_kinds": ["home", "archive"],
        "regions": {
            "header": ["logo", "menu", "search", "cart"],
            "footer": ["menu", "about", "copyright"],
            "sidebar": ["cart", "widgets"],
            "after-content": ["share", "related"],
        },
        "suites": {
            "edu": ["course-list"],
            "market": ["cart", "featured-products", "checkout-note"],
            "socio": ["member-directory"],
        },
    },
    "community": {
        "name": "Community", "version": "0.2.0",
        "purpose": "Social — the Socio default. Member directory, groups, activity feed.",
        "palette": {"base": "#FFFFFF", "contrast": "#111827", "primary": "#0F766E",
                    "secondary": "#374151", "accent": "#115E59", "muted": "#64748B",
                    "surface": "#F8FAFC"},
        "content_size": "720px", "wide_size": "1140px",
        "headline_font": SERIF, "body_font": SANS,
        "footer_columns": "3", "sidebar_position": "right",
        "home_slug": "community-home", "home_name": "Community Home",
        "home_kinds": ["home", "archive"],
        "regions": {
            "header": ["logo", "menu", "search"],
            "footer": ["menu", "about", "copyright"],
            "sidebar": ["members", "widgets"],
            "after-content": ["share", "related", "author"],
        },
        "suites": {
            "edu": ["course-list"],
            "market": ["featured-products"],
            "socio": ["member-directory", "activity-feed", "groups-list"],
        },
    },
    "portfolio": {
        "name": "Portfolio", "version": "0.1.0",
        "purpose": "Portfolio — work first: a large title-led grid of projects, minimal chrome, no sidebar.",
        "palette": {"base": "#FFFFFF", "contrast": "#111111", "primary": "#111827",
                    "secondary": "#6B7280", "accent": "#1D4ED8", "muted": "#9CA3AF",
                    "surface": "#F9FAFB"},
        "content_size": "760px", "wide_size": "1200px",
        "headline_font": SANS, "body_font": SANS,
        "footer_columns": "3", "sidebar_position": "none",
        "home_slug": "work-home", "home_name": "Work Home",
        "home_kinds": ["home", "archive"],
        "regions": {
            "header": ["logo", "menu", "search"],
            "footer": ["menu", "about", "copyright"],
            "sidebar": None,
            "after-content": ["share", "related"],
        },
        "suites": {
            "edu": ["course-list"],
            "market": ["featured-products"],
            "socio": ["member-directory"],
        },
    },
    "blank-canvas": {
        "name": "Blank Canvas", "version": "0.1.0",
        "purpose": "Minimal starter — tokens and templates only, no opinionated sections. For owners building their own look.",
        "palette": {"base": "#FFFFFF", "contrast": "#111827", "primary": "#1D4ED8",
                    "secondary": "#374151", "accent": "#1E40AF", "muted": "#6B7280",
                    "surface": "#F9FAFB"},
        "content_size": "720px", "wide_size": "1140px",
        "headline_font": SANS, "body_font": SANS,
        "footer_columns": "1", "sidebar_position": "none",
        "home_slug": "canvas-home", "home_name": "Canvas Home",
        "home_kinds": ["home", "archive"],
        "regions": {
            "header": ["logo", "menu"],
            "footer": ["menu", "copyright"],
            "sidebar": None,
            "after-content": ["share"],
        },
        "suites": {
            "edu": ["course-list"],
            "market": ["featured-products"],
            "socio": ["member-directory"],
        },
    },
}

PLUGIN_TEMPLATES = ["product", "course", "exam", "profile",
                    "membership", "newsletter", "form", "event"]
CORE_TEMPLATES = ["home", "single", "page", "archive", "search", "404", "index"]


def customizer_schema(spec):
    """The 12 contract-03 SS5.1 settings, with this theme's defaults."""
    p = spec["palette"]
    return [
        {"key": "accent_color", "type": "color", "label": "Accent colour",
         "default": p["accent"], "section": "Colours",
         "help": "The one accent: links, buttons, active nav. Must stay one hue family."},
        {"key": "primary_color", "type": "color", "label": "Primary colour",
         "default": p["primary"], "section": "Colours",
         "help": "Primary buttons and highlights."},
        {"key": "surface_color", "type": "color", "label": "Surface colour",
         "default": p["surface"], "section": "Colours",
         "help": "Card and panel backgrounds."},
        {"key": "ink_color", "type": "color", "label": "Text colour",
         "default": p["contrast"], "section": "Colours",
         "help": "Main text colour. Keep contrast with the surface at AA (4.5:1)."},
        {"key": "headline_font", "type": "font", "label": "Headline font",
         "default": spec["headline_font"], "section": "Typography",
         "help": "Post and page headlines. System stack only — no webfont fetch."},
        {"key": "body_font", "type": "font", "label": "Body font",
         "default": spec["body_font"], "section": "Typography",
         "help": "Body copy and UI text. System stack only."},
        {"key": "header_layout", "type": "select", "label": "Header layout",
         "default": "inline", "section": "Header & footer",
         "options": ["inline", "centred", "stacked"],
         "help": "Inline: logo, menu and search in one row. Centred: stacked and centred. Stacked: stacked, left-aligned."},
        {"key": "footer_columns", "type": "select", "label": "Footer columns",
         "default": spec["footer_columns"], "section": "Header & footer",
         "options": ["1", "2", "3", "4"],
         "help": "How many columns the footer splits into on desktop. One column on phones."},
        {"key": "show_search", "type": "boolean", "label": "Show search in the header",
         "default": True, "section": "Header & footer",
         "help": "Turn the header search box on or off."},
        {"key": "show_tagline", "type": "boolean", "label": "Show the site tagline",
         "default": True, "section": "Header & footer",
         "help": "Show the tagline under the site title in the header."},
        {"key": "sidebar_position", "type": "select", "label": "Sidebar position",
         "default": spec["sidebar_position"], "section": "Layout",
         "options": ["right", "left", "none"],
         "help": "Default side for the sidebar on pages that use one. A page's own layout choice still wins."},
        {"key": "content_width", "type": "range", "label": "Content width (px)",
         "default": int(spec["content_size"].replace("px", "")), "section": "Layout",
         "min": 560, "max": 880, "step": 8,
         "help": "Width of the reading column. Narrower reads better for long posts."},
        {"key": "section_spacing", "type": "range", "label": "Section spacing (px)",
         "default": 32, "section": "Layout",
         "min": 16, "max": 64, "step": 4,
         "help": "Vertical space above and below the main content."},
    ]


def layout(slug, name, kinds, template, regions, width):
    return {"slug": slug, "name": name, "kinds": kinds, "template": template,
            "regions": regions,
            "grid": {"columns": 12, "gap": "24px", "maxWidth": "720px",
                     "wideMaxWidth": "1140px"},
            "breakpoints": {"phone": 0, "tablet": 640, "desktop": 1024},
            "width": width}


def layouts_for(spec):
    """Core layouts + one layout per plugin kind (contract 03 SS3.2)."""
    has_sidebar = spec["regions"]["sidebar"] is not None
    single_regions = (["header", "content", "sidebar-right", "after-content", "footer"]
                      if has_sidebar else ["header", "content", "after-content", "footer"])
    grid = {"columns": 12, "gap": "24px", "maxWidth": spec["content_size"],
            "wideMaxWidth": spec["wide_size"]}

    def lay(slug, name, kinds, template, regions, width):
        return {"slug": slug, "name": name, "kinds": kinds, "template": template,
                "regions": regions, "grid": dict(grid),
                "breakpoints": {"phone": 0, "tablet": 640, "desktop": 1024},
                "width": width}

    out = [
        lay(spec["home_slug"], spec["home_name"], spec["home_kinds"],
            "home.html", ["header", "hero", "content", "footer"], "wide"),
        lay("single-post", "Single Post", ["single"], "single.html",
            single_regions, "narrow"),
        lay("page", "Page", ["page"], "page.html",
            ["header", "content", "footer"], "narrow"),
        lay("landing", "Landing", ["page"], "page.html",
            ["header", "hero", "content", "footer"], "full"),
        lay("search", "Search", ["search"], "search.html",
            ["header", "content", "footer"], "wide"),
        lay("not-found", "Not Found", ["404"], "404.html",
            ["header", "content", "footer"], "narrow"),
        lay("product", "Product", ["product"], "product.html",
            ["header", "content", "sidebar-right", "after-content", "footer"]
            if has_sidebar else ["header", "content", "after-content", "footer"], "wide"),
        lay("course", "Course", ["course"], "course.html",
            ["header", "content", "sidebar-right", "footer"]
            if has_sidebar else ["header", "content", "footer"], "wide"),
        lay("exam", "Exam", ["exam"], "exam.html",
            ["header", "content", "footer"], "narrow"),
        lay("profile", "Profile", ["profile"], "profile.html",
            ["header", "content", "sidebar-left", "after-content", "footer"]
            if has_sidebar else ["header", "content", "after-content", "footer"], "wide"),
    ]
    return out


def regions_for(spec):
    out = {}
    for name, areas in spec["regions"].items():
        if areas is None:
            out[name] = None
        else:
            out[name] = {"widgets": True, "areas": areas}
    return out


def suites_for(spec):
    return {
        "edu": {"templates": ["course.html", "exam.html"],
                "areas": spec["suites"]["edu"],
                "note": "Edu pages (courses, exams) render in this theme's course/exam templates on the theme tokens."},
        "market": {"templates": ["product.html"],
                   "areas": spec["suites"]["market"],
                   "note": "Market pages (products, cart, checkout) render in this theme's product template on the theme tokens."},
        "socio": {"templates": ["profile.html"],
                  "areas": spec["suites"]["socio"],
                  "note": "Socio pages (profiles, members, activity) render in this theme's profile template on the theme tokens."},
    }


def custom_defaults(spec):
    """settings.custom defaults: the CSS values the customizer edits.

    These are the values the theme renders with before any variation
    is saved, so they must agree with the customizer schema defaults.
    """
    return {
        "radius": "12px",
        "header-direction": "row",
        "header-align": "flex-start",
        "footer-columns": int(spec["footer_columns"]),
        "show-search": "block",
        "show-tagline": "block",
        "sidebar-position": spec["sidebar_position"],
        "section-gap": "32px",
    }

# ---------------------------------------------------------------- theme.json

def font_families(spec):
    fams = [{"fontFamily": spec["body_font"], "name": "Base", "slug": "base"}]
    if spec["headline_font"] != spec["body_font"]:
        fams.append({"fontFamily": spec["headline_font"], "name": "Serif", "slug": "serif"})
    else:
        fams.append({"fontFamily": spec["headline_font"], "name": "Headline", "slug": "serif"})
    return fams


def build_theme_json(slug, spec):
    """Full theme.json for a new theme."""
    p = spec["palette"]
    palette = [{"color": p[k], "name": n, "slug": k} for k, n in
               [("base", "Base"), ("contrast", "Contrast"), ("primary", "Primary"),
                ("secondary", "Secondary"), ("accent", "Accent"),
                ("muted", "Muted"), ("surface", "Surface")]]
    return {
        "$schema": "https://schemas.wp.org/wp/6.7/theme.json",
        "version": 3,
        "settings": {
            "appearanceTools": True,
            "color": {"defaultPalette": False, "palette": palette},
            "custom": custom_defaults(spec),
            "layout": {"contentSize": spec["content_size"],
                       "wideSize": spec["wide_size"]},
            "spacing": {
                "spacingSizes": [
                    {"name": "Tiny", "size": "10px", "slug": "20"},
                    {"name": "X-Small", "size": "20px", "slug": "30"},
                    {"name": "Small", "size": "30px", "slug": "40"},
                    {"name": "Regular", "size": "clamp(30px, 5vw, 50px)", "slug": "50"},
                    {"name": "Large", "size": "clamp(40px, 7vw, 70px)", "slug": "60"},
                ],
                "units": ["%", "px", "em", "rem"],
            },
            "typography": {
                "fontFamilies": font_families(spec),
                "fontSizes": [
                    {"name": "Small", "size": "0.875rem", "slug": "small"},
                    {"name": "Medium", "size": "1rem", "slug": "medium"},
                    {"fluid": {"max": "1.375rem", "min": "1.125rem"},
                     "name": "Large", "size": "1.25rem", "slug": "large"},
                    {"fluid": {"max": "2rem", "min": "1.375rem"},
                     "name": "X-Large", "size": "1.625rem", "slug": "x-large"},
                    {"fluid": {"max": "2.75rem", "min": "1.75rem"},
                     "name": "XX-Large", "size": "2.25rem", "slug": "xx-large"},
                    {"fluid": {"max": "3.5rem", "min": "2.25rem"},
                     "name": "Display", "size": "3rem", "slug": "display"},
                ],
            },
        },
        "styles": {
            "blocks": {
                "core/post-title": {"typography": {
                    "fontSize": "var:preset|font-size|xx-large", "lineHeight": "1.15"}},
                "core/quote": {"color": {"text": "var:preset|color|secondary"}},
            },
            "color": {"background": "var:preset|color|base",
                      "text": "var:preset|color|contrast"},
            "elements": {
                "button": {"color": {"background": "var:preset|color|primary",
                                     "text": "var:preset|color|base"},
                           "typography": {"fontSize": "var:preset|font-size|medium"}},
                "heading": {"typography": {
                    "fontFamily": "var:preset|font-family|serif", "lineHeight": "1.2"}},
                "link": {"color": {"text": "var:preset|color|accent"}},
            },
            "spacing": {"blockGap": "var:preset|spacing|40"},
            "typography": {"fontFamily": "var:preset|font-family|base",
                           "fontSize": "var:preset|font-size|medium",
                           "lineHeight": "1.7"},
        },
        "customTemplates": [],
        "templateParts": [{"area": "header", "name": "header", "title": "Header"},
                          {"area": "footer", "name": "footer", "title": "Footer"}],
        "wordless": {
            "regions": regions_for(spec),
            "layouts": layouts_for(spec),
            "customizer": customizer_schema(spec),
            "suites": suites_for(spec),
        },
    }


def update_theme_json(slug, spec):
    """Add the v3 theme-pack surface to an existing theme.json, keeping
    its palette, styles and existing layouts (plus the plugin ones)."""
    path = THEMES / slug / "theme.json"
    data = json.loads(path.read_text())
    wl = data.setdefault("wordless", {})
    wl["regions"] = regions_for(spec)
    # Keep the theme's own layouts, but add archive to the home layout
    # and add the four plugin-kind layouts when missing.
    have = {lay["slug"] for lay in wl.get("layouts", [])}
    for lay in wl.get("layouts", []):
        if lay["slug"] == spec["home_slug"] and "archive" not in lay["kinds"]:
            lay["kinds"] = sorted(set(lay["kinds"]) | {"archive"})
    for lay in layouts_for(spec):
        if lay["slug"] in ("product", "course", "exam", "profile") and lay["slug"] not in have:
            wl.setdefault("layouts", []).append(lay)
    wl["customizer"] = customizer_schema(spec)
    wl["suites"] = suites_for(spec)
    data["settings"].setdefault("custom", {}).update(custom_defaults(spec))
    return data


# ---------------------------------------------------------------- templates

def header_part():
    return """<!-- wp:group {"tagName":"header","className":"site-header","layout":{"type":"constrained"}} -->
<header class="wp-block-group site-header">
<!-- wp:site-title /-->
<!-- wp:site-tagline /-->
<!-- wp:navigation /-->
<div class="wl-header-search" data-wl-widget-area="header-search">
<!-- wp:search /-->
</div>
</header>
<!-- /wp:group -->
"""


def footer_part():
    return """<!-- wp:group {"tagName":"footer","className":"site-footer","layout":{"type":"constrained"}} -->
<footer class="wp-block-group site-footer">
<div class="wl-footer-columns" data-wl-widget-area="footer">
<div class="wl-footer-col" data-wl-widget-area="footer-menu">
<!-- wp:navigation {"location":"footer"} /-->
</div>
<div class="wl-footer-col" data-wl-widget-area="footer-about">
<!-- wp:site-title /-->
<!-- wp:site-tagline /-->
</div>
<div class="wl-footer-col" data-wl-widget-area="footer-copyright">
<!-- wp:paragraph -->
<p>Powered by <a href="/admin">Wordless</a></p>
<!-- /wp:paragraph -->
</div>
</div>
</footer>
<!-- /wp:group -->
"""


def page_shell(main_inner, main_class=""):
    cls = f' class="wp-block-group {main_class}"' if main_class else ' class="wp-block-group"'
    return ("<!-- wp:template-part {\"slug\":\"header\"} /-->\n\n"
            "<!-- wp:group {\"tagName\":\"main\",\"layout\":{\"type\":\"constrained\"}} -->\n"
            f"<main{cls}>\n{main_inner}\n</main>\n<!-- /wp:group -->\n\n"
            "<!-- wp:template-part {\"slug\":\"footer\"} /-->\n")


def query_loop():
    return ("<!-- wp:query -->\n<!-- wp:post-template -->\n"
            "<!-- wp:post-title {\"level\":2,\"isLink\":true} /-->\n"
            "<!-- wp:post-date /-->\n<!-- wp:post-excerpt /-->\n"
            "<!-- /wp:post-template -->\n<!-- wp:query-pagination /-->\n<!-- /wp:query -->")


def intro_section(cls, heading, text, link_href, link_text):
    return (f"<!-- wp:group {{\"className\":\"{cls}\",\"layout\":{{\"type\":\"constrained\"}}}} -->\n"
            f"<div class=\"wp-block-group {cls}\"><!-- wp:heading {{\"level\":2}} -->\n"
            f"<h2>{heading}</h2>\n<!-- /wp:heading -->\n<!-- wp:paragraph -->\n"
            f"<p>{text}</p>\n<!-- /wp:paragraph -->\n<!-- wp:paragraph -->\n"
            f"<p><a href=\"{link_href}\">{link_text}</a></p>\n<!-- /wp:paragraph --></div>\n"
            "<!-- /wp:group -->\n")


def core_templates(slug, spec):
    """The 7 core templates. Home/single carry the theme's character;
    the rest share the established shape."""
    home_intro = {
        "journal": intro_section(
            "journal-lead", "Latest stories",
            "Reporting and notes from the site — the newest stories first, the lead story given the full width.",
            "/", "All stories"),
        "portfolio": intro_section(
            "portfolio-intro", "Selected work",
            "Projects, in the order they were finished — newest first. Open one to see how it was made.",
            "/", "All work"),
        "blank-canvas": "",
    }[slug]
    home_main_cls = {"journal": "wl-journal-home", "portfolio": "wl-work-grid",
                     "blank-canvas": ""}[slug]
    single_cls = {"journal": "wl-journal-single", "portfolio": "wl-portfolio-single",
                  "blank-canvas": ""}[slug]
    home = ("<!-- wp:template-part {\"slug\":\"header\"} /-->\n\n"
            + (home_intro + "\n" if home_intro else "")
            + "<!-- wp:group {\"tagName\":\"main\",\"layout\":{\"type\":\"constrained\"}} -->\n"
            + (f"<main class=\"wp-block-group {home_main_cls}\">\n" if home_main_cls
               else "<main class=\"wp-block-group\">\n")
            + query_loop() + "\n</main>\n<!-- /wp:group -->\n\n"
            "<!-- wp:template-part {\"slug\":\"footer\"} /-->\n")
    single = page_shell(
        "<!-- wp:post-title {\"level\":1} /-->\n"
        "<!-- wp:post-date /-->\n"
        "<!-- wp:post-content /-->\n"
        "<!-- wp:post-terms {\"term\":\"category\"} /-->\n"
        "<!-- wp:post-terms {\"term\":\"post_tag\",\"separator\":\"  \"} /-->\n"
        "<div class=\"wl-after-content\" data-wl-widget-area=\"after-content\">\n"
        "<!-- wp:paragraph -->\n<p><a href=\"/\">More from this site</a></p>\n<!-- /wp:paragraph -->\n</div>",
        single_cls)
    page = page_shell("<!-- wp:post-title {\"level\":1} /-->\n<!-- wp:post-content /-->")
    archive = page_shell("<!-- wp:query-title {\"type\":\"archive\"} /-->\n" + query_loop())
    search = page_shell("<!-- wp:search /-->\n<!-- wp:query-title {\"type\":\"search\"} /-->\n" + query_loop())
    not_found = page_shell(
        "<!-- wp:heading {\"level\":1} -->\n<h1>Page not found</h1>\n<!-- /wp:heading -->\n"
        "<!-- wp:paragraph -->\n<p>The page you asked for does not exist. Try a search, or go back home.</p>\n"
        "<!-- /wp:paragraph -->\n<!-- wp:search /-->")
    index = page_shell(query_loop())
    return {"home.html": home, "single.html": single, "page.html": page,
            "archive.html": archive, "search.html": search,
            "404.html": not_found, "index.html": index}


# Plugin templates: one shape per kind. The plugin renders its data as
# the post (title + content); the template adds the theme's chrome,
# the after-content widget area, and the way back. The comment states
# the data contract so a theme author can see what the content holds.
PLUGIN_NOTES = {
    "product": "Market plugin (contract 03 SS3.2). The product renders as the post: title = product name; content = description, price (\"From ...\" for a variable product, the parent's minimum variation price), stock note, variation selectors and the add-to-cart form. The cart and checkout are separate pages (/shop/cart, /shop/checkout), not part of this template.",
    "course": "Edu plugin (contract 03 SS3.2). The course renders as the post: title = course name; content = description, lessons and enrolment. The timed-exam UI lives in exam.html.",
    "exam": "Edu plugin (contract 03 SS3.2). The exam renders as the post: title = exam name; content = the timed-exam UI. Answer each question, then submit before the timer runs out; work is saved as you go.",
    "profile": "Socio plugin (contract 03 SS3.2). A member profile renders as the post: title = the member's display name; content = bio, then the member's visible activity feed. Visibility is enforced by the plugin, never by the template: private profiles are invisible to strangers, friends-only profiles to non-friends, and a block in either direction hides both users everywhere.",
    "membership": "Membership plugin (contract 03 SS3.2). The plans page renders as the post: title = the page title; content = the plans and the member's current subscription.",
    "newsletter": "Newsletter plugin (contract 03 SS3.2). The subscribe page renders as the post: title = the page title; content = the subscribe form.",
    "form": "Forms plugin (contract 03 SS3.2). A public form renders as the post: title = the form name; content = the form fields and submit button.",
    "event": "Events plugin (contract 03 SS3.2). An event renders as the post: title = the event name; content = date, venue and the booking form.",
}
PLUGIN_BACK = {
    "product": ('<p><a href="/shop">Back to the shop</a> &middot; <a href="/shop/cart">View your cart</a></p>'),
    "course": ('<p><a href="/school">Back to the school portal</a></p>'),
    "exam": ('<p><a href="/school">Back to the school portal</a></p>'),
    "profile": ('<p><a href="/members">Back to members</a> &middot; <a href="/activity">Activity feed</a></p>'),
    "membership": ('<p><a href="/">Back home</a></p>'),
    "newsletter": ('<p><a href="/">Back home</a></p>'),
    "form": ('<p><a href="/">Back home</a></p>'),
    "event": ('<p><a href="/events">All events</a> &middot; <a href="/">Back home</a></p>'),
}
PLUGIN_EXTRA = {
    "exam": ("<!-- wp:paragraph -->\n"
             "<p class=\"wl-exam-timer\">Time remaining: see the exam timer above the questions.</p>\n"
             "<!-- /wp:paragraph -->\n"
             "<!-- wp:paragraph -->\n"
             "<p>Answer each question, then submit before the timer runs out. Your work is saved as you go, and your score appears as soon as you submit.</p>\n"
             "<!-- /wp:paragraph -->\n"),
}


def plugin_template(kind, slug):
    note = PLUGIN_NOTES[kind]
    extra = PLUGIN_EXTRA.get(kind, "")
    body = (f"<!--\n  {note}\n-->\n"
            "<!-- wp:template-part {\"slug\":\"header\"} /-->\n\n"
            "<!-- wp:group {\"tagName\":\"main\",\"layout\":{\"type\":\"constrained\"}} -->\n"
            f"<main class=\"wp-block-group wl-{kind}\">\n"
            "<!-- wp:post-title {\"level\":1} /-->\n"
            + extra +
            "<!-- wp:post-content /-->\n"
            "<div class=\"wl-after-content\" data-wl-widget-area=\"after-content\">\n"
            "<!-- wp:paragraph -->\n"
            f"{PLUGIN_BACK[kind]}\n"
            "<!-- /wp:paragraph -->\n</div>\n"
            "</main>\n<!-- /wp:group -->\n\n"
            "<!-- wp:template-part {\"slug\":\"footer\"} /-->\n")
    return body

# ---------------------------------------------------------------- style.css

# Colours come from preset vars only. No gradients, no glass, no glow,
# one accent family, weights 400/600/700. Spacing uses the customizer
# section-gap var where it is a user choice, preset vars otherwise.
BASE_CSS = """
a {
	text-decoration-thickness: 1px;
	text-underline-offset: 0.14em;
}

a:focus-visible,
button:focus-visible,
input:focus-visible,
textarea:focus-visible {
	outline: 2px solid var(--wp--preset--color--accent);
	outline-offset: 2px;
	border-radius: 4px;
}

::selection {
	background: var(--wp--preset--color--accent);
	color: var(--wp--preset--color--base);
}

/* ---- page rhythm: the section-spacing customizer setting drives the
   space above and below the main content. ---- */
main.wp-block-group {
	padding-top: var(--wp--custom--section-gap, 32px);
	padding-bottom: var(--wp--custom--section-gap, 32px);
}

h1 {
	font-size: clamp(2rem, 5vw, 3rem);
	line-height: 1.15;
	letter-spacing: -0.02em;
}

h2 {
	font-size: clamp(1.5rem, 3.5vw, 2rem);
	line-height: 1.25;
	letter-spacing: -0.015em;
}

.wp-block-post-content {
	line-height: 1.7;
}

.wp-block-post-content > p {
	margin-bottom: 1.25rem;
}

/* ---- header: flat, opaque. The header_layout customizer setting
   picks the direction (row) and alignment (flex-start / center);
   the show-search / show-tagline settings hide their element. ---- */
.site-header {
	display: flex;
	flex-direction: var(--wp--custom--header-direction, row);
	align-items: var(--wp--custom--header-align, flex-start);
	flex-wrap: wrap;
	gap: 0.375rem 1.5rem;
	background: var(--wp--preset--color--base);
	border-bottom: 1px solid var(--wp--preset--color--muted);
	padding: 1rem 1.5rem;
}

.site-header .wp-block-site-title {
	margin: 0;
	font-size: 1.375rem;
	font-weight: 700;
	letter-spacing: -0.01em;
}

.site-header .wp-block-site-title a {
	color: inherit;
	text-decoration: none;
}

.site-header .wp-block-site-tagline {
	display: var(--wp--custom--show-tagline, block);
	margin: 0.125rem 0 0;
	color: var(--wp--preset--color--secondary);
	font-size: 0.875rem;
}

.wl-header-search {
	display: var(--wp--custom--show-search, block);
}

.wl-header-search .wp-block-search input {
	padding: 0.5rem 0.75rem;
	border: 1px solid var(--wp--preset--color--muted);
	border-radius: 8px;
	font: inherit;
}

.site-header .wp-block-navigation ul {
	list-style: none;
	margin: 0.75rem 0 0;
	padding: 0;
	display: flex;
	gap: 0.375rem;
	flex-wrap: wrap;
}

.site-header .wp-block-navigation li a {
	display: inline-block;
	padding: 0.375rem 0.75rem;
	border-radius: 999px;
	color: var(--wp--preset--color--contrast);
	text-decoration: none;
	font-size: 0.9375rem;
	font-weight: 600;
}

.site-header .wp-block-navigation li a:hover {
	background: var(--wp--preset--color--surface);
	text-decoration: none;
}

/* ---- footer: a column grid. footer_columns picks the column count
   on desktop; one column on phones. ---- */
.site-footer {
	border-top: 1px solid var(--wp--preset--color--muted);
	padding: 2.5rem 1.5rem;
	color: var(--wp--preset--color--secondary);
	font-size: 0.875rem;
}

.wl-footer-columns {
	display: grid;
	grid-template-columns: repeat(var(--wp--custom--footer-columns, 3), 1fr);
	gap: 1.5rem;
}

.wl-footer-col .wp-block-site-title {
	font-size: 1rem;
	font-weight: 700;
	color: var(--wp--preset--color--contrast);
}

.site-footer .wp-block-navigation ul {
	list-style: none;
	margin: 0;
	padding: 0;
	display: flex;
	gap: 0.375rem;
	flex-wrap: wrap;
}

.site-footer .wp-block-navigation a {
	color: var(--wp--preset--color--secondary);
	text-decoration: none;
	font-weight: 600;
	padding: 0.375rem 0.75rem;
}

/* ---- post titles + content ---- */
.wp-block-post-title {
	letter-spacing: -0.02em;
}

.wp-block-post-title a {
	color: inherit;
	text-decoration: none;
}

.wp-block-post-title a:hover {
	color: var(--wp--preset--color--accent);
	text-decoration: none;
}

.wp-block-post-date {
	color: var(--wp--preset--color--secondary);
	font-size: 0.875rem;
}

.wp-block-post-excerpt {
	color: var(--wp--preset--color--secondary);
}

/* ---- query loop: each post is a card ---- */
.post-card {
	padding: 2rem;
	border: 1px solid var(--wp--preset--color--muted);
	border-radius: var(--wp--custom--radius, 12px);
	background: var(--wp--preset--color--base);
	margin-bottom: 1.5rem;
}

.post-card .wp-block-post-title {
	margin: 0 0 0.5rem;
	font-size: clamp(1.375rem, 3vw, 1.75rem);
	line-height: 1.25;
}

.post-card .wp-block-post-date {
	display: block;
	margin-bottom: 0.5rem;
}

.post-card .wp-block-post-excerpt {
	margin: 0;
}

.wp-block-image img {
	border-radius: 12px;
}

.wp-block-quote {
	border-left: 3px solid var(--wp--preset--color--primary);
	background: var(--wp--preset--color--surface);
	border-radius: 0 12px 12px 0;
	padding: 1rem 1.25rem;
}

.wp-block-quote p {
	margin: 0;
}

/* ---- buttons + pagination ---- */
.wp-block-button__link {
	border-radius: 999px;
	padding: 0.625rem 1.25rem;
	font-weight: 600;
}

.pagination {
	margin-top: 2rem;
	display: flex;
	gap: 0.75rem;
	align-items: center;
}

.pagination a {
	display: inline-block;
	padding: 0.5rem 1rem;
	border: 1px solid var(--wp--preset--color--muted);
	border-radius: 999px;
	text-decoration: none;
	font-weight: 600;
	font-size: 0.9375rem;
	background: var(--wp--preset--color--base);
}

.pagination a:hover {
	border-color: var(--wp--preset--color--primary);
	text-decoration: none;
}

/* ---- comments ---- */
.comments {
	margin-top: 3rem;
	border-top: 1px solid var(--wp--preset--color--muted);
	padding-top: 1.5rem;
}

.comments li {
	padding: 1rem 0;
	border-bottom: 1px solid var(--wp--preset--color--surface);
}

.comments .comment-meta {
	color: var(--wp--preset--color--secondary);
	font-size: 0.875rem;
}

form.comment-form label {
	display: block;
	margin: 0.75rem 0 0.375rem;
	font-weight: 600;
}

form.comment-form input,
form.comment-form textarea {
	width: 100%;
	box-sizing: border-box;
	padding: 0.625rem 0.75rem;
	border: 1px solid var(--wp--preset--color--muted);
	border-radius: 8px;
	font: inherit;
}

form.comment-form input:focus,
form.comment-form textarea:focus {
	outline: none;
	border-color: var(--wp--preset--color--primary);
}

form.comment-form button {
	margin-top: 1rem;
	padding: 0.625rem 1.25rem;
	background: var(--wp--preset--color--primary);
	color: var(--wp--preset--color--base);
	border: 0;
	border-radius: 999px;
	font-weight: 600;
	cursor: pointer;
}

/* ---- after-content: share / related / author widget area ---- */
.wl-after-content {
	margin-top: 2.5rem;
	border-top: 1px solid var(--wp--preset--color--muted);
	padding-top: 1.5rem;
}

@media (max-width: 640px) {
	.site-header {
		padding: 0.875rem 1rem;
	}

	main.wp-block-group {
		padding-top: 1.5rem;
		padding-bottom: 2.5rem;
	}

	.post-card {
		padding: 1.25rem;
	}

	.wl-footer-columns {
		grid-template-columns: 1fr;
	}
}

@media (prefers-reduced-motion: reduce) {
	.post-card {
		transition: none;
	}
}
"""

# Menus (v3 07-menu-contract SS7): dropdowns, mega panel, mobile
# drawer. Zero JavaScript: dropdowns open on :hover / :focus-within,
# the mobile drawer is a native <details> bottom sheet.
MENU_CSS = """
/* ---- menus (v3 07-menu-contract SS7): dropdowns, mega panel, mobile drawer ---- */
/* Zero JavaScript: dropdowns open on :hover / :focus-within, the mobile
   drawer is a native <details> bottom sheet. */
.site-header .wp-block-navigation .wl-has-children {
	position: relative;
}

.site-header .wp-block-navigation .wl-submenu {
	display: none;
	position: absolute;
	top: 100%;
	left: 0;
	min-width: 200px;
	margin: 0;
	padding: 0.5rem 0;
	list-style: none;
	background: var(--wp--preset--color--base);
	border: 1px solid var(--wp--preset--color--muted);
	border-radius: 12px;
	box-shadow: 0 4px 12px rgba(17, 24, 39, 0.12);
	z-index: 30;
	flex-direction: column;
	flex-wrap: nowrap;
	gap: 0;
}

.site-header .wp-block-navigation .wl-submenu li a {
	display: block;
	padding: 0.5rem 1rem;
	border-radius: 0;
}

.site-header .wp-block-navigation .wl-submenu .wl-submenu {
	top: 0;
	left: 100%;
}

.site-header .wp-block-navigation .wl-has-children:hover > .wl-submenu,
.site-header .wp-block-navigation .wl-has-children:focus-within > .wl-submenu {
	display: flex;
}

.site-header .wp-block-navigation .wl-mega-panel {
	display: none;
	position: absolute;
	top: 100%;
	left: 0;
	right: 0;
	min-width: 560px;
	padding: 1rem;
	background: var(--wp--preset--color--base);
	border: 1px solid var(--wp--preset--color--muted);
	border-radius: 12px;
	box-shadow: 0 4px 12px rgba(17, 24, 39, 0.12);
	z-index: 30;
}

.site-header .wp-block-navigation .wl-mega:hover > .wl-mega-panel,
.site-header .wp-block-navigation .wl-mega:focus-within > .wl-mega-panel {
	display: block;
}

.wl-mega-columns {
	display: grid;
	grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
	gap: 1rem;
}

.wl-mega-column ul {
	list-style: none;
	margin: 0;
	padding: 0;
	display: flex;
	flex-direction: column;
}

.wl-mega-column li a {
	display: block;
	padding: 0.375rem 0.5rem;
	border-radius: 8px;
	color: var(--wp--preset--color--contrast);
	text-decoration: none;
	font-size: 0.9375rem;
	font-weight: 600;
}

.wl-mega-column li a:hover {
	background: var(--wp--preset--color--surface);
}

.wl-mega-featured {
	display: block;
	margin-top: 1rem;
	padding: 0.75rem 1rem;
	border: 1px solid var(--wp--preset--color--muted);
	border-radius: 12px;
	text-decoration: none;
	color: inherit;
}

.wl-mega-featured-kind {
	display: block;
	font-size: 0.75rem;
	text-transform: uppercase;
	color: var(--wp--preset--color--secondary);
}

.wl-mega-featured-title {
	font-weight: 700;
}

.wl-mobile-nav {
	display: none;
}

@media (max-width: 640px) {
	.site-header .wp-block-navigation {
		display: none;
	}

	.wl-mobile-nav {
		display: block;
		margin-top: 0.75rem;
	}

	.wl-mobile-nav-toggle {
		display: inline-block;
		padding: 0.625rem 1.25rem;
		background: var(--wp--preset--color--primary);
		color: var(--wp--preset--color--base);
		border: 0;
		border-radius: 999px;
		font-weight: 600;
		cursor: pointer;
		list-style: none;
	}

	.wl-mobile-nav-toggle::-webkit-details-marker {
		display: none;
	}

	.wl-mobile-nav[open] .wl-mobile-nav-sheet {
		position: fixed;
		left: 0;
		right: 0;
		bottom: 0;
		max-height: 75vh;
		overflow-y: auto;
		background: var(--wp--preset--color--base);
		border-top: 1px solid var(--wp--preset--color--muted);
		border-radius: 16px 16px 0 0;
		box-shadow: 0 -4px 12px rgba(17, 24, 39, 0.12);
		padding: 1rem 1.5rem 2rem;
		z-index: 40;
	}

	.wl-mobile-nav-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
	}

	.wl-mobile-nav-list a,
	.wl-mobile-submenu summary {
		display: block;
		padding: 0.75rem 0.5rem;
		font-weight: 600;
		cursor: pointer;
		color: var(--wp--preset--color--contrast);
		text-decoration: none;
	}

	.wl-mobile-submenu ul {
		list-style: none;
		margin: 0;
		padding: 0 0 0 1rem;
	}

	.wl-mega-panel {
		position: static;
		min-width: 0;
		box-shadow: none;
		border: 0;
		padding: 0;
	}
}
"""

# Suite variants: how Edu / Market / Socio pages look in this theme.
# Everything is preset vars, so the suite pages follow the theme's
# palette and the customizer's colours.
SUITE_CSS = """
/* ---- suite variants: Edu / Market / Socio pages use the same
   tokens as the blog, so a course, a product and a profile all look
   like they belong to this site. ---- */
.wl-product h1,
.wl-course h1,
.wl-exam h1,
.wl-profile h1,
.wl-membership h1,
.wl-newsletter h1,
.wl-form h1,
.wl-event h1 {
	margin-bottom: 0.5rem;
}

.wl-exam-timer {
	font-size: var(--wp--preset--font-size--x-large);
	font-weight: 700;
	color: var(--wp--preset--color--accent);
}

/* Shop: product grid (home + product lists). */
.product-list {
	list-style: none;
	padding: 0;
	display: grid;
	grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
	gap: 1rem;
}

.product-list li {
	padding: 1.5rem;
	border: 1px solid var(--wp--preset--color--muted);
	border-radius: var(--wp--custom--radius, 12px);
	background: var(--wp--preset--color--base);
}

.product-list h2 {
	margin: 0 0 0.375rem;
	font-size: 1.25rem;
	line-height: 1.3;
}

.product-list h2 a {
	color: inherit;
	text-decoration: none;
}

.product-list h2 a:hover {
	color: var(--wp--preset--color--primary);
	text-decoration: none;
}

.product-list .price {
	font-weight: 700;
	font-size: 1.125rem;
	color: var(--wp--preset--color--accent);
	margin: 0 0 0.5rem;
}

.product-list p {
	margin: 0 0 0.5rem;
}

.product-list p:last-child {
	margin-bottom: 0;
}

/* School: notice board, admissions banner, results checker. */
.wl-notices,
.wl-admissions,
.wl-results {
	border: 1px solid var(--wp--preset--color--muted);
	border-radius: var(--wp--custom--radius, 12px);
	padding: 1.25rem 1.5rem;
	margin-bottom: 1.5rem;
	background: var(--wp--preset--color--surface);
}

.wl-admissions {
	background: var(--wp--preset--color--primary);
	color: var(--wp--preset--color--base);
	border-color: var(--wp--preset--color--primary);
}

.wl-admissions a {
	color: var(--wp--preset--color--base);
}

.wl-notices h2,
.wl-admissions h2,
.wl-results h2 {
	margin-top: 0;
}

/* Community: profile header, feed column, member directory. */
.profile-header {
	border-bottom: 1px solid var(--wp--preset--color--muted);
	padding-bottom: 1rem;
	margin-bottom: 1.5rem;
}

.profile-header h1 {
	margin: 0 0 0.25rem;
}

.profile-header p {
	margin: 0;
	color: var(--wp--preset--color--secondary);
}

.feed-column article {
	padding: 1rem 0;
	border-bottom: 1px solid var(--wp--preset--color--surface);
}

.feed-column article:last-child {
	border-bottom: 0;
}

.feed-column article .meta {
	color: var(--wp--preset--color--secondary);
	font-size: 0.875rem;
}

.member-directory ul.list {
	list-style: none;
	margin: 0;
	padding: 0;
}

.member-directory ul.list li {
	padding: 0.75rem 0;
	border-bottom: 1px solid var(--wp--preset--color--surface);
}

.member-directory ul.list span {
	color: var(--wp--preset--color--secondary);
	font-size: 0.875rem;
}
"""

JOURNAL_EXTRA = """
/* ---- Journal: newspaper front page. The lead story takes the full
   row and a larger headline; the rest sit in two columns beside it.
   Rule lines, not cards, separate stories. ---- */
.journal-lead {
	border-top: 3px solid var(--wp--preset--color--contrast);
	border-bottom: 1px solid var(--wp--preset--color--muted);
	padding: 1.5rem 0;
	margin-bottom: 2rem;
}

.journal-lead h2 {
	font-family: var(--wp--preset--font-family--serif);
	margin: 0 0 0.25rem;
}

.journal-lead p {
	margin: 0;
	color: var(--wp--preset--color--secondary);
}

.wl-journal-home .post-card {
	border: 0;
	border-bottom: 1px solid var(--wp--preset--color--muted);
	border-radius: 0;
	padding: 0 0 1.5rem;
	background: transparent;
}

@media (min-width: 1024px) {
	.wl-journal-home {
		display: grid;
		grid-template-columns: repeat(2, 1fr);
		gap: 0 2rem;
	}

	.wl-journal-home .post-card:first-child {
		grid-column: 1 / -1;
		padding-bottom: 2rem;
	}

	.wl-journal-home .post-card:first-child .wp-block-post-title {
		font-family: var(--wp--preset--font-family--serif);
		font-size: clamp(2rem, 4vw, 2.75rem);
		line-height: 1.1;
	}
}

/* Single story: serif headline, drop cap on the opening paragraph,
   dateline in small caps. */
.wl-journal-single .wp-block-post-title {
	font-family: var(--wp--preset--font-family--serif);
}

.wl-journal-single .wp-block-post-date {
	text-transform: uppercase;
	letter-spacing: 0.08em;
	font-size: 0.75rem;
	font-weight: 600;
}

.wl-journal-single .wp-block-post-content > p:first-of-type::first-letter {
	font-family: var(--wp--preset--font-family--serif);
	font-size: 3.25rem;
	line-height: 0.9;
	float: left;
	padding-right: 0.5rem;
	font-weight: 700;
}
"""

PORTFOLIO_EXTRA = """
/* ---- Portfolio: work first. The home grid is title-led — big
   names, small meta, no card chrome. ---- */
.portfolio-intro {
	padding: 2rem 0 0.5rem;
	border-bottom: 1px solid var(--wp--preset--color--muted);
	margin-bottom: 2rem;
}

.portfolio-intro h2 {
	margin: 0 0 0.25rem;
	font-size: clamp(2rem, 5vw, 3rem);
	letter-spacing: -0.02em;
}

.portfolio-intro p {
	margin: 0;
	color: var(--wp--preset--color--secondary);
}

.wl-work-grid .post-card {
	border: 0;
	border-top: 1px solid var(--wp--preset--color--muted);
	border-radius: 0;
	padding: 1.5rem 0;
	background: transparent;
	margin-bottom: 0;
}

.wl-work-grid .post-card .wp-block-post-title {
	font-size: clamp(1.5rem, 3vw, 2rem);
}

.wl-portfolio-single .wp-block-post-title {
	font-size: clamp(2rem, 5vw, 3rem);
}
"""

BLANK_EXTRA = """
/* ---- Blank Canvas: nothing opinionated. Type, rules and space
   only — the owner adds the character. ---- */
.site-intro {
	padding: 1rem 0;
	border-bottom: 1px solid var(--wp--preset--color--muted);
	margin-bottom: 2rem;
}

.site-intro h2 {
	margin: 0;
}

.site-intro p {
	margin: 0.25rem 0 0;
	color: var(--wp--preset--color--secondary);
}
"""

THEME_CSS_EXTRA = {"journal": JOURNAL_EXTRA, "portfolio": PORTFOLIO_EXTRA,
                   "blank-canvas": BLANK_EXTRA}


def style_header(slug, spec):
    tags = {"journal": "blog, news, magazine, editorial, clean, custom-colors, custom-menu, wide-blocks",
            "portfolio": "portfolio, work, clean, custom-colors, custom-menu, wide-blocks",
            "blank-canvas": "blog, minimal, clean, custom-colors, custom-menu, wide-blocks"}[slug]
    return f"""/*
Theme Name: {spec["name"]}
Theme URI: https://github.com/ola1de/Wordless-CMS
Author: Wordless
Author URI: https://github.com/ola1de/Wordless-CMS
Description: {spec["purpose"]} Built on the Wordless token set; plugin pages use tokens, so Edu, Market and Socio pages look like they belong to the same site.
Requires at least: 3.0
Tested up to: 3.0
Requires PHP: 0
Version: {spec["version"]}
License: MIT
License URI: https://opensource.org/licenses/MIT
Text Domain: {slug}
Tags: {tags}
*/

/*
 * The theme.json-generated stylesheet (CSS custom properties, global
 * styles, per-block styles) is served with this file at /theme.css.
 * These rules are the theme's own hand-written layer on top of it.
 * Brand: see theme.json palette. System fonts only.
 * One stylesheet, cache-busted by hash (see /theme.css?v=),
 * no render-blocking extras; fluid type scale; generous whitespace.
 */
"""


def style_css_new(slug, spec):
    return (style_header(slug, spec) + BASE_CSS + MENU_CSS + SUITE_CSS
            + THEME_CSS_EXTRA[slug])

# ---------------------------------------------------------------- READMEs

def theme_readme(slug, spec):
    lines = [f"# {spec['name']} (`{slug}`)", "",
             spec["purpose"], "",
             "A Wordless v3 block theme (contract `docs/v3/03-theme-contract.md`). "
             "It renders the blog and every suite — Edu, Market and Socio — "
             "on the same tokens, so a course, a product and a profile all "
             "look like they belong to the same site.", "",
             "## Layouts", "",
             "| Layout | Kinds | Template | Width |",
             "|---|---|---|---|"]
    for lay in layouts_for(spec):
        lines.append(f"| {lay['name']} | {', '.join(lay['kinds'])} | "
                     f"`{lay['template']}` | {lay['width']} |")
    lines += ["", "## Widget areas", "",
              "Named areas inside the theme's regions. Fill them from the "
              "Layout editor (Appearance → Themes → Widget areas); the "
              "diagram on the Themes page is generated from these "
              "declarations.", "",
              "| Region | Widget areas |",
              "|---|---|"]
    for name, areas in spec["regions"].items():
        if areas is None:
            lines.append(f"| `{name}` | — (this theme declares no `{name}` region) |")
        else:
            lines.append(f"| `{name}` | {', '.join(f'`{a}`' for a in areas)} |")
    lines += ["", "## Suite variants", "",
              "Each suite renders through this theme's own templates — no "
              "plugin fallback is needed while this theme is active.", "",
              "| Suite | Templates | Widget areas |",
              "|---|---|---|"]
    for suite, data in suites_for(spec).items():
        lines.append(f"| `{suite}` | {', '.join(f'`{t}`' for t in data['templates'])} | "
                     f"{', '.join(f'`{a}`' for a in data['areas'])} |")
    lines += ["", "## Customizer settings", "",
              "Every setting below is editable in Appearance → Themes → "
              "Customizer, with live preview. The mapping to theme.json "
              "settings is the same for every theme in the set.", "",
              "| Setting | Type | Section | Default | Effect |",
              "|---|---|---|---|---|"]
    effects = {
        "accent_color": "Palette `accent`", "primary_color": "Palette `primary`",
        "surface_color": "Palette `surface`", "ink_color": "Palette `contrast`",
        "headline_font": "Font family `serif` (headings)",
        "body_font": "Font family `base` (body)",
        "header_layout": "Header direction + alignment (CSS values)",
        "footer_columns": "Footer grid column count",
        "show_search": "Header search box on/off",
        "show_tagline": "Site tagline on/off",
        "sidebar_position": "Default sidebar side (page choice wins)",
        "content_width": "Reading-column width (`layout.contentSize`)",
        "section_spacing": "Space above/below main content",
    }
    for s in customizer_schema(spec):
        default = s["default"]
        if isinstance(default, bool):
            default = "true" if default else "false"
        lines.append(f"| `{s['key']}` | `{s['type']}` | {s['section']} | "
                     f"`{default}` | {effects[s['key']]} |")
    lines += ["", "## How to extend", "",
              "1. Copy this theme's folder to a new slug and rename the "
              "`Theme Name` / `Text Domain` in `style.css` to match.",
              "2. Change the palette in `theme.json` — every colour, "
              "including the suite pages, follows it.",
              "3. Add a widget area by naming it in `wordless.regions` "
              "and marking the container with "
              "`data-wl-widget-area=\"<name>\"` in the template or part.",
              "4. Add a layout in `wordless.layouts` (header + content + "
              "footer, exactly one `content`); the picker and the live "
              "diagram pick it up with no code change.",
              "5. Keep the contract: no gradients, no glass, no second "
              "accent, weights 400/600/700, one H1 per page.",
              ""]
    return "\n".join(lines)


SET_README = """# Wordless themes

The shipped theme set. Every theme is a complete package — header and
footer styles, page / post / home layouts, widget areas, colour palette,
typography, and suite variants for Edu, Market and Socio — and every
theme is editable from the admin customizer with live preview.

| Theme | Slug | For |
|---|---|---|
| Wordless | `wordless-default` | General blog (the default) |
| Journal | `journal` | Editorial blog / news |
| Campus | `campus` | School (Edu default) |
| Storefront | `storefront` | Shop (Market default) |
| Community | `community` | Social (Socio default) |
| Portfolio | `portfolio` | Portfolio + social |
| Blank Canvas | `blank-canvas` | Minimal starter for a custom look |

## What every theme ships

- The 7 core templates (`home`, `single`, `page`, `archive`, `search`,
  `404`, `index`) and all 8 plugin templates (`product`, `course`,
  `exam`, `profile`, `membership`, `newsletter`, `form`, `event`), so
  a suite page never needs the plugin fallback template while any
  shipped theme is active (contract 03 §3.3).
- Layouts for the core kinds plus `product`, `course`, `exam` and
  `profile` (contract 05 §3).
- Named widget areas in `wordless.regions` (header / footer / sidebar /
  after-content) and per-suite areas in `wordless.suites`:
  `edu` (course, exam), `market` (product), `socio` (profile).
  The Layout editor fills these areas; the Themes page shows them.
- A 12-setting customizer schema (`wordless.customizer`, contract 03
  §5.1) with live preview.

## Customizer mapping

One mapping for the whole set (implemented in Rust as
`wordless-themes::customizer::apply_schema_setting`, mirrored in
`admin/src/lib/themeCustomizer.ts`):

| Setting | Maps to |
|---|---|
| `accent_color`, `primary_color`, `surface_color`, `ink_color` | Palette rows `accent`, `primary`, `surface`, `contrast` |
| `headline_font`, `body_font` | Font families `serif`, `base` |
| `header_layout` (`inline` / `centred` / `stacked`) | `settings.custom` `header-direction` + `header-align`, as CSS values (`row`/`flex-start`, `column`/`center`, `column`/`flex-start`) |
| `footer_columns` (`1`–`4`) | `settings.custom` `footer-columns` (number, used by `repeat(var(--wp--custom--footer-columns, 3), 1fr)`) |
| `show_search`, `show_tagline` | `settings.custom` `show-search` / `show-tagline` (`block` / `none`) |
| `sidebar_position` (`right` / `left` / `none`) | `settings.custom` `sidebar-position`; the worker also reads it as the site-wide default sidebar side for layout resolution — a page's stored `_wl_layout` choice still wins |
| `content_width` (560–880, step 8) | `settings.layout.contentSize` |
| `section_spacing` (16–64, step 4) | `settings.custom` `section-gap` (`"32px"`) |

`settings.custom` values are emitted by the theme.json engine as
`--wp--custom--*` custom properties on `:root`, so the theme's
`style.css` consumes them with `var()`. That is why the select and
boolean settings translate to literal CSS values instead of being
stored as words the CSS cannot use.

## Plugin gating

Themes never query a plugin. Suite templates render the plugin's data
as the post (title + content); when a plugin is inactive its routes,
nav and templates are absent, and the theme ships zero bytes for it
(contract 01 §9). A theme with no template for a plugin kind falls
back to the plugin's own fallback template (03 §3.3) — with this set
that never happens, because every theme ships every plugin template.

## Quality bar

- One accent family per theme; flat opaque colours only — no
  gradients, no glassmorphism, no glow (contract 01 §6).
- Type scale from `theme.json`; weights 400/600/700 only.
- Asymmetric where it earns it (Journal's lead story, Portfolio's
  title-led grid); plain rule lines instead of card grids everywhere.
- Phone-first: one column under 640px, sidebar below content, footer
  in one column, no horizontal overflow at 360px.

## Regenerating

`python3 scripts/gen-theme-pack.py` rebuilds this set from the spec in
that file (theme.json surface, parts, plugin templates, new-theme
files). Hand-written CSS in the existing themes is preserved — the
script only appends the customizer/suite block. Check the diff before
committing, as with any generated file.
"""

# ---------------------------------------------------------------- main

# The slim block appended to the four existing themes: only the rules
# the customizer needs, plus the suite sections the theme lacks.
SLIM_APPEND = """
/* ---- theme pack (v3): customizer settings + suite variants ---- */
/* Header layout / search / tagline follow the customizer settings
   (settings.custom -> --wp--custom--* on :root). */
.site-header {
	display: flex;
	flex-direction: var(--wp--custom--header-direction, row);
	align-items: var(--wp--custom--header-align, flex-start);
	flex-wrap: wrap;
	gap: 0.375rem 1.5rem;
}

.wl-header-search {
	display: var(--wp--custom--show-search, block);
}

.site-header .wp-block-site-tagline {
	display: var(--wp--custom--show-tagline, block);
}

main.wp-block-group {
	padding-top: var(--wp--custom--section-gap, 32px);
	padding-bottom: var(--wp--custom--section-gap, 32px);
}

.wl-footer-columns {
	display: grid;
	grid-template-columns: repeat(var(--wp--custom--footer-columns, 3), 1fr);
	gap: 1.5rem;
}

.wl-after-content {
	margin-top: 2.5rem;
	border-top: 1px solid var(--wp--preset--color--muted);
	padding-top: 1.5rem;
}

@media (max-width: 640px) {
	.wl-footer-columns {
		grid-template-columns: 1fr;
	}
}
"""

# Which suite sections each existing theme already styles, so the
# append does not restyle (and regress) what it already has.
HAVE_SUITE = {
    "wordless-default": {"shop"},
    "campus": {"school"},
    "storefront": {"shop"},
    "community": {"social"},
}


def split_suite_css():
    """Split SUITE_CSS into head / shop / school / social parts."""
    head, rest = SUITE_CSS.split("/* Shop: product grid (home + product lists). */", 1)
    shop, rest = rest.split("/* School: notice board, admissions banner, results checker. */", 1)
    school, social = rest.split("/* Community: profile header, feed column, member directory. */", 1)
    return {"head": head,
            "shop": "/* Shop: product grid (home + product lists). */" + shop,
            "school": "/* School: notice board, admissions banner, results checker. */" + school,
            "social": "/* Community: profile header, feed column, member directory. */" + social}


def bump_style_version(css, version):
    new, n = re.subn(r"^Version: .*$", f"Version: {version}", css,
                     count=1, flags=re.M)
    assert n == 1, "style.css has no Version header"
    return new


def fix_default_css(css):
    """v3 theme pack: the default theme's sticky glass header violates
    the token contract (01 SS6.1: no glassmorphism) — make it flat and
    opaque. The 800 weight violates the 400/600/700 rule.
    Idempotent: a second run finds nothing to fix."""
    if "backdrop-filter" not in css:
        return css
    old_header = """/* ---- header: sticky, translucent, blurred ---- */
.site-header {
	position: sticky;
	top: 0;
	z-index: 20;
	background: rgba(255, 255, 255, 0.88);
	backdrop-filter: blur(10px);"""
    new_header = """/* ---- header: sticky, flat, opaque ---- */
.site-header {
	position: sticky;
	top: 0;
	z-index: 20;
	background: var(--wp--preset--color--base);"""
    assert old_header in css, "default glass header block not found"
    css = css.replace(old_header, new_header)
    assert "backdrop-filter" not in css, "backdrop-filter still present"
    assert css.count("font-weight: 800;") == 1
    css = css.replace("font-weight: 800;", "font-weight: 700;")
    return css


CHECK = "--check" in sys.argv


def write(path, content, changed):
    old = path.read_text() if path.exists() else None
    if old == content:
        return
    changed.append(str(path.relative_to(ROOT)))
    if CHECK:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content)


def main():
    changed = []
    parts = split_suite_css()
    for slug, spec in SPECS.items():
        d = THEMES / slug
        if slug in HAVE_SUITE:
            # One of the four original themes: surgical update — the
            # hand-written CSS and templates stay, the theme-pack
            # surface (customizer, suites, plugin layouts/templates,
            # customizer CSS) is added.
            data = update_theme_json(slug, spec)
            write(d / "theme.json",
                  json.dumps(data, indent=2) + "\n", changed)
            write(d / "parts" / "header.html", header_part(), changed)
            write(d / "parts" / "footer.html", footer_part(), changed)
            for kind in PLUGIN_TEMPLATES:
                p = d / "templates" / f"{kind}.html"
                if not p.exists():
                    write(p, plugin_template(kind, slug), changed)
            css = (d / "style.css").read_text()
            css = bump_style_version(css, spec["version"])
            if slug == "wordless-default":
                css = fix_default_css(css)
            if "theme pack (v3)" not in css:
                css = css.rstrip("\n") + "\n" + SLIM_APPEND
                have = HAVE_SUITE[slug]
                for key in ("head", "shop", "school", "social"):
                    if key not in have:
                        css += parts[key]
                if "wl-submenu" not in css:
                    css += MENU_CSS
            write(d / "style.css", css, changed)
        else:
            write(d / "theme.json",
                  json.dumps(build_theme_json(slug, spec), indent=2) + "\n", changed)
            write(d / "style.css", style_css_new(slug, spec), changed)
            write(d / "parts" / "header.html", header_part(), changed)
            write(d / "parts" / "footer.html", footer_part(), changed)
            for name, content in core_templates(slug, spec).items():
                write(d / "templates" / name, content, changed)
            for kind in PLUGIN_TEMPLATES:
                write(d / "templates" / f"{kind}.html",
                      plugin_template(kind, slug), changed)
        write(d / "README.md", theme_readme(slug, spec), changed)
    write(THEMES / "README.md", SET_README, changed)
    if CHECK:
        print("would change:" if changed else "no changes")
        for c in changed:
            print(" ", c)
    else:
        print(f"{len(changed)} files written/updated:")
        for c in changed:
            print(" ", c)


if __name__ == "__main__":
    main()
