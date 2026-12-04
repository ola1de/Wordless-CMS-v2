//! Academics (P3 Edu): subjects, schemes of work, timetables,
//! assignments and lesson notes.
//!
//! Rules:
//! - Managing academics needs `edit_posts` (route guard); the
//!   teacher who writes a lesson note is recorded from the actor.
//! - A timetable cell is unique per class arm, day and period —
//!   setting a cell replaces whatever was there (upsert).
//! - Assignments need at least one of course / subject / class
//!   arm, so a student can always tell what an assignment is for.

use wordless_db::row::{row_int, row_text};
use wordless_db::{exec_run, Db, Param};
use wordless_kernel::error::{bad_request, not_found, WordlessError};
use wordless_kernel::time::now_iso;

use crate::admissions::get_class_arm;
use crate::types::{Assignment, LessonNote, SchemeItem, Subject, TimetableEntry};

fn row_to_subject(row: &wordless_db::Row) -> Subject {
    Subject {
        id: row_int(row, "id"),
        name: row_text(row, "name"),
        code: row_text(row, "code"),
        class_arm_id: row.get("class_arm_id").and_then(|v| v.as_i64()),
        created_at: row_text(row, "created_at"),
    }
}

fn row_to_scheme(row: &wordless_db::Row) -> SchemeItem {
    SchemeItem {
        id: row_int(row, "id"),
        subject_id: row_int(row, "subject_id"),
        term: row_text(row, "term"),
        week: row_int(row, "week"),
        topic: row_text(row, "topic"),
        created_at: row_text(row, "created_at"),
    }
}

fn row_to_timetable(row: &wordless_db::Row) -> TimetableEntry {
    TimetableEntry {
        id: row_int(row, "id"),
        class_arm_id: row_int(row, "class_arm_id"),
        day_of_week: row_int(row, "day_of_week"),
        period: row_int(row, "period"),
        subject_id: row_int(row, "subject_id"),
        subject_name: row_text(row, "subject_name"),
        teacher_id: row.get("teacher_id").and_then(|v| v.as_i64()),
        teacher_name: row_text(row, "teacher_name"),
        start_time: row_text(row, "start_time"),
        end_time: row_text(row, "end_time"),
    }
}

fn row_to_assignment(row: &wordless_db::Row) -> Assignment {
    Assignment {
        id: row_int(row, "id"),
        course_id: row.get("course_id").and_then(|v| v.as_i64()),
        subject_id: row.get("subject_id").and_then(|v| v.as_i64()),
        class_arm_id: row.get("class_arm_id").and_then(|v| v.as_i64()),
        title: row_text(row, "title"),
        instructions: row_text(row, "instructions"),
        due_at: row.get("due_at").and_then(|v| v.as_str().map(|s| s.to_string())),
        created_by: row_int(row, "created_by"),
        created_at: row_text(row, "created_at"),
    }
}

fn row_to_lesson_note(row: &wordless_db::Row) -> LessonNote {
    LessonNote {
        id: row_int(row, "id"),
        subject_id: row_int(row, "subject_id"),
        class_arm_id: row.get("class_arm_id").and_then(|v| v.as_i64()),
        title: row_text(row, "title"),
        content: row_text(row, "content"),
        teacher_id: row_int(row, "teacher_id"),
        teacher_name: row_text(row, "teacher_name"),
        created_at: row_text(row, "created_at"),
        updated_at: row_text(row, "updated_at"),
    }
}

// ---------------------------------------------------------------- subjects

pub async fn create_subject(
    db: &dyn Db,
    site_id: i64,
    name: &str,
    code: &str,
    class_arm_id: Option<i64>,
) -> Result<Subject, WordlessError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(bad_request("Subject name is required."));
    }
    if let Some(arm) = class_arm_id {
        if get_class_arm(db, arm).await?.is_none() {
            return Err(not_found("Class arm not found."));
        }
    }
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_subjects (site_id, name, code, class_arm_id, created_at) VALUES (?, ?, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            Param::Text(name.to_string()),
            Param::Text(code.trim().to_string()),
            class_arm_id.map_or(Param::Null, Param::Integer),
            Param::Text(now),
        ],
    )
    .await?;
    let id = meta.last_row_id.unwrap_or(0);
    get_subject(db, id).await?.ok_or_else(|| not_found("Subject not found."))
}

pub async fn get_subject(db: &dyn Db, id: i64) -> Result<Option<Subject>, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_edu_subjects WHERE id = ? LIMIT 1",
            &[Param::Integer(id)],
        )
        .await?;
    Ok(row.as_ref().map(row_to_subject))
}

pub async fn list_subjects(
    db: &dyn Db,
    site_id: i64,
    class_arm_id: Option<i64>,
) -> Result<Vec<Subject>, WordlessError> {
    let (sql, params): (String, Vec<Param>) = match class_arm_id {
        Some(arm) => (
            "SELECT * FROM wl_edu_subjects WHERE site_id = ? AND (class_arm_id IS NULL OR class_arm_id = ?) ORDER BY name ASC".to_string(),
            vec![Param::Integer(site_id), Param::Integer(arm)],
        ),
        None => (
            "SELECT * FROM wl_edu_subjects WHERE site_id = ? ORDER BY name ASC".to_string(),
            vec![Param::Integer(site_id)],
        ),
    };
    let rows = db.query_all(&sql, &params).await?;
    Ok(rows.iter().map(row_to_subject).collect())
}

// ---------------------------------------------------------------- schemes

pub async fn add_scheme_item(
    db: &dyn Db,
    site_id: i64,
    subject_id: i64,
    term: &str,
    week: i64,
    topic: &str,
) -> Result<SchemeItem, WordlessError> {
    if get_subject(db, subject_id).await?.is_none() {
        return Err(not_found("Subject not found."));
    }
    if !(1..=14).contains(&week) {
        return Err(bad_request("Week must be between 1 and 14."));
    }
    let topic = topic.trim();
    if topic.is_empty() {
        return Err(bad_request("Scheme topic is required."));
    }
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_schemes (site_id, subject_id, term, week, topic, created_at) VALUES (?, ?, ?, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            Param::Integer(subject_id),
            Param::Text(term.trim().to_string()),
            Param::Integer(week),
            Param::Text(topic.to_string()),
            Param::Text(now),
        ],
    )
    .await?;
    let id = meta.last_row_id.unwrap_or(0);
    let row = db
        .query_one(
            "SELECT * FROM wl_edu_schemes WHERE id = ? LIMIT 1",
            &[Param::Integer(id)],
        )
        .await?;
    row.as_ref().map(row_to_scheme).ok_or_else(|| not_found("Scheme item not found."))
}

pub async fn list_scheme(
    db: &dyn Db,
    subject_id: i64,
    term: &str,
) -> Result<Vec<SchemeItem>, WordlessError> {
    let (sql, params): (String, Vec<Param>) = if term.is_empty() {
        (
            "SELECT * FROM wl_edu_schemes WHERE subject_id = ? ORDER BY term ASC, week ASC".to_string(),
            vec![Param::Integer(subject_id)],
        )
    } else {
        (
            "SELECT * FROM wl_edu_schemes WHERE subject_id = ? AND term = ? ORDER BY week ASC".to_string(),
            vec![Param::Integer(subject_id), Param::Text(term.to_string())],
        )
    };
    let rows = db.query_all(&sql, &params).await?;
    Ok(rows.iter().map(row_to_scheme).collect())
}

// ---------------------------------------------------------------- timetable

pub struct TimetableCell {
    pub day_of_week: i64,
    pub period: i64,
    pub subject_id: i64,
    pub teacher_id: Option<i64>,
    pub start_time: String,
    pub end_time: String,
}

/// Set (upsert) one timetable cell. One cell per class arm, day
/// and period — setting a cell replaces what was there.
pub async fn set_timetable_cell(
    db: &dyn Db,
    site_id: i64,
    class_arm_id: i64,
    cell: &TimetableCell,
) -> Result<TimetableEntry, WordlessError> {
    if get_class_arm(db, class_arm_id).await?.is_none() {
        return Err(not_found("Class arm not found."));
    }
    if get_subject(db, cell.subject_id).await?.is_none() {
        return Err(not_found("Subject not found."));
    }
    if !(1..=7).contains(&cell.day_of_week) {
        return Err(bad_request("dayOfWeek must be 1 (Monday) to 7 (Sunday)."));
    }
    if cell.period < 1 {
        return Err(bad_request("Period must be 1 or more."));
    }
    exec_run(
        db,
        "INSERT INTO wl_edu_timetables (site_id, class_arm_id, day_of_week, period, subject_id, teacher_id, start_time, end_time) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT(class_arm_id, day_of_week, period) DO UPDATE SET subject_id = excluded.subject_id, teacher_id = excluded.teacher_id, start_time = excluded.start_time, end_time = excluded.end_time",
        &[
            Param::Integer(site_id),
            Param::Integer(class_arm_id),
            Param::Integer(cell.day_of_week),
            Param::Integer(cell.period),
            Param::Integer(cell.subject_id),
            cell.teacher_id.map_or(Param::Null, Param::Integer),
            Param::Text(cell.start_time.clone()),
            Param::Text(cell.end_time.clone()),
        ],
    )
    .await?;
    let row = db
        .query_one(
            "SELECT t.*, COALESCE(s.name, '') AS subject_name, COALESCE(u.display_name, '') AS teacher_name \
             FROM wl_edu_timetables t LEFT JOIN wl_edu_subjects s ON s.id = t.subject_id \
             LEFT JOIN wp_users u ON u.ID = t.teacher_id \
             WHERE t.class_arm_id = ? AND t.day_of_week = ? AND t.period = ? LIMIT 1",
            &[Param::Integer(class_arm_id), Param::Integer(cell.day_of_week), Param::Integer(cell.period)],
        )
        .await?;
    row.as_ref().map(row_to_timetable).ok_or_else(|| not_found("Timetable cell not found."))
}

pub async fn list_timetable(
    db: &dyn Db,
    class_arm_id: i64,
) -> Result<Vec<TimetableEntry>, WordlessError> {
    let rows = db
        .query_all(
            "SELECT t.*, COALESCE(s.name, '') AS subject_name, COALESCE(u.display_name, '') AS teacher_name \
             FROM wl_edu_timetables t LEFT JOIN wl_edu_subjects s ON s.id = t.subject_id \
             LEFT JOIN wp_users u ON u.ID = t.teacher_id \
             WHERE t.class_arm_id = ? ORDER BY t.day_of_week ASC, t.period ASC",
            &[Param::Integer(class_arm_id)],
        )
        .await?;
    Ok(rows.iter().map(row_to_timetable).collect())
}

// ---------------------------------------------------------------- assignments

pub struct NewAssignment {
    pub course_id: Option<i64>,
    pub subject_id: Option<i64>,
    pub class_arm_id: Option<i64>,
    pub title: String,
    pub instructions: String,
    pub due_at: Option<String>,
}

pub async fn create_assignment(
    db: &dyn Db,
    site_id: i64,
    created_by: i64,
    input: &NewAssignment,
) -> Result<Assignment, WordlessError> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(bad_request("Assignment title is required."));
    }
    if input.course_id.is_none() && input.subject_id.is_none() && input.class_arm_id.is_none() {
        return Err(bad_request(
            "An assignment needs a course, a subject or a class arm.",
        ));
    }
    if let Some(arm) = input.class_arm_id {
        if get_class_arm(db, arm).await?.is_none() {
            return Err(not_found("Class arm not found."));
        }
    }
    if let Some(subject) = input.subject_id {
        if get_subject(db, subject).await?.is_none() {
            return Err(not_found("Subject not found."));
        }
    }
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_assignments (site_id, course_id, subject_id, class_arm_id, title, instructions, due_at, created_by, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            input.course_id.map_or(Param::Null, Param::Integer),
            input.subject_id.map_or(Param::Null, Param::Integer),
            input.class_arm_id.map_or(Param::Null, Param::Integer),
            Param::Text(title.to_string()),
            Param::Text(input.instructions.trim().to_string()),
            input.due_at.clone().map_or(Param::Null, Param::Text),
            Param::Integer(created_by),
            Param::Text(now),
        ],
    )
    .await?;
    let id = meta.last_row_id.unwrap_or(0);
    let row = db
        .query_one(
            "SELECT * FROM wl_edu_assignments WHERE id = ? LIMIT 1",
            &[Param::Integer(id)],
        )
        .await?;
    row.as_ref().map(row_to_assignment).ok_or_else(|| not_found("Assignment not found."))
}

pub async fn list_assignments(
    db: &dyn Db,
    site_id: i64,
    class_arm_id: Option<i64>,
    course_id: Option<i64>,
) -> Result<Vec<Assignment>, WordlessError> {
    let mut sql =
        "SELECT * FROM wl_edu_assignments WHERE site_id = ?".to_string();
    let mut params = vec![Param::Integer(site_id)];
    if let Some(arm) = class_arm_id {
        sql.push_str(" AND class_arm_id = ?");
        params.push(Param::Integer(arm));
    }
    if let Some(course) = course_id {
        sql.push_str(" AND course_id = ?");
        params.push(Param::Integer(course));
    }
    sql.push_str(" ORDER BY due_at ASC, created_at DESC");
    let rows = db.query_all(&sql, &params).await?;
    Ok(rows.iter().map(row_to_assignment).collect())
}

pub async fn get_assignment(db: &dyn Db, id: i64) -> Result<Option<Assignment>, WordlessError> {
    let row = db
        .query_one(
            "SELECT * FROM wl_edu_assignments WHERE id = ? LIMIT 1",
            &[Param::Integer(id)],
        )
        .await?;
    Ok(row.as_ref().map(row_to_assignment))
}

// ---------------------------------------------------------------- lesson notes

pub async fn create_lesson_note(
    db: &dyn Db,
    site_id: i64,
    teacher_id: i64,
    subject_id: i64,
    class_arm_id: Option<i64>,
    title: &str,
    content: &str,
) -> Result<LessonNote, WordlessError> {
    if get_subject(db, subject_id).await?.is_none() {
        return Err(not_found("Subject not found."));
    }
    let title = title.trim();
    if title.is_empty() {
        return Err(bad_request("Lesson note title is required."));
    }
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_lesson_notes (site_id, subject_id, class_arm_id, title, content, teacher_id, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            Param::Integer(subject_id),
            class_arm_id.map_or(Param::Null, Param::Integer),
            Param::Text(title.to_string()),
            Param::Text(content.to_string()),
            Param::Integer(teacher_id),
            Param::Text(now.clone()),
            Param::Text(now),
        ],
    )
    .await?;
    let id = meta.last_row_id.unwrap_or(0);
    get_lesson_note(db, id).await?.ok_or_else(|| not_found("Lesson note not found."))
}

pub async fn get_lesson_note(db: &dyn Db, id: i64) -> Result<Option<LessonNote>, WordlessError> {
    let row = db
        .query_one(
            "SELECT n.*, COALESCE(u.display_name, '') AS teacher_name FROM wl_edu_lesson_notes n \
             LEFT JOIN wp_users u ON u.ID = n.teacher_id WHERE n.id = ? LIMIT 1",
            &[Param::Integer(id)],
        )
        .await?;
    Ok(row.as_ref().map(row_to_lesson_note))
}

pub async fn list_lesson_notes(
    db: &dyn Db,
    site_id: i64,
    subject_id: Option<i64>,
) -> Result<Vec<LessonNote>, WordlessError> {
    let (sql, params): (String, Vec<Param>) = match subject_id {
        Some(s) => (
            "SELECT n.*, COALESCE(u.display_name, '') AS teacher_name FROM wl_edu_lesson_notes n \
             LEFT JOIN wp_users u ON u.ID = n.teacher_id WHERE n.site_id = ? AND n.subject_id = ? ORDER BY n.created_at DESC".to_string(),
            vec![Param::Integer(site_id), Param::Integer(s)],
        ),
        None => (
            "SELECT n.*, COALESCE(u.display_name, '') AS teacher_name FROM wl_edu_lesson_notes n \
             LEFT JOIN wp_users u ON u.ID = n.teacher_id WHERE n.site_id = ? ORDER BY n.created_at DESC".to_string(),
            vec![Param::Integer(site_id)],
        ),
    };
    let rows = db.query_all(&sql, &params).await?;
    Ok(rows.iter().map(row_to_lesson_note).collect())
}
