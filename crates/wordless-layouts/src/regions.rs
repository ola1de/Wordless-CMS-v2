//! Undeclared-region flagging (05 §2, §7): no template may invent a
//! region the theme does not declare. The renderer scans the rendered
//! template HTML for region references and flags any that the resolved
//! layout does not declare. Flagged, not silently rendered — the page
//! still renders, but the flag is visible in the HTML and the
//! dashboard.

use crate::model::{Layout, Region};

/// One flagged region reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionFlag {
    /// The region name as written in the template.
    pub region: String,
    /// The template file it was found in.
    pub template: String,
    /// Machine code: `layout_region_undeclared`.
    pub code: &'static str,
}

impl RegionFlag {
    pub fn message(&self, layout_slug: &str) -> String {
        format!(
            "Template \"{}\" references region \"{}\", which layout \"{}\" does not declare.",
            self.template, self.region, layout_slug
        )
    }
}

/// Extract `wp:template-part` slugs from rendered template HTML.
/// Matches `<!-- wp:template-part {"slug":"header"} /-->`.
pub fn template_part_slugs(html: &str) -> Vec<String> {
    let mut slugs = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("wp:template-part") {
        let after = &rest[start..];
        if let Some(slug_pos) = after.find("\"slug\"") {
            let after_slug = &after[slug_pos + 6..];
            let after_slug = after_slug.trim_start_matches([':', ' ', '\t']);
            if let Some(quoted) = after_slug.strip_prefix('"') {
                if let Some(end) = quoted.find('"') {
                    let slug = &quoted[..end];
                    if !slug.is_empty() && !slugs.contains(&slug.to_string()) {
                        slugs.push(slug.to_string());
                    }
                }
            }
        }
        // Move past the end of this comment block (or stop).
        match after.find("-->") {
            Some(end) => rest = &after[end + 3..],
            None => break,
        }
    }
    slugs
}

/// Extract `data-wl-region="…"` attribute values.
pub fn data_region_attrs(html: &str) -> Vec<String> {
    let mut regions = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("data-wl-region") {
        let after = &rest[pos + "data-wl-region".len()..];
        let after = after.trim_start_matches(['=', ' ', '\t']);
        let Some((quote, inner)) = after
            .strip_prefix('"')
            .map(|s| ('"', s))
            .or_else(|| after.strip_prefix('\'').map(|s| ('\'', s)))
        else {
            break;
        };
        match inner.find(quote) {
            Some(end) => {
                let name = &inner[..end];
                if !name.is_empty() && !regions.contains(&name.to_string()) {
                    regions.push(name.to_string());
                }
                rest = &inner[end + 1..];
            }
            None => break,
        }
    }
    regions
}

/// Flag every region reference in `rendered_html` that the resolved
/// layout does not declare. `template` is the template file name for
/// the message. A part slug of `sidebar` counts as `sidebar-right`
/// (the 03 §4 alias); `header`/`footer` parts map to their regions;
/// any other slug is a region name in its own right.
pub fn flag_undeclared_regions(
    rendered_html: &str,
    template: &str,
    layout: &Layout,
) -> Vec<RegionFlag> {
    let mut flags = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for slug in template_part_slugs(rendered_html)
        .into_iter()
        .chain(data_region_attrs(rendered_html))
    {
        if seen.contains(&slug) {
            continue;
        }
        seen.push(slug.clone());
        let declared = match Region::parse(&slug) {
            Some(r) => layout.has_region(r),
            None => false,
        };
        if !declared {
            flags.push(RegionFlag {
                region: slug,
                template: template.to_string(),
                code: "layout_region_undeclared",
            });
        }
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::kernel_default_layouts;

    #[test]
    fn declared_parts_are_not_flagged() {
        let layouts = kernel_default_layouts();
        let layout = layouts.iter().find(|l| l.slug == "single-post").unwrap();
        let html = "<!-- wp:template-part {\"slug\":\"header\"} /-->\n<main>hi</main>\n<!-- wp:template-part {\"slug\":\"footer\"} /-->";
        assert!(flag_undeclared_regions(html, "single.html", layout).is_empty());
    }

    #[test]
    fn undeclared_part_and_data_region_are_flagged_once_each() {
        let layouts = kernel_default_layouts();
        let layout = layouts.iter().find(|l| l.slug == "single-post").unwrap();
        let html = "<!-- wp:template-part {\"slug\":\"promo\"} /-->\n<div data-wl-region=\"promo\"></div>\n<!-- wp:template-part {\"slug\":\"promo\"} /-->";
        let flags = flag_undeclared_regions(html, "single.html", layout);
        assert_eq!(flags.len(), 1);
        assert_eq!(flags[0].region, "promo");
        assert_eq!(flags[0].code, "layout_region_undeclared");
    }

    #[test]
    fn sidebar_alias_counts_as_declared() {
        let layouts = kernel_default_layouts();
        let layout = layouts.iter().find(|l| l.slug == "single-post").unwrap();
        let html = "<!-- wp:template-part {\"slug\":\"sidebar\"} /-->";
        assert!(flag_undeclared_regions(html, "single.html", layout).is_empty());
    }
}
