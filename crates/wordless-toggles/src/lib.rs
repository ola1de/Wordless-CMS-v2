//! WORDLESS v3 Advanced Toggles (Package B) — the one feature-flag /
//! switch system for the OS.
//!
//! - `registry` is the catalogue: every toggle's id, name,
//!   plain-language description, group, default, scope, kind,
//!   dependencies, and effect (docs/v3/06-toggles-contract.md §1).
//! - `state` is storage + effective-value resolution + the
//!   per-request effect checks (contract §2–§4, §7).
//! - `test_support` is the in-memory SQLite `Db` for tests.
//!
//! The crate never reads mail, integration, or plugin settings
//! itself: dependency inputs arrive as `DependencyStatus` from the
//! caller, and plugin state arrives as a boolean. That keeps this
//! crate usable from the mail service, the renderer, and the SEO
//! Worker without pulling their dependency trees in.

pub mod registry;
pub mod state;
#[cfg(test)]
pub mod test_support;

pub use registry::{find, grouped, Dependency, ToggleDef, ToggleKind, GROUPS, REGISTRY};
pub use state::{
    analytics_enabled, ai_enabled, comments_enabled, comment_notifications_enabled, dependency_error,
    coming_soon_enabled, get_toggle_state, is_enabled, is_plugin_enabled, latest_toggle_changes,
    mail_enabled, maintenance_enabled, public_api_enabled, reset_toggle, search_indexing_enabled,
    set_delegated_toggle, set_toggle, view_toggle, DependencyStatus, PluginApproval, StoredToggle,
    ToggleSource, ToggleState, ToggleView,
};
