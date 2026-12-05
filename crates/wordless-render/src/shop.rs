//! Shop pages (P3) — port of v1 `src/modules/render/service.ts`
//! shop section (`renderShop`, `renderProductPage`,
//! `renderCartPage`, `renderTestCheckout`, `renderCheckoutResult`).
//!
//! The storefront is server-rendered forms (no JavaScript): add-to-cart
//! and checkout post to `/shop/*` routes, which redirect back here.
//! Prices are formatted from integer minor units
//! (`wordless-commerce` `format_money`). Shop pages render through
//! the active block theme as a synthetic "page" post, exactly like
//! v1's `shopPost` helper; the fallback M2 layout uses the same HTML
//! plus its own `<h1>`.

use wordless_commerce::money::format_money;
use wordless_commerce::orders::list_orders_by_email;
use wordless_commerce::products::{get_product, list_products};
use wordless_commerce::types::ProductList;
use wordless_commerce::{Cart, Order, Product};
use wordless_db::row::{row_int, row_text};
use wordless_db::{Db, Param, Row};
use wordless_integrations::social::share_links;
use wordless_kernel::error::WordlessError;

use crate::blocks::{escape_html, plain_text_excerpt, render_content};
use crate::feeds::site_url;
use crate::pages::{
    finish_page, get_posts_per_page, nav_items, pagination, site_info, template_nav, FallbackPage,
    RenderOptions, RenderedPage,
};
use crate::templates::{TemplateContext, TemplateKind, TemplatePostData};

/// WooCommerce data for the storefront, parsed from the Woo Worker's
/// JSON (size remedy, 2026-11-20: this crate cannot depend on
/// `wordless-woocommerce` — it lives in another Worker now). Only the
/// fields the forms need; unknown fields are ignored and missing ones
/// default, so a Woo Worker answer always parses. Field names are
/// camelCase, as the Woo Worker's serde shapes.
#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WooProductView {
    pub variations: Vec<WooVariationView>,
    pub attributes: Vec<WooAttributeView>,
}

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WooVariationView {
    pub label: String,
    pub effective_price_minor: i64,
    pub status: String,
    pub stock: i64,
}

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WooAttributeView {
    pub name: String,
    pub slug: String,
    pub options: Vec<String>,
    pub is_variation: bool,
}

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WooZoneView {
    pub zone: WooZoneNameView,
    pub methods: Vec<WooMethodView>,
}

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WooZoneNameView {
    pub name: String,
}

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WooMethodView {
    pub id: i64,
    #[serde(rename = "type")]
    pub method_type: String,
    pub cost_minor: i64,
    pub min_order_minor: i64,
    pub name: String,
}

/// Shop pages render through the active block theme as a synthetic
/// "page" post (v1 `shopPost`).
fn shop_post(title: &str, url: &str, content_html: String) -> TemplatePostData {
    TemplatePostData {
        title: title.to_string(),
        date: String::new(),
        excerpt: String::new(),
        content_html,
        url: url.to_string(),
        comment_count: 0,
        terms: Vec::new(),
        ..Default::default()
    }
}

fn stock_note(product: &Product) -> String {
    if product.stock < 0 {
        String::new()
    } else if product.stock == 0 {
        " <span class=\"stock-out\">Out of stock</span>".to_string()
    } else if product.stock <= 5 {
        format!(
            " <span class=\"stock-low\">Only {} left</span>",
            product.stock
        )
    } else {
        String::new()
    }
}

fn add_to_cart_form(product: &Product, redirect_to: &str) -> String {
    if product.stock == 0 {
        return "<p><em>Out of stock.</em></p>".to_string();
    }
    format!(
        "<form method=\"post\" action=\"/shop/cart/add\">\n<input type=\"hidden\" name=\"productId\" value=\"{}\">\n<input type=\"hidden\" name=\"redirectTo\" value=\"{}\">\n<label>Quantity <input type=\"number\" name=\"quantity\" value=\"1\" min=\"1\" max=\"99\" style=\"width:4em\"></label>\n<button type=\"submit\">Add to cart</button>\n</form>",
        product.id,
        escape_html(redirect_to)
    )
}

/// P8: the add-to-cart form for a variable product — one `<select>`
/// per variation attribute (server-rendered, no JavaScript). The
/// `/shop/cart/add` handler resolves the chosen attributes to a
/// variation id; a simple product (or a variable product whose Woo
/// detail could not be loaded) falls back to the plain form.
fn add_to_cart_form_woo(
    product: &Product,
    woo: Option<&WooProductView>,
    redirect_to: &str,
) -> String {
    let Some(woo) = woo else {
        return add_to_cart_form(product, redirect_to);
    };
    if product.product_type != "variable" {
        return add_to_cart_form(product, redirect_to);
    }
    let published: Vec<&WooVariationView> = woo
        .variations
        .iter()
        .filter(|v| v.status == "published")
        .collect();
    if published.is_empty() {
        return "<p><em>No variations available yet.</em></p>".to_string();
    }
    let selectors: Vec<String> = woo
        .attributes
        .iter()
        .filter(|a| a.is_variation)
        .map(|a| {
            let options: Vec<String> = a
                .options
                .iter()
                .map(|o| {
                    format!(
                        "<option value=\"{}\">{}</option>",
                        escape_html(o),
                        escape_html(o)
                    )
                })
                .collect();
            format!(
                "<label>{} <select name=\"attr_{}\">{}</select></label>\n",
                escape_html(&a.name),
                escape_html(&a.slug),
                options.join("")
            )
        })
        .collect();
    let rows: Vec<String> = published
        .iter()
        .map(|v| {
            let stock = if v.stock == 0 {
                " <span class=\"stock-out\">Out of stock</span>".to_string()
            } else if v.stock <= 5 {
                format!(" <span class=\"stock-low\">Only {} left</span>", v.stock)
            } else {
                String::new()
            };
            format!(
                "<li>{} — {}{}</li>",
                escape_html(&v.label),
                escape_html(&format_money(v.effective_price_minor, &product.currency)),
                stock
            )
        })
        .collect();
    format!(
        "<ul class=\"variation-list\">{}</ul>\n<form method=\"post\" action=\"/shop/cart/add\">\n<input type=\"hidden\" name=\"productId\" value=\"{}\">\n<input type=\"hidden\" name=\"redirectTo\" value=\"{}\">\n{}<label>Quantity <input type=\"number\" name=\"quantity\" value=\"1\" min=\"1\" max=\"99\" style=\"width:4em\"></label>\n<button type=\"submit\">Add to cart</button>\n</form>",
        rows.join(""),
        product.id,
        escape_html(redirect_to),
        selectors.join("")
    )
}

/// The shop listing (`GET /shop`). `cart` is the visitor's current
/// cart, when one exists (v1 reads it from `opts.cartToken`).
pub async fn render_shop(
    db: &dyn Db,
    site_id: i64,
    page: i64,
    cart: Option<&Cart>,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let per_page = get_posts_per_page(db, site_id).await?;
    let result = list_products(db, Some("published"), page, per_page).await?;
    let cart_link = match cart {
        Some(c) if !c.lines.is_empty() => format!(
            "<p><a href=\"/shop/cart\">View cart ({} item{} — {})</a></p>",
            c.lines.len(),
            if c.lines.len() == 1 { "" } else { "s" },
            escape_html(&format_money(c.total_minor, &c.currency))
        ),
        _ => String::new(),
    };
    let inner = if result.products.is_empty() {
        format!("{cart_link}<p>No products for sale yet.</p>")
    } else {
        let items: Vec<String> = result
            .products
            .iter()
            .map(|p| {
                let desc = if p.description.is_empty() {
                    String::new()
                } else {
                    format!(
                        "<p>{}</p>",
                        escape_html(&plain_text_excerpt(&p.description, 160))
                    )
                };
                format!(
                    "<li><h2><a href=\"/shop/{}\">{}</a></h2><p class=\"price\">{}</p>{}{}</li>",
                    escape_html(&p.slug),
                    escape_html(&p.name),
                    escape_html(&format_money(p.price_minor, &p.currency)),
                    stock_note(p),
                    desc
                )
            })
            .collect();
        format!(
            "{cart_link}<ul class=\"product-list\">{}</ul>{}",
            items.join(""),
            pagination(page, result.total_pages, "/shop", "")
        )
    };
    let body = format!("<h1>Shop</h1>{inner}");
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Page,
    );
    ctx.title = "Shop".to_string();
    ctx.post = Some(shop_post("Shop", "/shop", inner));
    ctx.page = page;
    ctx.total_pages = result.total_pages;
    ctx.base_url = "/shop".to_string();
    finish_page(
        db,
        opts,
        ctx,
        FallbackPage {
            title: "Shop".to_string(),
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

/// One product (`GET /shop/:slug`).
pub async fn render_product_page(
    db: &dyn Db,
    site_id: i64,
    product: &Product,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let url = format!("/shop/{}", product.slug);
    let share = share_links(&format!("{}{}", site_url(db, site_id).await?, url), &product.name);
    let share_html = format!(
        "<section class=\"share\"><h2>Share this</h2><p><a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">X</a> · <a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">Facebook</a> · <a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">WhatsApp</a> · <a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">Telegram</a></p></section>",
        escape_html(&share.x),
        escape_html(&share.facebook),
        escape_html(&share.whatsapp),
        escape_html(&share.telegram)
    );
    let desc = if product.description.is_empty() {
        "<p>No description yet.</p>".to_string()
    } else {
        render_content(&product.description)
    };
    // P8: variable products get the attribute selectors + variation
    // list; the parent's own stock is ignored for them (real stock
    // is per variation) and its price is the minimum variation
    // price, shown as "From …".
    // Size remedy: the Woo detail comes from the Woo Worker via
    // RenderOptions. Best-effort — a missing/unreachable Woo Worker
    // falls back to the plain form, same as a variable product whose
    // Woo detail could not be loaded before the split.
    let woo: Option<WooProductView> = if product.product_type == "variable" {
        match &opts.woo_client {
            Some(client) => client
                .get_product(product.id)
                .await
                .ok()
                .and_then(|v| serde_json::from_value(v).ok()),
            None => None,
        }
    } else {
        None
    };
    let is_variable = woo.is_some();
    let price_html = if is_variable {
        format!(
            "From {}",
            format_money(product.price_minor, &product.currency)
        )
    } else {
        format_money(product.price_minor, &product.currency)
    };
    let stock_html = if is_variable {
        String::new()
    } else {
        stock_note(product)
    };
    let form_html = add_to_cart_form_woo(product, woo.as_ref(), &url);
    let inner = format!(
        "<article>\n<p class=\"price\">{}</p>{}\n{}\n{}\n<p><a href=\"/shop\">&larr; Back to the shop</a></p>\n</article>\n{}",
        escape_html(&price_html),
        stock_html,
        desc,
        form_html,
        share_html
    );
    let body = format!(
        "<article>\n<h1>{}</h1>\n<p class=\"price\">{}</p>{}\n{}\n{}\n<p><a href=\"/shop\">&larr; Back to the shop</a></p>\n</article>\n{}",
        escape_html(&product.name),
        escape_html(&price_html),
        stock_html,
        desc,
        form_html,
        share_html
    );
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        // P4: a product page resolves through the theme's
        // `product.html` when it ships one (Storefront does), else
        // the page template, then the index.
        TemplateKind::Product,
    );
    ctx.title = product.name.clone();
    ctx.post = Some(shop_post(&product.name, &url, inner));
    ctx.page = 1;
    ctx.total_pages = 1;
    ctx.base_url = url.clone();
    finish_page(
        db,
        opts,
        ctx,
        FallbackPage {
            title: product.name.clone(),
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

/// The cart (`GET /shop/cart`).
pub async fn render_cart_page(
    db: &dyn Db,
    site_id: i64,
    cart: &Cart,
    opts: &RenderOptions,
    notice: Option<&str>,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let notice_html = notice
        .map(|n| format!("<p class=\"notice\">{}</p>", escape_html(n)))
        .unwrap_or_default();
    let lines = if cart.lines.is_empty() {
        "<p>Your cart is empty.</p>".to_string()
    } else {
        let rows: Vec<String> = cart
            .lines
            .iter()
            .map(|l| {
                // P8: a variation line shows its label ("Size: M,
                // Colour: Red") and carries its variation id in both
                // forms, so quantity/removal hit the right line.
                let label = l
                    .variation_label
                    .as_ref()
                    .map(|v| format!("<br><small>{}</small>", escape_html(v)))
                    .unwrap_or_default();
                let variation_field = l
                    .variation_id
                    .map(|v| {
                        format!(
                            "<input type=\"hidden\" name=\"variationId\" value=\"{}\">",
                            v
                        )
                    })
                    .unwrap_or_default();
                format!(
                    "<tr><td><a href=\"/shop/{}\">{}</a>{}</td><td>{}</td><td><form method=\"post\" action=\"/shop/cart/quantity\" style=\"display:inline\"><input type=\"hidden\" name=\"productId\" value=\"{}\">{}<input type=\"number\" name=\"quantity\" value=\"{}\" min=\"0\" max=\"99\" style=\"width:4em\"><button type=\"submit\">Update</button></form></td><td>{}</td><td><form method=\"post\" action=\"/shop/cart/remove\" style=\"display:inline\"><input type=\"hidden\" name=\"productId\" value=\"{}\">{}<button type=\"submit\">Remove</button></form></td></tr>",
                    escape_html(&l.slug),
                    escape_html(&l.name),
                    label,
                    escape_html(&format_money(l.price_minor, &l.currency)),
                    l.product_id,
                    variation_field,
                    l.quantity,
                    escape_html(&format_money(l.line_total_minor, &l.currency)),
                    l.product_id,
                    variation_field
                )
            })
            .collect();
        let currency_note = cart
            .currency_note
            .as_ref()
            .map(|n| format!("<p><em>{}</em></p>", escape_html(n)))
            .unwrap_or_default();
        // P8: the checkout form takes a coupon code, the customer's
        // country (tax + shipping), and an optional shipping method.
        // Methods are listed grouped by zone; the empty choice means
        // "cheapest applicable" (free shipping when its threshold is
        // met). The checkout validates the method against the zone
        // for the country given and 303s back with a notice when it
        // does not belong there.
        // Size remedy: shipping zones come from the Woo Worker via
        // RenderOptions. Best-effort — a missing/unreachable Woo
        // Worker means no shipping-method selector (the checkout
        // still validates server-side).
        let zones: Vec<WooZoneView> = match &opts.woo_client {
            Some(client) => client
                .zones()
                .await
                .ok()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let method_options: Vec<String> = zones
            .iter()
            .flat_map(|z| {
                z.methods.iter().map(|m| {
                    let cost = if m.method_type == "free_shipping" {
                        format!(
                            "free over {}",
                            format_money(m.min_order_minor, &cart.currency)
                        )
                    } else {
                        format_money(m.cost_minor, &cart.currency)
                    };
                    format!(
                        "<option value=\"{}\">{} — {} ({})</option>",
                        m.id,
                        escape_html(&z.zone.name),
                        escape_html(&m.name),
                        escape_html(&cost)
                    )
                })
            })
            .collect();
        let method_field = if method_options.is_empty() {
            String::new()
        } else {
            format!(
                "<label for=\"checkout-shipping\">Shipping method</label>\n<select id=\"checkout-shipping\" name=\"shippingMethodId\"><option value=\"\">Cheapest available</option>{}</select>\n",
                method_options.join("")
            )
        };
        format!(
            "<table><thead><tr><th>Product</th><th>Price</th><th>Quantity</th><th>Total</th><th></th></tr></thead><tbody>{}</tbody></table>\n<p><strong>Total: {}</strong></p>{}<h2>Checkout</h2>\n<form method=\"post\" action=\"/shop/checkout\">\n<label for=\"checkout-name\">Name</label>\n<input id=\"checkout-name\" name=\"customerName\" required maxlength=\"200\">\n<label for=\"checkout-email\">Email</label>\n<input id=\"checkout-email\" name=\"customerEmail\" type=\"email\" required maxlength=\"100\">\n<label for=\"checkout-coupon\">Coupon code (optional)</label>\n<input id=\"checkout-coupon\" name=\"couponCode\" maxlength=\"50\">\n<label for=\"checkout-country\">Country (2-letter code, for tax and shipping)</label>\n<input id=\"checkout-country\" name=\"country\" maxlength=\"2\" style=\"width:4em\">\n{}<button type=\"submit\">Continue to payment</button>\n</form>\n<p><small>Payment is processed by the store's configured payment provider. No payment provider is configured yet? The checkout will say so instead of taking your money.</small></p>",
            rows.join(""),
            escape_html(&format_money(cart.total_minor, &cart.currency)),
            currency_note,
            method_field
        )
    };
    let body = format!("<h1>Your cart</h1>{notice_html}{lines}<p><a href=\"/shop\">&larr; Continue shopping</a></p>");
    let inner =
        format!("{notice_html}{lines}<p><a href=\"/shop\">&larr; Continue shopping</a></p>");
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Page,
    );
    ctx.title = "Your cart".to_string();
    ctx.post = Some(shop_post("Your cart", "/shop/cart", inner));
    ctx.page = 1;
    ctx.total_pages = 1;
    ctx.base_url = "/shop/cart".to_string();
    finish_page(
        db,
        opts,
        ctx,
        FallbackPage {
            title: "Your cart".to_string(),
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

/// Mock (test-mode) checkout page: explains that no money moves and
/// offers the simulated payment.
pub async fn render_test_checkout(
    db: &dyn Db,
    site_id: i64,
    order: &Order,
    reference: &str,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let inner = format!(
        "<p><strong>This is a test checkout — no money moves.</strong> The store is using the mock payment provider (local development / tests only).</p>\n<p>Order {} — total {}.</p>\n<form method=\"post\" action=\"/shop/checkout/test\">\n<input type=\"hidden\" name=\"orderId\" value=\"{}\">\n<input type=\"hidden\" name=\"reference\" value=\"{}\">\n<button type=\"submit\">Simulate successful payment (test only)</button>\n</form>\n<p><a href=\"/shop/cart\">Back to cart</a></p>",
        escape_html(&order.id),
        escape_html(&format_money(order.total_minor, &order.currency)),
        escape_html(&order.id),
        escape_html(reference)
    );
    let body = format!("<h1>Test checkout</h1>\n{inner}");
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Page,
    );
    ctx.title = "Test checkout".to_string();
    ctx.post = Some(shop_post("Test checkout", "/shop/checkout/test", inner));
    ctx.page = 1;
    ctx.total_pages = 1;
    ctx.base_url = "/shop/checkout/test".to_string();
    finish_page(
        db,
        opts,
        ctx,
        FallbackPage {
            title: "Test checkout".to_string(),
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

/// Checkout result (`GET /shop/checkout/success` and `/cancelled`).
pub async fn render_checkout_result(
    db: &dyn Db,
    site_id: i64,
    order: Option<&Order>,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let (title, body, inner) = match order {
        None => (
            "Checkout".to_string(),
            "<h1>Order not found</h1><p>We could not find that order. <a href=\"/shop\">Back to the shop</a>.</p>".to_string(),
            "<p>We could not find that order. <a href=\"/shop\">Back to the shop</a>.</p>".to_string(),
        ),
        Some(o) => {
            let items: Vec<String> = o
                .items
                .iter()
                .map(|i| {
                    format!(
                        "<li>{} × {} — {}</li>",
                        escape_html(&i.name),
                        i.quantity,
                        escape_html(&format_money(i.price_minor * i.quantity, &o.currency))
                    )
                })
                .collect();
            let heading = if o.status == "paid" || o.status == "fulfilled" {
                "Thank you — your order is confirmed".to_string()
            } else {
                format!("Order {}", o.status)
            };
            let pending_note = if o.status == "pending" {
                " — payment has not been confirmed yet. If you paid, the provider webhook may still be on its way; this page refreshes the status."
            } else {
                ""
            };
            let body = format!(
                "<h1>{}</h1>\n<p>Order {} — {}.</p>\n<ul>{}</ul>\n<p>Status: <strong>{}</strong>{}</p>\n<p><a href=\"/shop\">Back to the shop</a></p>",
                escape_html(&heading),
                escape_html(&o.id),
                escape_html(&format_money(o.total_minor, &o.currency)),
                items.join(""),
                escape_html(&o.status),
                pending_note
            );
            let inner = format!(
                "<p>Order {} — {}.</p>\n<ul>{}</ul>\n<p>Status: <strong>{}</strong>{}</p>\n<p><a href=\"/shop\">Back to the shop</a></p>",
                escape_html(&o.id),
                escape_html(&format_money(o.total_minor, &o.currency)),
                items.join(""),
                escape_html(&o.status),
                pending_note
            );
            (heading, body, inner)
        }
    };
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Page,
    );
    ctx.title = title.clone();
    ctx.post = Some(shop_post(&title, "/shop/checkout/success", inner));
    ctx.page = 1;
    ctx.total_pages = 1;
    ctx.base_url = "/shop/checkout/success".to_string();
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

// ---------------------------------------------------------------------------
// Suite frontend: Market — category pages, customer account, vendor dashboard
// (v3 suite frontends). All three render through the same theme path as
// the shop above, and all three are reached only behind the Market gate
// in the main Worker (`require_market`); an inactive Market plugin
// answers 404 before any of this code runs.

/// One shop category: a `product_cat` term (written by the WooCommerce
/// import / product editor into `wl_woo_product_terms`), with its URL
/// slug and the number of published products in it.
#[derive(Debug, Clone, PartialEq)]
pub struct ShopCategory {
    pub name: String,
    pub slug: String,
    pub product_count: i64,
}

/// URL slug for a category name: lowercase, words joined with `-`,
/// anything else dropped. `Grains & Flours` → `grains-flours`.
pub fn category_slug(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// Every category that has at least one published product, with
/// counts, most products first.
pub async fn list_shop_categories(db: &dyn Db) -> Result<Vec<ShopCategory>, WordlessError> {
    let rows = db
        .prepare(
            "SELECT t.term, COUNT(*) AS n FROM wl_woo_product_terms t \
             JOIN wl_products p ON p.id = t.product_id AND p.status = 'published' \
             WHERE t.taxonomy = 'product_cat' GROUP BY t.term ORDER BY n DESC, t.term ASC",
        )
        .all::<Row>()
        .await?;
    Ok(rows
        .iter()
        .map(|r| {
            let name = row_text(r, "term");
            let slug = category_slug(&name);
            ShopCategory {
                name,
                slug,
                product_count: row_int(r, "n"),
            }
        })
        .filter(|c| !c.slug.is_empty())
        .collect())
}

/// Published products in one category, newest first. `None` when no
/// category matches the slug (the handler answers 404). A product
/// only appears in a category its editor tagged it with; untagged
/// products live on `/shop` only.
pub async fn list_category_products(
    db: &dyn Db,
    slug: &str,
    page: i64,
    per_page: i64,
) -> Result<Option<(ShopCategory, ProductList)>, WordlessError> {
    let categories = list_shop_categories(db).await?;
    let Some(category) = categories.into_iter().find(|c| c.slug == slug) else {
        return Ok(None);
    };
    let page = page.max(1);
    let per_page = per_page.clamp(1, 100);
    let offset = (page - 1) * per_page;
    let total_row: Option<Row> = db
        .prepare(
            "SELECT COUNT(*) AS n FROM wl_woo_product_terms t \
             JOIN wl_products p ON p.id = t.product_id AND p.status = 'published' \
             WHERE t.taxonomy = 'product_cat' AND t.term = ?",
        )
        .bind(vec![Param::Text(category.name.clone())])
        .first()
        .await?;
    let total = total_row.as_ref().map(|r| row_int(r, "n")).unwrap_or(0);
    let id_rows = db
        .prepare(
            "SELECT p.id FROM wl_products p JOIN wl_woo_product_terms t ON t.product_id = p.id \
             WHERE t.taxonomy = 'product_cat' AND t.term = ? AND p.status = 'published' \
             ORDER BY p.id DESC LIMIT ? OFFSET ?",
        )
        .bind(vec![
            Param::Text(category.name.clone()),
            Param::Integer(per_page),
            Param::Integer(offset),
        ])
        .all::<Row>()
        .await?;
    let mut products = Vec::new();
    for r in &id_rows {
        if let Some(p) = get_product(db, row_int(r, "id")).await? {
            if p.status == "published" {
                products.push(p);
            }
        }
    }
    Ok(Some((
        category,
        ProductList {
            products,
            total,
            page,
            per_page,
            total_pages: ((total + per_page - 1) / per_page).max(1),
        },
    )))
}

fn product_card(p: &Product) -> String {
    let desc = if p.description.is_empty() {
        String::new()
    } else {
        format!(
            "<p>{}</p>",
            escape_html(&plain_text_excerpt(&p.description, 160))
        )
    };
    format!(
        "<li><h2><a href=\"/shop/{}\">{}</a></h2><p class=\"price\">{}</p>{}{}</li>",
        escape_html(&p.slug),
        escape_html(&p.name),
        escape_html(&format_money(p.price_minor, &p.currency)),
        stock_note(p),
        desc
    )
}

/// One category page (`GET /shop/category/:slug`): the category's
/// products plus links to the other categories.
pub async fn render_category_page(
    db: &dyn Db,
    site_id: i64,
    category: &ShopCategory,
    result: &ProductList,
    page: i64,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let others = list_shop_categories(db).await?;
    let other_links: Vec<String> = others
        .iter()
        .filter(|c| c.slug != category.slug)
        .map(|c| {
            format!(
                "<li><a href=\"/shop/category/{}\">{} ({})</a></li>",
                escape_html(&c.slug),
                escape_html(&c.name),
                c.product_count
            )
        })
        .collect();
    let cats_html = if other_links.is_empty() {
        String::new()
    } else {
        format!(
            "<h2>More categories</h2><ul class=\"category-list\">{}</ul>",
            other_links.join("")
        )
    };
    let base = format!("/shop/category/{}", category.slug);
    let list = if result.products.is_empty() {
        "<p>No products in this category yet.</p>".to_string()
    } else {
        let items: Vec<String> = result.products.iter().map(product_card).collect();
        format!(
            "<ul class=\"product-list\">{}</ul>{}",
            items.join(""),
            pagination(page, result.total_pages, &base, "")
        )
    };
    let title = category.name.clone();
    let body = format!(
        "<h1>{}</h1>\n<p>{} product{}.</p>\n{list}{cats_html}<p><a href=\"/shop\">&larr; All products</a></p>",
        escape_html(&title),
        result.total,
        if result.total == 1 { "" } else { "s" },
    );
    let inner = format!(
        "<p>{} product{}.</p>\n{list}{cats_html}<p><a href=\"/shop\">&larr; All products</a></p>",
        result.total,
        if result.total == 1 { "" } else { "s" },
    );
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Page,
    );
    ctx.title = title.clone();
    ctx.post = Some(shop_post(&title, &base, inner));
    ctx.page = page;
    ctx.total_pages = result.total_pages;
    ctx.base_url = base;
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

/// The customer account page (`GET /shop/account`): the signed-in
/// customer's own orders, newest first. Only orders whose payment
/// was verified show as paid — a pending order means the provider
/// has not confirmed payment yet, never a completed purchase.
pub async fn render_account_page(
    db: &dyn Db,
    site_id: i64,
    email: &str,
    display_name: &str,
    page: i64,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let list = list_orders_by_email(db, email, page, 20).await?;
    let rows: Vec<String> = list
        .orders
        .iter()
        .map(|o| {
            let paid = if o.status == "paid" || o.status == "fulfilled" {
                "Paid".to_string()
            } else if o.status == "pending" {
                "Payment not confirmed yet".to_string()
            } else {
                "Cancelled".to_string()
            };
            format!(
                "<tr><td><a href=\"/shop/account/orders/{}\">{}</a></td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape_html(&o.id),
                escape_html(&o.id),
                escape_html(&format_money(o.total_minor, &o.currency)),
                escape_html(&paid),
                escape_html(&o.created_at)
            )
        })
        .collect();
    let orders_html = if rows.is_empty() {
        "<p>You have no orders yet. <a href=\"/shop\">Browse the shop</a>.</p>".to_string()
    } else {
        format!(
            "<table><thead><tr><th>Order</th><th>Total</th><th>Status</th><th>Placed</th></tr></thead><tbody>{}</tbody></table>{}",
            rows.join(""),
            pagination(page, list.total_pages, "/shop/account", "")
        )
    };
    let title = "My account".to_string();
    let body = format!(
        "<h1>{}</h1>\n<p>Signed in as {} ({})</p>\n<h2>Your orders</h2>\n{orders_html}<p><a href=\"/shop\">&larr; Back to the shop</a></p>",
        escape_html(&title),
        escape_html(display_name),
        escape_html(email),
    );
    let inner = format!(
        "<p>Signed in as {} ({})</p>\n<h2>Your orders</h2>\n{orders_html}<p><a href=\"/shop\">&larr; Back to the shop</a></p>",
        escape_html(display_name),
        escape_html(email),
    );
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Page,
    );
    ctx.title = title.clone();
    ctx.post = Some(shop_post(&title, "/shop/account", inner));
    ctx.page = page;
    ctx.total_pages = list.total_pages;
    ctx.base_url = "/shop/account".to_string();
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

/// One order on the account page (`GET /shop/account/orders/:id`).
/// The handler checks the order belongs to the viewer before calling
/// this — an order's items, totals and payment reference are the
/// customer's receipt.
pub async fn render_account_order_page(
    db: &dyn Db,
    site_id: i64,
    order: &Order,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let items: Vec<String> = order
        .items
        .iter()
        .map(|i| {
            format!(
                "<li>{} × {} — {}</li>",
                escape_html(&i.name),
                i.quantity,
                escape_html(&format_money(i.price_minor * i.quantity, &order.currency))
            )
        })
        .collect();
    let status_note = match order.status.as_str() {
        "paid" | "fulfilled" => "Payment confirmed by the provider.",
        "pending" => {
            "Payment has not been confirmed yet. If you paid, the provider webhook may still be on its way."
        }
        _ => "This order was cancelled.",
    };
    let title = format!("Order {}", order.id);
    let body = format!(
        "<h1>{}</h1>\n<p>Total {}.</p>\n<ul>{}</ul>\n<p>Status: <strong>{}</strong> — {}</p>\n<p>Payment: {} {}</p>\n<p><a href=\"/shop/account\">&larr; Your orders</a></p>",
        escape_html(&title),
        escape_html(&format_money(order.total_minor, &order.currency)),
        items.join(""),
        escape_html(&order.status),
        status_note,
        escape_html(&order.payment_provider),
        escape_html(&order.payment_reference),
    );
    let inner = format!(
        "<p>Total {}.</p>\n<ul>{}</ul>\n<p>Status: <strong>{}</strong> — {}</p>\n<p>Payment: {} {}</p>\n<p><a href=\"/shop/account\">&larr; Your orders</a></p>",
        escape_html(&format_money(order.total_minor, &order.currency)),
        items.join(""),
        escape_html(&order.status),
        status_note,
        escape_html(&order.payment_provider),
        escape_html(&order.payment_reference),
    );
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Page,
    );
    ctx.title = title.clone();
    ctx.post = Some(shop_post(
        &title,
        &format!("/shop/account/orders/{}", order.id),
        inner,
    ));
    ctx.page = 1;
    ctx.total_pages = 1;
    ctx.base_url = format!("/shop/account/orders/{}", order.id);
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

/// The numbers behind the vendor dashboard. There is no separate
/// vendor account type: the shop manager is whoever can manage shop
/// content (`edit_posts`), and these are the shop's own numbers —
/// revenue counts only orders whose payment was verified (paid or
/// fulfilled), never pending ones.
#[derive(Debug, Clone, PartialEq)]
pub struct VendorStats {
    pub product_count: i64,
    pub published_count: i64,
    pub order_count: i64,
    pub paid_order_count: i64,
    pub revenue_minor: i64,
    pub currency: String,
    pub low_stock: Vec<Product>,
}

pub async fn vendor_stats(db: &dyn Db) -> Result<VendorStats, WordlessError> {
    async fn count(db: &dyn Db, sql: &str) -> Result<i64, WordlessError> {
        Ok(db
            .prepare(sql)
            .first()
            .await?
            .as_ref()
            .map(|r| row_int(r, "n"))
            .unwrap_or(0))
    }
    let product_count = count(db, "SELECT COUNT(*) AS n FROM wl_products").await?;
    let published_count =
        count(db, "SELECT COUNT(*) AS n FROM wl_products WHERE status = 'published'").await?;
    let order_count = count(db, "SELECT COUNT(*) AS n FROM wl_orders").await?;
    let paid_order_count = count(
        db,
        "SELECT COUNT(*) AS n FROM wl_orders WHERE status IN ('paid', 'fulfilled')",
    )
    .await?;
    let revenue_row: Option<Row> = db
        .prepare(
            "SELECT COALESCE(SUM(total_minor), 0) AS n, \
             COALESCE((SELECT currency FROM wl_orders WHERE status IN ('paid', 'fulfilled') \
             ORDER BY created_at DESC LIMIT 1), 'NGN') AS currency \
             FROM wl_orders WHERE status IN ('paid', 'fulfilled')",
        )
        .first()
        .await?;
    let (revenue_minor, currency) = match &revenue_row {
        Some(r) => (
            row_int(r, "n"),
            {
                let c = row_text(r, "currency");
                if c.is_empty() {
                    "NGN".to_string()
                } else {
                    c
                }
            },
        ),
        None => (0, "NGN".to_string()),
    };
    let low_rows = db
        .prepare(
            "SELECT * FROM wl_products WHERE status = 'published' AND stock >= 0 AND stock <= 5 \
             ORDER BY stock ASC, id DESC LIMIT 10",
        )
        .all::<Row>()
        .await?;
    let low_stock = low_rows
        .iter()
        .map(wordless_commerce::products::row_to_product)
        .collect();
    Ok(VendorStats {
        product_count,
        published_count,
        order_count,
        paid_order_count,
        revenue_minor,
        currency,
        low_stock,
    })
}

/// The vendor dashboard (`GET /shop/vendor`): products, orders and
/// verified revenue at a glance, plus the low-stock list that needs
/// restocking. For the shop manager only — the handler checks
/// `edit_posts` before rendering.
pub async fn render_vendor_page(
    db: &dyn Db,
    site_id: i64,
    stats: &VendorStats,
    opts: &RenderOptions,
) -> Result<RenderedPage, WordlessError> {
    let (site_name, site_description) = site_info(db, site_id).await?;
    let nav = nav_items(db, site_id, "header", &opts.viewer).await?;
    let low = if stats.low_stock.is_empty() {
        "<p>No products are running low.</p>".to_string()
    } else {
        let rows: Vec<String> = stats
            .low_stock
            .iter()
            .map(|p| {
                format!(
                    "<li><a href=\"/shop/{}\">{}</a> — {}</li>",
                    escape_html(&p.slug),
                    escape_html(&p.name),
                    stock_note(p).trim()
                )
            })
            .collect();
        format!("<ul>{}</ul>", rows.join(""))
    };
    let title = "Seller dashboard".to_string();
    let body = format!(
        "<h1>{}</h1>\n<p>{} product{} ({} published) &middot; {} order{} ({} paid) &middot; revenue from verified payments: {}.</p>\n<h2>Running low</h2>\n{low}<p><a href=\"/shop\">View the shop</a> &middot; <a href=\"/admin\">Open the admin</a></p>",
        escape_html(&title),
        stats.product_count,
        if stats.product_count == 1 { "" } else { "s" },
        stats.published_count,
        stats.order_count,
        if stats.order_count == 1 { "" } else { "s" },
        stats.paid_order_count,
        escape_html(&format_money(stats.revenue_minor, &stats.currency)),
    );
    let inner = format!(
        "<p>{} product{} ({} published) &middot; {} order{} ({} paid) &middot; revenue from verified payments: {}.</p>\n<h2>Running low</h2>\n{low}<p><a href=\"/shop\">View the shop</a> &middot; <a href=\"/admin\">Open the admin</a></p>",
        stats.product_count,
        if stats.product_count == 1 { "" } else { "s" },
        stats.published_count,
        stats.order_count,
        if stats.order_count == 1 { "" } else { "s" },
        stats.paid_order_count,
        escape_html(&format_money(stats.revenue_minor, &stats.currency)),
    );
    let mut ctx = TemplateContext::new(
        &site_name,
        &site_description,
        template_nav(&nav),
        TemplateKind::Page,
    );
    ctx.title = title.clone();
    ctx.post = Some(shop_post(&title, "/shop/vendor", inner));
    ctx.page = 1;
    ctx.total_pages = 1;
    ctx.base_url = "/shop/vendor".to_string();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::SqliteDb;
    use futures_executor::block_on;

    const SHOP_SCHEMA: &str = "
CREATE TABLE wl_products (
  id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, slug TEXT NOT NULL UNIQUE,
  description TEXT NOT NULL DEFAULT '', price_minor INTEGER NOT NULL DEFAULT 0,
  currency TEXT NOT NULL DEFAULT 'NGN', stock INTEGER NOT NULL DEFAULT -1,
  status TEXT NOT NULL DEFAULT 'draft', image_id INTEGER NOT NULL DEFAULT 0,
  type TEXT NOT NULL DEFAULT 'simple', sku TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL DEFAULT '', updated_at TEXT NOT NULL DEFAULT '');
CREATE TABLE wl_orders (
  id TEXT PRIMARY KEY, customer_name TEXT NOT NULL DEFAULT '',
  customer_email TEXT NOT NULL DEFAULT '', total_minor INTEGER NOT NULL DEFAULT 0,
  currency TEXT NOT NULL DEFAULT 'NGN', status TEXT NOT NULL DEFAULT 'pending',
  payment_provider TEXT NOT NULL DEFAULT '', payment_reference TEXT NOT NULL DEFAULT '',
  stock_applied INTEGER NOT NULL DEFAULT 0, coupon_code TEXT,
  discount_minor INTEGER NOT NULL DEFAULT 0, tax_minor INTEGER NOT NULL DEFAULT 0,
  shipping_minor INTEGER NOT NULL DEFAULT 0, shipping_method TEXT NOT NULL DEFAULT '',
  source TEXT NOT NULL DEFAULT 'wordless', source_id TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL DEFAULT '', updated_at TEXT NOT NULL DEFAULT '');
CREATE TABLE wl_order_items (
  id INTEGER PRIMARY KEY AUTOINCREMENT, order_id TEXT NOT NULL,
  product_id INTEGER NOT NULL, name TEXT NOT NULL DEFAULT '',
  price_minor INTEGER NOT NULL DEFAULT 0, quantity INTEGER NOT NULL DEFAULT 1,
  variation_id INTEGER, variation_label TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL DEFAULT '');
CREATE TABLE wl_woo_product_terms (
  product_id INTEGER NOT NULL, taxonomy TEXT NOT NULL, term TEXT NOT NULL);";

    fn seeded_shop_db() -> SqliteDb {
        let db = SqliteDb::new();
        block_on(async {
            // One statement per prepare: the test Db runs a single
            // statement per call, so the schema is executed in parts.
            for stmt in SHOP_SCHEMA.split(";\n") {
                let stmt = stmt.trim();
                if stmt.is_empty() {
                    continue;
                }
                db.prepare(stmt).run().await.unwrap();
            }
            // Two published products in Grains, one draft, one in Provisions.
            db.prepare(
                "INSERT INTO wl_products (id, name, slug, description, price_minor, currency, stock, status, created_at, updated_at) VALUES \
                 (1, 'Garri Ijebu 5kg', 'garri-ijebu-5kg', 'Crunchy garri.', 12500, 'NGN', 10, 'published', '2026-12-01', '2026-12-01'), \
                 (2, 'Rice 25kg', 'rice-25kg', 'Long grain rice.', 45000, 'NGN', 2, 'published', '2026-12-01', '2026-12-01'), \
                 (3, 'Hidden Beans', 'hidden-beans', 'Not for sale yet.', 9000, 'NGN', 3, 'draft', '2026-12-01', '2026-12-01'), \
                 (4, 'Milo 500g', 'milo-500g', 'Chocolate drink.', 6500, 'NGN', 0, 'published', '2026-12-01', '2026-12-01')",
            )
            .run()
            .await
            .unwrap();
            db.prepare(
                "INSERT INTO wl_woo_product_terms (product_id, taxonomy, term) VALUES \
                 (1, 'product_cat', 'Grains'), (2, 'product_cat', 'Grains'), \
                 (3, 'product_cat', 'Grains'), (4, 'product_cat', 'Provisions')",
            )
            .run()
            .await
            .unwrap();
            // One paid order (Ada) and one pending order (Bola).
            db.prepare(
                "INSERT INTO wl_orders (id, customer_name, customer_email, total_minor, currency, status, payment_provider, payment_reference, created_at, updated_at) VALUES \
                 ('ord-ada-1', 'Ada', 'ada@example.test', 12500, 'NGN', 'paid', 'paystack', 'ref-ada-1', '2026-12-02', '2026-12-02'), \
                 ('ord-bola-1', 'Bola', 'bola@example.test', 45000, 'NGN', 'pending', 'paystack', 'ref-bola-1', '2026-12-02', '2026-12-02')",
            )
            .run()
            .await
            .unwrap();
            db.prepare(
                "INSERT INTO wl_order_items (order_id, product_id, name, price_minor, quantity, created_at) VALUES \
                 ('ord-ada-1', 1, 'Garri Ijebu 5kg', 12500, 1, '2026-12-02'), \
                 ('ord-bola-1', 2, 'Rice 25kg', 45000, 1, '2026-12-02')",
            )
            .run()
            .await
            .unwrap();
        });
        db
    }

    #[test]
    fn category_slugs_are_url_safe() {
        assert_eq!(category_slug("Grains"), "grains");
        assert_eq!(category_slug("Grains & Flours"), "grains-flours");
        assert_eq!(category_slug("  Provisions  "), "provisions");
        assert_eq!(category_slug(""), "");
    }

    #[test]
    fn categories_count_published_products_only() {
        let db = seeded_shop_db();
        block_on(async {
            let cats = list_shop_categories(&db).await.unwrap();
            assert_eq!(cats.len(), 2);
            // Grains has 2 published (the draft beans do not count).
            assert_eq!(cats[0].name, "Grains");
            assert_eq!(cats[0].slug, "grains");
            assert_eq!(cats[0].product_count, 2);
            assert_eq!(cats[1].name, "Provisions");
            assert_eq!(cats[1].product_count, 1);
            // Unknown slug: no category, so the handler 404s.
            assert!(list_category_products(&db, "no-such-cat", 1, 20)
                .await
                .unwrap()
                .is_none());
            let (cat, list) = list_category_products(&db, "grains", 1, 20)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(cat.name, "Grains");
            assert_eq!(list.total, 2);
            assert_eq!(list.products.len(), 2);
            assert!(list.products.iter().all(|p| p.status == "published"));
        });
    }

    #[test]
    fn category_page_lists_products_and_other_categories() {
        let db = seeded_shop_db();
        block_on(async {
            let (_, list) = list_category_products(&db, "grains", 1, 20)
                .await
                .unwrap()
                .unwrap();
            let cat = ShopCategory {
                name: "Grains".to_string(),
                slug: "grains".to_string(),
                product_count: 2,
            };
            let page = render_category_page(&db, 1, &cat, &list, 1, &RenderOptions::default())
                .await
                .unwrap();
            assert!(page.html.contains("Grains"), "{}", page.html);
            assert!(page.html.contains("Garri Ijebu 5kg"), "{}", page.html);
            assert!(page.html.contains("Rice 25kg"), "{}", page.html);
            assert!(!page.html.contains("Hidden Beans"), "{}", page.html);
            assert!(page.html.contains("/shop/category/provisions"), "{}", page.html);
        });
    }

    #[test]
    fn account_page_shows_only_the_customers_own_orders() {
        let db = seeded_shop_db();
        block_on(async {
            let page = render_account_page(
                &db,
                1,
                "ada@example.test",
                "Ada",
                1,
                &RenderOptions::default(),
            )
            .await
            .unwrap();
            assert!(page.html.contains("ord-ada-1"), "{}", page.html);
            assert!(!page.html.contains("ord-bola-1"), "{}", page.html);
            assert!(page.html.contains("Paid"), "{}", page.html);
            let order = wordless_commerce::orders::get_order(&db, "ord-bola-1")
                .await
                .unwrap()
                .unwrap();
            let detail = render_account_order_page(&db, 1, &order, &RenderOptions::default())
                .await
                .unwrap();
            assert!(detail.html.contains("Payment has not been confirmed yet"), "{}", detail.html);
            assert!(detail.html.contains("Rice 25kg"), "{}", detail.html);
        });
    }

    #[test]
    fn vendor_stats_count_only_verified_revenue() {
        let db = seeded_shop_db();
        block_on(async {
            let stats = vendor_stats(&db).await.unwrap();
            assert_eq!(stats.product_count, 4);
            assert_eq!(stats.published_count, 3);
            assert_eq!(stats.order_count, 2);
            assert_eq!(stats.paid_order_count, 1);
            // Only Ada's paid order counts as revenue; Bola's pending one does not.
            assert_eq!(stats.revenue_minor, 12500);
            assert_eq!(stats.currency, "NGN");
            // Rice (2 left) and Milo (0 left) are running low; garri (10) is not.
            assert_eq!(stats.low_stock.len(), 2);
            let page = render_vendor_page(&db, 1, &stats, &RenderOptions::default())
                .await
                .unwrap();
            assert!(page.html.contains("Seller dashboard"), "{}", page.html);
            assert!(page.html.contains("₦125") || page.html.contains("12,500"), "{}", page.html);
            assert!(page.html.contains("Rice 25kg"), "{}", page.html);
            assert!(!page.html.contains("Garri Ijebu 5kg"), "{}", page.html);
        });
    }
}
