//! Results portal (P3 Edu): broadsheets, report cards, the
//! parent result checker (PIN), and past-question practice mode.
//!
//! Rules:
//! - A broadsheet groups by the exam's term/session (P3 columns
//!   on `wl_exams`): one row per student per exam in the class
//!   arm, with a NULL result where the student has no graded
//!   result yet. A missing result is shown as "not graded", never
//!   as zero.
//! - A report card is computed from graded `wl_results` only; the
//!   `wl_edu_report_cards` row is the publish flag. An unpublished
//!   card is visible to staff only — the PIN checker and the
//!   student view refuse it (404, not 403, so existence is not
//!   leaked to a wrong PIN).
//! - Result PINs: the plain PIN is returned once, at creation;
//!   only its SHA-256 hash is stored. A PIN is bound to one
//!   student, term and session, has a use limit (default 5) and an
//!   optional expiry. Checking a result consumes one use.
//! - Wrong-PIN rate limit (integration pass): 5 wrong PINs per card
//!   (site + admission number + term + session), then a 15-minute
//!   lockout, stored in `wl_edu_pin_attempts` (migration 0029). A
//!   locked card answers the same 404 as a wrong PIN or an
//!   unpublished card, so the lockout leaks nothing; a correct PIN
//!   clears the count.
//! - Practice mode is stateless: a shuffled set of bank questions
//!   WITHOUT answer keys, then instant per-question feedback once
//!   the student answers. Practice never creates an attempt or a
//!   result and never touches attempt limits.

use sha2::{Digest, Sha256};
use wordless_db::row::{row_int, row_opt_text, row_text};
use wordless_db::{exec_run, Db, Param};
use wordless_kernel::error::{bad_request, conflict, forbidden, not_found, WordlessError};
use wordless_kernel::time::{iso_from_ms, ms_from_iso, now_iso};

use crate::admissions::{get_class_arm, get_student, get_student_by_admission_number};
use crate::grading::{grade_objective, percent, round2, shuffle_order};
use crate::questions::{get_question, list_questions, to_student};
use crate::types::{
    BroadsheetRow, PracticeCheckItem, PracticeCheckResult, PracticeSet, ReportCard,
    ReportCardEntry, ResultPinIssue,
};

fn sha256_hex(input: &str) -> String {
    let hash = Sha256::digest(input.as_bytes());
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// Who may see a student's results: a site admin, the student
/// themselves (by user id), or a linked parent.
pub async fn can_view_student_results(
    db: &dyn Db,
    viewer: Option<i64>,
    student_id: i64,
    is_admin: bool,
) -> Result<bool, WordlessError> {
    if is_admin {
        return Ok(true);
    }
    let Some(viewer) = viewer else {
        return Ok(false);
    };
    let student = get_student(db, student_id).await?;
    let Some(student) = student else {
        return Ok(false);
    };
    if student.user_id == Some(viewer) {
        return Ok(true);
    }
    let link = db
        .query_one(
            "SELECT id FROM wl_edu_parent_links WHERE parent_user_id = ? AND student_id = ? LIMIT 1",
            &[Param::Integer(viewer), Param::Integer(student_id)],
        )
        .await?;
    Ok(link.is_some())
}

pub fn require_can_view_student_results(
    allowed: bool,
) -> Result<(), WordlessError> {
    if allowed {
        Ok(())
    } else {
        Err(forbidden("You cannot view this student's results."))
    }
}

// ---------------------------------------------------------------- broadsheet

/// The broadsheet for a class arm in a term/session: every active
/// student in the arm × every exam in that term/session whose
/// course the student is enrolled in. Rows with no graded result
/// yet carry `resultId: null`.
pub async fn broadsheet(
    db: &dyn Db,
    class_arm_id: i64,
    term: &str,
    session: &str,
) -> Result<Vec<BroadsheetRow>, WordlessError> {
    if get_class_arm(db, class_arm_id).await?.is_none() {
        return Err(not_found("Class arm not found."));
    }
    if term.trim().is_empty() || session.trim().is_empty() {
        return Err(bad_request("Term and session are required."));
    }
    let rows = db
        .query_all(
            "SELECT s.id AS student_id, COALESCE(s.first_name || ' ' || s.last_name, '') AS student_name, \
             s.admission_number, e.id AS exam_id, e.title AS exam_title, r.id AS result_id, \
             r.score AS score, \
             (SELECT COALESCE(SUM(q.marks), 0) FROM wl_questions q WHERE q.bank_id = e.bank_id AND q.id IN (SELECT value FROM json_each(e.question_ids_json))) AS max_score, \
             r.percent AS percent, r.passed AS passed \
             FROM wl_edu_students s \
             JOIN wl_enrolments en ON en.user_id = s.user_id AND en.status = 'active' \
             JOIN wl_exams e ON e.course_id = en.course_id AND e.term = ? AND e.session = ? \
             LEFT JOIN wl_results r ON r.exam_id = e.id AND r.user_id = s.user_id \
             WHERE s.class_arm_id = ? AND s.status = 'active' \
             ORDER BY s.last_name ASC, s.first_name ASC, e.title ASC",
            &[
                Param::Text(term.to_string()),
                Param::Text(session.to_string()),
                Param::Integer(class_arm_id),
            ],
        )
        .await?;
    Ok(rows
        .iter()
        .map(|r| BroadsheetRow {
            student_id: row_int(r, "student_id"),
            student_name: row_text(r, "student_name"),
            admission_number: row_text(r, "admission_number"),
            exam_id: row_int(r, "exam_id"),
            exam_title: row_text(r, "exam_title"),
            result_id: r.get("result_id").and_then(|v| v.as_i64()),
            score: r.get("score").and_then(|v| v.as_f64()),
            max_score: row_int(r, "max_score"),
            percent: r.get("percent").and_then(|v| v.as_f64()),
            passed: r.get("passed").and_then(|v| v.as_i64()).map(|i| i != 0),
        })
        .collect())
}

// ---------------------------------------------------------------- report card

/// Compute a student's report card for a term/session from graded
/// results. Returns `None` when the student has no graded result
/// in that term/session at all.
pub async fn report_card(
    db: &dyn Db,
    student_id: i64,
    term: &str,
    session: &str,
) -> Result<Option<ReportCard>, WordlessError> {
    let student = get_student(db, student_id)
        .await?
        .ok_or_else(|| not_found("Student not found."))?;
    let Some(user_id) = student.user_id else {
        return Ok(None);
    };
    let rows = db
        .query_all(
            "SELECT r.*, e.title AS exam_title, e.course_id AS course_id \
             FROM wl_results r JOIN wl_exams e ON e.id = r.exam_id \
             WHERE r.user_id = ? AND e.term = ? AND e.session = ? ORDER BY e.title ASC",
            &[
                Param::Integer(user_id),
                Param::Text(term.to_string()),
                Param::Text(session.to_string()),
            ],
        )
        .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut entries = Vec::new();
    let mut total_percent = 0.0f64;
    for r in &rows {
        let score = r.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let max_score = row_int(r, "max_score");
        let p = percent(score, max_score);
        total_percent += p;
        entries.push(ReportCardEntry {
            exam_id: row_int(r, "exam_id"),
            exam_title: row_text(r, "exam_title"),
            score,
            max_score,
            percent: p,
            passed: row_int(r, "passed") != 0,
        });
    }
    let average = round2(total_percent / entries.len() as f64);
    // Publication state.
    let pub_row = db
        .query_one(
            "SELECT published, published_at FROM wl_edu_report_cards WHERE student_id = ? AND term = ? AND session = ? LIMIT 1",
            &[Param::Integer(student_id), Param::Text(term.to_string()), Param::Text(session.to_string())],
        )
        .await?;
    let (published, published_at) = match &pub_row {
        Some(r) => (
            row_int(r, "published") != 0,
            row_opt_text(r, "published_at"),
        ),
        None => (false, None),
    };
    // Position: rank this student's average against every active
    // student in the same class arm with a graded result this term.
    let (position, class_size) = class_position(db, student_id, student.class_arm_id, term, session).await?;
    Ok(Some(ReportCard {
        student_id,
        student_name: format!("{} {}", student.first_name, student.last_name),
        admission_number: student.admission_number.clone(),
        class_arm_name: student.class_arm_name.clone(),
        term: term.to_string(),
        session: session.to_string(),
        published,
        published_at,
        entries,
        average_percent: average,
        position,
        class_size,
    }))
}

async fn class_position(
    db: &dyn Db,
    student_id: i64,
    class_arm_id: Option<i64>,
    term: &str,
    session: &str,
) -> Result<(Option<i64>, i64), WordlessError> {
    let Some(arm) = class_arm_id else {
        return Ok((None, 0));
    };
    let rows = db
        .query_all(
            "SELECT s.id AS student_id, AVG(r.percent) AS avg_percent \
             FROM wl_edu_students s JOIN wl_results r ON r.user_id = s.user_id \
             JOIN wl_exams e ON e.id = r.exam_id AND e.term = ? AND e.session = ? \
             WHERE s.class_arm_id = ? AND s.status = 'active' AND s.user_id IS NOT NULL \
             GROUP BY s.id ORDER BY avg_percent DESC",
            &[
                Param::Text(term.to_string()),
                Param::Text(session.to_string()),
                Param::Integer(arm),
            ],
        )
        .await?;
    let class_size = rows.len() as i64;
    let mut position = None;
    for (i, r) in rows.iter().enumerate() {
        if row_int(r, "student_id") == student_id {
            position = Some(i as i64 + 1);
            break;
        }
    }
    Ok((position, class_size))
}

/// Publish a report card (upsert the flag) and return the computed
/// card. The route layer sends the result-released mail from the
/// returned card.
pub async fn publish_report_card(
    db: &dyn Db,
    student_id: i64,
    term: &str,
    session: &str,
) -> Result<ReportCard, WordlessError> {
    if report_card(db, student_id, term, session)
        .await?
        .is_none()
    {
        return Err(conflict("There is no graded result for this student in that term and session.", "no_results_to_publish"));
    }
    let student = get_student(db, student_id).await?.ok_or_else(|| not_found("Student not found."))?;
    let now = now_iso();
    exec_run(
        db,
        "INSERT INTO wl_edu_report_cards (site_id, student_id, term, session, class_arm_id, published, published_at, created_at) \
         VALUES (1, ?, ?, ?, ?, 1, ?, ?) \
         ON CONFLICT(student_id, term, session) DO UPDATE SET published = 1, published_at = excluded.published_at, class_arm_id = excluded.class_arm_id",
        &[
            Param::Integer(student_id),
            Param::Text(term.to_string()),
            Param::Text(session.to_string()),
            student.class_arm_id.map_or(Param::Null, Param::Integer),
            Param::Text(now.clone()),
            Param::Text(now),
        ],
    )
    .await?;
    report_card(db, student_id, term, session)
        .await?
        .ok_or_else(|| not_found("Report card not found."))
}

// ---------------------------------------------------------------- PINs

/// Issue a result PIN for a student, term and session. The plain
/// PIN is returned once, here; only its hash is stored.
pub async fn issue_result_pin(
    db: &dyn Db,
    site_id: i64,
    student_id: i64,
    term: &str,
    session: &str,
    max_uses: i64,
    expires_at: Option<&str>,
) -> Result<ResultPinIssue, WordlessError> {
    let student = get_student(db, student_id)
        .await?
        .ok_or_else(|| not_found("Student not found."))?;
    if term.trim().is_empty() || session.trim().is_empty() {
        return Err(bad_request("Term and session are required."));
    }
    // Six digits from the database's own randomness (SQLite/D1
    // `random()`), so the PIN is unpredictable server-side without
    // pulling a randomness crate into the service layer.
    let row = db
        .query_one(
            "SELECT (abs(random()) % 900000) + 100000 AS pin",
            &[],
        )
        .await?;
    let pin = row.map(|r| row_int(&r, "pin")).unwrap_or(100000);
    let pin_str = format!("{pin:06}");
    let pin_hash = sha256_hex(&pin_str);
    let now = now_iso();
    let meta = exec_run(
        db,
        "INSERT INTO wl_edu_result_pins (site_id, student_id, pin_hash, term, session, class_arm_id, used_count, max_uses, expires_at, created_at) \
         VALUES (?, ?, ?, ?, ?, ?, 0, ?, ?, ?)",
        &[
            Param::Integer(site_id),
            Param::Integer(student_id),
            Param::Text(pin_hash),
            Param::Text(term.trim().to_string()),
            Param::Text(session.trim().to_string()),
            student.class_arm_id.map_or(Param::Null, Param::Integer),
            Param::Integer(max_uses.max(1)),
            expires_at.map_or(Param::Null, |e| Param::Text(e.to_string())),
            Param::Text(now),
        ],
    )
    .await?;
    let id = meta.last_row_id.unwrap_or(0);
    Ok(ResultPinIssue {
        id,
        student_id,
        pin: pin_str,
        term: term.trim().to_string(),
        session: session.trim().to_string(),
        max_uses: max_uses.max(1),
        expires_at: expires_at.map(|e| e.to_string()),
    })
}

/// Check a result with a PIN. Consumes one use on success. The
/// card must be published — an unpublished card is a 404 here, so
/// a wrong PIN and an unpublished card are indistinguishable.
///
/// Wrong-PIN rate limit (integration pass): 5 wrong PINs per card
/// (site + admission number + term + session), then a 15-minute
/// lockout in `wl_edu_pin_attempts` (migration 0029). While locked
/// the checker answers the same 404 — never a 429, which would
/// reveal that the admission number exists. Only a non-matching
/// PIN hash counts as a failure: a correct-but-exhausted/expired
/// PIN, or a correct PIN on an unpublished card, does not. A
/// correct PIN clears the count.
pub async fn check_result_with_pin(
    db: &dyn Db,
    site_id: i64,
    admission_number: &str,
    pin: &str,
    term: &str,
    session: &str,
    now: &str,
) -> Result<ReportCard, WordlessError> {
    let admission_number = admission_number.trim();
    // Rate limit first: a locked card answers the same 404 as
    // anything else, before any student/PIN lookup.
    if pin_check_locked(db, site_id, admission_number, term, session, now).await? {
        return Err(not_found("No result matches that admission number and PIN."));
    }
    let Some(student) = get_student_by_admission_number(db, admission_number).await? else {
        // Unknown admission number: count it the same way, so
        // guessing at numbers for one card is rate-limited too —
        // and the answer is the same 404 either way.
        record_wrong_pin(db, site_id, admission_number, term, session, now).await?;
        return Err(not_found("No result matches that admission number and PIN."));
    };
    let pin_hash = sha256_hex(pin.trim());
    let row = db
        .query_one(
            "SELECT * FROM wl_edu_result_pins WHERE student_id = ? AND term = ? AND session = ? AND pin_hash = ? ORDER BY created_at DESC LIMIT 1",
            &[
                Param::Integer(student.id),
                Param::Text(term.to_string()),
                Param::Text(session.to_string()),
                Param::Text(pin_hash),
            ],
        )
        .await?;
    let Some(row) = row else {
        // No PIN matches: count the failure, then the same 404.
        record_wrong_pin(db, site_id, admission_number, term, session, now).await?;
        return Err(not_found("No result matches that admission number and PIN."));
    };
    let used = row_int(&row, "used_count");
    let max_uses = row_int(&row, "max_uses");
    if used >= max_uses {
        return Err(conflict("That PIN has been used up. Ask the school for a new one.", "pin_exhausted"));
    }
    if let Some(expires) = row_opt_text(&row, "expires_at") {
        if !expires.is_empty() && now > expires.as_str() {
            return Err(conflict("That PIN has expired. Ask the school for a new one.", "pin_expired"));
        }
    }
    let card = report_card(db, student.id, term, session)
        .await?
        .ok_or_else(|| not_found("No result matches that admission number and PIN."))?;
    if !card.published {
        return Err(not_found("No result matches that admission number and PIN."));
    }
    // Success: the PIN was right, so the failure count clears, and
    // one use is consumed.
    clear_wrong_pins(db, site_id, admission_number, term, session).await?;
    exec_run(
        db,
        "UPDATE wl_edu_result_pins SET used_count = used_count + 1 WHERE id = ?",
        &[Param::Integer(row_int(&row, "id"))],
    )
    .await?;
    Ok(card)
}

/// Wrong PINs allowed per card before the 15-minute lockout.
pub const MAX_WRONG_PIN_ATTEMPTS: i64 = 5;
/// Lockout window after the limit is hit, in milliseconds.
pub const PIN_LOCKOUT_MS: u64 = 15 * 60 * 1000;

/// Is this card locked out right now? An expired lock resets the
/// count (the row is deleted) so the next wrong PIN starts over.
async fn pin_check_locked(
    db: &dyn Db,
    site_id: i64,
    admission_number: &str,
    term: &str,
    session: &str,
    now: &str,
) -> Result<bool, WordlessError> {
    let Some(row) = db
        .query_one(
            "SELECT locked_until FROM wl_edu_pin_attempts WHERE site_id = ? AND admission_number = ? AND term = ? AND session = ?",
            &[
                Param::Integer(site_id),
                Param::Text(admission_number.to_string()),
                Param::Text(term.to_string()),
                Param::Text(session.to_string()),
            ],
        )
        .await?
    else {
        return Ok(false);
    };
    let Some(locked_until) = row_opt_text(&row, "locked_until").filter(|s| !s.is_empty()) else {
        return Ok(false);
    };
    if now < locked_until.as_str() {
        return Ok(true);
    }
    clear_wrong_pins(db, site_id, admission_number, term, session).await?;
    Ok(false)
}

/// Count one wrong PIN for this card. At the limit the card locks
/// until `now` + 15 minutes. Best-effort: a failure to write the
/// row never fails the check itself (the 404 is returned either
/// way); the lockout is a D1 row, not a security boundary.
async fn record_wrong_pin(
    db: &dyn Db,
    site_id: i64,
    admission_number: &str,
    term: &str,
    session: &str,
    now: &str,
) -> Result<(), WordlessError> {
    let current = db
        .query_one(
            "SELECT failed_count FROM wl_edu_pin_attempts WHERE site_id = ? AND admission_number = ? AND term = ? AND session = ?",
            &[
                Param::Integer(site_id),
                Param::Text(admission_number.to_string()),
                Param::Text(term.to_string()),
                Param::Text(session.to_string()),
            ],
        )
        .await?
        .map(|r| row_int(&r, "failed_count"))
        .unwrap_or(0);
    let count = current + 1;
    let locked_until = if count >= MAX_WRONG_PIN_ATTEMPTS {
        // `now` is ISO-8601 UTC from the caller; an unparsable
        // value falls back to the server clock so the lock still
        // lands (fail-closed on the count, fail-open on the clock).
        let base = ms_from_iso(now).unwrap_or_else(|| ms_from_iso(&now_iso()).unwrap_or(0));
        Some(iso_from_ms(base.saturating_add(PIN_LOCKOUT_MS)))
    } else {
        None
    };
    let _ = exec_run(
        db,
        "INSERT INTO wl_edu_pin_attempts (site_id, admission_number, term, session, failed_count, locked_until, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT(site_id, admission_number, term, session) DO UPDATE SET \
         failed_count = excluded.failed_count, locked_until = excluded.locked_until, updated_at = excluded.updated_at",
        &[
            Param::Integer(site_id),
            Param::Text(admission_number.to_string()),
            Param::Text(term.to_string()),
            Param::Text(session.to_string()),
            Param::Integer(count),
            locked_until.map_or(Param::Null, Param::Text),
            Param::Text(now.to_string()),
        ],
    )
    .await;
    Ok(())
}

/// Clear the wrong-PIN count for this card (correct PIN, or an
/// expired lockout being reset).
async fn clear_wrong_pins(
    db: &dyn Db,
    site_id: i64,
    admission_number: &str,
    term: &str,
    session: &str,
) -> Result<(), WordlessError> {
    let _ = exec_run(
        db,
        "DELETE FROM wl_edu_pin_attempts WHERE site_id = ? AND admission_number = ? AND term = ? AND session = ?",
        &[
            Param::Integer(site_id),
            Param::Text(admission_number.to_string()),
            Param::Text(term.to_string()),
            Param::Text(session.to_string()),
        ],
    )
    .await;
    Ok(())
}

// ---------------------------------------------------------------- practice

/// A practice set from a question bank: shuffled questions WITHOUT
/// answer keys (the same rule as a live exam start). `count`
/// limits the set (0 = the whole bank, capped at 50).
pub async fn practice_set(
    db: &dyn Db,
    bank_id: i64,
    count: i64,
    seed: u64,
) -> Result<PracticeSet, WordlessError> {
    let questions = list_questions(db, bank_id).await?;
    if questions.is_empty() {
        return Err(not_found("That question bank is empty."));
    }
    let mut ids: Vec<i64> = questions.iter().map(|q| q.id).collect();
    ids = shuffle_order(&ids, seed);
    let limit = if count <= 0 {
        ids.len().min(50)
    } else {
        (count as usize).min(ids.len()).min(50)
    };
    ids.truncate(limit);
    let mut out = Vec::new();
    for id in ids {
        if let Some(q) = questions.iter().find(|q| q.id == id) {
            out.push(to_student(q));
        }
    }
    Ok(PracticeSet { bank_id, questions: out })
}

/// Check a practice set instantly. The correct answer is shown
/// AFTER the student answers (practice only — never in a live
/// exam). Nothing is stored.
pub async fn check_practice(
    db: &dyn Db,
    bank_id: i64,
    answers: &[(i64, serde_json::Value)],
) -> Result<PracticeCheckResult, WordlessError> {
    let mut items = Vec::new();
    let mut total_awarded = 0.0f64;
    let mut total_marks = 0i64;
    for (question_id, answer) in answers {
        let Some(q) = get_question(db, *question_id).await? else {
            continue;
        };
        if q.bank_id != bank_id {
            continue;
        }
        total_marks += q.marks;
        let key = q.answer.clone().unwrap_or(serde_json::Value::Null);
        let (correct, awarded) = match grade_objective(&q.qtype, &key, answer, q.marks) {
            Some((c, a)) => (c, a),
            None => (false, 0.0),
        };
        total_awarded += awarded;
        items.push(PracticeCheckItem {
            question_id: q.id,
            is_correct: correct,
            marks_awarded: round2(awarded),
            marks: q.marks,
            correct_answer: key,
            model_answer: q.model_answer.clone(),
        });
    }
    Ok(PracticeCheckResult {
        items,
        total_awarded: round2(total_awarded),
        total_marks,
    })
}
