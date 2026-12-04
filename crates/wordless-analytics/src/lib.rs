//! Privacy-first analytics (WORDLESS v3, new-plugins builder #2).
//!
//! First-class plugin (`slug: "analytics"`), same pattern as
//! Edu/Market/Socio. One table (`wl_analytics_views`, migration
//! 0025): one row per view — path, optional post id, referrer host,
//! day. Nothing else is stored: no cookie, no IP address, no
//! user-agent, no fingerprint, no third-party script, and the public
//! site makes no external request for analytics. Views are recorded
//! server-side by the worker when it renders a public page, and only
//! while the plugin is active on that site (inactive = zero code and
//! zero queries — the worker checks activation state first).
//!
//! The dashboard aggregates on read: totals, a daily series, top
//! paths (with real post/product titles resolved from the data),
//! top referrers. Counts are honest server counts: a page served
//! from the 60-second public cache is not re-recorded, so the
//! dashboard says so rather than pretending every cached hit is a
//! fresh view.

pub mod record;
pub mod summary;
#[cfg(test)]
pub mod test_support;

pub use record::{extract_referrer_host, record_view};
pub use summary::{summary, DailyPoint, Summary, TopPath, TopReferrer};
