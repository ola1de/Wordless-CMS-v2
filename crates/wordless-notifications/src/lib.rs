//! Notifications centre (WORDLESS v3, new-plugins builder #2).
//!
//! A **kernel** service, not a plugin: one in-dashboard inbox for
//! everything, so an owner does not check five screens. Kernel
//! because the events come from core and every plugin — a plugin
//! cannot own the inbox the other plugins report into.
//!
//! * Kinds: `comment_moderation` (a comment arrived awaiting
//!   moderation), `new_order` (an order was paid), `new_subscription`
//!   (a membership payment was verified), `failed_mail` (a mail
//!   failed all retries), `plugin_update` (a plugin was activated or
//!   updated to a new version).
//! * `user_id = 0` is a broadcast row: every admin sees it. A row
//!   with a real user id is visible only to that user.
//! * The digest goes through the kernel Mail service
//!   (`core.notification-digest`): one mail listing every unread
//!   item that has not been digested yet. Items are marked digested
//!   only once the mail is in the Mail queue — a mail that fails to
//!   queue never marks its items, so nothing is silently lost.
//! * Failed-mail notifications are created once per failed queue row
//!   (`wl_mail_queue.notified`, migration 0026): the scheduled sweep
//!   calls [`notify_failed_mail`] after draining retries, and the
//!   flag stops a notification per 5-minute tick.

pub mod digest;
pub mod inbox;
#[cfg(test)]
pub mod test_support;

pub use digest::{queue_digest, DigestOutcome};
pub use inbox::{
    list_notifications, mark_all_read, mark_read, notify, notify_failed_mail,
    notify_failed_mail_all, unread_count, Notification, KIND_COMMENT_MODERATION, KIND_FAILED_MAIL,
    KIND_NEW_ORDER, KIND_NEW_SUBSCRIPTION, KIND_PLUGIN_UPDATE,
};
