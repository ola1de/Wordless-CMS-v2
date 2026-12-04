-- WORDLESS v3 P3 — Edu as a full school portal (Package B).
--
-- Adds the P3 Edu tables (admissions, students + class arms,
-- academics, attendance, fees, people, notices, result PINs and
-- report-card publication) and the term/session columns the
-- broadsheet and report card group by on wl_exams (additive ALTERs
-- only — the v2 school tables are untouched otherwise).
--
-- Design decisions (recorded, not hidden):
-- * Money is integer kobo (v2 rule, 01-design-tokens §7): fee
--   schedules and payments store amount_kobo; formatting happens
--   at render time (naira, ₦25,000).
-- * Result PINs are stored as SHA-256 hashes only; the plain PIN
--   is returned once, at creation, for the school to distribute.
--   There is no brute-force rate limit on the checker yet (P4).
-- * New tables carry site_id (default 1) so per-site isolation
--   can be enforced later; the v2 school tables remain
--   network-wide (P2 known limit, unchanged here).
-- * Report cards and admission letters are server-rendered HTML
--   with a print stylesheet (the v2 certificate pattern, Q13) —
--   the browser prints/saves them as PDF. There is no PDF library
--   in the Worker, so no true server-side PDF is claimed.
-- * No new cron trigger (account is at 5/5 free triggers): the
--   expired-attempt sweep already lives on the school Worker's
--   5-minute trigger; nothing here needs a new one.

-- Class arms: "JSS 1A", "SS 2 Science", one per session.
CREATE TABLE IF NOT EXISTS wl_edu_class_arms (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  name TEXT NOT NULL,
  session TEXT NOT NULL DEFAULT '',
  class_teacher_id INTEGER,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (site_id, name, session)
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_class_arms_site ON wl_edu_class_arms (site_id, session);

-- Subjects (class_arm_id NULL = taught school-wide).
CREATE TABLE IF NOT EXISTS wl_edu_subjects (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  name TEXT NOT NULL,
  code TEXT NOT NULL DEFAULT '',
  class_arm_id INTEGER REFERENCES wl_edu_class_arms (id),
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_subjects_arm ON wl_edu_subjects (class_arm_id, name);

-- Schemes of work: one topic per subject, term and week.
CREATE TABLE IF NOT EXISTS wl_edu_schemes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  subject_id INTEGER NOT NULL REFERENCES wl_edu_subjects (id),
  term TEXT NOT NULL DEFAULT '',
  week INTEGER NOT NULL DEFAULT 1 CHECK (week >= 1 AND week <= 14),
  topic TEXT NOT NULL,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_schemes_subject ON wl_edu_schemes (subject_id, term, week);

-- Timetables: one row per class arm, day and period.
CREATE TABLE IF NOT EXISTS wl_edu_timetables (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  class_arm_id INTEGER NOT NULL REFERENCES wl_edu_class_arms (id),
  day_of_week INTEGER NOT NULL CHECK (day_of_week >= 1 AND day_of_week <= 7),
  period INTEGER NOT NULL CHECK (period >= 1),
  subject_id INTEGER NOT NULL REFERENCES wl_edu_subjects (id),
  teacher_id INTEGER,
  start_time TEXT NOT NULL DEFAULT '',
  end_time TEXT NOT NULL DEFAULT '',
  UNIQUE (class_arm_id, day_of_week, period)
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_timetables_arm ON wl_edu_timetables (class_arm_id, day_of_week, period);

-- Assignments (course-linked for CBT courses, subject/class-linked
-- for school classes; at least one of course_id / subject_id is set).
CREATE TABLE IF NOT EXISTS wl_edu_assignments (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  course_id INTEGER REFERENCES wl_courses (id),
  subject_id INTEGER REFERENCES wl_edu_subjects (id),
  class_arm_id INTEGER REFERENCES wl_edu_class_arms (id),
  title TEXT NOT NULL,
  instructions TEXT NOT NULL DEFAULT '',
  due_at TEXT,
  created_by INTEGER NOT NULL,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_assignments_class ON wl_edu_assignments (class_arm_id, due_at);
CREATE INDEX IF NOT EXISTS idx_wl_edu_assignments_course ON wl_edu_assignments (course_id, due_at);

-- Lesson notes: teacher-written notes per subject (and class arm).
CREATE TABLE IF NOT EXISTS wl_edu_lesson_notes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  subject_id INTEGER NOT NULL REFERENCES wl_edu_subjects (id),
  class_arm_id INTEGER REFERENCES wl_edu_class_arms (id),
  title TEXT NOT NULL,
  content TEXT NOT NULL DEFAULT '',
  teacher_id INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_lesson_notes_subject ON wl_edu_lesson_notes (subject_id, created_at);

-- Admissions: one application per applicant. status: submitted,
-- screened, admitted, rejected, withdrawn. admission_number and
-- student_id are set on admission.
CREATE TABLE IF NOT EXISTS wl_edu_applications (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  first_name TEXT NOT NULL,
  last_name TEXT NOT NULL,
  email TEXT NOT NULL,
  phone TEXT NOT NULL DEFAULT '',
  class_applied TEXT NOT NULL,
  session TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'submitted'
    CHECK (status IN ('submitted', 'screened', 'admitted', 'rejected', 'withdrawn')),
  screening_score INTEGER,
  screening_notes TEXT NOT NULL DEFAULT '',
  admission_number TEXT,
  student_id INTEGER REFERENCES wl_edu_students (id),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_applications_status ON wl_edu_applications (site_id, status, created_at);

-- Students: the school record. user_id is NULL until the student
-- has a site account; parent_user_id is NULL until a parent account
-- is linked. status: active, graduated, withdrawn.
CREATE TABLE IF NOT EXISTS wl_edu_students (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  user_id INTEGER,
  admission_number TEXT NOT NULL UNIQUE,
  first_name TEXT NOT NULL,
  last_name TEXT NOT NULL,
  email TEXT NOT NULL,
  phone TEXT NOT NULL DEFAULT '',
  class_arm_id INTEGER REFERENCES wl_edu_class_arms (id),
  session TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'active'
    CHECK (status IN ('active', 'graduated', 'withdrawn')),
  parent_user_id INTEGER,
  parent_email TEXT NOT NULL DEFAULT '',
  parent_phone TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_students_arm ON wl_edu_students (class_arm_id, status);
CREATE INDEX IF NOT EXISTS idx_wl_edu_students_user ON wl_edu_students (user_id);
CREATE INDEX IF NOT EXISTS idx_wl_edu_students_parent ON wl_edu_students (parent_user_id);

-- Attendance registers: one row per student per day per class arm.
CREATE TABLE IF NOT EXISTS wl_edu_attendance (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  class_arm_id INTEGER NOT NULL REFERENCES wl_edu_class_arms (id),
  student_id INTEGER NOT NULL REFERENCES wl_edu_students (id),
  date TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'present'
    CHECK (status IN ('present', 'absent', 'late', 'excused')),
  marked_by INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  UNIQUE (class_arm_id, student_id, date)
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_attendance_arm_date ON wl_edu_attendance (class_arm_id, date);
CREATE INDEX IF NOT EXISTS idx_wl_edu_attendance_student ON wl_edu_attendance (student_id, date);

-- Staff records: one row per staff user (teacher, bursar, ...).
CREATE TABLE IF NOT EXISTS wl_edu_staff (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  user_id INTEGER NOT NULL UNIQUE,
  job_title TEXT NOT NULL,
  department TEXT NOT NULL DEFAULT '',
  subjects_json TEXT NOT NULL DEFAULT '[]',
  phone TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_staff_site ON wl_edu_staff (site_id, job_title);

-- Parent links: a parent account linked to one or more children.
CREATE TABLE IF NOT EXISTS wl_edu_parent_links (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  parent_user_id INTEGER NOT NULL,
  student_id INTEGER NOT NULL REFERENCES wl_edu_students (id),
  relationship TEXT NOT NULL DEFAULT 'parent',
  created_at TEXT NOT NULL,
  UNIQUE (parent_user_id, student_id)
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_parent_links_parent ON wl_edu_parent_links (parent_user_id);
CREATE INDEX IF NOT EXISTS idx_wl_edu_parent_links_student ON wl_edu_parent_links (student_id);

-- Notices: inbox + email (Mail kernel). audience: all, parents,
-- teachers, students. class_arm_id NULL = whole school.
CREATE TABLE IF NOT EXISTS wl_edu_notices (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  title TEXT NOT NULL,
  body TEXT NOT NULL,
  audience TEXT NOT NULL DEFAULT 'all'
    CHECK (audience IN ('all', 'parents', 'teachers', 'students')),
  class_arm_id INTEGER REFERENCES wl_edu_class_arms (id),
  created_by INTEGER NOT NULL,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_notices_audience ON wl_edu_notices (site_id, audience, created_at);

-- Fee schedules: one charge per class arm (NULL = whole school),
-- term and session, in kobo.
CREATE TABLE IF NOT EXISTS wl_edu_fee_schedules (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  name TEXT NOT NULL,
  class_arm_id INTEGER REFERENCES wl_edu_class_arms (id),
  amount_kobo INTEGER NOT NULL CHECK (amount_kobo >= 0),
  session TEXT NOT NULL DEFAULT '',
  term TEXT NOT NULL DEFAULT '',
  due_date TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_fee_schedules_arm ON wl_edu_fee_schedules (class_arm_id, session, term);

-- Fee payments: one row per payment attempt. reference is
-- server-generated (WLF-...); status is set ONLY by the
-- server-side verify step, never by the browser. receipt_no is
-- set on verification (WL-RCT-...).
CREATE TABLE IF NOT EXISTS wl_edu_fee_payments (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  student_id INTEGER NOT NULL REFERENCES wl_edu_students (id),
  fee_schedule_id INTEGER NOT NULL REFERENCES wl_edu_fee_schedules (id),
  reference TEXT NOT NULL UNIQUE,
  provider TEXT NOT NULL DEFAULT 'mock'
    CHECK (provider IN ('mock', 'paystack', 'flutterwave')),
  amount_kobo INTEGER NOT NULL CHECK (amount_kobo >= 0),
  status TEXT NOT NULL DEFAULT 'pending'
    CHECK (status IN ('pending', 'verified', 'failed')),
  receipt_no TEXT UNIQUE,
  verified_at TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_fee_payments_student ON wl_edu_fee_payments (student_id, status);
CREATE INDEX IF NOT EXISTS idx_wl_edu_fee_payments_reference ON wl_edu_fee_payments (reference);

-- Result PINs: SHA-256 hash only; the plain PIN is shown once at
-- creation. max_uses limits how often one PIN can check a result.
CREATE TABLE IF NOT EXISTS wl_edu_result_pins (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  student_id INTEGER NOT NULL REFERENCES wl_edu_students (id),
  pin_hash TEXT NOT NULL,
  term TEXT NOT NULL DEFAULT '',
  session TEXT NOT NULL DEFAULT '',
  class_arm_id INTEGER REFERENCES wl_edu_class_arms (id),
  used_count INTEGER NOT NULL DEFAULT 0,
  max_uses INTEGER NOT NULL DEFAULT 5 CHECK (max_uses >= 1),
  expires_at TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_result_pins_student ON wl_edu_result_pins (student_id, term, session);

-- Report-card publication: one row per student, term and session.
-- The card itself is computed from wl_results; this row is the
-- publish flag (and the trigger for the result-released mail).
CREATE TABLE IF NOT EXISTS wl_edu_report_cards (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  student_id INTEGER NOT NULL REFERENCES wl_edu_students (id),
  term TEXT NOT NULL DEFAULT '',
  session TEXT NOT NULL DEFAULT '',
  class_arm_id INTEGER REFERENCES wl_edu_class_arms (id),
  published INTEGER NOT NULL DEFAULT 0,
  published_at TEXT,
  created_at TEXT NOT NULL,
  UNIQUE (student_id, term, session)
);
CREATE INDEX IF NOT EXISTS idx_wl_edu_report_cards_class ON wl_edu_report_cards (class_arm_id, term, session, published);

-- Term/session grouping for the broadsheet and report card.
ALTER TABLE wl_exams ADD COLUMN term TEXT NOT NULL DEFAULT '';
ALTER TABLE wl_exams ADD COLUMN session TEXT NOT NULL DEFAULT '';
