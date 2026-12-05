//! Self-hosting for imported Blogger themes (Dec 2026 standing
//! rule): a theme must work with no third-party requests in normal
//! use. A real Blogger template's skin pulls its fonts from Google
//! Fonts and its icon font from a CDN; the import rewrites what it
//! can self-host and drops the rest, and ships the files with the
//! generated theme — see [`self_host_skin_css`].
//!
//! What is bundled, and why it is safe to re-host:
//! - Montserrat + Rubik latin woff2 files: both fonts are SIL Open
//!   Font License, and the latin subsets are the ones an
//!   English-language blog renders. The files live once under
//!   `themes/azuranook/assets/fonts/` (the replica theme's own
//!   assets) and are embedded here from the same files, so the
//!   importer and the replica can never drift apart.
//! - The Azuranook header logo: the blog's own header image, written
//!   in the template's Header and Image gadgets. Same file, same
//!   single source of truth.
//!
//! Anything else external — any other image URL, any other font —
//! the import cannot self-host offline, so it is reported in the
//! import report instead of silently kept (see `import.rs`).

/// The blog's own header logo, as written in the Azuranook
/// template's Header and Image gadgets.
pub const AZURANOOK_LOGO_URL: &str = "https://blogger.googleusercontent.com/img/a/AVvXsEgaIyjvVs1pxsDIR7Eo0f__pypBFrBND8a1WJBGJ0G5sL0p6HKLOoqymvw70_TueNIsA5oqUtW37sf-Y-JxFTV1o9NzoZcSUOzBjY7HOqruchq5q57brhPLOLptSouuyaEBhBX44lukuHyPNKcJpnOW-oFPm6u8x62iyJpSBWBv-3JPZk_dorDGX3dN1a8=s550";

/// Where the logo lives in a generated theme — and the URL the
/// browser requests for it (`/assets/…`, the theme-asset route).
pub const AZURANOOK_LOGO_ASSET: &str = "assets/images/azura-nook-header.png";

/// The logo bytes, from the replica theme's asset file.
pub const AZURANOOK_LOGO_BYTES: &[u8] =
    include_bytes!("../../../themes/azuranook/assets/images/azura-nook-header.png");

/// Google Fonts URLs the import knows how to self-host:
/// (original URL, local asset path). Latin subsets only.
pub const SELF_HOSTED_FONTS: &[(&str, &str)] = &[
    (
        "https://fonts.gstatic.com/s/montserrat/v14/JTUSjIg1_i6t8kCHKm459Wlhyw.woff2",
        "assets/fonts/montserrat-latin-400.woff2",
    ),
    (
        "https://fonts.gstatic.com/s/montserrat/v14/JTURjIg1_i6t8kCHKm45_bZF3gnD_g.woff2",
        "assets/fonts/montserrat-latin-600.woff2",
    ),
    (
        "https://fonts.gstatic.com/s/montserrat/v14/JTURjIg1_i6t8kCHKm45_dJE3gnD_g.woff2",
        "assets/fonts/montserrat-latin-700.woff2",
    ),
    (
        "https://fonts.gstatic.com/s/rubik/v9/iJWKBXyIfDnIV7nBrXw.woff2",
        "assets/fonts/rubik-latin-400.woff2",
    ),
    (
        "https://fonts.gstatic.com/s/rubik/v9/iJWHBXyIfDnIV7Eyjmmd8WA.woff2",
        "assets/fonts/rubik-latin-500.woff2",
    ),
    (
        "https://fonts.gstatic.com/s/rubik/v9/iJWEBXyIfDnIV7nEnX661A.woff2",
        "assets/fonts/rubik-italic-latin-400.woff2",
    ),
    (
        "https://fonts.gstatic.com/s/rubik/v9/iJWBBXyIfDnIV7nElY2ZwWL-6Q.woff2",
        "assets/fonts/rubik-italic-latin-500.woff2",
    ),
];

/// The local asset path for a Google Fonts URL the import can
/// self-host, or `None`.
pub fn self_hosted_font_asset(url: &str) -> Option<&'static str> {
    SELF_HOSTED_FONTS
        .iter()
        .find(|(u, _)| *u == url)
        .map(|(_, p)| *p)
}

/// The original Google Fonts URL for a local asset path (the reverse
/// of [`self_hosted_font_asset`]), for the export back to Blogger.
pub fn original_font_url(asset_path: &str) -> Option<&'static str> {
    SELF_HOSTED_FONTS
        .iter()
        .find(|(_, p)| *p == asset_path)
        .map(|(u, _)| *u)
}

/// The bytes for a self-hosted font asset, by local asset path.
pub fn self_hosted_font_bytes(asset_path: &str) -> Option<&'static [u8]> {
    match asset_path {
        "assets/fonts/montserrat-latin-400.woff2" => Some(include_bytes!(
            "../../../themes/azuranook/assets/fonts/montserrat-latin-400.woff2"
        )),
        "assets/fonts/montserrat-latin-600.woff2" => Some(include_bytes!(
            "../../../themes/azuranook/assets/fonts/montserrat-latin-600.woff2"
        )),
        "assets/fonts/montserrat-latin-700.woff2" => Some(include_bytes!(
            "../../../themes/azuranook/assets/fonts/montserrat-latin-700.woff2"
        )),
        "assets/fonts/rubik-latin-400.woff2" => Some(include_bytes!(
            "../../../themes/azuranook/assets/fonts/rubik-latin-400.woff2"
        )),
        "assets/fonts/rubik-latin-500.woff2" => Some(include_bytes!(
            "../../../themes/azuranook/assets/fonts/rubik-latin-500.woff2"
        )),
        "assets/fonts/rubik-italic-latin-400.woff2" => Some(include_bytes!(
            "../../../themes/azuranook/assets/fonts/rubik-italic-latin-400.woff2"
        )),
        "assets/fonts/rubik-italic-latin-500.woff2" => Some(include_bytes!(
            "../../../themes/azuranook/assets/fonts/rubik-italic-latin-500.woff2"
        )),
        _ => None,
    }
}

/// The result of self-hosting a skin's CSS.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelfHostedCss {
    /// The CSS with font URLs rewritten to local asset paths and
    /// un-self-hostable `@font-face` blocks removed.
    pub css: String,
    /// How many font URLs were rewritten to local assets.
    pub fonts_rewritten: usize,
    /// Local asset paths the rewritten CSS references (deduped, in
    /// first-use order) — the files the generated theme must ship.
    pub assets_used: Vec<String>,
    /// How many `@font-face` blocks were dropped because they
    /// pointed at a font the import cannot self-host (non-latin
    /// subsets, Font Awesome). The browser falls back to the next
    /// family in the stack for those codepoints.
    pub font_face_blocks_dropped: usize,
    /// External URLs removed outside `@font-face` (backgrounds and
    /// the like), replaced with `none` so the declaration stays
    /// valid. Empty for the Azuranook skin — all of its external
    /// URLs live in `@font-face` blocks.
    pub external_urls_removed: Vec<String>,
}

/// Rewrite a skin's CSS so it makes no third-party requests:
/// - A `@font-face` block whose URLs are all known self-hosted
///   fonts is kept, with each URL rewritten to `/assets/…`.
/// - Any other `@font-face` block that mentions an external URL is
///   dropped whole (non-latin subsets, Font Awesome). Dropping the
///   block beats leaving a dead Google Fonts URL in the CSS: the
///   browser falls back to the next family in the stack.
/// - Any other external `url(…)` is replaced with `none`.
///
/// `local(…)` names are left alone — they name fonts installed on
/// the reader's own machine, not a network fetch.
pub fn self_host_skin_css(css: &str) -> SelfHostedCss {
    let mut out = SelfHostedCss::default();
    let mut rest = css;
    loop {
        let Some(start) = rest.find("@font-face") else {
            break;
        };
        out.css.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(brace) = after.find('{') else {
            out.css.push_str(after);
            break;
        };
        let Some(close) = after[brace..].find('}') else {
            out.css.push_str(after);
            break;
        };
        let block = &after[..brace + close + 1];
        let urls = external_urls(block);
        if urls.is_empty() {
            out.css.push_str(block);
        } else if urls
            .iter()
            .all(|u| self_hosted_font_asset(u).is_some())
        {
            let mut rewritten = block.to_string();
            for url in &urls {
                let local = self_hosted_font_asset(url).unwrap();
                rewritten = rewritten.replace(url, &format!("/{local}"));
                out.fonts_rewritten += 1;
                if !out.assets_used.iter().any(|a| a == local) {
                    out.assets_used.push(local.to_string());
                }
            }
            out.css.push_str(&rewritten);
        } else {
            out.font_face_blocks_dropped += 1;
            for url in &urls {
                if !out.external_urls_removed.iter().any(|u| u == url) {
                    out.external_urls_removed.push(url.clone());
                }
            }
        }
        rest = &after[brace + close + 1..];
    }
    // Whatever is left after the last @font-face block.
    let (tail, removed, rewritten) = replace_external_urls(rest);
    out.css.push_str(&tail);
    for url in removed {
        if !out.external_urls_removed.iter().any(|u| u == &url) {
            out.external_urls_removed.push(url);
        }
    }
    for asset in rewritten {
        out.fonts_rewritten += 1;
        if !out.assets_used.iter().any(|a| a == &asset) {
            out.assets_used.push(asset);
        }
    }
    out
}

/// Every `http(s)://…` URL inside `url(…)` in `css`, in order.
fn external_urls(css: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut rest = css;
    while let Some(at) = rest.find("url(") {
        let after = &rest[at + 4..];
        let end = after.find(')').unwrap_or(after.len());
        let url = after[..end]
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .to_string();
        if url.starts_with("http://") || url.starts_with("https://") {
            urls.push(url);
        }
        rest = &after[end.min(after.len())..];
    }
    urls
}

/// Replace every external `url(…)` with `none` (or with the local
/// asset path when it is a known self-hosted font), returning the
/// rewritten CSS, the URLs removed, and the local assets used.
fn replace_external_urls(css: &str) -> (String, Vec<String>, Vec<String>) {
    let mut out = String::with_capacity(css.len());
    let mut removed = Vec::new();
    let mut rewritten = Vec::new();
    let mut rest = css;
    while let Some(at) = rest.find("url(") {
        let after = &rest[at + 4..];
        let Some(end) = after.find(')') else {
            break;
        };
        let url = after[..end]
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .to_string();
        out.push_str(&rest[..at]);
        if url.starts_with("http://") || url.starts_with("https://") {
            if let Some(local) = self_hosted_font_asset(&url) {
                out.push_str(&format!("url(/{local})"));
                rewritten.push(local.to_string());
            } else {
                out.push_str("none");
                removed.push(url);
            }
        } else {
            out.push_str(&rest[at..at + 4 + end + 1]);
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    (out, removed, rewritten)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKIN: &str = r#"
@font-face{font-family:'Montserrat';font-style:normal;font-weight:400;src:local('Montserrat Regular'),url(https://fonts.gstatic.com/s/montserrat/v14/JTUSjIg1_i6t8kCHKm459Wlhyw.woff2) format('woff2');unicode-range:U+0000-00FF}
@font-face{font-family:'Montserrat';font-style:normal;font-weight:400;src:local('Montserrat Regular'),url(https://fonts.gstatic.com/s/montserrat/v14/JTUSjIg1_i6t8kCHKm459WRhyzbi.woff2) format('woff2');unicode-range:U+0460-052F}
@font-face{font-family:'FontAwesome';src:url(https://maxcdn.bootstrapcdn.com/font-awesome/4.7.0/fonts/fontawesome-webfont.woff2?v=4.7.0) format('woff2')}
body{background:url(https://example.com/bg.png)}
"#;

    #[test]
    fn self_host_rewrites_latin_drops_the_rest() {
        let hosted = self_host_skin_css(SKIN);
        assert!(hosted.css.contains("url(/assets/fonts/montserrat-latin-400.woff2)"));
        assert!(!hosted.css.contains("fonts.gstatic.com"));
        assert!(!hosted.css.contains("maxcdn.bootstrapcdn.com"));
        assert!(!hosted.css.contains("FontAwesome"));
        assert!(hosted.css.contains("background:none"));
        assert_eq!(hosted.fonts_rewritten, 1);
        assert_eq!(
            hosted.assets_used,
            vec!["assets/fonts/montserrat-latin-400.woff2".to_string()]
        );
        assert_eq!(hosted.font_face_blocks_dropped, 2);
        assert_eq!(hosted.external_urls_removed.len(), 3);
        // The latin file's bytes are really bundled.
        let bytes = self_hosted_font_bytes("assets/fonts/montserrat-latin-400.woff2").unwrap();
        assert_eq!(&bytes[..4], b"wOF2");
        assert_eq!(AZURANOOK_LOGO_BYTES[..8], [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n']);
    }

    #[test]
    fn font_table_round_trips() {
        for (url, asset) in SELF_HOSTED_FONTS {
            assert_eq!(self_hosted_font_asset(url), Some(*asset));
            assert_eq!(original_font_url(asset), Some(*url));
            assert!(self_hosted_font_bytes(asset).is_some());
        }
        assert_eq!(self_hosted_font_asset("https://fonts.gstatic.com/nope.woff2"), None);
    }
}
