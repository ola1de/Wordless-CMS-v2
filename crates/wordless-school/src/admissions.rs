//! Admissions, students and class arms (P3 Edu).
//!
//! Rules:
//! - Anyone may submit an application (public form); screening,
//!   admission and rejection need `edit_posts` (enforced by the
//!   route guard).
//! - Screening records a score and notes; it does not admit.
//! - Admission is the only step that creates a student record:
//!   it mints the admission number (`ADM-<session>-<seq>`), links
//!   an existing site user when `user_id` is supplied, and moves
//!   the application to `admitted`. The admission letter mail is
//!   sent by the route layer (Mail kernel), never here — this
//!   crate stays platform-neutral.
//! - Admission numbers are unique per site; the sequence counts
//!   admitted students for the session, so two admissions in the
//!   same session never collide.
//! - Promotion moves a student to another class arm (and session);
//!   it refuses a move to the arm the student is already in.

use wordless_db::row::{row_int, row_opt_text, row_text};
use wordless_db::{exec_run, Db, Param};
use wordless_kernel::error::{bad_request, conflict, not_found, WordlessError};
use wordless_kernel::time::now_iso;

use crate::types::{Application, ClassArm, Student};

fn opt_i64(v: &serde_json::Value) -> Option<i64> {
    v.as_i64()
}

fn row_to_class_arm(row: &wordless_db::Row) -> ClassArm {
    ClassArm {
        id: row_int(row, "id"),
        name: row_text(row, "name"),
        session: row_text(row, "session"),
        class_teacher_id: row.get("class_teacher_id").and_then(opt_i64),
        class_teacher_name: row_text(row, "class_teacher_name"),
        student_count: row_int(row, "student_count"),
        created_at: row_text(row, "created_at"),
        updated_at: row_text(row, "updated_at"),
    }
}

fn row_to_application(row: &wordless_db::Row) -> Application {
    Application {
        id: row_int(row, "id"),
        first_name: row_text(row, "first_name"),
        last_name: row_text(row, "last_name"),
        email: row_text(row, "email"),
        phone: row_text(row, "phone"),
        class_applied: row_text(row, "class_applied"),
        session: row_text(row, "session"),
        status: row_text(row, "status"),
        screening_score: row.get("screening_score").and_then(opt_i64),
        screening_notes: row_text(row, "screening_notes"),
        admission_number: row_opt_text(row, "admission_number"),
        student_id: row.get("student_id").and_then(opt_i64),
        created_at: row_text(row, "created_at"),
        updated_at: row_text(row, "updated_at"),
    }
}

fn row_to_student(row: &wordless_db::Row) -> Student {
    Student {
        id: row_int(row, "id"),
        user_id: row.get("user_id").and_then(opt_i64),
        admission_number: row_text(row, "admission_number"),
        first_name: row_text(row, "first_name"),
        last_name: row_text(row, "last_name"),
        email: row_text(row, "email"),
        phone: row_text(row, "phone"),
        class_arm_id: row.get("class_arm_id").and_then(opt_i64),
        class_arm_name: row_text(row, "class_arm_name"),
        session: row_text(row, "session"),
        status: row_text(row, "status"),
        parent_user_id: row.get("parent_user_id").and_then(opt_i64),
        parent_email: row_text(row, "parent_email"),
        parent_phone: row_text(row, "parent_phone"),
        created_at: row_text(row, "created_at"),
        updated_at: row_text(row, "updated_at"),
    }
}

fn student_name(s: &Student) -> String {
    format!("{} {}", s.first_name, s.last_name)
        .trim()
        .to_string()
}

// ---------------------------------------------------------------- class arms

pub async fn create_class_arm(
    db: &dyn Db,
    site_id: i64,
    name: &str,
    session: &str,
    class_teacher_id: Option<i64>,
) -> Result<ClassArm, WordlessError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(bad_request("Class arm name is required."));
    }
    if let Some(tid) = class_teacher_id {
        let exists = db
            .query_one(
                "SELECT ID FROM wp_users WHERE ID = ? LIMIT 1",
                &[Param::Integer(tid)],
            )
            .await?;
        if exists.is_none() {
            return Err(bad_request("Class teacher user does not exist."));
        }
    }
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_class_arms (site_id, name, session, class_teacher_id, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            Param::Text(name.to_string()),
            Param::Text(session.trim().to_string()),
            class_teacher_id.map_or(Param::Null, Param::Integer),
            Param::Text(now.clone()),
            Param::Text(now),
        ],
    )
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            conflict("A class arm with that name already exists for this session.", "duplicate_class_arm")
        } else {
            WordlessError::from(e)
        }
    })?;
    let id = meta.last_row_id.unwrap_or(0);
    get_class_arm(db, id).await?.ok_or_else(|| not_found("Class arm not found."))
}

pub async fn get_class_arm(db: &dyn Db, id: i64) -> Result<Option<ClassArm>, WordlessError> {
    let row = db
        .query_one(
            "SELECT a.*, COALESCE(u.display_name, '') AS class_teacher_name, \
             (SELECT COUNT(*) FROM wl_edu_students s WHERE s.class_arm_id = a.id AND s.status = 'active') AS student_count \
             FROM wl_edu_class_arms a LEFT JOIN wp_users u ON u.ID = a.class_teacher_id \
             WHERE a.id = ? LIMIT 1",
            &[Param::Integer(id)],
        )
        .await?;
    Ok(row.as_ref().map(row_to_class_arm))
}

pub async fn list_class_arms(
    db: &dyn Db,
    site_id: i64,
    session: &str,
) -> Result<Vec<ClassArm>, WordlessError> {
    let (sql, params): (String, Vec<Param>) = if session.is_empty() {
        (
            "SELECT a.*, COALESCE(u.display_name, '') AS class_teacher_name, \
             (SELECT COUNT(*) FROM wl_edu_students s WHERE s.class_arm_id = a.id AND s.status = 'active') AS student_count \
             FROM wl_edu_class_arms a LEFT JOIN wp_users u ON u.ID = a.class_teacher_id \
             WHERE a.site_id = ? ORDER BY a.session DESC, a.name ASC".to_string(),
            vec![Param::Integer(site_id)],
        )
    } else {
        (
            "SELECT a.*, COALESCE(u.display_name, '') AS class_teacher_name, \
             (SELECT COUNT(*) FROM wl_edu_students s WHERE s.class_arm_id = a.id AND s.status = 'active') AS student_count \
             FROM wl_edu_class_arms a LEFT JOIN wp_users u ON u.ID = a.class_teacher_id \
             WHERE a.site_id = ? AND a.session = ? ORDER BY a.name ASC".to_string(),
            vec![Param::Integer(site_id), Param::Text(session.to_string())],
        )
    };
    let rows = db.query_all(&sql, &params).await?;
    Ok(rows.iter().map(row_to_class_arm).collect())
}

pub async fn update_class_arm(
    db: &dyn Db,
    id: i64,
    name: Option<&str>,
    class_teacher_id: Option<Option<i64>>,
) -> Result<ClassArm, WordlessError> {
    let arm = get_class_arm(db, id)
        .await?
        .ok_or_else(|| not_found("Class arm not found."))?;
    let name = match name {
        Some(n) if !n.trim().is_empty() => n.trim().to_string(),
        Some(_) => return Err(bad_request("Class arm name is required.")),
        None => arm.name.clone(),
    };
    let teacher = match class_teacher_id {
        Some(t) => t,
        None => arm.class_teacher_id,
    };
    let now = now_iso();
    exec_run(
        db,
        "UPDATE wl_edu_class_arms SET name = ?, class_teacher_id = ?, updated_at = ? WHERE id = ?",
        &[
            Param::Text(name),
            teacher.map_or(Param::Null, Param::Integer),
            Param::Text(now),
            Param::Integer(id),
        ],
    )
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            conflict("A class arm with that name already exists for this session.", "duplicate_class_arm")
        } else {
            WordlessError::from(e)
        }
    })?;
    get_class_arm(db, id).await?.ok_or_else(|| not_found("Class arm not found."))
}

// ---------------------------------------------------------------- applications

pub struct NewApplication {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub class_applied: String,
    pub session: String,
}

/// Public: submit an admission application. No login required.
pub async fn submit_application(
    db: &dyn Db,
    site_id: i64,
    input: &NewApplication,
) -> Result<Application, WordlessError> {
    let first = input.first_name.trim();
    let last = input.last_name.trim();
    let email = input.email.trim();
    let class_applied = input.class_applied.trim();
    if first.is_empty() || last.is_empty() {
        return Err(bad_request("Applicant first and last names are required."));
    }
    if !email.contains('@') || email.len() < 5 {
        return Err(bad_request("A valid applicant email is required."));
    }
    if class_applied.is_empty() {
        return Err(bad_request("The class applied for is required."));
    }
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_applications (site_id, first_name, last_name, email, phone, class_applied, session, status, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, 'submitted', ?, ?)",
        &[
            Param::Integer(site_id),
            Param::Text(first.to_string()),
            Param::Text(last.to_string()),
            Param::Text(email.to_string()),
            Param::Text(input.phone.trim().to_string()),
            Param::Text(class_applied.to_string()),
            Param::Text(input.session.trim().to_string()),
            Param::Text(now.clone()),
            Param::Text(now),
        ],
    )
    .await?;
    let id = meta.last_row_id.unwrap_or(0);
    get_application(db, id).await?.ok_or_else(|| not_found("Application not found."))
}

pub async fn get_application(db: &dyn Db, id: i64) -> Result<Option<Application>, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_edu_applications WHERE id = ? LIMIT 1",
            &[Param::Integer(id)],
        )
        .await?;
    Ok(row.as_ref().map(row_to_application))
}

pub async fn list_applications(
    db: &dyn Db,
    site_id: i64,
    status: &str,
) -> Result<Vec<Application>, WordlessError> {
    let (sql, params): (String, Vec<Param>) = if status.is_empty() {
        (
            "SELECT * FROM wl_edu_applications WHERE site_id = ? ORDER BY created_at DESC".to_string(),
            vec![Param::Integer(site_id)],
        )
    } else {
        (
            "SELECT * FROM wl_edu_applications WHERE site_id = ? AND status = ? ORDER BY created_at DESC".to_string(),
            vec![Param::Integer(site_id), Param::Text(status.to_string())],
        )
    };
    let rows = db.query_all(&sql, &params).await?;
    Ok(rows.iter().map(row_to_application).collect())
}

/// Record a screening score and notes. The application must still be
/// `submitted`; screening does not admit.
pub async fn screen_application(
    db: &dyn Db,
    id: i64,
    score: i64,
    notes: &str,
) -> Result<Application, WordlessError> {
    let app = get_application(db, id)
        .await?
        .ok_or_else(|| not_found("Application not found."))?;
    if app.status != "submitted" {
        return Err(conflict(
            &format!("Only a submitted application can be screened (this one is {}).", app.status),
            "application_not_screenable",
        ));
    }
    if !(0..=100).contains(&score) {
        return Err(bad_request("Screening score must be between 0 and 100."));
    }
    let now = now_iso();
    exec_run(
        db,
        "UPDATE wl_edu_applications SET status = 'screened', screening_score = ?, screening_notes = ?, updated_at = ? WHERE id = ?",
        &[
            Param::Integer(score),
            Param::Text(notes.trim().to_string()),
            Param::Text(now),
            Param::Integer(id),
        ],
    )
    .await?;
    get_application(db, id).await?.ok_or_else(|| not_found("Application not found."))
}

pub async fn reject_application(db: &dyn Db, id: i64) -> Result<Application, WordlessError> {
    let app = get_application(db, id)
        .await?
        .ok_or_else(|| not_found("Application not found."))?;
    if app.status == "admitted" {
        return Err(conflict("An admitted application cannot be rejected.", "application_admitted"));
    }
    if app.status == "rejected" {
        return Ok(app);
    }
    let now = now_iso();
    exec_run(
        db,
        "UPDATE wl_edu_applications SET status = 'rejected', updated_at = ? WHERE id = ?",
        &[Param::Text(now), Param::Integer(id)],
    )
    .await?;
    get_application(db, id).await?.ok_or_else(|| not_found("Application not found."))
}

fn admission_number_for(session: &str, seq: i64) -> String {
    let sess = session.trim().replace(['/', ' '], "-");
    if sess.is_empty() {
        format!("ADM-{seq:04}")
    } else {
        format!("ADM-{sess}-{seq:04}")
    }
}

/// Admit an application: mints the admission number, creates the
/// student record in the chosen class arm, and marks the
/// application admitted. The route layer sends the admission
/// letter (Mail kernel) from the returned student.
pub async fn admit_application(
    db: &dyn Db,
    site_id: i64,
    id: i64,
    class_arm_id: i64,
    user_id: Option<i64>,
) -> Result<(Application, Student), WordlessError> {
    let app = get_application(db, id)
        .await?
        .ok_or_else(|| not_found("Application not found."))?;
    if app.status == "admitted" {
        let student_id = app.student_id.ok_or_else(|| {
            WordlessError::new("internal_error", 500, "Admitted application has no student.")
        })?;
        let student = get_student(db, student_id)
            .await?
            .ok_or_else(|| not_found("Student not found."))?;
        return Ok((app, student));
    }
    if app.status == "rejected" || app.status == "withdrawn" {
        return Err(conflict(
            &format!("A {} application cannot be admitted.", app.status),
            "application_not_admittable",
        ));
    }
    let arm = get_class_arm(db, class_arm_id)
        .await?
        .ok_or_else(|| not_found("Class arm not found."))?;
    if let Some(uid) = user_id {
        let exists = db
            .query_one(
                "SELECT ID FROM wp_users WHERE ID = ? LIMIT 1",
                &[Param::Integer(uid)],
            )
            .await?;
        if exists.is_none() {
            return Err(bad_request("Student user does not exist."));
        }
        let taken = db
            .query_one(
                "SELECT id FROM wl_edu_students WHERE user_id = ? LIMIT 1",
                &[Param::Integer(uid)],
            )
            .await?;
        if taken.is_some() {
            return Err(conflict("That user already has a student record.", "student_user_taken"));
        }
    }
    // Sequence: admitted students for this session + 1. The
    // admission_number UNIQUE constraint is the backstop.
    let seq_row = db
        .query_one(
            "SELECT COUNT(*) AS c FROM wl_edu_students WHERE site_id = ? AND session = ?",
            &[Param::Integer(site_id), Param::Text(app.session.clone())],
        )
        .await?;
    let seq = seq_row.map(|r| row_int(&r, "c")).unwrap_or(0) + 1;
    let admission_number = admission_number_for(&app.session, seq);
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_students (site_id, user_id, admission_number, first_name, last_name, email, phone, class_arm_id, session, status, parent_email, parent_phone, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'active', '', '', ?, ?)",
        &[
            Param::Integer(site_id),
            user_id.map_or(Param::Null, Param::Integer),
            Param::Text(admission_number.clone()),
            Param::Text(app.first_name.clone()),
            Param::Text(app.last_name.clone()),
            Param::Text(app.email.clone()),
            Param::Text(app.phone.clone()),
            Param::Integer(class_arm_id),
            Param::Text(app.session.clone()),
            Param::Text(now.clone()),
            Param::Text(now.clone()),
        ],
    )
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            conflict("Admission number collision — try again.", "admission_number_taken")
        } else {
            WordlessError::from(e)
        }
    })?;
    let student_id = meta.last_row_id.unwrap_or(0);
    exec_run(
        db,
        "UPDATE wl_edu_applications SET status = 'admitted', admission_number = ?, student_id = ?, updated_at = ? WHERE id = ?",
        &[
            Param::Text(admission_number),
            Param::Integer(student_id),
            Param::Text(now),
            Param::Integer(id),
        ],
    )
    .await?;
    let _ = arm;
    let app = get_application(db, id).await?.ok_or_else(|| not_found("Application not found."))?;
    let student = get_student(db, student_id).await?.ok_or_else(|| not_found("Student not found."))?;
    Ok((app, student))
}

// ---------------------------------------------------------------- students

pub async fn get_student(db: &dyn Db, id: i64) -> Result<Option<Student>, WordlessError> {
    let row = db
        .query_one(
            "SELECT s.*, COALESCE(a.name, '') AS class_arm_name FROM wl_edu_students s \
             LEFT JOIN wl_edu_class_arms a ON a.id = s.class_arm_id WHERE s.id = ? LIMIT 1",
            &[Param::Integer(id)],
        )
        .await?;
    Ok(row.as_ref().map(row_to_student))
}

pub async fn get_student_by_admission_number(
    db: &dyn Db,
    admission_number: &str,
) -> Result<Option<Student>, WordlessError> {
    let row = db
        .query_one(
            "SELECT s.*, COALESCE(a.name, '') AS class_arm_name FROM wl_edu_students s \
             LEFT JOIN wl_edu_class_arms a ON a.id = s.class_arm_id WHERE s.admission_number = ? LIMIT 1",
            &[Param::Text(admission_number.trim().to_string())],
        )
        .await?;
    Ok(row.as_ref().map(row_to_student))
}

pub async fn get_student_by_user(db: &dyn Db, user_id: i64) -> Result<Option<Student>, WordlessError> {
    let row = db
        .query_one(
            "SELECT s.*, COALESCE(a.name, '') AS class_arm_name FROM wl_edu_students s \
             LEFT JOIN wl_edu_class_arms a ON a.id = s.class_arm_id WHERE s.user_id = ? LIMIT 1",
            &[Param::Integer(user_id)],
        )
        .await?;
    Ok(row.as_ref().map(row_to_student))
}

pub async fn list_students(
    db: &dyn Db,
    site_id: i64,
    class_arm_id: Option<i64>,
    status: &str,
) -> Result<Vec<Student>, WordlessError> {
    let mut sql = "SELECT s.*, COALESCE(a.name, '') AS class_arm_name FROM wl_edu_students s \
         LEFT JOIN wl_edu_class_arms a ON a.id = s.class_arm_id WHERE s.site_id = ?"
        .to_string();
    let mut params = vec![Param::Integer(site_id)];
    if let Some(arm) = class_arm_id {
        sql.push_str(" AND s.class_arm_id = ?");
        params.push(Param::Integer(arm));
    }
    if !status.is_empty() {
        sql.push_str(" AND s.status = ?");
        params.push(Param::Text(status.to_string()));
    }
    sql.push_str(" ORDER BY s.last_name ASC, s.first_name ASC");
    let rows = db.query_all(&sql, &params).await?;
    Ok(rows.iter().map(row_to_student).collect())
}

pub struct NewStudent {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub class_arm_id: Option<i64>,
    pub session: String,
    pub user_id: Option<i64>,
    pub parent_email: String,
    pub parent_phone: String,
}

/// Create a student record directly (no application). The admission
/// number is supplied by the school when given, else minted.
pub async fn create_student(
    db: &dyn Db,
    site_id: i64,
    input: &NewStudent,
    admission_number: Option<&str>,
) -> Result<Student, WordlessError> {
    let first = input.first_name.trim();
    let last = input.last_name.trim();
    if first.is_empty() || last.is_empty() {
        return Err(bad_request("Student first and last names are required."));
    }
    if !input.email.trim().contains('@') {
        return Err(bad_request("A valid student email is required."));
    }
    if let Some(arm) = input.class_arm_id {
        if get_class_arm(db, arm).await?.is_none() {
            return Err(not_found("Class arm not found."));
        }
    }
    let number = match admission_number {
        Some(n) if !n.trim().is_empty() => n.trim().to_string(),
        _ => {
            let seq_row = db
                .query_one(
                    "SELECT COUNT(*) AS c FROM wl_edu_students WHERE site_id = ? AND session = ?",
                    &[Param::Integer(site_id), Param::Text(input.session.trim().to_string())],
                )
                .await?;
            let seq = seq_row.map(|r| row_int(&r, "c")).unwrap_or(0) + 1;
            admission_number_for(&input.session, seq)
        }
    };
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_students (site_id, user_id, admission_number, first_name, last_name, email, phone, class_arm_id, session, status, parent_email, parent_phone, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'active', ?, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            input.user_id.map_or(Param::Null, Param::Integer),
            Param::Text(number),
            Param::Text(first.to_string()),
            Param::Text(last.to_string()),
            Param::Text(input.email.trim().to_string()),
            Param::Text(input.phone.trim().to_string()),
            input.class_arm_id.map_or(Param::Null, Param::Integer),
            Param::Text(input.session.trim().to_string()),
            Param::Text(input.parent_email.trim().to_string()),
            Param::Text(input.parent_phone.trim().to_string()),
            Param::Text(now.clone()),
            Param::Text(now),
        ],
    )
    .await
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            conflict("That admission number is already in use.", "admission_number_taken")
        } else {
            WordlessError::from(e)
        }
    })?;
    let id = meta.last_row_id.unwrap_or(0);
    get_student(db, id).await?.ok_or_else(|| not_found("Student not found."))
}

/// Update a student's contact / parent details (not their arm —
/// use promotion for that).
pub async fn update_student(
    db: &dyn Db,
    id: i64,
    phone: Option<&str>,
    parent_email: Option<&str>,
    parent_phone: Option<&str>,
    status: Option<&str>,
) -> Result<Student, WordlessError> {
    let student = get_student(db, id)
        .await?
        .ok_or_else(|| not_found("Student not found."))?;
    if let Some(s) = status {
        if !["active", "graduated", "withdrawn"].contains(&s) {
            return Err(bad_request("Status must be active, graduated or withdrawn."));
        }
    }
    let phone = phone.map(|p| p.trim().to_string()).unwrap_or(student.phone);
    let parent_email = parent_email
        .map(|p| p.trim().to_string())
        .unwrap_or(student.parent_email);
    let parent_phone = parent_phone
        .map(|p| p.trim().to_string())
        .unwrap_or(student.parent_phone);
    let status = status.unwrap_or(&student.status).to_string();
    let now = now_iso();
    exec_run(
        db,
        "UPDATE wl_edu_students SET phone = ?, parent_email = ?, parent_phone = ?, status = ?, updated_at = ? WHERE id = ?",
        &[
            Param::Text(phone),
            Param::Text(parent_email),
            Param::Text(parent_phone),
            Param::Text(status),
            Param::Text(now),
            Param::Integer(id),
        ],
    )
    .await?;
    get_student(db, id).await?.ok_or_else(|| not_found("Student not found."))
}

/// Promote a student to another class arm (and session). Refuses a
/// move to the arm the student is already in.
pub async fn promote_student(
    db: &dyn Db,
    id: i64,
    class_arm_id: i64,
    session: &str,
) -> Result<Student, WordlessError> {
    let student = get_student(db, id)
        .await?
        .ok_or_else(|| not_found("Student not found."))?;
    if student.class_arm_id == Some(class_arm_id) && student.session == session {
        return Err(conflict(
            "The student is already in that class arm for that session.",
            "already_in_class_arm",
        ));
    }
    if get_class_arm(db, class_arm_id).await?.is_none() {
        return Err(not_found("Class arm not found."));
    }
    let now = now_iso();
    exec_run(
        db,
        "UPDATE wl_edu_students SET class_arm_id = ?, session = ?, updated_at = ? WHERE id = ?",
        &[
            Param::Integer(class_arm_id),
            Param::Text(session.trim().to_string()),
            Param::Text(now),
            Param::Integer(id),
        ],
    )
    .await?;
    get_student(db, id).await?.ok_or_else(|| not_found("Student not found."))
}

/// Full name for mail and receipts.
pub fn student_display_name(student: &Student) -> String {
    student_name(student)
}
