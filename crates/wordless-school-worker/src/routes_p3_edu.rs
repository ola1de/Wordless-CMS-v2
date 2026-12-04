//! P3 Edu routes — the full school portal (Package B).
//!
//! Admissions, students + class arms, academics (subjects, schemes,
//! timetables, assignments, lesson notes), attendance, the results
//! portal (broadsheet, report cards, PIN checker, practice mode),
//! fees (schedules, server-side verified payments, receipts,
//! debtors), people (staff, parent links, notices) and the public
//! school pages (admissions form + letter, result checker, report
//! card print view, receipt print view).
//!
//! Mail: every mail here goes through the kernel mail service
//! (`send_templated`, templates `edu.*`) and a failed mail never
//! fails the action — the outcome is returned in the response as
//! `mail: {delivered, queued, provider}` so the admin can see it.
//! PDF: there is no PDF library in the Worker. Admission letters,
//! report cards and receipts are server-rendered HTML with a print
//! stylesheet (the v2 certificate pattern) — the browser prints or
//! saves them as PDF. The pages say so.
//!
//! Guards: managing school content needs `edit_posts` (teacher+ —
//! the teacher role carries it, see `wordless-kernel`); reading
//! your own results/fees needs only a login (`read`), plus the
//! service-level checks (own record, linked parent, or admin).

use std::collections::HashMap;

use serde_json::{json, Value};
use wordless_cms::settings::get_settings;
use wordless_kernel::envelope::RouteResponse;
use wordless_kernel::error::{bad_request, forbidden, not_found};
use wordless_kernel::html::escape_html;
use wordless_kernel::router::{read_json_body, RequestContext, RouteOptions, Router};
use wordless_kernel::time::{now_iso, now_ms};
use wordless_mail::{send_templated, site_branding, SendRequest};
use wordless_render::pages::{layout, NavItem};
use wordless_school::academics::{
    add_scheme_item, create_assignment, create_lesson_note, create_subject, list_assignments,
    list_lesson_notes, list_scheme, list_subjects, list_timetable, set_timetable_cell,
    NewAssignment, TimetableCell,
};
use wordless_school::admissions::{
    admit_application, create_class_arm, create_student, get_application, get_class_arm,
    get_student, get_student_by_admission_number, list_applications, list_class_arms,
    list_students, promote_student, reject_application, screen_application, student_display_name,
    submit_application, update_class_arm, update_student, NewApplication, NewStudent,
};
use wordless_school::attendance::{
    mark_attendance, register_for_day, student_attendance_summary,
};
use wordless_school::fees::{
    apply_fee_webhook, create_fee_payment, create_fee_schedule, debtors_list,
    get_fee_payment, get_fee_payment_by_reference, get_fee_schedule, list_fee_schedules,
    student_fee_balance, verify_fee_payment,
};
use wordless_school::people::{
    create_notice, create_staff, is_parent_of, link_parent, list_notices, list_parent_links,
    list_staff, notice_parent_recipients, school_dashboard_stats, student_mail_recipients,
    unlink_parent,
};
use wordless_school::results::{
    broadsheet, can_view_student_results, check_practice, check_result_with_pin,
    issue_result_pin, practice_set, publish_report_card, report_card,
    require_can_view_student_results,
};

use crate::ctx::Ctx;
use crate::helpers::{actor, ok, ok_json, parse_id};
use crate::routes_school::{is_admin, viewer};

/// Naira formatting (01-design-tokens §7): `₦25,000`, no decimals
/// for whole-naira amounts. Amounts are stored as integer kobo.
pub fn format_naira(amount_kobo: i64) -> String {
    let negative = amount_kobo < 0;
    let abs = amount_kobo.unsigned_abs();
    let naira = abs / 100;
    let kobo = abs % 100;
    let mut digits = naira.to_string();
    let mut grouped = String::new();
    while digits.len() > 3 {
        let split = digits.len() - 3;
        let (head, tail) = digits.split_at(split);
        grouped = format!(",{tail}{grouped}");
        digits = head.to_string();
    }
    grouped = format!("{digits}{grouped}");
    let base = if kobo == 0 {
        format!("₦{grouped}")
    } else {
        format!("₦{grouped}.{kobo:02}")
    };
    if negative {
        format!("-{base}")
    } else {
        base
    }
}

/// `2026-12-04T00:00:00Z` → `4 Dec 2026` (01 §7: day, abbreviated
/// month, year in lists and parent-facing surfaces).
pub fn format_date_short(iso: &str) -> String {
    if iso.len() < 10 {
        return iso.to_string();
    }
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let y = &iso[0..4];
    let m: usize = iso[5..7].parse().unwrap_or(0);
    let d: u32 = iso[8..10].parse().unwrap_or(0);
    if !(1..=12).contains(&m) || d == 0 {
        return iso[..10].to_string();
    }
    format!("{d} {} {y}", months[m - 1])
}

fn body_str(body: &Value, field: &str) -> String {
    body.get(field)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn body_opt_str(body: &Value, field: &str) -> Option<String> {
    body.get(field)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}

fn body_i64(body: &Value, field: &str) -> Option<i64> {
    body.get(field).and_then(|v| v.as_i64())
}

fn body_string_array(body: &Value, field: &str) -> Vec<String> {
    body.get(field)
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// Send one Edu mail through the kernel mail service. A mail
/// failure never fails the action: the outcome is returned for the
/// response body (`mail: {delivered, queued, provider, error?}`).
async fn send_edu_mail(
    ctx: &Ctx,
    template_id: &str,
    to: &str,
    data: HashMap<String, String>,
) -> Value {
    let (site_name, site_url) = site_branding(ctx.db.as_ref()).await;
    let req = SendRequest {
        site_id: ctx.site_id,
        plugin_slug: "edu".to_string(),
        template_id: template_id.to_string(),
        to: to.to_string(),
        data,
        site_name,
        site_url,
    };
    match send_templated(
        ctx.db.as_ref(),
        &ctx.mail_secrets,
        &wordless_integrations::WorkerHttpClient,
        &req,
    )
    .await
    {
        Ok(outcome) => json!({
            "delivered": outcome.delivered,
            "queued": outcome.queued,
            "provider": outcome.provider,
            "error": outcome.error,
        }),
        Err(e) => json!({
            "delivered": false,
            "queued": false,
            "provider": "unknown",
            "error": e.message,
        }),
    }
}

fn mail_outcomes(outcomes: Vec<Value>) -> Value {
    let delivered = outcomes
        .iter()
        .filter(|o| o.get("delivered").and_then(|v| v.as_bool()).unwrap_or(false))
        .count();
    let queued = outcomes
        .iter()
        .filter(|o| o.get("queued").and_then(|v| v.as_bool()).unwrap_or(false))
        .count();
    json!({ "sent": outcomes, "delivered": delivered, "queued": queued })
}

/// Register every P3 Edu route.
pub fn register_p3_edu_routes(router: &mut Router<Ctx>) {
    register_admission_routes(router);
    register_student_routes(router);
    register_academic_routes(router);
    register_practice_routes(router);
    register_results_portal_routes(router);
    register_fee_routes(router);
    register_people_routes(router);
    register_exam_invite_route(router);
    register_p3_public_routes(router);
}

// ---------------------------------------------------------------- admissions

fn register_admission_routes(router: &mut Router<Ctx>) {
    // Public: submit an application.
    router.post(
        "/api/school/admissions",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let app = submit_application(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &NewApplication {
                        first_name: body_str(&body, "firstName"),
                        last_name: body_str(&body, "lastName"),
                        email: body_str(&body, "email"),
                        phone: body_str(&body, "phone"),
                        class_applied: body_str(&body, "classApplied"),
                        session: body_str(&body, "session"),
                    },
                )
                .await?;
                ok(app, 201)
            })
        },
        RouteOptions::default(),
    );

    router.get(
        "/api/school/admissions",
        |ctx| {
            Box::pin(async move {
                let status = ctx.query("status").unwrap_or("").to_string();
                let items =
                    list_applications(ctx.db.as_ref(), ctx.site_id, &status).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/admissions/:id",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "application")?;
                let app = get_application(ctx.db.as_ref(), id)
                    .await?
                    .ok_or_else(|| not_found("Application not found."))?;
                ok(app, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/admissions/:id/screen",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "application")?;
                let body = read_json_body(ctx)?;
                let score = body_i64(&body, "score")
                    .ok_or_else(|| bad_request("Field \"score\" is required."))?;
                let app = screen_application(
                    ctx.db.as_ref(),
                    id,
                    score,
                    &body_str(&body, "notes"),
                )
                .await?;
                ok(app, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/admissions/:id/admit",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "application")?;
                let body = read_json_body(ctx)?;
                let class_arm_id = body_i64(&body, "classArmId")
                    .ok_or_else(|| bad_request("Field \"classArmId\" is required."))?;
                let user_id = body_i64(&body, "userId");
                let (app, student) = admit_application(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    id,
                    class_arm_id,
                    user_id,
                )
                .await?;
                // Admission letter via the Mail kernel (best-effort:
                // a mail failure never fails the admission).
                let mut outcomes = Vec::new();
                let mut data = HashMap::new();
                data.insert("student_name".to_string(), student_display_name(&student));
                data.insert(
                    "class_name".to_string(),
                    student.class_arm_name.clone(),
                );
                data.insert("session".to_string(), student.session.clone());
                data.insert("admission_number".to_string(), student.admission_number.clone());
                data.insert("deadline".to_string(), "two weeks from this letter".to_string());
                for to in student_mail_recipients(ctx.db.as_ref(), student.id).await? {
                    outcomes.push(
                        send_edu_mail(ctx, "edu.admission-letter", &to, data.clone()).await,
                    );
                }
                ok(
                    json!({ "application": app, "student": student, "mail": mail_outcomes(outcomes) }),
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/admissions/:id/reject",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "application")?;
                let app = reject_application(ctx.db.as_ref(), id).await?;
                ok(app, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );
}

// ---------------------------------------------------------------- students

fn register_student_routes(router: &mut Router<Ctx>) {
    router.get(
        "/api/school/class-arms",
        |ctx| {
            Box::pin(async move {
                let session = ctx.query("session").unwrap_or("").to_string();
                let items = list_class_arms(ctx.db.as_ref(), ctx.site_id, &session).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/class-arms",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let arm = create_class_arm(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &body_str(&body, "name"),
                    &body_str(&body, "session"),
                    body_i64(&body, "classTeacherId"),
                )
                .await?;
                ok(arm, 201)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/class-arms/:id",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "class arm")?;
                let arm = get_class_arm(ctx.db.as_ref(), id)
                    .await?
                    .ok_or_else(|| not_found("Class arm not found."))?;
                ok(arm, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.put(
        "/api/school/class-arms/:id",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "class arm")?;
                let body = read_json_body(ctx)?;
                let teacher = match body.get("classTeacherId") {
                    None => None,
                    Some(Value::Null) => Some(None),
                    Some(v) => Some(v.as_i64()),
                };
                let arm = update_class_arm(
                    ctx.db.as_ref(),
                    id,
                    body.get("name").and_then(|v| v.as_str()),
                    teacher,
                )
                .await?;
                ok(arm, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/students",
        |ctx| {
            Box::pin(async move {
                let arm = ctx.query("classArmId").and_then(|v| v.parse::<i64>().ok());
                let status = ctx.query("status").unwrap_or("").to_string();
                let items =
                    list_students(ctx.db.as_ref(), ctx.site_id, arm, &status).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/students",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let student = create_student(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &NewStudent {
                        first_name: body_str(&body, "firstName"),
                        last_name: body_str(&body, "lastName"),
                        email: body_str(&body, "email"),
                        phone: body_str(&body, "phone"),
                        class_arm_id: body_i64(&body, "classArmId"),
                        session: body_str(&body, "session"),
                        user_id: body_i64(&body, "userId"),
                        parent_email: body_str(&body, "parentEmail"),
                        parent_phone: body_str(&body, "parentPhone"),
                    },
                    body.get("admissionNumber").and_then(|v| v.as_str()),
                )
                .await?;
                ok(student, 201)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/students/:id",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "student")?;
                let student = get_student(ctx.db.as_ref(), id)
                    .await?
                    .ok_or_else(|| not_found("Student not found."))?;
                // Staff see all; a student sees themself; a parent
                // sees a linked child; anyone else gets a 404.
                if !is_admin(ctx) {
                    let me = viewer(ctx);
                    let mine = me.map(|m| student.user_id == Some(m)).unwrap_or(false);
                    let linked = match me {
                        Some(m) => is_parent_of(ctx.db.as_ref(), m, id).await?,
                        None => false,
                    };
                    if !mine && !linked {
                        return Err(not_found("Student not found."));
                    }
                }
                ok(student, 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    router.put(
        "/api/school/students/:id",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "student")?;
                let body = read_json_body(ctx)?;
                let student = update_student(
                    ctx.db.as_ref(),
                    id,
                    body.get("phone").and_then(|v| v.as_str()),
                    body.get("parentEmail").and_then(|v| v.as_str()),
                    body.get("parentPhone").and_then(|v| v.as_str()),
                    body.get("status").and_then(|v| v.as_str()),
                )
                .await?;
                ok(student, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/students/:id/promote",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "student")?;
                let body = read_json_body(ctx)?;
                let class_arm_id = body_i64(&body, "classArmId")
                    .ok_or_else(|| bad_request("Field \"classArmId\" is required."))?;
                let student = promote_student(
                    ctx.db.as_ref(),
                    id,
                    class_arm_id,
                    &body_str(&body, "session"),
                )
                .await?;
                ok(student, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    // Attendance: mark one row, read a day's register, read a
    // student's summary.
    router.post(
        "/api/school/class-arms/:id/attendance",
        |ctx| {
            Box::pin(async move {
                let class_arm_id = parse_id(ctx, "id", "class arm")?;
                let body = read_json_body(ctx)?;
                let student_id = body_i64(&body, "studentId")
                    .ok_or_else(|| bad_request("Field \"studentId\" is required."))?;
                let entry = mark_attendance(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    class_arm_id,
                    student_id,
                    &body_str(&body, "date"),
                    &body_str(&body, "status"),
                    actor(ctx),
                )
                .await?;
                ok(entry, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/class-arms/:id/attendance",
        |ctx| {
            Box::pin(async move {
                let class_arm_id = parse_id(ctx, "id", "class arm")?;
                let date = ctx.query("date").unwrap_or("").to_string();
                let register = register_for_day(ctx.db.as_ref(), class_arm_id, &date).await?;
                ok(json!({ "items": register, "total": register.len(), "date": date }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/students/:id/attendance",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "student")?;
                if !is_admin(ctx) {
                    let me = viewer(ctx);
                    let student = get_student(ctx.db.as_ref(), id)
                        .await?
                        .ok_or_else(|| not_found("Student not found."))?;
                    let mine = me.map(|m| student.user_id == Some(m)).unwrap_or(false);
                    let linked = match me {
                        Some(m) => is_parent_of(ctx.db.as_ref(), m, id).await?,
                        None => false,
                    };
                    if !mine && !linked {
                        return Err(not_found("Student not found."));
                    }
                }
                let from = ctx.query("from").unwrap_or("").to_string();
                let to = ctx.query("to").unwrap_or("").to_string();
                let summary =
                    student_attendance_summary(ctx.db.as_ref(), id, &from, &to).await?;
                ok(summary, 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );
}

// ---------------------------------------------------------------- academics

fn register_academic_routes(router: &mut Router<Ctx>) {
    router.get(
        "/api/school/subjects",
        |ctx| {
            Box::pin(async move {
                let arm = ctx.query("classArmId").and_then(|v| v.parse::<i64>().ok());
                let items = list_subjects(ctx.db.as_ref(), ctx.site_id, arm).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/subjects",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let subject = create_subject(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &body_str(&body, "name"),
                    &body_str(&body, "code"),
                    body_i64(&body, "classArmId"),
                )
                .await?;
                ok(subject, 201)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/subjects/:id/schemes",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "subject")?;
                let term = ctx.query("term").unwrap_or("").to_string();
                let items = list_scheme(ctx.db.as_ref(), id, &term).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/subjects/:id/schemes",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "subject")?;
                let body = read_json_body(ctx)?;
                let week = body_i64(&body, "week")
                    .ok_or_else(|| bad_request("Field \"week\" is required."))?;
                let item = add_scheme_item(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    id,
                    &body_str(&body, "term"),
                    week,
                    &body_str(&body, "topic"),
                )
                .await?;
                ok(item, 201)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/class-arms/:id/timetable",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "class arm")?;
                let items = list_timetable(ctx.db.as_ref(), id).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/class-arms/:id/timetable",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "class arm")?;
                let body = read_json_body(ctx)?;
                let day = body_i64(&body, "dayOfWeek")
                    .ok_or_else(|| bad_request("Field \"dayOfWeek\" is required."))?;
                let period = body_i64(&body, "period")
                    .ok_or_else(|| bad_request("Field \"period\" is required."))?;
                let subject_id = body_i64(&body, "subjectId")
                    .ok_or_else(|| bad_request("Field \"subjectId\" is required."))?;
                let cell = set_timetable_cell(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    id,
                    &TimetableCell {
                        day_of_week: day,
                        period,
                        subject_id,
                        teacher_id: body_i64(&body, "teacherId"),
                        start_time: body_str(&body, "startTime"),
                        end_time: body_str(&body, "endTime"),
                    },
                )
                .await?;
                ok(cell, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/assignments",
        |ctx| {
            Box::pin(async move {
                let arm = ctx.query("classArmId").and_then(|v| v.parse::<i64>().ok());
                let course = ctx.query("courseId").and_then(|v| v.parse::<i64>().ok());
                let items = list_assignments(ctx.db.as_ref(), ctx.site_id, arm, course).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/assignments",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let assignment = create_assignment(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    actor(ctx),
                    &NewAssignment {
                        course_id: body_i64(&body, "courseId"),
                        subject_id: body_i64(&body, "subjectId"),
                        class_arm_id: body_i64(&body, "classArmId"),
                        title: body_str(&body, "title"),
                        instructions: body_str(&body, "instructions"),
                        due_at: body_opt_str(&body, "dueAt"),
                    },
                )
                .await?;
                ok(assignment, 201)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/lesson-notes",
        |ctx| {
            Box::pin(async move {
                let subject = ctx.query("subjectId").and_then(|v| v.parse::<i64>().ok());
                let items = list_lesson_notes(ctx.db.as_ref(), ctx.site_id, subject).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/lesson-notes",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let subject_id = body_i64(&body, "subjectId")
                    .ok_or_else(|| bad_request("Field \"subjectId\" is required."))?;
                let note = create_lesson_note(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    actor(ctx),
                    subject_id,
                    body_i64(&body, "classArmId"),
                    &body_str(&body, "title"),
                    &body_str(&body, "content"),
                )
                .await?;
                ok(note, 201)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );
}

// ---------------------------------------------------------------- practice

fn register_practice_routes(router: &mut Router<Ctx>) {
    router.post(
        "/api/school/banks/:id/practice",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "question bank")?;
                let body = read_json_body(ctx).unwrap_or(json!({}));
                let count = body_i64(&body, "count").unwrap_or(0);
                // Deterministic per-student seed from the server clock
                // (shuffling only; no answers are at stake here).
                let set = practice_set(ctx.db.as_ref(), id, count, now_ms()).await?;
                ok(set, 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    router.post(
        "/api/school/banks/:id/practice/check",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "question bank")?;
                let body = read_json_body(ctx)?;
                let answers: Vec<(i64, Value)> = body
                    .get("answers")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|item| {
                                let qid = item.get("questionId")?.as_i64()?;
                                let answer = item.get("answer")?.clone();
                                Some((qid, answer))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if answers.is_empty() {
                    return Err(bad_request("Field \"answers\" is required."));
                }
                let checked = check_practice(ctx.db.as_ref(), id, &answers).await?;
                ok(checked, 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );
}

// ---------------------------------------------------------------- results portal

fn register_results_portal_routes(router: &mut Router<Ctx>) {
    router.get(
        "/api/school/class-arms/:id/broadsheet",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "class arm")?;
                let term = ctx.query("term").unwrap_or("").to_string();
                let session = ctx.query("session").unwrap_or("").to_string();
                let rows = broadsheet(ctx.db.as_ref(), id, &term, &session).await?;
                ok(json!({ "items": rows, "total": rows.len(), "term": term, "session": session }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/students/:id/report-card",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "student")?;
                // Staff (edit_posts) may view any student's card;
                // a student sees their own; a parent sees a linked
                // child's; anyone else gets a 404.
                let staff = ctx
                    .user()
                    .map(|u| wordless_kernel::capabilities::user_can(u, "edit_posts"))
                    .unwrap_or(false);
                let allowed = staff
                    || can_view_student_results(ctx.db.as_ref(), viewer(ctx), id, is_admin(ctx))
                        .await?;
                require_can_view_student_results(allowed)?;
                let term = ctx.query("term").unwrap_or("").to_string();
                let session = ctx.query("session").unwrap_or("").to_string();
                let card = report_card(ctx.db.as_ref(), id, &term, &session)
                    .await?
                    .ok_or_else(|| not_found("No report card for that term and session."))?;
                // An unpublished card is staff-only: a student or
                // parent sees it only once published.
                if !card.published && !staff && !is_admin(ctx) {
                    return Err(not_found("No report card for that term and session."));
                }
                ok(card, 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    router.post(
        "/api/school/report-cards/:studentId/publish",
        |ctx| {
            Box::pin(async move {
                let student_id = parse_id(ctx, "studentId", "student")?;
                let body = read_json_body(ctx)?;
                let term = body_str(&body, "term");
                let session = body_str(&body, "session");
                let card =
                    publish_report_card(ctx.db.as_ref(), student_id, &term, &session).await?;
                // Result-released mail via the Mail kernel.
                let mut outcomes = Vec::new();
                let mut data = HashMap::new();
                data.insert("student_name".to_string(), card.student_name.clone());
                data.insert("term".to_string(), term);
                data.insert("session".to_string(), session);
                for to in student_mail_recipients(ctx.db.as_ref(), student_id).await? {
                    outcomes.push(
                        send_edu_mail(ctx, "edu.result-released", &to, data.clone()).await,
                    );
                }
                ok(
                    json!({ "reportCard": card, "mail": mail_outcomes(outcomes) }),
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/report-cards/:studentId/pin",
        |ctx| {
            Box::pin(async move {
                let student_id = parse_id(ctx, "studentId", "student")?;
                let body = read_json_body(ctx)?;
                let max_uses = body_i64(&body, "maxUses").unwrap_or(5);
                let pin = issue_result_pin(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    student_id,
                    &body_str(&body, "term"),
                    &body_str(&body, "session"),
                    max_uses,
                    body.get("expiresAt").and_then(|v| v.as_str()),
                )
                .await?;
                ok(pin, 201)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    // Public: check a result with a PIN (no login needed).
    router.post(
        "/api/school/results/check",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let card = check_result_with_pin(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &body_str(&body, "admissionNumber"),
                    &body_str(&body, "pin"),
                    &body_str(&body, "term"),
                    &body_str(&body, "session"),
                    &now_iso(),
                )
                .await?;
                ok(card, 200)
            })
        },
        RouteOptions::default(),
    );

    // Real numbers for the School dashboard section.
    router.get(
        "/api/school/dashboard",
        |ctx| {
            Box::pin(async move {
                let stats = school_dashboard_stats(ctx.db.as_ref(), ctx.site_id).await?;
                ok(stats, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );
}

// ---------------------------------------------------------------- fees

fn register_fee_routes(router: &mut Router<Ctx>) {
    router.get(
        "/api/school/fees/schedules",
        |ctx| {
            Box::pin(async move {
                let session = ctx.query("session").unwrap_or("").to_string();
                let items = list_fee_schedules(ctx.db.as_ref(), ctx.site_id, &session).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/fees/schedules",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let amount = body_i64(&body, "amountKobo")
                    .ok_or_else(|| bad_request("Field \"amountKobo\" is required."))?;
                let schedule = create_fee_schedule(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &body_str(&body, "name"),
                    body_i64(&body, "classArmId"),
                    amount,
                    &body_str(&body, "session"),
                    &body_str(&body, "term"),
                    body.get("dueDate").and_then(|v| v.as_str()),
                )
                .await?;
                ok(schedule, 201)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/fees/schedules/:id",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "fee schedule")?;
                let schedule = get_fee_schedule(ctx.db.as_ref(), id)
                    .await?
                    .ok_or_else(|| not_found("Fee schedule not found."))?;
                ok(schedule, 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/students/:id/fees",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "student")?;
                if !is_admin(ctx) {
                    let me = viewer(ctx);
                    let student = get_student(ctx.db.as_ref(), id)
                        .await?
                        .ok_or_else(|| not_found("Student not found."))?;
                    let mine = me.map(|m| student.user_id == Some(m)).unwrap_or(false);
                    let linked = match me {
                        Some(m) => is_parent_of(ctx.db.as_ref(), m, id).await?,
                        None => false,
                    };
                    if !mine && !linked {
                        return Err(not_found("Student not found."));
                    }
                }
                let session = ctx.query("session").unwrap_or("").to_string();
                let balances = student_fee_balance(ctx.db.as_ref(), id, &session).await?;
                ok(json!({ "items": balances, "total": balances.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    router.post(
        "/api/school/fees/payments",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let student_id = body_i64(&body, "studentId")
                    .ok_or_else(|| bad_request("Field \"studentId\" is required."))?;
                let fee_schedule_id = body_i64(&body, "feeScheduleId")
                    .ok_or_else(|| bad_request("Field \"feeScheduleId\" is required."))?;
                // A student pays their own fees; a parent pays a
                // linked child's; staff may start a payment for any
                // student. The amount always comes from the schedule.
                if !is_admin(ctx) {
                    let me = viewer(ctx);
                    let student = get_student(ctx.db.as_ref(), student_id)
                        .await?
                        .ok_or_else(|| not_found("Student not found."))?;
                    let mine = me.map(|m| student.user_id == Some(m)).unwrap_or(false);
                    let linked = match me {
                        Some(m) => is_parent_of(ctx.db.as_ref(), m, student_id).await?,
                        None => false,
                    };
                    // edit_posts (teacher/bursar) staff may also
                    // start payments; the route guard for that is
                    // the capability check below — this handler runs
                    // under `read`, so check the capability here.
                    let staff = ctx
                        .user()
                        .map(|u| wordless_kernel::capabilities::user_can(u, "edit_posts"))
                        .unwrap_or(false);
                    if !mine && !linked && !staff {
                        return Err(forbidden("You cannot pay fees for this student."));
                    }
                }
                let payment = create_fee_payment(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    student_id,
                    fee_schedule_id,
                    &body_str(&body, "provider"),
                )
                .await?;
                ok(payment, 201)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    router.post(
        "/api/school/fees/payments/:id/verify",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "payment")?;
                let payment = verify_fee_payment(ctx.db.as_ref(), id).await?;
                // Fee receipt via the Mail kernel (best-effort).
                let mut outcomes = Vec::new();
                if payment.status == "verified" {
                    let mut data = HashMap::new();
                    let student = get_student(ctx.db.as_ref(), payment.student_id).await?;
                    let payer = student
                        .as_ref()
                        .map(|s| student_display_name(s))
                        .unwrap_or_default();
                    data.insert("payer_name".to_string(), payer);
                    data.insert("amount".to_string(), format_naira(payment.amount_kobo));
                    data.insert("fee_name".to_string(), payment.fee_name.clone());
                    data.insert("student_name".to_string(), payment.student_name.clone());
                    data.insert(
                        "class_name".to_string(),
                        student
                            .as_ref()
                            .map(|s| s.class_arm_name.clone())
                            .unwrap_or_default(),
                    );
                    data.insert("reference".to_string(), payment.reference.clone());
                    for to in student_mail_recipients(ctx.db.as_ref(), payment.student_id).await?
                    {
                        outcomes.push(
                            send_edu_mail(ctx, "edu.fee-receipt", &to, data.clone()).await,
                        );
                    }
                }
                ok(
                    json!({ "payment": payment, "mail": mail_outcomes(outcomes) }),
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    router.get(
        "/api/school/fees/payments/:id/receipt",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "payment")?;
                let payment = get_fee_payment(ctx.db.as_ref(), id)
                    .await?
                    .ok_or_else(|| not_found("Payment not found."))?;
                if payment.status != "verified" {
                    return Err(not_found("Receipt not found."));
                }
                ok(payment, 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    router.get(
        "/api/school/fees/debtors",
        |ctx| {
            Box::pin(async move {
                let session = ctx.query("session").unwrap_or("").to_string();
                let term = ctx.query("term").unwrap_or("").to_string();
                let items = debtors_list(ctx.db.as_ref(), ctx.site_id, &session, &term).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    // Provider webhooks: signature-verified, amount-checked, then
    // the payment is marked verified. Public — the signature IS
    // the authentication.
    for provider in ["paystack", "flutterwave"] {
        let path = format!("/api/school/fees/webhooks/{provider}");
        router.post(
            &path,
            move |ctx| {
                let provider = provider.to_string();
                Box::pin(async move {
                    let raw = String::from_utf8_lossy(&ctx.body).to_string();
                    let headers: Vec<(&str, &str)> = ctx
                        .headers
                        .iter()
                        .map(|(k, v)| (k.as_str(), v.as_str()))
                        .collect();
                    let (payment, newly, detail) = apply_fee_webhook(
                        ctx.db.as_ref(),
                        &provider,
                        &ctx.payment_secrets,
                        &raw,
                        &headers,
                        (now_ms() / 1000) as i64,
                    )
                    .await?;
                    // Receipt mail on a newly verified payment.
                    if newly {
                        let mut data = HashMap::new();
                        let student = get_student(ctx.db.as_ref(), payment.student_id).await?;
                        data.insert(
                            "payer_name".to_string(),
                            student
                                .as_ref()
                                .map(|s| student_display_name(s))
                                .unwrap_or_default(),
                        );
                        data.insert("amount".to_string(), format_naira(payment.amount_kobo));
                        data.insert("fee_name".to_string(), payment.fee_name.clone());
                        data.insert("student_name".to_string(), payment.student_name.clone());
                        data.insert(
                            "class_name".to_string(),
                            student
                                .as_ref()
                                .map(|s| s.class_arm_name.clone())
                                .unwrap_or_default(),
                        );
                        data.insert("reference".to_string(), payment.reference.clone());
                        for to in
                            student_mail_recipients(ctx.db.as_ref(), payment.student_id).await?
                        {
                            let _ =
                                send_edu_mail(ctx, "edu.fee-receipt", &to, data.clone()).await;
                        }
                    }
                    ok(
                        json!({ "payment": payment, "newlyVerified": newly, "detail": detail }),
                        200,
                    )
                })
            },
            RouteOptions::default(),
        );
    }
}

// ---------------------------------------------------------------- people

fn register_people_routes(router: &mut Router<Ctx>) {
    router.get(
        "/api/school/staff",
        |ctx| {
            Box::pin(async move {
                let items = list_staff(ctx.db.as_ref(), ctx.site_id).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/staff",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let user_id = body_i64(&body, "userId")
                    .ok_or_else(|| bad_request("Field \"userId\" is required."))?;
                let staff = create_staff(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    user_id,
                    &body_str(&body, "jobTitle"),
                    &body_str(&body, "department"),
                    &body_string_array(&body, "subjects"),
                    &body_str(&body, "phone"),
                )
                .await?;
                ok(staff, 201)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/parents",
        |ctx| {
            Box::pin(async move {
                let parent = ctx.query("parentUserId").and_then(|v| v.parse::<i64>().ok());
                let student = ctx.query("studentId").and_then(|v| v.parse::<i64>().ok());
                let items = list_parent_links(ctx.db.as_ref(), parent, student).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.post(
        "/api/school/parents/link",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let parent_user_id = body_i64(&body, "parentUserId")
                    .ok_or_else(|| bad_request("Field \"parentUserId\" is required."))?;
                let student_id = body_i64(&body, "studentId")
                    .ok_or_else(|| bad_request("Field \"studentId\" is required."))?;
                let link = link_parent(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    parent_user_id,
                    student_id,
                    &body_str(&body, "relationship"),
                )
                .await?;
                ok(link, 201)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.delete(
        "/api/school/parents/link/:id",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "parent link")?;
                unlink_parent(ctx.db.as_ref(), id).await?;
                ok_json(json!({ "deleted": true }), 200)
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );

    router.get(
        "/api/school/notices",
        |ctx| {
            Box::pin(async move {
                let audience = ctx.query("audience").unwrap_or("all").to_string();
                let arm = ctx.query("classArmId").and_then(|v| v.parse::<i64>().ok());
                let items = list_notices(ctx.db.as_ref(), ctx.site_id, &audience, arm).await?;
                ok(json!({ "items": items, "total": items.len() }), 200)
            })
        },
        RouteOptions {
            require_auth: true,
            capability: None,
        },
    );

    router.post(
        "/api/school/notices",
        |ctx| {
            Box::pin(async move {
                let body = read_json_body(ctx)?;
                let notice = create_notice(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    actor(ctx),
                    &body_str(&body, "title"),
                    &body_str(&body, "body"),
                    &body_str(&body, "audience"),
                    body_i64(&body, "classArmId"),
                )
                .await?;
                // Parent notices go out by email too (Mail kernel).
                let mut outcomes = Vec::new();
                if notice.audience == "parents" || notice.audience == "all" {
                    let recipients =
                        notice_parent_recipients(ctx.db.as_ref(), &notice).await?;
                    for (email, parent_name) in recipients {
                        let mut data = HashMap::new();
                        data.insert("parent_name".to_string(), parent_name);
                        data.insert("notice_title".to_string(), notice.title.clone());
                        data.insert("notice_body".to_string(), notice.body.clone());
                        outcomes.push(
                            send_edu_mail(ctx, "edu.attendance-notice", &email, data).await,
                        );
                    }
                }
                ok(
                    json!({ "notice": notice, "mail": mail_outcomes(outcomes) }),
                    201,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );
}

// ---------------------------------------------------------------- exam invite

fn register_exam_invite_route(router: &mut Router<Ctx>) {
    router.post(
        "/api/school/exams/:id/invite",
        |ctx| {
            Box::pin(async move {
                let id = parse_id(ctx, "id", "exam")?;
                let exam = wordless_school::exams::get_exam(
                    ctx.db.as_ref(),
                    id,
                    viewer(ctx),
                    is_admin(ctx),
                )
                .await?
                .ok_or_else(|| not_found("Exam not found."))?;
                let enrolments = wordless_school::courses::list_enrolments(
                    ctx.db.as_ref(),
                    actor(ctx),
                    exam.course_id,
                    is_admin(ctx),
                )
                .await?;
                // Cap the fan-out: one invite per enrolled student,
                // at most 100 per call.
                let mut outcomes = Vec::new();
                for enrol in enrolments.iter().take(100) {
                    let user = wordless_school::courses::user_basic(ctx.db.as_ref(), enrol.user_id)
                        .await?;
                    let Some((_, name)) = user else { continue };
                    let row = ctx
                        .db
                        .as_ref()
                        .query_one(
                            "SELECT user_email FROM wp_users WHERE ID = ? LIMIT 1",
                            &[wordless_db::Param::Integer(enrol.user_id)],
                        )
                        .await?;
                    let Some(row) = row else { continue };
                    let email = wordless_db::row::row_text(&row, "user_email");
                    if !email.contains('@') {
                        continue;
                    }
                    let mut data = HashMap::new();
                    data.insert("student_name".to_string(), name);
                    data.insert("exam_title".to_string(), exam.title.clone());
                    data.insert(
                        "exam_date".to_string(),
                        exam.window_start
                            .clone()
                            .map(|w| format_date_short(&w))
                            .unwrap_or_default(),
                    );
                    data.insert("exam_time".to_string(), String::new());
                    data.insert(
                        "duration_minutes".to_string(),
                        exam.duration_minutes.to_string(),
                    );
                    data.insert(
                        "exam_url".to_string(),
                        format!("/school/courses/{}", exam.course_id),
                    );
                    outcomes.push(
                        send_edu_mail(ctx, "edu.exam-invite", &email, data).await,
                    );
                }
                ok(
                    json!({ "exam": exam, "mail": mail_outcomes(outcomes) }),
                    200,
                )
            })
        },
        RouteOptions {
            require_auth: false,
            capability: Some("edit_posts"),
        },
    );
}

// ---------------------------------------------------------------- public pages

/// Print stylesheet shared by the letter, report card and receipt
/// pages (the v2 certificate pattern: server-rendered HTML, the
/// browser prints or saves it as PDF — there is no PDF library in
/// the Worker, and the pages say so).
const PRINT_CSS: &str = "<style>@media print { header.site, footer.site, .no-print { display: none; } main { max-width: 100%; } .print-doc { border: 3px double #0d9488; padding: 48px; } }</style>";

fn register_p3_public_routes(router: &mut Router<Ctx>) {
    // Admissions form (public). The form posts JSON to the API and
    // shows the application number to keep.
    router.get(
        "/school/admissions",
        |ctx| {
            Box::pin(async move {
                let settings = get_settings(ctx.db.as_ref(), ctx.site_id).await?;
                let body = r##"<h1>Admissions</h1>
<p>Apply for a place at the school. We will review your application and write to you at the email you give.</p>
<form id="admission-form">
<label>First name <input name="firstName" required></label>
<label>Last name <input name="lastName" required></label>
<label>Email <input name="email" type="email" required></label>
<label>Phone <input name="phone"></label>
<label>Class applied for <input name="classApplied" required></label>
<label>Session <input name="session" placeholder="2026/2027"></label>
<button type="submit">Submit application</button>
</form>
<p id="admission-result" aria-live="polite"></p>
<p class="meta">Already admitted? <a href="/school/results/check">Check a result</a>.</p>"##;
                let script = r##"<script>
document.getElementById('admission-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const f = new FormData(e.target);
  const body = Object.fromEntries(f.entries());
  const out = document.getElementById('admission-result');
  out.textContent = 'Sending…';
  try {
    const r = await fetch('/api/school/admissions', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    const j = await r.json();
    if (!r.ok) { out.textContent = (j.error && j.error.message) || 'Something went wrong.'; return; }
    out.innerHTML = 'Application received. Your application number is <strong>' + j.data.id + '</strong> — keep it safe.';
  } catch (err) { out.textContent = 'Could not send the application. Try again.'; }
});
</script>"##;
                Ok(RouteResponse::html(
                    layout(
                        "Admissions",
                        &settings.site_title,
                        "Apply for a place at the school.",
                        &[
                            NavItem::leaf("Home", "/"),
                            NavItem::leaf("School", "/school"),
                        ],
                        body,
                        Some(script),
                        None,
                    ),
                    200,
                ))
            })
        },
        RouteOptions::default(),
    );

    // Admission letter (print view) for one admission number.
    router.get(
        "/school/admissions/:admissionNumber/letter",
        |ctx| {
            Box::pin(async move {
                let number = ctx.param("admissionNumber").unwrap_or("").to_string();
                let student = get_student_by_admission_number(ctx.db.as_ref(), &number)
                    .await?
                    .ok_or_else(|| not_found("Admission not found."))?;
                let settings = get_settings(ctx.db.as_ref(), ctx.site_id).await?;
                let body = format!(
                    "<article class=\"print-doc\">\n<h1>Admission Letter</h1>\n<p>Dear {} {},</p>\n<p>We are pleased to offer you admission into <strong>{}</strong> at {} for the {} session.</p>\n<p>Your admission number is <strong>{}</strong>. Please confirm your place and pay the acceptance fee within two weeks of this letter.</p>\n<p class=\"meta\">Issued {} &middot; {}</p>\n<p class=\"no-print\"><button onclick=\"window.print()\">Print / save as PDF</button></p>\n<p class=\"meta no-print\">This letter is a print view — use your browser's Print to save it as a PDF.</p>\n</article>\n",
                    escape_html(&student.first_name),
                    escape_html(&student.last_name),
                    escape_html(&student.class_arm_name),
                    escape_html(&settings.site_title),
                    escape_html(&student.session),
                    escape_html(&student.admission_number),
                    escape_html(&format_date_short(&student.created_at)),
                    escape_html(&settings.site_title),
                );
                Ok(RouteResponse::html(
                    layout(
                        &format!("Admission letter {}", student.admission_number),
                        &settings.site_title,
                        "Admission letter.",
                        &[
                            NavItem::leaf("Home", "/"),
                            NavItem::leaf("School", "/school"),
                            NavItem::leaf("Admissions", "/school/admissions"),
                        ],
                        &body,
                        Some(PRINT_CSS),
                        None,
                    ),
                    200,
                ))
            })
        },
        RouteOptions::default(),
    );

    // Result checker entry point (public form).
    router.get(
        "/school/results/check",
        |ctx| {
            Box::pin(async move {
                let settings = get_settings(ctx.db.as_ref(), ctx.site_id).await?;
                let body = r##"<h1>Check a result</h1>
<p>Enter the admission number and the result PIN the school gave you. Each PIN can be used a limited number of times.</p>
<form id="result-check-form">
<label>Admission number <input name="admissionNumber" required></label>
<label>Result PIN <input name="pin" required inputmode="numeric"></label>
<label>Term <input name="term" placeholder="First Term" required></label>
<label>Session <input name="session" placeholder="2026/2027" required></label>
<button type="submit">Check result</button>
</form>
<div id="result-check-out" aria-live="polite"></div>"##;
                let script = r##"<script>
document.getElementById('result-check-form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const f = new FormData(e.target);
  const body = Object.fromEntries(f.entries());
  const out = document.getElementById('result-check-out');
  out.textContent = 'Checking…';
  try {
    const r = await fetch('/api/school/results/check', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
    const j = await r.json();
    if (!r.ok) { out.textContent = 'No result matches that admission number and PIN.'; return; }
    const d = j.data;
    let rows = d.entries.map((en) => '<tr><td>' + en.examTitle + '</td><td>' + en.score + ' / ' + en.maxScore + '</td><td>' + en.percent + '%</td><td>' + (en.passed ? 'Pass' : 'Fail') + '</td></tr>').join('');
    out.innerHTML = '<h2>' + d.studentName + ' — ' + d.term + ' (' + d.session + ')</h2><p>Class: ' + d.classArmName + ' &middot; Average: ' + d.averagePercent + '%' + (d.position ? ' &middot; Position: ' + d.position + ' of ' + d.classSize : '') + '</p><table><thead><tr><th>Exam</th><th>Score</th><th>%</th><th>Result</th></tr></thead><tbody>' + rows + '</tbody></table>';
  } catch (err) { out.textContent = 'Could not check the result. Try again.'; }
});
</script>"##;
                Ok(RouteResponse::html(
                    layout(
                        "Check a result",
                        &settings.site_title,
                        "Check a result with an admission number and PIN.",
                        &[
                            NavItem::leaf("Home", "/"),
                            NavItem::leaf("School", "/school"),
                        ],
                        body,
                        Some(script),
                        None,
                    ),
                    200,
                ))
            })
        },
        RouteOptions::default(),
    );

    // Report card print view: ?term=&session=&pin= — the PIN is
    // validated server-side, and the card must be published.
    router.get(
        "/school/report-cards/:studentId",
        |ctx| {
            Box::pin(async move {
                let student_id = parse_id(ctx, "studentId", "student")?;
                let term = ctx.query("term").unwrap_or("").to_string();
                let session = ctx.query("session").unwrap_or("").to_string();
                let pin = ctx.query("pin").unwrap_or("").to_string();
                let student = get_student(ctx.db.as_ref(), student_id)
                    .await?
                    .ok_or_else(|| not_found("Report card not found."))?;
                let card = check_result_with_pin(
                    ctx.db.as_ref(),
                    ctx.site_id,
                    &student.admission_number,
                    &pin,
                    &term,
                    &session,
                    &now_iso(),
                )
                .await?;
                let settings = get_settings(ctx.db.as_ref(), ctx.site_id).await?;
                let mut rows = String::new();
                for e in &card.entries {
                    rows.push_str(&format!(
                        "<tr><td>{}</td><td>{} / {}</td><td>{}%</td><td>{}</td></tr>\n",
                        escape_html(&e.exam_title),
                        e.score,
                        e.max_score,
                        e.percent,
                        if e.passed { "Pass" } else { "Fail" },
                    ));
                }
                let body = format!(
                    "<article class=\"print-doc\">\n<h1>Report Card</h1>\n<p><strong>{}</strong> &middot; {} &middot; {} ({} {})</p>\n<table><thead><tr><th>Exam</th><th>Score</th><th>%</th><th>Result</th></tr></thead><tbody>\n{}</tbody></table>\n<p>Average: <strong>{}%</strong>{}</p>\n<p class=\"no-print\"><button onclick=\"window.print()\">Print / save as PDF</button></p>\n<p class=\"meta no-print\">This report card is a print view — use your browser's Print to save it as a PDF.</p>\n</article>\n",
                    escape_html(&card.student_name),
                    escape_html(&card.admission_number),
                    escape_html(&card.class_arm_name),
                    escape_html(&card.term),
                    escape_html(&card.session),
                    rows,
                    card.average_percent,
                    match card.position {
                        Some(p) => format!(" &middot; Position: {} of {}", p, card.class_size),
                        None => String::new(),
                    },
                );
                Ok(RouteResponse::html(
                    layout(
                        &format!("Report card — {}", card.student_name),
                        &settings.site_title,
                        "Report card.",
                        &[
                            NavItem::leaf("Home", "/"),
                            NavItem::leaf("School", "/school"),
                        ],
                        &body,
                        Some(PRINT_CSS),
                        None,
                    ),
                    200,
                ))
            })
        },
        RouteOptions::default(),
    );

    // Receipt print view, by reference (the reference is the key,
    // like a certificate code).
    router.get(
        "/school/fees/receipts/:reference",
        |ctx| {
            Box::pin(async move {
                let reference = ctx.param("reference").unwrap_or("").to_string();
                let payment = get_fee_payment_by_reference(ctx.db.as_ref(), &reference)
                    .await?
                    .ok_or_else(|| not_found("Receipt not found."))?;
                if payment.status != "verified" {
                    return Err(not_found("Receipt not found."));
                }
                let settings = get_settings(ctx.db.as_ref(), ctx.site_id).await?;
                let body = format!(
                    "<article class=\"print-doc\">\n<h1>Fee Receipt</h1>\n<p>Received from <strong>{}</strong> the sum of <strong>{}</strong> for <strong>{}</strong>.</p>\n<p>Reference: {} &middot; Receipt: {}</p>\n<p class=\"meta\">Paid {} &middot; {}</p>\n<p class=\"no-print\"><button onclick=\"window.print()\">Print / save as PDF</button></p>\n<p class=\"meta no-print\">This receipt is a print view — use your browser's Print to save it as a PDF.</p>\n</article>\n",
                    escape_html(&payment.student_name),
                    escape_html(&format_naira(payment.amount_kobo)),
                    escape_html(&payment.fee_name),
                    escape_html(&payment.reference),
                    escape_html(payment.receipt_no.as_deref().unwrap_or("")),
                    escape_html(&payment.verified_at.as_deref().map(|v| format_date_short(v)).unwrap_or_default()),
                    escape_html(&settings.site_title),
                );
                Ok(RouteResponse::html(
                    layout(
                        &format!("Receipt {}", payment.receipt_no.as_deref().unwrap_or("")),
                        &settings.site_title,
                        "Fee receipt.",
                        &[
                            NavItem::leaf("Home", "/"),
                            NavItem::leaf("School", "/school"),
                        ],
                        &body,
                        Some(PRINT_CSS),
                        None,
                    ),
                    200,
                ))
            })
        },
        RouteOptions::default(),
    );
}
