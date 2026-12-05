//! Analytics (port of v1 `analytics.ts`) — config only, honest
//! reporting.
//!
//! Page views are counted by the WORDLESS-native Analytics plugin
//! (`wordless-analytics`): server-side, no cookie, no IP, no
//! third-party script. No tracking snippet is injected into public
//! pages any more (2026-12-05 self-hosting rule): a legacy GA4 or
//! Plausible provider + measurement ID may still be stored in the
//! integrations config, but the snippet builders return `None` for
//! it — the setting is inert, kept only so old configs still parse.
//! The status endpoint reports the stored provider honestly and
//! says plainly that nothing third-party is injected.

use serde::{Deserialize, Serialize};
use wordless_db::Db;
use wordless_kernel::WordlessError;

use crate::{
    config::get_integration_config,
    util::{site_url, url_host},
};

/// Analytics provider (v1 `AnalyticsProvider`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnalyticsProvider {
    None,
    Ga4,
    Plausible,
}

/// Status + snippet for the analytics integration (v1
/// `AnalyticsStatus`).
#[derive(Debug, Clone, Serialize)]
pub struct AnalyticsStatus {
    pub provider: AnalyticsProvider,
    #[serde(rename = "measurementId")]
    pub measurement_id: String,
    pub configured: bool,
    pub detail: String,
    /// The exact snippet injected into public pages (null when not
    /// configured).
    pub snippet: Option<String>,
}

async fn read_analytics_config(db: &dyn Db) -> Result<(AnalyticsProvider, String), WordlessError> {
    let config = get_integration_config(db, "analytics").await?;
    let provider = match config.get("provider").and_then(|v| v.as_str()) {
        Some("ga4") => AnalyticsProvider::Ga4,
        Some("plausible") => AnalyticsProvider::Plausible,
        _ => AnalyticsProvider::None,
    };
    let measurement_id = config
        .get("measurementId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    Ok((provider, measurement_id))
}

/// The snippet injected into public pages: always `None`.
///
/// The native Analytics plugin counts views server-side, so there
/// is no snippet to inject. A stored GA4 / Plausible provider is
/// inert — kept for config compatibility, never emitted.
///
/// # Errors
/// Returns `Err` only on a database failure.
pub async fn build_analytics_snippet(db: &dyn Db) -> Result<Option<String>, WordlessError> {
    let (_provider, _measurement_id) = read_analytics_config(db).await?;
    Ok(None)
}

/// Full analytics status (configured state + detail + snippet).
///
/// # Errors
/// Returns `Err` only on a database failure.
pub async fn get_analytics_status(db: &dyn Db) -> Result<AnalyticsStatus, WordlessError> {
    let (provider, measurement_id) = read_analytics_config(db).await?;
    if provider == AnalyticsProvider::None || measurement_id.is_empty() {
        return Ok(AnalyticsStatus {
            provider: AnalyticsProvider::None,
            measurement_id: String::new(),
            configured: false,
            detail: "No analytics provider is configured — public pages carry no tracking snippet."
                .to_string(),
            snippet: None,
        });
    }
    let detail = match provider {
        AnalyticsProvider::Ga4 => format!(
            "Google Analytics 4 is stored (measurement ID {measurement_id}) but no longer used: page views are counted by the WORDLESS-native Analytics plugin (server-side, no third-party script), and no Google script is injected into public pages."
        ),
        AnalyticsProvider::Plausible => format!(
            "Plausible is stored (domain {measurement_id}) but no longer used: page views are counted by the WORDLESS-native Analytics plugin (server-side, no third-party script), and no Plausible script is injected into public pages."
        ),
        AnalyticsProvider::None => unreachable!(),
    };
    let snippet = build_analytics_snippet(db).await?;
    Ok(AnalyticsStatus {
        provider,
        measurement_id,
        configured: true,
        detail,
        snippet,
    })
}

/// The domain Plausible expects (the site host) — used as the
/// default measurementId hint.
///
/// # Errors
/// Returns `Err` only on a database failure.
pub async fn analytics_domain_hint(db: &dyn Db) -> Result<String, WordlessError> {
    let base = site_url(db).await?;
    Ok(url_host(&base))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{block_on, SqliteDb};
    use serde_json::json;
    use wordless_db::options::set_option;

    fn set_config(db: &SqliteDb, patch: serde_json::Value) {
        block_on(crate::config::set_integration_config(
            db,
            "analytics",
            &patch.as_object().unwrap().clone(),
        ))
        .unwrap();
    }

    #[test]
    fn reports_not_configured_until_provider_and_id_are_set() {
        let db = SqliteDb::new();
        let status = block_on(get_analytics_status(&db)).unwrap();
        assert!(!status.configured);
        assert_eq!(status.provider, AnalyticsProvider::None);
        assert!(status.snippet.is_none());
        set_config(&db, json!({ "provider": "ga4" }));
        assert!(!block_on(get_analytics_status(&db)).unwrap().configured);
    }

    #[test]
    fn legacy_ga4_config_injects_no_snippet() {
        let db = SqliteDb::new();
        set_config(
            &db,
            json!({ "provider": "ga4", "measurementId": "G-TEST123" }),
        );
        let status = block_on(get_analytics_status(&db)).unwrap();
        assert!(status.configured);
        // The stored provider is reported honestly, but nothing
        // third-party is ever injected: views are counted natively.
        assert!(status.snippet.is_none());
        assert!(status.detail.contains("no longer used"), "{}", status.detail);
        assert!(
            status.detail.contains("WORDLESS-native Analytics"),
            "{}",
            status.detail
        );
        assert!(block_on(build_analytics_snippet(&db))
            .unwrap()
            .is_none());
    }

    #[test]
    fn legacy_plausible_config_injects_no_snippet() {
        let db = SqliteDb::new();
        set_config(
            &db,
            json!({ "provider": "plausible", "measurementId": "example.com" }),
        );
        let snippet = block_on(build_analytics_snippet(&db)).unwrap();
        assert!(snippet.is_none());
        let status = block_on(get_analytics_status(&db)).unwrap();
        assert!(status.snippet.is_none());
        assert!(status.detail.contains("no longer used"), "{}", status.detail);
    }

    #[test]
    fn domain_hint_is_the_site_host() {
        let db = SqliteDb::new();
        block_on(set_option(
            &db,
            "siteurl",
            &"https://mysite.example.com".to_string(),
        ))
        .unwrap();
        assert_eq!(
            block_on(analytics_domain_hint(&db)).unwrap(),
            "mysite.example.com"
        );
    }
}
