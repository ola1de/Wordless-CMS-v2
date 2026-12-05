//! Ad model: networks, placements, formats, settings, consent.
//!
//! The closed sets (docs/v3/10-ads-contract.md §2–§3):
//! * [`Network`] — `adsense`, `medianet`, `ezoic`, `adsterra`,
//!   `propeller`, `generic` (any network's pasted snippet), `house`
//!   (the site's own banner, first-party, never tracking).
//! * [`Placement`] — `header`, `sidebar`, `footer`, `in-content`,
//!   `in-feed`, `sticky`, `floating`.
//! * [`AdFormat`] — `responsive` (display), `in-article`, `in-feed`,
//!   `fixed` (an exact width × height).
//!
//! Consent (§5): there was no site-wide consent setting before this
//! plugin — the privacy-first Analytics plugin stores no cookie and
//! needs none. Ads introduce the first consent surface, so the
//! consent mode lives here, in [`AdSettings::consent_mode`], and the
//! Analytics plugin can reuse [`ConsentMode`] / [`ConsentState`]
//! later instead of inventing a second one. Modes:
//! * `off` — no banner; tracking ads load straight away. The site
//!   owner takes responsibility for their region's rules.
//! * `banner` — a first-party banner asks first; tracking ads load
//!   only after the visitor accepts. House ads always show.
//! * `strict` — as `banner`, and house-ad clicks are not counted
//!   until the visitor accepts either (counting is still measuring).

use serde::{Deserialize, Serialize};

/// One ad network. `generic` is any network's pasted snippet;
/// `house` is the site's own banner (first-party, no tracking).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Network {
    Adsense,
    Medianet,
    Ezoic,
    Adsterra,
    Propeller,
    Generic,
    House,
}

impl Default for Network {
    fn default() -> Self {
        Network::Adsense
    }
}

impl Network {
    /// The closed set, in the order the admin lists them.
    pub const ALL: &'static [Network] = &[
        Network::Adsense,
        Network::Medianet,
        Network::Ezoic,
        Network::Adsterra,
        Network::Propeller,
        Network::Generic,
        Network::House,
    ];

    pub fn parse(s: &str) -> Option<Network> {
        match s {
            "adsense" => Some(Network::Adsense),
            "medianet" => Some(Network::Medianet),
            "ezoic" => Some(Network::Ezoic),
            "adsterra" => Some(Network::Adsterra),
            "propeller" => Some(Network::Propeller),
            "generic" => Some(Network::Generic),
            "house" => Some(Network::House),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Network::Adsense => "adsense",
            Network::Medianet => "medianet",
            Network::Ezoic => "ezoic",
            Network::Adsterra => "adsterra",
            Network::Propeller => "propeller",
            Network::Generic => "generic",
            Network::House => "house",
        }
    }

    /// The plain-words label the admin and the inventory show.
    pub fn label(self) -> &'static str {
        match self {
            Network::Adsense => "Google AdSense",
            Network::Medianet => "Media.net",
            Network::Ezoic => "Ezoic",
            Network::Adsterra => "Adsterra",
            Network::Propeller => "PropellerAds",
            Network::Generic => "Other network (pasted code)",
            Network::House => "House ad (your own banner)",
        }
    }

    /// True when the network's code can track the visitor (a
    /// third-party script, or pasted code we cannot vouch for). Only
    /// `house` is first-party.
    pub fn is_tracking(self) -> bool {
        !matches!(self, Network::House)
    }

    /// Where the owner sees this network's own numbers. WORDLESS
    /// never invents impressions or clicks — the inventory shows
    /// "Not reported by network" and points here.
    pub fn dashboard_hint(self) -> &'static str {
        match self {
            Network::Adsense => "Google AdSense dashboard (adsense.google.com)",
            Network::Medianet => "Media.net publisher dashboard",
            Network::Ezoic => "Ezoic dashboard",
            Network::Adsterra => "Adsterra publisher dashboard",
            Network::Propeller => "PropellerAds publisher dashboard",
            Network::Generic => "That network's own dashboard",
            Network::House => "Counted here, on this site",
        }
    }
}

/// Where an ad sits on the page (docs/v3/10-ads-contract.md §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Placement {
    Header,
    Sidebar,
    Footer,
    InContent,
    InFeed,
    Sticky,
    Floating,
}

impl Default for Placement {
    fn default() -> Self {
        Placement::Sidebar
    }
}

impl Placement {
    pub const ALL: &'static [Placement] = &[
        Placement::Header,
        Placement::Sidebar,
        Placement::Footer,
        Placement::InContent,
        Placement::InFeed,
        Placement::Sticky,
        Placement::Floating,
    ];

    pub fn parse(s: &str) -> Option<Placement> {
        match s {
            "header" => Some(Placement::Header),
            "sidebar" => Some(Placement::Sidebar),
            "footer" => Some(Placement::Footer),
            "in-content" => Some(Placement::InContent),
            "in-feed" => Some(Placement::InFeed),
            "sticky" => Some(Placement::Sticky),
            "floating" => Some(Placement::Floating),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Placement::Header => "header",
            Placement::Sidebar => "sidebar",
            Placement::Footer => "footer",
            Placement::InContent => "in-content",
            Placement::InFeed => "in-feed",
            Placement::Sticky => "sticky",
            Placement::Floating => "floating",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Placement::Header => "Header (under the site header)",
            Placement::Sidebar => "Sidebar",
            Placement::Footer => "Footer (above the site footer)",
            Placement::InContent => "In content (between paragraphs)",
            Placement::InFeed => "In feed (between posts in a list)",
            Placement::Sticky => "Sticky bar (fixed to the bottom)",
            Placement::Floating => "Floating box (fixed to the corner)",
        }
    }

    /// True for the two placements that only make sense inside
    /// article content / a post list, not on their own.
    pub fn is_inline(self) -> bool {
        matches!(self, Placement::InContent | Placement::InFeed)
    }
}

/// The shape of one ad unit (docs/v3/10-ads-contract.md §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AdFormat {
    /// Responsive display ad (AdSense `data-ad-format="auto"`).
    Responsive,
    /// AdSense in-article (`data-ad-layout="in-article"`, fluid).
    InArticle,
    /// AdSense in-feed (`data-ad-layout="in-feed"`, fluid).
    InFeed,
    /// An exact size (width × height in px).
    Fixed,
}

impl Default for AdFormat {
    fn default() -> Self {
        AdFormat::Responsive
    }
}

impl AdFormat {
    pub const ALL: &'static [AdFormat] = &[
        AdFormat::Responsive,
        AdFormat::InArticle,
        AdFormat::InFeed,
        AdFormat::Fixed,
    ];

    pub fn parse(s: &str) -> Option<AdFormat> {
        match s {
            "responsive" => Some(AdFormat::Responsive),
            "in-article" => Some(AdFormat::InArticle),
            "in-feed" => Some(AdFormat::InFeed),
            "fixed" => Some(AdFormat::Fixed),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            AdFormat::Responsive => "responsive",
            AdFormat::InArticle => "in-article",
            AdFormat::InFeed => "in-feed",
            AdFormat::Fixed => "fixed",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AdFormat::Responsive => "Responsive display",
            AdFormat::InArticle => "In-article",
            AdFormat::InFeed => "In-feed",
            AdFormat::Fixed => "Fixed size",
        }
    }

    /// The height (px) the slot reserves so the page does not jump
    /// when the ad loads (no layout shift). Fixed uses its own
    /// height; in-article / in-feed reserve 250 px (AdSense's own
    /// minimum for fluid units); responsive display reserves 90 px
    /// (a leaderboard-height slot on desktop, smaller on phones).
    pub fn reserved_min_height(self, fixed_height: Option<u32>) -> u32 {
        match self {
            AdFormat::Fixed => fixed_height.unwrap_or(250).clamp(50, 1200),
            AdFormat::Responsive => 90,
            AdFormat::InArticle | AdFormat::InFeed => 250,
        }
    }
}

/// How the site asks visitors about tracking ads (§5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConsentMode {
    Off,
    Banner,
    Strict,
}

impl ConsentMode {
    pub fn parse(s: &str) -> Option<ConsentMode> {
        match s {
            "off" => Some(ConsentMode::Off),
            "banner" => Some(ConsentMode::Banner),
            "strict" => Some(ConsentMode::Strict),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ConsentMode::Off => "off",
            ConsentMode::Banner => "banner",
            ConsentMode::Strict => "strict",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ConsentMode::Off => "No consent banner (ads load straight away)",
            ConsentMode::Banner => "Ask first (banner; ads wait for accept)",
            ConsentMode::Strict => {
                "Ask first, strict (ads wait for accept; house clicks not counted until accept)"
            }
        }
    }

    /// True when tracking ads must wait for the visitor's accept.
    pub fn requires_consent(self) -> bool {
        !matches!(self, ConsentMode::Off)
    }
}

/// What this visitor has decided (read from the `wl_consent` cookie
/// or local storage by the worker / client script; `Unknown` when
/// nothing is stored yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConsentState {
    Unknown,
    Granted,
    Declined,
}

impl ConsentState {
    /// Parse a `Cookie` header value. Looks for `wl_consent=granted`
    /// / `wl_consent=declined` only; anything else is `Unknown`.
    pub fn from_cookie_header(cookie_header: Option<&str>) -> ConsentState {
        let Some(header) = cookie_header else {
            return ConsentState::Unknown;
        };
        for part in header.split(';') {
            let part = part.trim();
            if let Some(value) = part.strip_prefix("wl_consent=") {
                return match value.trim() {
                    "granted" => ConsentState::Granted,
                    "declined" => ConsentState::Declined,
                    _ => ConsentState::Unknown,
                };
            }
        }
        ConsentState::Unknown
    }

    /// True when a tracking ad may load for this visitor under this
    /// mode. House ads are never gated — see [`Network::is_tracking`].
    pub fn tracking_allowed(self, mode: ConsentMode) -> bool {
        if !mode.requires_consent() {
            return true;
        }
        matches!(self, ConsentState::Granted)
    }
}

/// Site-wide ad settings, stored as the `wordless_ads_settings`
/// option (JSON). The AdSense publisher id is pasted once here;
/// units then only carry their slot id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdSettings {
    /// `ca-pub-XXXXXXXXXXXXXXXX` (16 digits). Empty = AdSense off.
    #[serde(default)]
    pub adsense_publisher_id: String,
    /// AdSense auto ads: the `adsbygoogle.js` loader runs on every
    /// page (still consent-gated — see [`ConsentMode`]).
    #[serde(default)]
    pub auto_ads: bool,
    /// How the site asks about tracking ads.
    #[serde(default)]
    pub consent_mode: ConsentMode,
    /// Media.net customer id (`cid`, e.g. `8CU…`). Empty = off.
    #[serde(default)]
    pub medianet_customer_id: String,
    /// Ezoic loader script URL (paste from the Ezoic dashboard).
    /// Empty = off.
    #[serde(default)]
    pub ezoic_script_url: String,
    /// In-content default: insert after this many paragraphs.
    #[serde(default = "default_after_paragraphs")]
    pub default_in_content_after: u32,
    /// In-feed default: insert after this many posts in a list.
    #[serde(default = "default_in_feed_every")]
    pub default_in_feed_every: u32,
}

fn default_after_paragraphs() -> u32 {
    3
}

fn default_in_feed_every() -> u32 {
    5
}

impl Default for AdSettings {
    fn default() -> Self {
        AdSettings {
            adsense_publisher_id: String::new(),
            auto_ads: false,
            consent_mode: ConsentMode::Banner,
            medianet_customer_id: String::new(),
            ezoic_script_url: String::new(),
            default_in_content_after: default_after_paragraphs(),
            default_in_feed_every: default_in_feed_every(),
        }
    }
}

impl Default for ConsentMode {
    fn default() -> Self {
        ConsentMode::Banner
    }
}

impl AdSettings {
    /// Validate pasted values. Returns the first problem in plain
    /// words, or `None` when the settings are fine.
    pub fn validation_error(&self) -> Option<String> {
        let pub_id = self.adsense_publisher_id.trim();
        if !pub_id.is_empty() && !valid_adsense_publisher_id(pub_id) {
            return Some(
                "Publisher ID should look like ca-pub-1234567890123456 (ca-pub- plus 16 digits)."
                    .to_string(),
            );
        }
        if self.auto_ads && pub_id.is_empty() {
            return Some(
                "Auto ads needs a publisher ID first — paste it above, then switch auto ads on."
                    .to_string(),
            );
        }
        let cid = self.medianet_customer_id.trim();
        if !cid.is_empty()
            && !(cid.len() >= 4
                && cid.len() <= 32
                && cid.bytes().all(|b| b.is_ascii_alphanumeric()))
        {
            return Some(
                "Media.net customer ID should be the letters and numbers from your Media.net tag."
                    .to_string(),
            );
        }
        let ez = self.ezoic_script_url.trim();
        if !ez.is_empty() && !is_http_url(ez) {
            return Some("Ezoic script URL should start with https://.".to_string());
        }
        if self.default_in_content_after == 0 || self.default_in_content_after > 20 {
            return Some("In-content ads go after 1 to 20 paragraphs.".to_string());
        }
        if self.default_in_feed_every == 0 || self.default_in_feed_every > 20 {
            return Some("In-feed ads go after 1 to 20 posts.".to_string());
        }
        None
    }
}

/// `ca-pub-` plus exactly 16 digits.
pub fn valid_adsense_publisher_id(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("ca-pub-") else {
        return false;
    };
    rest.len() == 16 && rest.bytes().all(|b| b.is_ascii_digit())
}

/// An AdSense slot id is digits only.
pub fn valid_adsense_slot(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 20
        && value.bytes().all(|b| b.is_ascii_digit())
}

/// `http://` or `https://` with something after the scheme.
pub fn is_http_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://"))
        && value.len() > "https://".len()
}

/// One stored ad unit (`wl_ads_units`, migration `0030_ads.sql`).
/// A unit is one placement + one network + one slot. The same slot
/// can appear in several placements as separate units.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdUnit {
    pub id: i64,
    pub site_id: i64,
    pub name: String,
    pub placement: Placement,
    pub network: Network,
    /// AdSense `data-ad-slot`, Media.net `crid`, PropellerAds zone
    /// id, Adsterra key. Empty for `house` / `generic` (see below).
    #[serde(default)]
    pub slot: String,
    pub format: AdFormat,
    /// Fixed format only: exact size in px.
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    /// In-feed only: the AdSense layout key (optional).
    #[serde(default)]
    pub layout_key: String,
    /// Generic network only: the pasted snippet, rendered as-is.
    #[serde(default)]
    pub custom_code: String,
    /// Adsterra / PropellerAds only: the script URL to load.
    #[serde(default)]
    pub script_url: String,
    /// House ad only: banner image, link, alt text.
    #[serde(default)]
    pub house_image_url: String,
    #[serde(default)]
    pub house_link_url: String,
    #[serde(default)]
    pub house_alt: String,
    /// In-content only: after how many paragraphs (site default
    /// when `None`).
    #[serde(default)]
    pub after_paragraphs: Option<u32>,
    /// In-feed only: after how many posts (site default when `None`).
    #[serde(default)]
    pub every_n: Option<u32>,
    /// Show on: `all` | `posts` | `pages`.
    #[serde(default = "default_show_on")]
    pub show_on: String,
    pub enabled: bool,
    /// House ads only: real clicks counted on this site through
    /// `/api/ads/click`. Every other network reports nothing here.
    #[serde(default)]
    pub house_clicks: i64,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

fn default_show_on() -> String {
    "all".to_string()
}

impl AdUnit {
    /// Validate a unit before it is stored. Returns the first
    /// problem in plain words, or `None` when the unit is fine.
    /// `settings` is needed for the Media.net customer id check.
    pub fn validation_error(&self, settings: &AdSettings) -> Option<String> {
        if self.name.trim().is_empty() || self.name.chars().count() > 120 {
            return Some("Give the ad a name of 1 to 120 characters.".to_string());
        }
        match self.network {
            Network::Adsense => {
                if !valid_adsense_publisher_id(settings.adsense_publisher_id.trim()) {
                    return Some(
                        "AdSense needs a publisher ID in Settings first — paste it, then add the unit."
                            .to_string(),
                    );
                }
                if !valid_adsense_slot(self.slot.trim()) {
                    return Some(
                        "AdSense slot should be the digits from your AdSense ad unit."
                            .to_string(),
                    );
                }
                if self.format == AdFormat::InFeed && self.placement != Placement::InFeed {
                    return Some(
                        "An in-feed ad unit only belongs in the in-feed placement.".to_string(),
                    );
                }
                if self.format == AdFormat::InArticle && self.placement != Placement::InContent {
                    return Some(
                        "An in-article ad unit only belongs in the in-content placement."
                            .to_string(),
                    );
                }
            }
            Network::Medianet => {
                if settings.medianet_customer_id.trim().is_empty() {
                    return Some(
                        "Media.net needs a customer ID in Settings first — paste it, then add the unit."
                            .to_string(),
                    );
                }
                if self.slot.trim().is_empty() {
                    return Some(
                        "Media.net needs the ad unit ID (crid) from your Media.net tag."
                            .to_string(),
                    );
                }
            }
            Network::Ezoic => {
                if settings.ezoic_script_url.trim().is_empty() && self.script_url.trim().is_empty()
                {
                    return Some(
                        "Ezoic needs its loader script URL — paste it in Settings or on this unit."
                            .to_string(),
                    );
                }
                if self.slot.trim().is_empty() {
                    return Some(
                        "Ezoic needs the placeholder number from your Ezoic dashboard."
                            .to_string(),
                    );
                }
            }
            Network::Adsterra | Network::Propeller => {
                if self.slot.trim().is_empty() {
                    return Some("This network needs the ad key or zone ID.".to_string());
                }
                if !self.script_url.trim().is_empty() && !is_http_url(self.script_url.trim()) {
                    return Some("The script URL should start with https://.".to_string());
                }
                if self.script_url.trim().is_empty() {
                    return Some(
                        "Paste the script URL from the network's tag as well as the key."
                            .to_string(),
                    );
                }
            }
            Network::Generic => {
                if self.custom_code.trim().is_empty() {
                    return Some("Paste the ad code from the network first.".to_string());
                }
                if self.custom_code.contains("</template") {
                    return Some(
                        "That code contains a closing template tag, which this site cannot store safely — use the network's other tag format."
                            .to_string(),
                    );
                }
            }
            Network::House => {
                if self.house_image_url.trim().is_empty() {
                    return Some("A house ad needs a banner image URL.".to_string());
                }
                if !is_http_url(self.house_image_url.trim())
                    && !self.house_image_url.trim().starts_with('/')
                {
                    return Some("The banner image URL should start with https:// or /.".to_string());
                }
                if self.house_link_url.trim().is_empty() {
                    return Some("A house ad needs a link — where the banner should take readers.".to_string());
                }
                if !is_http_url(self.house_link_url.trim())
                    && !self.house_link_url.trim().starts_with('/')
                {
                    return Some("The banner link should start with https:// or /.".to_string());
                }
            }
        }
        if self.format == AdFormat::Fixed {
            match (self.width, self.height) {
                (Some(w), Some(h)) if (50..=2000).contains(&w) && (50..=2000).contains(&h) => {}
                _ => {
                    return Some(
                        "A fixed-size ad needs a width and height between 50 and 2000 px.".to_string(),
                    )
                }
            }
        }
        if !matches!(self.show_on.as_str(), "all" | "posts" | "pages") {
            return Some("Show on should be all, posts or pages.".to_string());
        }
        if let Some(n) = self.after_paragraphs {
            if n == 0 || n > 20 {
                return Some("In-content ads go after 1 to 20 paragraphs.".to_string());
            }
        }
        if let Some(n) = self.every_n {
            if n == 0 || n > 20 {
                return Some("In-feed ads go after 1 to 20 posts.".to_string());
            }
        }
        None
    }
}

/// The per-page / per-post ad choice, stored as `_wl_ads` postmeta
/// (JSON). Parsed leniently — an invalid value means "no choice",
/// never a failed page (same rule as `_wl_layout`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PageAds {
    /// `true` turns every ad off on this page/post.
    #[serde(default)]
    pub disabled: bool,
    /// Placements turned off on this page/post, e.g. `["in-content"]`.
    #[serde(default)]
    pub disabled_placements: Vec<String>,
}

impl PageAds {
    /// Parse the `_wl_ads` postmeta value leniently. Accepts a JSON
    /// object, or a JSON string holding one (the meta endpoint
    /// stores strings, so the admin double-encodes).
    pub fn parse_lenient(raw: &str) -> Option<PageAds> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let first: serde_json::Value = serde_json::from_str(trimmed).ok()?;
        let obj = match &first {
            serde_json::Value::Object(_) => first,
            serde_json::Value::String(s) => serde_json::from_str::<serde_json::Value>(s).ok()?,
            _ => return None,
        };
        let parsed: PageAds = serde_json::from_value(obj).ok()?;
        if !parsed.disabled && parsed.disabled_placements.is_empty() {
            return None;
        }
        // Unknown placement names are ignored, not fatal.
        let mut cleaned: Vec<String> = Vec::new();
        for p in parsed.disabled_placements {
            if Placement::parse(&p).is_some() && !cleaned.contains(&p) {
                cleaned.push(p);
            }
        }
        Some(PageAds {
            disabled: parsed.disabled,
            disabled_placements: cleaned,
        })
    }

    /// True when this placement shows on the page.
    pub fn placement_allowed(&self, placement: Placement) -> bool {
        if self.disabled {
            return false;
        }
        !self
            .disabled_placements
            .iter()
            .any(|p| Placement::parse(p) == Some(placement))
    }

    /// Serialise for storage in postmeta (a JSON string).
    pub fn to_meta_value(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }
}

/// What the public renderer needs for one request: the settings,
/// the enabled units (already filtered for this page/post), and the
/// visitor's consent state.
#[derive(Debug, Clone)]
pub struct AdsPageContext {
    pub settings: AdSettings,
    pub units: Vec<AdUnit>,
    pub consent: ConsentState,
}

impl AdsPageContext {
    /// Enabled units for one placement, in creation order.
    pub fn units_for(&self, placement: Placement) -> Vec<&AdUnit> {
        self.units
            .iter()
            .filter(|u| u.enabled && u.placement == placement)
            .collect()
    }

    /// True when there is anything to do on this request: auto ads
    /// or any enabled unit. (The consent banner is the client's job
    /// once this meta tag exists — a banner with no ads behind it
    /// would ask the visitor about nothing, so no units and no auto
    /// ads means no meta tag at all.)
    pub fn has_anything_to_render(&self) -> bool {
        let auto_ads_on = self.settings.auto_ads
            && !self.settings.adsense_publisher_id.trim().is_empty();
        auto_ads_on || self.units.iter().any(|u| u.enabled)
    }
}

/// One placement's inventory row for the admin: the units in it and
/// — honestly — what numbers exist for it. Networks do not report
/// impressions or clicks to WORDLESS, so the row says so instead of
/// inventing numbers. House ads are the exception: their clicks are
/// counted on this site and shown for real.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlacementInventory {
    pub placement: Placement,
    pub units: Vec<AdUnit>,
    /// Per-unit reporting, in the same order as `units`.
    pub reporting: Vec<UnitReporting>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitReporting {
    pub unit_id: i64,
    /// `None` when the network reports nothing here.
    pub impressions: Option<i64>,
    /// `None` when the network reports nothing here. House ads
    /// carry the real counted clicks.
    pub clicks: Option<i64>,
    /// Plain-words note, e.g. "Not reported by network — see the
    /// Google AdSense dashboard (adsense.google.com)".
    pub note: String,
}

impl PlacementInventory {
    pub fn for_unit(unit: &AdUnit) -> UnitReporting {
        match unit.network {
            Network::House => UnitReporting {
                unit_id: unit.id,
                impressions: None,
                clicks: Some(unit.house_clicks),
                note: format!(
                    "House ad — {} click(s) counted on this site. Impressions are not counted.",
                    unit.house_clicks
                ),
            },
            network => UnitReporting {
                unit_id: unit.id,
                impressions: None,
                clicks: None,
                note: format!(
                    "Not reported by network — see the {}. WORDLESS does not guess numbers.",
                    network.dashboard_hint()
                ),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publisher_id_shape() {
        assert!(valid_adsense_publisher_id("ca-pub-1234567890123456"));
        assert!(!valid_adsense_publisher_id("ca-pub-123"));
        assert!(!valid_adsense_publisher_id("pub-1234567890123456"));
        assert!(!valid_adsense_publisher_id("ca-pub-123456789012345a"));
        assert!(valid_adsense_slot("1234567890"));
        assert!(!valid_adsense_slot("12a"));
        assert!(!valid_adsense_slot(""));
    }

    #[test]
    fn consent_state_from_cookie() {
        assert_eq!(
            ConsentState::from_cookie_header(Some("wl_consent=granted; other=1")),
            ConsentState::Granted
        );
        assert_eq!(
            ConsentState::from_cookie_header(Some("wl_consent=declined")),
            ConsentState::Declined
        );
        assert_eq!(ConsentState::from_cookie_header(None), ConsentState::Unknown);
        assert_eq!(
            ConsentState::from_cookie_header(Some("wl_consent=maybe")),
            ConsentState::Unknown
        );
    }

    #[test]
    fn consent_gating_rules() {
        // Off: everything loads.
        assert!(ConsentState::Unknown.tracking_allowed(ConsentMode::Off));
        // Banner / strict: only a stored accept loads tracking ads.
        assert!(!ConsentState::Unknown.tracking_allowed(ConsentMode::Banner));
        assert!(!ConsentState::Declined.tracking_allowed(ConsentMode::Banner));
        assert!(ConsentState::Granted.tracking_allowed(ConsentMode::Banner));
        assert!(ConsentState::Granted.tracking_allowed(ConsentMode::Strict));
        assert!(!ConsentState::Unknown.tracking_allowed(ConsentMode::Strict));
    }

    #[test]
    fn house_is_the_only_non_tracking_network() {
        for n in Network::ALL {
            assert_eq!(n.is_tracking(), !matches!(n, Network::House));
        }
    }

    #[test]
    fn page_ads_parses_leniently() {
        let p = PageAds::parse_lenient(r#"{"disabled":true}"#).unwrap();
        assert!(p.disabled);
        assert!(!p.placement_allowed(Placement::Header));
        let p2 = PageAds::parse_lenient(r#"{"disabled_placements":["in-content","bogus"]}"#)
            .unwrap();
        assert!(!p2.placement_allowed(Placement::InContent));
        assert!(p2.placement_allowed(Placement::Header));
        assert_eq!(p2.disabled_placements, vec!["in-content"]);
        // Double-encoded (what the meta endpoint stores).
        let double = serde_json::to_string(&p2.to_meta_value()).unwrap();
        assert!(PageAds::parse_lenient(&double).is_some());
        assert!(PageAds::parse_lenient("not json").is_none());
        assert!(PageAds::parse_lenient("{}").is_none());
        assert!(PageAds::parse_lenient("").is_none());
    }

    #[test]
    fn settings_validation() {
        let mut s = AdSettings::default();
        assert!(s.validation_error().is_none());
        s.adsense_publisher_id = "ca-pub-123".to_string();
        assert!(s.validation_error().is_some());
        s.adsense_publisher_id = "ca-pub-1234567890123456".to_string();
        assert!(s.validation_error().is_none());
        s.auto_ads = true;
        assert!(s.validation_error().is_none());
        s.adsense_publisher_id.clear();
        assert!(s.validation_error().is_some());
        s.auto_ads = false;
        s.ezoic_script_url = "not-a-url".to_string();
        assert!(s.validation_error().is_some());
    }

    #[test]
    fn reserved_space_by_format() {
        assert_eq!(AdFormat::Responsive.reserved_min_height(None), 90);
        assert_eq!(AdFormat::InArticle.reserved_min_height(None), 250);
        assert_eq!(AdFormat::InFeed.reserved_min_height(None), 250);
        assert_eq!(AdFormat::Fixed.reserved_min_height(Some(600)), 600);
        assert_eq!(AdFormat::Fixed.reserved_min_height(None), 250);
    }
}
