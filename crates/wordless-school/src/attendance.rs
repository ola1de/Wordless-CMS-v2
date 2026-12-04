//! Attendance registers (P3 Edu).
//!
//! Rules:
//! - One row per student, class arm and day (UNIQUE) — marking a
//!   register twice for the same day updates it, it never doubles.
//! - Only students of the class arm can be marked on its register.
//! - Dates are `YYYY-MM-DD` and must be real calendar dates.
//! - The summary counts only days the student was actually marked;
//!   unmarked days are not absences.

use wordless_db::row::{row_int, row_text};
use wordless_db::{exec_run, Db, Param};
use wordless_kernel::error::{bad_request, not_found, WordlessError};
use wordless_kernel::time::now_iso;

use crate::admissions::get_student;
use crate::grading::round2;
use crate::types::{AttendanceEntry, AttendanceSummary};

/// A real calendar date (`YYYY-MM-DD`)? No date crate is pulled in
/// for this; the check is civil-date arithmetic on the parts.
pub fn valid_date(date: &str) -> bool {
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return false;
    }
    let (y, m, d) = (
        parts[0].parse::<i64>().unwrap_or(0),
        parts[1].parse::<i64>().unwrap_or(0),
        parts[2].parse::<i64>().unwrap_or(0),
    );
    if !(1..=12).contains(&m) || d < 1 {
        return false;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    d <= days[(m - 1) as usize]
}

pub fn valid_attendance_status(status: &str) -> bool {
    matches!(status, "present" | "absent" | "late" | "excused")
}

/// Mark (or re-mark) one student's attendance for one day.
pub async fn mark_attendance(
    db: &dyn Db,
    site_id: i64,
    class_arm_id: i64,
    student_id: i64,
    date: &str,
    status: &str,
    marked_by: i64,
) -> Result<AttendanceEntry, WordlessError> {
    if !valid_date(date) {
        return Err(bad_request("Date must be a real calendar date (YYYY-MM-DD)."));
    }
    if !valid_attendance_status(status) {
        return Err(bad_request("Status must be present, absent, late or excused."));
    }
    let student = get_student(db, student_id)
        .await?
        .ok_or_else(|| not_found("Student not found."))?;
    if student.class_arm_id != Some(class_arm_id) {
        return Err(bad_request("That student is not in this class arm."));
    }
    if student.status != "active" {
        return Err(bad_request("Only active students can be marked present."));
    }
    let now = now_iso();
    exec_run(
        db,
        "INSERT INTO wl_edu_attendance (site_id, class_arm_id, student_id, date, status, marked_by, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT(class_arm_id, student_id, date) DO UPDATE SET status = excluded.status, marked_by = excluded.marked_by",
        &[
            Param::Integer(site_id),
            Param::Integer(class_arm_id),
            Param::Integer(student_id),
            Param::Text(date.to_string()),
            Param::Text(status.to_string()),
            Param::Integer(marked_by),
            Param::Text(now),
        ],
    )
    .await?;
    let row = db
        .query_one(
            "SELECT a.student_id, a.date, a.status, a.marked_by, \
             COALESCE(s.first_name || ' ' || s.last_name, '') AS student_name, s.admission_number \
             FROM wl_edu_attendance a JOIN wl_edu_students s ON s.id = a.student_id \
             WHERE a.class_arm_id = ? AND a.student_id = ? AND a.date = ? LIMIT 1",
            &[Param::Integer(class_arm_id), Param::Integer(student_id), Param::Text(date.to_string())],
        )
        .await?;
    row.as_ref()
        .map(|r| AttendanceEntry {
            student_id: row_int(r, "student_id"),
            student_name: row_text(r, "student_name"),
            admission_number: row_text(r, "admission_number"),
            date: row_text(r, "date"),
            status: row_text(r, "status"),
            marked_by: row_int(r, "marked_by"),
        })
        .ok_or_else(|| not_found("Attendance row not found."))
}

/// The register for one class arm on one day: every active student
/// in the arm, with their mark for the day (or "" when unmarked).
pub async fn register_for_day(
    db: &dyn Db,
    class_arm_id: i64,
    date: &str,
) -> Result<Vec<AttendanceEntry>, WordlessError> {
    if !valid_date(date) {
        return Err(bad_request("Date must be a real calendar date (YYYY-MM-DD)."));
    }
    let rows = db
        .query_all(
            "SELECT s.id AS student_id, COALESCE(s.first_name || ' ' || s.last_name, '') AS student_name, \
             s.admission_number, ? AS date, COALESCE(a.status, '') AS status, COALESCE(a.marked_by, 0) AS marked_by \
             FROM wl_edu_students s LEFT JOIN wl_edu_attendance a \
               ON a.student_id = s.id AND a.class_arm_id = ? AND a.date = ? \
             WHERE s.class_arm_id = ? AND s.status = 'active' ORDER BY s.last_name ASC, s.first_name ASC",
            &[
                Param::Text(date.to_string()),
                Param::Integer(class_arm_id),
                Param::Text(date.to_string()),
                Param::Integer(class_arm_id),
            ],
        )
        .await?;
    Ok(rows
        .iter()
        .map(|r| AttendanceEntry {
            student_id: row_int(r, "student_id"),
            student_name: row_text(r, "student_name"),
            admission_number: row_text(r, "admission_number"),
            date: row_text(r, "date"),
            status: row_text(r, "status"),
            marked_by: row_int(r, "marked_by"),
        })
        .collect())
}

/// Summary for one student over an optional date range.
pub async fn student_attendance_summary(
    db: &dyn Db,
    student_id: i64,
    from: &str,
    to: &str,
) -> Result<AttendanceSummary, WordlessError> {
    if get_student(db, student_id).await?.is_none() {
        return Err(not_found("Student not found."));
    }
    let mut sql = "SELECT status, COUNT(*) AS c FROM wl_edu_attendance WHERE student_id = ?".to_string();
    let mut params = vec![Param::Integer(student_id)];
    if valid_date(from) {
        sql.push_str(" AND date >= ?");
        params.push(Param::Text(from.to_string()));
    }
    if valid_date(to) {
        sql.push_str(" AND date <= ?");
        params.push(Param::Text(to.to_string()));
    }
    sql.push_str(" GROUP BY status");
    let rows = db.query_all(&sql, &params).await?;
    let mut summary = AttendanceSummary {
        student_id,
        present: 0,
        absent: 0,
        late: 0,
        excused: 0,
        total: 0,
        attendance_percent: 0.0,
    };
    for r in &rows {
        let c = row_int(r, "c");
        match row_text(r, "status").as_str() {
            "present" => summary.present = c,
            "absent" => summary.absent = c,
            "late" => summary.late = c,
            "excused" => summary.excused = c,
            _ => {}
        }
    }
    summary.total = summary.present + summary.absent + summary.late + summary.excused;
    // Present + late count as attended; excused days are not
    // absences either, so they count as attended too.
    if summary.total > 0 {
        summary.attendance_percent = round2(
            (summary.present + summary.late + summary.excused) as f64 / summary.total as f64 * 100.0,
        );
    }
    Ok(summary)
}
