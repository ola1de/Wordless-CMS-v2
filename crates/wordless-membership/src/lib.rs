//! Membership + paywall (WORDLESS v3, new-plugins builder #2).
//!
//! First-class plugin (`slug: "membership"`), same pattern as
//! Edu/Market/Socio: manifest, own tables, own routes, own dashboard
//! section. Activation brings its layout; inactive = zero code and
//! zero queries (the worker checks activation state before any of
//! this code runs).
//!
//! # Model
//!
//! * **Plans** (`wl_membership_plans`): a named tier with a price in
//!   minor units (kobo, NGN by default) and an interval — `monthly`
//!   (30 days), `yearly` (365 days) or `one_time` (access for
//!   `duration_days`, or for life when that is null).
//! * **Subscriptions** (`wl_membership_subscriptions`): one row per
//!   member per plan. `pending` until a provider webhook proves the
//!   payment, then `active` with `starts_at` / `ends_at`.
//!   `cancelled` and `expired` never grant access. Expiry is decided
//!   on read (`ends_at` in the past = not a member) — no sweep, no
//!   new cron trigger.
//! * **Gating** is a post setting, not a different editor: the post
//!   carries `_wl_membership` meta — `"members"` (any active
//!   subscription) or one plan slug. A post with no gate meta is open
//!   to everyone. The paywall shows the excerpt as a teaser plus the
//!   plan name and price; the full content never leaves the server
//!   for a non-member.
//!
//! # Payments
//!
//! The worker creates a checkout through the kernel gateway layer
//! (`wordless-gateways`, server-side) and the subscription activates
//! only when `wordless_commerce::payments::verify_webhook` proves the
//! provider's HMAC signature. The browser is never trusted for
//! payment status. The mock provider exists for tests and local
//! acceptance only (its webhook needs `MOCK_PAYMENT_WEBHOOK_SECRET`).

pub mod gating;
pub mod plans;
pub mod subscriptions;
#[cfg(test)]
pub mod test_support;

pub use gating::{check_access, get_gate, set_gate, GateDecision, GATE_META_KEY};
pub use plans::{create_plan, get_plan, get_plan_by_slug, list_plans, update_plan, NewPlan, Plan};
pub use subscriptions::{
    activate_by_reference, active_subscription_for_user, cancel_subscription,
    count_active_members, create_pending_subscription, get_subscription, is_member,
    list_subscriptions, Subscription, SubscriptionWithUser,
};
