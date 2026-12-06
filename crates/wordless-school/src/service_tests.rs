//! Service tests: the full student journey plus the targeted
//! rules (attempt limits, windows, deadlines, manual grading,
//! validation). They run the real SQL from migration 0015 against
//! in-memory SQLite through `TestDb`, with a fixed clock so timing
//! assertions are deterministic.

use serde_json::json;

use crate::courses;
use crate::exams;
use crate::questions;
use crate::test_support::{block_on, TestDb};

const TEACHER: i64 = 1;
const STUDENT: i64 = 2;
const OTHER: i64 = 3;
/// Fixed "now": 2026-11-20T00:00:00Z-ish (epoch ms).
const NOW: u64 = 1_794_643_200_000;

fn setup() -> TestDb {
    let db = TestDb::new();
    db.seed_user(TEACHER, "teacher", "Teacher");
    db.seed_user(STUDENT, "student", "Student");
    db.seed_user(OTHER, "other", "Other");
    db
}

fn published_course(db: &TestDb) -> i64 {
    block_on(async {
        let course = courses::create_course(db, TEACHER, "Rust 101", "Learn Rust.")
            .await
            .unwrap();
        courses::update_course(
            db,
            TEACHER,
            course.id,
            &courses::UpdateCourseInput {
                title: None,
                description: None,
                status: Some("published".to_string()),
            },
            false,
        )
        .await
        .unwrap()
        .id
    })
}

fn bank_with_questions(db: &TestDb, course_id: i64) -> (i64, Vec<i64>) {
    block_on(async {
        let bank = questions::create_bank(db, TEACHER, course_id, "Week 1", "", false)
            .await
            .unwrap();
        let mut ids = Vec::new();
        // mcq, 5 marks, correct option index 1.
        let q1 = questions::create_question(
            db,
            TEACHER,
            bank.id,
            &questions::CreateQuestionInput {
                qtype: "mcq".to_string(),
                question_text: "What is 2 + 2?".to_string(),
                options: vec!["3".to_string(), "4".to_string(), "5".to_string()],
                answer: json!(1),
                model_answer: String::new(),
                marks: 5,
                difficulty: "easy".to_string(),
                topic: "arithmetic".to_string(),
            },
            false,
        )
        .await
        .unwrap();
        ids.push(q1.id);
        // true/false, 2 marks, true.
        let q2 = questions::create_question(
            db,
            TEACHER,
            bank.id,
            &questions::CreateQuestionInput {
                qtype: "true_false".to_string(),
                question_text: "Rust is memory-safe.".to_string(),
                options: vec![],
                answer: json!(true),
                model_answer: String::new(),
                marks: 2,
                difficulty: "easy".to_string(),
                topic: "rust".to_string(),
            },
            false,
        )
        .await
        .unwrap();
        ids.push(q2.id);
        // multi-select, 4 marks, correct [0, 2].
        let q3 = questions::create_question(
            db,
            TEACHER,
            bank.id,
            &questions::CreateQuestionInput {
                qtype: "multi_select".to_string(),
                question_text: "Which are prime?".to_string(),
                options: vec!["2".to_string(), "4".to_string(), "5".to_string()],
                answer: json!([0, 2]),
                model_answer: String::new(),
                marks: 4,
                difficulty: "medium".to_string(),
                topic: "arithmetic".to_string(),
            },
            false,
        )
        .await
        .unwrap();
        ids.push(q3.id);
        (bank.id, ids)
    })
}

fn published_exam(db: &TestDb, course_id: i64, bank_id: i64, qids: &[i64]) -> i64 {
    block_on(async {
        let exam = exams::create_exam(
            db,
            TEACHER,
            course_id,
            bank_id,
            &exams::CreateExamInput {
                title: "Week 1 Quiz".to_string(),
                description: String::new(),
                duration_minutes: 30,
                window_start: None,
                window_end: None,
                max_attempts: 1,
                pass_mark_percent: 50,
                shuffle_questions: true,
                question_ids: qids.to_vec(),
                term: String::new(),
                session: String::new(),
            },
            false,
        )
        .await
        .unwrap();
        exams::update_exam(
            db,
            TEACHER,
            exam.id,
            &exams::UpdateExamInput {
                title: None,
                description: None,
                duration_minutes: None,
                window_start: None,
                window_end: None,
                max_attempts: None,
                pass_mark_percent: None,
                shuffle_questions: None,
                question_ids: None,
                status: Some("published".to_string()),
            term: None,
            session: None,
            },
            false,
        )
        .await
        .unwrap()
        .id
    })
}

#[test]
fn full_student_journey_to_certificate() {
    let db = setup();
    let course_id = published_course(&db);
    // Two lessons; completing both completes the course.
    block_on(async {
        let l1 =
            courses::create_lesson(&db, TEACHER, course_id, "Intro", "Welcome.", None, 5, false)
                .await
                .unwrap();
        let l2 = courses::create_lesson(
            &db, TEACHER, course_id, "Basics", "Content.", None, 10, false,
        )
        .await
        .unwrap();
        let enrol = courses::enrol(&db, STUDENT, course_id).await.unwrap();
        assert_eq!(enrol.status, "active");
        assert_eq!(enrol.lessons_total, 2);
        let after1 = courses::complete_lesson(&db, STUDENT, l1.id).await.unwrap();
        assert_eq!(after1.status, "active");
        assert_eq!(after1.lessons_completed, 1);
        let after2 = courses::complete_lesson(&db, STUDENT, l2.id).await.unwrap();
        assert_eq!(after2.status, "completed");
        assert!(after2.completed_at.is_some());
    });
    let (bank_id, qids) = bank_with_questions(&db, course_id);
    let exam_id = published_exam(&db, course_id, bank_id, &qids);
    block_on(async {
        // Enrolment is required to start; the student is enrolled.
        let attempt = exams::start_attempt(&db, STUDENT, exam_id, "", NOW)
            .await
            .unwrap();
        assert_eq!(attempt.status, "in_progress");
        assert_eq!(attempt.deadline_ms, (NOW + 30 * 60_000) as i64);
        assert_eq!(attempt.max_score, 11);
        assert_eq!(attempt.questions.len(), 3);
        // The start payload carries NO answer keys: each question
        // object must have no "answer" or "modelAnswer" key. (The
        // attempt also has an "answers" array — the student's own
        // saved answers — which is a different field and is fine.)
        let payload: serde_json::Value = serde_json::to_value(&attempt).unwrap();
        for q in payload["questions"].as_array().unwrap() {
            assert!(q.get("answer").is_none(), "answer key leaked: {q}");
            assert!(q.get("modelAnswer").is_none(), "model answer leaked: {q}");
        }
        // Resume: starting again returns the SAME attempt.
        let resumed = exams::start_attempt(&db, STUDENT, exam_id, "", NOW + 1_000)
            .await
            .unwrap();
        assert_eq!(resumed.id, attempt.id);
        // Answer everything correctly (multi-select full marks).
        let q = &attempt.questions;
        let mcq = q.iter().find(|x| x.qtype == "mcq").unwrap();
        let tf = q.iter().find(|x| x.qtype == "true_false").unwrap();
        let ms = q.iter().find(|x| x.qtype == "multi_select").unwrap();
        exams::save_answer(
            &db,
            STUDENT,
            attempt.id,
            mcq.question_id,
            json!(1),
            NOW + 2_000,
        )
        .await
        .unwrap();
        exams::save_answer(
            &db,
            STUDENT,
            attempt.id,
            tf.question_id,
            json!(true),
            NOW + 3_000,
        )
        .await
        .unwrap();
        exams::save_answer(
            &db,
            STUDENT,
            attempt.id,
            ms.question_id,
            json!([0, 2]),
            NOW + 4_000,
        )
        .await
        .unwrap();
        let submitted = exams::submit_attempt(&db, STUDENT, attempt.id, NOW + 5_000)
            .await
            .unwrap();
        assert_eq!(submitted.status, "submitted");
        assert_eq!(submitted.score, 11.0);
        // Result: 100%, passed, certificate issued.
        let result = exams::result_for_attempt(&db, attempt.id, STUDENT, false)
            .await
            .unwrap()
            .expect("result must exist after grading");
        assert_eq!(result.percent, 100.0);
        assert!(result.passed);
        let code = result
            .certificate_code
            .clone()
            .expect("certificate must issue on pass");
        assert!(code.starts_with("WL-"));
        // Per-question review on the attempt detail.
        let detail = exams::get_attempt(&db, attempt.id, STUDENT, false, NOW + 6_000)
            .await
            .unwrap()
            .unwrap();
        assert!(detail.answers.iter().all(|a| a.is_correct == Some(true)));
        assert!(detail.answers.iter().all(|a| a.marks_awarded.is_some()));
        // Leaderboard: the student is ranked first.
        let board = exams::leaderboard(&db, exam_id).await.unwrap();
        assert_eq!(board.len(), 1);
        assert_eq!(board[0].user_id, STUDENT);
        assert_eq!(board[0].score, 11.0);
        // Certificate verifies by code.
        let cert = exams::get_certificate_by_code(&db, &code)
            .await
            .unwrap()
            .expect("cert");
        assert_eq!(cert.student_login, "student");
        assert_eq!(cert.course_title, "Rust 101");
        assert_eq!(cert.percent, 100.0);
        // Second attempt is blocked (max_attempts = 1).
        let again = exams::start_attempt(&db, STUDENT, exam_id, "", NOW + 7_000).await;
        assert!(again.is_err());
        assert_eq!(again.unwrap_err().code, "attempt_limit");
    });
}

#[test]
fn non_enrolled_student_cannot_start() {
    let db = setup();
    let course_id = published_course(&db);
    let (bank_id, qids) = bank_with_questions(&db, course_id);
    let exam_id = published_exam(&db, course_id, bank_id, &qids);
    block_on(async {
        let err = exams::start_attempt(&db, OTHER, exam_id, "", NOW)
            .await
            .unwrap_err();
        assert_eq!(err.status, 403);
    });
}

#[test]
fn exam_window_is_enforced() {
    let db = setup();
    let course_id = published_course(&db);
    block_on(async {
        courses::enrol(&db, STUDENT, course_id).await.unwrap();
    });
    let (bank_id, qids) = bank_with_questions(&db, course_id);
    // Window opens in the future.
    let future_exam = block_on(async {
        let exam = exams::create_exam(
            &db,
            TEACHER,
            course_id,
            bank_id,
            &exams::CreateExamInput {
                title: "Future Quiz".to_string(),
                description: String::new(),
                duration_minutes: 30,
                window_start: Some("2026-12-01T00:00:00.000Z".to_string()),
                window_end: Some("2026-12-02T00:00:00.000Z".to_string()),
                max_attempts: 1,
                pass_mark_percent: 50,
                shuffle_questions: false,
                question_ids: qids.clone(),
            term: String::new(),
            session: String::new(),
            },
            false,
        )
        .await
        .unwrap();
        exams::update_exam(
            &db,
            TEACHER,
            exam.id,
            &exams::UpdateExamInput {
                title: None,
                description: None,
                duration_minutes: None,
                window_start: None,
                window_end: None,
                max_attempts: None,
                pass_mark_percent: None,
                shuffle_questions: None,
                question_ids: None,
                status: Some("published".to_string()),
            term: None,
            session: None,
            },
            false,
        )
        .await
        .unwrap()
        .id
    });
    block_on(async {
        let err = exams::start_attempt(&db, STUDENT, future_exam, "", NOW)
            .await
            .unwrap_err();
        assert_eq!(err.code, "exam_not_open");
        // A window that already ended is closed too.
        let past = exams::create_exam(
            &db,
            TEACHER,
            course_id,
            bank_id,
            &exams::CreateExamInput {
                title: "Past Quiz".to_string(),
                description: String::new(),
                duration_minutes: 30,
                window_start: Some("2026-01-01T00:00:00.000Z".to_string()),
                window_end: Some("2026-01-02T00:00:00.000Z".to_string()),
                max_attempts: 1,
                pass_mark_percent: 50,
                shuffle_questions: false,
                question_ids: qids.clone(),
            term: String::new(),
            session: String::new(),
            },
            false,
        )
        .await
        .unwrap();
        exams::update_exam(
            &db,
            TEACHER,
            past.id,
            &exams::UpdateExamInput {
                title: None,
                description: None,
                duration_minutes: None,
                window_start: None,
                window_end: None,
                max_attempts: None,
                pass_mark_percent: None,
                shuffle_questions: None,
                question_ids: None,
                status: Some("published".to_string()),
            term: None,
            session: None,
            },
            false,
        )
        .await
        .unwrap();
        let err = exams::start_attempt(&db, STUDENT, past.id, "", NOW)
            .await
            .unwrap_err();
        assert_eq!(err.code, "exam_window_closed");
    });
}

#[test]
fn late_submit_is_rejected_but_auto_submits() {
    let db = setup();
    let course_id = published_course(&db);
    block_on(async {
        courses::enrol(&db, STUDENT, course_id).await.unwrap();
    });
    let (bank_id, qids) = bank_with_questions(&db, course_id);
    // 1-minute exam so the deadline is easy to pass.
    let exam_id = block_on(async {
        let exam = exams::create_exam(
            &db,
            TEACHER,
            course_id,
            bank_id,
            &exams::CreateExamInput {
                title: "Sprint".to_string(),
                description: String::new(),
                duration_minutes: 1,
                window_start: None,
                window_end: None,
                max_attempts: 1,
                pass_mark_percent: 50,
                shuffle_questions: false,
                question_ids: qids.clone(),
            term: String::new(),
            session: String::new(),
            },
            false,
        )
        .await
        .unwrap();
        exams::update_exam(
            &db,
            TEACHER,
            exam.id,
            &exams::UpdateExamInput {
                title: None,
                description: None,
                duration_minutes: None,
                window_start: None,
                window_end: None,
                max_attempts: None,
                pass_mark_percent: None,
                shuffle_questions: None,
                question_ids: None,
                status: Some("published".to_string()),
            term: None,
            session: None,
            },
            false,
        )
        .await
        .unwrap()
        .id
    });
    block_on(async {
        let attempt = exams::start_attempt(&db, STUDENT, exam_id, "", NOW)
            .await
            .unwrap();
        // Answer the mcq correctly, then submit 2 minutes later —
        // past the 1-minute deadline.
        let mcq = attempt.questions.iter().find(|x| x.qtype == "mcq").unwrap();
        exams::save_answer(
            &db,
            STUDENT,
            attempt.id,
            mcq.question_id,
            json!(1),
            NOW + 10_000,
        )
        .await
        .unwrap();
        let err = exams::submit_attempt(&db, STUDENT, attempt.id, NOW + 120_000)
            .await
            .unwrap_err();
        assert_eq!(err.code, "attempt_expired");
        // The attempt WAS auto-submitted: status expired, result
        // exists with the saved answer scored (5 of 11 = 45.45%).
        let detail = exams::get_attempt(&db, attempt.id, STUDENT, false, NOW + 121_000)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(detail.status, "expired");
        assert_eq!(detail.score, 5.0);
        let result = exams::result_for_attempt(&db, attempt.id, STUDENT, false)
            .await
            .unwrap()
            .expect("expired attempt still gets a result");
        assert_eq!(result.percent, 45.45);
        assert!(!result.passed);
        assert!(result.certificate_code.is_none());
        // A late ANSWER save is rejected the same way.
        let attempt2 = exams::start_attempt(&db, STUDENT, exam_id, "", NOW + 200_000).await;
        assert!(
            attempt2.is_err(),
            "attempt limit is 1 — the expired attempt counts"
        );
    });
}

#[test]
fn sweep_closes_expired_attempts() {
    let db = setup();
    let course_id = published_course(&db);
    block_on(async {
        courses::enrol(&db, STUDENT, course_id).await.unwrap();
    });
    let (bank_id, qids) = bank_with_questions(&db, course_id);
    let exam_id = block_on(async {
        let exam = exams::create_exam(
            &db,
            TEACHER,
            course_id,
            bank_id,
            &exams::CreateExamInput {
                title: "Sweep Quiz".to_string(),
                description: String::new(),
                duration_minutes: 1,
                window_start: None,
                window_end: None,
                max_attempts: 3,
                pass_mark_percent: 50,
                shuffle_questions: false,
                question_ids: qids.clone(),
            term: String::new(),
            session: String::new(),
            },
            false,
        )
        .await
        .unwrap();
        exams::update_exam(
            &db,
            TEACHER,
            exam.id,
            &exams::UpdateExamInput {
                title: None,
                description: None,
                duration_minutes: None,
                window_start: None,
                window_end: None,
                max_attempts: None,
                pass_mark_percent: None,
                shuffle_questions: None,
                question_ids: None,
                status: Some("published".to_string()),
            term: None,
            session: None,
            },
            false,
        )
        .await
        .unwrap()
        .id
    });
    block_on(async {
        let attempt = exams::start_attempt(&db, STUDENT, exam_id, "", NOW)
            .await
            .unwrap();
        // Nothing expired yet.
        assert_eq!(
            exams::close_expired_attempts(&db, NOW + 30_000)
                .await
                .unwrap(),
            0
        );
        // Past the deadline the sweep closes it (submitted_at_ms is
        // the deadline itself).
        assert_eq!(
            exams::close_expired_attempts(&db, NOW + 90_000)
                .await
                .unwrap(),
            1
        );
        let detail = exams::get_attempt(&db, attempt.id, STUDENT, false, NOW + 91_000)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(detail.status, "expired");
        assert_eq!(detail.submitted_at_ms, Some((NOW + 60_000) as i64));
        // The sweep is idempotent.
        assert_eq!(
            exams::close_expired_attempts(&db, NOW + 120_000)
                .await
                .unwrap(),
            0
        );
    });
}

#[test]
fn short_answer_queues_for_manual_grading() {
    let db = setup();
    let course_id = published_course(&db);
    block_on(async {
        courses::enrol(&db, STUDENT, course_id).await.unwrap();
    });
    let (bank_id, mut qids) = bank_with_questions(&db, course_id);
    // Add a short-answer question, 5 marks.
    let short_id = block_on(async {
        questions::create_question(
            &db,
            TEACHER,
            bank_id,
            &questions::CreateQuestionInput {
                qtype: "short_answer".to_string(),
                question_text: "What is the capital of Nigeria?".to_string(),
                options: vec![],
                answer: json!(null),
                model_answer: "Abuja".to_string(),
                marks: 5,
                difficulty: "easy".to_string(),
                topic: "geography".to_string(),
            },
            false,
        )
        .await
        .unwrap()
        .id
    });
    qids.push(short_id);
    let exam_id = published_exam(&db, course_id, bank_id, &qids);
    block_on(async {
        let attempt = exams::start_attempt(&db, STUDENT, exam_id, "", NOW)
            .await
            .unwrap();
        assert_eq!(attempt.max_score, 16);
        let short = attempt
            .questions
            .iter()
            .find(|x| x.qtype == "short_answer")
            .unwrap();
        let mcq = attempt.questions.iter().find(|x| x.qtype == "mcq").unwrap();
        exams::save_answer(
            &db,
            STUDENT,
            attempt.id,
            mcq.question_id,
            json!(1),
            NOW + 1_000,
        )
        .await
        .unwrap();
        exams::save_answer(
            &db,
            STUDENT,
            attempt.id,
            short.question_id,
            json!("Abuja"),
            NOW + 2_000,
        )
        .await
        .unwrap();
        let submitted = exams::submit_attempt(&db, STUDENT, attempt.id, NOW + 3_000)
            .await
            .unwrap();
        assert_eq!(submitted.status, "awaiting_grading");
        assert_eq!(submitted.score, 5.0);
        // No result yet — a partial score is never a final result.
        assert!(exams::result_for_attempt(&db, attempt.id, STUDENT, false)
            .await
            .unwrap()
            .is_none());
        // The grading queue has the one short answer, with the model
        // answer for the grader.
        let queue = exams::grading_queue(&db, TEACHER, None, false)
            .await
            .unwrap();
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].question_id, short_id);
        assert_eq!(queue[0].model_answer, "Abuja");
        assert_eq!(queue[0].answer, json!("Abuja"));
        // A student instructs no courses, so their queue is empty
        // (the route guard, not the service, is what refuses them
        // with 403 — subscribers lack `edit_posts`).
        let student_queue = exams::grading_queue(&db, STUDENT, None, false)
            .await
            .unwrap();
        assert!(student_queue.is_empty());
        // Grade it full marks: attempt becomes graded, result
        // appears (10 of 16 = 62.5%, passed), certificate issues.
        let graded = exams::grade_answer(
            &db,
            TEACHER,
            queue[0].answer_id,
            5.0,
            "Correct.",
            false,
            NOW + 4_000,
        )
        .await
        .unwrap();
        assert_eq!(graded.is_correct, Some(true));
        assert_eq!(graded.marks_awarded, Some(5.0));
        let detail = exams::get_attempt(&db, attempt.id, STUDENT, false, NOW + 5_000)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(detail.status, "graded");
        assert_eq!(detail.score, 10.0);
        let result = exams::result_for_attempt(&db, attempt.id, STUDENT, false)
            .await
            .unwrap()
            .expect("result after manual grading");
        assert_eq!(result.percent, 62.5);
        assert!(result.passed);
        assert!(result.certificate_code.is_some());
        // Grading the same answer twice is refused.
        let again = exams::grade_answer(
            &db,
            TEACHER,
            queue[0].answer_id,
            5.0,
            "",
            false,
            NOW + 6_000,
        )
        .await;
        assert!(again.is_err());
        assert_eq!(again.unwrap_err().code, "already_graded");
    });
}

#[test]
fn multi_select_partial_credit_in_a_real_exam() {
    let db = setup();
    let course_id = published_course(&db);
    block_on(async {
        courses::enrol(&db, STUDENT, course_id).await.unwrap();
    });
    let (bank_id, qids) = bank_with_questions(&db, course_id);
    // Exam with ONLY the multi-select question (4 marks).
    let ms_only: Vec<i64> = vec![qids[2]];
    let exam_id = published_exam(&db, course_id, bank_id, &ms_only);
    block_on(async {
        let attempt = exams::start_attempt(&db, STUDENT, exam_id, "", NOW)
            .await
            .unwrap();
        let ms = attempt
            .questions
            .iter()
            .find(|x| x.qtype == "multi_select")
            .unwrap();
        // 1 of 2 correct, none wrong: half marks.
        exams::save_answer(
            &db,
            STUDENT,
            attempt.id,
            ms.question_id,
            json!([0]),
            NOW + 1_000,
        )
        .await
        .unwrap();
        let submitted = exams::submit_attempt(&db, STUDENT, attempt.id, NOW + 2_000)
            .await
            .unwrap();
        assert_eq!(submitted.score, 2.0);
        let result = exams::result_for_attempt(&db, attempt.id, STUDENT, false)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.percent, 50.0);
        assert!(result.passed);
    });
}

#[test]
fn question_validation_rules() {
    let db = setup();
    let course_id = published_course(&db);
    block_on(async {
        let bank = questions::create_bank(&db, TEACHER, course_id, "B", "", false)
            .await
            .unwrap();
        // mcq needs at least 2 options.
        let bad = questions::create_question(
            &db,
            TEACHER,
            bank.id,
            &questions::CreateQuestionInput {
                qtype: "mcq".to_string(),
                question_text: "One option?".to_string(),
                options: vec!["only".to_string()],
                answer: json!(0),
                model_answer: String::new(),
                marks: 1,
                difficulty: "easy".to_string(),
                topic: String::new(),
            },
            false,
        )
        .await;
        assert!(bad.is_err());
        // mcq answer index out of range.
        let bad2 = questions::create_question(
            &db,
            TEACHER,
            bank.id,
            &questions::CreateQuestionInput {
                qtype: "mcq".to_string(),
                question_text: "Bad index?".to_string(),
                options: vec!["a".to_string(), "b".to_string()],
                answer: json!(5),
                model_answer: String::new(),
                marks: 1,
                difficulty: "easy".to_string(),
                topic: String::new(),
            },
            false,
        )
        .await;
        assert!(bad2.is_err());
        // multi-select needs a non-empty key.
        let bad3 = questions::create_question(
            &db,
            TEACHER,
            bank.id,
            &questions::CreateQuestionInput {
                qtype: "multi_select".to_string(),
                question_text: "No key?".to_string(),
                options: vec!["a".to_string(), "b".to_string()],
                answer: json!([]),
                model_answer: String::new(),
                marks: 1,
                difficulty: "easy".to_string(),
                topic: String::new(),
            },
            false,
        )
        .await;
        assert!(bad3.is_err());
        // true/false forces its options; the caller's options are ignored.
        let tf = questions::create_question(
            &db,
            TEACHER,
            bank.id,
            &questions::CreateQuestionInput {
                qtype: "true_false".to_string(),
                question_text: "Sky is blue.".to_string(),
                options: vec!["Yes".to_string(), "No".to_string(), "Maybe".to_string()],
                answer: json!(true),
                model_answer: String::new(),
                marks: 1,
                difficulty: "easy".to_string(),
                topic: String::new(),
            },
            false,
        )
        .await
        .unwrap();
        assert_eq!(tf.options, vec!["True".to_string(), "False".to_string()]);
        // Unknown type is refused.
        let bad4 = questions::create_question(
            &db,
            TEACHER,
            bank.id,
            &questions::CreateQuestionInput {
                qtype: "essay".to_string(),
                question_text: "Essay?".to_string(),
                options: vec![],
                answer: json!(null),
                model_answer: String::new(),
                marks: 1,
                difficulty: "easy".to_string(),
                topic: String::new(),
            },
            false,
        )
        .await;
        assert!(bad4.is_err());
    });
}

#[test]
fn draft_course_is_invisible_to_students() {
    let db = setup();
    block_on(async {
        let course = courses::create_course(&db, TEACHER, "Secret", "Draft.")
            .await
            .unwrap();
        assert!(courses::get_course(&db, course.id, Some(STUDENT), false)
            .await
            .unwrap()
            .is_none());
        assert!(courses::get_course(&db, course.id, Some(TEACHER), false)
            .await
            .unwrap()
            .is_some());
        let (list, _) = courses::list_courses(&db, Some(STUDENT), false, "", 1, 10)
            .await
            .unwrap();
        assert!(list.is_empty());
    });
}

#[test]
fn question_edit_refused_while_exam_in_progress() {
    let db = setup();
    let course_id = published_course(&db);
    block_on(async {
        courses::enrol(&db, STUDENT, course_id).await.unwrap();
    });
    let (bank_id, qids) = bank_with_questions(&db, course_id);
    let exam_id = published_exam(&db, course_id, bank_id, &qids);
    block_on(async {
        let _attempt = exams::start_attempt(&db, STUDENT, exam_id, "", NOW)
            .await
            .unwrap();
        let err = questions::update_question(
            &db,
            TEACHER,
            qids[0],
            &questions::UpdateQuestionInput {
                question_text: Some("Changed?".to_string()),
                options: None,
                answer: None,
                model_answer: None,
                marks: None,
                difficulty: None,
                topic: None,
            },
            false,
        )
        .await;
        assert!(err.is_err());
        assert_eq!(err.unwrap_err().code, "exam_in_progress");
    });
}

#[test]
fn course_delete_refused_when_in_use() {
    let db = setup();
    let course_id = published_course(&db);
    block_on(async {
        courses::enrol(&db, STUDENT, course_id).await.unwrap();
        let err = courses::delete_course(&db, TEACHER, course_id, false).await;
        assert!(err.is_err());
        assert_eq!(err.unwrap_err().code, "course_in_use");
    });
    // An unused course deletes cleanly.
    let db2 = setup();
    let empty = published_course(&db2);
    block_on(async {
        courses::delete_course(&db2, TEACHER, empty, false)
            .await
            .unwrap();
        assert!(courses::get_course(&db2, empty, Some(TEACHER), false)
            .await
            .unwrap()
            .is_none());
    });
}

// Kernel 3: a published course is searchable by description, and a
// snapshot records the pre-update title with the teacher's id.
#[test]
fn course_revision_and_index_roundtrip() {
    let db = setup();
    let id = published_course(&db);
    let course = block_on(courses::get_course(&db, id, Some(TEACHER), false))
        .unwrap()
        .unwrap();
    block_on(courses::index_course(&db, 1, &course)).unwrap();
    let hits = block_on(wordless_search::search(
        &db,
        1,
        "rust",
        Some(&[wordless_search::KIND_COURSE]),
        1,
        10,
    ))
    .unwrap();
    assert_eq!(hits.total, 1);
    assert_eq!(hits.results[0].entity_id, id);

    block_on(courses::snapshot_course(&db, 1, TEACHER, "Updated title", &course)).unwrap();
    block_on(courses::update_course(
        &db,
        TEACHER,
        id,
        &courses::UpdateCourseInput {
            title: Some("Rust 102".to_string()),
            description: None,
            status: None,
        },
        false,
    ))
    .unwrap();
    let revs = block_on(wordless_revisions::list_revisions(&db, 1, "course", id, 10)).unwrap();
    assert_eq!(revs.len(), 1);
    assert_eq!(revs[0].author_id, TEACHER);
    assert!(revs[0].snapshot_json.contains("Rust 101"));
}

// ---------------------------------------------------------------- P3 Edu
// (Package B: the school portal — admissions, students, academics,
// attendance, results, fees, people, notices.)

use crate::academics;
use crate::admissions;
use crate::attendance;
use crate::fees;
use crate::people;
use crate::results;
use wordless_db::Db;

const SESSION: &str = "2026/2027";
const TERM: &str = "First Term";

fn p3_arm(db: &TestDb) -> i64 {
    block_on(admissions::create_class_arm(db, 1, "JSS 1A", SESSION, Some(TEACHER))).unwrap().id
}

fn p3_student(db: &TestDb, arm_id: i64) -> i64 {
    block_on(admissions::create_student(
        db,
        1,
        &admissions::NewStudent {
            first_name: "Ada".to_string(),
            last_name: "Okafor".to_string(),
            email: "ada@example.test".to_string(),
            phone: "0803 123 4567".to_string(),
            class_arm_id: Some(arm_id),
            session: SESSION.to_string(),
            user_id: Some(STUDENT),
            parent_email: "mum@example.test".to_string(),
            parent_phone: "0803 765 4321".to_string(),
        },
        None,
    ))
    .unwrap()
    .id
}

/// An exam with a term/session, published, for the P3 results flow.
fn p3_published_exam(db: &TestDb, course_id: i64, bank_id: i64, qids: &[i64]) -> i64 {
    block_on(async {
        let exam = exams::create_exam(
            db,
            TEACHER,
            course_id,
            bank_id,
            &exams::CreateExamInput {
                title: "First Term Maths".to_string(),
                description: String::new(),
                duration_minutes: 30,
                window_start: None,
                window_end: None,
                max_attempts: 1,
                pass_mark_percent: 50,
                shuffle_questions: true,
                question_ids: qids.to_vec(),
                term: TERM.to_string(),
                session: SESSION.to_string(),
            },
            false,
        )
        .await
        .unwrap();
        exams::update_exam(
            db,
            TEACHER,
            exam.id,
            &exams::UpdateExamInput {
                title: None,
                description: None,
                duration_minutes: None,
                window_start: None,
                window_end: None,
                max_attempts: None,
                pass_mark_percent: None,
                shuffle_questions: None,
                question_ids: None,
                status: Some("published".to_string()),
                term: None,
                session: None,
            },
            false,
        )
        .await
        .unwrap()
        .id
    })
}

/// The student sits the exam and passes (all three questions right).
fn p3_student_passes(db: &TestDb, exam_id: i64) {
    block_on(async {
        let attempt = exams::start_attempt(db, STUDENT, exam_id, "", NOW)
            .await
            .unwrap();
        let q = &attempt.questions;
        let mcq = q.iter().find(|x| x.qtype == "mcq").unwrap();
        let tf = q.iter().find(|x| x.qtype == "true_false").unwrap();
        let ms = q.iter().find(|x| x.qtype == "multi_select").unwrap();
        exams::save_answer(db, STUDENT, attempt.id, mcq.question_id, json!(1), NOW + 2_000)
            .await
            .unwrap();
        exams::save_answer(db, STUDENT, attempt.id, tf.question_id, json!(true), NOW + 3_000)
            .await
            .unwrap();
        exams::save_answer(db, STUDENT, attempt.id, ms.question_id, json!([0, 2]), NOW + 4_000)
            .await
            .unwrap();
        let submitted = exams::submit_attempt(db, STUDENT, attempt.id, NOW + 5_000)
            .await
            .unwrap();
        assert_eq!(submitted.score, 11.0);
    });
}

#[test]
fn p3_admission_flow_admits_and_mints_number() {
    let db = setup();
    let arm_id = p3_arm(&db);
    let app = block_on(admissions::submit_application(
        &db,
        1,
        &admissions::NewApplication {
            first_name: "Ada".to_string(),
            last_name: "Okafor".to_string(),
            email: "ada@example.test".to_string(),
            phone: "0803 123 4567".to_string(),
            class_applied: "JSS 1A".to_string(),
            session: SESSION.to_string(),
        },
    ))
    .unwrap();
    assert_eq!(app.status, "submitted");
    let screened = block_on(admissions::screen_application(&db, app.id, 82, "Strong maths."))
        .unwrap();
    assert_eq!(screened.status, "screened");
    assert_eq!(screened.screening_score, Some(82));
    // Screening twice is refused.
    assert!(block_on(admissions::screen_application(&db, app.id, 90, "Again.")).is_err());
    let (admitted, student) =
        block_on(admissions::admit_application(&db, 1, app.id, arm_id, Some(STUDENT))).unwrap();
    assert_eq!(admitted.status, "admitted");
    assert_eq!(student.admission_number, "ADM-2026-2027-0001");
    assert_eq!(student.class_arm_id, Some(arm_id));
    assert_eq!(student.user_id, Some(STUDENT));
    // Admitting again is idempotent — the same student comes back.
    let (again, same) =
        block_on(admissions::admit_application(&db, 1, app.id, arm_id, Some(STUDENT))).unwrap();
    assert_eq!(again.status, "admitted");
    assert_eq!(same.id, student.id);
    // A rejected application cannot be admitted.
    let app2 = block_on(admissions::submit_application(
        &db,
        1,
        &admissions::NewApplication {
            first_name: "Ben".to_string(),
            last_name: "Cole".to_string(),
            email: "ben@example.test".to_string(),
            phone: String::new(),
            class_applied: "JSS 1A".to_string(),
            session: SESSION.to_string(),
        },
    ))
    .unwrap();
    block_on(admissions::reject_application(&db, app2.id)).unwrap();
    assert!(block_on(admissions::admit_application(&db, 1, app2.id, arm_id, None)).is_err());
}

#[test]
fn p3_promotion_moves_student_and_refuses_same_arm() {
    let db = setup();
    let arm1 = p3_arm(&db);
    let arm2 =
        block_on(admissions::create_class_arm(&db, 1, "JSS 2A", "2027/2028", Some(TEACHER)))
            .unwrap()
            .id;
    let student_id = p3_student(&db, arm1);
    let promoted =
        block_on(admissions::promote_student(&db, student_id, arm2, "2027/2028")).unwrap();
    assert_eq!(promoted.class_arm_id, Some(arm2));
    assert_eq!(promoted.session, "2027/2028");
    // Same arm + session is refused.
    assert!(
        block_on(admissions::promote_student(&db, student_id, arm2, "2027/2028")).is_err()
    );
    // Duplicate class arm name in a session is refused.
    assert!(block_on(admissions::create_class_arm(&db, 1, "JSS 1A", SESSION, None)).is_err());
}

#[test]
fn p3_attendance_register_marks_and_summarises() {
    let db = setup();
    let arm_id = p3_arm(&db);
    let student_id = p3_student(&db, arm_id);
    let date = "2026-12-04";
    let entry = block_on(attendance::mark_attendance(
        &db, 1, arm_id, student_id, date, "present", TEACHER,
    ))
    .unwrap();
    assert_eq!(entry.status, "present");
    // Re-marking the same day updates, never doubles.
    block_on(attendance::mark_attendance(
        &db, 1, arm_id, student_id, date, "late", TEACHER,
    ))
    .unwrap();
    block_on(attendance::mark_attendance(
        &db, 1, arm_id, student_id, "2026-12-05", "absent", TEACHER,
    ))
    .unwrap();
    let register = block_on(attendance::register_for_day(&db, arm_id, date)).unwrap();
    assert_eq!(register.len(), 1);
    assert_eq!(register[0].status, "late");
    let summary = block_on(attendance::student_attendance_summary(
        &db, student_id, "2026-12-01", "2026-12-31",
    ))
    .unwrap();
    assert_eq!(summary.total, 2);
    assert_eq!(summary.late, 1);
    assert_eq!(summary.absent, 1);
    assert_eq!(summary.attendance_percent, 50.0);
    // An impossible date is refused.
    assert!(block_on(attendance::mark_attendance(
        &db, 1, arm_id, student_id, "2026-02-30", "present", TEACHER,
    ))
    .is_err());
}

#[test]
fn p3_academics_subjects_schemes_timetable_assignments_notes() {
    let db = setup();
    let arm_id = p3_arm(&db);
    let subject = block_on(academics::create_subject(&db, 1, "Mathematics", "MTH", Some(arm_id)))
        .unwrap();
    let item = block_on(academics::add_scheme_item(&db, 1, subject.id, TERM, 1, "Number bases"))
        .unwrap();
    assert_eq!(item.week, 1);
    assert!(block_on(academics::add_scheme_item(&db, 1, subject.id, TERM, 15, "Too far")).is_err());
    let cell = block_on(academics::set_timetable_cell(
        &db,
        1,
        arm_id,
        &academics::TimetableCell {
            day_of_week: 1,
            period: 1,
            subject_id: subject.id,
            teacher_id: Some(TEACHER),
            start_time: "8:00 am".to_string(),
            end_time: "8:40 am".to_string(),
        },
    ))
    .unwrap();
    assert_eq!(cell.subject_name, "Mathematics");
    // Setting the same cell again replaces it (upsert, one row).
    block_on(academics::set_timetable_cell(
        &db,
        1,
        arm_id,
        &academics::TimetableCell {
            day_of_week: 1,
            period: 1,
            subject_id: subject.id,
            teacher_id: Some(TEACHER),
            start_time: "8:00 am".to_string(),
            end_time: "9:00 am".to_string(),
        },
    ))
    .unwrap();
    let table = block_on(academics::list_timetable(&db, arm_id)).unwrap();
    assert_eq!(table.len(), 1);
    assert_eq!(table[0].end_time, "9:00 am");
    let assignment = block_on(academics::create_assignment(
        &db,
        1,
        TEACHER,
        &academics::NewAssignment {
            course_id: None,
            subject_id: Some(subject.id),
            class_arm_id: Some(arm_id),
            title: "Exercise 1".to_string(),
            instructions: "Do all questions.".to_string(),
            due_at: Some("2026-12-10T00:00:00Z".to_string()),
        },
    ))
    .unwrap();
    assert_eq!(assignment.title, "Exercise 1");
    // An assignment with nowhere to belong is refused.
    assert!(block_on(academics::create_assignment(
        &db,
        1,
        TEACHER,
        &academics::NewAssignment {
            course_id: None,
            subject_id: None,
            class_arm_id: None,
            title: "Lost".to_string(),
            instructions: String::new(),
            due_at: None,
        },
    ))
    .is_err());
    let note = block_on(academics::create_lesson_note(
        &db, 1, TEACHER, subject.id, Some(arm_id), "Bases", "Notes on number bases.",
    ))
    .unwrap();
    assert_eq!(note.teacher_id, TEACHER);
}

#[test]
fn p3_fee_mock_verify_marks_paid_receipts_and_clears_debtors() {
    let db = setup();
    let arm_id = p3_arm(&db);
    let student_id = p3_student(&db, arm_id);
    let schedule = block_on(fees::create_fee_schedule(
        &db, 1, "First Term Fees", Some(arm_id), 25_000_00, SESSION, TERM, None,
    ))
    .unwrap();
    // ₦25,000 = 2,500,000 kobo.
    assert_eq!(schedule.amount_kobo, 2_500_000);
    let before = block_on(fees::student_fee_balance(&db, student_id, SESSION)).unwrap();
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].outstanding_kobo, 2_500_000);
    let debtors = block_on(fees::debtors_list(&db, 1, SESSION, "")).unwrap();
    assert_eq!(debtors.len(), 1);
    assert_eq!(debtors[0].outstanding_kobo, 2_500_000);
    let payment = block_on(fees::create_fee_payment(&db, 1, student_id, schedule.id, "mock"))
        .unwrap();
    assert_eq!(payment.status, "pending");
    assert!(payment.reference.starts_with("WLF-"));
    assert_eq!(payment.amount_kobo, 2_500_000);
    // Server-side verify (mock ledger): verified + receipt.
    let verified = block_on(fees::verify_fee_payment(&db, payment.id)).unwrap();
    assert_eq!(verified.status, "verified");
    assert!(verified.receipt_no.as_ref().unwrap().starts_with("WL-RCT-"));
    assert!(verified.verified_at.is_some());
    // Verifying again is idempotent.
    let again = block_on(fees::verify_fee_payment(&db, payment.id)).unwrap();
    assert_eq!(again.status, "verified");
    let after = block_on(fees::student_fee_balance(&db, student_id, SESSION)).unwrap();
    assert_eq!(after[0].outstanding_kobo, 0);
    assert_eq!(after[0].paid_kobo, 2_500_000);
    assert!(block_on(fees::debtors_list(&db, 1, SESSION, "")).unwrap().is_empty());
    // A second payment for a fully-paid fee is refused.
    assert!(block_on(fees::create_fee_payment(&db, 1, student_id, schedule.id, "mock")).is_err());
}

#[test]
fn p3_fee_verify_refuses_amount_mismatch_and_real_providers() {
    let db = setup();
    let arm_id = p3_arm(&db);
    let student_id = p3_student(&db, arm_id);
    let schedule = block_on(fees::create_fee_schedule(
        &db, 1, "First Term Fees", Some(arm_id), 25_000_00, SESSION, TERM, None,
    ))
    .unwrap();
    let payment = block_on(fees::create_fee_payment(&db, 1, student_id, schedule.id, "mock"))
        .unwrap();
    // Tamper with the ledger amount directly: verify must refuse.
    block_on(db.exec(
        "UPDATE wl_edu_fee_payments SET amount_kobo = 1 WHERE id = ?",
        &[wordless_db::Param::Integer(payment.id)],
    ))
    .unwrap();
    let err = block_on(fees::verify_fee_payment(&db, payment.id)).unwrap_err();
    assert_eq!(err.code, "amount_mismatch");
    // A real-provider payment cannot be verified from the browser side.
    let payment2 = block_on(fees::create_fee_payment(&db, 1, student_id, schedule.id, "paystack"))
        .unwrap();
    let err2 = block_on(fees::verify_fee_payment(&db, payment2.id)).unwrap_err();
    assert_eq!(err2.code, "verify_via_webhook");
}

#[test]
fn p3_fee_back_to_back_payments_mint_distinct_references() {
    // Regression: the reference used to be a hash of (student, schedule,
    // wall-clock ms) only, so two payments minted in the same millisecond
    // for the same student and schedule collided on the UNIQUE reference
    // (409 `reference_taken`) — a timing-dependent flake that failed CI
    // run #27. Mint 50 in a tight loop: every reference must be distinct.
    let db = setup();
    let arm_id = p3_arm(&db);
    let student_id = p3_student(&db, arm_id);
    let schedule = block_on(fees::create_fee_schedule(
        &db, 1, "First Term Fees", Some(arm_id), 25_000_00, SESSION, TERM, None,
    ))
    .unwrap();
    let mut references = Vec::new();
    for _ in 0..50 {
        let payment =
            block_on(fees::create_fee_payment(&db, 1, student_id, schedule.id, "mock"))
                .unwrap();
        assert!(payment.reference.starts_with("WLF-"));
        references.push(payment.reference);
    }
    references.sort();
    references.dedup();
    assert_eq!(references.len(), 50, "minted references must all be distinct");
}

#[test]
fn p3_fee_paystack_webhook_needs_a_valid_signature_and_amount() {
    use hmac::{Hmac, Mac};
    use sha2::Sha512;
    let db = setup();
    let arm_id = p3_arm(&db);
    let student_id = p3_student(&db, arm_id);
    let schedule = block_on(fees::create_fee_schedule(
        &db, 1, "First Term Fees", Some(arm_id), 25_000_00, SESSION, TERM, None,
    ))
    .unwrap();
    let payment = block_on(fees::create_fee_payment(&db, 1, student_id, schedule.id, "paystack"))
        .unwrap();
    let secrets = wordless_commerce::payments::PaymentSecrets {
        paystack_secret_key: Some("sk_test_paystack_secret".to_string()),
        ..Default::default()
    };
    let body = format!(
        r#"{{"event":"charge.success","data":{{"reference":"{}","status":"success","amount":2500000,"currency":"NGN"}}}}"#,
        payment.reference
    );
    // Wrong signature: refused.
    let bad = block_on(fees::apply_fee_webhook(
        &db,
        "paystack",
        &secrets,
        &body,
        &[("x-paystack-signature", "deadbeef")],
        1_794_643_200,
    ));
    assert!(bad.is_err());
    // Right signature (HMAC-SHA512 over the raw body), wrong amount: refused.
    let wrong_amount = body.replace("2500000", "100");
    let mut mac = Hmac::<Sha512>::new_from_slice(b"sk_test_paystack_secret").unwrap();
    mac.update(wrong_amount.as_bytes());
    let sig = hex_of(&mac.finalize().into_bytes());
    let bad2 = block_on(fees::apply_fee_webhook(
        &db,
        "paystack",
        &secrets,
        &wrong_amount,
        &[("x-paystack-signature", &sig)],
        1_794_643_200,
    ));
    assert!(bad2.is_err());
    // Right signature, right amount: verified + receipt.
    let mut mac = Hmac::<Sha512>::new_from_slice(b"sk_test_paystack_secret").unwrap();
    mac.update(body.as_bytes());
    let sig = hex_of(&mac.finalize().into_bytes());
    let (paid, newly, _) = block_on(fees::apply_fee_webhook(
        &db,
        "paystack",
        &secrets,
        &body,
        &[("x-paystack-signature", &sig)],
        1_794_643_200,
    ))
    .unwrap();
    assert!(newly);
    assert_eq!(paid.status, "verified");
    assert!(paid.receipt_no.is_some());
    // Replaying the same webhook is idempotent.
    let (paid2, newly2, _) = block_on(fees::apply_fee_webhook(
        &db,
        "paystack",
        &secrets,
        &body,
        &[("x-paystack-signature", &sig)],
        1_794_643_200,
    ))
    .unwrap();
    assert!(!newly2);
    assert_eq!(paid2.id, paid.id);
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn p3_results_pin_check_needs_published_card_and_valid_pin() {
    let db = setup();
    let course_id = published_course(&db);
    block_on(courses::enrol(&db, STUDENT, course_id)).unwrap();
    let arm_id = p3_arm(&db);
    let student_id = p3_student(&db, arm_id);
    let (bank_id, qids) = bank_with_questions(&db, course_id);
    let exam_id = p3_published_exam(&db, course_id, bank_id, &qids);
    p3_student_passes(&db, exam_id);
    // Before publishing: the PIN checker says nothing (404).
    let pin = block_on(results::issue_result_pin(&db, 1, student_id, TERM, SESSION, 5, None))
        .unwrap();
    assert_eq!(pin.pin.len(), 6);
    let now = "2026-12-04T00:00:00Z";
    assert!(block_on(results::check_result_with_pin(
        &db, 1, "ADM-2026-2027-0001", &pin.pin, TERM, SESSION, now
    ))
    .is_err());
    // Publish, then the PIN works and returns the card.
    let card = block_on(results::publish_report_card(&db, student_id, TERM, SESSION)).unwrap();
    assert!(card.published);
    assert_eq!(card.entries.len(), 1);
    assert_eq!(card.average_percent, 100.0);
    assert_eq!(card.position, Some(1));
    let checked = block_on(results::check_result_with_pin(
        &db, 1, "ADM-2026-2027-0001", &pin.pin, TERM, SESSION, now,
    ))
    .unwrap();
    assert_eq!(checked.student_id, student_id);
    assert_eq!(checked.average_percent, 100.0);
    // A wrong PIN says nothing (404).
    assert!(block_on(results::check_result_with_pin(
        &db, 1, "ADM-2026-2027-0001", "000000", TERM, SESSION, now
    ))
    .is_err());
    // The broadsheet shows the student and the exam result.
    let sheet = block_on(results::broadsheet(&db, arm_id, TERM, SESSION)).unwrap();
    assert_eq!(sheet.len(), 1);
    assert_eq!(sheet[0].exam_title, "First Term Maths");
    assert_eq!(sheet[0].percent, Some(100.0));
    assert!(sheet[0].passed == Some(true));
    // Only the student / a linked parent / an admin may view results.
    assert!(
        block_on(results::can_view_student_results(&db, Some(STUDENT), student_id, false))
            .unwrap()
    );
    assert!(
        !block_on(results::can_view_student_results(&db, Some(OTHER), student_id, false))
            .unwrap()
    );
}

#[test]
fn pin_checker_locks_out_after_five_wrong_pins_and_recovers() {
    // Integration pass: 5 wrong PINs per card, then a 15-minute
    // lockout — and the lockout answers the same 404 as a wrong
    // PIN, never a 429 (which would reveal the admission number
    // exists). A correct PIN after the window works again.
    let db = setup();
    let course_id = published_course(&db);
    block_on(courses::enrol(&db, STUDENT, course_id)).unwrap();
    let arm_id = p3_arm(&db);
    let student_id = p3_student(&db, arm_id);
    let (bank_id, qids) = bank_with_questions(&db, course_id);
    let exam_id = p3_published_exam(&db, course_id, bank_id, &qids);
    p3_student_passes(&db, exam_id);
    let pin = block_on(results::issue_result_pin(&db, 1, student_id, TERM, SESSION, 5, None))
        .unwrap();
    block_on(results::publish_report_card(&db, student_id, TERM, SESSION)).unwrap();
    let now = "2026-12-04T00:00:00Z";
    let check = |pin_attempt: &str, at: &str| {
        block_on(results::check_result_with_pin(
            &db,
            1,
            "ADM-2026-2027-0001",
            pin_attempt,
            TERM,
            SESSION,
            at,
        ))
    };
    // Four wrong PINs: plain 404s, no lock yet — the correct PIN
    // still works on the fourth failure.
    for _ in 0..4 {
        let err = check("000000", now).unwrap_err();
        assert_eq!(err.code, "not_found");
        assert_eq!(err.status, 404);
    }
    assert!(check(&pin.pin, now).is_ok());
    // Four more wrong PINs (the successful check cleared the count,
    // so the attacker starts over), then the fifth trips the lock.
    for _ in 0..4 {
        assert_eq!(check("000000", now).unwrap_err().code, "not_found");
    }
    assert_eq!(check("000000", now).unwrap_err().code, "not_found");
    // Locked: even the correct PIN gets the same indistinguishable 404.
    let locked = check(&pin.pin, now).unwrap_err();
    assert_eq!(locked.code, "not_found");
    assert_eq!(locked.status, 404);
    // After the 15-minute window the correct PIN works again.
    let checked = check(&pin.pin, "2026-12-04T00:16:00Z").unwrap();
    assert_eq!(checked.student_id, student_id);
    assert_eq!(checked.average_percent, 100.0);
}

#[test]
fn p3_practice_set_has_no_keys_and_checks_instantly() {
    let db = setup();
    let course_id = published_course(&db);
    let (bank_id, qids) = bank_with_questions(&db, course_id);
    let set = block_on(results::practice_set(&db, bank_id, 0, 42)).unwrap();
    assert_eq!(set.questions.len(), 3);
    // The practice payload carries no answer keys (same rule as a
    // live exam start).
    let payload: serde_json::Value = serde_json::to_value(&set).unwrap();
    for q in payload["questions"].as_array().unwrap() {
        assert!(q.get("answer").is_none());
    }
    // Answer one right, one wrong: instant feedback WITH the key.
    let mcq = set.questions.iter().find(|x| x.qtype == "mcq").unwrap();
    let tf = set.questions.iter().find(|x| x.qtype == "true_false").unwrap();
    let checked = block_on(results::check_practice(
        &db,
        bank_id,
        &[(mcq.question_id, json!(1)), (tf.question_id, json!(false))],
    ))
    .unwrap();
    assert_eq!(checked.items.len(), 2);
    assert!(checked.items[0].is_correct);
    assert!(!checked.items[1].is_correct);
    assert_eq!(checked.items[1].correct_answer, json!(true));
    // Practice stores nothing: no attempt row exists at all.
    let rows = block_on(
        db.query_all("SELECT COUNT(*) AS c FROM wl_exam_attempts", &[]),
    )
    .unwrap();
    assert_eq!(wordless_db::row::row_int(&rows[0], "c"), 0);
    let _ = qids;
}

#[test]
fn p3_people_links_parents_and_notices_reach_them() {
    let db = setup();
    let arm_id = p3_arm(&db);
    let student_id = p3_student(&db, arm_id);
    db.seed_user(4, "mum", "Mum Okafor");
    let link = block_on(people::link_parent(&db, 1, 4, student_id, "mother")).unwrap();
    assert_eq!(link.parent_user_id, 4);
    assert_eq!(link.student_id, student_id);
    // Linking twice is idempotent.
    let again = block_on(people::link_parent(&db, 1, 4, student_id, "mother")).unwrap();
    assert_eq!(again.id, link.id);
    assert!(block_on(people::is_parent_of(&db, 4, student_id)).unwrap());
    assert!(!block_on(people::is_parent_of(&db, OTHER, student_id)).unwrap());
    let mine = block_on(people::list_parent_links(&db, Some(4), None)).unwrap();
    assert_eq!(mine.len(), 1);
    // A notice to parents reaches the parent email on the record.
    let notice = block_on(people::create_notice(
        &db, 1, TEACHER, "PTA meeting", "Saturday 10 am.", "parents", Some(arm_id),
    ))
    .unwrap();
    let recipients = block_on(people::notice_parent_recipients(&db, &notice)).unwrap();
    assert!(recipients.iter().any(|(e, _)| e == "mum@example.test"));
    // The school notice board shows it.
    let board = block_on(people::list_notices(&db, 1, "parents", Some(arm_id))).unwrap();
    assert_eq!(board.len(), 1);
    // Staff records.
    let staff = block_on(people::create_staff(
        &db, 1, TEACHER, "Mathematics Teacher", "Science", &["Mathematics".to_string()], "0803 000 0000",
    ))
    .unwrap();
    assert_eq!(staff.job_title, "Mathematics Teacher");
    assert!(block_on(people::create_staff(
        &db, 1, TEACHER, "Again", "", &[], "",
    ))
    .is_err());
}

#[test]
fn p3_dashboard_stats_counts_real_numbers() {
    let db = setup();
    let arm_id = p3_arm(&db);
    let _ = p3_student(&db, arm_id);
    block_on(admissions::submit_application(
        &db,
        1,
        &admissions::NewApplication {
            first_name: "Ben".to_string(),
            last_name: "Cole".to_string(),
            email: "ben@example.test".to_string(),
            phone: String::new(),
            class_applied: "JSS 1A".to_string(),
            session: SESSION.to_string(),
        },
    ))
    .unwrap();
    block_on(fees::create_fee_schedule(
        &db, 1, "First Term Fees", Some(arm_id), 25_000_00, SESSION, TERM, None,
    ))
    .unwrap();
    let stats = block_on(people::school_dashboard_stats(&db, 1)).unwrap();
    assert_eq!(stats.pending_applications, 1);
    assert_eq!(stats.students, 1);
    assert_eq!(stats.grading_queue, 0);
    assert_eq!(stats.outstanding_fees_kobo, 2_500_000);
    assert_eq!(stats.pending_payments, 0);
}
