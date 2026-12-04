//! Shared types for the school module — the JSON shapes the API
//! returns (camelCase, the v1 `{ok, data, error}` envelope wraps
//! them) and the small input structs the services take.

use serde::{Deserialize, Serialize};

/// A course (a class a student enrols in).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Course {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub status: String,
    #[serde(rename = "instructorId")]
    pub instructor_id: i64,
    #[serde(rename = "instructorLogin")]
    pub instructor_login: String,
    #[serde(rename = "instructorName")]
    pub instructor_name: String,
    #[serde(rename = "lessonCount")]
    pub lesson_count: i64,
    #[serde(rename = "enrolmentCount")]
    pub enrolment_count: i64,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// A lesson inside a course, in `position` order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Lesson {
    pub id: i64,
    #[serde(rename = "courseId")]
    pub course_id: i64,
    pub title: String,
    pub content: String,
    pub position: i64,
    #[serde(rename = "durationMinutes")]
    pub duration_minutes: i64,
    #[serde(rename = "completed")]
    pub completed: bool,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// One enrolment of one user in one course. `login` / `displayName`
/// are populated on the instructor's enrolment list; they are empty
/// on a single-enrolment read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Enrolment {
    pub id: i64,
    #[serde(rename = "courseId")]
    pub course_id: i64,
    #[serde(rename = "userId")]
    pub user_id: i64,
    pub login: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
    pub status: String,
    #[serde(rename = "enrolledAt")]
    pub enrolled_at: String,
    #[serde(rename = "completedAt")]
    pub completed_at: Option<String>,
    #[serde(rename = "lessonsCompleted")]
    pub lessons_completed: i64,
    #[serde(rename = "lessonsTotal")]
    pub lessons_total: i64,
}

/// A question bank — course-scoped; an exam draws from one bank of
/// its own course.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionBank {
    pub id: i64,
    #[serde(rename = "courseId")]
    pub course_id: i64,
    pub title: String,
    pub description: String,
    #[serde(rename = "questionCount")]
    pub question_count: i64,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// A question. `answer` is the answer KEY — it is serialised only
/// for instructors/admins (see `to_student_json` in questions.rs);
/// the student-facing exam payload never carries it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Question {
    pub id: i64,
    #[serde(rename = "bankId")]
    pub bank_id: i64,
    #[serde(rename = "type")]
    pub qtype: String,
    #[serde(rename = "questionText")]
    pub question_text: String,
    pub options: Vec<String>,
    /// Answer key: mcq -> number (option index); true_false ->
    /// boolean; multi_select -> array of numbers; short_answer -> null.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<serde_json::Value>,
    #[serde(rename = "modelAnswer")]
    pub model_answer: String,
    pub marks: i64,
    pub difficulty: String,
    pub topic: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// An exam: a timed, windowed, attempt-limited assessment of one
/// course's bank.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Exam {
    pub id: i64,
    #[serde(rename = "courseId")]
    pub course_id: i64,
    #[serde(rename = "bankId")]
    pub bank_id: i64,
    pub title: String,
    pub description: String,
    #[serde(rename = "durationMinutes")]
    pub duration_minutes: i64,
    #[serde(rename = "windowStart")]
    pub window_start: Option<String>,
    #[serde(rename = "windowEnd")]
    pub window_end: Option<String>,
    #[serde(rename = "maxAttempts")]
    pub max_attempts: i64,
    #[serde(rename = "passMarkPercent")]
    pub pass_mark_percent: i64,
    #[serde(rename = "shuffleQuestions")]
    pub shuffle_questions: bool,
    #[serde(rename = "questionIds")]
    pub question_ids: Vec<i64>,
    pub status: String,
    /// P3: the term and session the exam belongs to — the broadsheet
    /// and report card group by these. Empty for pre-P3 exams.
    pub term: String,
    pub session: String,
    #[serde(rename = "questionCount")]
    pub question_count: i64,
    #[serde(rename = "attemptsUsed")]
    pub attempts_used: i64,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// One question inside a started attempt — WITHOUT the answer key.
/// This is the only question shape a student ever sees.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttemptQuestion {
    #[serde(rename = "questionId")]
    pub question_id: i64,
    #[serde(rename = "type")]
    pub qtype: String,
    #[serde(rename = "questionText")]
    pub question_text: String,
    pub options: Vec<String>,
    pub marks: i64,
}

/// An exam attempt. `deadlineMs` is the server-side deadline
/// (epoch ms); the client must never compute it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamAttempt {
    pub id: i64,
    #[serde(rename = "examId")]
    pub exam_id: i64,
    #[serde(rename = "userId")]
    pub user_id: i64,
    pub status: String,
    #[serde(rename = "startedAtMs")]
    pub started_at_ms: i64,
    #[serde(rename = "deadlineMs")]
    pub deadline_ms: i64,
    #[serde(rename = "submittedAtMs")]
    pub submitted_at_ms: Option<i64>,
    #[serde(rename = "questionOrder")]
    pub question_order: Vec<i64>,
    pub score: f64,
    #[serde(rename = "maxScore")]
    pub max_score: i64,
    #[serde(rename = "questions")]
    pub questions: Vec<AttemptQuestion>,
    #[serde(rename = "answers")]
    pub answers: Vec<ExamAnswer>,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// One saved answer inside an attempt. `isCorrect` / `marksAwarded`
/// are null while the answer is ungraded (short-answer before manual
/// grading, or any answer while the attempt is still in progress).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamAnswer {
    #[serde(rename = "questionId")]
    pub question_id: i64,
    pub answer: serde_json::Value,
    #[serde(rename = "isCorrect")]
    pub is_correct: Option<bool>,
    #[serde(rename = "marksAwarded")]
    pub marks_awarded: Option<f64>,
    #[serde(rename = "graderFeedback")]
    pub grader_feedback: String,
    #[serde(rename = "gradedAt")]
    pub graded_at: Option<String>,
}

/// A graded result — one snapshot per finished attempt. `passed` is
/// `score / maxScore >= pass mark`. `certificateCode` is present
/// only when a certificate was issued for this result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamResult {
    pub id: i64,
    #[serde(rename = "attemptId")]
    pub attempt_id: i64,
    #[serde(rename = "userId")]
    pub user_id: i64,
    #[serde(rename = "examId")]
    pub exam_id: i64,
    #[serde(rename = "courseId")]
    pub course_id: i64,
    pub score: f64,
    #[serde(rename = "maxScore")]
    pub max_score: i64,
    pub percent: f64,
    pub passed: bool,
    #[serde(rename = "certificateCode")]
    pub certificate_code: Option<String>,
    #[serde(rename = "gradedAt")]
    pub graded_at: String,
}

/// One leaderboard row: score first, then earliest submission wins
/// ties (doc §3 P9 decision).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderboardRow {
    #[serde(rename = "userId")]
    pub user_id: i64,
    pub login: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
    pub score: f64,
    #[serde(rename = "maxScore")]
    pub max_score: i64,
    pub percent: f64,
    #[serde(rename = "submittedAtMs")]
    pub submitted_at_ms: i64,
    #[serde(rename = "gradedAt")]
    pub graded_at: String,
}

/// One pending short-answer item in the manual grading queue.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradingQueueItem {
    #[serde(rename = "answerId")]
    pub answer_id: i64,
    #[serde(rename = "attemptId")]
    pub attempt_id: i64,
    #[serde(rename = "examId")]
    pub exam_id: i64,
    #[serde(rename = "examTitle")]
    pub exam_title: String,
    #[serde(rename = "courseId")]
    pub course_id: i64,
    #[serde(rename = "questionId")]
    pub question_id: i64,
    #[serde(rename = "questionText")]
    pub question_text: String,
    #[serde(rename = "modelAnswer")]
    pub model_answer: String,
    pub marks: i64,
    #[serde(rename = "studentId")]
    pub student_id: i64,
    #[serde(rename = "studentLogin")]
    pub student_login: String,
    #[serde(rename = "studentName")]
    pub student_name: String,
    /// The student's written answer (a string; null only if the
    /// student left it blank).
    pub answer: serde_json::Value,
    #[serde(rename = "submittedAtMs")]
    pub submitted_at_ms: i64,
}

/// A certificate. `code` is the public verification key
/// (`WL-` + 16 hex chars). The HTML page is rendered by the worker
/// from this record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Certificate {
    pub id: i64,
    pub code: String,
    #[serde(rename = "userId")]
    pub user_id: i64,
    #[serde(rename = "studentLogin")]
    pub student_login: String,
    #[serde(rename = "studentName")]
    pub student_name: String,
    #[serde(rename = "courseId")]
    pub course_id: i64,
    #[serde(rename = "courseTitle")]
    pub course_title: String,
    #[serde(rename = "examId")]
    pub exam_id: i64,
    #[serde(rename = "examTitle")]
    pub exam_title: String,
    #[serde(rename = "attemptId")]
    pub attempt_id: i64,
    #[serde(rename = "resultId")]
    pub result_id: i64,
    pub score: f64,
    #[serde(rename = "maxScore")]
    pub max_score: i64,
    pub percent: f64,
    #[serde(rename = "issuedAt")]
    pub issued_at: String,
}

// ---------------------------------------------------------------- P3 Edu
// (Package B: the school portal — admissions, students, academics,
// attendance, results, fees, people, notices. Money is integer
// kobo; dates are ISO-8601 UTC in storage, formatted at render.)

/// A class arm: "JSS 1A" in one session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassArm {
    pub id: i64,
    pub name: String,
    pub session: String,
    #[serde(rename = "classTeacherId")]
    pub class_teacher_id: Option<i64>,
    #[serde(rename = "classTeacherName")]
    pub class_teacher_name: String,
    #[serde(rename = "studentCount")]
    pub student_count: i64,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// A subject, optionally bound to one class arm (NULL = school-wide).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subject {
    pub id: i64,
    pub name: String,
    pub code: String,
    #[serde(rename = "classArmId")]
    pub class_arm_id: Option<i64>,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// One scheme-of-work row: a topic for a subject, term and week.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemeItem {
    pub id: i64,
    #[serde(rename = "subjectId")]
    pub subject_id: i64,
    pub term: String,
    pub week: i64,
    pub topic: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// One timetable cell: a class arm, day (1 = Monday .. 7 = Sunday)
/// and period, with its subject and teacher.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimetableEntry {
    pub id: i64,
    #[serde(rename = "classArmId")]
    pub class_arm_id: i64,
    #[serde(rename = "dayOfWeek")]
    pub day_of_week: i64,
    pub period: i64,
    #[serde(rename = "subjectId")]
    pub subject_id: i64,
    #[serde(rename = "subjectName")]
    pub subject_name: String,
    #[serde(rename = "teacherId")]
    pub teacher_id: Option<i64>,
    #[serde(rename = "teacherName")]
    pub teacher_name: String,
    #[serde(rename = "startTime")]
    pub start_time: String,
    #[serde(rename = "endTime")]
    pub end_time: String,
}

/// An assignment: course-linked (CBT courses) or subject/class-linked.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Assignment {
    pub id: i64,
    #[serde(rename = "courseId")]
    pub course_id: Option<i64>,
    #[serde(rename = "subjectId")]
    pub subject_id: Option<i64>,
    #[serde(rename = "classArmId")]
    pub class_arm_id: Option<i64>,
    pub title: String,
    pub instructions: String,
    #[serde(rename = "dueAt")]
    pub due_at: Option<String>,
    #[serde(rename = "createdBy")]
    pub created_by: i64,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// A teacher-written lesson note for a subject (and class arm).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LessonNote {
    pub id: i64,
    #[serde(rename = "subjectId")]
    pub subject_id: i64,
    #[serde(rename = "classArmId")]
    pub class_arm_id: Option<i64>,
    pub title: String,
    pub content: String,
    #[serde(rename = "teacherId")]
    pub teacher_id: i64,
    #[serde(rename = "teacherName")]
    pub teacher_name: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// An admission application. `admissionNumber` / `studentId` are set
/// on admission; `screeningScore` on screening.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Application {
    pub id: i64,
    #[serde(rename = "firstName")]
    pub first_name: String,
    #[serde(rename = "lastName")]
    pub last_name: String,
    pub email: String,
    pub phone: String,
    #[serde(rename = "classApplied")]
    pub class_applied: String,
    pub session: String,
    pub status: String,
    #[serde(rename = "screeningScore")]
    pub screening_score: Option<i64>,
    #[serde(rename = "screeningNotes")]
    pub screening_notes: String,
    #[serde(rename = "admissionNumber")]
    pub admission_number: Option<String>,
    #[serde(rename = "studentId")]
    pub student_id: Option<i64>,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// A student record. `userId` is NULL until the student has a site
/// account; `parentUserId` until a parent account is linked.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Student {
    pub id: i64,
    #[serde(rename = "userId")]
    pub user_id: Option<i64>,
    #[serde(rename = "admissionNumber")]
    pub admission_number: String,
    #[serde(rename = "firstName")]
    pub first_name: String,
    #[serde(rename = "lastName")]
    pub last_name: String,
    pub email: String,
    pub phone: String,
    #[serde(rename = "classArmId")]
    pub class_arm_id: Option<i64>,
    #[serde(rename = "classArmName")]
    pub class_arm_name: String,
    pub session: String,
    pub status: String,
    #[serde(rename = "parentUserId")]
    pub parent_user_id: Option<i64>,
    #[serde(rename = "parentEmail")]
    pub parent_email: String,
    #[serde(rename = "parentPhone")]
    pub parent_phone: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "updatedAt")]
    pub updated_at: String,
}

/// One attendance mark: a student, a day, a status.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceEntry {
    #[serde(rename = "studentId")]
    pub student_id: i64,
    #[serde(rename = "studentName")]
    pub student_name: String,
    #[serde(rename = "admissionNumber")]
    pub admission_number: String,
    pub date: String,
    pub status: String,
    #[serde(rename = "markedBy")]
    pub marked_by: i64,
}

/// Attendance summary for one student (or a class arm): counts per
/// status over the queried range.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceSummary {
    #[serde(rename = "studentId")]
    pub student_id: i64,
    pub present: i64,
    pub absent: i64,
    pub late: i64,
    pub excused: i64,
    pub total: i64,
    #[serde(rename = "attendancePercent")]
    pub attendance_percent: f64,
}

/// A staff record: one staff user, their job and subjects.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaffMember {
    pub id: i64,
    #[serde(rename = "userId")]
    pub user_id: i64,
    pub login: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
    #[serde(rename = "jobTitle")]
    pub job_title: String,
    pub department: String,
    pub subjects: Vec<String>,
    pub phone: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// A parent account linked to a child.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParentLink {
    pub id: i64,
    #[serde(rename = "parentUserId")]
    pub parent_user_id: i64,
    #[serde(rename = "parentLogin")]
    pub parent_login: String,
    #[serde(rename = "parentName")]
    pub parent_name: String,
    #[serde(rename = "studentId")]
    pub student_id: i64,
    #[serde(rename = "studentName")]
    pub student_name: String,
    #[serde(rename = "admissionNumber")]
    pub admission_number: String,
    pub relationship: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// A school notice (inbox + email via the Mail kernel).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notice {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub audience: String,
    #[serde(rename = "classArmId")]
    pub class_arm_id: Option<i64>,
    #[serde(rename = "createdBy")]
    pub created_by: i64,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// A fee schedule: one charge, in kobo, per class arm (NULL = whole
/// school), term and session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeeSchedule {
    pub id: i64,
    pub name: String,
    #[serde(rename = "classArmId")]
    pub class_arm_id: Option<i64>,
    #[serde(rename = "classArmName")]
    pub class_arm_name: String,
    #[serde(rename = "amountKobo")]
    pub amount_kobo: i64,
    pub session: String,
    pub term: String,
    #[serde(rename = "dueDate")]
    pub due_date: Option<String>,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// A fee payment. `status` is set ONLY by the server-side verify
/// step, never by the browser; `receiptNo` is set on verification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeePayment {
    pub id: i64,
    #[serde(rename = "studentId")]
    pub student_id: i64,
    #[serde(rename = "studentName")]
    pub student_name: String,
    #[serde(rename = "feeScheduleId")]
    pub fee_schedule_id: i64,
    #[serde(rename = "feeName")]
    pub fee_name: String,
    pub reference: String,
    pub provider: String,
    #[serde(rename = "amountKobo")]
    pub amount_kobo: i64,
    pub status: String,
    #[serde(rename = "receiptNo")]
    pub receipt_no: Option<String>,
    #[serde(rename = "verifiedAt")]
    pub verified_at: Option<String>,
    #[serde(rename = "createdAt")]
    pub created_at: String,
}

/// A student's fee balance for one schedule: charged, paid
/// (verified only) and outstanding, in kobo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeeBalance {
    #[serde(rename = "feeScheduleId")]
    pub fee_schedule_id: i64,
    #[serde(rename = "feeName")]
    pub fee_name: String,
    #[serde(rename = "amountKobo")]
    pub amount_kobo: i64,
    #[serde(rename = "paidKobo")]
    pub paid_kobo: i64,
    #[serde(rename = "outstandingKobo")]
    pub outstanding_kobo: i64,
}

/// One debtors-list row: a student and what they still owe.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebtorRow {
    #[serde(rename = "studentId")]
    pub student_id: i64,
    #[serde(rename = "studentName")]
    pub student_name: String,
    #[serde(rename = "admissionNumber")]
    pub admission_number: String,
    #[serde(rename = "classArmName")]
    pub class_arm_name: String,
    #[serde(rename = "outstandingKobo")]
    pub outstanding_kobo: i64,
}

/// One broadsheet row: a student's result in one exam, for a class
/// arm in a term/session. `resultId` is NULL when the student has
/// no graded result for that exam yet.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BroadsheetRow {
    #[serde(rename = "studentId")]
    pub student_id: i64,
    #[serde(rename = "studentName")]
    pub student_name: String,
    #[serde(rename = "admissionNumber")]
    pub admission_number: String,
    #[serde(rename = "examId")]
    pub exam_id: i64,
    #[serde(rename = "examTitle")]
    pub exam_title: String,
    #[serde(rename = "resultId")]
    pub result_id: Option<i64>,
    pub score: Option<f64>,
    #[serde(rename = "maxScore")]
    pub max_score: i64,
    pub percent: Option<f64>,
    pub passed: Option<bool>,
}

/// A report card: one student's published results for a term and
/// session, with the class average position.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportCard {
    #[serde(rename = "studentId")]
    pub student_id: i64,
    #[serde(rename = "studentName")]
    pub student_name: String,
    #[serde(rename = "admissionNumber")]
    pub admission_number: String,
    #[serde(rename = "classArmName")]
    pub class_arm_name: String,
    pub term: String,
    pub session: String,
    pub published: bool,
    #[serde(rename = "publishedAt")]
    pub published_at: Option<String>,
    pub entries: Vec<ReportCardEntry>,
    #[serde(rename = "averagePercent")]
    pub average_percent: f64,
    pub position: Option<i64>,
    #[serde(rename = "classSize")]
    pub class_size: i64,
}

/// One line of a report card: an exam and the student's result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportCardEntry {
    #[serde(rename = "examId")]
    pub exam_id: i64,
    #[serde(rename = "examTitle")]
    pub exam_title: String,
    pub score: f64,
    #[serde(rename = "maxScore")]
    pub max_score: i64,
    pub percent: f64,
    pub passed: bool,
}

/// A freshly issued result PIN. The plain `pin` is returned ONLY
/// here, once, for the school to distribute; only its SHA-256 hash
/// is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultPinIssue {
    pub id: i64,
    #[serde(rename = "studentId")]
    pub student_id: i64,
    pub pin: String,
    pub term: String,
    pub session: String,
    #[serde(rename = "maxUses")]
    pub max_uses: i64,
    #[serde(rename = "expiresAt")]
    pub expires_at: Option<String>,
}

/// A practice set: questions WITHOUT answer keys (same rule as a
/// live exam start — the student never sees keys up front).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PracticeSet {
    #[serde(rename = "bankId")]
    pub bank_id: i64,
    pub questions: Vec<AttemptQuestion>,
}

/// One practice answer checked instantly, with the correct answer
/// shown AFTER the student answers (practice only — never in a
/// live exam).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PracticeCheckItem {
    #[serde(rename = "questionId")]
    pub question_id: i64,
    #[serde(rename = "isCorrect")]
    pub is_correct: bool,
    #[serde(rename = "marksAwarded")]
    pub marks_awarded: f64,
    pub marks: i64,
    #[serde(rename = "correctAnswer")]
    pub correct_answer: serde_json::Value,
    #[serde(rename = "modelAnswer")]
    pub model_answer: String,
}

/// The result of checking a practice set: per-question feedback
/// plus totals. Nothing is stored — practice never touches
/// attempts, results or attempt limits.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PracticeCheckResult {
    pub items: Vec<PracticeCheckItem>,
    #[serde(rename = "totalAwarded")]
    pub total_awarded: f64,
    #[serde(rename = "totalMarks")]
    pub total_marks: i64,
}

/// Real numbers for the School dashboard section: pending
/// applications, students, grading queue, unpaid fees.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardStats {
    #[serde(rename = "pendingApplications")]
    pub pending_applications: i64,
    pub students: i64,
    #[serde(rename = "gradingQueue")]
    pub grading_queue: i64,
    #[serde(rename = "outstandingFeesKobo")]
    pub outstanding_fees_kobo: i64,
    #[serde(rename = "pendingPayments")]
    pub pending_payments: i64,
}
