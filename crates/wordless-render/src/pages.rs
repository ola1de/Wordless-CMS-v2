//! Public rendering service (P2).
//!
//! Port of v1 `src/modules/render/service.ts` (public pages only —
//! the shop pages in that file belong to the commerce milestone and
//! are NOT ported here; see the report) plus the path resolver from
//! `src/modules/permalinks/service.ts` (`resolvePath`), which the
//! public handler needs.
//!
//! Pages render through the ACTIVE block theme when the coordinator
//! supplies it (`RenderOptions.theme`: files + stylesheet hash from
//! `wordless-themes` `loadActiveTheme`); otherwise the M2 built-in
//! layout renders — still linked to `/theme.css` when a theme is
//! supplied. Any theme-loading failure falls back silently to the
//! M2 layout in v1; here the coordinator decides (it passes
//! `theme: None` when loading failed), so a broken theme never takes
//! the public site down.
//!
//! SEO: v1 `finishPage` computes `buildPageSeo` for every page. That
//! lives in `wordless-seo`, which this crate does not depend on, so
//! the coordinator computes it and passes the result in
//! `RenderOptions.seo`. When absent, the page title/description fall
//! back to the values v1 passes into `buildPageSeo` and no SEO head
//! tags are emitted.
//!
//! Elementor (P3, closed): when a post carries `_elementor_data`
//! postmeta, `render_post_content` renders the Elementor layout
//! *instead of* the block content, falling back to the block
//! renderer only when there is no Elementor data or it renders
//! nothing (v1 rule).

use std::collections::BTreeMap;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wordless_db::row::{row_int, row_text};
use wordless_db::{Db, Param, Row};
use wordless_kernel::converter::ConverterClient;
use wordless_kernel::error::{not_found, WordlessError};
use wordless_kernel::woo_client::WooClient;

use crate::blocks::{escape_html, plain_text_excerpt, render_content};
use crate::document::{is_v3_document, render_document};
use crate::feeds::site_url;
use crate::templates::{
    first_image_in_html, render_mobile_drawer_html, render_nav_flat_html, render_nav_html,
    render_template_file, short_excerpt, themed_document, RenderedTemplate, TemplateContext,
    TemplateFeatured, TemplateKind, TemplateLink, TemplateMega, TemplatePostData, TemplateTerm,
};
// Layouts (Package B, docs/v3/05-layout-contract.md): the layout
// contract as code — resolution, diagram, CSS, region flagging,
// header/footer config.
use wordless_layouts::{
    all_fallback_layouts, flag_undeclared_regions, layout_css, parse_theme_layouts,
    resolve_layout, select_template, shell_classes, undeclared_region_comment,
    HeaderFooterConfig, Layout, MenuLocation, PageLayoutChoice, Region, ResolvedLayout,
    SidebarSide,
};

/// The postmeta key a page's layout choice is stored under (05 §5).
pub const LAYOUT_META_KEY: &str = "_wl_layout";

/// Elementor rendering is implemented (P3, `wordless-elementor` — in
/// the wordless-converter Worker since the 2026-11-20 split).
/// Kept so callers that recorded the gap can find the note.
pub const ELEMENTOR_GAP: &str = "Closed in P3: posts carrying _elementor_data postmeta are rendered from their Elementor layout by wordless-elementor (in the wordless-converter Worker since the 2026-11-20 split), falling back to block content when it renders nothing.";

/// Postmeta key Elementor stores its layout under (v1 `ELEMENTOR_META_KEY`).
pub const ELEMENTOR_META_KEY: &str = "_elementor_data";

/// A rendered public page.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedPage {
    pub status: u16,
    pub html: String,
}

/// One `wp_posts` row, as v1's `Post` (`posts/repo.ts` `rowToPost`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Post {
    pub id: i64,
    pub author_id: i64,
    pub date: String,
    pub date_gmt: String,
    pub content: String,
    pub title: String,
    pub excerpt: String,
    pub status: String,
    pub comment_status: String,
    pub ping_status: String,
    #[serde(default)]
    pub password: String,
    pub slug: String,
    pub modified: String,
    pub modified_gmt: String,
    #[serde(default)]
    pub content_filtered: String,
    pub parent_id: i64,
    #[serde(default)]
    pub guid: String,
    pub menu_order: i64,
    #[serde(rename = "type")]
    pub post_type: String,
    pub mime_type: String,
    pub comment_count: i64,
}

impl Post {
    /// `true` for a `post` row, `false` for pages/attachments/etc.
    pub fn is_post(&self) -> bool {
        self.post_type == "post"
    }
}

pub fn row_to_post(row: &Row) -> Post {
    Post {
        id: row_int(row, "ID"),
        author_id: row_int(row, "post_author"),
        date: row_text(row, "post_date"),
        date_gmt: row_text(row, "post_date_gmt"),
        content: row_text(row, "post_content"),
        title: row_text(row, "post_title"),
        excerpt: row_text(row, "post_excerpt"),
        status: row_text(row, "post_status"),
        comment_status: row_text(row, "comment_status"),
        ping_status: row_text(row, "ping_status"),
        password: row_text(row, "post_password"),
        slug: row_text(row, "post_name"),
        modified: row_text(row, "post_modified"),
        modified_gmt: row_text(row, "post_modified_gmt"),
        content_filtered: row_text(row, "post_content_filtered"),
        parent_id: row_int(row, "post_parent"),
        guid: row_text(row, "guid"),
        menu_order: row_int(row, "menu_order"),
        post_type: row_text(row, "post_type"),
        mime_type: row_text(row, "post_mime_type"),
        comment_count: row_int(row, "comment_count"),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PostListResult {
    pub posts: Vec<Post>,
    pub total: i64,
    pub page: i64,
    pub per_page: i64,
    pub total_pages: i64,
}

/// One term (`wp_terms` + `wp_term_taxonomy`), as v1's `Term`.
#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub id: i64,
    pub term_taxonomy_id: i64,
    pub name: String,
    pub slug: String,
    pub taxonomy: String,
    pub description: String,
    pub parent_id: i64,
    pub count: i64,
}

pub fn row_to_term(row: &Row) -> Term {
    Term {
        id: row_int(row, "term_id"),
        term_taxonomy_id: row_int(row, "term_taxonomy_id"),
        name: row_text(row, "name"),
        slug: row_text(row, "slug"),
        taxonomy: row_text(row, "taxonomy"),
        description: row_text(row, "description"),
        parent_id: row_int(row, "parent"),
        count: row_int(row, "count"),
    }
}

/// One approved comment, threaded (`children` nested).
#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    pub id: i64,
    pub post_id: i64,
    pub author: String,
    pub date: String,
    pub content: String,
    pub parent_id: i64,
    pub children: Vec<Comment>,
}

/// The featured object of a mega-menu panel (contract §6): a live
/// post, product or course, resolved at render time.
#[derive(Debug, Clone, PartialEq)]
pub struct NavFeatured {
    pub title: String,
    pub url: String,
    /// `post` | `product` | `course`.
    pub kind: String,
}

/// A mega-menu panel on a top-level nav item (contract §6). The
/// panel's columns are built from the item's `children`; `featured`
/// is one extra card.
#[derive(Debug, Clone, PartialEq)]
pub struct NavMega {
    pub columns: u8,
    pub featured: Option<NavFeatured>,
}

/// A nav item (v1 `NavItem`: title + url), now a tree: `children`
/// nest to any depth for dropdowns, and a top-level item may carry a
/// mega-menu panel (contract §6). Visibility filtering has already
/// happened by the time a `NavItem` exists — a hidden item (and its
/// subtree) never reaches the renderer.
#[derive(Debug, Clone, PartialEq)]
pub struct NavItem {
    pub title: String,
    pub url: String,
    pub children: Vec<NavItem>,
    pub mega: Option<NavMega>,
}

impl NavItem {
    pub fn leaf(title: &str, url: &str) -> Self {
        Self {
            title: title.to_string(),
            url: url.to_string(),
            children: Vec::new(),
            mega: None,
        }
    }
}

/// Who is viewing a public page (contract §5). The worker builds this
/// from the request session; anonymous is the default.
#[derive(Debug, Clone, Default)]
pub struct Viewer {
    pub logged_in: bool,
    /// Kernel role slug, `None` when signed out.
    pub role: Option<String>,
}

impl Viewer {
    pub fn anonymous() -> Self {
        Self::default()
    }

    pub fn signed_in(role: &str) -> Self {
        Self {
            logged_in: true,
            role: Some(role.to_string()),
        }
    }
}

/// The active theme as loaded by `wordless-themes` (`loadActiveTheme`).
/// The coordinator supplies this; this crate never reads R2.
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeView {
    /// `"block"` or `"classic"`.
    pub kind: String,
    /// Theme files: relative path → content.
    pub files: BTreeMap<String, String>,
    /// Stylesheet hash for the `/theme.css?v=<hash>` link.
    pub stylesheet_hash: String,
}

/// Precomputed page SEO, as returned by `wordless-seo`
/// `build_page_seo`: effective title/description (without the site
/// name suffix) plus the remaining head tags.
#[derive(Debug, Clone, PartialEq)]
pub struct PageSeoHead {
    pub title: String,
    pub description: String,
    pub head_tags: String,
    /// Visible breadcrumb navigation (P10), empty when the page has
    /// no trail beyond Home. `finish_page` places it at the top of
    /// `<main>` on the fallback layout path.
    pub breadcrumbs_html: String,
}

/// Options threaded through public rendering (M5 themes + preview).
#[derive(Clone, Default)]
pub struct RenderOptions {
    /// Active theme (files + stylesheet hash). `None` → M2 layout
    /// with the built-in inline CSS.
    pub theme: Option<ThemeView>,
    /// Precomputed SEO head (from `wordless-seo`). `None` → plain
    /// title/description, no SEO head tags.
    pub seo: Option<PageSeoHead>,
    /// Preview token (kept on the `/theme.css` URL so preview CSS loads).
    pub preview_token: Option<String>,
    /// Split (2026-11-20): the converter Worker client, for Elementor
    /// rendering. `None` → Elementor content falls back to block
    /// content (public pages never 500 on a missing converter).
    pub converter: Option<Rc<dyn ConverterClient>>,
    /// Size remedy (2026-11-20): the WooCommerce Worker client, for
    /// the storefront (variable-product detail, shipping zones).
    /// `None` → the plain add-to-cart form / no shipping-method
    /// selector (public pages never 500 on a missing Woo Worker).
    pub woo_client: Option<Rc<dyn WooClient>>,
    /// Layouts (Package B, docs/v3/05-layout-contract.md §5): the
    /// page's stored `_wl_layout` postmeta value (raw JSON string),
    /// read by the worker in `render_post_page`. `None` → the kind
    /// default layout. An invalid value is ignored at resolve time.
    pub layout_choice: Option<String>,
    /// Theme pack: the active theme's customizer `sidebar_position`
    /// (theme.json `settings.custom.sidebar-position`, or the saved
    /// variation's override). The site-wide default sidebar side:
    /// it applies only when the page has no stored sidebar choice
    /// (a stored choice still wins, 05 §5). `None` → the layout's
    /// own sidebar. Set by the worker from the variation + theme.
    pub theme_sidebar_default: Option<SidebarSide>,
    /// Layouts (§8): the site's header/footer builder config
    /// (`wl_header_footer` option), loaded best-effort by the worker.
    /// `None` → the defaults (primary menu, search on, no buttons).
    pub header_footer: Option<wordless_layouts::HeaderFooterConfig>,
    /// Layouts (05 + 11 §5): the site's editable layout document
    /// (`wl_layout_document` site option), falling back to the
    /// active theme's shipped default (azuranook's `layout.json`).
    /// `None` means no document — widget areas render exactly as
    /// the template leaves them. Loaded best-effort by the worker;
    /// `finish_page` fills the template's `data-wl-widget-area`
    /// divs from it on the themed path.
    pub layout_document: Option<wordless_layouts::LayoutDocument>,
    /// The site id this render is for (multisite). The layout shell
    /// needs it for sidebar content (recent posts + categories).
    /// `0` means unknown — the sidebar renders empty.
    pub site_id: i64,
    /// Absolute base URL derived from the incoming request
    /// (`scheme://host[:port]`, the worker's request origin), e.g.
    /// `https://staging.example.com`. The worker sets this from the
    /// request; the renderer uses it ONLY when the site has no
    /// configured `siteurl` — when the stored value is still the
    /// never-configured `http://localhost:8787` placeholder (see
    /// `resolve_site_url`). A configured `siteurl` always wins over
    /// the request. `None` → no request fallback; an unconfigured
    /// site then renders relative share URLs rather than a localhost
    /// link. Never hardcoded here: the value always comes from the
    /// request the worker actually served.
    pub request_base_url: Option<String>,
    /// Persisted reader theme choice (Azuranook round 2, dark
    /// mode): the `wl-theme` cookie's value, read by the worker
    /// from the request (`theme_dark_from_cookie`). `Some(true)` →
    /// dark, `Some(false)` → light, `None` → no stored choice and
    /// the OS preference applies (via the `prefers-color-scheme`
    /// rule in `dark.css`). The renderer puts it in the first HTML
    /// as `body.Night` + `checked` on the toggle + `wl-theme-set`
    /// on `<html>`, so there is zero flash of the wrong theme and
    /// no JavaScript is involved in the first paint. The cookie
    /// itself is written by `/wl-client.js` when the reader flips
    /// the toggle.
    pub theme_dark: Option<bool>,
    /// Who is viewing the page (contract §5). The worker builds this
    /// from the request session; the default is anonymous. Menu
    /// visibility is evaluated from this, never from browser state.
    pub viewer: Viewer,
    /// Plugin fallback template (contract 03 §3.3 step 2, integration
    /// pass): `(template file name, content)` — e.g. `("product.html",
    /// <the Market fallback>)`. The renderer injects it into the
    /// theme's files only when the theme ships no template of that
    /// name, so precedence is theme template, then plugin fallback,
    /// then the theme's `index.html`. `None` means no fallback is
    /// supplied for this page (core kinds, or a plugin page rendered
    /// outside the block renderer). The worker supplies the content
    /// from `wordless_extensions::first_party_template`; this crate
    /// never reads plugin files itself.
    pub plugin_fallback_template: Option<(String, String)>,
    /// Ads (docs/v3/10-ads-contract.md §3, §5): the request's ad
    /// context (settings + enabled units, already filtered for this
    /// page/post), loaded best-effort by the worker. `None` → no ads
    /// on this page (plugin inactive, or nothing configured). The
    /// renderer only ever emits labelled, reserved-space slots and
    /// one `<meta>` config tag — never a third-party script.
    pub ads: Option<wordless_ads::AdsPageContext>,
}

impl std::fmt::Debug for RenderOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderOptions")
            .field("theme", &self.theme)
            .field("seo", &self.seo)
            .field("preview_token", &self.preview_token)
            .field(
                "converter",
                &self.converter.as_ref().map(|_| "ConverterClient"),
            )
            .field("woo_client", &self.woo_client.as_ref().map(|_| "WooClient"))
            .field("layout_choice", &self.layout_choice)
            .field("theme_sidebar_default", &self.theme_sidebar_default)
            .field("header_footer", &self.header_footer)
            .field("site_id", &self.site_id)
            .field("request_base_url", &self.request_base_url)
            .field("theme_dark", &self.theme_dark)
            .field("viewer", &self.viewer)
            .field(
                "plugin_fallback_template",
                &self
                    .plugin_fallback_template
                    .as_ref()
                    .map(|(name, _)| name.as_str()),
            )
            .field("ads", &self.ads.as_ref().map(|c| c.units.len()))
            .finish()
    }
}

// ------------------------------------------------------------ permalinks

/// Permalink structure (`permalink_structure` option, default `postname`).
pub async fn get_permalink_structure(db: &dyn Db, site_id: i64) -> Result<String, WordlessError> {
    let raw: String = wordless_multisite::get_site_option(db, site_id, "permalink_structure", "postname".to_string())
        .await
        .map_err(WordlessError::from)?;
    match raw.as_str() {
        "plain" | "postname" | "day-name" | "month-name" => Ok(raw),
        _ => Ok("postname".to_string()),
    }
}

fn date_parts(iso: &str) -> (String, String, String) {
    (
        iso.get(0..4).unwrap_or("").to_string(),
        iso.get(5..7).unwrap_or("").to_string(),
        iso.get(8..10).unwrap_or("").to_string(),
    )
}

/// Public URL path for a post or page under the given structure.
/// Port of v1 `postUrl`.
pub fn post_url_with_structure(post: &Post, structure: &str) -> String {
    if post.post_type == "page" {
        return format!("/{}", post.slug);
    }
    if structure == "plain" {
        return format!("/?p={}", post.id);
    }
    let (year, month, day) = date_parts(if post.date.is_empty() {
        &post.date_gmt
    } else {
        &post.date
    });
    if structure == "day-name" {
        return format!("/{year}/{month}/{day}/{}", post.slug);
    }
    if structure == "month-name" {
        return format!("/{year}/{month}/{}", post.slug);
    }
    format!("/{}", post.slug)
}

pub async fn post_url(db: &dyn Db, site_id: i64, post: &Post) -> Result<String, WordlessError> {
    let structure = get_permalink_structure(db, site_id).await?;
    Ok(post_url_with_structure(post, &structure))
}

/// Public URL path for a term. Port of v1 `termUrl`.
pub fn term_url(taxonomy: &str, slug: &str) -> String {
    if taxonomy == "category" {
        format!("/category/{slug}")
    } else if taxonomy == "tag" {
        format!("/tag/{slug}")
    } else {
        format!("/{taxonomy}/{slug}")
    }
}

// ------------------------------------------------------------ post queries

pub async fn get_post_by_id(db: &dyn Db, site_id: i64, id: i64) -> Result<Option<Post>, WordlessError> {
    let row: Option<Row> = db
        .prepare("SELECT * FROM wp_posts WHERE ID = ? AND site_id = ? LIMIT 1")
        .bind(vec![Param::Integer(id), Param::Integer(site_id)])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    Ok(row.as_ref().map(row_to_post))
}

/// Public lookup: trashed posts are never returned by slug (v1 `getPostBySlug`).
pub async fn get_post_by_slug(db: &dyn Db, site_id: i64, slug: &str) -> Result<Option<Post>, WordlessError> {
    let row: Option<Row> = db
        .prepare(
            "SELECT * FROM wp_posts WHERE post_name = ? AND post_type IN ('post', 'page') AND site_id = ? LIMIT 1",
        )
        .bind(vec![Param::Text(slug.to_string()), Param::Integer(site_id)])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    Ok(row
        .as_ref()
        .map(row_to_post)
        .filter(|p| p.status != "trash"))
}

/// Drop repeated post ids, keeping first-seen order (defensive:
/// the queries below should not return duplicates, but a list must
/// never show the same post twice — Azuranook §4).
fn dedupe_posts(posts: &mut Vec<Post>) {
    let mut seen = std::collections::HashSet::new();
    posts.retain(|p| seen.insert(p.id));
}

pub async fn list_posts(
    db: &dyn Db,
    site_id: i64,
    status: &str,
    post_type: &str,
    page: i64,
    per_page: i64,
) -> Result<PostListResult, WordlessError> {
    let page = page.max(1);
    let per_page = per_page.clamp(1, 100);
    let total_row: Option<Row> = db
        .prepare("SELECT COUNT(*) AS total FROM wp_posts WHERE site_id = ? AND post_status = ? AND post_type = ?")
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(status.to_string()),
            Param::Text(post_type.to_string()),
        ])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    let total = total_row.as_ref().map(|r| row_int(r, "total")).unwrap_or(0);
    let total_pages = if total == 0 {
        0
    } else {
        (total + per_page - 1) / per_page
    };
    let rows: Vec<Row> = db
        .prepare(
            "SELECT * FROM wp_posts WHERE site_id = ? AND post_status = ? AND post_type = ? \
             ORDER BY post_date DESC, ID DESC LIMIT ? OFFSET ?",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(status.to_string()),
            Param::Text(post_type.to_string()),
            Param::Integer(per_page),
            Param::Integer((page - 1) * per_page),
        ])
        .all::<Row>()
        .await
        .map_err(WordlessError::from)?;
    let mut posts: Vec<Post> = rows.iter().map(row_to_post).collect();
    dedupe_posts(&mut posts);
    Ok(PostListResult {
        posts,
        total,
        page,
        per_page,
        total_pages,
    })
}

pub async fn list_posts_by_term(
    db: &dyn Db,
    site_id: i64,
    term_taxonomy_id: i64,
    page: i64,
    per_page: i64,
) -> Result<PostListResult, WordlessError> {
    let page = page.max(1);
    let per_page = per_page.clamp(1, 100);
    let total_row: Option<Row> = db
        .prepare(
            "SELECT COUNT(*) AS total FROM wp_posts p JOIN wp_term_relationships tr ON tr.object_id = p.ID \
             WHERE tr.term_taxonomy_id = ? AND p.site_id = ? AND p.post_status = 'publish'",
        )
        .bind(vec![Param::Integer(term_taxonomy_id), Param::Integer(site_id)])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    let total = total_row.as_ref().map(|r| row_int(r, "total")).unwrap_or(0);
    let total_pages = if total == 0 {
        0
    } else {
        (total + per_page - 1) / per_page
    };
    let rows: Vec<Row> = db
        .prepare(
            "SELECT p.* FROM wp_posts p JOIN wp_term_relationships tr ON tr.object_id = p.ID \
             WHERE tr.term_taxonomy_id = ? AND p.site_id = ? AND p.post_status = 'publish' \
             ORDER BY p.post_date DESC, p.ID DESC LIMIT ? OFFSET ?",
        )
        .bind(vec![
            Param::Integer(term_taxonomy_id),
            Param::Integer(site_id),
            Param::Integer(per_page),
            Param::Integer((page - 1) * per_page),
        ])
        .all::<Row>()
        .await
        .map_err(WordlessError::from)?;
    let mut posts: Vec<Post> = rows.iter().map(row_to_post).collect();
    dedupe_posts(&mut posts);
    Ok(PostListResult {
        posts,
        total,
        page,
        per_page,
        total_pages,
    })
}

/// Posts whose `post_date` starts with `prefix` (`YYYY` or `YYYY-MM`).
/// Port of v1 `listPostsByDatePrefix` (post type `post` only).
pub async fn list_posts_by_date_prefix(
    db: &dyn Db,
    site_id: i64,
    prefix: &str,
    limit: i64,
    offset: i64,
) -> Result<Vec<Post>, WordlessError> {
    let rows: Vec<Row> = db
        .prepare(
            "SELECT * FROM wp_posts WHERE site_id = ? AND post_type = 'post' AND post_status = 'publish' AND post_date LIKE ? \
             ORDER BY post_date DESC, ID DESC LIMIT ? OFFSET ?",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(format!("{prefix}%")),
            Param::Integer(limit),
            Param::Integer(offset),
        ])
        .all::<Row>()
        .await
        .map_err(WordlessError::from)?;
    Ok(rows.iter().map(row_to_post).collect())
}

fn escape_like(q: &str) -> String {
    let mut out = String::with_capacity(q.len());
    for c in q.chars() {
        if c == '\\' || c == '%' || c == '_' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Search published posts/pages (Kernel 3: the maintained token
/// index in `wordless-search`, not a LIKE scan of `wp_posts`).
/// Title matches rank first (weight 3), then body (1), then newest.
/// When the index holds no rows for the site yet (pre-0027 content
/// never rebuilt), the legacy LIKE scan runs instead — the search
/// page does not advertise which path ran; the API does
/// (`fallbackUsed` on `/api/search`).
pub async fn search_posts(
    db: &dyn Db,
    site_id: i64,
    query: &str,
    page: i64,
    per_page: i64,
) -> Result<PostListResult, WordlessError> {
    let q = query.trim();
    if q.is_empty() || q.chars().count() > 200 {
        return Err(WordlessError::new(
            "bad_request",
            400,
            "Query parameter \"q\" is required and must be 1–200 characters.",
        ));
    }
    let page = page.max(1);
    let per_page = per_page.clamp(1, 100);
    // Kind-aware fallback decision (mirrors `wordless-cms` `search_posts`):
    // an index that holds only course/product rows (one stale course row
    // on staging, 6 Dec 2026) must not be treated as "indexed" for
    // post/page search, or every query honestly returns 0 hits while the
    // LIKE scan would have found the post. The site-wide count used to
    // decide this — the stale row made it non-zero, so the HTML search
    // page returned 0 results live even though `/api/search` (kind-aware)
    // found the post. See the regression test
    // `search_falls_back_when_index_holds_only_other_kinds`.
    let kinds = [wordless_search::KIND_POST, wordless_search::KIND_PAGE];
    if wordless_search::indexed_count_for_kinds(db, site_id, &kinds).await? > 0 {
        let hits = wordless_search::search(db, site_id, q, Some(&kinds), page, per_page).await?;
        let mut posts = Vec::new();
        for hit in &hits.results {
            if let Some(post) = get_post_by_id(db, site_id, hit.entity_id).await? {
                if post.status == "publish" {
                    posts.push(post);
                }
            }
        }
        return Ok(PostListResult {
            posts,
            total: hits.total,
            page: hits.page,
            per_page: hits.per_page,
            total_pages: hits.total_pages,
        });
    }
    search_posts_like(db, site_id, q, page, per_page).await
}

/// Legacy LIKE search — fallback only, while a site's index is empty
/// (see `search_posts`). Kept verbatim from the v1 port so the
/// fallback behaves exactly as search did before Kernel 3.
async fn search_posts_like(
    db: &dyn Db,
    site_id: i64,
    q: &str,
    page: i64,
    per_page: i64,
) -> Result<PostListResult, WordlessError> {
    let like = format!("%{}%", escape_like(q));
    let where_sql = "WHERE site_id = ? AND post_status = 'publish' AND post_type IN ('post', 'page') \
        AND (post_title LIKE ? ESCAPE '\\' OR post_content LIKE ? ESCAPE '\\')";
    let total_row: Option<Row> = db
        .prepare(&format!(
            "SELECT COUNT(*) AS total FROM wp_posts {where_sql}"
        ))
        .bind(vec![Param::Integer(site_id), Param::Text(like.clone()), Param::Text(like.clone())])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    let total = total_row.as_ref().map(|r| row_int(r, "total")).unwrap_or(0);
    let total_pages = if total == 0 {
        0
    } else {
        (total + per_page - 1) / per_page
    };
    let rows: Vec<Row> = db
        .prepare(&format!(
            "SELECT * FROM wp_posts {where_sql} \
             ORDER BY CASE WHEN post_title LIKE ? ESCAPE '\\' THEN 0 ELSE 1 END, \
             post_date DESC, ID DESC LIMIT ? OFFSET ?"
        ))
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(like.clone()),
            Param::Text(like.clone()),
            Param::Text(like),
            Param::Integer(per_page),
            Param::Integer((page - 1) * per_page),
        ])
        .all::<Row>()
        .await
        .map_err(WordlessError::from)?;
    Ok(PostListResult {
        posts: rows.iter().map(row_to_post).collect(),
        total,
        page,
        per_page,
        total_pages,
    })
}

pub async fn get_term_by_taxonomy_id(db: &dyn Db, site_id: i64, id: i64) -> Result<Option<Term>, WordlessError> {
    let row: Option<Row> = db
        .prepare(
            "SELECT t.term_id, tt.term_taxonomy_id, t.name, t.slug, tt.taxonomy, tt.description, tt.parent, tt.count \
             FROM wp_terms t JOIN wp_term_taxonomy tt ON tt.term_id = t.term_id \
             WHERE tt.term_taxonomy_id = ? AND tt.site_id = ? LIMIT 1",
        )
        .bind(vec![Param::Integer(id), Param::Integer(site_id)])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    Ok(row.as_ref().map(row_to_term))
}

pub async fn get_term_by_slug(
    db: &dyn Db,
    site_id: i64,
    taxonomy: &str,
    slug: &str,
) -> Result<Option<Term>, WordlessError> {
    let row: Option<Row> = db
        .prepare(
            "SELECT t.term_id, tt.term_taxonomy_id, t.name, t.slug, tt.taxonomy, tt.description, tt.parent, tt.count \
             FROM wp_terms t JOIN wp_term_taxonomy tt ON tt.term_id = t.term_id \
             WHERE tt.taxonomy = ? AND t.slug = ? AND tt.site_id = ? LIMIT 1",
        )
        .bind(vec![Param::Text(taxonomy.to_string()), Param::Text(slug.to_string()), Param::Integer(site_id)])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    Ok(row.as_ref().map(row_to_term))
}

/// Terms assigned to a post (v1 `getPostTerms` / `findPostTerms`).
pub async fn get_post_terms(db: &dyn Db, site_id: i64, post_id: i64) -> Result<Vec<Term>, WordlessError> {
    let rows: Vec<Row> = db
        .prepare(
            "SELECT t.term_id, tt.term_taxonomy_id, t.name, t.slug, tt.taxonomy, tt.description, tt.parent, tt.count \
             FROM wp_terms t JOIN wp_term_taxonomy tt ON tt.term_id = t.term_id \
             JOIN wp_term_relationships tr ON tr.term_taxonomy_id = tt.term_taxonomy_id \
             WHERE tr.object_id = ? AND tr.site_id = ? ORDER BY t.name ASC",
        )
        .bind(vec![Param::Integer(post_id), Param::Integer(site_id)])
        .all::<Row>()
        .await
        .map_err(WordlessError::from)?;
    Ok(rows.iter().map(row_to_term).collect())
}

// ------------------------------------------------------------ path resolving

/// What a public path resolves to. Port of v1 `ResolvedPath`
/// (`permalinks/service.ts` `resolvePath`).
#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedPath {
    /// 301 to this target (a redirect target string, e.g. `/new-slug`).
    Redirect(String),
    Home,
    Post(Post),
    Page(Post),
    Term(Term),
    DateArchive {
        year: i64,
        month: Option<i64>,
    },
    NotFound,
}

pub async fn find_redirect_by_path(
    db: &dyn Db,
    site_id: i64,
    path: &str,
) -> Result<Option<String>, WordlessError> {
    let row: Option<Row> = db
        .prepare("SELECT new_path FROM wl_redirects WHERE old_path = ? AND site_id = ? LIMIT 1")
        .bind(vec![Param::Text(path.to_string()), Param::Integer(site_id)])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    Ok(row.map(|r| row_text(&r, "new_path")))
}

pub async fn find_redirect_by_slug(
    db: &dyn Db,
    site_id: i64,
    slug: &str,
) -> Result<Option<String>, WordlessError> {
    let row: Option<Row> = db
        .prepare("SELECT new_path FROM wl_redirects WHERE old_path LIKE ? AND site_id = ? LIMIT 1")
        .bind(vec![Param::Text(format!("%/{slug}")), Param::Integer(site_id)])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    Ok(row.map(|r| row_text(&r, "new_path")))
}

fn normalize_path(raw: &str) -> String {
    // v1: `decodeURIComponent(path.replace(/^\/+|\/+$/g, ""))`.
    let trimmed = raw.trim_matches('/');
    percent_decode(trimmed)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(n) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_digits(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_digit())
}

/// Resolve a public path. Resolution order (v1 `resolvePath`):
/// exact redirect → home → term archive → date archive → dated
/// post/page → plain slug → redirect by trailing slug → not-found.
pub async fn resolve_path(db: &dyn Db, site_id: i64, raw_path: &str) -> Result<ResolvedPath, WordlessError> {
    let path = normalize_path(raw_path);
    if let Some(target) = find_redirect_by_path(db, site_id, &format!("/{path}")).await? {
        return Ok(ResolvedPath::Redirect(target));
    }
    if path.is_empty() {
        return Ok(ResolvedPath::Home);
    }
    let segments: Vec<&str> = path.split('/').collect();
    let first = segments.first().copied().unwrap_or("");
    // Term archives: /category/slug, /tag/slug.
    if (first == "category" || first == "tag") && segments.len() == 2 {
        return match get_term_by_slug(db, site_id, first, segments[1]).await? {
            Some(term) => Ok(ResolvedPath::Term(term)),
            None => Ok(ResolvedPath::NotFound),
        };
    }
    // Blogger label archives: /search/label/<label> — the URL the
    // live Azura Nook blog links its labels to, and the URL the
    // replica's label widgets and post-term fixtures use. Resolves
    // to the category of that (slugified) name when one exists;
    // otherwise not-found, same as an unknown /category/ slug.
    if first == "search"
        && segments.get(1).copied() == Some("label")
        && segments.len() == 3
    {
        let slug = wordless_media::slugify(segments[2]);
        return match get_term_by_slug(db, site_id, "category", &slug).await? {
            Some(term) => Ok(ResolvedPath::Term(term)),
            None => Ok(ResolvedPath::NotFound),
        };
    }
    // Date archives: /YYYY/ and /YYYY/MM/.
    if is_digits(first, 4) && segments.len() <= 2 {
        let year: i64 = first.parse().unwrap_or(0);
        let month = if segments.len() == 2 && is_digits(segments[1], 2) {
            Some(segments[1].parse::<i64>().unwrap_or(0))
        } else {
            None
        };
        if month.map_or(true, |m| (1..=12).contains(&m)) {
            return Ok(ResolvedPath::DateArchive { year, month });
        }
        return Ok(ResolvedPath::NotFound);
    }
    // Dated post: /YYYY/MM/DD/slug or /YYYY/MM/slug.
    let slug = segments.last().copied().unwrap_or("");
    if segments.len() == 3 || segments.len() == 4 {
        let dated = if segments.len() == 4 {
            is_digits(segments[0], 4) && is_digits(segments[1], 2) && is_digits(segments[2], 2)
        } else {
            is_digits(segments[0], 4) && is_digits(segments[1], 2)
        };
        if dated {
            if let Some(post) = get_post_by_slug(db, site_id, slug).await? {
                if post.status == "publish" {
                    let (year, month, day) = date_parts(if post.date.is_empty() {
                        &post.date_gmt
                    } else {
                        &post.date
                    });
                    let matches = if segments.len() == 4 {
                        segments[0] == year && segments[1] == month && segments[2] == day
                    } else {
                        segments[0] == year && segments[1] == month
                    };
                    if matches {
                        return Ok(if post.post_type == "page" {
                            ResolvedPath::Page(post)
                        } else {
                            ResolvedPath::Post(post)
                        });
                    }
                }
            }
            return Ok(ResolvedPath::NotFound);
        }
    }
    // Plain slug: /hello-world (post or page).
    if segments.len() == 1 {
        if let Some(post) = get_post_by_slug(db, site_id, slug).await? {
            if post.status == "publish" {
                return Ok(if post.post_type == "page" {
                    ResolvedPath::Page(post)
                } else {
                    ResolvedPath::Post(post)
                });
            }
        }
        if let Some(target) = find_redirect_by_slug(db, site_id, slug).await? {
            return Ok(ResolvedPath::Redirect(target));
        }
        return Ok(ResolvedPath::NotFound);
    }
    Ok(ResolvedPath::NotFound)
}

/// Resolve `/?p=ID` (plain structure) to a published post or page.
pub async fn resolve_post_by_id(db: &dyn Db, site_id: i64, id: i64) -> Result<Option<Post>, WordlessError> {
    let post = get_post_by_id(db, site_id, id).await?;
    Ok(post.filter(|p| p.status == "publish" && (p.post_type == "post" || p.post_type == "page")))
}

// ------------------------------------------------------------ site / nav

pub(crate) async fn site_info(db: &dyn Db, site_id: i64) -> Result<(String, String), WordlessError> {
    let name: String = wordless_multisite::get_site_option(db, site_id, "blogname", "Wordless".to_string())
        .await
        .map_err(WordlessError::from)?;
    let description: String = wordless_multisite::get_site_option(db, site_id, "blogdescription", String::new())
        .await
        .map_err(WordlessError::from)?;
    Ok((name, description))
}

/// The `siteurl` value that means "never configured": the v1 default
/// `http://localhost:8787` (`feeds::site_url` uses the same default
/// when the option is missing). A stored value equal to it — after
/// trimming trailing slashes — is treated as unset, so a share link
/// never points at localhost just because nobody set the site URL.
pub const UNCONFIGURED_SITE_URL: &str = "http://localhost:8787";

/// Read the persisted reader theme choice from a `Cookie` header
/// value (Azuranook round 2, dark mode). The `wl-theme` cookie is
/// written by `/wl-client.js` when the reader flips the header
/// toggle: `wl-theme=dark` or `wl-theme=light`. Any other value —
/// including a missing cookie or a malformed header — is `None`
/// (no stored choice; the OS preference applies). Pure, so the
/// worker and the tests share it.
pub fn theme_dark_from_cookie(cookie_header: Option<&str>) -> Option<bool> {
    let header = cookie_header?;
    for part in header.split(';') {
        let mut kv = part.trim().splitn(2, '=');
        if kv.next().map(str::trim) != Some("wl-theme") {
            continue;
        }
        return match kv.next().map(str::trim) {
            Some("dark") => Some(true),
            Some("light") => Some(false),
            _ => None,
        };
    }
    None
}

/// Pure half of [`resolve_site_url`]: pick the absolute base URL for
/// share links from the stored `siteurl` and the request's base URL.
/// The stored value wins when it is a real configured URL; when it
/// is empty or still the never-configured localhost placeholder, the
/// request's base URL wins; when neither is available the result is
/// empty and `post_share_html` renders relative share URLs (never a
/// localhost link). No host is ever hardcoded here.
pub fn resolve_site_url_from(stored: &str, request_base_url: Option<&str>) -> String {
    let stored = stored.trim_end_matches('/');
    if !stored.is_empty() && stored != UNCONFIGURED_SITE_URL {
        return stored.to_string();
    }
    match request_base_url {
        Some(base) => base.trim_end_matches('/').to_string(),
        None => String::new(),
    }
}

/// Resolve the absolute base URL for share links / canonicals for
/// one render: the site's configured `siteurl` when set, else the
/// request's base URL from `opts` (the worker fills
/// `request_base_url` from the request origin — one line in the
/// worker's `render_opts`), else empty. A stored `siteurl` that is
/// still the localhost placeholder counts as unset, so on staging
/// the share links point at the staging domain, never localhost.
/// Infallible by design: a failed option read falls back the same
/// way instead of failing the page (the caller already failed
/// earlier if the DB itself is unreachable).
pub(crate) async fn resolve_site_url(db: &dyn Db, site_id: i64, opts: &RenderOptions) -> String {
    match site_url(db, site_id).await {
        Ok(stored) => resolve_site_url_from(&stored, opts.request_base_url.as_deref()),
        Err(_) => resolve_site_url_from("", opts.request_base_url.as_deref()),
    }
}

/// Posts-per-page for public list rendering (clamped 1–100, default 10).
pub async fn get_posts_per_page(db: &dyn Db, site_id: i64) -> Result<i64, WordlessError> {
    let raw: Value = wordless_multisite::get_site_option(db, site_id, "posts_per_page", Value::from(10))
        .await
        .map_err(WordlessError::from)?;
    let n = raw
        .as_i64()
        .unwrap_or_else(|| raw.as_f64().map(|f| f as i64).unwrap_or(10));
    Ok(n.clamp(1, 100))
}

/// The menu assigned to a location, as a tree for this viewer
/// (contract §4, §5, §6).
///
/// Location keys are the contract §4 keys (`header`, `mobile`,
/// `footer`, `sidebar`, plugin `slug:name`); the v2 key `primary`
/// still resolves to `header`. Items the viewer may not see are
/// dropped with their whole subtree, before nesting. Mega-menu
/// configs are resolved to panels (columns from the item's children,
/// featured object resolved live).
/// Slugs of the plugins active on this site (`wl_extension_instances`
/// status = 'active'). `None` when the lookup fails (e.g. the table
/// does not exist yet on a fresh install) — the caller then hides
/// nothing, so a DB problem never strips a menu. Mirrors
/// `wordless_extensions::is_plugin_active` (no row = inactive) without
/// taking the dependency.
async fn active_plugin_slugs(
    db: &dyn Db,
    site_id: i64,
) -> Option<std::collections::HashSet<String>> {
    let rows = db
        .prepare(
            "SELECT slug FROM wl_extension_instances WHERE site_id = ? AND status = 'active'",
        )
        .bind(vec![Param::Integer(site_id)])
        .all::<Row>()
        .await
        .ok()?;
    Some(rows.iter().map(|r| row_text(r, "slug")).collect())
}

pub(crate) async fn nav_items(
    db: &dyn Db,
    site_id: i64,
    location: &str,
    viewer: &Viewer,
) -> Result<Vec<NavItem>, WordlessError> {
    let canonical = wordless_kernel::menu::canonical_location_key(location).into_owned();
    let locations: Value = wordless_multisite::get_site_option(db, site_id, "nav_menu_locations", Value::Object(Default::default()))
        .await
        .map_err(WordlessError::from)?;
    let Some(menu_id) = locations.get(&canonical).and_then(|v| v.as_i64()) else {
        return Ok(Vec::new());
    };
    let term = match get_term_by_taxonomy_id(db, site_id, menu_id).await? {
        Some(t) if t.taxonomy == "nav_menu" => t,
        _ => return Ok(Vec::new()),
    };
    let _ = term;
    let rows: Vec<Row> = db
        .prepare(
            "SELECT p.ID, p.post_title, p.post_parent, p.menu_order FROM wp_posts p \
             JOIN wp_term_relationships tr ON tr.object_id = p.ID \
             WHERE tr.term_taxonomy_id = ? AND p.post_type = 'nav_menu_item' \
             ORDER BY p.menu_order ASC, p.ID ASC",
        )
        .bind(vec![Param::Integer(menu_id)])
        .all::<Row>()
        .await
        .map_err(WordlessError::from)?;
    #[derive(Debug, Clone)]
    struct RawItem {
        id: i64,
        title: String,
        parent_id: i64,
        url: String,
        visibility: wordless_kernel::menu::Visibility,
        mega: Option<wordless_kernel::menu::MegaConfig>,
        /// Plugin slug for `plugin` items (`_menu_item_object`,
        /// contract 07 §2); `None` for every other item type, and
        /// for plugin items that name no plugin (shown, fail-open).
        plugin_slug: Option<String>,
    }
    let mut raw: Vec<RawItem> = Vec::new();
    for row in &rows {
        let id = row_int(row, "ID");
        let meta_rows: Vec<Row> = db
            .prepare("SELECT meta_key, meta_value FROM wp_postmeta WHERE post_id = ?")
            .bind(vec![Param::Integer(id)])
            .all::<Row>()
            .await
            .map_err(WordlessError::from)?;
        let mut meta: std::collections::HashMap<String, String> = Default::default();
        for m in &meta_rows {
            meta.insert(row_text(m, "meta_key"), row_text(m, "meta_value"));
        }
        let item_type = meta
            .get("_menu_item_type")
            .map(|s| s.as_str())
            .unwrap_or("custom");
        let url = nav_item_url(db, site_id, item_type, &meta).await?;
        raw.push(RawItem {
            id,
            title: row_text(row, "post_title"),
            parent_id: row_int(row, "post_parent"),
            url,
            visibility: wordless_kernel::menu::Visibility::parse(
                meta.get(wordless_kernel::menu::VISIBILITY_META_KEY)
                    .map(|s| s.as_str()),
            ),
            mega: wordless_kernel::menu::MegaConfig::parse(
                meta.get(wordless_kernel::menu::MEGA_META_KEY)
                    .map(|s| s.as_str()),
            ),
            plugin_slug: if item_type == "plugin" {
                meta.get("_menu_item_object")
                    .filter(|s| !s.trim().is_empty())
                    .cloned()
            } else {
                None
            },
        });
    }
    // Integration pass (contract 07 §2, as amended): a `plugin` menu
    // item names its plugin in `_menu_item_object`; while that plugin
    // is inactive the item is hidden from the public render (the
    // admin builder still lists it, marked "Plugin inactive").
    // Custom links are user content and are never hidden, whatever
    // they point at — a user-placed /shop link stays visible. The
    // lookup runs once per menu, only when the menu actually has
    // plugin items, and a lookup failure hides nothing (fail-open).
    let active_plugins = if raw.iter().any(|r| r.plugin_slug.is_some()) {
        active_plugin_slugs(db, site_id).await
    } else {
        None
    };
    // Visibility first: drop hidden items before nesting (contract
    // §5). Note the nesting below promotes an item whose parent was
    // dropped to top level (the orphan rule) — a hidden parent does
    // not hide its visible children. Plugin-inactive items drop at
    // the same stage, with the same orphan behaviour.
    let visible: Vec<&RawItem> = raw
        .iter()
        .filter(|r| {
            r.visibility
                .is_visible(viewer.logged_in, viewer.role.as_deref())
                && r.plugin_slug.as_ref().map_or(true, |slug| {
                    active_plugins
                        .as_ref()
                        .map_or(true, |set| set.contains(slug))
                })
        })
        .collect();
    let visible_ids: std::collections::HashSet<i64> = visible.iter().map(|r| r.id).collect();
    // An item whose parent is not among the visible items becomes
    // a root (orphan rule): that covers deleted parents and parents
    // dropped by visibility or by plugin-inactivity alike.
    fn build(
        items: &[&RawItem],
        ids: &std::collections::HashSet<i64>,
        parent_id: i64,
    ) -> Vec<(i64, NavItem, Option<wordless_kernel::menu::MegaConfig>)> {
        items
            .iter()
            .filter(|r| {
                r.parent_id == parent_id
                    || (parent_id == 0 && (r.parent_id == 0 || !ids.contains(&r.parent_id)))
            })
            .map(|r| {
                let children = build(items, ids, r.id);
                (
                    r.id,
                    NavItem {
                        title: r.title.clone(),
                        url: r.url.clone(),
                        children: children.into_iter().map(|(_, c, _)| c).collect(),
                        mega: None,
                    },
                    r.mega.clone(),
                )
            })
            .collect()
    }
    let tree = build(&visible, &visible_ids, 0);
    // Resolve mega panels (top level only, contract §6). The
    // featured object resolves live; a deleted/unpublished object
    // drops the card, never the panel.
    let mut out: Vec<NavItem> = Vec::new();
    for (_, mut item, mega) in tree {
        if let Some(cfg) = mega {
            let featured = match &cfg.featured {
                Some(f) => resolve_nav_featured(db, site_id, &f.kind, f.object_id).await?,
                None => None,
            };
            item.mega = Some(NavMega {
                columns: cfg.columns,
                featured,
            });
        }
        out.push(item);
    }
    Ok(out)
}

/// Resolve one nav item's URL from its postmeta (same rules as the
/// CMS service's `resolve_item_url`, re-implemented here because
/// this crate does not depend on `wordless-cms`).
async fn nav_item_url(
    db: &dyn Db,
    site_id: i64,
    item_type: &str,
    meta: &std::collections::HashMap<String, String>,
) -> Result<String, WordlessError> {
    if item_type == "custom" || item_type == "plugin" {
        return Ok(meta
            .get("_menu_item_url")
            .cloned()
            .unwrap_or_else(|| "#".to_string()));
    }
    let object_id: i64 = meta
        .get("_menu_item_object_id")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if object_id == 0 {
        return Ok("#".to_string());
    }
    if item_type == "post" || item_type == "page" {
        return Ok(match get_post_by_id(db, site_id, object_id).await? {
            Some(post) => post_url(db, site_id, &post).await?,
            None => "#".to_string(),
        });
    }
    if item_type == "term" {
        return Ok(match get_term_by_taxonomy_id(db, site_id, object_id).await? {
            Some(term) => term_url(&term.taxonomy, &term.slug),
            None => "#".to_string(),
        });
    }
    if item_type == "product" {
        let row: Option<Row> = db
            .prepare("SELECT slug, status FROM wl_products WHERE id = ? LIMIT 1")
            .bind(vec![Param::Integer(object_id)])
            .first()
            .await
            .map_err(WordlessError::from)
            .ok()
            .flatten();
        return Ok(match row {
            Some(r) if row_text(&r, "status") == "published" => {
                format!("/shop/{}", row_text(&r, "slug"))
            }
            _ => "#".to_string(),
        });
    }
    if item_type == "course" {
        let row: Option<Row> = db
            .prepare("SELECT slug, status FROM wl_courses WHERE id = ? LIMIT 1")
            .bind(vec![Param::Integer(object_id)])
            .first()
            .await
            .map_err(WordlessError::from)
            .ok()
            .flatten();
        return Ok(match row {
            Some(r) if row_text(&r, "status") == "published" => {
                format!("/school/courses/{}", row_text(&r, "slug"))
            }
            _ => "#".to_string(),
        });
    }
    Ok(meta
        .get("_menu_item_url")
        .cloned()
        .unwrap_or_else(|| "#".to_string()))
}

/// Resolve a mega-menu featured object to its live title + URL
/// (contract §6). `None` when the object is missing or unpublished.
async fn resolve_nav_featured(
    db: &dyn Db,
    site_id: i64,
    kind: &str,
    object_id: i64,
) -> Result<Option<NavFeatured>, WordlessError> {
    match kind {
        "post" => Ok(match get_post_by_id(db, site_id, object_id).await? {
            Some(post) if post.status == "publish" => Some(NavFeatured {
                title: post.title.clone(),
                url: post_url(db, site_id, &post).await?,
                kind: "post".to_string(),
            }),
            _ => None,
        }),
        "product" => {
            let row: Option<Row> = db
                .prepare("SELECT name, slug, status FROM wl_products WHERE id = ? LIMIT 1")
                .bind(vec![Param::Integer(object_id)])
                .first()
                .await
                .map_err(WordlessError::from)
                .ok()
                .flatten();
            Ok(match row {
                Some(r) if row_text(&r, "status") == "published" => Some(NavFeatured {
                    title: row_text(&r, "name"),
                    url: format!("/shop/{}", row_text(&r, "slug")),
                    kind: "product".to_string(),
                }),
                _ => None,
            })
        }
        "course" => {
            let row: Option<Row> = db
                .prepare("SELECT title, slug, status FROM wl_courses WHERE id = ? LIMIT 1")
                .bind(vec![Param::Integer(object_id)])
                .first()
                .await
                .map_err(WordlessError::from)
                .ok()
                .flatten();
            Ok(match row {
                Some(r) if row_text(&r, "status") == "published" => Some(NavFeatured {
                    title: row_text(&r, "title"),
                    url: format!("/school/courses/{}", row_text(&r, "slug")),
                    kind: "course".to_string(),
                }),
                _ => None,
            })
        }
        _ => Ok(None),
    }
}

// ------------------------------------------------------------ rendering bits

/// Human date for a stored ISO date: "August 13, 2024" — the format
/// the live Azura Nook blog shows (and the Blogger `MMM d, yyyy`
/// timestamp label the replica mirrors). The old v1 `formatDate`
/// returned the ISO `YYYY-MM-DD`; every visible date on the site
/// (post lists, bylines, comments) now reads human. Invalid dates
/// still pass through as their first 10 chars.
pub fn format_date(iso: &str) -> String {
    if iso.is_empty() {
        return String::new();
    }
    match parse_iso_date(iso) {
        Some((year, month, day)) => {
            format!("{} {}, {}", MONTH_NAMES[(month - 1) as usize], day, year)
        }
        None => iso.chars().take(10).collect(),
    }
}

const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The `YYYY-MM-DD` head of a stored ISO date (`2024-08-13…`), or
/// `None` when the head is not a plausible calendar date.
pub fn parse_iso_date(iso: &str) -> Option<(i64, u32, u32)> {
    let head: String = iso.chars().take(10).collect();
    let mut parts = head.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || day == 0 || day > 31 {
        return None;
    }
    Some((year, month, day))
}

/// The month name for a 1-based month number (shared with the
/// framebar date slot).
pub fn month_name(month: u32) -> &'static str {
    MONTH_NAMES[(month.max(1).min(12) - 1) as usize]
}

/// `(year, month, day)` for a day count since 1970-01-01 (the
/// inverse of `days_from_civil`; Howard Hinnant's civil-from-days).
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Today's date, human, for the framebar date slot ("Friday,
/// December 5, 2026"). 1970-01-01 was a Thursday, so the weekday is
/// `(days + 4) % 7` with 0 = Sunday.
pub fn today_human() -> String {
    let days = ((wordless_kernel::time::now_ms() / 1000) as i64).div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let weekday = [
        "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday",
    ][((days + 4).rem_euclid(7)) as usize];
    format!("{}, {} {}, {}", weekday, month_name(month), day, year)
}

/// Days from civil (Howard Hinnant's algorithm, as in
/// `current_year` below): the day count for a `(year, month, day)`.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as i64;
    era * 146_097 + doe - 719_468
}

/// Relative age of a stored ISO date against today: "today",
/// "yesterday", "3 days ago", "2 weeks ago", "5 months ago",
/// "2 years ago" — the relative date the live blog shows beside its
/// human dates. Day-granularity; a future date reads "today".
/// Invalid dates read as an empty string.
pub fn format_relative_date(iso: &str) -> String {
    let Some((year, month, day)) = parse_iso_date(iso) else {
        return String::new();
    };
    // Kernel clock: `SystemTime::now()` panics on the Workers wasm
    // target (see `current_year`); `now_ms` is `js_sys::Date` there.
    let today = ((wordless_kernel::time::now_ms() / 1000) as i64).div_euclid(86_400);
    let then = days_from_civil(year, month, day);
    let diff = today - then;
    if diff <= 0 {
        return "today".to_string();
    }
    if diff == 1 {
        return "yesterday".to_string();
    }
    if diff < 7 {
        return format!("{diff} days ago");
    }
    if diff < 30 {
        let weeks = diff / 7;
        return if weeks == 1 {
            "1 week ago".to_string()
        } else {
            format!("{weeks} weeks ago")
        };
    }
    if diff < 365 {
        let months = diff / 30;
        return if months == 1 {
            "1 month ago".to_string()
        } else {
            format!("{months} months ago")
        };
    }
    let years = diff / 365;
    if years == 1 {
        "1 year ago".to_string()
    } else {
        format!("{years} years ago")
    }
}

pub(crate) fn pagination(current: i64, total_pages: i64, base: &str, query: &str) -> String {
    if total_pages <= 1 {
        return String::new();
    }
    let sep = if base.contains('?') { "&" } else { "?" };
    let prev = if current > 1 {
        format!(
            "<a href=\"{}\">&larr; Newer</a>",
            escape_html(&format!("{base}{sep}page={}{query}", current - 1))
        )
    } else {
        "<span></span>".to_string()
    };
    let next = if current < total_pages {
        format!(
            "<a href=\"{}\">Older &rarr;</a>",
            escape_html(&format!("{base}{sep}page={}{query}", current + 1))
        )
    } else {
        "<span></span>".to_string()
    };
    format!("<nav class=\"pagination\" aria-label=\"Pagination\">{prev}{next}</nav>")
}

/// `encodeURIComponent` and the share links moved to `templates.rs`
/// (the `post-share` block needs them there); re-exported so
/// existing callers keep working.
pub use crate::templates::{encode_uri_component, share_links};

/// Analytics snippet: always `None` (2026-12-05 self-hosting rule).
///
/// Page views are counted by the WORDLESS-native Analytics plugin
/// (`wordless-analytics`): server-side, one row per view — path,
/// optional post id, referrer host, day. No cookie, no IP, no
/// user-agent, no third-party script, and no request leaves the
/// site for analytics. The old GA4 / Plausible settings
/// (`wl_integration_analytics`, `{provider: "ga4"|"plausible",
/// measurementId}`) are still stored if an admin set them, but
/// nothing is ever injected from them — a legacy provider can no
/// longer put a Google or Plausible script on a public page.
/// The Analytics toggle still gates this function, so the
/// toggle-off path stays a no-op with no snippet either way.
pub async fn build_analytics_snippet(db: &dyn Db, site_id: i64) -> Result<Option<String>, WordlessError> {
    if !wordless_toggles::analytics_enabled(db, site_id).await {
        return Ok(None);
    }
    Ok(None)
}

/// The rendered ads for one page, from the worker-loaded context in
/// `opts.ads` (docs/v3/10-ads-contract.md §3). `finish_page` reads
/// this once and places each piece: the head meta in both head
/// paths, header/footer/sticky/floating wrapped round the body,
/// sidebar appended to the sidebar, in-feed units injected into the
/// post list. In-content units are injected separately in
/// `render_single` / `render_page`, where the article HTML is at hand.
struct PageAdsHtml {
    head_meta: String,
    header: String,
    sidebar: String,
    footer: String,
    sticky: String,
    floating: String,
    in_feed: Vec<String>,
    in_feed_every: u32,
}

fn page_ads_html(opts: &RenderOptions) -> PageAdsHtml {
    let empty = PageAdsHtml {
        head_meta: String::new(),
        header: String::new(),
        sidebar: String::new(),
        footer: String::new(),
        sticky: String::new(),
        floating: String::new(),
        in_feed: Vec::new(),
        in_feed_every: 5,
    };
    let Some(ctx) = &opts.ads else {
        return empty;
    };
    use wordless_ads::{render as ads_render, Placement};
    let in_feed_units = ctx.units_for(Placement::InFeed);
    PageAdsHtml {
        head_meta: ads_render::head_config_meta(ctx).unwrap_or_default(),
        header: ads_render::render_placement(ctx, Placement::Header),
        sidebar: ads_render::render_placement(ctx, Placement::Sidebar),
        footer: ads_render::render_placement(ctx, Placement::Footer),
        sticky: ads_render::render_placement(ctx, Placement::Sticky),
        floating: ads_render::render_placement(ctx, Placement::Floating),
        in_feed: in_feed_units
            .iter()
            .map(|u| {
                ads_render::render_unit_html(
                    &wordless_ads::render::ResolvedUnit::from(*u),
                    &ctx.settings,
                    ctx.consent,
                )
            })
            .collect(),
        in_feed_every: in_feed_units
            .first()
            .and_then(|u| u.every_n)
            .unwrap_or(ctx.settings.default_in_feed_every),
    }
}

/// Insert in-content ad units into one article's HTML, from the
/// request context. Units take turns after every Nth paragraph (the
/// unit's own `after_paragraphs`, else the site default). No context
/// or no in-content units means the HTML comes back unchanged.
fn inject_in_content_ads(html: &str, opts: &RenderOptions) -> String {
    let Some(ctx) = &opts.ads else {
        return html.to_string();
    };
    use wordless_ads::{render as ads_render, Placement};
    let units = ctx.units_for(Placement::InContent);
    if units.is_empty() {
        return html.to_string();
    }
    let after = units
        .first()
        .and_then(|u| u.after_paragraphs)
        .unwrap_or(ctx.settings.default_in_content_after);
    let rendered: Vec<String> = units
        .iter()
        .map(|u| {
            ads_render::render_unit_html(
                &wordless_ads::render::ResolvedUnit::from(*u),
                &ctx.settings,
                ctx.consent,
            )
        })
        .collect();
    ads_render::inject_in_content(html, &rendered, after)
}

/// `true` when the post carries Elementor data. P3 renders it in
/// [`render_post_content`]; this helper is for callers that only
/// need to know whether Elementor data exists.
pub async fn has_elementor_data(db: &dyn Db, site_id: i64, post_id: i64) -> Result<bool, WordlessError> {
    let row: Option<Row> = db
        .prepare("SELECT meta_value FROM wp_postmeta WHERE post_id = ? AND meta_key = ? AND site_id = ? LIMIT 1")
        .bind(vec![
            Param::Integer(post_id),
            Param::Text(ELEMENTOR_META_KEY.to_string()),
            Param::Integer(site_id),
        ])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    Ok(match row {
        Some(r) => {
            let raw = row_text(&r, "meta_value");
            if raw.trim().is_empty() {
                return Ok(false);
            }
            match serde_json::from_str::<Value>(&raw) {
                Ok(Value::Array(a)) => !a.is_empty(),
                _ => false,
            }
        }
        None => false,
    })
}

/// Render a post's body HTML. Elementor first (P3): when the post
/// carries `_elementor_data` and it renders non-empty HTML, that
/// layout is used instead of the block content; otherwise the normal
/// block renderer runs (v1 rule).
///
/// P1: a v3 document (`04-document-model.md` — stored `post_content`
/// that parses as `{ "version": 3, … }`) renders through the document
/// renderer, with image/gallery media ids resolved to public URLs
/// through the media service. v2 block-comment HTML and classic HTML
/// keep the legacy path, unchanged.
pub async fn render_post_content(
    db: &dyn Db,
    site_id: i64,
    post: &Post,
    converter: Option<&dyn ConverterClient>,
) -> Result<String, WordlessError> {
    let row: Option<Row> = db
        .prepare("SELECT meta_value FROM wp_postmeta WHERE post_id = ? AND meta_key = ? AND site_id = ? LIMIT 1")
        .bind(vec![
            Param::Integer(post.id),
            Param::Text(ELEMENTOR_META_KEY.to_string()),
            Param::Integer(site_id),
        ])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    if let Some(row) = row {
        let raw = row_text(&row, "meta_value");
        if !raw.trim().is_empty() {
            if let Ok(data) = serde_json::from_str::<Value>(&raw) {
                if let Some(converter) = converter {
                    if let Ok(html) = converter.render_elementor(&data).await {
                        if !html.trim().is_empty() {
                            return Ok(html);
                        }
                    }
                }
            }
        }
    }
    if is_v3_document(&post.content) {
        let doc: Value = serde_json::from_str(post.content.trim_start())
            .unwrap_or(Value::Null);
        // Resolve every media id the document references up front (one
        // query each — a document rarely carries many images); the
        // renderer itself stays a pure function over the map.
        let mut urls: std::collections::HashMap<i64, String> = std::collections::HashMap::new();
        if let Some(blocks) = doc.get("blocks").and_then(Value::as_array) {
            let mut ids: Vec<i64> = Vec::new();
            for block in blocks {
                let attrs = block.get("attrs");
                if let Some(id) = attrs.and_then(|a| a.get("mediaId")).and_then(Value::as_i64) {
                    ids.push(id);
                }
                if let Some(list) = attrs.and_then(|a| a.get("mediaIds")).and_then(Value::as_array)
                {
                    ids.extend(list.iter().filter_map(Value::as_i64));
                }
            }
            ids.sort_unstable();
            ids.dedup();
            for id in ids {
                if let Ok(Some(record)) =
                    wordless_media::get_media_record(db, site_id, id).await
                {
                    if !record.url.is_empty() {
                        urls.insert(id, record.url);
                    }
                }
            }
        }
        return Ok(render_document(&doc, &|id| urls.get(&id).cloned()));
    }
    Ok(render_content(&post.content))
}

/// The post author's display name, archive slug and bio, best
/// effort: `wp_users` for the name/nicename, `wp_usermeta`
/// `description` for the bio. Anything missing comes back empty —
/// an author lookup never fails a page render.
async fn get_post_author(db: &dyn Db, author_id: i64) -> (String, String, String) {
    if author_id == 0 {
        return (String::new(), String::new(), String::new());
    }
    let row: Option<Row> = db
        .prepare(
            "SELECT display_name, user_nicename FROM wp_users WHERE ID = ? LIMIT 1",
        )
        .bind(vec![Param::Integer(author_id)])
        .first::<Row>()
        .await
        .ok()
        .flatten();
    let Some(row) = row else {
        return (String::new(), String::new(), String::new());
    };
    let name = row_text(&row, "display_name");
    let nicename = row_text(&row, "user_nicename");
    let url = if nicename.is_empty() {
        String::new()
    } else {
        format!("/author/{nicename}")
    };
    let bio_row: Option<Row> = db
        .prepare(
            "SELECT meta_value FROM wp_usermeta WHERE user_id = ? AND meta_key = 'description' LIMIT 1",
        )
        .bind(vec![Param::Integer(author_id)])
        .first::<Row>()
        .await
        .ok()
        .flatten();
    let bio = bio_row
        .map(|r| row_text(&r, "meta_value"))
        .unwrap_or_default();
    (name, url, bio)
}

/// The published post next to `post` by date: the older one
/// (`newer == false`, `post_date < post.date`, newest of those) or
/// the newer one (`post_date > post.date`, oldest of those).
/// `None` when the post is the first/last of its kind.
async fn adjacent_post(
    db: &dyn Db,
    site_id: i64,
    post: &Post,
    newer: bool,
) -> Result<Option<Post>, WordlessError> {
    let (op, order) = if newer {
        (">", "ASC")
    } else {
        ("<", "DESC")
    };
    let row: Option<Row> = db
        .prepare(&format!(
            "SELECT * FROM wp_posts WHERE site_id = ? AND post_status = 'publish' AND post_type = ? \
             AND post_date {op} ? ORDER BY post_date {order}, ID {order} LIMIT 1"
        ))
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(post.post_type.clone()),
            Param::Text(post.date.clone()),
        ])
        .first::<Row>()
        .await
        .map_err(WordlessError::from)?;
    Ok(row.as_ref().map(row_to_post))
}

async fn to_template_post(
    db: &dyn Db,
    site_id: i64,
    post: &Post,
    include_terms: bool,
    converter: Option<&dyn ConverterClient>,
) -> Result<TemplatePostData, WordlessError> {
    let url = post_url(db, site_id, post).await?;
    let mut terms: Vec<TemplateTerm> = Vec::new();
    if include_terms {
        for term in get_post_terms(db, site_id, post.id).await? {
            let base = if term.taxonomy == "category" {
                "/category".to_string()
            } else if term.taxonomy == "tag" {
                "/tag".to_string()
            } else {
                format!("/{}", term.taxonomy)
            };
            terms.push(TemplateTerm {
                name: term.name,
                url: format!("{base}/{}", term.slug),
                taxonomy: term.taxonomy,
            });
        }
    }
    let content_html = render_post_content(db, site_id, post, converter).await?;
    let (author, author_url, author_bio) = get_post_author(db, post.author_id).await;
    let (featured_image_url, featured_image_alt) =
        featured_image(db, site_id, post.id).await;
    Ok(TemplatePostData {
        title: post.title.clone(),
        date: post.date.clone(),
        excerpt: post.excerpt.clone(),
        reading_minutes: crate::blocks::reading_minutes_from_html(&content_html),
        content_html,
        url,
        comment_count: post.comment_count,
        terms,
        author,
        author_bio,
        author_url,
        modified: post.modified.clone(),
        featured_image_url,
        featured_image_alt,
        related: Vec::new(),
        prev: None,
        next: None,
    })
}

/// A post's featured image: the `_thumbnail_id` postmeta (the
/// WordPress-standard key, written by the CMS create/update paths)
/// resolved through the media service to its public `/media/<key>`
/// URL, plus the attachment's alt text. When no featured image is
/// assigned (or the id is stale, or the attachment is gone), the
/// fallback is the first `<img>` in the post's own content — so a
/// post whose only image lives in its body still shows one in its
/// card, its hero slide and its category section, never a
/// broken-image glyph. `None` only when the post has no image at
/// all. Best-effort: a media lookup failure never fails the page.
pub async fn featured_image(
    db: &dyn Db,
    site_id: i64,
    post_id: i64,
) -> (Option<String>, String) {
    let row: Option<Row> = db
        .prepare(
            "SELECT meta_value FROM wp_postmeta WHERE post_id = ? AND meta_key = '_thumbnail_id' AND site_id = ? LIMIT 1",
        )
        .bind(vec![
            Param::Integer(post_id),
            Param::Integer(site_id),
        ])
        .first::<Row>()
        .await
        .ok()
        .flatten();
    if let Some(row) = row {
        if let Ok(id) = row_text(&row, "meta_value").trim().parse::<i64>() {
            if id >= 1 {
                if let Ok(Some(record)) =
                    wordless_media::get_media_record(db, site_id, id).await
                {
                    if !record.url.is_empty() {
                        return (Some(record.url), record.alt);
                    }
                }
            }
        }
    }
    // Fallback: the first <img> in the post's stored content.
    let content_row: Option<Row> = db
        .prepare("SELECT post_content FROM wp_posts WHERE ID = ? AND site_id = ? LIMIT 1")
        .bind(vec![Param::Integer(post_id), Param::Integer(site_id)])
        .first::<Row>()
        .await
        .ok()
        .flatten();
    match content_row {
        Some(row) => match first_image_in_html(&row_text(&row, "post_content")) {
            Some((src, alt)) => (Some(src), alt),
            None => (None, String::new()),
        },
        None => (None, String::new()),
    }
}

// ------------------------------------------------------------ M2 layout

/// The built-in default theme layout (v1 `src/modules/render/theme.ts`
/// `layout`). Clean semantic HTML + minimal inline CSS. All
/// interpolated text is escaped here; renderers pass raw strings.
// ------------------------------------------------------------ layouts
//
// Layouts (Package B, docs/v3/05-layout-contract.md). Resolution
// never fails: the worst case is the kernel default for the kind, so
// a theme switch can never leave a page unstyled.
//
// NOTE on plugin layouts: the renderer resolves theme + kernel
// layouts here. Plugin layouts (registered at activation, 05 §9)
// are merged by the worker's layouts API for the admin picker; the
// plugin page renderers (P3/P4: shop/school/social) must pass their
// plugin's layouts into `resolve_layout` when they render a plugin
// kind — the resolver's `plugin_layouts` parameter exists for that.

/// Resolve the layout for one page render from the active theme's
/// `theme.json` and the page's stored `_wl_layout` choice.
pub fn resolve_page_layout(opts: &RenderOptions, kind: &str) -> ResolvedLayout {
    let theme_json: Value = opts
        .theme
        .as_ref()
        .and_then(|t| t.files.get("theme.json"))
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null);
    let theme_set = parse_theme_layouts(&theme_json);
    let mut choice: Option<PageLayoutChoice> = opts
        .layout_choice
        .as_deref()
        .and_then(PageLayoutChoice::parse_lenient);
    // Theme pack: the active theme's customizer sidebar_position is
    // the site-wide default sidebar side. It fills in only when the
    // page has no stored sidebar choice — a stored choice still wins
    // (05 §5). A choice with no slug applies its overrides to the
    // kind-default layout, so this reaches every page.
    if let Some(default) = opts.theme_sidebar_default {
        match &mut choice {
            Some(c) if c.sidebar.is_none() => c.sidebar = Some(default),
            None => {
                choice = Some(PageLayoutChoice {
                    layout: None,
                    sidebar: Some(default),
                    width: None,
                })
            }
            _ => {}
        }
    }
    // Integration pass: pass the kernel's per-plugin fallback layouts
    // (05 §9) so a plugin kind (product/course/exam/profile) resolves
    // to its fallback layout — whose template is None — instead of
    // falling through to the kernel-default "page" layout. That last
    // resort carries template "page.html", and select_template lets a
    // layout template win before the kind-default candidates, so
    // without this the plugin-fallback template (contract 03 §3.3
    // step 2) would never be selected on a theme that ships
    // page.html — which is every theme. Theme layouts still win
    // first, and a stored choice still wins first; the fallback
    // layouts only cover plugin kinds, so core kinds resolve exactly
    // as before.
    resolve_layout(
        &theme_set,
        &[],
        &all_fallback_layouts(),
        kind,
        choice.as_ref(),
    )
}

/// The current year, for the footer copyright (03 §4: real site name
/// and year). Civil-date conversion from the Unix clock, no date
/// dependency (Howard Hinnant's algorithm).
pub fn current_year() -> i64 {
    // Platform clock (05 §7): `std::time::SystemTime::now()` PANICS
    // on the Workers wasm target (`std::sys::time::unsupported`) —
    // every page through the layout shell hung live on 2026-12-04
    // while passing `cargo test` natively. Use the kernel clock,
    // which is `js_sys::Date::now()` on wasm32 and SystemTime
    // natively. Howard Hinnant's days-from-civil algorithm, as in
    // `wordless_kernel::time` (whose `civil_from_days` is private).
    let secs = (wordless_kernel::time::now_ms() / 1000) as i64;
    let days = secs.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    era * 400 + yoe
}

/// Sidebar content for the kernel fallback shell (05 §7 step 2):
/// recent posts + categories — real data, never placeholder text.
/// Only called when the resolved layout actually declares a sidebar.
pub(crate) async fn sidebar_html(db: &dyn Db, site_id: i64, viewer: &Viewer) -> String {
    let mut sections: Vec<String> = Vec::new();
    // Menus (07 §4.1): the sidebar location's menu, first, when one
    // is assigned. It renders as a plain vertical list.
    if let Ok(items) = nav_items(db, site_id, "sidebar", viewer).await {
        if !items.is_empty() {
            let links = template_nav(&items);
            sections.push(format!(
                "<section><h2>Menu</h2>{}</section>",
                render_nav_flat_html(&links, "wl-side-nav", "Sidebar")
            ));
        }
    }
    if let Ok(result) = list_posts(db, site_id, "publish", "post", 1, 5).await {
        if !result.posts.is_empty() {
            let items = result
                .posts
                .iter()
                .map(|p| {
                    format!(
                        "<li><a href=\"{}\">{}</a></li>",
                        escape_html(&p.slug),
                        escape_html(if p.title.is_empty() { "(untitled)" } else { &p.title })
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            sections.push(format!(
                "<section><h2>Recent posts</h2><ul>{items}</ul></section>"
            ));
        }
    }
    let cats: Vec<Row> = db
        .prepare(
            "SELECT t.name, t.slug FROM wp_terms t JOIN wp_term_taxonomy tt ON tt.term_id = t.term_id \
             WHERE tt.taxonomy = 'category' AND tt.count > 0 ORDER BY t.name ASC LIMIT 20",
        )
        .all::<Row>()
        .await
        .unwrap_or_default();
    if !cats.is_empty() {
        let items = cats
            .iter()
            .map(|r| {
                format!(
                    "<li><a href=\"/category/{}\">{}</a></li>",
                    escape_html(&row_text(r, "slug")),
                    escape_html(&row_text(r, "name"))
                )
            })
            .collect::<Vec<_>>()
            .join("");
        sections.push(format!(
            "<section><h2>Categories</h2><ul>{items}</ul></section>"
        ));
    }
    sections.join("")
}

/// The layout-aware page shell (05 §7): the kernel fallback shell
/// that renders a resolved layout directly — header (from the
/// header/footer config, §8), optional hero band, the content grid
/// with its sidebar, and the footer with the real site name and year.
/// The layout CSS (§4, phone-first, tokens only) is emitted in
/// `head_extra` by the caller. `hero` is pre-rendered hero HTML (list
/// kinds only — single/page carry their title in the article);
/// `sidebar` is pre-rendered sidebar HTML, or `None` when the layout
/// has no sidebar.
#[allow(clippy::too_many_arguments)]
pub fn layout_page(
    title: &str,
    site_name: &str,
    description: &str,
    nav: &[NavItem],
    body: &str,
    head_extra: Option<&str>,
    stylesheet_href: Option<&str>,
    layout: &Layout,
    header_footer: &HeaderFooterConfig,
    hero: Option<&str>,
    sidebar: Option<&str>,
    mobile_nav: &[NavItem],
    footer_nav: &[NavItem],
) -> String {
    // Menus (07 §7): the header nav renders as a tree (dropdowns +
    // mega panels); the mobile drawer shows the mobile menu, or the
    // header menu when no mobile menu is assigned. The footer shows
    // the footer menu when assigned; otherwise the header menu when
    // the header/footer builder places the menu in the footer
    // (MenuLocation::Secondary), else nothing.
    let nav_links = template_nav(nav);
    let nav_html = if nav.is_empty() || header_footer.menu_location == MenuLocation::None {
        String::new()
    } else if header_footer.menu_location == MenuLocation::Primary {
        format!(
            "{}{}",
            render_nav_html(&nav_links, "wl-nav", "Primary"),
            render_mobile_drawer_html(&template_nav(
                if mobile_nav.is_empty() { nav } else { mobile_nav }
            ))
        )
    } else {
        String::new()
    };
    let footer_nav_html = if !footer_nav.is_empty() {
        render_nav_flat_html(&template_nav(footer_nav), "wl-footer-nav", "Secondary")
    } else if header_footer.menu_location == MenuLocation::Secondary && !nav.is_empty() {
        render_nav_flat_html(&nav_links, "wl-footer-nav", "Secondary")
    } else {
        String::new()
    };
    let style = match stylesheet_href {
        Some(href) => format!(
            "<link rel=\"stylesheet\" href=\"{}\">",
            escape_html(href)
        ),
        None => format!("<style>{DEFAULT_CSS}</style>"),
    };
    let layout_style = format!("<style>{}</style>", layout_css(layout));
    let head = match head_extra {
        Some(extra) if !extra.is_empty() => format!("{extra}\n{layout_style}"),
        _ => layout_style,
    };
    let announcement = match &header_footer.announcement_bar {
        Some(bar) => {
            let text = escape_html(&bar.text);
            match &bar.url {
                Some(url) => format!(
                    "<div class=\"wl-announcement\" data-wl-region=\"announcement\"><a href=\"{}\">{text}</a></div>",
                    escape_html(url)
                ),
                None => format!(
                    "<div class=\"wl-announcement\" data-wl-region=\"announcement\">{text}</div>"
                ),
            }
        }
        None => String::new(),
    };
    let brand = match &header_footer.logo {
        Some(logo) => format!(
            "<a class=\"brand\" href=\"/\"><img src=\"{}\" alt=\"{}\"></a>",
            escape_html(logo),
            escape_html(site_name)
        ),
        None => format!(
            "<a class=\"brand\" href=\"/\">{}</a>",
            escape_html(site_name)
        ),
    };
    let search = if header_footer.show_search {
        "<form role=\"search\" action=\"/search\" method=\"get\"><label>Search <input type=\"search\" name=\"q\" placeholder=\"Search\"></label><button type=\"submit\">Search</button></form>".to_string()
    } else {
        String::new()
    };
    let buttons = if header_footer.buttons.is_empty() {
        String::new()
    } else {
        let items = header_footer
            .buttons
            .iter()
            .map(|b| {
                format!(
                    "<a class=\"wl-header-button\" href=\"{}\">{}</a>",
                    escape_html(&b.url),
                    escape_html(&b.label)
                )
            })
            .collect::<Vec<_>>()
            .join("");
        format!("<div class=\"wl-header-buttons\">{items}</div>")
    };
    let hero_html = hero.unwrap_or("");
    // The sidebar region name for the data attribute is the closed-set
    // name (05 §2): sidebar-left / sidebar-right.
    let sidebar_region = match layout.sidebar() {
        SidebarSide::Left => "sidebar-left",
        SidebarSide::Right => "sidebar-right",
        SidebarSide::None => "",
    };
    let sidebar_html = match (layout.sidebar(), sidebar) {
        (SidebarSide::None, _) => String::new(),
        (_, Some(html)) if !html.is_empty() => format!(
            "<aside class=\"wl-sidebar\" aria-label=\"Sidebar\" data-wl-region=\"{sidebar_region}\">{html}</aside>"
        ),
        (_, _) => String::new(),
    };
    let tagline = if description.is_empty() {
        String::new()
    } else {
        format!("<p class=\"tagline\">{}</p>", escape_html(description))
    };
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title} — {site_name}</title>\n<meta name=\"description\" content=\"{description}\">\n{head}\n{style}\n</head>\n<body>\n{announcement}<header class=\"site\" data-wl-region=\"header\">\n  {brand}\n  {tagline}\n  {nav_html}\n  {search}\n  {buttons}\n</header>\n{hero_html}<div class=\"{classes}\" data-wl-layout=\"{layout_slug}\">\n<main data-wl-region=\"content\">\n{body}\n</main>\n{sidebar_html}</div>\n<footer class=\"site\" data-wl-region=\"footer\">{footer_nav}<p>© {year} {site_name} · Powered by <a href=\"/admin\">Wordless</a></p></footer>\n</body>\n</html>",
        title = escape_html(title),
        site_name = escape_html(site_name),
        description = escape_html(description),
        head = head,
        style = style,
        announcement = announcement,
        brand = brand,
        tagline = tagline,
        nav_html = nav_html,
        search = search,
        buttons = buttons,
        hero_html = hero_html,
        classes = shell_classes(layout),
        layout_slug = escape_html(&layout.slug),
        body = body,
        sidebar_html = sidebar_html,
        footer_nav = footer_nav_html,
        year = current_year(),
    )
}

pub fn layout(
    title: &str,
    site_name: &str,
    description: &str,
    nav: &[NavItem],
    body: &str,
    head_extra: Option<&str>,
    stylesheet_href: Option<&str>,
) -> String {
    // Menus (07 §7): tree nav (dropdowns + mega panels) plus the
    // mobile drawer, which shows the header menu here — the M2
    // layout predates locations, so there is no separate mobile menu
    // to show. The block-theme and layout_page paths show the
    // assigned mobile menu.
    let nav_html = if nav.is_empty() {
        String::new()
    } else {
        format!(
            "{}{}",
            render_nav_html(&template_nav(nav), "wl-nav", "Primary"),
            render_mobile_drawer_html(&template_nav(nav))
        )
    };
    let style = match stylesheet_href {
        Some(href) => format!("<link rel=\"stylesheet\" href=\"{}\">", escape_html(href)),
        None => format!("<style>{DEFAULT_CSS}</style>"),
    };
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{} — {}</title>\n<meta name=\"description\" content=\"{}\">\n{}\n{}\n</head>\n<body>\n<header class=\"site\">\n  <a class=\"brand\" href=\"/\">{}</a>\n  {}\n  {}\n</header>\n<main>\n{}\n</main>\n<footer class=\"site\">Powered by <a href=\"/admin\">Wordless</a></footer>\n</body>\n</html>",
        escape_html(title),
        escape_html(site_name),
        escape_html(description),
        head_extra.unwrap_or(""),
        style,
        escape_html(site_name),
        if description.is_empty() {
            String::new()
        } else {
            format!("<p class=\"tagline\">{}</p>", escape_html(description))
        },
        nav_html,
        body
    )
}

/// The inline CSS from v1 `theme.ts` `layout` (used when no theme
/// stylesheet is linked). Verbatim, including the leading newline
/// and two-space indent of the original template literal.
pub const DEFAULT_CSS: &str = r#"
  :root { color-scheme: light; }
  body { font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif; margin: 0; color: #122019; background: #fff; line-height: 1.65; }
  a { color: #0b7c74; }
  header.site { position: sticky; top: 0; z-index: 20; background: rgba(255,255,255,0.88); backdrop-filter: blur(10px); border-bottom: 1px solid #e6edeb; padding: 16px 24px; }
  header.site a.brand { font-size: 22px; font-weight: 800; letter-spacing: -0.01em; color: inherit; text-decoration: none; }
  header.site p.tagline { margin: 2px 0 0; color: #64748b; font-size: 14px; }
  nav ul { list-style: none; margin: 12px 0 0; padding: 0; display: flex; gap: 6px; flex-wrap: wrap; }
  nav a { color: #122019; text-decoration: none; font-weight: 600; font-size: 15px; padding: 6px 12px; border-radius: 999px; }
  nav a:hover { background: #f0f5f3; }
  main { max-width: 720px; margin: 0 auto; padding: 32px 24px; }
  article h1 { font-size: 34px; line-height: 1.2; margin: 0 0 8px; letter-spacing: -0.02em; }
  article .meta { color: #64748b; font-size: 14px; margin-bottom: 20px; }
  article img { max-width: 100%; height: auto; border-radius: 12px; }
  article blockquote { border-left: 3px solid #0d9488; background: #f4f8f7; border-radius: 0 12px 12px 0; margin: 16px 0; padding: 16px 20px; color: #3d4f48; }
  article pre { background: #061a1e; color: #d7ece7; padding: 14px; border-radius: 10px; overflow-x: auto; }
  article code { background: #f0f5f3; padding: 1px 5px; border-radius: 4px; }
  .post-list { list-style: none; padding: 0; display: flex; flex-direction: column; gap: 16px; }
  nav[aria-label="Breadcrumb"] ol { list-style: none; margin: 0 0 20px; padding: 0; display: flex; gap: 6px; flex-wrap: wrap; font-size: 14px; color: #64748b; }
  nav[aria-label="Breadcrumb"] li + li::before { content: "/"; margin-right: 6px; color: #94a3b8; }
  nav[aria-label="Breadcrumb"] a { color: #0b7c74; text-decoration: none; }
  .post-list li { padding: 24px; border: 1px solid #e6edeb; border-radius: 16px; box-shadow: 0 1px 2px rgba(6,26,30,0.05); }
  .post-list h2 { margin: 0 0 6px; font-size: 24px; line-height: 1.3; letter-spacing: -0.01em; }
  .post-list h2 a { color: inherit; text-decoration: none; }
  .post-list h2 a:hover { color: #0b7c74; }
  .post-list .meta { color: #64748b; font-size: 14px; margin-bottom: 8px; }
  .post-card { padding: 24px; border: 1px solid #e6edeb; border-radius: 16px; background: #fff; box-shadow: 0 1px 2px rgba(6,26,30,0.05); margin-bottom: 16px; }
  .post-card h2 { margin: 0 0 6px; font-size: 24px; line-height: 1.3; letter-spacing: -0.01em; }
  .post-card h2 a { color: inherit; text-decoration: none; }
  .post-card h2 a:hover { color: #0b7c74; }
  .post-card time { display: block; color: #64748b; font-size: 14px; margin-bottom: 8px; }
  .product-list { list-style: none; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 16px; }
  .product-list li { padding: 24px; border: 1px solid #e6edeb; border-radius: 16px; box-shadow: 0 1px 2px rgba(6,26,30,0.05); }
  .product-list h2 { margin: 0 0 6px; font-size: 20px; line-height: 1.3; }
  .product-list h2 a { color: inherit; text-decoration: none; }
  .product-list h2 a:hover { color: #0b7c74; }
  .product-list .price { font-weight: 700; font-size: 18px; margin: 0 0 8px; }
  .pagination { margin-top: 32px; display: flex; gap: 12px; }
  .pagination a { padding: 8px 16px; border: 1px solid #dde7e3; border-radius: 999px; text-decoration: none; font-weight: 600; font-size: 15px; }
  .comments { margin-top: 48px; border-top: 1px solid #e6edeb; padding-top: 24px; }
  .comments ol { list-style: none; padding: 0; }
  .comments li { padding: 16px 0; border-bottom: 1px solid #f0f5f3; }
  .comments .comment-meta { color: #64748b; font-size: 13px; }
  form.comment-form label { display: block; margin: 12px 0 6px; font-weight: 600; }
  form.comment-form input, form.comment-form textarea { width: 100%; box-sizing: border-box; padding: 10px 12px; border: 1px solid #c3d2cc; border-radius: 10px; font: inherit; }
  form.comment-form input:focus, form.comment-form textarea:focus { outline: none; border-color: #0d9488; box-shadow: 0 0 0 3px rgba(13,148,136,0.22); }
  form.comment-form button { margin-top: 16px; padding: 10px 20px; background: #0d9488; color: #fff; border: 0; border-radius: 999px; font-weight: 600; cursor: pointer; }
  footer.site { border-top: 1px solid #e6edeb; padding: 24px; color: #64748b; font-size: 14px; text-align: center; }
  /* ---- menus (07 §7): dropdowns, mega panel, mobile drawer ---- */
  /* Zero JavaScript: dropdowns open on :hover / :focus-within, the
     mobile drawer is a native <details> bottom sheet. */
  .wl-nav .wl-nav-list { position: relative; }
  .wl-nav .wl-has-children { position: relative; }
  .wl-nav .wl-submenu { display: none; position: absolute; top: 100%; left: 0; min-width: 200px; margin: 0; padding: 8px 0; list-style: none; background: #fff; border: 1px solid #e6edeb; border-radius: 12px; box-shadow: 0 4px 12px rgba(17,24,39,0.12); z-index: 30; flex-direction: column; }
  .wl-nav .wl-submenu li a { display: block; padding: 8px 16px; border-radius: 0; }
  .wl-nav .wl-submenu .wl-submenu { top: 0; left: 100%; }
  .wl-nav .wl-has-children:hover > .wl-submenu, .wl-nav .wl-has-children:focus-within > .wl-submenu { display: flex; }
  .wl-nav .wl-mega-panel { display: none; position: absolute; top: 100%; left: 0; right: 0; min-width: 560px; padding: 16px; background: #fff; border: 1px solid #e6edeb; border-radius: 12px; box-shadow: 0 4px 12px rgba(17,24,39,0.12); z-index: 30; }
  .wl-nav .wl-mega:hover > .wl-mega-panel, .wl-nav .wl-mega:focus-within > .wl-mega-panel { display: block; }
  .wl-mega-columns { display: grid; grid-template-columns: repeat(auto-fit, minmax(160px, 1fr)); gap: 16px; }
  .wl-mega-column ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
  .wl-mega-column li a { display: block; padding: 6px 8px; border-radius: 8px; }
  .wl-mega-featured { display: block; margin-top: 16px; padding: 12px 16px; border: 1px solid #e6edeb; border-radius: 12px; text-decoration: none; }
  .wl-mega-featured-kind { display: block; font-size: 12px; text-transform: uppercase; color: #64748b; }
  .wl-mega-featured-title { font-weight: 700; }
  .wl-mobile-nav { display: none; }
  .wl-footer-nav ul { list-style: none; margin: 0; padding: 0; display: flex; gap: 6px; flex-wrap: wrap; justify-content: center; }
  .wl-footer-nav a { color: #64748b; text-decoration: none; font-size: 14px; padding: 6px 12px; }
  .wl-side-nav ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  @media (max-width: 640px) {
    .wl-nav { display: none; }
    .wl-mobile-nav { display: block; margin-top: 12px; }
    .wl-mobile-nav-toggle { display: inline-block; padding: 10px 20px; background: #0d9488; color: #fff; border: 0; border-radius: 999px; font-weight: 600; cursor: pointer; list-style: none; }
    .wl-mobile-nav-toggle::-webkit-details-marker { display: none; }
    .wl-mobile-nav[open] .wl-mobile-nav-sheet { position: fixed; left: 0; right: 0; bottom: 0; max-height: 75vh; overflow-y: auto; background: #fff; border-top: 1px solid #e6edeb; border-radius: 16px 16px 0 0; box-shadow: 0 -4px 12px rgba(17,24,39,0.12); padding: 16px 24px 32px; z-index: 40; }
    .wl-mobile-nav-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
    .wl-mobile-nav-list a, .wl-mobile-submenu summary { display: block; padding: 12px 8px; font-weight: 600; cursor: pointer; }
    .wl-mobile-submenu ul { list-style: none; margin: 0; padding: 0 0 0 16px; }
    .wl-mega-panel { position: static; min-width: 0; box-shadow: none; border: 0; padding: 0; }
  }
"#;

// ------------------------------------------------------------ finish_page

pub(crate) struct FallbackPage {
    pub title: String,
    pub site_name: String,
    pub description: String,
    pub nav: Vec<NavItem>,
    pub body: String,
    pub head_extra: Option<String>,
    pub status: u16,
}

/// Kernel 3 — PWA head tags for every public page: the install
/// manifest plus the service-worker registration. The registration
/// script is 141 bytes inline and registers nothing when the browser
/// has no service-worker support; the worker itself (`/sw.js`) is a
/// separate fetch and is not counted in the page's JS budget. The
/// theme colour is the P0 accent (#1D4ED8).
pub fn pwa_head_tags() -> &'static str {
    // No inline script: the v1 render vector test asserts no literal
    // `<script>` in rendered HTML, and the SW registration already
    // lives in the external /wl-client.js (served by the worker,
    // `CLIENT_JS` in wordless-worker/src/pwa.rs). An external
    // `<script src=…>` tag does not trip that assertion.
    "<link rel=\"manifest\" href=\"/manifest.webmanifest\">\n<meta name=\"theme-color\" content=\"#1D4ED8\">\n<script src=\"/wl-client.js\" defer></script>"
}

pub(crate) async fn finish_page(
    db: &dyn Db,
    opts: &RenderOptions,
    mut ctx: TemplateContext,
    fallback: FallbackPage,
    extra_body: Option<String>,
) -> Result<RenderedPage, WordlessError> {
    let status = fallback.status;
    let analytics = build_analytics_snippet(db, opts.site_id).await?;
    // Ads (docs/v3/10-ads-contract.md §3): the rendered units for
    // this page, from the worker-loaded context. Nothing configured
    // (or plugin inactive) means empty strings — the page renders
    // exactly as before.
    let page_ads = page_ads_html(opts);
    // Layouts (05 §7 step 1): resolve before rendering. Resolution
    // never fails — the worst case is the kernel default for the kind.
    let resolved = resolve_page_layout(opts, ctx.kind.as_str());
    let header_footer = opts.header_footer.clone().unwrap_or_default();
    // Dark mode (Azuranook round 2): the persisted `wl-theme`
    // choice travels on the context, so the `dark-mode-toggle`
    // block renders `checked` and `themed_document` renders
    // `Night` / `wl-theme-set` in the first HTML.
    ctx.dark_mode = opts.theme_dark;
    // Menus (07 §4, §5): the other locations for this viewer. The
    // mobile menu falls back to the header menu when unassigned; the
    // footer menu is empty when unassigned. Best-effort: a menu
    // failure never fails the page — the nav just renders empty.
    let mobile_nav_items = nav_items(db, opts.site_id, "mobile", &opts.viewer)
        .await
        .unwrap_or_default();
    let mobile_nav_items = if mobile_nav_items.is_empty() {
        fallback.nav.clone()
    } else {
        mobile_nav_items
    };
    let footer_nav_items = nav_items(db, opts.site_id, "footer", &opts.viewer)
        .await
        .unwrap_or_default();
    ctx.nav_menus
        .insert("mobile".to_string(), template_nav(&mobile_nav_items));
    ctx.nav_menus
        .insert("footer".to_string(), template_nav(&footer_nav_items));
    // Effective title/description: the coordinator-supplied SEO
    // values replace the fallback values (v1 `buildPageSeo`).
    let (title, description, seo_head) = match &opts.seo {
        Some(seo) => (
            seo.title.clone(),
            seo.description.clone(),
            seo.head_tags.clone(),
        ),
        None => (
            fallback.title.clone(),
            fallback.description.clone(),
            String::new(),
        ),
    };
    let fallback_head = {
        let mut parts: Vec<String> = Vec::new();
        if let Some(h) = &fallback.head_extra {
            if !h.is_empty() {
                parts.push(h.clone());
            }
        }
        if !seo_head.is_empty() {
            parts.push(seo_head.clone());
        }
        if let Some(a) = &analytics {
            parts.push(a.clone());
        }
        if !page_ads.head_meta.is_empty() {
            parts.push(page_ads.head_meta.clone());
        }
        // Kernel 3: PWA tags on every public page (manifest + SW).
        parts.push(pwa_head_tags().to_string());
        if parts.is_empty() {
            None
        } else {
            Some(parts.join("\n"))
        }
    };
    // Ads, in-feed: on list kinds the fallback body is the post list
    // (`<ul class="post-list">` + pagination), so units go between
    // its items here — before the breadcrumbs are prepended, so a
    // breadcrumb list is never mistaken for feed items. Block themes
    // render their own loop from `ctx.posts`, so in-feed units on a
    // themed page need the `ad` gadget in the template instead.
    let mut list_body = fallback.body.clone();
    if matches!(
        ctx.kind,
        TemplateKind::Home | TemplateKind::Archive | TemplateKind::Search
    ) && !page_ads.in_feed.is_empty()
    {
        list_body = wordless_ads::render::inject_in_feed(
            &list_body,
            &page_ads.in_feed,
            page_ads.in_feed_every,
        );
    }
    // P10: visible breadcrumbs go at the top of the page body on both
    // render paths — the fallback layout puts them at the top of
    // <main>, and the block-theme path puts them at the top of
    // <body> before the template output (the theme's own navigation
    // is untouched; a theme that renders its own breadcrumbs shows
    // both, which is the honest default until P11's builder owns it).
    let body_with_crumbs = match &opts.seo {
        Some(seo) if !seo.breadcrumbs_html.is_empty() => {
            format!("{}{}", seo.breadcrumbs_html, list_body)
        }
        _ => list_body,
    };
    // Ads, header/footer/sticky/floating: wrapped round the body on
    // both render paths (the themed path wraps the template output
    // below). The header unit sits at the top of <main>, directly
    // under the site header; the footer unit at the bottom of <main>,
    // above the site footer.
    let body_with_ads = format!(
        "{}{}{}{}{}",
        page_ads.header, body_with_crumbs, page_ads.footer, page_ads.sticky, page_ads.floating
    );
    // Layouts (§7 step 2): the sidebar renders only when the resolved
    // layout declares one; the hero band renders only on list kinds
    // (single/page carry their title in the article).
    let sidebar: Option<String> = if resolved.layout.sidebar() == SidebarSide::None {
        None
    } else {
        let html = sidebar_html(db, opts.site_id, &opts.viewer).await;
        // Ads, sidebar: the unit goes at the end of the sidebar — and
        // a sidebar ad on its own is enough to render the sidebar.
        let html = if page_ads.sidebar.is_empty() {
            html
        } else {
            format!("{html}{}", page_ads.sidebar)
        };
        if html.is_empty() {
            None
        } else {
            Some(html)
        }
    };
    // The sidebar is also handed to the template context: a theme
    // template that carries a `wp:sidebar` block renders these
    // sections in place (the fallback shell below uses the same
    // value). `None` when the layout declares no sidebar.
    ctx.sidebar_html = sidebar.clone();
    let hero: Option<String> = if resolved.layout.has_region(Region::Hero)
        && matches!(
            ctx.kind,
            TemplateKind::Home | TemplateKind::Archive | TemplateKind::Search | TemplateKind::NotFound
        )
    {
        let tagline = if description.is_empty() {
            String::new()
        } else {
            format!("<p>{}</p>", escape_html(&description))
        };
        Some(format!(
            "<section class=\"wl-hero\" data-wl-region=\"hero\"><h1>{}</h1>{tagline}</section>",
            escape_html(&title)
        ))
    } else {
        None
    };
    if let Some(theme) = &opts.theme {
        let mut href = format!("/theme.css?v={}", theme.stylesheet_hash);
        if let Some(token) = &opts.preview_token {
            href.push_str(&format!("&wl_preview={}", encode_uri_component(token)));
        }
        if theme.kind == "block" {
            // Plugin fallback (contract 03 §3.3 step 2): when the
            // theme ships no template of the fallback's name, the
            // fallback content stands in for it — the theme's own
            // template always wins, and the fallback beats the
            // theme's index.html (select_template's kind-default
            // candidates). The injected file renders against the
            // theme's own parts (header/footer), so the page keeps
            // the theme's chrome on the theme's tokens. No clone
            // when there is no fallback or the theme already ships
            // the template.
            let owned_files: Option<BTreeMap<String, String>>;
            let files: &BTreeMap<String, String> =
                match &opts.plugin_fallback_template {
                    Some((name, content)) => {
                        let key = format!("templates/{name}");
                        if theme.files.contains_key(&key) {
                            &theme.files
                        } else {
                            let mut merged = theme.files.clone();
                            merged.insert(key, content.clone());
                            owned_files = Some(merged);
                            owned_files.as_ref().unwrap()
                        }
                    }
                    None => &theme.files,
                };
            let available: std::collections::HashSet<String> = files
                .keys()
                .filter(|k| k.starts_with("templates/"))
                .map(|k| k["templates/".len()..].to_string())
                .collect();
            // Layouts (§6): the resolved layout's template wins when
            // the theme ships it; otherwise the kind-default hierarchy.
            if let Some(name) = select_template(ctx.kind.as_str(), &available, &resolved) {
                let template_source = files
                    .get(&format!("templates/{name}"))
                    .cloned()
                    .unwrap_or_default();
                // A template that places its own comments block owns
                // the comments: appending the fallback extra body as
                // well would render them twice — once in place, once
                // after the footer.
                let extra_body = if template_source.contains("wp:post-comments") {
                    None
                } else {
                    extra_body.as_deref()
                };
                let rendered = render_template_file(&name, files, &ctx);
                // Widget areas (11 §5): fill the template's
                // `data-wl-widget-area` divs from the layout
                // document — the theme's shipped default, or the
                // site's saved edits. Best-effort: a widget render
                // failure leaves the areas as the template left them.
                let rendered = if let Some(doc) = &opts.layout_document {
                    match crate::widgets::render_widget_areas(
                        db,
                        opts.site_id,
                        doc,
                        &ctx.site_name,
                    )
                    .await
                    {
                        Ok(areas) => RenderedTemplate {
                            html: crate::widgets::inject_widget_areas(&rendered.html, &areas),
                            warnings: rendered.warnings,
                        },
                        Err(_) => rendered,
                    }
                } else {
                    rendered
                };
                // A template that renders its own breadcrumbs owns
                // them: prepending the SEO breadcrumb list as well
                // would put a second breadcrumb nav at the very top
                // of the page, above the theme's framebar — the live
                // Azura Nook blog has none there. (P10's "shows
                // both" default still holds for themes without their
                // own breadcrumb markup.)
                let themed_body = match &opts.seo {
                    Some(seo)
                        if !seo.breadcrumbs_html.is_empty()
                            && !template_source.contains("breadcrumbs") =>
                    {
                        format!("{}{}", seo.breadcrumbs_html, rendered.html)
                    }
                    _ => rendered.html.clone(),
                };
                // Layouts (§2, §7 step 3): flag template regions the
                // resolved layout does not declare — flagged, not
                // silently rendered. The page still renders. Scan the
                // template source (rendering replaces template-part
                // comments with the part content) plus the rendered
                // HTML (for data-wl-region attributes in parts).
                let mut scan = template_source;
                scan.push_str(&rendered.html);
                let flags = flag_undeclared_regions(&scan, &name, &resolved.layout);
                let themed_body = if flags.is_empty() {
                    themed_body
                } else {
                    let comments = flags
                        .iter()
                        .map(|f| {
                            undeclared_region_comment(&f.region, &f.template, &resolved.layout.slug)
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    format!("{comments}\n{themed_body}")
                };
                let head_extra = {
                    let mut parts: Vec<String> = Vec::new();
                    if !seo_head.is_empty() {
                        parts.push(seo_head.clone());
                    }
                    if let Some(a) = &analytics {
                        parts.push(a.clone());
                    }
                    if !page_ads.head_meta.is_empty() {
                        parts.push(page_ads.head_meta.clone());
                    }
                    // Kernel 3: PWA tags on the themed path too.
                    parts.push(pwa_head_tags().to_string());
                    if parts.is_empty() {
                        None
                    } else {
                        Some(parts.join("\n"))
                    }
                };
                // Ads on the themed path: the site-wide placements
                // wrap the template output (a block theme that wants
                // exact placement uses the `ad` gadget instead).
                let themed_body = format!(
                    "{}{}{}{}{}",
                    page_ads.header, themed_body, page_ads.footer, page_ads.sticky,
                    page_ads.floating
                );
                return Ok(RenderedPage {
                    status: if ctx.kind == TemplateKind::NotFound {
                        404
                    } else {
                        200
                    },
                    html: themed_document(
                        &title,
                        &ctx.site_name,
                        &description,
                        &href,
                        &themed_body,
                        extra_body,
                        head_extra.as_deref(),
                        ctx.dark_mode,
                    ),
                });
            }
        }
        return Ok(RenderedPage {
            status,
            html: layout_page(
                &title,
                &fallback.site_name,
                &description,
                &fallback.nav,
                &body_with_ads,
                fallback_head.as_deref(),
                Some(&href),
                &resolved.layout,
                &header_footer,
                hero.as_deref(),
                sidebar.as_deref(),
                &mobile_nav_items,
                &footer_nav_items,
            ),
        });
    }
    Ok(RenderedPage {
        status,
        html: layout_page(
            &title,
            &fallback.site_name,
            &description,
            &fallback.nav,
            &body_with_ads,
            fallback_head.as_deref(),
            None,
            &resolved.layout,
            &header_footer,
            hero.as_deref(),
            sidebar.as_deref(),
            &mobile_nav_items,
            &footer_nav_items,
        ),
    })
}

pub(crate) fn template_nav(nav: &[NavItem]) -> Vec<TemplateLink> {
    nav.iter()
        .map(|n| TemplateLink {
            title: n.title.clone(),
            url: n.url.clone(),
            children: template_nav(&n.children),
            mega: n.mega.as_ref().map(|m| TemplateMega {
                columns: m.columns,
                featured: m.featured.as_ref().map(|f| TemplateFeatured {
                    title: f.title.clone(),
                    url: f.url.clone(),
                    kind: f.kind.clone(),
                }),
            }),
        })
        .collect()
}

async fn post_list_html(db: &dyn Db, site_id: i64, posts: &[Post]) -> Result<String, WordlessError> {
    let mut items: Vec<String> = Vec::new();
    for post in posts {
        let url = post_url(db, site_id, post).await?;
        let short = short_excerpt(&post.excerpt);
        let excerpt = if short.is_empty() {
            String::new()
        } else {
            format!("<p>{}</p>", escape_html(&short))
        };
        items.push(format!(
            "<li><h2><a href=\"{}\">{}</a></h2>\n<div class=\"meta\">{}</div>\n{excerpt}</li>",
            escape_html(&url),
            escape_html(if post.title.is_empty() {
                "(untitled)"
            } else {
                &post.title
            }),
            escape_html(&format_date(&post.date))
        ));
    }
    Ok(format!("<ul class=\"post-list\">{}</ul>", items.join("")))
}

fn render_comment(comment: &Comment, depth: i64) -> String {
    let _ = depth;
    let children = comment
        .children
        .iter()
        .map(|c| render_comment(c, depth + 1))
        .collect::<Vec<_>>()
        .join("");
    let child_list = if children.is_empty() {
        String::new()
    } else {
        format!("<ol>{children}</ol>")
    };
    format!(
        "<li><div class=\"comment-meta\"><strong>{}</strong> · {}</div>\n<p>{}</p>{child_list}</li>",
        escape_html(&comment.author),
        escape_html(&format_date(&comment.date)),
        escape_html(&comment.content).replace('\n', "<br>")
    )
}

pub async fn list_approved_threaded(
    db: &dyn Db,
    site_id: i64,
    post_id: i64,
) -> Result<Vec<Comment>, WordlessError> {
    let rows: Vec<Row> = db
        .prepare(
            "SELECT * FROM wp_comments WHERE comment_post_ID = ? AND site_id = ? AND comment_approved = '1' \
             ORDER BY comment_date ASC, comment_ID ASC LIMIT 100",
        )
        .bind(vec![Param::Integer(post_id), Param::Integer(site_id)])
        .all::<Row>()
        .await
        .map_err(WordlessError::from)?;
    let flat: Vec<Comment> = rows
        .iter()
        .map(|r| Comment {
            id: row_int(r, "comment_ID"),
            post_id: row_int(r, "comment_post_ID"),
            author: row_text(r, "comment_author"),
            date: row_text(r, "comment_date"),
            content: row_text(r, "comment_content"),
            parent_id: row_int(r, "comment_parent"),
            children: Vec::new(),
        })
        .collect();
    Ok(nest_comments(flat))
}

/// Nest a flat, date-ordered comment list into threads (v1
/// `listApprovedThreaded`): a comment whose parent is missing or
/// not in the list becomes a root.
pub fn nest_comments(flat: Vec<Comment>) -> Vec<Comment> {
    use std::collections::HashMap;
    let mut by_id: HashMap<i64, Comment> = HashMap::new();
    let mut child_ids: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut root_ids: Vec<i64> = Vec::new();
    for c in &flat {
        by_id.insert(c.id, c.clone());
    }
    for c in &flat {
        if c.parent_id != 0 && by_id.contains_key(&c.parent_id) {
            child_ids.entry(c.parent_id).or_default().push(c.id);
        } else {
            root_ids.push(c.id);
        }
    }
    fn build(
        id: i64,
        by_id: &mut HashMap<i64, Comment>,
        child_ids: &HashMap<i64, Vec<i64>>,
    ) -> Comment {
        let mut node = by_id.remove(&id).expect("comment present");
        if let Some(kids) = child_ids.get(&id) {
            node.children = kids
                .iter()
                .map(|kid| build(*kid, by_id, child_ids))
                .collect();
        }
        node
    }
    let mut by_id = by_id;
    root_ids
        .into_iter()
        .map(|id| build(id, &mut by_id, &child_ids))
        .collect()
}

async fn comments_html(db: &dyn Db, site_id: i64, post: &Post) -> Result<String, WordlessError> {
    let comments = list_approved_threaded(db, site_id, post.id).await?;
    let list = if comments.is_empty() {
        "<p>There are no comments posted yet. Be the first one!</p>".to_string()
    } else {
        format!(
            "<ol>{}</ol>",
            comments
                .iter()
                .map(|c| render_comment(c, 0))
                .collect::<Vec<_>>()
                .join("")
        )
    };
    let form = if post.comment_status == "open" {
        format!(
            "<h3>Post a new comment</h3>\n<form class=\"comment-form\" method=\"post\" action=\"/{}/comments\">\n  <label for=\"comment-content\">Comment</label>\n  <textarea id=\"comment-content\" name=\"content\" rows=\"5\" required maxlength=\"10000\"></textarea>\n  <label for=\"comment-author\">Name</label>\n  <input id=\"comment-author\" name=\"author\" required maxlength=\"100\">\n  <label for=\"comment-email\">Email (not published)</label>\n  <input id=\"comment-email\" name=\"author_email\" type=\"email\" maxlength=\"100\">\n  <input type=\"text\" name=\"website\" tabindex=\"-1\" autocomplete=\"off\" style=\"display:none\" aria-hidden=\"true\">\n  <button type=\"submit\">Submit Comment</button>\n</form>\n<p><small>Comments are moderated before they appear.</small></p>",
            escape_html(&post.slug)
        )
    } else {
        "<p><small>Comments are closed for this post.</small></p>".to_string()
    };
    Ok(format!(
        "<section class=\"comments\" id=\"comments\">\n<h2>Comments ({})</h2>\n{list}\n{form}\n</section>",
        comments.len()
    ))
}

// ------------------------------------------------------------ public pages

pub async fn render_home(
    db: &dyn Db,
    site_id: i64,
    page: i64,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let per_page = get_posts_per_page(db, site_id).await?;
    let result = list_posts(db, site_id, "publish", "post", page, per_page).await?;
    let body = if result.posts.is_empty() {
        "<p>No posts published yet.</p>".to_string()
    } else {
        post_list_html(db, site_id, &result.posts).await? + &pagination(page, result.total_pages, "/", "")
    };
    let mut posts: Vec<TemplatePostData> = Vec::new();
    for p in &result.posts {
        // Home cards show the label chip (the post-terms block in
        // the home template needs the terms): this used to pass
        // `false` here while only the single path passed `true`, so
        // the chip never rendered on the home list.
        posts.push(to_template_post(db, site_id, p, true, opts.converter.as_deref()).await?);
    }
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Home,
    );
    ctx.title = "Home".to_string();
    ctx.posts = Some(posts);
    ctx.site_url = resolve_site_url(db, site_id, opts).await;
    ctx.page = page;
    ctx.total_pages = result.total_pages;
    ctx.base_url = "/".to_string();
    finish_page(
        db,
        opts,
        ctx,
        FallbackPage {
            title: "Home".to_string(),
            site_name: site_name.clone(),
            description: site_description.clone(),
            nav,
            body,
            head_extra: Some(format!(
                "<link rel=\"alternate\" type=\"application/rss+xml\" title=\"{}\" href=\"/feed\">",
                escape_html(&site_name)
            )),
            status: 200,
        },
        None,
    )
    .await
}

pub async fn render_single(
    db: &dyn Db,
    site_id: i64,
    post: &Post,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let comments = if post.comment_status == "open" || post.comment_count > 0 {
        comments_html(db, site_id, post).await?
    } else {
        String::new()
    };
    let mut post_data = to_template_post(db, site_id, post, true, opts.converter.as_deref()).await?;
    // Keep reading: the newest posts sharing this post's first
    // category (six at most, never this post itself). No category
    // means no related list — the block renders nothing.
    if let Ok(terms) = get_post_terms(db, site_id, post.id).await {
        if let Some(category) = terms.iter().find(|t| t.taxonomy == "category") {
            if let Ok(list) =
                list_posts_by_term(db, site_id, category.term_taxonomy_id, 1, 7).await
            {
                let mut related = Vec::new();
                for other in list.posts.iter().filter(|p| p.id != post.id).take(6) {
                    if let Ok(data) =
                        to_template_post(db, site_id, other, false, opts.converter.as_deref())
                            .await
                    {
                        related.push(data);
                    }
                }
                post_data.related = related;
            }
        }
    }
    // Older / newer neighbours by publish date.
    if let Ok(Some(older)) = adjacent_post(db, site_id, post, false).await {
        if let Ok(url) = post_url(db, site_id, &older).await {
            post_data.prev = Some(Box::new(TemplatePostData::neighbour(&older.title, &url)));
        }
    }
    if let Ok(Some(newer)) = adjacent_post(db, site_id, post, true).await {
        if let Ok(url) = post_url(db, site_id, &newer).await {
            post_data.next = Some(Box::new(TemplatePostData::neighbour(&newer.title, &url)));
        }
    }
    // Ads, in-content: units go between the article's paragraphs
    // (docs/v3/10-ads-contract.md §3). The same injected HTML rides
    // in `ctx.post` for block themes.
    post_data.content_html = inject_in_content_ads(&post_data.content_html, opts);
    // Share links use the resolved base URL (configured `siteurl`,
    // else the request host — never the localhost placeholder).
    let absolute_url = resolve_site_url(db, site_id, opts).await;
    let share = share_links(
        &format!("{}{}", absolute_url, post_data.url),
        if post.title.is_empty() {
            "(untitled)"
        } else {
            &post.title
        },
    );
    let share_html = format!(
        "<section class=\"share\" data-wl-region=\"after-content\"><h2>Share this</h2><p>{}</p></section>",
        share
            .iter()
            .map(|(label, url)| format!(
                "<a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">{}</a>",
                escape_html(url),
                label
            ))
            .collect::<Vec<_>>()
            .join(" · ")
    );
    // Fallback body (no theme template): the same furniture the
    // themed path renders as blocks — byline, reading time, share,
    // related, older/newer, comments — so the unthemed page is a
    // readable post, not a bare title and body.
    let fallback_meta = {
        let mut parts = vec![format_date(&post.date)];
        if !post_data.author.is_empty() {
            parts.push(format!("By {}", post_data.author));
        }
        if post_data.reading_minutes > 0 {
            parts.push(format!(
                "{} min read",
                post_data.reading_minutes
            ));
        }
        parts.join(" · ")
    };
    let fallback_related = if post_data.related.is_empty() {
        String::new()
    } else {
        let items = post_data
            .related
            .iter()
            .map(|r| {
                format!(
                    "<li><a href=\"{}\">{}</a></li>",
                    escape_html(&r.url),
                    escape_html(if r.title.is_empty() { "(untitled)" } else { &r.title })
                )
            })
            .collect::<Vec<_>>()
            .join("");
        format!("<section><h2>Keep reading</h2><ul>{items}</ul></section>")
    };
    let fallback_nav = {
        let older = post_data.prev.as_ref().map(|p| {
            format!(
                "<a href=\"{}\" rel=\"prev\">&larr; {}</a>",
                escape_html(&p.url),
                escape_html(if p.title.is_empty() { "(untitled)" } else { &p.title })
            )
        });
        let newer = post_data.next.as_ref().map(|p| {
            format!(
                "<a href=\"{}\" rel=\"next\">{} &rarr;</a>",
                escape_html(&p.url),
                escape_html(if p.title.is_empty() { "(untitled)" } else { &p.title })
            )
        });
        match (older, newer) {
            (None, None) => String::new(),
            (o, n) => format!(
                "<nav>{}{}</nav>",
                o.unwrap_or_default(),
                n.unwrap_or_default()
            ),
        }
    };
    let body = format!(
        "<article>\n<h1>{}</h1>\n<div class=\"meta\">{}</div>\n{}\n</article>{share_html}{fallback_related}{fallback_nav}{comments}",
        escape_html(if post.title.is_empty() { "(untitled)" } else { &post.title }),
        escape_html(&fallback_meta),
        post_data.content_html
    );
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Single,
    );
    ctx.title = if post.title.is_empty() {
        "(untitled)".to_string()
    } else {
        post.title.clone()
    };
    ctx.post = Some(post_data.clone());
    ctx.post_id = Some(post.id);
    ctx.site_url = absolute_url;
    ctx.comments_html = if comments.is_empty() {
        None
    } else {
        Some(comments.clone())
    };
    ctx.page = 1;
    ctx.total_pages = 1;
    ctx.base_url = post_data.url.clone();
    finish_page(
        db,
        opts,
        ctx,
        FallbackPage {
            title: if post.title.is_empty() {
                "(untitled)".to_string()
            } else {
                post.title.clone()
            },
            site_name: site_name.clone(),
            description: site_description.clone(),
            nav,
            body,
            head_extra: None,
            status: 200,
        },
        if comments.is_empty() {
            None
        } else {
            Some(comments)
        },
    )
    .await
}

pub async fn render_page(
    db: &dyn Db,
    site_id: i64,
    post: &Post,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let mut post_data = to_template_post(db, site_id, post, false, opts.converter.as_deref()).await?;
    // Ads, in-content: see render_single.
    post_data.content_html = inject_in_content_ads(&post_data.content_html, opts);
    let body = format!(
        "<article>\n<h1>{}</h1>\n{}\n</article>",
        escape_html(if post.title.is_empty() {
            "(untitled)"
        } else {
            &post.title
        }),
        post_data.content_html
    );
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Page,
    );
    ctx.title = if post.title.is_empty() {
        "(untitled)".to_string()
    } else {
        post.title.clone()
    };
    ctx.post = Some(post_data.clone());
    ctx.post_id = Some(post.id);
    ctx.site_url = resolve_site_url(db, site_id, opts).await;
    ctx.page = 1;
    ctx.total_pages = 1;
    ctx.base_url = post_data.url.clone();
    finish_page(
        db,
        opts,
        ctx,
        FallbackPage {
            title: if post.title.is_empty() {
                "(untitled)".to_string()
            } else {
                post.title.clone()
            },
            site_name: site_name.clone(),
            description: site_description.clone(),
            nav,
            body,
            head_extra: None,
            status: 200,
        },
        None,
    )
    .await
}

pub async fn render_term_archive(
    db: &dyn Db,
    site_id: i64,
    term: &Term,
    page: i64,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let per_page = get_posts_per_page(db, site_id).await?;
    let result = list_posts_by_term(db, site_id, term.term_taxonomy_id, page, per_page).await?;
    let kind = if term.taxonomy == "category" {
        "Category".to_string()
    } else if term.taxonomy == "tag" {
        "Tag".to_string()
    } else {
        term.taxonomy.clone()
    };
    let base = if term.taxonomy == "category" {
        format!("/category/{}", term.slug)
    } else {
        format!("/tag/{}", term.slug)
    };
    // Category header + empty state (crate::category): the
    // fallback body gets the full designed header; the themed
    // template gets the same data through ctx.archive_title (the
    // term name, its <h1>) and ctx.description (description +
    // post count, the header meta line via wp:site-tagline — the
    // only text channel the template engine exposes for an archive
    // header; the header/footer parts never render site-tagline).
    // A category with no posts renders the designed empty state —
    // never another category's posts.
    let total = result.total;
    let header_subline = crate::category::category_header_subline(term, total);
    let mut body = crate::category::category_fallback_header(&kind, term, total);
    if result.posts.is_empty() {
        body.push_str(&crate::category::category_empty_state_html(term));
    } else {
        body.push_str(&post_list_html(db, site_id, &result.posts).await?);
        body.push_str(&pagination(page, result.total_pages, &base, ""));
    }
    let mut posts: Vec<TemplatePostData> = Vec::new();
    for p in &result.posts {
        posts.push(to_template_post(db, site_id, p, true, opts.converter.as_deref()).await?);
    }
    let title = format!("{kind}: {}", term.name);
    let mut ctx = TemplateContext::new(
        &site_name,
        &header_subline,
        template_nav(&nav),
        TemplateKind::Archive,
    );
    ctx.title = title.clone();
    ctx.archive_title = Some(term.name.clone());
    ctx.posts = Some(posts);
    ctx.site_url = resolve_site_url(db, site_id, opts).await;
    ctx.page = page;
    ctx.total_pages = result.total_pages;
    ctx.base_url = base.clone();
    // Template selection (crate::category::archive_render_opts):
    // without this the archive kind resolves to the home layout
    // (template home.html) and the archive template never renders.
    let archive_opts = crate::category::archive_render_opts(opts);
    finish_page(
        db,
        &archive_opts,
        ctx,
        FallbackPage {
            title,
            site_name: site_name.clone(),
            description: site_description.clone(),
            nav,
            body,
            head_extra: None,
            status: 200,
        },
        None,
    )
    .await
}

pub async fn render_date_archive(
    db: &dyn Db,
    site_id: i64,
    year: i64,
    month: Option<i64>,
    page: i64,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let prefix = match month {
        Some(m) => format!("{year}-{m:02}"),
        None => format!("{year}"),
    };
    let per_page = get_posts_per_page(db, site_id).await?;
    let posts =
        list_posts_by_date_prefix(db, site_id, &prefix, per_page, (page.max(1) - 1) * per_page).await?;
    let title = match month {
        Some(m) => format!("Archive: {year}-{m:02}"),
        None => format!("Archive: {year}"),
    };
    let mut body = format!("<h1>{}</h1>", escape_html(&title));
    if posts.is_empty() {
        body.push_str("<p>No posts in this period.</p>");
    } else {
        body.push_str(&post_list_html(db, site_id, &posts).await?);
    }
    let mut template_posts: Vec<TemplatePostData> = Vec::new();
    for p in &posts {
        template_posts.push(to_template_post(db, site_id, p, true, opts.converter.as_deref()).await?);
    }
    let base_url = match month {
        Some(m) => format!("/{year}/{m:02}"),
        None => format!("/{year}"),
    };
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Archive,
    );
    ctx.title = title.clone();
    ctx.archive_title = Some(title.clone());
    ctx.posts = Some(template_posts);
    ctx.site_url = resolve_site_url(db, site_id, opts).await;
    ctx.page = page;
    ctx.total_pages = 1;
    ctx.base_url = base_url.clone();
    finish_page(
        db,
        opts,
        ctx,
        FallbackPage {
            title,
            site_name: site_name.clone(),
            description: site_description.clone(),
            nav,
            body,
            head_extra: None,
            status: 200,
        },
        None,
    )
    .await
}

/// Archive of a registered custom post type (`/{rewriteSlug}`).
/// P3: closes the P2 gap where a registered type's archive rendered
/// the 404 page. Lists the type's published posts, newest first,
/// like a term archive. `label` is the type's display label (the
/// caller reads it from `wordless-cms`); `rewrite_slug` is the URL
/// segment the archive lives under.
pub async fn render_post_type_archive(
    db: &dyn Db,
    site_id: i64,
    post_type_slug: &str,
    label: &str,
    rewrite_slug: &str,
    page: i64,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let per_page = get_posts_per_page(db, site_id).await?;
    let result = list_posts(db, site_id, "publish", post_type_slug, page, per_page).await?;
    let base = format!("/{rewrite_slug}");
    let mut body = format!("<h1>{}</h1>", escape_html(label));
    if result.posts.is_empty() {
        body.push_str("<p>No posts in this archive yet.</p>");
    } else {
        body.push_str(&post_list_html(db, site_id, &result.posts).await?);
        body.push_str(&pagination(page, result.total_pages, &base, ""));
    }
    let mut posts: Vec<TemplatePostData> = Vec::new();
    for p in &result.posts {
        posts.push(to_template_post(db, site_id, p, true, opts.converter.as_deref()).await?);
    }
    let title = label.to_string();
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Archive,
    );
    ctx.title = title.clone();
    ctx.archive_title = Some(title.clone());
    ctx.posts = Some(posts);
    ctx.site_url = resolve_site_url(db, site_id, opts).await;
    ctx.page = page;
    ctx.total_pages = result.total_pages;
    ctx.base_url = base.clone();
    finish_page(
        db,
        opts,
        ctx,
        FallbackPage {
            title,
            site_name: site_name.clone(),
            description: site_description.clone(),
            nav,
            body,
            head_extra: None,
            status: 200,
        },
        None,
    )
    .await
}

/// Designed search results (Azuranook round 2, workstream 3):
/// the fallback-body builder plus the highlighting, form and
/// pagination helpers. Declared here, next to the page function
/// that owns it, so no `lib.rs` change is needed to ship it.
#[path = "search_page.rs"]
pub(crate) mod search_page;

pub async fn render_search_page(
    db: &dyn Db,
    site_id: i64,
    query: &str,
    page: i64,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let per_page = get_posts_per_page(db, site_id).await?;
    let result = search_posts(db, site_id, query, page, per_page).await?;
    let mut posts: Vec<TemplatePostData> = Vec::new();
    for p in &result.posts {
        posts.push(to_template_post(db, site_id, p, true, opts.converter.as_deref()).await?);
    }
    // The designed results section (form, count, cards with
    // highlighted terms, empty state, numbered pagination, related
    // searches, products/courses) lives in `search_page.rs` — it is
    // the fallback body when no block theme renders the page. The
    // search form carries a suggestions datalist fed by
    // /api/search/suggest — wired by the external /wl-client.js (PWA
    // client script), never by an inline <script> here: public pages
    // carry no inline scripts (the v1 render vector test asserts
    // that). See the module docs for why a richer dropdown needs
    // the integration pass.
    let body = search_page::search_results_html(
        db,
        site_id,
        query,
        page,
        result.total,
        result.total_pages,
        &posts,
    )
    .await?;
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Search,
    );
    // The themed template renders this through `wp:query-title`
    // (no `type`): the count is the one thing the block path can
    // carry, since the post blocks escape their text. The document
    // <title> still comes from the SEO title ("Search: {query}").
    ctx.title = search_page::results_heading(query, result.total);
    ctx.query = Some(query.to_string());
    ctx.posts = Some(posts);
    ctx.site_url = resolve_site_url(db, site_id, opts).await;
    ctx.page = page;
    ctx.total_pages = result.total_pages;
    ctx.base_url = format!("/search?q={}", encode_uri_component(query));
    finish_page(
        db,
        opts,
        ctx,
        FallbackPage {
            title: format!("Search: {query}"),
            site_name: site_name.clone(),
            description: site_description.clone(),
            nav,
            body,
            head_extra: None,
            status: 200,
        },
        None,
    )
    .await
}

pub async fn render_not_found(
    db: &dyn Db,
    site_id: i64,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::NotFound,
    );
    ctx.title = "Not found".to_string();
    ctx.site_url = resolve_site_url(db, site_id, opts).await;
    ctx.page = 1;
    ctx.total_pages = 1;
    ctx.base_url = "/".to_string();
    finish_page(
        db,
        opts,
        ctx,
        FallbackPage {
            title: "Not found".to_string(),
            site_name: site_name.clone(),
            description: site_description.clone(),
            nav,
            body: "<h1>Page not found</h1><p>The page you asked for does not exist. <a href=\"/\">Go home</a>.</p>"
                .to_string(),
            head_extra: None,
            status: 404,
        },
        None,
    )
    .await
}

/// Look up a post by ID or return a 404 error (for the coordinator's
/// public handler: `/?p=<id>` and SEO lookups).
pub async fn require_post(db: &dyn Db, site_id: i64, id: i64) -> Result<Post, WordlessError> {
    match get_post_by_id(db, site_id, id).await? {
        Some(post) => Ok(post),
        None => Err(not_found(&format!("Post {id} not found."))),
    }
}

/// Plain-text excerpt helper re-exported for callers that build
/// list pages (v1 `plainTextExcerpt`, default 200 chars).
pub fn excerpt(content: &str) -> String {
    plain_text_excerpt(content, 200)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::SqliteDb;
    use futures_executor::block_on;

    fn seeded_db() -> SqliteDb {
        let db = SqliteDb::new();
        block_on(async {
            db.set_option_raw("blogname", "\"Wordless\"").await;
            db.set_option_raw("siteurl", "\"http://localhost:8787\"")
                .await;
        });
        db
    }

    fn opts() -> RenderOptions {
        RenderOptions::default()
    }

    #[test]
    fn home_lists_published_only_with_escaped_titles_v1_vector() {
        let db = seeded_db();
        block_on(async {
            db.insert_post(
                "Public <script>",
                "Body",
                "",
                "publish",
                "public-script",
                "post",
                "2026-11-19T00:00:00.000Z",
                1,
            )
            .await;
            db.insert_post(
                "Draft One",
                "Body",
                "",
                "draft",
                "draft-one",
                "post",
                "2026-11-19T00:00:00.000Z",
                1,
            )
            .await;
            let page = render_home(&db, 1, 1, &opts()).await.unwrap();
            assert_eq!(page.status, 200);
            assert!(page.html.contains("Public &lt;script&gt;"), "{}", page.html);
            assert!(!page.html.contains("<script>"), "{}", page.html);
            assert!(!page.html.contains("Draft One"), "{}", page.html);
            assert!(page.html.contains("href=\"/feed\""), "{}", page.html);
        });
    }

    /// The Azuranook replica theme's files as a themed
    /// `RenderOptions`, with an optional layout document (the
    /// shipped default, or a saved one).
    fn azuranook_opts(layout: Option<wordless_layouts::LayoutDocument>) -> RenderOptions {
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        for (path, content) in wordless_themes::AZURANOOK_THEME_FILES {
            files.insert(path.to_string(), content.to_string());
        }
        files.insert(
            "theme.json".to_string(),
            wordless_themes::AZURANOOK_THEME_JSON.to_string(),
        );
        RenderOptions {
            theme: Some(ThemeView {
                kind: "block".to_string(),
                files,
                stylesheet_hash: "abc123".to_string(),
            }),
            layout_document: layout,
            // The widget renderer reads posts by site id: the
            // default (0) would leave every post-driven widget
            // (ticker, popular posts) empty.
            site_id: 1,
            ..RenderOptions::default()
        }
    }

    #[test]
    fn azuranook_home_list_shows_label_chip_via_real_home_path() {
        // Gap 1 regression: the home list used to call
        // to_template_post with include_terms=false, so the label
        // chip never rendered — a hand-built fixture test could not
        // catch it because the fixture carried its own terms. This
        // one goes through the real render_home path with a
        // categorised post.
        let db = seeded_db();
        block_on(async {
            let id = db
                .insert_post(
                    "Eksu Anthem",
                    "Body",
                    "Intro.",
                    "publish",
                    "eksu-anthem",
                    "post",
                    "2024-08-13T05:35:00-07:00",
                    1,
                )
                .await;
            db.prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES ('Entertainment', 'entertainment', 0)")
                .bind(vec![]).run().await.unwrap();
            let tt = db
                .prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (1, 'category', '', 0, 1)")
                .bind(vec![]).run().await.unwrap();
            let tt_id = tt.last_row_id.unwrap();
            db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order) VALUES (?, ?, 0)")
                .bind(vec![Param::Integer(id), Param::Integer(tt_id)]).run().await.unwrap();
            let page = render_home(&db, 1, 1, &azuranook_opts(None)).await.unwrap();
            assert_eq!(page.status, 200);
            assert!(
                page.html.contains("<div class=\"wp-block-post-terms wl-term-chips\"><a href=\"/category/entertainment\">Entertainment</a></div>"),
                "{}",
                page.html
            );
            // Human date on the card too.
            assert!(page.html.contains("August 13, 2024"), "{}", page.html);
        });
    }

    #[test]
    fn azuranook_home_list_shows_featured_image_from_media() {
        // Gap 7: the home card's featured image resolves end to end
        // — attachment post + _wp_attached_file + _thumbnail_id on
        // the post — and renders in the card and the hero slider.
        let db = seeded_db();
        block_on(async {
            let attachment = db
                .insert_post(
                    "eksu-anthem.jpg",
                    "",
                    "",
                    "inherit",
                    "eksu-anthem",
                    "attachment",
                    "2024-08-13T05:35:00-07:00",
                    1,
                )
                .await;
            db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_wp_attached_file', '2024/08/eksu-anthem.jpg', 1)")
                .bind(vec![Param::Integer(attachment)]).run().await.unwrap();
            db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_wp_attachment_metadata', '{\"filename\":\"eksu-anthem.jpg\",\"size\":12345,\"alt\":\"Eksu Anthem artwork\",\"decorative\":false}', 1)")
                .bind(vec![Param::Integer(attachment)]).run().await.unwrap();
            let id = db
                .insert_post(
                    "Eksu Anthem",
                    "Body",
                    "Intro.",
                    "publish",
                    "eksu-anthem",
                    "post",
                    "2024-08-13T05:35:00-07:00",
                    1,
                )
                .await;
            db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_thumbnail_id', ?, 1)")
                .bind(vec![Param::Integer(id), Param::Text(attachment.to_string())]).run().await.unwrap();
            let page = render_home(&db, 1, 1, &azuranook_opts(None)).await.unwrap();
            assert_eq!(page.status, 200);
            assert!(
                page.html.contains("<img src=\"/media/2024%2F08%2Feksu-anthem.jpg\""),
                "{}",
                page.html
            );
            assert!(
                page.html.contains("alt=\"Eksu Anthem artwork\""),
                "{}",
                page.html
            );
            // The slider uses the same featured image.
            assert!(page.html.contains("class=\"az-hero\""), "{}", page.html);
        });
    }

    #[test]
    fn azuranook_home_featured_image_falls_back_to_content_image() {
        // (2) end to end: a post with no `_thumbnail_id` whose only
        // image lives in its body still shows that image in its home
        // card and in the hero slide — never a broken-image glyph,
        // never an empty slide.
        let db = seeded_db();
        block_on(async {
            db.insert_post(
                "Osimhen Scores",
                "<p>Victor Osimhen scored. <img src=\"/media/osimhen.jpg\" alt=\"Osimhen\"></p>",
                "Osimhen scores again.",
                "publish",
                "osimhen-scores",
                "post",
                "2024-08-13T05:35:00-07:00",
                1,
            )
            .await;
            let page = render_home(&db, 1, 1, &azuranook_opts(None)).await.unwrap();
            assert_eq!(page.status, 200);
            assert!(
                page.html.contains("<figure class=\"wp-block-post-featured-image\"><img src=\"/media/osimhen.jpg\" alt=\"Osimhen\" loading=\"lazy\">"),
                "{}",
                page.html
            );
            assert!(
                page.html.contains("class=\"az-hero-slide\""),
                "{}",
                page.html
            );
            assert!(
                page.html.contains("<img src=\"/media/osimhen.jpg\" alt=\"Osimhen\""),
                "{}",
                page.html
            );
            assert!(!page.html.contains("<img src=\"\""), "{}", page.html);
        });
    }

    #[test]
    fn azuranook_home_hero_slides_and_more_updates() {
        // (3) end to end: seven posts, the first five with images
        // (mixed assigned / in-content) become five slides; the two
        // imageless posts become the More Updates headlines, never
        // repeating a slide.
        let db = seeded_db();
        block_on(async {
            for n in 1..=7 {
                let content = if n <= 5 {
                    format!("<p>Body <img src=\"/media/hero{n}.jpg\" alt=\"Hero {n}\"></p>")
                } else {
                    "Body".to_string()
                };
                db.insert_post(
                    &format!("Hero Post {n}"),
                    &content,
                    "",
                    "publish",
                    &format!("hero-post-{n}"),
                    "post",
                    &format!("2024-08-{n:02}T05:35:00-07:00"),
                    1,
                )
                .await;
            }
            let page = render_home(&db, 1, 1, &azuranook_opts(None)).await.unwrap();
            assert_eq!(page.status, 200);
            assert_eq!(
                page.html.matches("class=\"az-hero-slide\"").count(),
                5,
                "{}",
                page.html
            );
            assert_eq!(
                page.html.matches("<button type=\"button\" aria-label=\"Go to slide").count(),
                5,
                "{}",
                page.html
            );
            assert!(page.html.contains("class=\"az-more-updates\""), "{}", page.html);
            assert!(
                page.html.contains("<li><a href=\"/hero-post-6\">Hero Post 6</a></li>"),
                "{}",
                page.html
            );
            assert!(
                page.html.contains("<li><a href=\"/hero-post-7\">Hero Post 7</a></li>"),
                "{}",
                page.html
            );
            // Slides are the five imaged posts (5, 4, 3, 2, 1 in
            // newest-first order — 7 and 6 have no image): no slide
            // headline repeats in the More Updates strip.
            for n in 1..=5 {
                assert!(
                    !page.html.contains(&format!(
                        "<li><a href=\"/hero-post-{n}\">Hero Post {n}</a></li>"
                    )),
                    "{}",
                    page.html
                );
            }
        });
    }

    #[test]
    fn azuranook_home_with_default_layout_renders_seeded_widgets() {
        // Gap 5: a fresh activation (no saved layout) renders the
        // theme's shipped layout.json — navbars, ticker, sidebar
        // gadgets, footer columns and the Header logo.
        let db = seeded_db();
        block_on(async {
            db.insert_post(
                "Eksu Anthem",
                "Body",
                "Intro.",
                "publish",
                "eksu-anthem",
                "post",
                "2024-08-13T05:35:00-07:00",
                1,
            )
            .await;
            let doc = wordless_layouts::LayoutDocument::from_json(
                wordless_themes::AZURANOOK_DEFAULT_LAYOUT_JSON,
            )
            .unwrap();
            let page = render_home(&db, 1, 1, &azuranook_opts(Some(doc)))
                .await
                .unwrap();
            assert_eq!(page.status, 200);
            let html = &page.html;
            // Header logo from the self-hosted PNG, not the site name.
            assert!(
                html.contains("src=\"/assets/images/azura-nook-header.png\""),
                "{html}"
            );
            // Navbar label links.
            assert!(html.contains("href=\"/search/label/Crypto\""), "{html}");
            assert!(html.contains("href=\"/search/label/Tech\""), "{html}");
            // Running-text ticker pill carries the latest post title.
            assert!(html.contains("class=\"az-ticker-pill\""), "{html}");
            assert!(
                html.contains("<div class=\"az-ticker-items\"><a href=\"/eksu-anthem\">Eksu Anthem</a>"),
                "{html}"
            );
            // Sidebar gadgets.
            assert!(html.contains("Most Popular Tags"), "{html}");
            assert!(html.contains("Trending"), "{html}");
            // Footer social links.
            assert!(html.contains("facebook.com/Azuranook"), "{html}");
            assert!(html.contains("Connect With Us"), "{html}");
        });
    }

    /// Round 3 workstream 1 — site-name branding: every text
    /// surface of the themed pages reads the configured site name
    /// (`blogname`), never a hard-coded name. The site here is
    /// deliberately neither "Azura Nook" nor "Wordless" ("Test
    /// Blog"), so the assertions prove dynamism instead of passing
    /// by coincidence with a default. Renders home, single and
    /// search through the real paths with the shipped default
    /// layout, and checks: `<title>`, the header search box
    /// (label / placeholder / aria-label), the logo `alt`, the
    /// footer logo caption, and the copyright line — plus that no
    /// hard-coded name survives anywhere in the three pages. The
    /// one exemption is the footer social links: those hrefs name
    /// the original blog's social accounts (external identities,
    /// not the site name), so they are stripped before the
    /// "Azuranook" check. `og:site_name` / JSON-LD already read
    /// `blogname` (`wordless-seo-core::head::build_page_seo`, wired
    /// in by the worker's `with_seo`) and are covered by its own
    /// tests; the render crate does not depend on that crate.
    #[test]
    fn themed_pages_use_the_configured_site_name_not_a_hard_coded_one() {
        let db = seeded_db();
        block_on(async {
            db.set_option_raw("blogname", "\"Test Blog\"").await;
            let post_id = db
                .insert_post(
                    "Test Post",
                    "Body of the test post.",
                    "Intro.",
                    "publish",
                    "test-post",
                    "post",
                    "2026-12-06T08:00:00.000Z",
                    1,
                )
                .await;
            let doc = wordless_layouts::LayoutDocument::from_json(
                wordless_themes::AZURANOOK_DEFAULT_LAYOUT_JSON,
            )
            .unwrap();
            let home = render_home(&db, 1, 1, &azuranook_opts(Some(doc.clone())))
                .await
                .unwrap();
            assert_eq!(home.status, 200);
            let post = get_post_by_id(&db, 1, post_id).await.unwrap().unwrap();
            let single = render_single(&db, 1, &post, &azuranook_opts(Some(doc.clone())))
                .await
                .unwrap();
            assert_eq!(single.status, 200);
            let search = render_search_page(&db, 1, "test", 1, &azuranook_opts(Some(doc)))
                .await
                .unwrap();
            assert_eq!(search.status, 200);
            for (what, html) in [
                ("home", home.html.as_str()),
                ("single", single.html.as_str()),
                ("search", search.html.as_str()),
            ] {
                // Configured name on every text surface …
                assert!(html.contains("Test Blog"), "{what}: {html}");
                // … and no hard-coded name anywhere. The social
                // hrefs are the original blog's accounts (see the
                // doc comment above), so strip those before the
                // "Azuranook" check.
                assert!(!html.contains("Azura Nook"), "{what}: {html}");
                assert!(!html.contains("Wordless"), "{what}: {html}");
                let without_socials = html
                    .replace("https://www.facebook.com/Azuranook", "")
                    .replace("https://www.instagram.com/Azuranook", "")
                    .replace("https://www.pinterest.com/Azuranook", "")
                    .replace("https://twitter.com/Azuranook", "")
                    .replace("https://www.youtube.com/Azuranook", "");
                assert!(
                    !without_socials.contains("Azuranook"),
                    "{what}: {without_socials}"
                );
            }
            // Title, header search box, logo alt, footer caption,
            // copyright — each surface, on the page that carries it.
            assert!(
                home.html.contains("<title>Home — Test Blog</title>"),
                "{}",
                home.html
            );
            assert!(
                single.html.contains("<title>Test Post — Test Blog</title>"),
                "{}",
                single.html
            );
            assert!(
                home.html.contains(">Search Test Blog</label>"),
                "{}",
                home.html
            );
            assert!(
                home.html
                    .contains("placeholder=\"Search Test Blog&hellip;\""),
                "{}",
                home.html
            );
            assert!(
                home.html.contains("aria-label=\"Search Test Blog\""),
                "{}",
                home.html
            );
            assert!(
                home.html
                    .contains("src=\"/assets/images/azura-nook-header.png\" alt=\"Test Blog\""),
                "{}",
                home.html
            );
            assert!(
                home.html.contains("<h3>Test Blog | Eyes in the Sky</h3>"),
                "{}",
                home.html
            );
            assert!(
                home.html
                    .contains(&format!("Copyright &copy;{} Test Blog", current_year())),
                "{}",
                home.html
            );
            // The search page carries both the header box and the
            // results-page form (fallback body + themed template).
            assert!(
                search.html.contains(">Search Test Blog</label>"),
                "{}",
                search.html
            );
            assert!(
                search
                    .html
                    .contains("<title>Search: test — Test Blog</title>"),
                "{}",
                search.html
            );
        });
    }

    /// Live-seed visual verification (docs/v3/11-azuranook-replica-verify.md):
    /// seeds the DB with the live blog's latest posts (fixture
    /// `tests/fixtures/azuranook-live-seed.json`, fetched from the
    /// Blogger feed 5 Dec 2026 — real titles, dates, labels and
    /// featured images via `_thumbnail_id`), renders home + the
    /// 1 Aug 2024 single post through the real `render_home` /
    /// `render_single` paths with the shipped default layout, and —
    /// when `AZURANOOK_VERIFY_OUT` names a directory — writes the
    /// two pages out for screenshot comparison. The assertions here
    /// are the load-bearing ones; the full 16-item visual checklist
    /// lives in the verify doc, not in this test.
    #[test]
    fn azuranook_live_seed_renders_home_and_single() {
        let seed: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/azuranook-live-seed.json"
        ))
        .expect("live seed fixture parses");
        let db = seeded_db();
        block_on(async {
            // The live blog's own name, so the rendered <title> and
            // logo alt read "Azura Nook", not the harness default.
            db.set_option_raw("blogname", "\"Azura Nook\"").await;
            // Terms: first label is the category, the rest are tags.
            let mut term_ids: std::collections::HashMap<String, i64> =
                std::collections::HashMap::new();
            let mut single_id = 0i64;
            let single_slug = seed["single_slug"].as_str().unwrap();
            for p in seed["posts"].as_array().unwrap() {
                let title = p["title"].as_str().unwrap();
                let slug = p["slug"].as_str().unwrap();
                let date = p["published"].as_str().unwrap();
                let mut attachment = 0i64;
                if let Some(file) = p["featured_file"].as_str() {
                    attachment = db
                        .insert_post(file, "", "", "inherit", file, "attachment", date, 1)
                        .await;
                    db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_wp_attached_file', ?, 1)")
                        .bind(vec![Param::Integer(attachment), Param::Text(format!("az/{file}"))]).run().await.unwrap();
                    db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_wp_attachment_metadata', ?, 1)")
                        .bind(vec![Param::Integer(attachment), Param::Text(format!("{{\"filename\":\"{file}\",\"size\":1000,\"alt\":\"{}\",\"decorative\":false}}", title.replace('"', "")))]).run().await.unwrap();
                }
                let id = db
                    .insert_post(
                        title,
                        p["content_html"].as_str().unwrap(),
                        p["excerpt"].as_str().unwrap(),
                        "publish",
                        slug,
                        "post",
                        date,
                        1,
                    )
                    .await;
                if slug == single_slug {
                    single_id = id;
                }
                if attachment != 0 {
                    db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_thumbnail_id', ?, 1)")
                        .bind(vec![Param::Integer(id), Param::Text(attachment.to_string())]).run().await.unwrap();
                }
                // The seed carries the feed's updated stamp.
                db.prepare("UPDATE wp_posts SET post_modified = ?, post_modified_gmt = ? WHERE ID = ?")
                    .bind(vec![Param::Text(p["updated"].as_str().unwrap().to_string()), Param::Text(p["updated"].as_str().unwrap().to_string()), Param::Integer(id)]).run().await.unwrap();
                for (i, label) in p["labels"].as_array().unwrap().iter().enumerate() {
                    let name = label.as_str().unwrap().to_string();
                    let taxonomy = if i == 0 { "category" } else { "post_tag" };
                    let key = format!("{taxonomy}:{name}");
                    let tt_id = match term_ids.get(&key) {
                        Some(v) => *v,
                        None => {
                            let slug = name
                                .to_lowercase()
                                .replace('&', "and")
                                .replace(' ', "-");
                            let term = db.prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES (?, ?, 0)")
                                .bind(vec![Param::Text(name.clone()), Param::Text(slug)]).run().await.unwrap();
                            let term_id = term.last_row_id.unwrap();
                            let tt = db.prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (?, ?, '', 0, 1)")
                                .bind(vec![Param::Integer(term_id), Param::Text(taxonomy.to_string())]).run().await.unwrap();
                            let tt_id = tt.last_row_id.unwrap();
                            term_ids.insert(key, tt_id);
                            tt_id
                        }
                    };
                    db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order) VALUES (?, ?, 0)")
                        .bind(vec![Param::Integer(id), Param::Integer(tt_id)]).run().await.unwrap();
                }
            }
            assert!(single_id > 0, "single post not seeded");
            let doc = wordless_layouts::LayoutDocument::from_json(
                wordless_themes::AZURANOOK_DEFAULT_LAYOUT_JSON,
            )
            .unwrap();
            let home = render_home(&db, 1, 1, &azuranook_opts(Some(doc.clone())))
                .await
                .unwrap();
            assert_eq!(home.status, 200);
            let post = get_post_by_id(&db, 1, single_id).await.unwrap().unwrap();
            let single = render_single(&db, 1, &post, &azuranook_opts(Some(doc)))
                .await
                .unwrap();
            assert_eq!(single.status, 200);
            // Load-bearing assertions: the single is the 1 Aug 2024
            // Entertainment post with the long-format byline.
            assert!(single.html.contains("Thursday, August 1, 2024"), "{}", single.html);
            assert!(single.html.contains("Related Updates"), "{}", single.html);
            assert!(
                !single.html.contains("class=\"az-hero\""),
                "single must not contain the hero"
            );
            assert!(home.html.contains("class=\"az-hero\""), "{}", home.html);
            if let Ok(out) = std::env::var("AZURANOOK_VERIFY_OUT") {
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(format!("{out}/home.html"), &home.html).unwrap();
                std::fs::write(format!("{out}/single.html"), &single.html).unwrap();
            }
        });
    }

    #[test]
    fn resolve_path_resolves_search_label_to_category() {
        // Gap 5's label URLs: /search/label/<label> resolves to the
        // category of that (slugified) name, or not-found.
        let db = seeded_db();
        block_on(async {
            db.prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES ('Health & Fitness', 'health-fitness', 0)")
                .bind(vec![]).run().await.unwrap();
            db.prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (1, 'category', '', 0, 1)")
                .bind(vec![]).run().await.unwrap();
            assert!(matches!(
                resolve_path(&db, 1, "/search/label/Health%20%26%20Fitness")
                    .await
                    .unwrap(),
                ResolvedPath::Term(_)
            ));
            assert_eq!(
                resolve_path(&db, 1, "/search/label/Nope").await.unwrap(),
                ResolvedPath::NotFound
            );
        });
    }

    #[test]
    fn single_post_renders_editorial_furniture_and_comments_once() {
        // Three posts in one category, an author with a bio, a
        // modified date after the publish date, and one approved
        // comment: the themed single page must show the byline,
        // reading time, updated date, share row, author box, related
        // posts and older/newer nav — and the comments exactly once,
        // in place, never duplicated after the footer.
        let db = seeded_db();
        block_on(async {
            db.prepare("CREATE TABLE IF NOT EXISTS wp_users (ID INTEGER PRIMARY KEY AUTOINCREMENT, user_login TEXT NOT NULL DEFAULT '', user_pass TEXT NOT NULL DEFAULT '', user_nicename TEXT NOT NULL DEFAULT '', user_email TEXT NOT NULL DEFAULT '', user_url TEXT NOT NULL DEFAULT '', user_registered TEXT NOT NULL DEFAULT '', user_activation_key TEXT NOT NULL DEFAULT '', user_status INTEGER NOT NULL DEFAULT 0, display_name TEXT NOT NULL DEFAULT '')")
                .bind(vec![]).run().await.unwrap();
            db.prepare("CREATE TABLE IF NOT EXISTS wp_usermeta (umeta_id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL DEFAULT 0, meta_key TEXT, meta_value TEXT)")
                .bind(vec![]).run().await.unwrap();
            db.prepare("INSERT INTO wp_users (ID, user_login, user_pass, user_nicename, user_email, user_registered, display_name) VALUES (1, 'ada', 'x', 'ada', 'ada@example.com', '2026-01-01', 'Ada Lovelace')")
                .bind(vec![]).run().await.unwrap();
            db.prepare("INSERT INTO wp_usermeta (user_id, meta_key, meta_value) VALUES (1, 'description', 'Writes about computing.')")
                .bind(vec![]).run().await.unwrap();
            let older = db.insert_post("Older post", "Body", "", "publish", "older-post", "post", "2026-11-17T00:00:00.000Z", 1).await;
            let body_250 = format!("<!-- wp:paragraph --><p>{}</p><!-- /wp:paragraph -->", "word ".repeat(250));
            let current = db.insert_post("Current post", &body_250, "Intro.", "publish", "current-post", "post", "2026-11-19T00:00:00.000Z", 1).await;
            let newer = db.insert_post("Newer post", "Body", "", "publish", "newer-post", "post", "2026-11-21T00:00:00.000Z", 1).await;
            db.prepare("UPDATE wp_posts SET post_modified = '2026-11-20T00:00:00.000Z', comment_count = 1 WHERE ID = ?")
                .bind(vec![Param::Integer(current)]).run().await.unwrap();
            db.prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES ('News', 'news', 0)")
                .bind(vec![]).run().await.unwrap();
            let tt = db.prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (1, 'category', '', 0, 3)")
                .bind(vec![]).run().await.unwrap();
            let tt_id = tt.last_row_id.unwrap();
            for id in [older, current, newer] {
                db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order) VALUES (?, ?, 0)")
                    .bind(vec![Param::Integer(id), Param::Integer(tt_id)]).run().await.unwrap();
            }
            db.prepare("INSERT INTO wp_comments (comment_post_ID, comment_author, comment_content, comment_approved, comment_date, comment_parent, site_id) VALUES (?, 'Bo', 'First!', '1', '2026-11-19T01:00:00.000Z', 0, 1)")
                .bind(vec![Param::Integer(current)]).run().await.unwrap();
            let mut files: BTreeMap<String, String> = BTreeMap::new();
            files.insert(
                "theme.json".to_string(),
                wordless_themes::registry::DEFAULT_THEME_JSON.to_string(),
            );
            files.insert("parts/header.html".to_string(), "<header><!-- wp:site-title /--></header>".to_string());
            files.insert("parts/footer.html".to_string(), "<footer><p>Footer</p></footer>".to_string());
            files.insert("templates/single.html".to_string(), "<!-- wp:template-part {\"slug\":\"header\"} /--><!-- wp:post-title {\"level\":1} /--><!-- wp:post-meta /--><!-- wp:post-content /--><!-- wp:post-terms {\"term\":\"category\",\"className\":\"wl-term-chips\"} /--><!-- wp:post-share /--><!-- wp:post-author /--><!-- wp:post-related /--><!-- wp:post-navigation /--><!-- wp:post-comments /--><!-- wp:template-part {\"slug\":\"footer\"} /-->".to_string());
            let opts = RenderOptions {
                theme: Some(ThemeView {
                    kind: "block".to_string(),
                    files,
                    stylesheet_hash: "abc123".to_string(),
                }),
                ..opts()
            };
            let post = get_post_by_id(&db, 1, current).await.unwrap().unwrap();
            let page = render_single(&db, 1, &post, &opts).await.unwrap();
            assert_eq!(page.status, 200);
            let html = &page.html;
            assert!(html.contains("<a class=\"wl-byline-author\" href=\"/author/ada\">Ada Lovelace</a>"), "{html}");
            assert!(html.contains("2 min read"), "{html}");
            assert!(html.contains("Last Updated <time datetime=\"2026-11-20T00:00:00.000Z\">November 20, 2026</time>"), "{html}");
            assert!(html.contains("<a class=\"wl-meta-comments\" href=\"#comments\">1 comment</a>"), "{html}");
            assert!(html.contains("<div class=\"wp-block-post-terms wl-term-chips\"><a href=\"/category/news\">News</a></div>"), "{html}");
            assert!(html.contains("twitter.com/intent/tweet"), "{html}");
            assert!(html.contains("<h2>Written by <a href=\"/author/ada\">Ada Lovelace</a></h2>"), "{html}");
            assert!(html.contains("Writes about computing."), "{html}");
            assert!(html.contains("<h3>Keep reading</h3>"), "{html}");
            assert!(html.contains("<a href=\"/older-post\">Older post</a>"), "{html}");
            assert!(html.contains("<a href=\"/newer-post\">Newer post</a>"), "{html}");
            assert!(html.contains("<span class=\"wl-post-nav-label\">Older post</span>"), "{html}");
            assert!(html.contains("<span class=\"wl-post-nav-label\">Newer post</span>"), "{html}");
            assert!(html.contains("First!"), "{html}");
            // Comments in place, exactly once — never also after the footer.
            assert_eq!(html.matches("id=\"comments\"").count(), 1, "{html}");
            // No undeclared-region flags for the after-content blocks:
            // the theme's single-post layout declares that region.
            assert!(!html.contains("layout_region_undeclared"), "{html}");
        });
    }

    // Ads (docs/v3/10-ads-contract.md §3, §6): pages render their
    // units in the right placements, labelled, with reserved space,
    // and no third-party script anywhere.
    fn ads_unit(
        id: i64,
        placement: wordless_ads::Placement,
        network: wordless_ads::Network,
        slot: &str,
        format: wordless_ads::AdFormat,
    ) -> wordless_ads::AdUnit {
        wordless_ads::AdUnit {
            id,
            site_id: 1,
            name: format!("Test {placement:?}"),
            placement,
            network,
            slot: slot.to_string(),
            format,
            width: None,
            height: None,
            layout_key: String::new(),
            custom_code: String::new(),
            script_url: String::new(),
            house_image_url: String::new(),
            house_link_url: String::new(),
            house_alt: String::new(),
            after_paragraphs: None,
            every_n: None,
            show_on: "all".to_string(),
            enabled: true,
            house_clicks: 0,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn ads_opts() -> RenderOptions {
        use wordless_ads::{AdFormat, AdSettings, AdsPageContext, ConsentMode, ConsentState, Network, Placement};
        let mut settings = AdSettings::default();
        settings.adsense_publisher_id = "ca-pub-1234567890123456".to_string();
        settings.consent_mode = ConsentMode::Off;
        let units = vec![
            ads_unit(1, Placement::Header, Network::Adsense, "111", AdFormat::Responsive),
            ads_unit(2, Placement::InContent, Network::Adsense, "222", AdFormat::InArticle),
            ads_unit(3, Placement::Footer, Network::Adsense, "333", AdFormat::Responsive),
            ads_unit(4, Placement::Sidebar, Network::Adsense, "444", AdFormat::Responsive),
            ads_unit(5, Placement::InFeed, Network::Adsense, "555", AdFormat::InFeed),
        ];
        let mut units = units;
        // Per-unit override (site default is every 5): the in-feed
        // unit goes after every 3rd post.
        units[4].every_n = Some(3);
        let mut o = RenderOptions::default();
        o.ads = Some(AdsPageContext {
            settings,
            units,
            consent: ConsentState::Unknown,
        });
        o
    }

    #[test]
    fn single_post_with_ads_renders_units_in_the_right_places() {
        let db = seeded_db();
        block_on(async {
            let id = db
                .insert_post(
                    "Six paragraphs",
                    "<p>One</p><p>Two</p><p>Three</p><p>Four</p><p>Five</p><p>Six</p>",
                    "",
                    "publish",
                    "six-paragraphs",
                    "post",
                    "2026-11-19T00:00:00.000Z",
                    1,
                )
                .await;
            let post = get_post_by_id(&db, 1, id).await.unwrap().unwrap();
            let page = render_single(&db, 1, &post, &ads_opts()).await.unwrap();
            let html = &page.html;
            // Head: the client config meta, and nothing else ad-like.
            assert!(html.contains("wl-ads-config"), "{html}");
            // No inline script (ads activate through /wl-client.js),
            // and the only script src is the client script itself.
            assert!(!html.contains("<script>"), "{html}");
            assert_eq!(html.matches("<script src=").count(), 1, "{html}");
            // Every unit renders, labelled, with its slot and its
            // reserved space — and the right unit in the right place.
            for slot in ["111", "222", "333", "444"] {
                assert!(html.contains(&format!("data-ad-slot=\"{slot}\"")), "{html}");
            }
            assert_eq!(html.matches("Advertisement").count(), 4, "{html}");
            let header_at = html.find("data-ad-slot=\"111\"").unwrap();
            let article_at = html.find("<article>").unwrap();
            assert!(header_at < article_at, "header ad sits above the article");
            let in_content_at = html.find("data-ad-slot=\"222\"").unwrap();
            assert_eq!(html[..in_content_at].matches("</p>").count(), 3, "in-content ad after paragraph 3");
            let footer_at = html.find("data-ad-slot=\"333\"").unwrap();
            let article_end = html.find("</article>").unwrap();
            assert!(footer_at > article_end, "footer ad sits below the article");
            // The sidebar unit renders even with no sidebar widgets.
            assert!(html.contains("data-ad-slot=\"444\""), "{html}");
            assert!(html.contains("wl-ad--sidebar"), "{html}");
        });
    }

    #[test]
    fn home_with_ads_renders_in_feed_between_posts() {
        let db = seeded_db();
        block_on(async {
            for i in 1..=6 {
                db.insert_post(
                    &format!("Post {i}"),
                    "Body",
                    "",
                    "publish",
                    &format!("post-{i}"),
                    "post",
                    "2026-11-19T00:00:00.000Z",
                    1,
                )
                .await;
            }
            let page = render_home(&db, 1, 1, &ads_opts()).await.unwrap();
            let html = &page.html;
            // In-feed unit (slot 555) after the 3rd list item; header
            // and footer units present; no in-content unit on a list.
            let feed_at = html.find("data-ad-slot=\"555\"").unwrap();
            // Count list items from the post list itself — the nav
            // above it has <li> items of its own.
            let list_at = html.find("<ul class=\"post-list\">").unwrap();


            assert_eq!(html[list_at..feed_at].matches("</li>").count(), 3, "{html}");
            assert!(html.contains("data-ad-slot=\"111\""), "{html}");
            assert!(html.contains("data-ad-slot=\"333\""), "{html}");
            assert!(!html.contains("data-ad-slot=\"222\""), "{html}");
            assert!(!html.contains("<script>"), "{html}");
            assert_eq!(html.matches("<script src=").count(), 1, "{html}");
        });
    }

    #[test]
    fn ads_off_renders_exactly_like_before() {
        let db = seeded_db();
        block_on(async {
            db.insert_post(
                "Plain",
                "<p>One</p><p>Two</p><p>Three</p><p>Four</p>",
                "",
                "publish",
                "plain",
                "post",
                "2026-11-19T00:00:00.000Z",
                1,
            )
            .await;
            let page = render_home(&db, 1, 1, &opts()).await.unwrap();
            assert!(!page.html.contains("Advertisement"), "{}", page.html);
            assert!(!page.html.contains("wl-ads-config"), "{}", page.html);
            assert!(!page.html.contains("wl-ad"), "{}", page.html);
        });
    }

    #[test]
    fn not_found_page_v1_vector() {
        let db = seeded_db();
        block_on(async {
            let page = render_not_found(&db, 1, &opts()).await.unwrap();
            assert_eq!(page.status, 404);
            assert!(page.html.contains("Page not found"), "{}", page.html);
            assert!(page.html.contains("href=\"/\""), "{}", page.html);
        });
    }

    #[test]
    fn themed_home_matches_v1_for_same_content() {
        // Active block theme (default-theme home.html + header/footer
        // parts): the themed home must list the post with a linked
        // title and carry the /theme.css?v=<hash> link.
        let db = seeded_db();
        block_on(async {
            db.insert_post(
                "Hello",
                "<!-- wp:paragraph --><p>Body</p><!-- /wp:paragraph -->",
                "Intro.",
                "publish",
                "hello",
                "post",
                "2026-11-19T00:00:00.000Z",
                1,
            )
            .await;
            let mut files: BTreeMap<String, String> = BTreeMap::new();
            files.insert("parts/header.html".to_string(), "<!-- wp:group {\"tagName\":\"header\"} --><header><!-- wp:site-title /--><!-- wp:navigation /--></header><!-- /wp:group -->".to_string());
            files.insert("parts/footer.html".to_string(), "<!-- wp:paragraph --><p>Powered by <a href=\"/admin\">Wordless</a></p><!-- /wp:paragraph -->".to_string());
            files.insert("templates/home.html".to_string(), "<!-- wp:template-part {\"slug\":\"header\"} /--><!-- wp:query --><!-- wp:post-template --><!-- wp:post-title {\"level\":2,\"isLink\":true} /--><!-- wp:post-excerpt /--><!-- /wp:post-template --><!-- /wp:query --><!-- wp:template-part {\"slug\":\"footer\"} /-->".to_string());
            let opts = RenderOptions {
                theme: Some(ThemeView {
                    kind: "block".to_string(),
                    files,
                    stylesheet_hash: "abc123".to_string(),
                }),
                seo: None,
                preview_token: None,
                converter: None,
                woo_client: None,
                layout_choice: None,
                theme_sidebar_default: None,
                header_footer: None,
                layout_document: None,
                site_id: 1,
                request_base_url: None,
                theme_dark: None,
                viewer: Viewer::anonymous(),
                plugin_fallback_template: None,
                ads: None,
            };
            let page = render_home(&db, 1, 1, &opts).await.unwrap();
            assert!(
                page.html
                    .contains("<link rel=\"stylesheet\" href=\"/theme.css?v=abc123\">"),
                "{}",
                page.html
            );
            assert!(
                page.html.contains(
                    "<h2 class=\"wp-block-post-title\"><a href=\"/hello\">Hello</a></h2>"
                ),
                "{}",
                page.html
            );
            assert!(
                page.html
                    .contains("<p class=\"wp-block-post-excerpt\">Intro.</p>"),
                "{}",
                page.html
            );
            assert!(
                page.html
                    .contains("<h1 class=\"wp-block-site-title\"><a href=\"/\">Wordless</a></h1>"),
                "{}",
                page.html
            );
        });
    }

    #[test]
    fn resolve_path_covers_v1_resolution_order() {
        let db = seeded_db();
        block_on(async {
            let id = db
                .insert_post(
                    "Hello",
                    "Body",
                    "",
                    "publish",
                    "hello",
                    "post",
                    "2026-11-19T00:00:00.000Z",
                    1,
                )
                .await;
            // Term archive.
            db.prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES ('News', 'news', 0)")
                .bind(vec![])
                .run()
                .await
                .unwrap();
            let tt = db.prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (1, 'category', '', 0, 1)")
                .bind(vec![]).run().await.unwrap();
            let tt_id = tt.last_row_id.unwrap();
            db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order) VALUES (?, ?, 0)")
                .bind(vec![Param::Integer(id), Param::Integer(tt_id)]).run().await.unwrap();
            // Redirect for the old slug.
            db.prepare("INSERT INTO wl_redirects (old_path, new_path, post_id, created_at) VALUES ('/old-hello', '/hello', ?, '2026-11-19T00:00:00.000Z')")
                .bind(vec![Param::Integer(id)]).run().await.unwrap();

            assert_eq!(resolve_path(&db, 1, "/").await.unwrap(), ResolvedPath::Home);
            assert!(matches!(
                resolve_path(&db, 1, "/hello").await.unwrap(),
                ResolvedPath::Post(_)
            ));
            assert!(matches!(
                resolve_path(&db, 1, "/2026/11/19/hello").await.unwrap(),
                ResolvedPath::Post(_)
            ));
            assert!(matches!(
                resolve_path(&db, 1, "/2026/11").await.unwrap(),
                ResolvedPath::DateArchive {
                    year: 2026,
                    month: Some(11)
                }
            ));
            assert!(matches!(
                resolve_path(&db, 1, "/2026").await.unwrap(),
                ResolvedPath::DateArchive {
                    year: 2026,
                    month: None
                }
            ));
            assert!(matches!(
                resolve_path(&db, 1, "/category/news").await.unwrap(),
                ResolvedPath::Term(_)
            ));
            assert_eq!(
                resolve_path(&db, 1, "/old-hello").await.unwrap(),
                ResolvedPath::Redirect("/hello".to_string())
            );
            assert_eq!(
                resolve_path(&db, 1, "/nope").await.unwrap(),
                ResolvedPath::NotFound
            );
            assert_eq!(
                resolve_path(&db, 1, "/category/nope").await.unwrap(),
                ResolvedPath::NotFound
            );
            // Dated URL with the wrong date does not hijack the slug.
            assert_eq!(
                resolve_path(&db, 1, "/2020/01/01/hello").await.unwrap(),
                ResolvedPath::NotFound
            );
        });
    }

    #[test]
    fn search_and_term_archive_render() {
        let db = seeded_db();
        block_on(async {
            let id = db
                .insert_post(
                    "Wolf Guide",
                    "Body about wolves",
                    "",
                    "publish",
                    "wolf-guide",
                    "post",
                    "2026-11-19T00:00:00.000Z",
                    1,
                )
                .await;
            db.insert_post(
                "Other",
                "Nothing relevant",
                "",
                "publish",
                "other",
                "post",
                "2026-11-19T00:00:00.000Z",
                1,
            )
            .await;
            let page = render_search_page(&db, 1, "wolves", 1, &opts()).await.unwrap();
            assert!(page.html.contains("Wolf Guide"), "{}", page.html);
            assert!(!page.html.contains(">Other<"), "{}", page.html);
            assert!(page.html.contains("1 result."), "{}", page.html);
            // Search with no query term match still renders.
            let page = render_search_page(&db, 1, "zzz-no-match", 1, &opts())
                .await
                .unwrap();
            assert!(page.html.contains("0 results."), "{}", page.html);

            db.prepare("INSERT INTO wp_terms (name, slug, term_group) VALUES ('News', 'news', 0)")
                .bind(vec![])
                .run()
                .await
                .unwrap();
            let tt = db.prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count) VALUES (1, 'category', 'Site news', 0, 1)")
                .bind(vec![]).run().await.unwrap();
            let tt_id = tt.last_row_id.unwrap();
            db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order) VALUES (?, ?, 0)")
                .bind(vec![Param::Integer(id), Param::Integer(tt_id)]).run().await.unwrap();
            let term = get_term_by_taxonomy_id(&db, 1, tt_id).await.unwrap().unwrap();
            let page = render_term_archive(&db, 1, &term, 1, &opts()).await.unwrap();
            assert!(page.html.contains("Category: News"), "{}", page.html);
            assert!(page.html.contains("Site news"), "{}", page.html);
            assert!(page.html.contains("Wolf Guide"), "{}", page.html);
        });
    }

    #[test]
    fn elementor_posts_render_block_content_only() {
        let db = seeded_db();
        block_on(async {
            let id = db
                .insert_post(
                    "Built",
                    "<!-- wp:paragraph --><p>Block body</p><!-- /wp:paragraph -->",
                    "",
                    "publish",
                    "built",
                    "post",
                    "2026-11-19T00:00:00.000Z",
                    1,
                )
                .await;
            db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value) VALUES (?, '_elementor_data', '[{\"id\":\"abc\",\"elements\":[]} ]')")
                .bind(vec![Param::Integer(id)]).run().await.unwrap();
            assert!(has_elementor_data(&db, 1, id).await.unwrap());
            let post = get_post_by_id(&db, 1, id).await.unwrap().unwrap();
            // P2: block content renders; the Elementor sections do not.
            assert_eq!(
                render_post_content(&db, 1, &post, None).await.unwrap(),
                "<p>Block body</p>"
            );
            let page = render_single(&db, 1, &post, &opts()).await.unwrap();
            assert!(page.html.contains("<p>Block body</p>"), "{}", page.html);
            assert!(!ELEMENTOR_GAP.is_empty());
        });
    }

    #[test]
    fn comments_thread_and_share_links() {
        let db = seeded_db();
        block_on(async {
            let id = db
                .insert_post(
                    "Talk",
                    "Body",
                    "",
                    "publish",
                    "talk",
                    "post",
                    "2026-11-19T00:00:00.000Z",
                    1,
                )
                .await;
            db.prepare("INSERT INTO wp_comments (comment_post_ID, comment_author, comment_content, comment_approved, comment_date, comment_parent) VALUES (?, 'Ada', 'First!', '1', '2026-11-19T01:00:00.000Z', 0)")
                .bind(vec![Param::Integer(id)]).run().await.unwrap();
            db.prepare("INSERT INTO wp_comments (comment_post_ID, comment_author, comment_content, comment_approved, comment_date, comment_parent) VALUES (?, 'Bo', 'Reply', '1', '2026-11-19T02:00:00.000Z', 1)")
                .bind(vec![Param::Integer(id)]).run().await.unwrap();
            db.prepare("INSERT INTO wp_comments (comment_post_ID, comment_author, comment_content, comment_approved, comment_date, comment_parent) VALUES (?, 'Cy', 'Pending', '0', '2026-11-19T03:00:00.000Z', 0)")
                .bind(vec![Param::Integer(id)]).run().await.unwrap();
            let threaded = list_approved_threaded(&db, 1, id).await.unwrap();
            assert_eq!(threaded.len(), 1);
            assert_eq!(threaded[0].children.len(), 1);
            assert_eq!(threaded[0].children[0].author, "Bo");
            assert_eq!(threaded[0].children[0].content, "Reply");
            let post = get_post_by_id(&db, 1, id).await.unwrap().unwrap();
            let page = render_single(&db, 1, &post, &opts()).await.unwrap();
            assert!(page.html.contains("Comments (1)"), "{}", page.html);
            assert!(
                page.html.contains("twitter.com/intent/tweet"),
                "{}",
                page.html
            );
            // Permalink structures.
            let plain = post_url_with_structure(&post, "plain");
            assert_eq!(plain, format!("/?p={id}"));
            assert_eq!(
                post_url_with_structure(&post, "day-name"),
                "/2026/11/19/talk"
            );
            assert_eq!(term_url("category", "news"), "/category/news");
            assert_eq!(term_url("post_tag", "x"), "/post_tag/x");
        });
    }

    // Layouts (Package B, docs/v3/05-layout-contract.md).

    fn theme_json_with_layouts() -> String {
        serde_json::json!({
            "settings": { "layout": { "contentSize": "720px", "wideSize": "1140px" } },
            "wordless": { "layouts": [
                { "slug": "single-post", "name": "Single Post", "kinds": ["single"],
                  "template": "single.html",
                  "regions": ["header", "content", "sidebar-right", "after-content", "footer"],
                  "width": "narrow" },
                { "slug": "landing", "name": "Landing", "kinds": ["page"],
                  "template": "page.html",
                  "regions": ["header", "hero", "content", "footer"],
                  "width": "full" }
            ]}
        })
        .to_string()
    }

    #[test]
    fn layout_shell_renders_sidebar_right_narrow_and_footer_year() {
        let layouts = wordless_layouts::kernel_default_layouts();
        let layout = layouts.iter().find(|l| l.slug == "single-post").unwrap();
        let mut hf = HeaderFooterConfig::default();
        hf.announcement_bar = Some(wordless_layouts::AnnouncementBar {
            text: "Admissions open".to_string(),
            url: Some("/school/admissions".to_string()),
        });
        hf.buttons = vec![wordless_layouts::HeaderButton {
            label: "Apply".to_string(),
            url: "/school/admissions".to_string(),
        }];
        let html = layout_page(
            "Hello",
            "Wordless",
            "Tagline",
            &[],
            "<article><h1>Hello</h1></article>",
            None,
            None,
            layout,
            &hf,
            None,
            Some("<section><h2>Recent posts</h2></section>"),
            &[],
            &[],
        );
        // Region order matches the diagram: header, content, sidebar, footer.
        let order = ["data-wl-region=\"header\"", "data-wl-region=\"content\"",
            "data-wl-region=\"sidebar-right\"", "data-wl-region=\"footer\""];
        let mut last = 0;
        for marker in order {
            let pos = html.find(marker).unwrap_or_else(|| panic!("{marker} missing in {html}"));
            assert!(pos >= last, "{marker} out of order");
            last = pos;
        }
        assert!(html.contains("class=\"wl-layout wl-layout--sidebar-right wl-layout--width-narrow\""), "{html}");
        assert!(html.contains("data-wl-layout=\"single-post\""), "{html}");
        assert!(html.contains("@media (min-width:1024px)"), "{html}");
        assert!(html.contains("max-width:720px"), "{html}");
        assert!(html.contains("Admissions open"), "{html}");
        assert!(html.contains(">Apply</a>"), "{html}");
        assert!(html.contains("role=\"search\""), "{html}");
        assert!(html.contains(&format!("© {} Wordless", current_year())), "{html}");
        // Zero JavaScript in the shell.
        assert!(!html.contains("<script"), "{html}");
        // Phone-first: no grid before the desktop media query.
        let first_media = html.find("@media").unwrap();
        assert!(!html[..first_media].contains("grid-template-columns"), "{html}");
    }

    #[test]
    fn layout_shell_without_sidebar_and_search_off() {
        let layouts = wordless_layouts::kernel_default_layouts();
        let layout = layouts.iter().find(|l| l.slug == "page").unwrap();
        let mut hf = HeaderFooterConfig::default();
        hf.show_search = false;
        let html = layout_page(
            "About", "Wordless", "", &[], "<article>About</article>",
            None, None, layout, &hf, None, None, &[], &[],
        );
        assert!(!html.contains("<aside"), "{html}");
        assert!(!html.contains("role=\"search\""), "{html}");
        assert!(html.contains("wl-layout--sidebar-none wl-layout--width-narrow"), "{html}");
    }

    #[test]
    fn resolve_page_layout_prefers_stored_choice_then_kind_default() {
        let mut files: BTreeMap<String, String> = BTreeMap::new();
        files.insert("theme.json".to_string(), theme_json_with_layouts());
        let mut opts = RenderOptions {
            theme: Some(ThemeView {
                kind: "block".to_string(),
                files,
                stylesheet_hash: "x".to_string(),
            }),
            ..RenderOptions::default()
        };
        // No choice: kind default for a page is the landing layout
        // (the fixture's only layout covering "page").
        let resolved = resolve_page_layout(&opts, "page");
        assert_eq!(resolved.layout.slug, "landing");
        // Stored choice wins.
        opts.layout_choice = Some(r#"{"layout":"landing","sidebar":"right","width":"wide"}"#.to_string());
        let resolved = resolve_page_layout(&opts, "page");
        assert_eq!(resolved.layout.slug, "landing");
        assert_eq!(resolved.layout.sidebar(), SidebarSide::Right);
        // Unknown stored slug: kind default, never unstyled.
        opts.layout_choice = Some(r#"{"layout":"gone"}"#.to_string());
        let resolved = resolve_page_layout(&opts, "page");
        assert_eq!(resolved.layout.slug, "landing");
        assert!(!resolved.warnings.is_empty());
        // Theme pack: the theme's customizer sidebar_position is
        // the site-wide default — it applies when the page stores no
        // sidebar choice, and a stored choice still wins over it.
        opts.layout_choice = None;
        opts.theme_sidebar_default = Some(SidebarSide::Left);
        let resolved = resolve_page_layout(&opts, "page");
        assert_eq!(resolved.layout.sidebar(), SidebarSide::Left);
        opts.layout_choice = Some(r#"{"sidebar":"right"}"#.to_string());
        let resolved = resolve_page_layout(&opts, "page");
        assert_eq!(resolved.layout.sidebar(), SidebarSide::Right);
        opts.theme_sidebar_default = Some(SidebarSide::None);
        let resolved = resolve_page_layout(&opts, "page");
        assert_eq!(resolved.layout.sidebar(), SidebarSide::Right);
        opts.layout_choice = None;
        let resolved = resolve_page_layout(&opts, "page");
        assert_eq!(resolved.layout.sidebar(), SidebarSide::None);
        opts.theme_sidebar_default = None;
        // Garbage choice: kind default.
        opts.layout_choice = Some("not json".to_string());
        assert_eq!(resolve_page_layout(&opts, "page").layout.slug, "landing");
    }

    #[test]
    fn finish_page_flags_undeclared_template_part() {
        let db = seeded_db();
        block_on(async {
            let id = db.insert_post(
                "Hello",
                "<!-- wp:paragraph --><p>Body</p><!-- /wp:paragraph -->",
                "Intro.",
                "publish",
                "hello",
                "post",
                "2026-11-19T00:00:00.000Z",
                1,
            )
            .await;
            let mut files: BTreeMap<String, String> = BTreeMap::new();
            files.insert("theme.json".to_string(), theme_json_with_layouts());
            files.insert("parts/header.html".to_string(), "<header>Head</header>".to_string());
            files.insert("parts/footer.html".to_string(), "<footer>Foot</footer>".to_string());
            files.insert(
                "parts/promo.html".to_string(),
                "<section>Promo</section>".to_string(),
            );
            files.insert(
                "templates/single.html".to_string(),
                "<!-- wp:template-part {\"slug\":\"header\"} /--><!-- wp:template-part {\"slug\":\"promo\"} /--><!-- wp:post-title {\"level\":1} /--><!-- wp:post-content /--><!-- wp:template-part {\"slug\":\"footer\"} /-->".to_string(),
            );
            let opts = RenderOptions {
                theme: Some(ThemeView {
                    kind: "block".to_string(),
                    files,
                    stylesheet_hash: "abc123".to_string(),
                }),
                ..RenderOptions::default()
            };
            let post = get_post_by_id(&db, 1, id).await.unwrap().unwrap();
            let page = render_single(&db, 1, &post, &opts).await.unwrap();
            assert!(
                page.html.contains(
                    "<!-- wordless-layout: undeclared region \"promo\" in template \"single.html\" (layout \"single-post\") -->"
                ),
                "{}",
                page.html
            );
            // The page still renders — a flag is never a blank page.
            assert!(page.html.contains("Hello"), "{}", page.html);
            assert!(page.html.contains("Promo"), "{}", page.html);
        });
    }

    #[test]
    fn finish_page_falls_back_to_layout_shell_without_a_template() {
        let db = seeded_db();
        block_on(async {
            let id = db.insert_post(
                "About",
                "<!-- wp:paragraph --><p>About body</p><!-- /wp:paragraph -->",
                "",
                "publish",
                "about",
                "page",
                "2026-11-19T00:00:00.000Z",
                1,
            )
            .await;
            // Classic theme: no block templates, so the kernel layout
            // shell renders — with the stored right-sidebar choice.
            let mut files: BTreeMap<String, String> = BTreeMap::new();
            files.insert("theme.json".to_string(), theme_json_with_layouts());
            files.insert("style.css".to_string(), "/* Theme Name: Classic */".to_string());
            let opts = RenderOptions {
                theme: Some(ThemeView {
                    kind: "classic".to_string(),
                    files,
                    stylesheet_hash: "cls1".to_string(),
                }),
                layout_choice: Some(
                    r#"{"layout":"landing","sidebar":"right","width":"wide"}"#.to_string(),
                ),
                ..RenderOptions::default()
            };
            let post = get_post_by_id(&db, 1, id).await.unwrap().unwrap();
            let page = render_page(&db, 1, &post, &opts).await.unwrap();
            assert!(page.html.contains("data-wl-layout=\"landing\""), "{}", page.html);
            assert!(page.html.contains("wl-layout--sidebar-right"), "{}", page.html);
            assert!(page.html.contains("wl-layout--width-wide"), "{}", page.html);
            assert!(page.html.contains("max-width:1140px"), "{}", page.html);
            assert!(page.html.contains("About body"), "{}", page.html);
            // Budgets (05 §11 + P0): the shell ships no external JS
            // except Kernel 3's PWA client script (/wl-client.js,
            // ~0.7 KB — service-worker registration + search
            // suggestions), inside the 50 KB JS budget. No inline
            // <script> either — the v1 vector test asserts that, so
            // the registration lives in the external script, not
            // inline. (An earlier revision of this test asserted
            // zero external JS and an earlier pwa_head_tags shipped
            // the registration inline; both cannot hold with PWA, so
            // the assertion is the budget rule, not zero JS.)
            assert!(!page.html.contains("<script>"), "{}", page.html);
            assert_eq!(page.html.matches("<script src=").count(), 1, "{}", page.html);
            assert!(
                page.html.contains("<script src=\"/wl-client.js\" defer></script>"),
                "{}",
                page.html
            );
        });
    }

    /// Seed a `nav_menu` term + items straight into the test DB.
    /// Returns (term_taxonomy_id, item ids in insertion order).
    async fn seed_menu(db: &SqliteDb, items: &[(&str, &str, i64, i64, Option<&str>, Option<&str>)]) -> (i64, Vec<i64>) {
        // items: (title, url, parent_index+1 (0 = top), order, visibility_json, mega_json)
        let term_id = db
            .prepare("INSERT INTO wp_terms (name, slug, site_id) VALUES ('Main', 'main', 1)")
            .run()
            .await
            .expect("term")
            .last_row_id
            .unwrap();
        let tt_id = db
            .prepare("INSERT INTO wp_term_taxonomy (term_id, taxonomy, description, parent, count, site_id) VALUES (?, 'nav_menu', '', 0, 0, 1)")
            .bind(vec![Param::Integer(term_id)])
            .run()
            .await
            .expect("taxonomy")
            .last_row_id
            .unwrap();
        let mut ids: Vec<i64> = Vec::new();
        for (title, url, parent_idx, order, visibility, mega) in items {
            let parent_id = if *parent_idx == 0 { 0 } else { ids[(parent_idx - 1) as usize] };
            let id = db
                .prepare("INSERT INTO wp_posts (post_author, post_date, post_date_gmt, post_content, post_title, post_status, post_name, post_modified, post_modified_gmt, post_parent, post_type, menu_order, site_id) VALUES (0, '2026-12-04', '2026-12-04', '', ?, 'publish', '', '2026-12-04', '2026-12-04', ?, 'nav_menu_item', ?, 1)")
                .bind(vec![
                    Param::Text(title.to_string()),
                    Param::Integer(parent_id),
                    Param::Integer(*order),
                ])
                .run()
                .await
                .expect("item")
                .last_row_id
                .unwrap();
            for (key, value) in [
                ("_menu_item_type", "custom"),
                ("_menu_item_url", url),
                ("_menu_item_object", ""),
                ("_menu_item_object_id", "0"),
            ] {
                db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, ?, ?, 1)")
                    .bind(vec![Param::Integer(id), Param::Text(key.to_string()), Param::Text(value.to_string())])
                    .run()
                    .await
                    .expect("meta");
            }
            if let Some(v) = visibility {
                db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_menu_item_visibility', ?, 1)")
                    .bind(vec![Param::Integer(id), Param::Text(v.to_string())])
                    .run()
                    .await
                    .expect("visibility meta");
            }
            if let Some(m) = mega {
                db.prepare("INSERT INTO wp_postmeta (post_id, meta_key, meta_value, site_id) VALUES (?, '_menu_item_mega', ?, 1)")
                    .bind(vec![Param::Integer(id), Param::Text(m.to_string())])
                    .run()
                    .await
                    .expect("mega meta");
            }
            db.prepare("INSERT INTO wp_term_relationships (object_id, term_taxonomy_id, term_order, site_id) VALUES (?, ?, 0, 1)")
                .bind(vec![Param::Integer(id), Param::Integer(tt_id)])
                .run()
                .await
                .expect("link");
            ids.push(id);
        }
        db.set_option_raw(
            "nav_menu_locations",
            &format!("{{\"header\":{tt_id},\"mobile\":{tt_id},\"footer\":{tt_id}}}"),
        )
        .await;
        (tt_id, ids)
    }

    #[test]
    fn nav_tree_mega_and_visibility_render_for_each_viewer() {
        let db = seeded_db();
        block_on(async {
            let featured = db
                .insert_post(
                    "Featured Post",
                    "Body",
                    "",
                    "publish",
                    "featured-post",
                    "post",
                    "2026-12-04T00:00:00.000Z",
                    1,
                )
                .await;
            let mega = format!(
                "{{\"enabled\":true,\"columns\":2,\"featured\":{{\"kind\":\"post\",\"objectId\":{featured}}}}}"
            );
            let (_tt, _ids) = seed_menu(
                &db,
                &[
                    ("Home", "/", 0, 0, None, None),
                    ("Courses", "/school/courses", 0, 1, None, Some(&mega)),
                    ("Maths", "/school/courses/maths-101", 2, 2, None, None),
                    ("Lesson 1", "/lesson-1", 3, 3, None, None),
                    ("My exams", "/school/exams", 0, 4, Some(r#"{"kind":"role","role":"subscriber"}"#), None),
                    ("Log in", "/login", 0, 5, Some(r#"{"kind":"logged_out"}"#), None),
                ],
            )
            .await;

            // Anonymous: 3 top-level items (Home, Courses, Log in);
            // the subscriber-only item is gone with its subtree.
            let anon = nav_items(&db, 1, "header", &Viewer::anonymous()).await.unwrap();
            assert_eq!(anon.len(), 3);
            let courses = anon.iter().find(|i| i.title == "Courses").unwrap();
            assert_eq!(courses.children.len(), 1);
            assert_eq!(courses.children[0].children.len(), 1);
            assert_eq!(courses.children[0].children[0].title, "Lesson 1");
            let mega_panel = courses.mega.as_ref().expect("mega panel");
            assert_eq!(mega_panel.columns, 2);
            assert_eq!(mega_panel.featured.as_ref().unwrap().title, "Featured Post");
            assert_eq!(mega_panel.featured.as_ref().unwrap().url, "/featured-post");
            assert!(!anon.iter().any(|i| i.title == "My exams"));
            assert!(anon.iter().any(|i| i.title == "Log in"));

            // Subscriber: exams appear, Log in disappears.
            let sub = nav_items(&db, 1, "header", &Viewer::signed_in("subscriber"))
                .await
                .unwrap();
            assert!(sub.iter().any(|i| i.title == "My exams"));
            assert!(!sub.iter().any(|i| i.title == "Log in"));

            // The legacy `primary` key resolves to the same menu.
            let legacy = nav_items(&db, 1, "primary", &Viewer::anonymous()).await.unwrap();
            assert_eq!(legacy.len(), 3);

            // The rendered home page (fallback layout path) carries
            // the dropdown, the mega panel, the mobile drawer and
            // the footer nav — and no trace of the hidden item.
            // finish_page reads the other locations from opts.site_id.
            let mut home_opts = opts();
            home_opts.site_id = 1;
            let page = render_home(&db, 1, 1, &home_opts).await.unwrap();
            assert!(page.html.contains("wl-has-children"), "{}", page.html);
            assert!(page.html.contains("wl-mega-panel"), "{}", page.html);
            assert!(page.html.contains("Featured Post"), "{}", page.html);
            assert!(page.html.contains("wl-mobile-nav"), "{}", page.html);
            assert!(page.html.contains("wl-footer-nav"), "{}", page.html);
            assert!(page.html.contains("Lesson 1"), "{}", page.html);
            assert!(page.html.contains("Log in"), "{}", page.html);
            assert!(!page.html.contains("My exams"), "{}", page.html);
            // Zero JavaScript from the menu itself (the page still
            // carries the PWA service-worker snippet — that is not
            // menu code).
            assert!(!page.html.contains("addEventListener"), "{}", page.html);
            assert!(!page.html.contains("onclick"), "{}", page.html);
        });
    }

    #[test]
    fn plugin_menu_items_hide_while_their_plugin_is_inactive() {
        // Integration pass (contract 07 §2, as amended): a `plugin`
        // menu item names its plugin in `_menu_item_object`; while
        // that plugin is inactive the public render hides the item.
        // A custom link to the same path is user content and stays.
        let db = seeded_db();
        block_on(async {
            db.prepare(
                "CREATE TABLE wl_extension_instances (site_id INTEGER NOT NULL, slug TEXT NOT NULL, status TEXT NOT NULL, PRIMARY KEY (site_id, slug))",
            )
            .run()
            .await
            .expect("activation table");
            db.prepare(
                "INSERT INTO wl_extension_instances (site_id, slug, status) VALUES (1, 'market', 'active')",
            )
            .run()
            .await
            .expect("activation");
            let (_tt, ids) = seed_menu(
                &db,
                &[
                    ("Home", "/", 0, 0, None, None),
                    ("Shop", "/shop", 0, 1, None, None),
                    ("Members", "/members", 0, 2, None, None),
                    ("Shop (custom)", "/shop", 0, 3, None, None),
                ],
            )
            .await;
            // Items 2 and 3 become plugin items naming their plugin.
            for (id, slug) in [(ids[1], "market"), (ids[2], "socio")] {
                db.prepare("UPDATE wp_postmeta SET meta_value = 'plugin' WHERE post_id = ? AND meta_key = '_menu_item_type'")
                    .bind(vec![Param::Integer(id)])
                    .run()
                    .await
                    .expect("type");
                db.prepare("UPDATE wp_postmeta SET meta_value = ? WHERE post_id = ? AND meta_key = '_menu_item_object'")
                    .bind(vec![Param::Text(slug.to_string()), Param::Integer(id)])
                    .run()
                    .await
                    .expect("object");
            }
            let titles = |items: &[NavItem]| {
                items.iter().map(|i| i.title.clone()).collect::<Vec<_>>()
            };
            // Market active, Socio inactive: Shop (plugin) shows,
            // Members hides, the custom /shop link stays.
            let nav = nav_items(&db, 1, "header", &Viewer::anonymous())
                .await
                .unwrap();
            assert_eq!(titles(&nav), vec!["Home", "Shop", "Shop (custom)"]);
            // Flip it: Socio active, Market inactive.
            db.prepare("UPDATE wl_extension_instances SET status = 'inactive' WHERE slug = 'market'")
                .run()
                .await
                .expect("deactivate");
            db.prepare(
                "INSERT INTO wl_extension_instances (site_id, slug, status) VALUES (1, 'socio', 'active')",
            )
            .run()
            .await
            .expect("activate socio");
            let nav = nav_items(&db, 1, "header", &Viewer::anonymous())
                .await
                .unwrap();
            assert_eq!(titles(&nav), vec!["Home", "Members", "Shop (custom)"]);
            // A lookup failure hides nothing (fail-open): with the
            // table gone, both plugin items render again.
            db.prepare("DROP TABLE wl_extension_instances")
                .run()
                .await
                .expect("drop");
            let nav = nav_items(&db, 1, "header", &Viewer::anonymous())
                .await
                .unwrap();
            assert_eq!(
                titles(&nav),
                vec!["Home", "Shop", "Members", "Shop (custom)"]
            );
        });
    }

    #[test]
    fn product_page_uses_plugin_fallback_when_theme_has_no_product_template() {
        // Contract 03 §3.3 step 2 (integration pass): theme
        // product.html first, plugin fallback second, theme
        // index.html last — never page.html, never a bare layout.
        let db = seeded_db();
        block_on(async {
            let product = wordless_commerce::types::Product {
                id: 1,
                name: "Test Hoodie".to_string(),
                slug: "test-hoodie".to_string(),
                description: "<!-- wp:paragraph --><p>Warm.</p><!-- /wp:paragraph -->".to_string(),
                price_minor: 1299,
                currency: "NGN".to_string(),
                stock: 5,
                status: "publish".to_string(),
                image_id: 0,
                product_type: "simple".to_string(),
                sku: String::new(),
                created_at: String::new(),
                updated_at: String::new(),
            };
            let mut files: BTreeMap<String, String> = BTreeMap::new();
            files.insert(
                "parts/header.html".to_string(),
                "<!-- wp:group {\"tagName\":\"header\"} --><header><!-- wp:site-title /--></header><!-- /wp:group -->".to_string(),
            );
            files.insert(
                "parts/footer.html".to_string(),
                "<p>Footer</p>".to_string(),
            );
            files.insert(
                "templates/index.html".to_string(),
                "<!-- wp:template-part {\"slug\":\"header\"} /--><p>INDEX MARKER</p><!-- wp:post-title {\"level\":1} /--><!-- wp:post-content /--><!-- wp:template-part {\"slug\":\"footer\"} /-->".to_string(),
            );
            // The default theme ships page.html: before the
            // integration pass the kernel-default "page" layout's
            // template won in select_template before the kind
            // candidates, so the fallback was never selected live
            // even though the unit test (no page.html) passed. The
            // fallback must beat page.html too.
            files.insert(
                "templates/page.html".to_string(),
                "<!-- wp:template-part {\"slug\":\"header\"} /--><p>PAGE MARKER</p><!-- wp:post-title {\"level\":1} /--><!-- wp:post-content /--><!-- wp:template-part {\"slug\":\"footer\"} /-->".to_string(),
            );
            let fallback = "<!-- wp:template-part {\"slug\":\"header\"} /--><p>FALLBACK MARKER</p><!-- wp:post-title {\"level\":1} /--><!-- wp:post-content /--><!-- wp:template-part {\"slug\":\"footer\"} /-->";
            let mut render_opts = opts();
            render_opts.site_id = 1;
            render_opts.theme = Some(ThemeView {
                kind: "block".to_string(),
                files: files.clone(),
                stylesheet_hash: "abc".to_string(),
            });
            render_opts.plugin_fallback_template =
                Some(("product.html".to_string(), fallback.to_string()));
            let page = crate::shop::render_product_page(&db, 1, &product, &render_opts)
                .await
                .unwrap();
            assert!(page.html.contains("FALLBACK MARKER"), "{}", page.html);
            assert!(!page.html.contains("INDEX MARKER"), "{}", page.html);
            assert!(!page.html.contains("PAGE MARKER"), "{}", page.html);
            assert!(page.html.contains("Test Hoodie"), "{}", page.html);
            // A theme product.html wins over the fallback.
            let mut themed_files = files.clone();
            themed_files.insert(
                "templates/product.html".to_string(),
                "<!-- wp:template-part {\"slug\":\"header\"} /--><p>THEME PRODUCT MARKER</p><!-- wp:post-title {\"level\":1} /--><!-- wp:post-content /--><!-- wp:template-part {\"slug\":\"footer\"} /-->".to_string(),
            );
            let mut render_opts2 = opts();
            render_opts2.site_id = 1;
            render_opts2.theme = Some(ThemeView {
                kind: "block".to_string(),
                files: themed_files,
                stylesheet_hash: "abc".to_string(),
            });
            render_opts2.plugin_fallback_template =
                Some(("product.html".to_string(), fallback.to_string()));
            let page2 = crate::shop::render_product_page(&db, 1, &product, &render_opts2)
                .await
                .unwrap();
            assert!(page2.html.contains("THEME PRODUCT MARKER"), "{}", page2.html);
            assert!(!page2.html.contains("FALLBACK MARKER"), "{}", page2.html);
        });
    }
}
