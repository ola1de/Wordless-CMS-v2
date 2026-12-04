//! Shared mail templates — one set for core + every plugin.
//!
//! Templates are declared in the plugin contract
//! (`docs/v3/02-plugin-manifest.md` §11): a plugin lists the
//! template ids it uses in `mailTemplates` and declares the
//! `mail.send` capability; it never builds its own SMTP/API call.
//! Each template has:
//!
//! * `variables` — the `{{name}}` placeholders it uses. Rendering
//!   with a missing variable fails loudly (the mail is queued with
//!   the error, never sent half-rendered).
//! * Branding from the site, not the plugin: `{{site_name}}` and
//!   `{{site_url}}` are always available, and the HTML wrapper uses
//!   the site name — never a plugin-private colour or font.
//! * A plain-text fallback: `text` is always rendered; `html` is
//!   optional and, when present, is the same content in a minimal
//!   branded wrapper. A mail with no usable text is never sent.
//!
//! The canonical template list also lives in
//! `tests/golden/fixtures/mail-templates.json` (the test oracle):
//! the Rust test `template_ids_match_golden_fixture` asserts the two
//! agree, so a template added in one place and not the other fails
//! the build.

use serde::Serialize;
use std::collections::HashMap;

/// One shared template.
#[derive(Debug, Clone, Serialize)]
pub struct MailTemplate {
    /// Stable id, e.g. `edu.admission-letter`. The plugin slug is
    /// the part before the dot.
    pub id: &'static str,
    /// Plugin that uses it (`core`, `edu`, `market`, `socio`).
    pub plugin: &'static str,
    /// Human name for the dashboard template list.
    pub name: &'static str,
    /// One line describing when it is sent.
    pub description: &'static str,
    /// Subject line (supports `{{variables}}`).
    pub subject: &'static str,
    /// Plain-text body (supports `{{variables}}`). Always rendered.
    pub text: &'static str,
    /// HTML body (supports `{{variables}}`). Same content as `text`,
    /// in a minimal branded wrapper. `None` = text-only mail.
    pub html: Option<&'static str>,
    /// Variables this template uses (excluding the always-available
    /// `site_name` / `site_url`).
    pub variables: &'static [&'static str],
}

/// The 27 shared templates: Core (4), Edu (5), Market (4), Socio (5),
/// Newsletter (3), Forms (1), Events (2), Membership (3).
pub static ALL_TEMPLATES: &[MailTemplate] = &[
    // ---- Core ----
    MailTemplate {
        id: "core.password-reset",
        plugin: "core",
        name: "Password reset",
        description: "Sent when an admin resets a user's password, or a user asks for a reset link.",
        subject: "Your {{site_name}} password has been reset",
        text: "Hello {{name}},\n\nYour password for {{site_name}} ({{site_url}}) has been reset. Your temporary password is: {{temporary_password}}\n\nPlease sign in and change it straight away.\n\n— {{site_name}}",
        html: Some("<p>Hello {{name}},</p><p>Your password for <strong>{{site_name}}</strong> has been reset. Your temporary password is: <strong>{{temporary_password}}</strong></p><p>Please sign in and change it straight away.</p><p>— {{site_name}}</p>"),
        variables: &["name", "temporary_password"],
    },
    MailTemplate {
        id: "core.new-user",
        plugin: "core",
        name: "New user welcome",
        description: "Sent when a user account is created on the site.",
        subject: "Welcome to {{site_name}}",
        text: "Hello {{name}},\n\nYour account on {{site_name}} ({{site_url}}) is ready. Your username is {{username}}.\n\n— {{site_name}}",
        html: Some("<p>Hello {{name}},</p><p>Your account on <strong>{{site_name}}</strong> is ready. Your username is <strong>{{username}}</strong>.</p><p>— {{site_name}}</p>"),
        variables: &["name", "username"],
    },
    MailTemplate {
        id: "core.comment-notification",
        plugin: "core",
        name: "Comment notification",
        description: "Sent to the site admin (or post author) when a new comment arrives.",
        subject: "New comment on “{{post_title}}”",
        text: "Hello,\n\n{{comment_author}} left a comment on “{{post_title}}” at {{site_name}}:\n\n{{comment_excerpt}}\n\nReview it in the dashboard to approve or reply.\n\n— {{site_name}}",
        html: Some("<p>Hello,</p><p><strong>{{comment_author}}</strong> left a comment on “{{post_title}}”:</p><blockquote>{{comment_excerpt}}</blockquote><p>Review it in the dashboard to approve or reply.</p><p>— {{site_name}}</p>"),
        variables: &["post_title", "comment_author", "comment_excerpt"],
    },
    // ---- Edu ----
    MailTemplate {
        id: "edu.admission-letter",
        plugin: "edu",
        name: "Admission letter",
        description: "Sent to an admitted student (and parent) with the admission details.",
        subject: "Admission offer — {{student_name}}, {{site_name}}",
        text: "Dear {{student_name}},\n\nWe are pleased to offer you admission into {{class_name}} at {{site_name}} for the {{session}} session.\n\nYour admission number is {{admission_number}}. Please confirm your place and pay the acceptance fee before {{deadline}}.\n\n— {{site_name}} ({{site_url}})",
        html: Some("<p>Dear {{student_name}},</p><p>We are pleased to offer you admission into <strong>{{class_name}}</strong> at <strong>{{site_name}}</strong> for the {{session}} session.</p><p>Your admission number is <strong>{{admission_number}}</strong>. Please confirm your place and pay the acceptance fee before <strong>{{deadline}}</strong>.</p><p>— {{site_name}}</p>"),
        variables: &["student_name", "class_name", "session", "admission_number", "deadline"],
    },
    MailTemplate {
        id: "edu.exam-invite",
        plugin: "edu",
        name: "Exam invite",
        description: "Sent to a student before a CBT exam, with date, time and link.",
        subject: "Exam: {{exam_title}} — {{exam_date}}",
        text: "Hello {{student_name}},\n\nYour exam “{{exam_title}}” is scheduled for {{exam_date}} at {{exam_time}} ({{duration_minutes}} minutes).\n\nOpen it here when it starts: {{exam_url}}\n\n— {{site_name}}",
        html: Some("<p>Hello {{student_name}},</p><p>Your exam “<strong>{{exam_title}}</strong>” is scheduled for <strong>{{exam_date}} at {{exam_time}}</strong> ({{duration_minutes}} minutes).</p><p>Open it here when it starts: <a href=\"{{exam_url}}\">{{exam_url}}</a></p><p>— {{site_name}}</p>"),
        variables: &["student_name", "exam_title", "exam_date", "exam_time", "duration_minutes", "exam_url"],
    },
    MailTemplate {
        id: "edu.result-released",
        plugin: "edu",
        name: "Result released",
        description: "Sent when a student's result or report card is published.",
        subject: "Your {{term}} result is ready — {{site_name}}",
        text: "Hello {{student_name}},\n\nYour result for {{term}} ({{session}} session) has been released. Log in to {{site_url}} to view it, or check it with your result PIN.\n\n— {{site_name}}",
        html: Some("<p>Hello {{student_name}},</p><p>Your result for <strong>{{term}}</strong> ({{session}} session) has been released. Log in to view it, or check it with your result PIN.</p><p>— {{site_name}}</p>"),
        variables: &["student_name", "term", "session"],
    },
    MailTemplate {
        id: "edu.fee-receipt",
        plugin: "edu",
        name: "Fee receipt",
        description: "Sent after a fee payment is verified, as the payment receipt.",
        subject: "Receipt — {{amount}} paid for {{fee_name}}",
        text: "Hello {{payer_name}},\n\nWe received {{amount}} from you for {{fee_name}} ({{student_name}}, {{class_name}}). Reference: {{reference}}.\n\nThank you.\n\n— {{site_name}}",
        html: Some("<p>Hello {{payer_name}},</p><p>We received <strong>{{amount}}</strong> from you for <strong>{{fee_name}}</strong> ({{student_name}}, {{class_name}}). Reference: <strong>{{reference}}</strong>.</p><p>Thank you.</p><p>— {{site_name}}</p>"),
        variables: &["payer_name", "amount", "fee_name", "student_name", "class_name", "reference"],
    },
    MailTemplate {
        id: "edu.attendance-notice",
        plugin: "edu",
        name: "Attendance / notice",
        description: "Sent to parents for attendance alerts and school notices.",
        subject: "{{site_name}} notice — {{notice_title}}",
        text: "Hello {{parent_name}},\n\n{{notice_title}}\n\n{{notice_body}}\n\n— {{site_name}} ({{site_url}})",
        html: Some("<p>Hello {{parent_name}},</p><p><strong>{{notice_title}}</strong></p><p>{{notice_body}}</p><p>— {{site_name}}</p>"),
        variables: &["parent_name", "notice_title", "notice_body"],
    },
    // ---- Market / Shop ----
    MailTemplate {
        id: "market.order-confirmation",
        plugin: "market",
        name: "Order confirmation",
        description: "Sent when an order is paid and confirmed.",
        subject: "Your order {{order_id}} is confirmed",
        text: "Hello {{customer_name}},\n\nThank you — your order {{order_id}} for {{amount}} is confirmed and paid.\n\nWe will email you again when it ships.\n\n— {{site_name}}",
        html: Some("<p>Hello {{customer_name}},</p><p>Thank you — your order <strong>{{order_id}}</strong> for <strong>{{amount}}</strong> is confirmed and paid.</p><p>We will email you again when it ships.</p><p>— {{site_name}}</p>"),
        variables: &["customer_name", "order_id", "amount"],
    },
    MailTemplate {
        id: "market.payment-received",
        plugin: "market",
        name: "Payment received",
        description: "Sent when a payment is verified for an order.",
        subject: "Payment received — {{order_id}} ({{amount}})",
        text: "Hello {{customer_name}},\n\nWe received your payment of {{amount}} for order {{order_id}}. Reference: {{reference}}.\n\n— {{site_name}}",
        html: Some("<p>Hello {{customer_name}},</p><p>We received your payment of <strong>{{amount}}</strong> for order <strong>{{order_id}}</strong>. Reference: <strong>{{reference}}</strong>.</p><p>— {{site_name}}</p>"),
        variables: &["customer_name", "order_id", "amount", "reference"],
    },
    MailTemplate {
        id: "market.shipping",
        plugin: "market",
        name: "Shipping notification",
        description: "Sent when an order ships, with tracking details where available.",
        subject: "Your order {{order_id}} has shipped",
        text: "Hello {{customer_name}},\n\nGood news — your order {{order_id}} has shipped.{{tracking_line}}\n\n— {{site_name}}",
        html: Some("<p>Hello {{customer_name}},</p><p>Good news — your order <strong>{{order_id}}</strong> has shipped.{{tracking_line}}</p><p>— {{site_name}}</p>"),
        variables: &["customer_name", "order_id", "tracking_line"],
    },
    MailTemplate {
        id: "market.refund",
        plugin: "market",
        name: "Refund notification",
        description: "Sent when a refund is issued for an order.",
        subject: "Refund issued — {{order_id}} ({{amount}})",
        text: "Hello {{customer_name}},\n\nA refund of {{amount}} has been issued for order {{order_id}}. It should reach your account within {{refund_days}} working days.\n\n— {{site_name}}",
        html: Some("<p>Hello {{customer_name}},</p><p>A refund of <strong>{{amount}}</strong> has been issued for order <strong>{{order_id}}</strong>. It should reach your account within <strong>{{refund_days}}</strong> working days.</p><p>— {{site_name}}</p>"),
        variables: &["customer_name", "order_id", "amount", "refund_days"],
    },
    // ---- Socio ----
    MailTemplate {
        id: "socio.welcome",
        plugin: "socio",
        name: "Community welcome",
        description: "Sent when someone joins the community.",
        subject: "Welcome to {{site_name}}",
        text: "Hello {{name}},\n\nWelcome to {{site_name}} ({{site_url}}). Complete your profile and say hello in the feed — we are glad you are here.\n\n— {{site_name}}",
        html: Some("<p>Hello {{name}},</p><p>Welcome to <strong>{{site_name}}</strong>. Complete your profile and say hello in the feed — we are glad you are here.</p><p>— {{site_name}}</p>"),
        variables: &["name"],
    },
    MailTemplate {
        id: "socio.friend-request",
        plugin: "socio",
        name: "Friend request",
        description: "Sent when someone sends a friend request.",
        subject: "{{from_name}} sent you a friend request",
        text: "Hello {{name}},\n\n{{from_name}} sent you a friend request on {{site_name}}. Open your profile to accept or decline.\n\n— {{site_name}}",
        html: Some("<p>Hello {{name}},</p><p><strong>{{from_name}}</strong> sent you a friend request on {{site_name}}. Open your profile to accept or decline.</p><p>— {{site_name}}</p>"),
        variables: &["name", "from_name"],
    },
    MailTemplate {
        id: "socio.new-message",
        plugin: "socio",
        name: "New message",
        description: "Sent when someone sends a direct message.",
        subject: "New message from {{from_name}}",
        text: "Hello {{name}},\n\n{{from_name}} sent you a message on {{site_name}}:\n\n“{{message_excerpt}}”\n\nOpen {{site_url}} to reply.\n\n— {{site_name}}",
        html: Some("<p>Hello {{name}},</p><p><strong>{{from_name}}</strong> sent you a message:</p><blockquote>“{{message_excerpt}}”</blockquote><p>Open {{site_url}} to reply.</p><p>— {{site_name}}</p>"),
        variables: &["name", "from_name", "message_excerpt"],
    },
    MailTemplate {
        id: "socio.comment-reply",
        plugin: "socio",
        name: "Comment / reply",
        description: "Sent when someone replies to your comment or post.",
        subject: "{{from_name}} replied to you on {{site_name}}",
        text: "Hello {{name}},\n\n{{from_name}} replied to your comment on “{{post_title}}”:\n\n“{{reply_excerpt}}”\n\n— {{site_name}}",
        html: Some("<p>Hello {{name}},</p><p><strong>{{from_name}}</strong> replied to your comment on “{{post_title}}”:</p><blockquote>“{{reply_excerpt}}”</blockquote><p>— {{site_name}}</p>"),
        variables: &["name", "from_name", "post_title", "reply_excerpt"],
    },
    MailTemplate {
        id: "socio.group-invite",
        plugin: "socio",
        name: "Group invite",
        description: "Sent when someone invites you to a group.",
        subject: "You are invited to join {{group_name}}",
        text: "Hello {{name}},\n\n{{from_name}} invited you to join the group “{{group_name}}” on {{site_name}}. Open {{site_url}} to accept.\n\n— {{site_name}}",
        html: Some("<p>Hello {{name}},</p><p><strong>{{from_name}}</strong> invited you to join the group “<strong>{{group_name}}</strong>” on {{site_name}}. Open {{site_url}} to accept.</p><p>— {{site_name}}</p>"),
        variables: &["name", "from_name", "group_name"],
    },
    // ---- Newsletter (new-plugins builder #1) ----
    MailTemplate {
        id: "newsletter.confirm-subscription",
        plugin: "newsletter",
        name: "Confirm subscription",
        description: "Double opt-in: sent when someone subscribes, with the confirm link. The subscription only becomes active when they click it.",
        subject: "Confirm your subscription to {{site_name}}",
        text: "Hello,\n\nYou asked to join the mailing list at {{site_name}} ({{site_url}}). Please confirm your subscription:\n\n{{confirm_url}}\n\nIf you did not ask for this, ignore this mail — nothing will be sent to you.\n\n— {{site_name}}",
        html: Some("<p>Hello,</p><p>You asked to join the mailing list at <strong>{{site_name}}</strong>. Please confirm your subscription:</p><p><a href=\"{{confirm_url}}\">Confirm my subscription</a></p><p>If you did not ask for this, ignore this mail — nothing will be sent to you.</p><p>— {{site_name}}</p>"),
        variables: &["confirm_url"],
    },
    MailTemplate {
        id: "newsletter.welcome",
        plugin: "newsletter",
        name: "Welcome to the list",
        description: "Sent when a subscription is confirmed (first step of the welcome series).",
        subject: "Welcome to {{list_name}} — {{site_name}}",
        text: "Hello,\n\nWelcome to {{list_name}} at {{site_name}} ({{site_url}}). You are now subscribed and will receive our next letter.\n\nTo stop receiving these, use the unsubscribe link at the bottom of any letter.\n\n— {{site_name}}",
        html: Some("<p>Hello,</p><p>Welcome to <strong>{{list_name}}</strong> at {{site_name}}. You are now subscribed and will receive our next letter.</p><p>To stop receiving these, use the unsubscribe link at the bottom of any letter.</p><p>— {{site_name}}</p>"),
        variables: &["list_name"],
    },
    MailTemplate {
        id: "newsletter.campaign",
        plugin: "newsletter",
        name: "Campaign letter",
        description: "Sent for a newsletter campaign to every confirmed subscriber of the list. The campaign body is the template's campaign_body variable.",
        subject: "{{campaign_subject}}",
        text: "{{campaign_body}}\n\n— {{site_name}} ({{site_url}})\n\nTo stop receiving these letters: {{unsubscribe_url}}",
        html: Some("<p>{{campaign_body}}</p><p>— {{site_name}}</p><p><a href=\"{{unsubscribe_url}}\">Unsubscribe</a></p>"),
        variables: &["campaign_subject", "campaign_body", "unsubscribe_url"],
    },
    // ---- Forms (new-plugins builder #1) ----
    MailTemplate {
        id: "forms.notification",
        plugin: "forms",
        name: "Form submission notification",
        description: "Sent to the form's notification address when someone submits a form.",
        subject: "New {{form_name}} submission — {{site_name}}",
        text: "Hello,\n\nSomeone submitted the “{{form_name}}” form on {{site_name}} ({{site_url}}):\n\n{{entry_summary}}\n\nReview the full entry in the dashboard: {{entry_url}}\n\n— {{site_name}}",
        html: Some("<p>Hello,</p><p>Someone submitted the “<strong>{{form_name}}</strong>” form on {{site_name}}:</p><p>{{entry_summary}}</p><p>Review the full entry in the dashboard: <a href=\"{{entry_url}}\">{{entry_url}}</a></p><p>— {{site_name}}</p>"),
        variables: &["form_name", "entry_summary", "entry_url"],
    },
    // ---- Events (new-plugins builder #1) ----
    MailTemplate {
        id: "events.booking-confirmation",
        plugin: "events",
        name: "Booking confirmation",
        description: "Sent when a booking is made for an event, with the booking reference.",
        subject: "Your booking is confirmed — {{event_title}}",
        text: "Hello {{name}},\n\nYour booking for “{{event_title}}” is confirmed.\n\nDate: {{event_date}}\nVenue: {{event_venue}}\nBooking reference: {{booking_reference}}\n\nPlease bring this reference with you. If you can no longer come, reply to this mail so we can free the place.\n\n— {{site_name}} ({{site_url}})",
        html: Some("<p>Hello {{name}},</p><p>Your booking for “<strong>{{event_title}}</strong>” is confirmed.</p><p>Date: {{event_date}}<br>Venue: {{event_venue}}<br>Booking reference: <strong>{{booking_reference}}</strong></p><p>Please bring this reference with you.</p><p>— {{site_name}}</p>"),
        variables: &["name", "event_title", "event_date", "event_venue", "booking_reference"],
    },
    MailTemplate {
        id: "events.reminder",
        plugin: "events",
        name: "Event reminder",
        description: "Sent to confirmed bookings before an event starts.",
        subject: "Reminder: {{event_title}} — {{event_date}}",
        text: "Hello {{name}},\n\nA reminder that “{{event_title}}” is coming up.\n\nDate: {{event_date}}\nVenue: {{event_venue}}\nBooking reference: {{booking_reference}}\n\nWe look forward to seeing you.\n\n— {{site_name}} ({{site_url}})",
        html: Some("<p>Hello {{name}},</p><p>A reminder that “<strong>{{event_title}}</strong>” is coming up.</p><p>Date: {{event_date}}<br>Venue: {{event_venue}}<br>Booking reference: <strong>{{booking_reference}}</strong></p><p>We look forward to seeing you.</p><p>— {{site_name}}</p>"),
        variables: &["name", "event_title", "event_date", "event_venue", "booking_reference"],
    },
    // ---- Membership (new-plugins builder #2) ----
    MailTemplate {
        id: "membership.welcome",
        plugin: "membership",
        name: "Membership welcome",
        description: "Sent when a membership payment is verified and the subscription becomes active.",
        subject: "Welcome to {{plan_name}} — {{site_name}}",
        text: "Hello {{name}},\n\nWelcome to {{plan_name}} on {{site_name}} ({{site_url}}). Your membership is active.\n\nPlan: {{plan_name}}\nEnds: {{ends_at}}\n\nYou can now read members-only posts. Thank you for supporting the site.\n\n— {{site_name}}",
        html: Some("<p>Hello {{name}},</p><p>Welcome to <strong>{{plan_name}}</strong> on {{site_name}}. Your membership is active.</p><p>Plan: {{plan_name}}<br>Ends: {{ends_at}}</p><p>You can now read members-only posts. Thank you for supporting the site.</p><p>— {{site_name}}</p>"),
        variables: &["name", "plan_name", "ends_at"],
    },
    MailTemplate {
        id: "membership.payment-received",
        plugin: "membership",
        name: "Membership payment received",
        description: "Receipt sent when a membership payment is verified.",
        subject: "Payment received — {{plan_name}} ({{amount}})",
        text: "Hello {{name}},\n\nWe received your payment of {{amount}} for {{plan_name}} on {{site_name}}.\n\nReference: {{reference}}\n\nYour membership is active. Thank you.\n\n— {{site_name}} ({{site_url}})",
        html: Some("<p>Hello {{name}},</p><p>We received your payment of <strong>{{amount}}</strong> for {{plan_name}} on {{site_name}}.</p><p>Reference: {{reference}}</p><p>Your membership is active. Thank you.</p><p>— {{site_name}}</p>"),
        variables: &["name", "plan_name", "amount", "reference"],
    },
    MailTemplate {
        id: "membership.subscription-ended",
        plugin: "membership",
        name: "Membership ended",
        description: "Sent when a membership is cancelled or its period ends.",
        subject: "Your {{plan_name}} membership has ended — {{site_name}}",
        text: "Hello {{name}},\n\nYour {{plan_name}} membership on {{site_name}} has ended.\n\nYou can rejoin any time from the membership page: {{site_url}}/membership/plans\n\nThank you for being a member.\n\n— {{site_name}}",
        html: Some("<p>Hello {{name}},</p><p>Your <strong>{{plan_name}}</strong> membership on {{site_name}} has ended.</p><p>You can rejoin any time from the membership page: <a href=\"{{site_url}}/membership/plans\">{{site_url}}/membership/plans</a></p><p>Thank you for being a member.</p><p>— {{site_name}}</p>"),
        variables: &["name", "plan_name"],
    },
    // ---- Core: notifications digest (new-plugins builder #2) ----
    MailTemplate {
        id: "core.notification-digest",
        plugin: "core",
        name: "Notifications digest",
        description: "Sent to the site admin listing unread notifications that have not been digested yet.",
        subject: "{{unread_count}} unread notifications — {{site_name}}",
        text: "Hello,\n\nYou have {{unread_count}} unread notification(s) on {{site_name}}:\n\n{{digest_lines}}\n\nRead them in the dashboard: {{dashboard_url}}\n\n— {{site_name}}",
        html: Some("<p>Hello,</p><p>You have <strong>{{unread_count}}</strong> unread notification(s) on {{site_name}}:</p><p>{{digest_lines}}</p><p>Read them in the dashboard: <a href=\"{{dashboard_url}}\">{{dashboard_url}}</a></p><p>— {{site_name}}</p>"),
        variables: &["unread_count", "digest_lines", "dashboard_url"],
    },
];

/// Find a template by id.
pub fn find_template(id: &str) -> Option<&'static MailTemplate> {
    ALL_TEMPLATES.iter().find(|t| t.id == id)
}

/// All template ids, in contract order.
pub fn template_ids() -> Vec<&'static str> {
    ALL_TEMPLATES.iter().map(|t| t.id).collect()
}

/// Escape a value for the HTML body (variables are plain text, never
/// HTML — a name like `<script>` must not become markup).
fn escape_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Substitute `{{name}}` placeholders. Returns the list of
/// placeholders that had no value, so the caller can fail loudly
/// instead of sending a half-rendered mail.
fn substitute(template: &str, data: &HashMap<String, String>, escape: bool) -> (String, Vec<String>) {
    let mut out = String::with_capacity(template.len());
    let mut missing: Vec<String> = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let key = after[..end].trim();
                match data.get(key) {
                    Some(value) => {
                        if escape {
                            out.push_str(&escape_html(value));
                        } else {
                            out.push_str(value);
                        }
                    }
                    None => {
                        missing.push(key.to_string());
                        out.push_str(&format!("{{{{{key}}}}}"));
                    }
                }
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    (out, missing)
}

/// A rendered template: subject + plain-text body + optional HTML.
#[derive(Debug, Clone)]
pub struct RenderedTemplate {
    pub subject: String,
    pub text: String,
    pub html: Option<String>,
}

/// Render a template with `data`. `site_name` and `site_url` are
/// injected automatically when absent. A missing variable is an
/// error naming the variable — the mail is queued with that error,
/// never sent half-rendered.
pub fn render_template(
    template: &MailTemplate,
    mut data: HashMap<String, String>,
    site_name: &str,
    site_url: &str,
) -> Result<RenderedTemplate, String> {
    data.entry("site_name".to_string())
        .or_insert_with(|| site_name.to_string());
    data.entry("site_url".to_string())
        .or_insert_with(|| site_url.to_string());
    let (subject, missing_subject) = substitute(template.subject, &data, false);
    let (text, missing_text) = substitute(template.text, &data, false);
    let mut missing = missing_subject;
    missing.extend(missing_text);
    let html = match template.html {
        Some(html) => {
            let (rendered, missing_html) = substitute(html, &data, true);
            missing.extend(missing_html);
            Some(rendered)
        }
        None => None,
    };
    missing.sort();
    missing.dedup();
    if !missing.is_empty() {
        return Err(format!(
            "Template \"{}\" is missing data for: {}. The mail was queued, not sent.",
            template.id,
            missing.join(", ")
        ));
    }
    Ok(RenderedTemplate {
        subject,
        text,
        html,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn seventeen_templates_five_per_suite_shape() {
        assert_eq!(ALL_TEMPLATES.len(), 27);
        assert_eq!(ALL_TEMPLATES.iter().filter(|t| t.plugin == "core").count(), 4);
        assert_eq!(ALL_TEMPLATES.iter().filter(|t| t.plugin == "edu").count(), 5);
        assert_eq!(ALL_TEMPLATES.iter().filter(|t| t.plugin == "market").count(), 4);
        assert_eq!(ALL_TEMPLATES.iter().filter(|t| t.plugin == "socio").count(), 5);
        assert_eq!(ALL_TEMPLATES.iter().filter(|t| t.plugin == "newsletter").count(), 3);
        assert_eq!(ALL_TEMPLATES.iter().filter(|t| t.plugin == "forms").count(), 1);
        assert_eq!(ALL_TEMPLATES.iter().filter(|t| t.plugin == "events").count(), 2);
        assert_eq!(ALL_TEMPLATES.iter().filter(|t| t.plugin == "membership").count(), 3);
        let mut ids: Vec<&str> = template_ids();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 27, "template ids must be unique");
        for t in ALL_TEMPLATES {
            assert!(t.text.contains("{{site_name}}"), "{} must brand with the site name", t.id);
            assert!(!t.variables.contains(&"site_name") && !t.variables.contains(&"site_url"),
                "{} must not list the always-available branding variables", t.id);
        }
    }

    #[test]
    fn template_ids_match_golden_fixture() {
        let raw = include_str!("../../../tests/golden/fixtures/mail-templates.json");
        let fixture: serde_json::Value = serde_json::from_str(raw).expect("fixture parses");
        let fixture_ids: Vec<&str> = fixture["templates"]
            .as_array()
            .expect("templates array")
            .iter()
            .map(|t| t["id"].as_str().expect("id"))
            .collect();
        let mut ours = template_ids();
        let mut theirs = fixture_ids.clone();
        ours.sort();
        theirs.sort();
        assert_eq!(ours, theirs, "Rust templates and the golden fixture must list the same ids");
        for t in fixture["templates"].as_array().unwrap() {
            let ours_t = find_template(t["id"].as_str().unwrap()).expect("template exists");
            let mut fixture_vars: Vec<&str> = t["variables"].as_array().unwrap()
                .iter().map(|v| v.as_str().unwrap()).collect();
            let mut ours_vars: Vec<&str> = ours_t.variables.to_vec();
            fixture_vars.sort();
            ours_vars.sort();
            assert_eq!(ours_vars, fixture_vars, "variables for {}", ours_t.id);
        }
    }

    #[test]
    fn admission_letter_renders_with_branding_and_escapes_html() {
        let t = find_template("edu.admission-letter").unwrap();
        let rendered = render_template(
            t,
            data(&[
                ("student_name", "Ada <script>alert(1)</script>"),
                ("class_name", "JSS 1A"),
                ("session", "2026/2027"),
                ("admission_number", "FLC/2026/0142"),
                ("deadline", "12 December 2026"),
            ]),
            "Faith and Love College",
            "https://faithandlove.example",
        )
        .unwrap();
        assert!(rendered.subject.contains("Ada"));
        assert!(rendered.text.contains("FLC/2026/0142"));
        assert!(rendered.text.contains("Faith and Love College"));
        assert!(rendered.html.as_ref().unwrap().contains("&lt;script&gt;"),
            "HTML body must escape variable values");
        assert!(!rendered.html.as_ref().unwrap().contains("<script>alert"),
            "no raw script may survive into the HTML body");
    }

    #[test]
    fn missing_variable_fails_loudly() {
        let t = find_template("market.order-confirmation").unwrap();
        let err = render_template(t, data(&[("customer_name", "Ada")]), "Shop", "https://shop.example")
            .unwrap_err();
        assert!(err.contains("order_id") && err.contains("amount"), "{err}");
    }
}
