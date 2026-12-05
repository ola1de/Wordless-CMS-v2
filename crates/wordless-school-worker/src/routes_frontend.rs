//! Edu suite frontend — the school portal as a full standalone site.
//!
//! The public school home (`/school`, courses, admissions, result
//! checker) lives in `routes_school.rs` / `routes_p3_edu.rs`. This
//! module adds the part that makes it a portal: the role dashboards
//! under `/school/dashboard`.
//!
//! One shared sign-in (`/login`, main Worker) serves every role; the
//! dashboard router below sends each signed-in user to the dashboard
//! that matches their school record, and each dashboard shows only
//! that role's own data:
//!
//! * Student — timetable, attendance, fee balance, report card,
//!   CBT exams for their enrolled courses, announcements.
//! * Tutor (teacher role, or a staff record) — their class arms,
//!   courses they teach, exams and marking links, attendance.
//! * Parent — each linked child's attendance, fees, results and
//!   notices. A parent sees only their own children.
//! * Admin — admissions, classes/arms, staff, fees owed, reports.
//!
//! A signed-in user with no school record gets a plain page that
//! says so and points at admissions — never another role's data.
//! Anonymous visitors are sent to `/login?next=…` and come back.
//!
//! Gating: these routes are registered in the main Worker's proxy
//! table behind the Edu gate (`require_plugin_active`), so an
//! inactive Edu plugin answers 404 before this Worker is reached.

use wordless_db::row::{row_int, row_text};
use wordless_db::{Db, Param, Row};
use wordless_kernel::capabilities::{user_can, AuthUser, Role};
use wordless_kernel::envelope::RouteResponse;
use wordless_kernel::error::WordlessError;
use wordless_kernel::html::escape_html;
use wordless_kernel::router::{HandlerResult, RequestContext, RouteOptions, Router};
use wordless_render::pages::{layout, NavItem};
use wordless_school::academics::list_timetable;
use wordless_school::admissions::{get_student, get_student_by_user, list_applications, list_class_arms};
use wordless_school::attendance::student_attendance_summary;
use wordless_school::courses::get_course;
use wordless_school::exams::list_exams;
use wordless_school::fees::student_fee_balance;
use wordless_school::people::{list_notices, list_parent_links, list_staff, school_dashboard_stats};
use wordless_school::types::Student;

use crate::ctx::Ctx;
use crate::routes_p3_edu::format_naira;

/// One school role a user can hold. A user can hold several (a
/// teacher who is also a parent); the dashboard router picks the
/// first in priority order Admin → Student → Tutor → Parent, and
/// every dashboard links to the others the user holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchoolRoleKind {
    Admin,
    Student,
    Tutor,
    Parent,
}

/// The dashboard URL for one role.
pub fn dashboard_path(kind: SchoolRoleKind) -> &'static str {
    match kind {
        SchoolRoleKind::Admin => "/school/dashboard/admin",
        SchoolRoleKind::Student => "/school/dashboard/student",
        SchoolRoleKind::Tutor => "/school/dashboard/tutor",
        SchoolRoleKind::Parent => "/school/dashboard/parent",
    }
}

/// First role in priority order, or `None` when the user holds no
/// school role at all.
pub fn primary_kind(kinds: &[SchoolRoleKind]) -> Option<SchoolRoleKind> {
    for want in [
        SchoolRoleKind::Admin,
        SchoolRoleKind::Student,
        SchoolRoleKind::Tutor,
        SchoolRoleKind::Parent,
    ] {
        if kinds.contains(&want) {
            return Some(want);
        }
    }
    None
}

/// Every school role one user holds, in priority order. Each check
/// is one small query; the student/parent/staff checks run only
/// after the admin check, and only while Edu is active at all (the
/// caller is behind the Edu gate).
pub async fn applicable_roles(
    db: &dyn Db,
    user: &AuthUser,
) -> Result<Vec<SchoolRoleKind>, WordlessError> {
    let mut kinds = Vec::new();
    if user_can(user, "manage_options") {
        kinds.push(SchoolRoleKind::Admin);
    }
    if get_student_by_user(db, user.id).await?.is_some() {
        kinds.push(SchoolRoleKind::Student);
    }
    let is_staff = db
        .prepare("SELECT 1 AS n FROM wl_edu_staff WHERE user_id = ? LIMIT 1")
        .bind(vec![Param::Integer(user.id)])
        .first::<Row>()
        .await?
        .is_some();
    if user.role == Role::Teacher || is_staff {
        kinds.push(SchoolRoleKind::Tutor);
    }
    if !list_parent_links(db, Some(user.id), None).await?.is_empty() {
        kinds.push(SchoolRoleKind::Parent);
    }
    Ok(kinds)
}

fn redirect_to(url: &str) -> HandlerResult {
    Ok(RouteResponse::empty(303).with_header("Location", url))
}

fn school_nav() -> Vec<NavItem> {
    vec![
        NavItem::leaf("Home", "/"),
        NavItem::leaf("School", "/school"),
        NavItem::leaf("Admissions", "/school/admissions"),
        NavItem::leaf("Check a result", "/school/results/check"),
        NavItem::leaf("Dashboard", "/school/dashboard"),
    ]
}

async fn site_title(ctx: &Ctx) -> String {
    wordless_cms::settings::get_settings(ctx.db.as_ref(), ctx.site_id)
        .await
        .map(|s| s.site_title)
        .unwrap_or_else(|_| "School".to_string())
}

/// "You hold these roles too" switcher, shown when a user holds
/// more than one school role.
fn role_switcher(kinds: &[SchoolRoleKind], current: SchoolRoleKind) -> String {
    let others: Vec<String> = kinds
        .iter()
        .filter(|k| **k != current)
        .map(|k| {
            let label = match k {
                SchoolRoleKind::Admin => "Admin dashboard",
                SchoolRoleKind::Student => "Student dashboard",
                SchoolRoleKind::Tutor => "Tutor dashboard",
                SchoolRoleKind::Parent => "Parent dashboard",
            };
            format!(
                "<a href=\"{}\">{}</a>",
                dashboard_path(*k),
                label
            )
        })
        .collect();
    if others.is_empty() {
        String::new()
    } else {
        format!("<p class=\"meta\">Also: {}</p>", others.join(" &middot; "))
    }
}

fn day_name(day_of_week: i64) -> &'static str {
    match day_of_week {
        1 => "Monday",
        2 => "Tuesday",
        3 => "Wednesday",
        4 => "Thursday",
        5 => "Friday",
        6 => "Saturday",
        _ => "Sunday",
    }
}

fn notices_html(title: &str, notices: &[wordless_school::types::Notice]) -> String {
    if notices.is_empty() {
        return String::new();
    }
    let mut out = format!("<section><h2>{}</h2><ul>", escape_html(title));
    for n in notices.iter().take(5) {
        out.push_str(&format!(
            "<li><strong>{}</strong> &mdash; {}</li>",
            escape_html(&n.title),
            escape_html(&n.body)
        ));
    }
    out.push_str("</ul></section>");
    out
}

fn fee_table_html(balances: &[wordless_school::types::FeeBalance]) -> String {
    if balances.is_empty() {
        return "<p>No fee schedules for this session yet.</p>".to_string();
    }
    let mut total_outstanding = 0i64;
    let mut rows = String::new();
    for b in balances {
        total_outstanding += b.outstanding_kobo;
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            escape_html(&b.fee_name),
            escape_html(&format_naira(b.amount_kobo)),
            escape_html(&format_naira(b.paid_kobo)),
            escape_html(&format_naira(b.outstanding_kobo)),
        ));
    }
    format!(
        "<table><thead><tr><th>Fee</th><th>Amount</th><th>Paid</th><th>Outstanding</th></tr></thead><tbody>{rows}</tbody></table><p><strong>Total outstanding: {}</strong></p><p>Pay at the bursary, or ask the school office for the payment link for a fee. A receipt is issued once the payment provider confirms it.</p>",
        escape_html(&format_naira(total_outstanding))
    )
}

async fn student_dashboard_body(
    ctx: &Ctx,
    kinds: &[SchoolRoleKind],
    student: &Student,
) -> Result<String, WordlessError> {
    let mut body = format!(
        "<h1>{} {}</h1>\n<p class=\"meta\">{} &middot; Admission no. {} &middot; Session {}</p>\n{}",
        escape_html(&student.first_name),
        escape_html(&student.last_name),
        escape_html(&student.class_arm_name),
        escape_html(&student.admission_number),
        escape_html(&student.session),
        role_switcher(kinds, SchoolRoleKind::Student),
    );
    // Timetable for their class arm.
    if let Some(arm_id) = student.class_arm_id {
        let entries = list_timetable(ctx.db.as_ref(), arm_id).await?;
        body.push_str("<section><h2>Timetable</h2>");
        if entries.is_empty() {
            body.push_str("<p>No timetable published for your class yet.</p>");
        } else {
            let mut rows = String::new();
            for e in &entries {
                rows.push_str(&format!(
                    "<tr><td>{}</td><td>Period {}</td><td>{}</td><td>{}</td><td>{} &ndash; {}</td></tr>",
                    escape_html(day_name(e.day_of_week)),
                    e.period,
                    escape_html(&e.subject_name),
                    escape_html(&e.teacher_name),
                    escape_html(&e.start_time),
                    escape_html(&e.end_time),
                ));
            }
            body.push_str(&format!(
                "<table><thead><tr><th>Day</th><th>Period</th><th>Subject</th><th>Teacher</th><th>Time</th></tr></thead><tbody>{rows}</tbody></table>"
            ));
        }
        body.push_str("</section>");
    }
    // Attendance, all time.
    let summary = student_attendance_summary(ctx.db.as_ref(), student.id, "", "").await?;
    body.push_str(&format!(
        "<section><h2>Attendance</h2><p>Present {} &middot; Absent {} &middot; Late {} &middot; Excused {} &middot; <strong>{:.1}% attended</strong>.</p></section>",
        summary.present, summary.absent, summary.late, summary.excused, summary.attendance_percent,
    ));
    // Fees for their session.
    let balances = student_fee_balance(ctx.db.as_ref(), student.id, &student.session).await?;
    body.push_str("<section><h2>Fees</h2>");
    body.push_str(&fee_table_html(&balances));
    body.push_str("</section>");
    // Results: report card + PIN checker.
    body.push_str(&format!(
        "<section><h2>Results</h2><p><a href=\"/school/report-cards/{}\">Your report card</a> &middot; <a href=\"/school/results/check\">Check a result with a PIN</a></p></section>",
        student.id
    ));
    // CBT: exams for their enrolled courses.
    let course_rows = ctx
        .db
        .as_ref()
        .prepare("SELECT course_id FROM wl_enrolments WHERE user_id = ? ORDER BY course_id")
        .bind(vec![Param::Integer(ctx.user().map(|u| u.id).unwrap_or(0))])
        .all::<Row>()
        .await?;
    body.push_str("<section><h2>Exams (CBT)</h2>");
    if course_rows.is_empty() {
        body.push_str("<p>You are not enrolled in any course yet.</p>");
    } else {
        let mut items = String::new();
        for r in &course_rows {
            let course_id = row_int(r, "course_id");
            let Some(course) = get_course(ctx.db.as_ref(), course_id, None, false).await? else {
                continue;
            };
            let exams = list_exams(ctx.db.as_ref(), course_id, None, false).await?;
            for e in &exams {
                items.push_str(&format!(
                    "<li>{} &mdash; {} &middot; {} minutes, pass mark {}% (<a href=\"/school/courses/{}\">open the course</a>)</li>",
                    escape_html(&e.title),
                    escape_html(&course.title),
                    e.duration_minutes,
                    e.pass_mark_percent,
                    escape_html(&course.slug),
                ));
            }
        }
        if items.is_empty() {
            body.push_str("<p>No exams scheduled for your courses yet.</p>");
        } else {
            body.push_str(&format!("<ul>{items}</ul>"));
        }
    }
    body.push_str("</section>");
    // Announcements for students.
    let notices = list_notices(
        ctx.db.as_ref(),
        ctx.site_id,
        "students",
        student.class_arm_id,
    )
    .await?;
    body.push_str(&notices_html("Announcements", &notices));
    Ok(body)
}

async fn tutor_dashboard_body(
    ctx: &Ctx,
    kinds: &[SchoolRoleKind],
    user: &AuthUser,
) -> Result<String, WordlessError> {
    let staff = ctx
        .db
        .as_ref()
        .prepare("SELECT job_title, department, subjects_json FROM wl_edu_staff WHERE user_id = ? LIMIT 1")
        .bind(vec![Param::Integer(user.id)])
        .first()
        .await?;
    let mut body = format!(
        "<h1>Tutor dashboard</h1>\n<p class=\"meta\">{}</p>\n{}",
        escape_html(&user.display_name),
        role_switcher(kinds, SchoolRoleKind::Tutor),
    );
    if let Some(row) = &staff {
        let subjects: Vec<String> =
            serde_json::from_str(&row_text(row, "subjects_json")).unwrap_or_default();
        body.push_str(&format!(
            "<p>{} &middot; {}{}</p>",
            escape_html(&row_text(row, "job_title")),
            escape_html(&row_text(row, "department")),
            if subjects.is_empty() {
                String::new()
            } else {
                format!(" &middot; {}", escape_html(&subjects.join(", ")))
            }
        ));
    }
    // Class arms they teach.
    let arms = list_class_arms(ctx.db.as_ref(), ctx.site_id, "").await?;
    let mine: Vec<_> = arms
        .iter()
        .filter(|a| a.class_teacher_id == Some(user.id))
        .collect();
    body.push_str("<section><h2>Your classes</h2>");
    if mine.is_empty() {
        body.push_str("<p>No class arms assigned to you yet.</p>");
    } else {
        let mut items = String::new();
        for a in &mine {
            items.push_str(&format!(
                "<li>{} &mdash; {} student{} &middot; <a href=\"/admin#/school/class-arms/{}\">Mark attendance</a> &middot; <a href=\"/admin#/school/class-arms/{}\">Broadsheet</a></li>",
                escape_html(&a.name),
                a.student_count,
                if a.student_count == 1 { "" } else { "s" },
                a.id,
                a.id,
            ));
        }
        body.push_str(&format!("<ul>{items}</ul>"));
    }
    body.push_str("</section>");
    // Courses they teach, with exams.
    let course_rows = ctx
        .db
        .as_ref()
        .prepare("SELECT id, slug, title FROM wl_courses WHERE instructor_id = ? ORDER BY title")
        .bind(vec![Param::Integer(user.id)])
        .all::<Row>()
        .await?;
    body.push_str("<section><h2>Your courses &amp; exams</h2>");
    if course_rows.is_empty() {
        body.push_str("<p>No courses assigned to you yet.</p>");
    } else {
        let mut items = String::new();
        for r in &course_rows {
            let course_id = row_int(r, "id");
            let exams = list_exams(ctx.db.as_ref(), course_id, Some(user.id), false).await?;
            let exam_list = if exams.is_empty() {
                "no exams yet".to_string()
            } else {
                exams
                    .iter()
                    .map(|e| escape_html(&e.title))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            items.push_str(&format!(
                "<li><a href=\"/school/courses/{}\">{}</a> &mdash; {}</li>",
                escape_html(&row_text(r, "slug")),
                escape_html(&row_text(r, "title")),
                exam_list
            ));
        }
        body.push_str(&format!(
            "<ul>{items}</ul><p><a href=\"/admin#/school\">Manage exams and marking in the School admin</a>.</p>"
        ));
    }
    body.push_str("</section>");
    Ok(body)
}

async fn parent_dashboard_body(
    ctx: &Ctx,
    kinds: &[SchoolRoleKind],
    user: &AuthUser,
) -> Result<String, WordlessError> {
    let links = list_parent_links(ctx.db.as_ref(), Some(user.id), None).await?;
    let mut body = format!(
        "<h1>Parent dashboard</h1>\n<p class=\"meta\">{}</p>\n{}",
        escape_html(&user.display_name),
        role_switcher(kinds, SchoolRoleKind::Parent),
    );
    body.push_str("<section><h2>Your children</h2>");
    if links.is_empty() {
        body.push_str("<p>No children linked to your account yet. Ask the school office to link your child's record to this account.</p>");
    } else {
        for link in &links {
            let Some(student) = get_student(ctx.db.as_ref(), link.student_id).await? else {
                continue;
            };
            let summary =
                student_attendance_summary(ctx.db.as_ref(), student.id, "", "").await?;
            let balances =
                student_fee_balance(ctx.db.as_ref(), student.id, &student.session).await?;
            let outstanding: i64 = balances.iter().map(|b| b.outstanding_kobo).sum();
            body.push_str(&format!(
                "<h3>{} {}</h3><p class=\"meta\">{} &middot; Admission no. {}</p><p>Attendance: <strong>{:.1}%</strong> ({} present, {} absent, {} late). Fees outstanding: <strong>{}</strong>.</p><p><a href=\"/school/report-cards/{}\">Report card</a> &middot; <a href=\"/school/results/check\">Check a result with a PIN</a></p>",
                escape_html(&student.first_name),
                escape_html(&student.last_name),
                escape_html(&student.class_arm_name),
                escape_html(&student.admission_number),
                summary.attendance_percent,
                summary.present,
                summary.absent,
                summary.late,
                escape_html(&format_naira(outstanding)),
                student.id,
            ));
        }
    }
    body.push_str("</section>");
    let notices = list_notices(ctx.db.as_ref(), ctx.site_id, "parents", None).await?;
    body.push_str(&notices_html("Messages from the school", &notices));
    Ok(body)
}

async fn admin_dashboard_body(
    ctx: &Ctx,
    kinds: &[SchoolRoleKind],
) -> Result<String, WordlessError> {
    let stats = school_dashboard_stats(ctx.db.as_ref(), ctx.site_id).await?;
    let mut body = format!(
        "<h1>School admin</h1>\n{}",
        role_switcher(kinds, SchoolRoleKind::Admin),
    );
    body.push_str(&format!(
        "<section><h2>At a glance</h2><p>{} student{} &middot; {} admission{} waiting &middot; {} exam{} to mark &middot; {} fee payment{} waiting &middot; fees outstanding: {}.</p></section>",
        stats.students,
        if stats.students == 1 { "" } else { "s" },
        stats.pending_applications,
        if stats.pending_applications == 1 { "" } else { "s" },
        stats.grading_queue,
        if stats.grading_queue == 1 { "" } else { "s" },
        stats.pending_payments,
        if stats.pending_payments == 1 { "" } else { "s" },
        escape_html(&format_naira(stats.outstanding_fees_kobo)),
    ));
    // Recent applications.
    let applications = list_applications(ctx.db.as_ref(), ctx.site_id, "").await?;
    body.push_str("<section><h2>Recent applications</h2>");
    if applications.is_empty() {
        body.push_str("<p>No applications yet.</p>");
    } else {
        let mut items = String::new();
        for a in applications.iter().take(5) {
            items.push_str(&format!(
                "<li>{} {} &mdash; applied for {}, {} &middot; {}</li>",
                escape_html(&a.first_name),
                escape_html(&a.last_name),
                escape_html(&a.class_applied),
                escape_html(&a.session),
                escape_html(&a.status),
            ));
        }
        body.push_str(&format!("<ul>{items}</ul>"));
    }
    body.push_str("</section>");
    // Classes and staff.
    let arms = list_class_arms(ctx.db.as_ref(), ctx.site_id, "").await?;
    let staff = list_staff(ctx.db.as_ref(), ctx.site_id).await?;
    body.push_str("<section><h2>Classes &amp; staff</h2>");
    body.push_str(&format!(
        "<p>{} class arm{} &middot; {} staff.</p>",
        arms.len(),
        if arms.len() == 1 { "" } else { "s" },
        staff.len()
    ));
    body.push_str("<p><a href=\"/admin#/school\">Open the full School admin</a> for admissions, classes, staff, fees and reports.</p></section>");
    Ok(body)
}

async fn render_dashboard(
    ctx: &Ctx,
    title: &str,
    body: String,
) -> Result<RouteResponse, WordlessError> {
    let site_name = site_title(ctx).await;
    Ok(RouteResponse::html(
        layout(
            title,
            &site_name,
            "School dashboard.",
            &school_nav(),
            &body,
            None,
            None,
        ),
        200,
    ))
}

/// The signed-in user, or a redirect to sign in (keeping where they
/// were going, so sign-in sends them back).
fn require_user(ctx: &Ctx) -> Result<AuthUser, HandlerResult> {
    match ctx.user().cloned() {
        Some(u) => Ok(u),
        None => Err(redirect_to("/login?next=/school/dashboard")),
    }
}

/// Register the Edu dashboard routes on the school Worker router.
/// The main Worker proxies these paths behind the Edu gate.
pub fn register_edu_frontend_routes(router: &mut Router<Ctx>) {
    router.get(
        "/school/dashboard",
        |ctx| {
            Box::pin(async move {
                let user = match require_user(ctx) {
                    Ok(u) => u,
                    Err(r) => return r,
                };
                let kinds = applicable_roles(ctx.db.as_ref(), &user).await?;
                match primary_kind(&kinds) {
                    Some(kind) => redirect_to(dashboard_path(kind)),
                    None => {
                        let site_name = site_title(ctx).await;
                        Ok(RouteResponse::html(
                            layout(
                                "School dashboard",
                                &site_name,
                                "School dashboard.",
                                &school_nav(),
                                "<h1>School dashboard</h1><p>No student, parent, teacher or admin record is linked to this account yet.</p><p>If you are a parent or student, ask the school office to link your record. To enrol, <a href=\"/school/admissions\">apply for a place</a>.</p>",
                                None,
                                None,
                            ),
                            200,
                        ))
                    }
                }
            })
        },
        RouteOptions::default(),
    );

    router.get(
        "/school/dashboard/student",
        |ctx| {
            Box::pin(async move {
                let user = match require_user(ctx) {
                    Ok(u) => u,
                    Err(r) => return r,
                };
                let kinds = applicable_roles(ctx.db.as_ref(), &user).await?;
                if !kinds.contains(&SchoolRoleKind::Student) {
                    return match primary_kind(&kinds) {
                        Some(kind) => redirect_to(dashboard_path(kind)),
                        None => redirect_to("/school/dashboard"),
                    };
                }
                let Some(student) = get_student_by_user(ctx.db.as_ref(), user.id).await? else {
                    return redirect_to("/school/dashboard");
                };
                let body = student_dashboard_body(ctx, &kinds, &student).await?;
                render_dashboard(ctx, "Student dashboard", body).await
            })
        },
        RouteOptions::default(),
    );

    router.get(
        "/school/dashboard/tutor",
        |ctx| {
            Box::pin(async move {
                let user = match require_user(ctx) {
                    Ok(u) => u,
                    Err(r) => return r,
                };
                let kinds = applicable_roles(ctx.db.as_ref(), &user).await?;
                if !kinds.contains(&SchoolRoleKind::Tutor) {
                    return match primary_kind(&kinds) {
                        Some(kind) => redirect_to(dashboard_path(kind)),
                        None => redirect_to("/school/dashboard"),
                    };
                }
                let body = tutor_dashboard_body(ctx, &kinds, &user).await?;
                render_dashboard(ctx, "Tutor dashboard", body).await
            })
        },
        RouteOptions::default(),
    );

    router.get(
        "/school/dashboard/parent",
        |ctx| {
            Box::pin(async move {
                let user = match require_user(ctx) {
                    Ok(u) => u,
                    Err(r) => return r,
                };
                let kinds = applicable_roles(ctx.db.as_ref(), &user).await?;
                if !kinds.contains(&SchoolRoleKind::Parent) {
                    return match primary_kind(&kinds) {
                        Some(kind) => redirect_to(dashboard_path(kind)),
                        None => redirect_to("/school/dashboard"),
                    };
                }
                let body = parent_dashboard_body(ctx, &kinds, &user).await?;
                render_dashboard(ctx, "Parent dashboard", body).await
            })
        },
        RouteOptions::default(),
    );

    router.get(
        "/school/dashboard/admin",
        |ctx| {
            Box::pin(async move {
                let user = match require_user(ctx) {
                    Ok(u) => u,
                    Err(r) => return r,
                };
                let kinds = applicable_roles(ctx.db.as_ref(), &user).await?;
                if !kinds.contains(&SchoolRoleKind::Admin) {
                    return match primary_kind(&kinds) {
                        Some(kind) => redirect_to(dashboard_path(kind)),
                        None => redirect_to("/school/dashboard"),
                    };
                }
                let body = admin_dashboard_body(ctx, &kinds).await?;
                render_dashboard(ctx, "School admin", body).await
            })
        },
        RouteOptions::default(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashboard_paths_are_namespaced_under_school() {
        assert_eq!(dashboard_path(SchoolRoleKind::Admin), "/school/dashboard/admin");
        assert_eq!(dashboard_path(SchoolRoleKind::Student), "/school/dashboard/student");
        assert_eq!(dashboard_path(SchoolRoleKind::Tutor), "/school/dashboard/tutor");
        assert_eq!(dashboard_path(SchoolRoleKind::Parent), "/school/dashboard/parent");
        for kind in [
            SchoolRoleKind::Admin,
            SchoolRoleKind::Student,
            SchoolRoleKind::Tutor,
            SchoolRoleKind::Parent,
        ] {
            assert!(dashboard_path(kind).starts_with("/school/dashboard/"));
        }
    }

    #[test]
    fn primary_role_follows_admin_student_tutor_parent_order() {
        assert_eq!(
            primary_kind(&[SchoolRoleKind::Parent, SchoolRoleKind::Tutor]),
            Some(SchoolRoleKind::Tutor)
        );
        assert_eq!(
            primary_kind(&[SchoolRoleKind::Parent, SchoolRoleKind::Student]),
            Some(SchoolRoleKind::Student)
        );
        assert_eq!(
            primary_kind(&[
                SchoolRoleKind::Parent,
                SchoolRoleKind::Tutor,
                SchoolRoleKind::Admin
            ]),
            Some(SchoolRoleKind::Admin)
        );
        assert_eq!(primary_kind(&[]), None);
        assert_eq!(
            primary_kind(&[SchoolRoleKind::Parent]),
            Some(SchoolRoleKind::Parent)
        );
    }

    #[test]
    fn day_names_cover_the_school_week() {
        assert_eq!(day_name(1), "Monday");
        assert_eq!(day_name(5), "Friday");
        assert_eq!(day_name(7), "Sunday");
    }
}
