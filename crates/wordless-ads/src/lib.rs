//! WORDLESS Ads (v3 plugin, `slug: "ads"`).
//!
//! AdSense and other ad networks, done the WORDLESS way: one
//! publisher id pasted once in Settings, ad units by slot id,
//! placements the owner controls, and no tracking code before
//! consent. The full contract lives in `docs/v3/10-ads-contract.md`.
//!
//! ## The consent rule (read this first)
//!
//! There was no site-wide consent setting before this plugin — the
//! privacy-first Analytics plugin stores no cookie and needs none.
//! Ads introduce the first consent surface, so the mode lives in
//! [`AdSettings::consent_mode`] and the Analytics plugin can reuse
//! [`ConsentMode`] / [`ConsentState`] later instead of inventing a
//! second one.
//!
//! The server NEVER emits a third-party ad script. Every tracking
//! unit renders as a labelled, reserved-space container carrying its
//! details as `data-wl-ad-*` attributes; the first-party client
//! script (`/wl-client.js`) loads the network code only when the
//! consent mode allows it. That keeps the 60-second anonymous page
//! cache safe: a cached page can never run a visitor's tracking code
//! before they have said yes.
//!
//! ## Public API
//!
//! * [`settings::load_settings`] / [`settings::save_settings`] —
//!   the site-wide settings (`wordless_ads_settings` option).
//! * [`store::create_unit`] / [`store::list_units`] /
//!   [`store::get_unit`] / [`store::update_unit`] /
//!   [`store::delete_unit`] / [`store::record_house_click`] /
//!   [`store::inventory`] — the stored units (`wl_ads_units`).
//! * [`render::render_unit_html`] — one unit to HTML (labelled,
//!   reserved space, consent-deferred where needed, never a
//!   `<script>`).
//! * [`render::inject_in_content`] / [`render::inject_in_feed`] —
//!   placement into article HTML / a post list.
//! * [`render::head_config_meta`] — the one `<meta>` tag the client
//!   script reads (auto ads + consent mode).
//! * [`gadget::ad_gadget_schema_json`] /
//!   [`gadget::resolve_gadget_settings`] — the stable `ad` gadget
//!   the builder palette and the Layout editor host.
//! * [`blogger::parse_adsense_gadget`] /
//!   [`blogger::gadget_to_unit`] — the Blogger AdSense gadget
//!   mapping the parallel Blogger importer calls.
//! * [`context::load_ads_context`] — what the public renderer needs
//!   for one request (settings + enabled units + consent state).

pub mod blogger;
pub mod context;
pub mod gadget;
pub mod model;
pub mod render;
pub mod settings;
pub mod store;
#[cfg(test)]
pub mod test_support;

pub use model::{
    AdFormat, AdSettings, AdUnit, AdsPageContext, ConsentMode, ConsentState, Network, PageAds,
    Placement, PlacementInventory,
};
