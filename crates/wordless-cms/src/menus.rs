//! Menus service — port of v1 `src/modules/menus/` (service.ts, repo.ts, types.ts).
//!
//! A menu is a term in the `nav_menu` taxonomy (same tables as
//! categories); a menu item is a `wp_posts` row of type
//! `nav_menu_item`, linked to its menu via `wp_term_relationships`.
//! Item fields live in `wp_postmeta`, the WordPress way
//! (_menu_item_type, _menu_item_url, _menu_item_object_id,
//! _menu_item_object). Sub-items use post_parent; ordering uses
//! menu_order. Menu locations (e.g. `primary`, `footer`) are stored
//! in the option `nav_menu_locations` as a JSON map location → menu
//! term taxonomy id.

use serde::Serialize;
use wordless_db::row::{row_int, row_text};
use wordless_db::{Db, Param, Row};
use wordless_kernel::error::{bad_request, not_found, WordlessError};
use wordless_kernel::menu::{
    MegaConfig, Visibility, CORE_LOCATIONS, MEGA_META_KEY, PLUGIN_LOCATIONS,
    VISIBILITY_META_KEY,
};

use crate::postmeta::{delete_post_meta, get_post_meta_map, set_post_meta};
use crate::posts::find_post_by_id;
use crate::terms::{
    create_term, delete_term, find_term_by_taxonomy_id, list_terms, CreateTermInput,
    ListTermsOptions,
};

pub const NAV_MENU_TAXONOMY: &str = "nav_menu";
pub const MENU_LOCATIONS_OPTION: &str = "nav_menu_locations";

/// A menu (term taxonomy id of the `nav_menu` term).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Menu {
    pub id: i64,
    pub name: String,
    pub slug: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MenuItemType {
    Custom,
    Post,
    Page,
    Term,
    Product,
    Course,
    Plugin,
}

impl MenuItemType {
    pub fn as_str(&self) -> &'static str {
        match self {
            MenuItemType::Custom => "custom",
            MenuItemType::Post => "post",
            MenuItemType::Page => "page",
            MenuItemType::Term => "term",
            MenuItemType::Product => "product",
            MenuItemType::Course => "course",
            MenuItemType::Plugin => "plugin",
        }
    }

    /// See `PostStatus::from_str` for why this is not `std::str::FromStr`.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<MenuItemType> {
        match s {
            "custom" => Some(MenuItemType::Custom),
            "post" => Some(MenuItemType::Post),
            "page" => Some(MenuItemType::Page),
            "term" => Some(MenuItemType::Term),
            "product" => Some(MenuItemType::Product),
            "course" => Some(MenuItemType::Course),
            "plugin" => Some(MenuItemType::Plugin),
            _ => None,
        }
    }
}

/// A menu item, serialised with the v1 camelCase field names.
/// `visibility` is always present (default `{"kind":"all"}`); `mega`
/// is present only when the item is a mega-menu panel (contract §6).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuItem {
    pub id: i64,
    /// Term taxonomy id of the menu this item belongs to.
    pub menu_id: i64,
    pub title: String,
    pub url: String,
    #[serde(rename = "type")]
    pub item_type: MenuItemType,
    /// Linked object id (post/page id, term taxonomy id, product id,
    /// course id) for non-custom items.
    pub object_id: i64,
    pub object_type: String,
    pub parent_id: i64,
    pub order: i64,
    pub visibility: Visibility,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mega: Option<MegaConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<MenuItem>>,
}

/// Who is looking at a menu (contract §5). The public renderer
/// builds this from the request session; the admin API never filters.
#[derive(Debug, Clone, Default)]
pub struct MenuViewer {
    pub logged_in: bool,
    /// Kernel role slug (`administrator`, …), `None` when signed out.
    pub role: Option<String>,
}

impl MenuViewer {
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

#[derive(Debug, Clone)]
pub struct MenuItemRow {
    pub id: i64,
    pub title: String,
    pub parent_id: i64,
    pub order: i64,
    pub meta: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct CreateMenuItemInput {
    pub title: String,
    pub item_type: String,
    /// Required for `custom` items; ignored for post/page/term items (URL is resolved).
    pub url: Option<String>,
    pub object_id: Option<i64>,
    /// Plugin slug for `plugin` items (`object` in the API body).
    pub object_type: Option<String>,
    pub parent_id: Option<i64>,
    /// 0-based position; omitted = append at the end.
    pub position: Option<i64>,
    /// Visibility rule; omitted = visible to everyone.
    pub visibility: Option<Visibility>,
    /// Mega-menu config; only valid on a top-level item.
    pub mega: Option<MegaConfig>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateMenuItemInput {
    pub title: Option<String>,
    pub url: Option<String>,
    pub parent_id: Option<i64>,
    pub position: Option<i64>,
    /// Set when `Some`; untouched when `None`.
    pub visibility: Option<Visibility>,
    /// `None` = untouched; `Some(None)` = clear; `Some(Some(..))` = set.
    pub mega: Option<Option<MegaConfig>>,
}

/// One entry of a bulk reorder (contract §8.3): the whole menu in
/// display order, depth-first, parent before children.
#[derive(Debug, Clone, Copy)]
pub struct ReorderEntry {
    pub id: i64,
    pub parent_id: i64,
}

fn row_to_menu_item(row: &MenuItemRow, menu_id: i64, resolved_url: String) -> MenuItem {
    let item_type = row
        .meta
        .get("_menu_item_type")
        .and_then(|t| MenuItemType::from_str(t))
        .unwrap_or(MenuItemType::Custom);
    MenuItem {
        id: row.id,
        menu_id,
        title: row.title.clone(),
        url: resolved_url,
        item_type,
        object_id: row
            .meta
            .get("_menu_item_object_id")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0),
        object_type: row
            .meta
            .get("_menu_item_object")
            .cloned()
            .unwrap_or_default(),
        parent_id: row.parent_id,
        order: row.order,
        visibility: Visibility::parse(row.meta.get(VISIBILITY_META_KEY).map(|s| s.as_str())),
        mega: MegaConfig::parse(row.meta.get(MEGA_META_KEY).map(|s| s.as_str())),
        children: None,
    }
}

/// Look up a product (`wl_products`) or a course (`wl_courses`) for
/// a menu link. Returns `Some((slug, published))`. A missing table (an
/// install that has not run migrations 0008/0015 yet) degrades to
/// "not found" rather than failing the whole menu — the item renders
/// as a dead link per contract §1.
async fn lookup_product(db: &dyn Db, product_id: i64) -> Result<Option<(String, bool)>, WordlessError> {
    let row: Option<Row> = match db
        .prepare("SELECT slug, status FROM wl_products WHERE id = ? LIMIT 1")
        .bind(vec![Param::Integer(product_id)])
        .first()
        .await
    {
        Ok(r) => r,
        Err(_) => return Ok(None),
    };
    Ok(row.map(|r| (row_text(&r, "slug"), row_text(&r, "status") == "published")))
}

async fn lookup_course(db: &dyn Db, course_id: i64) -> Result<Option<(String, bool)>, WordlessError> {
    let row: Option<Row> = match db
        .prepare("SELECT slug, status FROM wl_courses WHERE id = ? LIMIT 1")
        .bind(vec![Param::Integer(course_id)])
        .first()
        .await
    {
        Ok(r) => r,
        Err(_) => return Ok(None),
    };
    Ok(row.map(|r| (row_text(&r, "slug"), row_text(&r, "status") == "published")))
}

/// Validate a mega-menu config for an item that will sit at
/// `parent_id` (0 = top level). Checks the contract §6 rules: only a
/// top-level item can be a mega-menu, and a featured object must
/// exist and be published.
async fn validate_mega(
    db: &dyn Db,
    site_id: i64,
    mega: &MegaConfig,
    parent_id: i64,
) -> Result<(), WordlessError> {
    if parent_id != 0 {
        return Err(bad_request(
            "Mega-menu is only available on top-level items.",
        ));
    }
    if !(1..=4).contains(&mega.columns) {
        return Err(bad_request(
            "Field \"mega.columns\" must be between 1 and 4.",
        ));
    }
    if let Some(featured) = &mega.featured {
        let ok = match featured.kind.as_str() {
            "post" => {
                let post = find_post_by_id(db, site_id, featured.object_id).await?;
                matches!(post, Some(p) if p.status == crate::posts::PostStatus::Publish)
            }
            "product" => lookup_product(db, featured.object_id)
                .await?
                .map(|(_, published)| published)
                .unwrap_or(false),
            "course" => lookup_course(db, featured.object_id)
                .await?
                .map(|(_, published)| published)
                .unwrap_or(false),
            other => {
                return Err(bad_request(&format!(
                    "Field \"mega.featured.kind\" must be post, product or course, not \"{other}\"."
                )))
            }
        };
        if !ok {
            return Err(not_found(&format!(
                "Featured {} {} not found or not published.",
                featured.kind, featured.object_id
            )));
        }
    }
    Ok(())
}

/// Drop every item the viewer may not see. A hidden parent hides its
/// whole subtree (contract §5).
pub fn filter_visible_items(items: Vec<MenuItem>, viewer: &MenuViewer) -> Vec<MenuItem> {
    items
        .into_iter()
        .filter(|item| item.visibility.is_visible(viewer.logged_in, viewer.role.as_deref()))
        .map(|mut item| {
            if let Some(children) = item.children.take() {
                item.children = Some(filter_visible_items(children, viewer));
            }
            item
        })
        .collect()
}

async fn resolve_item_url(db: &dyn Db, site_id: i64, row: &MenuItemRow) -> Result<String, WordlessError> {
    let item_type = row
        .meta
        .get("_menu_item_type")
        .map(|s| s.as_str())
        .unwrap_or("custom");
    if item_type == "custom" || item_type == "plugin" {
        // Stored URLs: custom links verbatim, plugin pages as stored
        // paths (§2 of the contract) — neither has an object id.
        return Ok(row
            .meta
            .get("_menu_item_url")
            .cloned()
            .unwrap_or_else(|| "#".to_string()));
    }
    let object_id: i64 = row
        .meta
        .get("_menu_item_object_id")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if object_id == 0 {
        return Ok("#".to_string());
    }
    if item_type == "post" || item_type == "page" {
        let post = find_post_by_id(db, site_id, object_id).await?;
        return Ok(match post {
            Some(post) => crate::permalinks::post_url(db, site_id, &post).await?,
            None => "#".to_string(),
        });
    }
    if item_type == "term" {
        let term = find_term_by_taxonomy_id(db, site_id, object_id).await?;
        return Ok(match term {
            Some(term) => crate::permalinks::term_url(&term.taxonomy, &term.slug),
            None => "#".to_string(),
        });
    }
    if item_type == "product" {
        return Ok(match lookup_product(db, object_id).await? {
            Some((slug, true)) => format!("/shop/{slug}"),
            _ => "#".to_string(),
        });
    }
    if item_type == "course" {
        return Ok(match lookup_course(db, object_id).await? {
            Some((slug, true)) => format!("/school/courses/{slug}"),
            _ => "#".to_string(),
        });
    }
    Ok(row
        .meta
        .get("_menu_item_url")
        .cloned()
        .unwrap_or_else(|| "#".to_string()))
}

fn nest_items(items: Vec<MenuItem>) -> Vec<MenuItem> {
    let mut by_id: std::collections::HashMap<i64, MenuItem> = std::collections::HashMap::new();
    for item in &items {
        by_id.insert(
            item.id,
            MenuItem {
                children: Some(Vec::new()),
                ..item.clone()
            },
        );
    }
    for item in &items {
        if item.parent_id != 0 && by_id.contains_key(&item.parent_id) {
            let child = by_id.get(&item.id).cloned();
            if let (Some(child), Some(parent)) = (child, by_id.get_mut(&item.parent_id)) {
                parent.children.get_or_insert_with(Vec::new).push(child);
            }
        }
    }
    fn rebuild(map: &std::collections::HashMap<i64, MenuItem>, id: i64) -> Option<MenuItem> {
        let node = map.get(&id)?;
        let mut out = node.clone();
        if let Some(children) = &node.children {
            out.children = Some(children.iter().filter_map(|c| rebuild(map, c.id)).collect());
        }
        Some(out)
    }
    let mut roots: Vec<MenuItem> = Vec::new();
    for item in &items {
        if item.parent_id == 0 || !by_id.contains_key(&item.parent_id) {
            if let Some(root) = rebuild(&by_id, item.id) {
                roots.push(root);
            }
        }
    }
    roots
}

// ---------------------------------------------------------------- repo

async fn insert_menu_item_row(
    db: &dyn Db,
    site_id: i64,
    title: &str,
    parent_id: i64,
    order: i64,
) -> Result<i64, WordlessError> {
    let meta = db
        .prepare(
            "INSERT INTO wp_posts
               (site_id, post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt,
                post_status, post_name, post_modified, post_modified_gmt, post_parent,
                post_type, post_mime_type, menu_order)
             VALUES (?, 0, datetime('now'), datetime('now'), '', ?, '', 'publish', '', datetime('now'), datetime('now'), ?, 'nav_menu_item', '', ?)",
        )
        .bind(vec![
            Param::Integer(site_id),
            Param::Text(title.to_string()),
            Param::Integer(parent_id),
            Param::Integer(order),
        ])
        .run()
        .await?;
    Ok(meta.last_row_id.unwrap_or(0))
}

async fn link_item_to_menu(
    db: &dyn Db,
    site_id: i64,
    item_id: i64,
    menu_term_taxonomy_id: i64,
) -> Result<(), WordlessError> {
    db.prepare("INSERT OR IGNORE INTO wp_term_relationships (site_id, object_id, term_taxonomy_id, term_order) VALUES (?, ?, ?, 0)")
        .bind(vec![Param::Integer(site_id), Param::Integer(item_id), Param::Integer(menu_term_taxonomy_id)])
        .run()
        .await?;
    Ok(())
}

pub async fn find_menu_item_rows(
    db: &dyn Db,
    site_id: i64,
    menu_term_taxonomy_id: i64,
) -> Result<Vec<MenuItemRow>, WordlessError> {
    let rows: Vec<Row> = db
        .prepare(
            "SELECT p.ID, p.post_title, p.post_parent, p.menu_order
               FROM wp_posts p
               JOIN wp_term_relationships tr ON tr.object_id = p.ID
              WHERE tr.term_taxonomy_id = ? AND p.post_type = 'nav_menu_item'
                AND p.site_id = ? AND tr.site_id = ?
              ORDER BY p.menu_order ASC, p.ID ASC",
        )
        .bind(vec![Param::Integer(menu_term_taxonomy_id), Param::Integer(site_id), Param::Integer(site_id)])
        .all()
        .await?;
    let mut items = Vec::new();
    for row in &rows {
        let id = row_int(row, "ID");
        items.push(MenuItemRow {
            id,
            title: row_text(row, "post_title"),
            parent_id: row_int(row, "post_parent"),
            order: row_int(row, "menu_order"),
            meta: get_post_meta_map(db, site_id, id).await?,
        });
    }
    Ok(items)
}

pub async fn find_menu_item_row(
    db: &dyn Db,
    site_id: i64,
    item_id: i64,
) -> Result<Option<MenuItemRow>, WordlessError> {
    let row: Option<Row> = db
        .prepare("SELECT ID, post_title, post_parent, menu_order FROM wp_posts WHERE ID = ? AND post_type = 'nav_menu_item' AND site_id = ? LIMIT 1")
        .bind(vec![Param::Integer(item_id), Param::Integer(site_id)])
        .first()
        .await?;
    match row {
        None => Ok(None),
        Some(row) => {
            let id = row_int(&row, "ID");
            Ok(Some(MenuItemRow {
                id,
                title: row_text(&row, "post_title"),
                parent_id: row_int(&row, "post_parent"),
                order: row_int(&row, "menu_order"),
                meta: get_post_meta_map(db, site_id, id).await?,
            }))
        }
    }
}

async fn max_menu_order(db: &dyn Db, site_id: i64, menu_term_taxonomy_id: i64) -> Result<i64, WordlessError> {
    let row: Option<Row> = db
        .prepare(
            "SELECT MAX(p.menu_order) AS m FROM wp_posts p
               JOIN wp_term_relationships tr ON tr.object_id = p.ID
              WHERE tr.term_taxonomy_id = ? AND p.post_type = 'nav_menu_item'
                AND p.site_id = ? AND tr.site_id = ?",
        )
        .bind(vec![Param::Integer(menu_term_taxonomy_id), Param::Integer(site_id), Param::Integer(site_id)])
        .first()
        .await?;
    Ok(row.map(|r| row_int(&r, "m")).unwrap_or(0))
}

async fn update_menu_item_row(
    db: &dyn Db,
    site_id: i64,
    item_id: i64,
    title: Option<&str>,
    parent_id: Option<i64>,
    order: Option<i64>,
) -> Result<u64, WordlessError> {
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<Param> = Vec::new();
    if let Some(t) = title {
        sets.push("post_title = ?".to_string());
        params.push(Param::Text(t.to_string()));
    }
    if let Some(p) = parent_id {
        sets.push("post_parent = ?".to_string());
        params.push(Param::Integer(p));
    }
    if let Some(o) = order {
        sets.push("menu_order = ?".to_string());
        params.push(Param::Integer(o));
    }
    if sets.is_empty() {
        return Ok(0);
    }
    params.push(Param::Integer(item_id));
    params.push(Param::Integer(site_id));
    let meta = db
        .prepare(&format!(
            "UPDATE wp_posts SET {} WHERE ID = ? AND post_type = 'nav_menu_item' AND site_id = ?",
            sets.join(", ")
        ))
        .bind(params)
        .run()
        .await?;
    Ok(meta.changes)
}

async fn delete_menu_item_row(db: &dyn Db, site_id: i64, item_id: i64) -> Result<u64, WordlessError> {
    db.prepare("DELETE FROM wp_postmeta WHERE post_id = ? AND site_id = ?")
        .bind(vec![Param::Integer(item_id), Param::Integer(site_id)])
        .run()
        .await?;
    db.prepare("DELETE FROM wp_term_relationships WHERE object_id = ? AND site_id = ?")
        .bind(vec![Param::Integer(item_id), Param::Integer(site_id)])
        .run()
        .await?;
    // Children of a deleted item become top-level items.
    db.prepare(
        "UPDATE wp_posts SET post_parent = 0 WHERE post_parent = ? AND post_type = 'nav_menu_item' AND site_id = ?",
    )
    .bind(vec![Param::Integer(item_id), Param::Integer(site_id)])
    .run()
    .await?;
    let meta = db
        .prepare("DELETE FROM wp_posts WHERE ID = ? AND post_type = 'nav_menu_item' AND site_id = ?")
        .bind(vec![Param::Integer(item_id), Param::Integer(site_id)])
        .run()
        .await?;
    Ok(meta.changes)
}

async fn delete_menu_items(db: &dyn Db, site_id: i64, menu_term_taxonomy_id: i64) -> Result<(), WordlessError> {
    let rows = find_menu_item_rows(db, site_id, menu_term_taxonomy_id).await?;
    for row in rows {
        delete_menu_item_row(db, site_id, row.id).await?;
    }
    Ok(())
}

// ---------------------------------------------------------------- service

pub async fn create_menu(db: &dyn Db, site_id: i64, name: &str) -> Result<Menu, WordlessError> {
    let term = create_term(
        db,
        site_id,
        CreateTermInput {
            name: name.to_string(),
            taxonomy: NAV_MENU_TAXONOMY.to_string(),
            ..Default::default()
        },
    )
    .await?;
    Ok(Menu {
        id: term.term_taxonomy_id,
        name: term.name,
        slug: term.slug,
    })
}

pub async fn list_menus(db: &dyn Db, site_id: i64) -> Result<Vec<Menu>, WordlessError> {
    let result = list_terms(
        db,
        site_id,
        NAV_MENU_TAXONOMY,
        ListTermsOptions {
            per_page: Some(100),
            ..Default::default()
        },
    )
    .await?;
    Ok(result
        .terms
        .into_iter()
        .map(|t| Menu {
            id: t.term_taxonomy_id,
            name: t.name,
            slug: t.slug,
        })
        .collect())
}

pub async fn get_menu(db: &dyn Db, site_id: i64, menu_id: i64) -> Result<Menu, WordlessError> {
    let term = find_term_by_taxonomy_id(db, site_id, menu_id).await?;
    match term {
        Some(term) if term.taxonomy == NAV_MENU_TAXONOMY => Ok(Menu {
            id: term.term_taxonomy_id,
            name: term.name,
            slug: term.slug,
        }),
        _ => Err(not_found(&format!("Menu {menu_id} not found."))),
    }
}

pub async fn delete_menu(db: &dyn Db, site_id: i64, menu_id: i64) -> Result<bool, WordlessError> {
    get_menu(db, site_id, menu_id).await?;
    delete_menu_items(db, site_id, menu_id).await?;
    // Remove the menu from any location pointing at it.
    let mut locations = get_menu_locations(db, site_id).await?;
    let mut changed = false;
    locations.retain(|_, id| {
        if *id == menu_id {
            changed = true;
            false
        } else {
            true
        }
    });
    if changed {
        // P12: menu locations are a per-site option.
        wordless_multisite::set_site_option(db, site_id, MENU_LOCATIONS_OPTION, &locations).await?;
    }
    delete_term(db, site_id, menu_id).await?;
    Ok(true)
}

pub async fn add_menu_item(
    db: &dyn Db,
    site_id: i64,
    menu_id: i64,
    input: CreateMenuItemInput,
) -> Result<MenuItem, WordlessError> {
    get_menu(db, site_id, menu_id).await?;
    let title = input.title.trim().to_string();
    if title.is_empty() || title.len() > 200 {
        return Err(bad_request(
            "Field \"title\" is required and must be at most 200 characters.",
        ));
    }
    let item_type = MenuItemType::from_str(&input.item_type)
        .ok_or_else(|| bad_request("Field \"type\" must be one of custom, post, page, term, product, course, plugin."))?;
    let mut url = String::new();
    let mut object_id = 0i64;
    let mut object_type = String::new();
    match item_type {
        MenuItemType::Custom => {
            url = input.url.clone().unwrap_or_default().trim().to_string();
            if url.is_empty() {
                return Err(bad_request(
                    "Field \"url\" is required for custom menu items.",
                ));
            }
        }
        MenuItemType::Post | MenuItemType::Page | MenuItemType::Term => {
            object_id = input.object_id.unwrap_or(0);
            if object_id == 0 {
                return Err(bad_request(&format!(
                    "Field \"objectId\" is required for {} menu items.",
                    item_type.as_str()
                )));
            }
            match item_type {
                MenuItemType::Post | MenuItemType::Page => {
                    let post = find_post_by_id(db, site_id, object_id).await?;
                    let post =
                        post.ok_or_else(|| not_found(&format!("Post {object_id} not found.")))?;
                    if item_type == MenuItemType::Page && post.post_type != "page" {
                        return Err(bad_request(&format!("Post {object_id} is not a page.")));
                    }
                    if item_type == MenuItemType::Post && post.post_type != "post" {
                        return Err(bad_request(&format!("Post {object_id} is not a post.")));
                    }
                    object_type = post.post_type;
                }
                MenuItemType::Term => {
                    let term = find_term_by_taxonomy_id(db, site_id, object_id).await?;
                    let term =
                        term.ok_or_else(|| not_found(&format!("Term {object_id} not found.")))?;
                    object_type = term.taxonomy;
                }
                _ => unreachable!(),
            }
        }
        MenuItemType::Product => {
            object_id = input.object_id.unwrap_or(0);
            if object_id == 0 {
                return Err(bad_request(
                    "Field \"objectId\" is required for product menu items.",
                ));
            }
            if lookup_product(db, object_id).await?.is_none() {
                return Err(not_found(&format!("Product {object_id} not found.")));
            }
            object_type = "product".to_string();
        }
        MenuItemType::Course => {
            object_id = input.object_id.unwrap_or(0);
            if object_id == 0 {
                return Err(bad_request(
                    "Field \"objectId\" is required for course menu items.",
                ));
            }
            if lookup_course(db, object_id).await?.is_none() {
                return Err(not_found(&format!("Course {object_id} not found.")));
            }
            object_type = "course".to_string();
        }
        MenuItemType::Plugin => {
            // A plugin page: `object` is the plugin slug, `url` is
            // the page path (contract §2). The builder only offers
            // pages of active plugins; the API checks the shape.
            url = input.url.clone().unwrap_or_default().trim().to_string();
            if url.is_empty() || !url.starts_with('/') {
                return Err(bad_request(
                    "Field \"url\" is required for plugin menu items and must start with \"/\".",
                ));
            }
            object_type = input
                .object_type
                .clone()
                .unwrap_or_default()
                .trim()
                .to_string();
            if object_type.is_empty() || object_type.len() > 80 {
                return Err(bad_request(
                    "Field \"object\" (plugin slug) is required for plugin menu items.",
                ));
            }
        }
    }
    let parent_id = input.parent_id.unwrap_or(0);
    if parent_id != 0 {
        let parent = find_menu_item_row(db, site_id, parent_id).await?;
        if parent.is_none() {
            return Err(not_found(&format!(
                "Parent menu item {parent_id} not found."
            )));
        }
    }
    if let Some(mega) = &input.mega {
        validate_mega(db, site_id, mega, parent_id).await?;
    }
    let order = match input.position {
        Some(p) => p,
        None => max_menu_order(db, site_id, menu_id).await? + 1,
    };
    let id = insert_menu_item_row(db, site_id, &title, parent_id, order).await?;
    set_post_meta(db, site_id, id, "_menu_item_type", item_type.as_str()).await?;
    set_post_meta(db, site_id, id, "_menu_item_object", &object_type).await?;
    set_post_meta(db, site_id, id, "_menu_item_object_id", &object_id.to_string()).await?;
    set_post_meta(db, site_id, id, "_menu_item_url", &url).await?;
    if let Some(visibility) = &input.visibility {
        if *visibility != Visibility::All {
            let json = serde_json::to_string(visibility).unwrap_or_default();
            set_post_meta(db, site_id, id, VISIBILITY_META_KEY, &json).await?;
        }
    }
    if let Some(mega) = &input.mega {
        let json = serde_json::to_string(mega).unwrap_or_default();
        set_post_meta(db, site_id, id, MEGA_META_KEY, &json).await?;
    }
    link_item_to_menu(db, site_id, id, menu_id).await?;
    let row = find_menu_item_row(db, site_id, id).await?;
    let row = row.ok_or_else(|| {
        WordlessError::new(
            "internal_error",
            500,
            "Failed to read back the created menu item.",
        )
    })?;
    let resolved = resolve_item_url(db, site_id, &row).await?;
    Ok(row_to_menu_item(&row, menu_id, resolved))
}

pub async fn list_menu_items(db: &dyn Db, site_id: i64, menu_id: i64) -> Result<Vec<MenuItem>, WordlessError> {
    get_menu(db, site_id, menu_id).await?;
    let rows = find_menu_item_rows(db, site_id, menu_id).await?;
    let mut items = Vec::new();
    for row in &rows {
        let resolved = resolve_item_url(db, site_id, row).await?;
        items.push(row_to_menu_item(row, menu_id, resolved));
    }
    Ok(nest_items(items))
}

pub async fn update_menu_item(
    db: &dyn Db,
    site_id: i64,
    menu_id: i64,
    item_id: i64,
    patch: UpdateMenuItemInput,
) -> Result<MenuItem, WordlessError> {
    get_menu(db, site_id, menu_id).await?;
    let current = find_menu_item_row(db, site_id, item_id)
        .await?
        .ok_or_else(|| not_found(&format!("Menu item {item_id} not found.")))?;
    if let Some(parent_id) = patch.parent_id {
        if parent_id != 0 {
            if parent_id == item_id {
                return Err(bad_request("A menu item cannot be its own parent."));
            }
            let parent = find_menu_item_row(db, site_id, parent_id).await?;
            if parent.is_none() {
                return Err(not_found(&format!(
                    "Parent menu item {parent_id} not found."
                )));
            }
        }
    }
    // A mega-menu config is only valid on a top-level item: validate
    // against the parent the item will have after this update.
    if let Some(Some(mega)) = &patch.mega {
        let next_parent = patch.parent_id.unwrap_or(current.parent_id);
        validate_mega(db, site_id, mega, next_parent).await?;
    }
    // A move that puts a mega-menu item under a parent is refused:
    // the item keeps its config only while it stays top-level.
    if let Some(parent_id) = patch.parent_id {
        if parent_id != 0 {
            let meta = get_post_meta_map(db, site_id, item_id).await?;
            if MegaConfig::parse(meta.get(MEGA_META_KEY).map(|s| s.as_str())).is_some() {
                return Err(bad_request(
                    "A mega-menu item cannot be moved under another item. Turn off its mega-menu first.",
                ));
            }
        }
    }
    let mut next_title: Option<String> = None;
    if let Some(title) = &patch.title {
        let title = title.trim().to_string();
        if title.is_empty() || title.len() > 200 {
            return Err(bad_request("Field \"title\" must be 1–200 characters."));
        }
        next_title = Some(title);
    }
    update_menu_item_row(
        db,
        site_id,
        item_id,
        next_title.as_deref(),
        patch.parent_id,
        patch.position,
    )
    .await?;
    if let Some(url) = &patch.url {
        set_post_meta(db, site_id, item_id, "_menu_item_url", url.trim()).await?;
    }
    if let Some(visibility) = &patch.visibility {
        if *visibility == Visibility::All {
            delete_post_meta(db, site_id, item_id, VISIBILITY_META_KEY).await?;
        } else {
            let json = serde_json::to_string(visibility).unwrap_or_default();
            set_post_meta(db, site_id, item_id, VISIBILITY_META_KEY, &json).await?;
        }
    }
    if let Some(mega) = &patch.mega {
        match mega {
            None => {
                delete_post_meta(db, site_id, item_id, MEGA_META_KEY).await?;
            }
            Some(cfg) => {
                let json = serde_json::to_string(cfg).unwrap_or_default();
                set_post_meta(db, site_id, item_id, MEGA_META_KEY, &json).await?;
            }
        }
    }
    let updated = find_menu_item_row(db, site_id, item_id).await?;
    let updated = updated.ok_or_else(|| {
        WordlessError::new(
            "internal_error",
            500,
            "Failed to read back the updated menu item.",
        )
    })?;
    let resolved = resolve_item_url(db, site_id, &updated).await?;
    Ok(row_to_menu_item(&updated, menu_id, resolved))
}

pub async fn remove_menu_item(
    db: &dyn Db,
    site_id: i64,
    menu_id: i64,
    item_id: i64,
) -> Result<bool, WordlessError> {
    get_menu(db, site_id, menu_id).await?;
    let row = find_menu_item_row(db, site_id, item_id)
        .await?
        .ok_or_else(|| not_found(&format!("Menu item {item_id} not found.")))?;
    let _ = row;
    Ok(delete_menu_item_row(db, site_id, item_id).await? > 0)
}

/// Bulk reorder (contract §8.3): `entries` is the whole menu in
/// display order, depth-first, parent before children. The server
/// assigns `menu_order` in list order and `post_parent` from
/// `parent_id`. Rejects: an id not in this menu, a repeated id, a
/// missing item, a parent that appears after its child, a parent from
/// another menu, an item as its own parent.
pub async fn reorder_menu_items(
    db: &dyn Db,
    site_id: i64,
    menu_id: i64,
    entries: Vec<ReorderEntry>,
) -> Result<Vec<MenuItem>, WordlessError> {
    get_menu(db, site_id, menu_id).await?;
    let rows = find_menu_item_rows(db, site_id, menu_id).await?;
    let known: std::collections::HashSet<i64> = rows.iter().map(|r| r.id).collect();
    if entries.len() != known.len() {
        return Err(bad_request(&format!(
            "Reorder must list every item in the menu ({} items), got {}.",
            known.len(),
            entries.len()
        )));
    }
    let mut seen: std::collections::HashSet<i64> = std::collections::HashSet::new();
    let mut seen_order: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    for (i, entry) in entries.iter().enumerate() {
        if !known.contains(&entry.id) {
            return Err(bad_request(&format!(
                "Menu item {} is not in this menu.",
                entry.id
            )));
        }
        if !seen.insert(entry.id) {
            return Err(bad_request(&format!(
                "Menu item {} appears twice in the reorder.",
                entry.id
            )));
        }
        seen_order.insert(entry.id, i);
        if entry.parent_id == entry.id {
            return Err(bad_request(
                "A menu item cannot be its own parent.",
            ));
        }
        if entry.parent_id != 0 {
            if !known.contains(&entry.parent_id) {
                return Err(bad_request(&format!(
                    "Parent menu item {} is not in this menu.",
                    entry.parent_id
                )));
            }
            match seen_order.get(&entry.parent_id) {
                Some(&parent_pos) if parent_pos < i => {}
                _ => {
                    return Err(bad_request(&format!(
                        "Parent menu item {} must appear before its child {}.",
                        entry.parent_id, entry.id
                    )))
                }
            }
        }
    }
    // A mega-menu item may only sit at the top level.
    for entry in &entries {
        if entry.parent_id != 0 {
            let row = rows.iter().find(|r| r.id == entry.id);
            if let Some(row) = row {
                if MegaConfig::parse(row.meta.get(MEGA_META_KEY).map(|s| s.as_str())).is_some() {
                    return Err(bad_request(
                        "A mega-menu item cannot be moved under another item. Turn off its mega-menu first.",
                    ));
                }
            }
        }
    }
    for (order, entry) in entries.iter().enumerate() {
        update_menu_item_row(db, site_id, entry.id, None, Some(entry.parent_id), Some(order as i64)).await?;
    }
    list_menu_items(db, site_id, menu_id).await
}

/// A known location with its current assignment (contract §8.4).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownLocation {
    pub key: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub renders_later: bool,
    pub menu_id: Option<i64>,
    pub menu_name: Option<String>,
}

/// The locations the builder offers (contract §4.2): core locations,
/// per-plugin locations, then any key already stored in
/// `nav_menu_locations` (a location a theme or plugin declared
/// earlier keeps working).
pub async fn known_locations(
    db: &dyn Db,
    site_id: i64,
) -> Result<Vec<KnownLocation>, WordlessError> {
    let locations = get_menu_locations(db, site_id).await?;
    let menus = list_menus(db, site_id).await?;
    let name_of = |id: i64| menus.iter().find(|m| m.id == id).map(|m| m.name.clone());
    let mut out: Vec<KnownLocation> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for def in CORE_LOCATIONS.iter().chain(PLUGIN_LOCATIONS.iter()) {
        let menu_id = locations.get(def.key).copied();
        out.push(KnownLocation {
            key: def.key.to_string(),
            label: def.label.to_string(),
            plugin: def.plugin.map(|s| s.to_string()),
            renders_later: def.renders_later,
            menu_id,
            menu_name: menu_id.and_then(name_of),
        });
        seen.insert(def.key.to_string());
    }
    let mut stored: Vec<&String> = locations.keys().collect();
    stored.sort();
    for key in stored {
        if seen.contains(key.as_str()) {
            continue;
        }
        let menu_id = locations.get(key).copied();
        out.push(KnownLocation {
            key: key.clone(),
            label: key.clone(),
            plugin: None,
            renders_later: false,
            menu_id,
            menu_name: menu_id.and_then(name_of),
        });
    }
    Ok(out)
}
/// Menu locations are a per-site option (P12): site 1 reads/writes
/// `wp_options` exactly as before; other sites use `wl_site_options`
/// with fallback to the network defaults.
pub async fn get_menu_locations(
    db: &dyn Db,
    site_id: i64,
) -> Result<std::collections::HashMap<String, i64>, WordlessError> {
    wordless_multisite::get_site_option::<std::collections::HashMap<String, i64>>(
        db,
        site_id,
        MENU_LOCATIONS_OPTION,
        Default::default(),
    )
    .await
}

pub async fn set_menu_location(
    db: &dyn Db,
    site_id: i64,
    location: &str,
    menu_id: Option<i64>,
) -> Result<std::collections::HashMap<String, i64>, WordlessError> {
    // The v2 key `primary` is stored as `header` (contract §4.1);
    // plugin keys use a `slug:name` namespace (contract §4.3).
    let loc = wordless_kernel::menu::canonical_location_key(location).into_owned();
    if !wordless_kernel::menu::is_valid_location_key(&loc) {
        return Err(bad_request(
            "Field \"location\" must be a lowercase key (letters, digits, hyphen, underscore, or a plugin \"slug:name\" key).",
        ));
    }
    if let Some(id) = menu_id {
        get_menu(db, site_id, id).await?;
    }
    let mut locations = get_menu_locations(db, site_id).await?;
    match menu_id {
        None => {
            locations.remove(&loc);
        }
        Some(id) => {
            locations.insert(loc, id);
        }
    }
    wordless_multisite::set_site_option(db, site_id, MENU_LOCATIONS_OPTION, &locations).await?;
    Ok(locations)
}

/// The `GET /api/menus/location/:location` payload.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuByLocation {
    pub location: String,
    pub menu: Option<Menu>,
    pub items: Vec<MenuItem>,
}

/// Resolve the menu assigned to a location, with its items (empty
/// when unassigned). Items are filtered by the viewer's visibility
/// rules (contract §5); the admin list endpoint does not filter.
pub async fn resolve_menu_by_location(
    db: &dyn Db,
    site_id: i64,
    location: &str,
    viewer: &MenuViewer,
) -> Result<MenuByLocation, WordlessError> {
    let canonical = wordless_kernel::menu::canonical_location_key(location).into_owned();
    let locations = get_menu_locations(db, site_id).await?;
    let menu_id = locations.get(&canonical).copied();
    match menu_id {
        None => Ok(MenuByLocation {
            location: canonical,
            menu: None,
            items: Vec::new(),
        }),
        Some(id) => {
            let menu = get_menu(db, site_id, id).await?;
            let items = list_menu_items(db, site_id, id).await?;
            Ok(MenuByLocation {
                location: canonical,
                menu: Some(menu),
                items: filter_visible_items(items, viewer),
            })
        }
    }
}
