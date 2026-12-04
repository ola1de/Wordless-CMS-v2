//! People (P3 Edu): staff records, parent accounts linked to
//! children, and school notices (inbox + email via the Mail kernel).
//!
//! Rules:
//! - A parent is a `subscriber` site user linked to one or more
//!   students via `wl_edu_parent_links`. There is no separate parent
//!   role (see `wordless-kernel` `Role::Teacher` docs). A linked
//!   parent may view only their own children's results and fees.
//! - Staff records link a site user to a job title; a teacher's
//!   subjects are a JSON list of subject names.
//! - Notices are stored first, then mailed by the route layer
//!   (Mail kernel, `edu.attendance-notice` template). The service
//!   returns the recipient emails so the route can send them —
//!   mail never fails the notice creation itself. Parent mail is
//!   capped at 200 recipients per notice (free-tier friendly).

use wordless_db::row::{row_int, row_text};
use wordless_db::{exec_run, Db, Param};
use wordless_kernel::error::{bad_request, conflict, not_found, WordlessError};
use wordless_kernel::time::now_iso;

use crate::admissions::get_student;
use crate::courses::user_basic;
use crate::types::{DashboardStats, Notice, ParentLink, StaffMember};

fn row_to_staff(row: &wordless_db::Row) -> StaffMember {
    let subjects: Vec<String> =
        serde_json::from_str(&row_text(row, "subjects_json")).unwrap_or_default();
    StaffMember {
        id: row_int(row, "id"),
        user_id: row_int(row, "user_id"),
        login: row_text(row, "login"),
        display_name: row_text(row, "display_name"),
        job_title: row_text(row, "job_title"),
        department: row_text(row, "department"),
        subjects,
        phone: row_text(row, "phone"),
        created_at: row_text(row, "created_at"),
    }
}

fn row_to_parent_link(row: &wordless_db::Row) -> ParentLink {
    ParentLink {
        id: row_int(row, "id"),
        parent_user_id: row_int(row, "parent_user_id"),
        parent_login: row_text(row, "parent_login"),
        parent_name: row_text(row, "parent_name"),
        student_id: row_int(row, "student_id"),
        student_name: row_text(row, "student_name"),
        admission_number: row_text(row, "admission_number"),
        relationship: row_text(row, "relationship"),
        created_at: row_text(row, "created_at"),
    }
}

fn row_to_notice(row: &wordless_db::Row) -> Notice {
    Notice {
        id: row_int(row, "id"),
        title: row_text(row, "title"),
        body: row_text(row, "body"),
        audience: row_text(row, "audience"),
        class_arm_id: row.get("class_arm_id").and_then(|v| v.as_i64()),
        created_by: row_int(row, "created_by"),
        created_at: row_text(row, "created_at"),
    }
}

// ---------------------------------------------------------------- staff

pub async fn create_staff(
    db: &dyn Db,
    site_id: i64,
    user_id: i64,
    job_title: &str,
    department: &str,
    subjects: &[String],
    phone: &str,
) -> Result<StaffMember, WordlessError> {
    let job_title = job_title.trim();
    if job_title.is_empty() {
        return Err(bad_request("Job title is required."));
    }
    if user_basic(db, user_id).await?.is_none() {
        return Err(bad_request("Staff user does not exist."));
    }
    let now = now_iso();
    let subjects_json = serde_json::to_string(subjects).unwrap_or_else(|_| "[]".to_string());
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_staff (site_id, user_id, job_title, department, subjects_json, phone, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            Param::Integer(user_id),
            Param::Text(job_title.to_string()),
            Param::Text(department.trim().to_string()),
            Param::Text(subjects_json),
            Param::Text(phone.trim().to_string()),
            Param::Text(now),
        ],
    )
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            conflict("That user already has a staff record.", "staff_user_taken")
        } else {
            WordlessError::from(e)
        }
    })?;
    let id = meta.last_row_id.unwrap_or(0);
    let row = db
        .query_one(
            "SELECT st.*, COALESCE(u.user_login, '') AS login, COALESCE(u.display_name, '') AS display_name \
             FROM wl_edu_staff st LEFT JOIN wp_users u ON u.ID = st.user_id WHERE st.id = ? LIMIT 1",
            &[Param::Integer(id)],
        )
        .await?;
    row.as_ref().map(row_to_staff).ok_or_else(|| not_found("Staff record not found."))
}

pub async fn list_staff(db: &dyn Db, site_id: i64) -> Result<Vec<StaffMember>, WordlessError> {
    let rows = db
        .query_all(
            "SELECT st.*, COALESCE(u.user_login, '') AS login, COALESCE(u.display_name, '') AS display_name \
             FROM wl_edu_staff st LEFT JOIN wp_users u ON u.ID = st.user_id \
             WHERE st.site_id = ? ORDER BY st.job_title ASC, display_name ASC",
            &[Param::Integer(site_id)],
        )
        .await?;
    Ok(rows.iter().map(row_to_staff).collect())
}

// ---------------------------------------------------------------- parent links

/// Link a parent account to a student. Idempotent: linking the
/// same pair twice returns the existing link.
pub async fn link_parent(
    db: &dyn Db,
    site_id: i64,
    parent_user_id: i64,
    student_id: i64,
    relationship: &str,
) -> Result<ParentLink, WordlessError> {
    if user_basic(db, parent_user_id).await?.is_none() {
        return Err(bad_request("Parent user does not exist."));
    }
    let student = get_student(db, student_id)
        .await?
        .ok_or_else(|| not_found("Student not found."))?;
    let _ = student;
    let now = now_iso();
    let rel = relationship.trim();
    let rel = if rel.is_empty() { "parent" } else { rel };
    exec_run(
        db,
        "INSERT INTO wl_edu_parent_links (site_id, parent_user_id, student_id, relationship, created_at) \
         VALUES (?, ?, ?, ?, ?) ON CONFLICT(parent_user_id, student_id) DO NOTHING",
        &[
            Param::Integer(site_id),
            Param::Integer(parent_user_id),
            Param::Integer(student_id),
            Param::Text(rel.to_string()),
            Param::Text(now),
        ],
    )
    .await?;
    // Keep the student's parent columns in sync (used by the
    // admission letter and receipt mail).
    exec_run(
        db,
        "UPDATE wl_edu_students SET parent_user_id = ? WHERE id = ? AND parent_user_id IS NULL",
        &[Param::Integer(parent_user_id), Param::Integer(student_id)],
    )
    .await?;
    let row = db
        .query_one(
            "SELECT l.*, COALESCE(u.user_login, '') AS parent_login, COALESCE(u.display_name, '') AS parent_name, \
             COALESCE(s.first_name || ' ' || s.last_name, '') AS student_name, s.admission_number \
             FROM wl_edu_parent_links l LEFT JOIN wp_users u ON u.ID = l.parent_user_id \
             LEFT JOIN wl_edu_students s ON s.id = l.student_id \
             WHERE l.parent_user_id = ? AND l.student_id = ? LIMIT 1",
            &[Param::Integer(parent_user_id), Param::Integer(student_id)],
        )
        .await?;
    row.as_ref().map(row_to_parent_link).ok_or_else(|| not_found("Parent link not found."))
}

pub async fn unlink_parent(db: &dyn Db, link_id: i64) -> Result<(), WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_edu_parent_links WHERE id = ? LIMIT 1",
            &[Param::Integer(link_id)],
        )
        .await?;
    if row.is_none() {
        return Err(not_found("Parent link not found."));
    }
    exec_run(
        db,
        "DELETE FROM wl_edu_parent_links WHERE id = ?",
        &[Param::Integer(link_id)],
    )
    .await?;
    Ok(())
}

/// Links for one parent (their children) or one student (their parents).
pub async fn list_parent_links(
    db: &dyn Db,
    parent_user_id: Option<i64>,
    student_id: Option<i64>,
) -> Result<Vec<ParentLink>, WordlessError> {
    let mut sql = "SELECT l.*, COALESCE(u.user_login, '') AS parent_login, COALESCE(u.display_name, '') AS parent_name, \
         COALESCE(s.first_name || ' ' || s.last_name, '') AS student_name, s.admission_number \
         FROM wl_edu_parent_links l LEFT JOIN wp_users u ON u.ID = l.parent_user_id \
         LEFT JOIN wl_edu_students s ON s.id = l.student_id WHERE 1 = 1"
        .to_string();
    let mut params = Vec::new();
    if let Some(p) = parent_user_id {
        sql.push_str(" AND l.parent_user_id = ?");
        params.push(Param::Integer(p));
    }
    if let Some(s) = student_id {
        sql.push_str(" AND l.student_id = ?");
        params.push(Param::Integer(s));
    }
    sql.push_str(" ORDER BY l.created_at DESC");
    let rows = db.query_all(&sql, &params).await?;
    Ok(rows.iter().map(row_to_parent_link).collect())
}

/// True when `parent_user_id` is linked to `student_id`.
pub async fn is_parent_of(
    db: &dyn Db,
    parent_user_id: i64,
    student_id: i64,
) -> Result<bool, WordlessError> {
    let row = db
        .query_one(
            "SELECT id FROM wl_edu_parent_links WHERE parent_user_id = ? AND student_id = ? LIMIT 1",
            &[Param::Integer(parent_user_id), Param::Integer(student_id)],
        )
        .await?;
    Ok(row.is_some())
}

// ---------------------------------------------------------------- notices

/// Maximum parent emails one notice sends to (free-tier friendly).
pub const NOTICE_PARENT_MAIL_CAP: i64 = 200;

pub async fn create_notice(
    db: &dyn Db,
    site_id: i64,
    created_by: i64,
    title: &str,
    body: &str,
    audience: &str,
    class_arm_id: Option<i64>,
) -> Result<Notice, WordlessError> {
    let title = title.trim();
    let body = body.trim();
    if title.is_empty() {
        return Err(bad_request("Notice title is required."));
    }
    if body.is_empty() {
        return Err(bad_request("Notice body is required."));
    }
    if !matches!(audience, "all" | "parents" | "teachers" | "students") {
        return Err(bad_request("Audience must be all, parents, teachers or students."));
    }
    if let Some(arm) = class_arm_id {
        if crate::admissions::get_class_arm(db, arm).await?.is_none() {
            return Err(not_found("Class arm not found."));
        }
    }
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_notices (site_id, title, body, audience, class_arm_id, created_by, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            Param::Text(title.to_string()),
            Param::Text(body.to_string()),
            Param::Text(audience.to_string()),
            class_arm_id.map_or(Param::Null, Param::Integer),
            Param::Integer(created_by),
            Param::Text(now),
        ],
    )
    .await?;
    let id = meta.last_row_id.unwrap_or(0);
    let row = db
        .query_one(
            "SELECT * FROM wl_edu_notices WHERE id = ? LIMIT 1",
            &[Param::Integer(id)],
        )
        .await?;
    row.as_ref().map(row_to_notice).ok_or_else(|| not_found("Notice not found."))
}

/// Notices visible to an audience, newest first. `audience` is
/// the viewer's audience ("all" notices are visible to everyone).
pub async fn list_notices(
    db: &dyn Db,
    site_id: i64,
    audience: &str,
    class_arm_id: Option<i64>,
) -> Result<Vec<Notice>, WordlessError> {
    let mut sql = "SELECT * FROM wl_edu_notices WHERE site_id = ? AND (audience = 'all'".to_string();
    let mut params = vec![Param::Integer(site_id)];
    if !audience.is_empty() && audience != "all" {
        sql.push_str(" OR audience = ?");
        params.push(Param::Text(audience.to_string()));
    }
    sql.push(')');
    if let Some(arm) = class_arm_id {
        sql.push_str(" AND (class_arm_id IS NULL OR class_arm_id = ?)");
        params.push(Param::Integer(arm));
    }
    sql.push_str(" ORDER BY created_at DESC LIMIT 50");
    let rows = db.query_all(&sql, &params).await?;
    Ok(rows.iter().map(row_to_notice).collect())
}

/// Parent emails a notice should be mailed to: parents of students
/// in the notice's class arm (or the whole school), from the
/// student records' parent_email plus linked parent users' emails.
/// Capped at `NOTICE_PARENT_MAIL_CAP`.
pub async fn notice_parent_recipients(
    db: &dyn Db,
    notice: &Notice,
) -> Result<Vec<(String, String)>, WordlessError> {
    let mut sql = "SELECT DISTINCT s.parent_email AS email, COALESCE(s.first_name || ' ' || s.last_name, '') AS student_name \
         FROM wl_edu_students s WHERE s.status = 'active' AND s.parent_email != ''"
        .to_string();
    let mut params = Vec::new();
    if let Some(arm) = notice.class_arm_id {
        sql.push_str(" AND s.class_arm_id = ?");
        params.push(Param::Integer(arm));
    }
    sql.push_str(&format!(" LIMIT {NOTICE_PARENT_MAIL_CAP}"));
    let rows = db.query_all(&sql, &params).await?;
    let mut out = Vec::new();
    for r in &rows {
        let email = row_text(r, "email");
        if email.contains('@') {
            out.push((email, row_text(r, "student_name")));
        }
    }
    // Linked parent accounts (their wp_users email), same cap.
    let mut sql2 = "SELECT DISTINCT u.user_email AS email, COALESCE(u.display_name, '') AS parent_name \
         FROM wl_edu_parent_links l JOIN wp_users u ON u.ID = l.parent_user_id \
         JOIN wl_edu_students s ON s.id = l.student_id WHERE s.status = 'active'"
        .to_string();
    let mut params2 = Vec::new();
    if let Some(arm) = notice.class_arm_id {
        sql2.push_str(" AND s.class_arm_id = ?");
        params2.push(Param::Integer(arm));
    }
    sql2.push_str(&format!(" LIMIT {NOTICE_PARENT_MAIL_CAP}"));
    let rows2 = db.query_all(&sql2, &params2).await?;
    for r in &rows2 {
        let email = row_text(r, "email");
        if email.contains('@') && !out.iter().any(|(e, _)| *e == email) {
            out.push((email, row_text(r, "parent_name")));
        }
    }
    Ok(out)
}

/// The student's own email + parent email, for the admission
/// letter and the result-released mail.
pub async fn student_mail_recipients(
    db: &dyn Db,
    student_id: i64,
) -> Result<Vec<String>, WordlessError> {
    let student = get_student(db, student_id)
        .await?
        .ok_or_else(|| not_found("Student not found."))?;
    let mut out = Vec::new();
    if student.email.contains('@') {
        out.push(student.email.clone());
    }
    if student.parent_email.contains('@') && !out.contains(&student.parent_email) {
        out.push(student.parent_email.clone());
    }
    if let Some(parent_id) = student.parent_user_id {
        let row = db
            .query_one(
                "SELECT user_email FROM wp_users WHERE ID = ? LIMIT 1",
                &[Param::Integer(parent_id)],
            )
            .await?;
        if let Some(r) = row {
            let email = row_text(&r, "user_email");
            if email.contains('@') && !out.contains(&email) {
                out.push(email);
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- dashboard

/// Real numbers for the School dashboard section.
pub async fn school_dashboard_stats(
    db: &dyn Db,
    site_id: i64,
) -> Result<DashboardStats, WordlessError> {
    let pending = db
        .query_one(
            "SELECT COUNT(*) AS c FROM wl_edu_applications WHERE site_id = ? AND status IN ('submitted', 'screened')",
            &[Param::Integer(site_id)],
        )
        .await?;
    let students = db
        .query_one(
            "SELECT COUNT(*) AS c FROM wl_edu_students WHERE site_id = ? AND status = 'active'",
            &[Param::Integer(site_id)],
        )
        .await?;
    let grading = db
        .query_one(
            "SELECT COUNT(*) AS c FROM wl_exam_answers a JOIN wl_exam_attempts t ON t.id = a.attempt_id \
             WHERE t.status = 'awaiting_grading' AND a.is_correct IS NULL",
            &[],
        )
        .await?;
    let outstanding = db
        .query_one(
            "SELECT COALESCE(SUM(CASE WHEN f.amount_kobo - COALESCE(paid.paid, 0) > 0 THEN f.amount_kobo - COALESCE(paid.paid, 0) ELSE 0 END), 0) AS owed \
             FROM wl_edu_fee_schedules f \
             JOIN wl_edu_students s ON s.site_id = f.site_id AND s.status = 'active' AND (f.class_arm_id IS NULL OR f.class_arm_id = s.class_arm_id) \
             LEFT JOIN (SELECT fee_schedule_id, student_id, SUM(amount_kobo) AS paid FROM wl_edu_fee_payments WHERE status = 'verified' GROUP BY fee_schedule_id, student_id) paid \
               ON paid.fee_schedule_id = f.id AND paid.student_id = s.id \
             WHERE f.site_id = ?",
            &[Param::Integer(site_id)],
        )
        .await?;
    let pending_payments = db
        .query_one(
            "SELECT COUNT(*) AS c FROM wl_edu_fee_payments WHERE site_id = ? AND status = 'pending'",
            &[Param::Integer(site_id)],
        )
        .await?;
    Ok(DashboardStats {
        pending_applications: pending.map(|r| row_int(&r, "c")).unwrap_or(0),
        students: students.map(|r| row_int(&r, "c")).unwrap_or(0),
        grading_queue: grading.map(|r| row_int(&r, "c")).unwrap_or(0),
        outstanding_fees_kobo: outstanding.map(|r| row_int(&r, "owed")).unwrap_or(0),
        pending_payments: pending_payments.map(|r| row_int(&r, "c")).unwrap_or(0),
    })
}
