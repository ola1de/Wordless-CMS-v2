//! Settings storage: the `wordless_ads_settings` option (JSON).
//!
//! Settings are site-wide, like the other `wl_*` options — one
//! AdSense publisher id for the whole site, pasted once.

use wordless_db::{options, Db};
use wordless_kernel::error::WordlessError;

use crate::model::AdSettings;

/// The option key.
pub const ADS_SETTINGS_KEY: &str = "wordless_ads_settings";

/// Load the settings, or the defaults when nothing is stored yet.
/// A stored value that fails validation is returned as-is only when
/// it parses; validation is the admin's job on save (see
/// [`AdSettings::validation_error`]).
pub async fn load_settings(db: &dyn Db) -> Result<AdSettings, WordlessError> {
    Ok(options::get_option(db, ADS_SETTINGS_KEY, AdSettings::default()).await?)
}

/// Save the settings. Refuses values that fail validation, in plain
/// words — the admin shows the message as-is.
pub async fn save_settings(db: &dyn Db, settings: &AdSettings) -> Result<(), WordlessError> {
    if let Some(problem) = settings.validation_error() {
        return Err(WordlessError::new("invalid_ads_settings", 400, &problem));
    }
    Ok(options::set_option(db, ADS_SETTINGS_KEY, settings).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{block_on, TestDb};

    #[test]
    fn settings_round_trip() {
        let db = TestDb::new();
        block_on(async {
            let loaded = load_settings(&db).await.unwrap();
            assert_eq!(loaded, AdSettings::default());
            let mut s = AdSettings::default();
            s.adsense_publisher_id = "ca-pub-1234567890123456".to_string();
            s.auto_ads = true;
            save_settings(&db, &s).await.unwrap();
            assert_eq!(load_settings(&db).await.unwrap(), s);
        });
    }

    #[test]
    fn invalid_settings_are_refused() {
        let db = TestDb::new();
        block_on(async {
            let mut s = AdSettings::default();
            s.adsense_publisher_id = "ca-pub-1".to_string();
            let err = save_settings(&db, &s).await.unwrap_err();
            assert_eq!(err.code, "invalid_ads_settings");
            assert_eq!(err.status, 400);
        });
    }
}
