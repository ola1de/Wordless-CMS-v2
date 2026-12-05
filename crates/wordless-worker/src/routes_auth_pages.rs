//! Shared sign-in / registration pages for the suite frontends.
//!
//! The three suites share one auth flow and route by role after
//! sign-in (the task allows a shared auth that routes by role, and
//! it avoids three copies of a password form). The pages are
//! server-rendered forms — no JavaScript: the form posts back here,
//! the handler calls the same guarded login / user creation the
//! JSON API uses, sets the same session cookie, and redirects.
//!
//! * `GET /login?next=/school/dashboard&for=edu` — sign in.
//! * `POST /login` — form-encoded login, then 303 to `next` (when it
//!   is a same-site path) or to the role landing page.
//! * `GET /register?for=edu|market|socio` — create an account.
//! * `POST /register` — creates a Subscriber account (the same
//!   default role `create_user` assigns), signs them in, and sends
//!   them to the suite they came for.
//! * `GET /logout` — revokes the session, clears the cookie, home.
//!
//! Role landing: administrators go to `/admin`; teachers, students
//! and parents go to `/school/dashboard` (Edu only — checked first,
//! so an inactive Edu plugin never sends anyone to a dead page);
//! everyone else goes to the members dashboard when Socio is
//! active, the shop account when Market is active, else home.
//! The `next` parameter wins when it is a same-site path, so a
//! dashboard that bounced an anonymous visitor can send them
//! straight back after sign-in.

use std::collections::HashMap;

use wordless_auth::{
    build_default_session_cookie, clear_session_cookie, create_session, create_user,
    login_guarded, parse_session_cookie, revoke_session, CreateUserInput, LoginOutcome,
    SessionOptions,
};
use wordless_cms::settings::get_settings;
use wordless_db::{Db, Param};
use wordless_kernel::capabilities::{user_can, Role};
use wordless_kernel::envelope::RouteResponse;
use wordless_kernel::html::escape_html;
use wordless_kernel::router::{RequestContext, RouteOptions, Router};
use wordless_kernel::time::now_ms;
use wordless_render::pages::{layout, NavItem};

use crate::context::Ctx;
use crate::routes::see_other_response;

/// Register the shared auth pages on the main Worker router.
pub fn register_auth_page_routes(router: &mut Router<Ctx>) {
    router.get(
        "/login",
        |ctx| {
            Box::pin(async move {
                let settings = get_settings(ctx.db.as_ref(), ctx.site_id).await?;
                let next = ctx.query("next").unwrap_or("").to_string();
                let for_suite = ctx.query("for").unwrap_or("").to_string();
                let error = ctx.query("error").unwrap_or("").to_string();
                let body = login_form_html(&next, &for_suite, if error.is_empty() { None } else { Some(&error) });
                Ok(RouteResponse::html(
                    layout(
                        "Sign in",
                        &settings.site_title,
                        "Sign in to your account.",
                        &auth_nav(&for_suite),
                        &body,
                        None,
                        None,
                    ),
                    200,
                ))
            })
        },
        RouteOptions::default(),
    );

    router.post(
        "/login",
        |ctx| {
            Box::pin(async move {
                let form = parse_form_body(ctx);
                let login = form.get("login").cloned().unwrap_or_default();
                let password = form.get("password").cloned().unwrap_or_default();
                let next = form.get("next").cloned().unwrap_or_default();
                let for_suite = form.get("for").cloned().unwrap_or_default();
                let ip = ctx.header("cf-connecting-ip").map(|s| s.to_string());
                let user_agent = ctx.header("user-agent").map(|s| s.to_string());
                let outcome = login_guarded(
                    ctx.db.as_ref(),
                    &login,
                    &password,
                    None,
                    ip.as_deref(),
                    user_agent.as_deref(),
                    now_ms(),
                )
                .await?;
                match outcome {
                    LoginOutcome::Ok { user, token, .. } => {
                        let auth_user = user.to_auth_user();
                        let target = landing_for(
                            ctx.db.as_ref(),
                            ctx.site_id,
                            &auth_user,
                            &next,
                            &for_suite,
                        )
                        .await;
                        let response = see_other_response(&target)
                            .with_header("Set-Cookie", &build_default_session_cookie(&token));
                        Ok(response)
                    }
                    LoginOutcome::LockedUntil { locked_until } => {
                        Ok(see_other_response(&format!(
                            "/login?error={}&next={}&for={}",
                            url_encode(&format!(
                                "Too many failed attempts. Try again after {locked_until}."
                            )),
                            url_encode(&next),
                            url_encode(&for_suite),
                        )))
                    }
                    LoginOutcome::TotpRequired => Ok(see_other_response(&format!(
                        "/login?error={}&next={}&for={}",
                        url_encode(
                            "Two-factor authentication is required for this account. Sign in from the admin login instead."
                        ),
                        url_encode(&next),
                        url_encode(&for_suite),
                    ))),
                    LoginOutcome::ForcedReset => Ok(see_other_response(&format!(
                        "/login?error={}&next={}&for={}",
                        url_encode(
                            "This account needs a password reset before it can sign in. Ask an administrator to reset the password."
                        ),
                        url_encode(&next),
                        url_encode(&for_suite),
                    ))),
                    LoginOutcome::Invalid => Ok(see_other_response(&format!(
                        "/login?error={}&next={}&for={}",
                        url_encode("Invalid login or password."),
                        url_encode(&next),
                        url_encode(&for_suite),
                    ))),
                }
            })
        },
        RouteOptions::default(),
    );

    router.get(
        "/register",
        |ctx| {
            Box::pin(async move {
                let settings = get_settings(ctx.db.as_ref(), ctx.site_id).await?;
                let for_suite = ctx.query("for").unwrap_or("").to_string();
                let error = ctx.query("error").unwrap_or("").to_string();
                let body =
                    register_form_html(&for_suite, if error.is_empty() { None } else { Some(&error) });
                Ok(RouteResponse::html(
                    layout(
                        "Create an account",
                        &settings.site_title,
                        "Create an account to use the school portal, shop or community.",
                        &auth_nav(&for_suite),
                        &body,
                        None,
                        None,
                    ),
                    200,
                ))
            })
        },
        RouteOptions::default(),
    );

    router.post(
        "/register",
        |ctx| {
            Box::pin(async move {
                let form = parse_form_body(ctx);
                let login = form.get("login").cloned().unwrap_or_default();
                let email = form.get("email").cloned().unwrap_or_default();
                let password = form.get("password").cloned().unwrap_or_default();
                let display_name = form.get("displayName").cloned().unwrap_or_default();
                let for_suite = form.get("for").cloned().unwrap_or_default();
                let fail = |message: &str| {
                    see_other_response(&format!(
                        "/register?error={}&for={}",
                        url_encode(message),
                        url_encode(&for_suite),
                    ))
                };
                if password.len() < 8 {
                    return Ok(fail("Password must be at least 8 characters."));
                }
                let created = match create_user(
                    ctx.db.as_ref(),
                    CreateUserInput {
                        login: login.clone(),
                        email: email.clone(),
                        password,
                        display_name: if display_name.trim().is_empty() {
                            None
                        } else {
                            Some(display_name)
                        },
                        nicename: None,
                        url: None,
                        role: Some(Role::Subscriber),
                    },
                )
                .await
                {
                    Ok(u) => u,
                    Err(e) => return Ok(fail(&e.message)),
                };
                let ip = ctx.header("cf-connecting-ip").map(|s| s.to_string());
                let user_agent = ctx.header("user-agent").map(|s| s.to_string());
                let (token, _) = create_session(
                    ctx.db.as_ref(),
                    created.id,
                    SessionOptions {
                        ttl_days: None,
                        ip_hash: ip,
                        user_agent,
                    },
                )
                .await?;
                let target = suite_landing(&for_suite);
                let response = see_other_response(&target)
                    .with_header("Set-Cookie", &build_default_session_cookie(&token));
                Ok(response)
            })
        },
        RouteOptions::default(),
    );

    router.get(
        "/logout",
        |ctx| {
            Box::pin(async move {
                if let Some(token) = parse_session_cookie(ctx.header("cookie")) {
                    let _ = revoke_session(ctx.db.as_ref(), &token).await;
                }
                let response =
                    see_other_response("/").with_header("Set-Cookie", &clear_session_cookie());
                Ok(response)
            })
        },
        RouteOptions::default(),
    );
}

/// Nav for the auth pages: home plus the suite the visitor came for,
/// so the sign-in page never strands them.
fn auth_nav(for_suite: &str) -> Vec<NavItem> {
    let mut nav = vec![NavItem::leaf("Home", "/")];
    match for_suite {
        "edu" => nav.push(NavItem::leaf("School", "/school")),
        "market" => nav.push(NavItem::leaf("Shop", "/shop")),
        "socio" => nav.push(NavItem::leaf("Community", "/members")),
        _ => {}
    }
    nav
}

fn login_form_html(next: &str, for_suite: &str, error: Option<&str>) -> String {
    let error_html = error
        .map(|e| format!("<p class=\"error\">{}</p>", escape_html(e)))
        .unwrap_or_default();
    let suite_note = match for_suite {
        "edu" => "<p>Sign in to the school portal — students, parents and teachers use the same sign-in.</p>",
        "market" => "<p>Sign in to see your orders and check out faster.</p>",
        "socio" => "<p>Sign in to join the conversation — your feed, friends and messages are waiting.</p>",
        _ => "<p>Sign in to your account.</p>",
    };
    format!(
        "<h1>Sign in</h1>\n{suite_note}{error_html}<form method=\"post\" action=\"/login\">\n<input type=\"hidden\" name=\"next\" value=\"{}\">\n<input type=\"hidden\" name=\"for\" value=\"{}\">\n<label for=\"login-name\">Username or email</label>\n<input id=\"login-name\" name=\"login\" required maxlength=\"60\" autocomplete=\"username\">\n<label for=\"login-password\">Password</label>\n<input id=\"login-password\" name=\"password\" type=\"password\" required maxlength=\"200\" autocomplete=\"current-password\">\n<button type=\"submit\">Sign in</button>\n</form>\n<p>No account yet? <a href=\"/register{}\">Create one</a>.</p>",
        escape_html(next),
        escape_html(for_suite),
        if for_suite.is_empty() {
            String::new()
        } else {
            format!("?for={}", escape_html(for_suite))
        },
    )
}

fn register_form_html(for_suite: &str, error: Option<&str>) -> String {
    let error_html = error
        .map(|e| format!("<p class=\"error\">{}</p>", escape_html(e)))
        .unwrap_or_default();
    let suite_note = match for_suite {
        "edu" => "<p>Create an account for the school portal. The school office links it to a student or parent record after you apply or enrol.</p>",
        "market" => "<p>Create an account to keep your orders in one place.</p>",
        "socio" => "<p>Create an account to post, join groups and message other members.</p>",
        _ => "<p>Create an account.</p>",
    };
    format!(
        "<h1>Create an account</h1>\n{suite_note}{error_html}<form method=\"post\" action=\"/register\">\n<input type=\"hidden\" name=\"for\" value=\"{}\">\n<label for=\"reg-name\">Full name</label>\n<input id=\"reg-name\" name=\"displayName\" maxlength=\"200\" autocomplete=\"name\">\n<label for=\"reg-login\">Username</label>\n<input id=\"reg-login\" name=\"login\" required maxlength=\"60\" autocomplete=\"username\">\n<label for=\"reg-email\">Email</label>\n<input id=\"reg-email\" name=\"email\" type=\"email\" required maxlength=\"100\" autocomplete=\"email\">\n<label for=\"reg-password\">Password (at least 8 characters)</label>\n<input id=\"reg-password\" name=\"password\" type=\"password\" required minlength=\"8\" maxlength=\"200\" autocomplete=\"new-password\">\n<button type=\"submit\">Create account</button>\n</form>\n<p>Already have an account? <a href=\"/login{}\">Sign in</a>.</p>",
        escape_html(for_suite),
        if for_suite.is_empty() {
            String::new()
        } else {
            format!("?for={}", escape_html(for_suite))
        },
    )
}

/// The landing page for a suite key (`for=edu|market|socio`): the
/// suite's own front door, or home when the key names nothing.
fn suite_landing(for_suite: &str) -> String {
    match for_suite {
        "edu" => "/school/dashboard".to_string(),
        "market" => "/shop/account".to_string(),
        "socio" => "/members/me".to_string(),
        _ => "/".to_string(),
    }
}

/// Where a signed-in user lands: an explicit same-site `next` wins;
/// otherwise the role decides (see the module docs). The school
/// checks run only while Edu is active, so no query touches a
/// school table on a site without the portal.
async fn landing_for(
    db: &dyn Db,
    site_id: i64,
    user: &wordless_kernel::capabilities::AuthUser,
    next: &str,
    for_suite: &str,
) -> String {
    if is_safe_next(next) {
        return next.to_string();
    }
    if !for_suite.is_empty() {
        return suite_landing(for_suite);
    }
    if user_can(user, "manage_options") {
        return "/admin".to_string();
    }
    if user.role == Role::Teacher {
        if wordless_extensions::is_plugin_active(db, site_id, "edu").await {
            return "/school/dashboard".to_string();
        }
        return "/admin".to_string();
    }
    if wordless_extensions::is_plugin_active(db, site_id, "edu").await {
        let is_student = db
            .prepare("SELECT 1 AS n FROM wl_edu_students WHERE user_id = ? LIMIT 1")
            .bind(vec![Param::Integer(user.id)])
            .first::<wordless_db::Row>()
            .await
            .ok()
            .flatten()
            .is_some();
        let is_parent = if is_student {
            false
        } else {
            db.prepare("SELECT 1 AS n FROM wl_edu_parent_links WHERE parent_user_id = ? LIMIT 1")
                .bind(vec![Param::Integer(user.id)])
                .first::<wordless_db::Row>()
                .await
                .ok()
                .flatten()
                .is_some()
        };
        if is_student || is_parent {
            return "/school/dashboard".to_string();
        }
    }
    if wordless_extensions::is_plugin_active(db, site_id, "socio").await {
        return "/members/me".to_string();
    }
    if wordless_extensions::is_plugin_active(db, site_id, "market").await {
        return "/shop/account".to_string();
    }
    "/".to_string()
}

/// A `next` target is safe only when it is a same-site path
/// (`/school/dashboard`, never `//evil.example`, `/\evil.example`
/// or `https://…`).
fn is_safe_next(next: &str) -> bool {
    let mut chars = next.chars();
    if chars.next() != Some('/') {
        return false;
    }
    match chars.next() {
        Some('/') | Some('\\') => false,
        _ => !next.contains("://"),
    }
}

/// Percent-encode a string for a query value (the login/register
/// pages round-trip their error messages through `?error=`).
fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Percent-decode one `application/x-www-form-urlencoded` value
/// (`+` is a space; `%XX` is a byte).
fn url_decode(s: &str) -> String {
    let mut bytes = Vec::with_capacity(s.len());
    let raw = s.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        match raw[i] {
            b'+' => {
                bytes.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < raw.len() => {
                let hex = |c: u8| match c {
                    b'0'..=b'9' => Some(c - b'0'),
                    b'a'..=b'f' => Some(c - b'a' + 10),
                    b'A'..=b'F' => Some(c - b'A' + 10),
                    _ => None,
                };
                match (hex(raw[i + 1]), hex(raw[i + 2])) {
                    (Some(h), Some(l)) => {
                        bytes.push(h * 16 + l);
                        i += 3;
                    }
                    _ => {
                        bytes.push(b'%');
                        i += 1;
                    }
                }
            }
            b => {
                bytes.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Read an `application/x-www-form-urlencoded` body into fields.
/// Anything else (or an unreadable body) reads as no fields, so a
/// malformed post fails as a missing login, never a crash.
fn parse_form_body(ctx: &Ctx) -> HashMap<String, String> {
    let mut fields = HashMap::new();
    let content_type = ctx.header("content-type").unwrap_or("");
    if !content_type.contains("application/x-www-form-urlencoded") {
        return fields;
    }
    let body = String::from_utf8_lossy(ctx.body()).into_owned();
    for pair in body.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        fields.insert(url_decode(key), url_decode(value));
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_next_accepts_only_same_site_paths() {
        assert!(is_safe_next("/school/dashboard"));
        assert!(is_safe_next("/shop/account?x=1"));
        assert!(!is_safe_next(""));
        assert!(!is_safe_next("https://evil.example/"));
        assert!(!is_safe_next("//evil.example/"));
        assert!(!is_safe_next("/\\evil.example"));
        assert!(!is_safe_next("school/dashboard"));
    }

    #[test]
    fn form_encoding_round_trips() {
        assert_eq!(url_decode("Too+many+failed+attempts."), "Too many failed attempts.");
        assert_eq!(url_decode("a%40b.test"), "a@b.test");
        assert_eq!(url_decode("100%25"), "100%");
        assert_eq!(url_decode("bad%2"), "bad%2");
        assert_eq!(url_encode("Invalid login or password."), "Invalid%20login%20or%20password.");
    }

    #[test]
    fn suite_landings_are_the_suite_front_doors() {
        assert_eq!(suite_landing("edu"), "/school/dashboard");
        assert_eq!(suite_landing("market"), "/shop/account");
        assert_eq!(suite_landing("socio"), "/members/me");
        assert_eq!(suite_landing(""), "/");
        assert_eq!(suite_landing("nope"), "/");
    }

    #[test]
    fn login_form_keeps_next_and_suite() {
        let html = login_form_html("/school/dashboard", "edu", Some("Invalid login or password."));
        assert!(html.contains("name=\"next\" value=\"/school/dashboard\""));
        assert!(html.contains("name=\"for\" value=\"edu\""));
        assert!(html.contains("Invalid login or password."));
        assert!(html.contains("school portal"));
        let plain = login_form_html("", "", None);
        assert!(!plain.contains("class=\"error\""));
        assert!(plain.contains("/register"));
    }

    #[test]
    fn register_form_names_the_suite() {
        let html = register_form_html("market", None);
        assert!(html.contains("name=\"for\" value=\"market\""));
        assert!(html.contains("orders"));
        assert!(html.contains("/login?for=market"));
    }
}
