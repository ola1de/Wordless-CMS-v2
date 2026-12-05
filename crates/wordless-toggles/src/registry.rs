//! The toggle catalogue — the single source of truth for every switch
//! in the OS (docs/v3/06-toggles-contract.md §1).
//!
//! A toggle is a row in `REGISTRY`: id, name, plain-language
//! description, group, default, scope, kind, plugin slug,
//! destructive flag, dependencies, and effect text. The golden
//! fixture `tests/golden/fixtures/toggles.json` carries the same
//! rows; the test `registry_matches_golden_fixture` fails the build
//! if the two disagree, so the contract, the code, and the fixture
//! cannot drift apart silently.

use serde::Serialize;

/// The six groups, in screen order (contract §1, §10).
pub const GROUPS: [&str; 6] = [
    "Content",
    "Appearance",
    "Plugins",
    "Mail",
    "Security",
    "Site",
];

/// Where a toggle's value lives (contract §1, §5, §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ToggleKind {
    /// Stored in the toggles store (§3): `wl_toggle_<id>`.
    Core,
    /// State lives in the plugin activation lifecycle (§5):
    /// `wl_extension_instances.status`.
    Plugin,
    /// State lives in another feature's own option (§6).
    Delegated,
}

/// A live dependency (contract §2). Evaluated on every list read;
/// never stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Dependency {
    /// The kernel mail service has a provider other than Mock
    /// configured (Settings > Mail).
    MailConfigured,
    /// An analytics provider + measurement id are configured
    /// (Settings > Integrations).
    AnalyticsConfigured,
    /// The named plugin is `active` on this site.
    PluginActive { slug: &'static str },
}

impl Dependency {
    /// Plain-language reason shown when the dependency is unmet.
    pub fn reason(&self) -> String {
        match self {
            Dependency::MailConfigured => {
                "Needs Mail configured in Settings > Mail before this can be switched on."
                    .to_string()
            }
            Dependency::AnalyticsConfigured => {
                "Needs an analytics provider configured in Settings > Integrations before this can be switched on."
                    .to_string()
            }
            Dependency::PluginActive { slug } => {
                format!("Needs the {slug} plugin active on this site first.")
            }
        }
    }
}

/// One toggle definition (contract §1).
#[derive(Debug, Clone, Serialize)]
pub struct ToggleDef {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub group: &'static str,
    pub default: bool,
    pub kind: ToggleKind,
    /// For `kind == Plugin`: the plugin slug. `None` otherwise.
    pub plugin_slug: Option<&'static str>,
    /// True when flipping it needs a confirm step.
    pub destructive: bool,
    pub dependencies: &'static [Dependency],
    /// Plain-language effect text (what it hides or shows).
    pub effect: &'static str,
    /// Shown when the effect cannot apply right now even though the
    /// switch is available; `None` when the effect always applies.
    pub effect_note: Option<&'static str>,
    /// For `kind == Delegated`: the option key that owns the value
    /// (contract §6). `None` otherwise.
    pub delegated_key: Option<&'static str>,
}

/// The catalogue (contract §7). Order is screen order within a group.
pub static REGISTRY: &[ToggleDef] = &[
    // ------------------------------------------------------- Content
    ToggleDef {
        id: "comments_posts",
        name: "Comments on posts",
        description: "Visitors can leave comments on posts. Switch it off and the comment form and the comment API refuse new comments on posts.",
        group: "Content",
        default: true,
        kind: ToggleKind::Core,
        plugin_slug: None,
        destructive: false,
        dependencies: &[],
        effect: "Hides the comment form on posts and makes new post comments fail with a plain message. Comments already posted stay visible.",
        effect_note: None,
        delegated_key: None,
    },
    ToggleDef {
        id: "comments_pages",
        name: "Comments on pages",
        description: "Visitors can leave comments on pages. Switch it off and the comment form and the comment API refuse new comments on pages.",
        group: "Content",
        default: true,
        kind: ToggleKind::Core,
        plugin_slug: None,
        destructive: false,
        dependencies: &[],
        effect: "Hides the comment form on pages and makes new page comments fail with a plain message. Comments already posted stay visible.",
        effect_note: None,
        delegated_key: None,
    },
    ToggleDef {
        id: "comment_notifications",
        name: "Comment email notifications",
        description: "Email the site admin when someone leaves a new comment. Needs a mail provider set up first.",
        group: "Content",
        default: true,
        kind: ToggleKind::Core,
        plugin_slug: None,
        destructive: false,
        dependencies: &[Dependency::MailConfigured],
        effect: "Sends the admin the core.comment-notification email for each new comment. Switching it off sends no mail; the comment itself still works.",
        effect_note: None,
        delegated_key: None,
    },
    ToggleDef {
        id: "ai",
        name: "AI assistance",
        description: "AI features in the Command Centre and the Studio: providers, agents, tasks, approvals and memory. Switch it off and every AI route refuses with a plain message.",
        group: "Content",
        default: true,
        kind: ToggleKind::Core,
        plugin_slug: None,
        destructive: false,
        dependencies: &[],
        effect: "Hides the AI panels in the Command Centre and the Studio's AI draft box, and every /api/ai/* route answers 403. Writer Studio has no AI surface, so nothing changes there.",
        effect_note: None,
        delegated_key: None,
    },
    // ------------------------------------------------------- Appearance
    ToggleDef {
        id: "login_social_buttons",
        name: "Social sign-in buttons on the login page",
        description: "Show social sign-in buttons on the login page. This is the same switch as in Settings > Appearance > Login page.",
        group: "Appearance",
        default: false,
        kind: ToggleKind::Delegated,
        plugin_slug: None,
        destructive: false,
        dependencies: &[],
        effect: "Shows or hides the social sign-in buttons on the login page.",
        effect_note: None,
        delegated_key: Some("wl_login_show_social"),
    },
    ToggleDef {
        id: "login_back_link",
        name: "“Back to the site” link on the login page",
        description: "Show the “Back to the site” link on the login page. This is the same switch as in Settings > Appearance > Login page.",
        group: "Appearance",
        default: true,
        kind: ToggleKind::Delegated,
        plugin_slug: None,
        destructive: false,
        dependencies: &[],
        effect: "Shows or hides the “Back to the site” link on the login page.",
        effect_note: None,
        delegated_key: Some("wl_login_back_link"),
    },
    // ------------------------------------------------------- Plugins
    ToggleDef {
        id: "plugin_writer",
        name: "Writer",
        description: "The core editor: posts, pages and the document model. Writer is the core editor and cannot be switched off.",
        group: "Plugins",
        default: true,
        kind: ToggleKind::Plugin,
        plugin_slug: Some("writer"),
        destructive: false,
        dependencies: &[],
        effect: "Writer is always on. There is no fallback writer.",
        effect_note: None,
        delegated_key: None,
    },
    ToggleDef {
        id: "plugin_edu",
        name: "Edu (School)",
        description: "Courses, lessons, enrolments, exams and results. Switching it off hides the School pages and menu within one request and keeps all school data.",
        group: "Plugins",
        default: false,
        kind: ToggleKind::Plugin,
        plugin_slug: Some("edu"),
        destructive: true,
        dependencies: &[],
        effect: "Shows or hides the School section: /school pages, /api/school/* routes, and the School menu. Data is kept when switched off.",
        effect_note: None,
        delegated_key: None,
    },
    ToggleDef {
        id: "plugin_market",
        name: "Market (Store)",
        description: "Products, cart, checkout and orders. Switching it off hides the shop pages and menu within one request and keeps all orders and products.",
        group: "Plugins",
        default: false,
        kind: ToggleKind::Plugin,
        plugin_slug: Some("market"),
        destructive: true,
        dependencies: &[],
        effect: "Shows or hides the Store section: /shop pages, /api/commerce/* and /api/woo/* routes, and the Store menu. Orders and products are kept when switched off.",
        effect_note: None,
        delegated_key: None,
    },
    ToggleDef {
        id: "plugin_socio",
        name: "Socio (Community)",
        description: "Profiles, friends, groups, activity and messages. Switching it off hides the community pages and menu within one request and keeps all community data.",
        group: "Plugins",
        default: false,
        kind: ToggleKind::Plugin,
        plugin_slug: Some("socio"),
        destructive: true,
        dependencies: &[],
        effect: "Shows or hides the Community section: /members, /groups and /activity pages, /api/social/* routes, and the Community menu. Community data is kept when switched off.",
        effect_note: None,
        delegated_key: None,
    },
    ToggleDef {
        id: "plugin_seo",
        name: "SEO",
        description: "Search optimisation: per-post SEO fields, sitemaps, robots.txt and redirects. Switching it off hides the SEO pages and menu within one request and keeps all SEO data.",
        group: "Plugins",
        default: false,
        kind: ToggleKind::Plugin,
        plugin_slug: Some("seo"),
        destructive: true,
        dependencies: &[],
        effect: "Shows or hides the SEO section: /api/seo/* routes and the SEO menu. Sitemaps, robots.txt and llms.txt are kernel public surface and stay served. SEO data is kept when switched off.",
        effect_note: None,
        delegated_key: None,
    },
    // ------------------------------------------------------- Mail
    ToggleDef {
        id: "mail",
        name: "Mail sending",
        description: "Send mail through the configured provider. Switch it off and every mail is queued instead of sent — nothing is lost, and switching it back on lets the next retry send the queued mail.",
        group: "Mail",
        default: true,
        kind: ToggleKind::Core,
        plugin_slug: None,
        destructive: false,
        dependencies: &[],
        effect: "Switching it off queues every mail (order confirmations, comment notifications, password resets) with the reason shown in Mail. Nothing is dropped.",
        effect_note: None,
        delegated_key: None,
    },
    // ------------------------------------------------------- Security
    ToggleDef {
        id: "registration",
        name: "Open registration",
        description: "Let visitors create their own accounts. Admins can always create accounts in Users, whatever this switch says.",
        group: "Security",
        default: false,
        kind: ToggleKind::Core,
        plugin_slug: None,
        destructive: false,
        dependencies: &[],
        effect: "Controls public self-registration when a sign-up page exists.",
        effect_note: Some("No public sign-up page exists yet in v3.0, so this switch currently changes nothing. It will control self-registration when that page ships. Admin user creation in Users is unaffected."),
        delegated_key: None,
    },
    ToggleDef {
        id: "public_api",
        name: "Public API",
        description: "Let visitors without an account call the public API. Switch it off and anonymous API calls are refused; signed-in admins and the login page keep working.",
        group: "Security",
        default: true,
        kind: ToggleKind::Core,
        plugin_slug: None,
        destructive: false,
        dependencies: &[],
        effect: "Anonymous requests to /api/* answer 403, except sign-in (/api/auth/login) and health (/api/health). Signed-in requests and public page rendering are unaffected.",
        effect_note: None,
        delegated_key: None,
    },
    // ------------------------------------------------------- Site
    ToggleDef {
        id: "maintenance",
        name: "Maintenance mode",
        description: "Take the public site down for maintenance. Visitors see a maintenance page; you can still sign in and use the admin.",
        group: "Site",
        default: false,
        kind: ToggleKind::Core,
        plugin_slug: None,
        destructive: true,
        dependencies: &[],
        effect: "Visitors see the maintenance page for every public page. Admins can still sign in and use the admin; the API stays available to signed-in admins.",
        effect_note: None,
        delegated_key: None,
    },
    ToggleDef {
        id: "coming_soon",
        name: "Coming-soon mode",
        description: "Show a coming-soon page to visitors while the site is being built. You can still sign in and use the admin. Maintenance mode wins when both are on.",
        group: "Site",
        default: false,
        kind: ToggleKind::Core,
        plugin_slug: None,
        destructive: false,
        dependencies: &[],
        effect: "Visitors see the coming-soon page for every public page. Admins can still sign in and use the admin.",
        effect_note: None,
        delegated_key: None,
    },
    ToggleDef {
        id: "search_indexing",
        name: "Search engine indexing",
        description: "Let search engines index this site. Switch it off and robots.txt disallows everything, sitemaps answer 404, and public pages carry a noindex header.",
        group: "Site",
        default: true,
        kind: ToggleKind::Core,
        plugin_slug: None,
        destructive: false,
        dependencies: &[],
        effect: "Switching it off makes robots.txt disallow everything, sitemaps answer 404, and adds X-Robots-Tag: noindex, nofollow to public pages.",
        effect_note: None,
        delegated_key: None,
    },
    ToggleDef {
        id: "analytics",
        name: "Analytics",
        description: "Analytics. Page views are counted server-side by the WORDLESS-native Analytics plugin — no third-party snippet is ever injected into public pages.",
        group: "Site",
        default: true,
        kind: ToggleKind::Core,
        plugin_slug: None,
        destructive: false,
        dependencies: &[Dependency::AnalyticsConfigured],
        effect: "Switching it off changes nothing on public pages: counting is server-side in the Analytics plugin, and no third-party snippet is injected either way.",
        effect_note: None,
        delegated_key: None,
    },
];

/// Look a toggle up by id. `None` when the id is not in the catalogue.
pub fn find(id: &str) -> Option<&'static ToggleDef> {
    REGISTRY.iter().find(|t| t.id == id)
}

/// The catalogue, grouped for the screen (contract §10). Groups with
/// no toggles are omitted by the caller; every group here has at
/// least one toggle in v3.0.
pub fn grouped() -> Vec<(&'static str, Vec<&'static ToggleDef>)> {
    GROUPS
        .iter()
        .map(|g| {
            (
                *g,
                REGISTRY.iter().filter(|t| t.group == *g).collect::<Vec<_>>(),
            )
        })
        .filter(|(_, ts)| !ts.is_empty())
        .collect()
}
