/**
 * School (§6.3, P9) — the school portal + CBT in the admin: courses
 * and lessons, enrolments, question banks, exams, the manual grading
 * queue, results, and certificates. The same page is the exam-taking
 * UI for a logged-in student: "My exams" lists the courses they are
 * enrolled in, starts an attempt, and shows the result.
 *
 * Honest limits, shown on the page: no live proctoring, no webcam
 * monitoring, no lockdown browser. The controls that ARE provided
 * are server-side timing, shuffled question order, attempt limits,
 * exam windows, and enrolment-only access.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatDateTime } from "../lib/format";
import RevisionsPanel from "../components/RevisionsPanel";
import type {
  SchoolApplication,
  SchoolAssignment,
  SchoolAttendanceEntry,
  SchoolAttendanceSummary,
  SchoolAttempt,
  SchoolBroadsheetRow,
  SchoolCertificate,
  SchoolClassArm,
  SchoolCourse,
  SchoolCourseList,
  SchoolDashboardStats,
  SchoolDebtorRow,
  SchoolEnrolment,
  SchoolExam,
  SchoolFeeBalance,
  SchoolFeeSchedule,
  SchoolGradingItem,
  SchoolLesson,
  SchoolLessonNote,
  SchoolNotice,
  SchoolParentLink,
  SchoolPracticeCheckResult,
  SchoolPracticeQuestion,
  SchoolPracticeSet,
  SchoolQuestion,
  SchoolQuestionBank,
  SchoolReportCard,
  SchoolResult,
  SchoolResultPinIssue,
  SchoolSchemeItem,
  SchoolStaffMember,
  SchoolStudent,
  SchoolSubject,
  SchoolTimetableEntry,
  User,
} from "../lib/types";
import { formatNaira } from "../lib/types";
import {
  Alert,
  Badge,
  Button,
  Card,
  EmptyState,
  Input,
  Select,
  Skeleton,
  Table,
  Tabs,
} from "../components/elements";

type TabId =
  | "courses"
  | "my-exams"
  | "grading"
  | "certificates"
  | "admissions"
  | "students"
  | "attendance"
  | "academics"
  | "fees"
  | "results"
  | "people";

export function SchoolPage({
  timezone,
  user,
}: {
  timezone: string;
  user: User;
}): React.ReactElement {
  const [tab, setTab] = useState<TabId>("courses");
  const [error, setError] = useState<string | null>(null);
  return (
    <div>
      {error !== null ? (
        <Alert tone="err" title="School" onDismiss={() => setError(null)}>
          {error}
        </Alert>
      ) : null}
      <p className="row-sub">
        No live proctoring, webcam monitoring, or lockdown browser. Exam integrity comes from
        server-side timing, shuffled question order, attempt limits, exam windows, and
        enrolment-only access.
      </p>
      <Tabs
        ariaLabel="School sections"
        value={tab}
        onChange={(id) => setTab(id as TabId)}
        tabs={[
          { id: "courses", label: "Courses" },
          { id: "my-exams", label: "My exams" },
          { id: "grading", label: "Grading queue" },
          { id: "certificates", label: "Certificates" },
          { id: "admissions", label: "Admissions" },
          { id: "students", label: "Students" },
          { id: "attendance", label: "Attendance" },
          { id: "academics", label: "Academics" },
          { id: "fees", label: "Fees" },
          { id: "results", label: "Results" },
          { id: "people", label: "Staff & parents" },
        ]}
      />
      {tab === "courses" ? (
        <CoursesTab timezone={timezone} user={user} onError={setError} />
      ) : null}
      {tab === "my-exams" ? <MyExamsTab onError={setError} /> : null}
      {tab === "grading" ? <GradingTab timezone={timezone} onError={setError} /> : null}
      {tab === "certificates" ? <CertificatesTab timezone={timezone} onError={setError} /> : null}
      {tab === "admissions" ? <AdmissionsTab onError={setError} /> : null}
      {tab === "students" ? <StudentsTab onError={setError} /> : null}
      {tab === "attendance" ? <AttendanceTab onError={setError} /> : null}
      {tab === "academics" ? <AcademicsTab onError={setError} /> : null}
      {tab === "fees" ? <FeesTab onError={setError} /> : null}
      {tab === "results" ? <ResultsTab onError={setError} /> : null}
      {tab === "people" ? <PeopleTab onError={setError} /> : null}
    </div>
  );
}

function CoursesTab({
  timezone,
  user,
  onError,
}: {
  timezone: string;
  user: User;
  onError: (msg: string) => void;
}): React.ReactElement {
  const [list, setList] = useState<SchoolCourseList | null>(null);
  const [page, setPage] = useState(1);
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [creating, setCreating] = useState(false);
  const [selected, setSelected] = useState<SchoolCourse | null>(null);

  const load = useCallback(async () => {
    try {
      setList(await api.get<SchoolCourseList>(`/api/school/courses?page=${page}&per_page=20`));
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load courses.");
    }
  }, [page, onError]);

  useEffect(() => {
    void load();
  }, [load]);

  const create = async (): Promise<void> => {
    if (title.trim() === "") return;
    setCreating(true);
    try {
      const course = await api.post<SchoolCourse>("/api/school/courses", { title, description });
      setTitle("");
      setDescription("");
      await load();
      setSelected(course);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to create course.");
    } finally {
      setCreating(false);
    }
  };

  const publish = async (c: SchoolCourse): Promise<void> => {
    try {
      await api.put<SchoolCourse>(`/api/school/courses/${c.id}`, {
        status: c.status === "published" ? "draft" : "published",
      });
      await load();
      setSelected(null);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to change course status.");
    }
  };

  const enrol = async (c: SchoolCourse): Promise<void> => {
    try {
      await api.post(`/api/school/courses/${c.id}/enrol`, {});
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to enrol.");
    }
  };

  return (
    <div>
      <Card title="Courses" sub={list !== null ? `${list.total} courses` : undefined}>
        <div className="toolbar">
          <Input label="New course title" value={title} onChange={(e) => setTitle(e.target.value)} placeholder="e.g. Rust 101" />
          <Input label="Description" value={description} onChange={(e) => setDescription(e.target.value)} placeholder="What the course covers…" />
          <Button icon="plus" disabled={creating || title.trim() === ""} onClick={() => void create()}>
            Create course
          </Button>
        </div>
        {list === null ? (
          <Skeleton height={180} label="Loading courses" />
        ) : list.items.length === 0 ? (
          <EmptyState icon="book" title="No courses yet" description="Create the first course above. A course starts as a draft — publish it before students can enrol." />
        ) : (
          <Table
            caption="Courses"
            columns={[
              { key: "course", label: "Course" },
              { key: "instructor", label: "Instructor" },
              { key: "lessons", label: "Lessons" },
              { key: "students", label: "Students" },
              { key: "status", label: "Status" },
              { key: "actions", label: "Actions" },
            ]}
            rows={list.items.map((c) => ({
              course: (
                <span>
                  <span className="row-title">{c.title}</span>
                  <span className="row-sub">{c.description}</span>
                </span>
              ),
              instructor: c.instructorName || `@${c.instructorLogin}`,
              lessons: String(c.lessonCount),
              students: String(c.enrolmentCount),
              status: <Badge tone={c.status === "published" ? "teal" : "amber"}>{c.status}</Badge>,
              actions: (
                <span>
                  <Button size="small" onClick={() => setSelected(c)}>Manage</Button>{" "}
                  {c.instructorId === user.id || user.role === "administrator" ? (
                    <Button size="small" onClick={() => void publish(c)}>
                      {c.status === "published" ? "Unpublish" : "Publish"}
                    </Button>
                  ) : null}{" "}
                  {c.status === "published" ? (
                    <Button size="small" onClick={() => void enrol(c)}>Enrol</Button>
                  ) : null}
                </span>
              ),
            }))}
          />
        )}
        {list !== null && list.total > 20 ? (
          <div className="pagination">
            <Button size="small" icon="chevronLeft" disabled={page <= 1} onClick={() => setPage(page - 1)}>
              Previous
            </Button>
            <span>Page {page}</span>
            <Button size="small" icon="chevronRight" disabled={list.items.length < 20} onClick={() => setPage(page + 1)}>
              Next
            </Button>
          </div>
        ) : null}
      </Card>
      {selected !== null ? (
        <CourseDetail course={selected} timezone={timezone} onError={onError} onClose={() => setSelected(null)} />
      ) : null}
    </div>
  );
}

function CourseDetail({
  course,
  timezone,
  onError,
  onClose,
}: {
  course: SchoolCourse;
  timezone: string;
  onError: (msg: string) => void;
  onClose: () => void;
}): React.ReactElement {
  const [lessons, setLessons] = useState<SchoolLesson[]>([]);
  const [enrolments, setEnrolments] = useState<SchoolEnrolment[]>([]);
  const [banks, setBanks] = useState<SchoolQuestionBank[]>([]);
  const [exams, setExams] = useState<SchoolExam[]>([]);
  const [lessonTitle, setLessonTitle] = useState("");
  const [lessonContent, setLessonContent] = useState("");
  const [bankTitle, setBankTitle] = useState("");
  const [examTitle, setExamTitle] = useState("");
  const [examBankId, setExamBankId] = useState("");
  const [selectedBank, setSelectedBank] = useState<SchoolQuestionBank | null>(null);

  const load = useCallback(async () => {
    try {
      const [l, e, b, x] = await Promise.all([
        api.get<{ items: SchoolLesson[] }>(`/api/school/courses/${course.id}/lessons`),
        api.get<{ items: SchoolEnrolment[] }>(`/api/school/courses/${course.id}/enrolments`),
        api.get<{ items: SchoolQuestionBank[] }>(`/api/school/courses/${course.id}/banks`),
        api.get<{ items: SchoolExam[] }>(`/api/school/courses/${course.id}/exams`),
      ]);
      setLessons(l.items);
      setEnrolments(e.items);
      setBanks(b.items);
      setExams(x.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load course detail.");
    }
  }, [course.id, onError]);

  useEffect(() => {
    void load();
  }, [load]);

  const addLesson = async (): Promise<void> => {
    if (lessonTitle.trim() === "") return;
    try {
      await api.post(`/api/school/courses/${course.id}/lessons`, {
        title: lessonTitle,
        content: lessonContent,
      });
      setLessonTitle("");
      setLessonContent("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to add lesson.");
    }
  };

  const completeLesson = async (lessonId: number): Promise<void> => {
    try {
      await api.post(`/api/school/lessons/${lessonId}/complete`, {});
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to complete lesson.");
    }
  };

  const addBank = async (): Promise<void> => {
    if (bankTitle.trim() === "") return;
    try {
      await api.post(`/api/school/courses/${course.id}/banks`, { title: bankTitle });
      setBankTitle("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to add question bank.");
    }
  };

  const addExam = async (): Promise<void> => {
    if (examTitle.trim() === "" || examBankId === "") return;
    try {
      await api.post(`/api/school/courses/${course.id}/exams`, {
        title: examTitle,
        bankId: Number(examBankId),
        durationMinutes: 30,
        maxAttempts: 1,
        passMarkPercent: 50,
      });
      setExamTitle("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to add exam.");
    }
  };

  const publishExam = async (exam: SchoolExam): Promise<void> => {
    try {
      await api.put<SchoolExam>(`/api/school/exams/${exam.id}`, {
        status: exam.status === "published" ? "draft" : "published",
      });
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to change exam status.");
    }
  };

  return (
    <Card title={course.title} sub={`${course.slug} · ${course.status}`}>
      <div className="toolbar">
        <Button size="small" onClick={onClose}>Close</Button>
        <a className="row-sub" href={`/school/courses/${course.slug}`} target="_blank" rel="noreferrer">
          View public course page
        </a>
      </div>
      {/* Kernel 3: one revision history per course — who changed
          what and when, with one-click restore. */}
      <RevisionsPanel kind="course" entityId={course.id} onRestored={() => void load()} />
      <h3>Lessons ({lessons.length})</h3>
      <div className="toolbar">
        <Input label="Lesson title" value={lessonTitle} onChange={(e) => setLessonTitle(e.target.value)} placeholder="Lesson title" />
        <Input label="Content" value={lessonContent} onChange={(e) => setLessonContent(e.target.value)} placeholder="Lesson content…" />
        <Button icon="plus" disabled={lessonTitle.trim() === ""} onClick={() => void addLesson()}>
          Add lesson
        </Button>
      </div>
      {lessons.length === 0 ? (
        <EmptyState icon="book" title="No lessons yet" description="Add the first lesson above." />
      ) : (
        <Table
          caption="Lessons"
          columns={[
            { key: "lesson", label: "Lesson" },
            { key: "duration", label: "Minutes" },
            { key: "done", label: "Completed" },
            { key: "actions", label: "Actions" },
          ]}
          rows={lessons.map((l) => ({
            lesson: <span className="row-title">{l.title}</span>,
            duration: String(l.durationMinutes),
            done: l.completed ? "Yes" : "—",
            actions: l.completed ? null : (
              <Button size="small" onClick={() => void completeLesson(l.id)}>Mark complete</Button>
            ),
          }))}
        />
      )}
      <h3>Students ({enrolments.length})</h3>
      {enrolments.length === 0 ? (
        <p className="row-sub">No enrolments yet.</p>
      ) : (
        <Table
          caption="Enrolments"
          columns={[
            { key: "student", label: "Student" },
            { key: "status", label: "Status" },
            { key: "progress", label: "Progress" },
            { key: "enrolled", label: "Enrolled" },
          ]}
          rows={enrolments.map((e) => ({
            student: (
              <span>
                <span className="row-title">{e.displayName || e.login}</span>
                <span className="row-sub">@{e.login}</span>
              </span>
            ),
            status: <Badge tone={e.status === "completed" ? "teal" : "amber"}>{e.status}</Badge>,
            progress: `${e.lessonsCompleted}/${e.lessonsTotal} lessons`,
            enrolled: formatDateTime(e.enrolledAt, timezone),
          }))}
        />
      )}
      <h3>Question banks ({banks.length})</h3>
      <div className="toolbar">
        <Input label="Bank title" value={bankTitle} onChange={(e) => setBankTitle(e.target.value)} placeholder="e.g. Week 1" />
        <Button icon="plus" disabled={bankTitle.trim() === ""} onClick={() => void addBank()}>
          Add bank
        </Button>
      </div>
      {banks.map((b) => (
        <p key={b.id}>
          <Button size="small" onClick={() => setSelectedBank(selectedBank?.id === b.id ? null : b)}>
            {b.title} ({b.questionCount} questions)
          </Button>
        </p>
      ))}
      {selectedBank !== null ? (
        <BankDetail bank={selectedBank} onError={onError} />
      ) : null}
      <h3>Exams ({exams.length})</h3>
      <div className="toolbar">
        <Input label="Exam title" value={examTitle} onChange={(e) => setExamTitle(e.target.value)} placeholder="e.g. Week 1 Quiz" />
        <Select
          label="Question bank"
          value={examBankId}
          onChange={(e) => setExamBankId(e.target.value)}
        >
          <option value="">Choose a bank…</option>
          {banks.map((b) => (
            <option key={b.id} value={String(b.id)}>{b.title}</option>
          ))}
        </Select>
        <Button icon="plus" disabled={examTitle.trim() === "" || examBankId === ""} onClick={() => void addExam()}>
          Add exam
        </Button>
      </div>
      {exams.length === 0 ? (
        <p className="row-sub">No exams yet. Exams default to 30 minutes, 1 attempt, 50% pass mark — edit them from the API or a later pass.</p>
      ) : (
        <Table
          caption="Exams"
          columns={[
            { key: "exam", label: "Exam" },
            { key: "duration", label: "Minutes" },
            { key: "attempts", label: "Attempts" },
            { key: "pass", label: "Pass mark" },
            { key: "status", label: "Status" },
            { key: "actions", label: "Actions" },
          ]}
          rows={exams.map((x) => ({
            exam: <span className="row-title">{x.title}</span>,
            duration: String(x.durationMinutes),
            attempts: x.maxAttempts === 0 ? "Unlimited" : String(x.maxAttempts),
            pass: `${x.passMarkPercent}%`,
            status: <Badge tone={x.status === "published" ? "teal" : "amber"}>{x.status}</Badge>,
            actions: (
              <Button size="small" onClick={() => void publishExam(x)}>
                {x.status === "published" ? "Unpublish" : "Publish"}
              </Button>
            ),
          }))}
        />
      )}
    </Card>
  );
}

function BankDetail({ bank, onError }: { bank: SchoolQuestionBank; onError: (msg: string) => void }): React.ReactElement {
  const [questions, setQuestions] = useState<SchoolQuestion[]>([]);
  const [qtype, setQtype] = useState("mcq");
  const [text, setText] = useState("");
  const [options, setOptions] = useState("");
  const [answer, setAnswer] = useState("");
  const [marks, setMarks] = useState("1");

  const load = useCallback(async () => {
    try {
      const res = await api.get<{ items: SchoolQuestion[] }>(`/api/school/banks/${bank.id}/questions`);
      setQuestions(res.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load questions.");
    }
  }, [bank.id, onError]);

  useEffect(() => {
    void load();
  }, [load]);

  const add = async (): Promise<void> => {
    if (text.trim() === "") return;
    try {
      const opts = options.split(",").map((o) => o.trim()).filter((o) => o !== "");
      let parsedAnswer: unknown = null;
      if (qtype === "mcq") parsedAnswer = Number(answer);
      else if (qtype === "true_false") parsedAnswer = answer.toLowerCase() === "true";
      else if (qtype === "multi_select")
        parsedAnswer = answer.split(",").map((a) => Number(a.trim())).filter((n) => !Number.isNaN(n));
      await api.post(`/api/school/banks/${bank.id}/questions`, {
        type: qtype,
        questionText: text,
        options: opts,
        answer: parsedAnswer,
        modelAnswer: qtype === "short_answer" ? answer : "",
        marks: Number(marks) || 1,
      });
      setText("");
      setOptions("");
      setAnswer("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to add question.");
    }
  };

  return (
    <Card title={`Questions — ${bank.title}`} sub={`${questions.length} questions`}>
      <div className="toolbar">
        <Select
          label="Type"
          value={qtype}
          onChange={(e) => setQtype(e.target.value)}
        >
          <option value="mcq">Multiple choice</option>
          <option value="true_false">True / False</option>
          <option value="multi_select">Multi-select</option>
          <option value="short_answer">Short answer</option>
        </Select>
        <Input label="Question" value={text} onChange={(e) => setText(e.target.value)} placeholder="Question text…" />
        <Input
          label="Options (comma separated)"
          value={options}
          onChange={(e) => setOptions(e.target.value)}
          placeholder="e.g. 3, 4, 5"
        />
        <Input
          label={qtype === "mcq" ? "Correct option index (0-based)" : qtype === "true_false" ? "Answer (true/false)" : qtype === "multi_select" ? "Correct indices (comma separated)" : "Model answer (for the grader)"}
          value={answer}
          onChange={(e) => setAnswer(e.target.value)}
          placeholder={qtype === "short_answer" ? "e.g. Abuja" : "e.g. 1"}
        />
        <Input label="Marks" value={marks} onChange={(e) => setMarks(e.target.value)} placeholder="1" />
        <Button icon="plus" disabled={text.trim() === ""} onClick={() => void add()}>
          Add question
        </Button>
      </div>
      {questions.length === 0 ? (
        <EmptyState icon="book" title="No questions yet" description="Add the first question above. Short answers are graded by a teacher, never automatically." />
      ) : (
        <Table
          caption="Questions"
          columns={[
            { key: "q", label: "Question" },
            { key: "type", label: "Type" },
            { key: "marks", label: "Marks" },
            { key: "topic", label: "Topic" },
          ]}
          rows={questions.map((q) => ({
            q: <span className="row-title">{q.questionText}</span>,
            type: q.type.replace("_", " "),
            marks: String(q.marks),
            topic: q.topic || "—",
          }))}
        />
      )}
    </Card>
  );
}

function MyExamsTab({ onError }: { onError: (msg: string) => void }): React.ReactElement {
  const [courses, setCourses] = useState<SchoolCourseList | null>(null);
  const [selectedCourse, setSelectedCourse] = useState<SchoolCourse | null>(null);
  const [exams, setExams] = useState<SchoolExam[]>([]);
  const [attempt, setAttempt] = useState<SchoolAttempt | null>(null);
  const [answers, setAnswers] = useState<Record<number, unknown>>({});
  const [result, setResult] = useState<SchoolResult | null>(null);
  const [nowMs, setNowMs] = useState(Date.now());
  // Practice mode (P3): past questions, instant scoring, nothing
  // stored — practice never touches attempts, results or limits.
  const [practice, setPractice] = useState<SchoolPracticeSet | null>(null);
  const [practiceBankId, setPracticeBankId] = useState<number | null>(null);
  const [practiceAnswers, setPracticeAnswers] = useState<Record<number, unknown>>({});
  const [practiceResult, setPracticeResult] = useState<SchoolPracticeCheckResult | null>(null);

  const loadCourses = useCallback(async () => {
    try {
      setCourses(await api.get<SchoolCourseList>("/api/school/courses?page=1&per_page=20"));
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load courses.");
    }
  }, [onError]);

  useEffect(() => {
    void loadCourses();
  }, [loadCourses]);

  useEffect(() => {
    const t = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(t);
  }, []);

  const openCourse = async (c: SchoolCourse): Promise<void> => {
    setSelectedCourse(c);
    setAttempt(null);
    setResult(null);
    try {
      const res = await api.get<{ items: SchoolExam[] }>(`/api/school/courses/${c.id}/exams`);
      setExams(res.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load exams.");
    }
  };

  const start = async (exam: SchoolExam): Promise<void> => {
    try {
      const a = await api.post<SchoolAttempt>(`/api/school/exams/${exam.id}/start`, {});
      setAttempt(a);
      setResult(null);
      const saved: Record<number, unknown> = {};
      for (const ans of a.answers) {
        if (ans.answer !== null) saved[ans.questionId] = ans.answer;
      }
      setAnswers(saved);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to start exam.");
    }
  };

  const saveAnswer = async (questionId: number, value: unknown): Promise<void> => {
    if (attempt === null) return;
    setAnswers((prev) => ({ ...prev, [questionId]: value }));
    try {
      const a = await api.post<SchoolAttempt>(`/api/school/attempts/${attempt.id}/answers`, {
        questionId,
        answer: value,
      });
      setAttempt(a);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to save answer.");
    }
  };

  const submit = async (): Promise<void> => {
    if (attempt === null) return;
    try {
      const a = await api.post<SchoolAttempt>(`/api/school/attempts/${attempt.id}/submit`, {});
      setAttempt(a);
      try {
        const r = await api.get<SchoolResult>(`/api/school/attempts/${attempt.id}/result`);
        setResult(r);
      } catch {
        setResult(null);
      }
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to submit exam.");
    }
  };

  const startPractice = async (exam: SchoolExam): Promise<void> => {
    try {
      const set = await api.post<SchoolPracticeSet>(`/api/school/banks/${exam.bankId}/practice`, { count: 10 });
      setPractice(set);
      setPracticeBankId(exam.bankId);
      setPracticeAnswers({});
      setPracticeResult(null);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load practice questions.");
    }
  };

  const checkPractice = async (): Promise<void> => {
    if (practiceBankId === null || practice === null) return;
    const answers = practice.questions
      .filter((q) => practiceAnswers[q.questionId] !== undefined)
      .map((q) => ({ questionId: q.questionId, answer: practiceAnswers[q.questionId] }));
    if (answers.length === 0) return;
    try {
      const checked = await api.post<SchoolPracticeCheckResult>(
        `/api/school/banks/${practiceBankId}/practice/check`,
        { answers },
      );
      setPracticeResult(checked);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to check practice answers.");
    }
  };

  const remainingMs = attempt !== null ? Math.max(0, attempt.deadlineMs - nowMs) : 0;
  const remainingMin = Math.floor(remainingMs / 60000);
  const remainingSec = Math.floor((remainingMs % 60000) / 1000);

  return (
    <div>
      <Card title="My exams" sub="Enrol in a course, then sit its exams. The timer is enforced by the server — the clock here is only a display.">
        {courses === null ? (
          <Skeleton height={120} label="Loading courses" />
        ) : courses.items.length === 0 ? (
          <EmptyState icon="book" title="No courses yet" description="Enrol in a published course from the Courses tab first." />
        ) : (
          <div className="toolbar">
            {courses.items.map((c) => (
              <Button key={c.id} size="small" onClick={() => void openCourse(c)}>
                {c.title}
              </Button>
            ))}
          </div>
        )}
        {selectedCourse !== null ? (
          <div>
            <h3>{selectedCourse.title} — exams</h3>
            {exams.length === 0 ? (
              <p className="row-sub">No published exams for this course yet.</p>
            ) : (
              <Table
                caption="Exams"
                columns={[
                  { key: "exam", label: "Exam" },
                  { key: "duration", label: "Minutes" },
                  { key: "attempts", label: "Attempts used" },
                  { key: "pass", label: "Pass mark" },
                  { key: "actions", label: "Actions" },
                ]}
                rows={exams.map((x) => ({
                  exam: <span className="row-title">{x.title}</span>,
                  duration: String(x.durationMinutes),
                  attempts: `${x.attemptsUsed}${x.maxAttempts === 0 ? "" : ` / ${x.maxAttempts}`}`,
                  pass: `${x.passMarkPercent}%`,
                  actions: (
                    <span>
                      <Button size="small" onClick={() => void start(x)}>
                        Start exam
                      </Button>{" "}
                      <Button size="small" onClick={() => void startPractice(x)}>
                        Practice
                      </Button>
                    </span>
                  ),
                }))}
              />
            )}
          </div>
        ) : null}
      </Card>
      {practice !== null ? (
        <Card
          title="Practice mode"
          sub="Past questions from this bank, shuffled. Instant scoring — the correct answer shows after you check. Nothing is stored and practice never counts against your attempts."
        >
          {practice.questions.map((q) => {
            const checked = practiceResult?.items.find((i) => i.questionId === q.questionId);
            return (
              <div key={q.questionId} style={{ marginBottom: 16 }}>
                <p>
                  <strong>{q.questionText}</strong> <span className="row-sub">({q.marks} mark(s))</span>
                </p>
                {q.type === "short_answer" ? (
                  <div className="field">
                    <label htmlFor={`practice-${q.questionId}`}>Your answer</label>
                    <textarea
                      id={`practice-${q.questionId}`}
                      value={String(practiceAnswers[q.questionId] ?? "")}
                      onChange={(e) => setPracticeAnswers((prev) => ({ ...prev, [q.questionId]: e.target.value }))}
                      rows={3}
                    />
                  </div>
                ) : q.type === "true_false" ? (
                  <Select
                    label="Answer"
                    value={practiceAnswers[q.questionId] === true ? "true" : practiceAnswers[q.questionId] === false ? "false" : ""}
                    onChange={(e) => setPracticeAnswers((prev) => ({ ...prev, [q.questionId]: e.target.value === "true" }))}
                  >
                    <option value="">Choose…</option>
                    <option value="true">True</option>
                    <option value="false">False</option>
                  </Select>
                ) : q.type === "multi_select" ? (
                  <div>
                    {q.options.map((opt, i) => {
                      const current = Array.isArray(practiceAnswers[q.questionId])
                        ? (practiceAnswers[q.questionId] as number[])
                        : [];
                      const isChecked = current.includes(i);
                      return (
                        <label key={i} style={{ display: "block" }}>
                          <input
                            type="checkbox"
                            checked={isChecked}
                            onChange={() => {
                              const next = isChecked
                                ? current.filter((x) => x !== i)
                                : [...current, i];
                              setPracticeAnswers((prev) => ({ ...prev, [q.questionId]: next }));
                            }}
                          />{" "}
                          {opt}
                        </label>
                      );
                    })}
                  </div>
                ) : (
                  <Select
                    label="Answer"
                    value={practiceAnswers[q.questionId] === undefined ? "" : String(practiceAnswers[q.questionId] as number)}
                    onChange={(e) => setPracticeAnswers((prev) => ({ ...prev, [q.questionId]: Number(e.target.value) }))}
                  >
                    <option value="">Choose…</option>
                    {q.options.map((opt, i) => (
                      <option key={i} value={String(i)}>{opt}</option>
                    ))}
                  </Select>
                )}
                {checked !== undefined ? (
                  <p>
                    {checked.isCorrect
                      ? `Correct — ${checked.marksAwarded}/${checked.marks} mark(s).`
                      : `Not correct — ${checked.marksAwarded}/${checked.marks} mark(s). Correct answer: ${
                          typeof checked.correctAnswer === "string"
                            ? checked.correctAnswer
                            : JSON.stringify(checked.correctAnswer)
                        }`}
                    {checked.modelAnswer !== "" ? <span> {checked.modelAnswer}</span> : null}
                  </p>
                ) : null}
              </div>
            );
          })}
          <Button onClick={() => void checkPractice()}>Check practice</Button>
          {practiceResult !== null ? (
            <p>
              Total: {practiceResult.totalAwarded}/{practiceResult.totalMarks} mark(s).
            </p>
          ) : null}
        </Card>
      ) : null}
      {attempt !== null ? (
        <Card
          title={`Exam attempt — ${attempt.status}`}
          sub={`Time left: ${remainingMin}:${String(remainingSec).padStart(2, "0")} (server deadline) · Score so far: ${attempt.score}/${attempt.maxScore}`}
        >
          {attempt.status === "in_progress" ? (
            <div>
              {attempt.questions.map((q) => (
                <div key={q.questionId} style={{ marginBottom: 16 }}>
                  <p>
                    <strong>{q.questionText}</strong> <span className="row-sub">({q.marks} mark(s))</span>
                  </p>
                  {q.type === "short_answer" ? (
                    <div className="field">
                      <label htmlFor={`answer-${q.questionId}`}>Your answer</label>
                      <textarea
                        id={`answer-${q.questionId}`}
                        value={String(answers[q.questionId] ?? "")}
                        onChange={(e) => void saveAnswer(q.questionId, e.target.value)}
                        rows={3}
                        placeholder="Type your answer…"
                      />
                    </div>
                  ) : q.type === "true_false" ? (
                    <Select
                      label="Answer"
                      value={answers[q.questionId] === true ? "true" : answers[q.questionId] === false ? "false" : ""}
                      onChange={(e) => void saveAnswer(q.questionId, e.target.value === "true")}
                    >
                      <option value="">Choose…</option>
                      <option value="true">True</option>
                      <option value="false">False</option>
                    </Select>
                  ) : q.type === "multi_select" ? (
                    <div>
                      {q.options.map((opt, i) => {
                        const current = Array.isArray(answers[q.questionId])
                          ? (answers[q.questionId] as number[])
                          : [];
                        const checked = current.includes(i);
                        return (
                          <label key={i} style={{ display: "block" }}>
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={() => {
                                const next = checked
                                  ? current.filter((x) => x !== i)
                                  : [...current, i];
                                void saveAnswer(q.questionId, next);
                              }}
                            />{" "}
                            {opt}
                          </label>
                        );
                      })}
                    </div>
                  ) : (
                    <Select
                      label="Answer"
                      value={answers[q.questionId] === undefined ? "" : String(answers[q.questionId] as number)}
                      onChange={(e) => void saveAnswer(q.questionId, Number(e.target.value))}
                    >
                      <option value="">Choose…</option>
                      {q.options.map((opt, i) => (
                        <option key={i} value={String(i)}>{opt}</option>
                      ))}
                    </Select>
                  )}
                </div>
              ))}
              <Button onClick={() => void submit()}>Submit exam</Button>
            </div>
          ) : (
            <div>
              <p>
                Attempt {attempt.status}. Score: {attempt.score}/{attempt.maxScore}.
              </p>
              {attempt.answers.map((a) => {
                const q = attempt.questions.find((x) => x.questionId === a.questionId);
                return (
                  <p key={a.questionId}>
                    <strong>{q?.questionText ?? `Question ${a.questionId}`}</strong>
                    <br />
                    Your answer: {typeof a.answer === "string" ? a.answer : JSON.stringify(a.answer)}
                    <br />
                    {a.isCorrect === null
                      ? "Awaiting grading."
                      : a.isCorrect
                        ? `Correct — ${a.marksAwarded ?? 0} mark(s).`
                        : `Not correct — ${a.marksAwarded ?? 0} mark(s).`}
                    {a.graderFeedback ? <span> Feedback: {a.graderFeedback}</span> : null}
                  </p>
                );
              })}
              {result !== null ? (
                <p>
                  Result: {result.percent}% — {result.passed ? "Passed." : "Not passed."}
                  {result.certificateCode !== null ? (
                    <span>
                      {" "}
                      Certificate:{" "}
                      <a href={`/school/certificates/${result.certificateCode}`} target="_blank" rel="noreferrer">
                        {result.certificateCode}
                      </a>
                    </span>
                  ) : null}
                </p>
              ) : attempt.status === "awaiting_grading" ? (
                <p className="row-sub">Short answers are being graded by a teacher. Check back soon.</p>
              ) : null}
            </div>
          )}
        </Card>
      ) : null}
    </div>
  );
}

function GradingTab({ timezone, onError }: { timezone: string; onError: (msg: string) => void }): React.ReactElement {
  const [items, setItems] = useState<SchoolGradingItem[]>([]);
  const [marks, setMarks] = useState<Record<number, string>>({});
  const [feedback, setFeedback] = useState<Record<number, string>>({});

  const load = useCallback(async () => {
    try {
      const res = await api.get<{ items: SchoolGradingItem[] }>("/api/school/grading-queue");
      setItems(res.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load grading queue.");
    }
  }, [onError]);

  useEffect(() => {
    void load();
  }, [load]);

  const grade = async (item: SchoolGradingItem): Promise<void> => {
    const awarded = Number(marks[item.answerId] ?? "");
    if (Number.isNaN(awarded)) return;
    try {
      await api.post(`/api/school/answers/${item.answerId}/grade`, {
        marksAwarded: awarded,
        feedback: feedback[item.answerId] ?? "",
      });
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to grade answer.");
    }
  };

  return (
    <Card title="Grading queue" sub={`${items.length} short answers awaiting grading`}>
      {items.length === 0 ? (
        <EmptyState icon="check" title="Nothing to grade" description="Short-answer questions appear here once a student submits them." />
      ) : (
        <Table
          caption="Grading queue"
          columns={[
            { key: "q", label: "Question" },
            { key: "student", label: "Student" },
            { key: "answer", label: "Answer" },
            { key: "model", label: "Model answer" },
            { key: "grade", label: "Grade" },
          ]}
          rows={items.map((it) => (
            {
              q: (
                <span>
                  <span className="row-title">{it.questionText}</span>
                  <span className="row-sub">
                    {it.examTitle} · {it.marks} mark(s) · submitted {formatDateTime(new Date(it.submittedAtMs).toISOString(), timezone)}
                  </span>
                </span>
              ),
              student: `${it.studentName || it.studentLogin}`,
              answer: typeof it.answer === "string" ? it.answer : JSON.stringify(it.answer),
              model: it.modelAnswer || "—",
              grade: (
                <span>
                  <Input
                    label={`Marks (0–${it.marks})`}
                    value={marks[it.answerId] ?? ""}
                    onChange={(e) => setMarks((prev) => ({ ...prev, [it.answerId]: e.target.value }))}
                    placeholder="0"
                  />
                  <Input
                    label="Feedback"
                    value={feedback[it.answerId] ?? ""}
                    onChange={(e) => setFeedback((prev) => ({ ...prev, [it.answerId]: e.target.value }))}
                    placeholder="Optional feedback"
                  />
                  <Button size="small" onClick={() => void grade(it)}>
                    Grade
                  </Button>
                </span>
              ),
            }
          ))}
        />
      )}
    </Card>
  );
}

function CertificatesTab({ timezone, onError }: { timezone: string; onError: (msg: string) => void }): React.ReactElement {
  const [items, setItems] = useState<SchoolCertificate[]>([]);

  const load = useCallback(async () => {
    try {
      const res = await api.get<{ items: SchoolCertificate[] }>("/api/school/certificates");
      setItems(res.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load certificates.");
    }
  }, [onError]);

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <Card title="Certificates" sub={`${items.length} certificates`}>
      {items.length === 0 ? (
        <EmptyState icon="award" title="No certificates yet" description="Certificates issue automatically when a student passes an exam at or above the pass mark." />
      ) : (
        <Table
          caption="Certificates"
          columns={[
            { key: "code", label: "Code" },
            { key: "student", label: "Student" },
            { key: "course", label: "Course" },
            { key: "score", label: "Score" },
            { key: "issued", label: "Issued" },
          ]}
          rows={items.map((c) => ({
            code: (
              <a href={`/school/certificates/${c.code}`} target="_blank" rel="noreferrer">
                {c.code}
              </a>
            ),
            student: c.studentName || c.studentLogin,
            course: c.courseTitle,
            score: `${c.score}/${c.maxScore} (${c.percent}%)`,
            issued: formatDateTime(c.issuedAt, timezone),
          }))}
        />
      )}
    </Card>
  );
}

/* ------------------------------------------------------------------ P3 tabs */

function AdmissionsTab({ onError }: { onError: (msg: string) => void }): React.ReactElement {
  const [apps, setApps] = useState<SchoolApplication[]>([]);
  const [arms, setArms] = useState<SchoolClassArm[]>([]);
  const [status, setStatus] = useState("");
  const [scores, setScores] = useState<Record<number, string>>({});
  const [armFor, setArmFor] = useState<Record<number, string>>({});
  const [note, setNote] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const res = await api.get<{ items: SchoolApplication[] }>(
        `/api/school/admissions${status === "" ? "" : `?status=${encodeURIComponent(status)}`}`,
      );
      setApps(res.items);
      const a = await api.get<{ items: SchoolClassArm[] }>("/api/school/class-arms");
      setArms(a.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load applications.");
    }
  }, [status, onError]);

  useEffect(() => {
    void load();
  }, [load]);

  const screen = async (app: SchoolApplication): Promise<void> => {
    const score = Number(scores[app.id] ?? "");
    if (Number.isNaN(score)) return;
    try {
      await api.post(`/api/school/admissions/${app.id}/screen`, { score, notes: "" });
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to screen application.");
    }
  };

  const admit = async (app: SchoolApplication): Promise<void> => {
    const classArmId = Number(armFor[app.id] ?? "");
    if (Number.isNaN(classArmId)) return;
    try {
      const res = await api.post<{ student: { admissionNumber: string } }>(
        `/api/school/admissions/${app.id}/admit`,
        { classArmId },
      );
      setNote(`Admitted — admission number ${res.student.admissionNumber}.`);
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to admit application.");
    }
  };

  const reject = async (app: SchoolApplication): Promise<void> => {
    try {
      await api.post(`/api/school/admissions/${app.id}/reject`, {});
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to reject application.");
    }
  };

  return (
    <Card
      title="Admissions"
      sub="Applications come in from the public form at /school/admissions. Screen them, then admit into a class arm — admission sends the acceptance letter by email."
    >
      {note !== null ? <p>{note}</p> : null}
      <Select label="Filter by status" value={status} onChange={(e) => setStatus(e.target.value)}>
        <option value="">All</option>
        <option value="submitted">Submitted</option>
        <option value="screened">Screened</option>
        <option value="admitted">Admitted</option>
        <option value="rejected">Rejected</option>
      </Select>
      {apps.length === 0 ? (
        <EmptyState icon="mail" title="No applications" description="New applications from the public form appear here." />
      ) : (
        <Table
          caption="Applications"
          columns={[
            { key: "name", label: "Applicant" },
            { key: "class", label: "Class applied" },
            { key: "status", label: "Status" },
            { key: "score", label: "Screening" },
            { key: "actions", label: "Actions" },
          ]}
          rows={apps.map((a) => ({
            name: (
              <span>
                <span className="row-title">{a.firstName} {a.lastName}</span>
                <span className="row-sub">{a.email} · {a.phone}</span>
                {a.admissionNumber !== null ? <span className="row-sub"> · {a.admissionNumber}</span> : null}
              </span>
            ),
            class: `${a.classApplied} (${a.session})`,
            status: a.status,
            score: a.screeningScore === null ? "—" : String(a.screeningScore),
            actions: (
              <span>
                <Input
                  label="Score"
                  value={scores[a.id] ?? ""}
                  onChange={(e) => setScores((prev) => ({ ...prev, [a.id]: e.target.value }))}
                  placeholder="0–100"
                />
                <Button size="small" onClick={() => void screen(a)}>Screen</Button>{" "}
                <Select
                  label="Class arm"
                  value={armFor[a.id] ?? ""}
                  onChange={(e) => setArmFor((prev) => ({ ...prev, [a.id]: e.target.value }))}
                >
                  <option value="">Choose arm…</option>
                  {arms.map((arm) => (
                    <option key={arm.id} value={String(arm.id)}>{arm.name}</option>
                  ))}
                </Select>
                <Button size="small" onClick={() => void admit(a)}>Admit</Button>{" "}
                <Button size="small" onClick={() => void reject(a)}>Reject</Button>
              </span>
            ),
          }))}
        />
      )}
    </Card>
  );
}

function StudentsTab({ onError }: { onError: (msg: string) => void }): React.ReactElement {
  const [arms, setArms] = useState<SchoolClassArm[]>([]);
  const [students, setStudents] = useState<SchoolStudent[]>([]);
  const [armName, setArmName] = useState("");
  const [armSession, setArmSession] = useState("2026/2027");
  const [firstName, setFirstName] = useState("");
  const [lastName, setLastName] = useState("");
  const [email, setEmail] = useState("");
  const [phone, setPhone] = useState("");
  const [classArmId, setClassArmId] = useState("");
  const [session, setSession] = useState("2026/2027");
  const [parentEmail, setParentEmail] = useState("");
  const [parentPhone, setParentPhone] = useState("");
  const [promoteTo, setPromoteTo] = useState<Record<number, string>>({});

  const load = useCallback(async () => {
    try {
      const a = await api.get<{ items: SchoolClassArm[] }>("/api/school/class-arms");
      setArms(a.items);
      const s = await api.get<{ items: SchoolStudent[] }>("/api/school/students");
      setStudents(s.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load students.");
    }
  }, [onError]);

  useEffect(() => {
    void load();
  }, [load]);

  const createArm = async (): Promise<void> => {
    if (armName.trim() === "") return;
    try {
      await api.post("/api/school/class-arms", { name: armName, session: armSession });
      setArmName("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to create class arm.");
    }
  };

  const createStudent = async (): Promise<void> => {
    if (firstName.trim() === "" || lastName.trim() === "") return;
    try {
      await api.post("/api/school/students", {
        firstName,
        lastName,
        email,
        phone,
        classArmId: classArmId === "" ? null : Number(classArmId),
        session,
        parentEmail,
        parentPhone,
      });
      setFirstName("");
      setLastName("");
      setEmail("");
      setPhone("");
      setParentEmail("");
      setParentPhone("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to create student.");
    }
  };

  const promote = async (s: SchoolStudent): Promise<void> => {
    const target = Number(promoteTo[s.id] ?? "");
    if (Number.isNaN(target)) return;
    try {
      await api.post(`/api/school/students/${s.id}/promote`, { classArmId: target, session: s.session });
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to promote student.");
    }
  };

  return (
    <div>
      <Card title="Class arms" sub="One arm per class per session, e.g. JSS 1A in 2026/2027.">
        <Input label="Arm name" value={armName} onChange={(e) => setArmName(e.target.value)} placeholder="JSS 1A" />
        <Input label="Session" value={armSession} onChange={(e) => setArmSession(e.target.value)} />
        <Button onClick={() => void createArm()}>Create class arm</Button>
        <Table
          caption="Class arms"
          columns={[
            { key: "name", label: "Arm" },
            { key: "session", label: "Session" },
            { key: "teacher", label: "Class teacher" },
            { key: "count", label: "Students" },
          ]}
          rows={arms.map((a) => ({
            name: a.name,
            session: a.session,
            teacher: a.classTeacherName || "—",
            count: String(a.studentCount),
          }))}
        />
      </Card>
      <Card title="Students" sub="Student records. Promotion moves a student to another arm in the same session.">
        <Input label="First name" value={firstName} onChange={(e) => setFirstName(e.target.value)} />
        <Input label="Last name" value={lastName} onChange={(e) => setLastName(e.target.value)} />
        <Input label="Email" value={email} onChange={(e) => setEmail(e.target.value)} />
        <Input label="Phone" value={phone} onChange={(e) => setPhone(e.target.value)} />
        <Select label="Class arm" value={classArmId} onChange={(e) => setClassArmId(e.target.value)}>
          <option value="">No arm yet</option>
          {arms.map((a) => (
            <option key={a.id} value={String(a.id)}>{a.name}</option>
          ))}
        </Select>
        <Input label="Session" value={session} onChange={(e) => setSession(e.target.value)} />
        <Input label="Parent email" value={parentEmail} onChange={(e) => setParentEmail(e.target.value)} />
        <Input label="Parent phone" value={parentPhone} onChange={(e) => setParentPhone(e.target.value)} />
        <Button onClick={() => void createStudent()}>Add student</Button>
        {students.length === 0 ? (
          <EmptyState icon="users" title="No students yet" description="Admit an application or add a student above." />
        ) : (
          <Table
            caption="Students"
            columns={[
              { key: "name", label: "Student" },
              { key: "arm", label: "Class arm" },
              { key: "status", label: "Status" },
              { key: "promote", label: "Promote" },
            ]}
            rows={students.map((s) => ({
              name: (
                <span>
                  <span className="row-title">{s.firstName} {s.lastName}</span>
                  <span className="row-sub">{s.admissionNumber} · {s.email}</span>
                </span>
              ),
              arm: `${s.classArmName || "—"} (${s.session})`,
              status: s.status,
              promote: (
                <span>
                  <Select
                    label="Move to arm"
                    value={promoteTo[s.id] ?? ""}
                    onChange={(e) => setPromoteTo((prev) => ({ ...prev, [s.id]: e.target.value }))}
                  >
                    <option value="">Choose arm…</option>
                    {arms.filter((a) => a.id !== s.classArmId).map((a) => (
                      <option key={a.id} value={String(a.id)}>{a.name}</option>
                    ))}
                  </Select>
                  <Button size="small" onClick={() => void promote(s)}>Promote</Button>
                </span>
              ),
            }))}
          />
        )}
      </Card>
    </div>
  );
}

function AttendanceTab({ onError }: { onError: (msg: string) => void }): React.ReactElement {
  const [arms, setArms] = useState<SchoolClassArm[]>([]);
  const [armId, setArmId] = useState("");
  const [date, setDate] = useState(() => new Date().toISOString().slice(0, 10));
  const [register, setRegister] = useState<SchoolAttendanceEntry[]>([]);
  const [summary, setSummary] = useState<SchoolAttendanceSummary | null>(null);

  useEffect(() => {
    void (async () => {
      try {
        const a = await api.get<{ items: SchoolClassArm[] }>("/api/school/class-arms");
        setArms(a.items);
      } catch (err) {
        onError(err instanceof Error ? err.message : "Failed to load class arms.");
      }
    })();
  }, [onError]);

  const loadRegister = useCallback(async () => {
    if (armId === "" || date === "") return;
    try {
      const res = await api.get<{ items: SchoolAttendanceEntry[] }>(
        `/api/school/class-arms/${armId}/attendance?date=${encodeURIComponent(date)}`,
      );
      setRegister(res.items);
      setSummary(null);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load register.");
    }
  }, [armId, date, onError]);

  useEffect(() => {
    void loadRegister();
  }, [loadRegister]);

  const mark = async (studentId: number, status: string): Promise<void> => {
    try {
      await api.post(`/api/school/class-arms/${armId}/attendance`, { studentId, date, status });
      await loadRegister();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to mark attendance.");
    }
  };

  const loadSummary = async (studentId: number): Promise<void> => {
    try {
      const s = await api.get<SchoolAttendanceSummary>(`/api/school/students/${studentId}/attendance`);
      setSummary(s);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load attendance summary.");
    }
  };

  return (
    <Card title="Attendance" sub="Pick a class arm and a day, then mark each student. Present, late and excused all count as attended in the summary.">
      <Select label="Class arm" value={armId} onChange={(e) => setArmId(e.target.value)}>
        <option value="">Choose arm…</option>
        {arms.map((a) => (
          <option key={a.id} value={String(a.id)}>{a.name}</option>
        ))}
      </Select>
      <Input label="Date" value={date} onChange={(e) => setDate(e.target.value)} />
      {register.length === 0 ? (
        <EmptyState icon="calendar" title="No register" description="Choose a class arm with students to see its register for the day." />
      ) : (
        <Table
          caption="Register"
          columns={[
            { key: "student", label: "Student" },
            { key: "status", label: "Status" },
            { key: "mark", label: "Mark" },
          ]}
          rows={register.map((r) => ({
            student: (
              <span>
                <span className="row-title">{r.studentName}</span>
                <span className="row-sub">{r.admissionNumber}</span>
              </span>
            ),
            status: r.status,
            mark: (
              <span>
                {(["present", "absent", "late", "excused"] as const).map((s) => (
                  <Button key={s} size="small" onClick={() => void mark(r.studentId, s)}>
                    {s}
                  </Button>
                ))}{" "}
                <Button size="small" onClick={() => void loadSummary(r.studentId)}>Summary</Button>
              </span>
            ),
          }))}
        />
      )}
      {summary !== null ? (
        <p>
          Student {summary.studentId}: {summary.present} present, {summary.absent} absent,{" "}
          {summary.late} late, {summary.excused} excused — {summary.attendancePercent}% attended
          over {summary.total} days.
        </p>
      ) : null}
    </Card>
  );
}

function AcademicsTab({ onError }: { onError: (msg: string) => void }): React.ReactElement {
  const [subjects, setSubjects] = useState<SchoolSubject[]>([]);
  const [arms, setArms] = useState<SchoolClassArm[]>([]);
  const [name, setName] = useState("");
  const [code, setCode] = useState("");
  const [armId, setArmId] = useState("");
  const [subjectId, setSubjectId] = useState("");
  const [term, setTerm] = useState("First Term");
  const [schemes, setSchemes] = useState<SchoolSchemeItem[]>([]);
  const [week, setWeek] = useState("1");
  const [topic, setTopic] = useState("");
  const [timetableArm, setTimetableArm] = useState("");
  const [timetable, setTimetable] = useState<SchoolTimetableEntry[]>([]);
  const [day, setDay] = useState("1");
  const [period, setPeriod] = useState("1");
  const [ttSubject, setTtSubject] = useState("");
  const [startTime, setStartTime] = useState("08:00");
  const [endTime, setEndTime] = useState("08:40");
  const [assignments, setAssignments] = useState<SchoolAssignment[]>([]);
  const [notes, setNotes] = useState<SchoolLessonNote[]>([]);
  const [asgTitle, setAsgTitle] = useState("");
  const [asgInstructions, setAsgInstructions] = useState("");
  const [noteTitle, setNoteTitle] = useState("");
  const [noteContent, setNoteContent] = useState("");

  const load = useCallback(async () => {
    try {
      const s = await api.get<{ items: SchoolSubject[] }>("/api/school/subjects");
      setSubjects(s.items);
      const a = await api.get<{ items: SchoolClassArm[] }>("/api/school/class-arms");
      setArms(a.items);
      const as = await api.get<{ items: SchoolAssignment[] }>("/api/school/assignments");
      setAssignments(as.items);
      const n = await api.get<{ items: SchoolLessonNote[] }>("/api/school/lesson-notes");
      setNotes(n.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load academics.");
    }
  }, [onError]);

  useEffect(() => {
    void load();
  }, [load]);

  const loadSchemes = useCallback(async () => {
    if (subjectId === "") return;
    try {
      const res = await api.get<{ items: SchoolSchemeItem[] }>(
        `/api/school/subjects/${subjectId}/schemes?term=${encodeURIComponent(term)}`,
      );
      setSchemes(res.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load schemes.");
    }
  }, [subjectId, term, onError]);

  useEffect(() => {
    void loadSchemes();
  }, [loadSchemes]);

  const loadTimetable = useCallback(async () => {
    if (timetableArm === "") return;
    try {
      const res = await api.get<{ items: SchoolTimetableEntry[] }>(
        `/api/school/class-arms/${timetableArm}/timetable`,
      );
      setTimetable(res.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load timetable.");
    }
  }, [timetableArm, onError]);

  useEffect(() => {
    void loadTimetable();
  }, [loadTimetable]);

  const createSubject = async (): Promise<void> => {
    if (name.trim() === "") return;
    try {
      await api.post("/api/school/subjects", { name, code, classArmId: armId === "" ? null : Number(armId) });
      setName("");
      setCode("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to create subject.");
    }
  };

  const addScheme = async (): Promise<void> => {
    if (subjectId === "" || topic.trim() === "") return;
    try {
      await api.post(`/api/school/subjects/${subjectId}/schemes`, { term, week: Number(week), topic });
      setTopic("");
      await loadSchemes();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to add scheme item.");
    }
  };

  const upsertTimetable = async (): Promise<void> => {
    if (timetableArm === "" || ttSubject === "") return;
    try {
      await api.post(`/api/school/class-arms/${timetableArm}/timetable`, {
        dayOfWeek: Number(day),
        period: Number(period),
        subjectId: Number(ttSubject),
        startTime,
        endTime,
      });
      await loadTimetable();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to save timetable cell.");
    }
  };

  const createAssignment = async (): Promise<void> => {
    if (asgTitle.trim() === "") return;
    try {
      await api.post("/api/school/assignments", { title: asgTitle, instructions: asgInstructions });
      setAsgTitle("");
      setAsgInstructions("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to create assignment.");
    }
  };

  const createNote = async (): Promise<void> => {
    if (subjectId === "" || noteTitle.trim() === "") return;
    try {
      await api.post("/api/school/lesson-notes", { subjectId: Number(subjectId), title: noteTitle, content: noteContent });
      setNoteTitle("");
      setNoteContent("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to create lesson note.");
    }
  };

  const dayName = (d: number): string =>
    ["", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][d] ?? String(d);

  return (
    <div>
      <Card title="Subjects" sub="School subjects, optionally bound to one class arm.">
        <Input label="Subject name" value={name} onChange={(e) => setName(e.target.value)} placeholder="Mathematics" />
        <Input label="Code" value={code} onChange={(e) => setCode(e.target.value)} placeholder="MTH" />
        <Select label="Class arm (optional)" value={armId} onChange={(e) => setArmId(e.target.value)}>
          <option value="">School-wide</option>
          {arms.map((a) => (
            <option key={a.id} value={String(a.id)}>{a.name}</option>
          ))}
        </Select>
        <Button onClick={() => void createSubject()}>Add subject</Button>
        <Table
          caption="Subjects"
          columns={[
            { key: "name", label: "Subject" },
            { key: "code", label: "Code" },
            { key: "arm", label: "Class arm" },
          ]}
          rows={subjects.map((s) => ({
            name: s.name,
            code: s.code || "—",
            arm: s.classArmId === null ? "School-wide" : arms.find((a) => a.id === s.classArmId)?.name ?? String(s.classArmId),
          }))}
        />
      </Card>
      <Card title="Schemes of work" sub="One topic per subject, term and week (weeks 1–14).">
        <Select label="Subject" value={subjectId} onChange={(e) => setSubjectId(e.target.value)}>
          <option value="">Choose subject…</option>
          {subjects.map((s) => (
            <option key={s.id} value={String(s.id)}>{s.name}</option>
          ))}
        </Select>
        <Input label="Term" value={term} onChange={(e) => setTerm(e.target.value)} />
        <Input label="Week" value={week} onChange={(e) => setWeek(e.target.value)} />
        <Input label="Topic" value={topic} onChange={(e) => setTopic(e.target.value)} />
        <Button onClick={() => void addScheme()}>Add to scheme</Button>
        <Table
          caption="Scheme"
          columns={[
            { key: "week", label: "Week" },
            { key: "topic", label: "Topic" },
          ]}
          rows={schemes.map((s) => ({ week: String(s.week), topic: s.topic }))}
        />
      </Card>
      <Card title="Timetable" sub="One cell per class arm, day and period — saving a cell replaces the one already there.">
        <Select label="Class arm" value={timetableArm} onChange={(e) => setTimetableArm(e.target.value)}>
          <option value="">Choose arm…</option>
          {arms.map((a) => (
            <option key={a.id} value={String(a.id)}>{a.name}</option>
          ))}
        </Select>
        <Select label="Day" value={day} onChange={(e) => setDay(e.target.value)}>
          {[1, 2, 3, 4, 5].map((d) => (
            <option key={d} value={String(d)}>{dayName(d)}</option>
          ))}
        </Select>
        <Input label="Period" value={period} onChange={(e) => setPeriod(e.target.value)} />
        <Select label="Subject" value={ttSubject} onChange={(e) => setTtSubject(e.target.value)}>
          <option value="">Choose subject…</option>
          {subjects.map((s) => (
            <option key={s.id} value={String(s.id)}>{s.name}</option>
          ))}
        </Select>
        <Input label="Start time" value={startTime} onChange={(e) => setStartTime(e.target.value)} />
        <Input label="End time" value={endTime} onChange={(e) => setEndTime(e.target.value)} />
        <Button onClick={() => void upsertTimetable()}>Save cell</Button>
        <Table
          caption="Timetable"
          columns={[
            { key: "day", label: "Day" },
            { key: "period", label: "Period" },
            { key: "subject", label: "Subject" },
            { key: "time", label: "Time" },
          ]}
          rows={timetable.map((t) => ({
            day: dayName(t.dayOfWeek),
            period: String(t.period),
            subject: `${t.subjectName}${t.teacherName === "" ? "" : ` (${t.teacherName})`}`,
            time: `${t.startTime}–${t.endTime}`,
          }))}
        />
      </Card>
      <Card title="Assignments & lesson notes" sub="Assignments are course-, subject- or class-linked. Lesson notes belong to a subject.">
        <Input label="Assignment title" value={asgTitle} onChange={(e) => setAsgTitle(e.target.value)} />
        <Input label="Instructions" value={asgInstructions} onChange={(e) => setAsgInstructions(e.target.value)} />
        <Button onClick={() => void createAssignment()}>Add assignment</Button>
        <Table
          caption="Assignments"
          columns={[
            { key: "title", label: "Title" },
            { key: "instructions", label: "Instructions" },
          ]}
          rows={assignments.map((a) => ({ title: a.title, instructions: a.instructions || "—" }))}
        />
        <Input label="Lesson note title" value={noteTitle} onChange={(e) => setNoteTitle(e.target.value)} />
        <Input label="Note content" value={noteContent} onChange={(e) => setNoteContent(e.target.value)} />
        <Button onClick={() => void createNote()}>Add lesson note</Button>
        <Table
          caption="Lesson notes"
          columns={[
            { key: "title", label: "Title" },
            { key: "teacher", label: "Teacher" },
          ]}
          rows={notes.map((n) => ({ title: n.title, teacher: n.teacherName || "—" }))}
        />
      </Card>
    </div>
  );
}

function FeesTab({ onError }: { onError: (msg: string) => void }): React.ReactElement {
  const [schedules, setSchedules] = useState<SchoolFeeSchedule[]>([]);
  const [debtors, setDebtors] = useState<SchoolDebtorRow[]>([]);
  const [arms, setArms] = useState<SchoolClassArm[]>([]);
  const [name, setName] = useState("");
  const [amountNaira, setAmountNaira] = useState("");
  const [session, setSession] = useState("2026/2027");
  const [term, setTerm] = useState("First Term");
  const [armId, setArmId] = useState("");
  const [studentId, setStudentId] = useState("");
  const [balances, setBalances] = useState<SchoolFeeBalance[]>([]);

  const load = useCallback(async () => {
    try {
      const s = await api.get<{ items: SchoolFeeSchedule[] }>("/api/school/fees/schedules");
      setSchedules(s.items);
      const d = await api.get<{ items: SchoolDebtorRow[] }>("/api/school/fees/debtors");
      setDebtors(d.items);
      const a = await api.get<{ items: SchoolClassArm[] }>("/api/school/class-arms");
      setArms(a.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load fees.");
    }
  }, [onError]);

  useEffect(() => {
    void load();
  }, [load]);

  const createSchedule = async (): Promise<void> => {
    const kobo = Math.round(Number(amountNaira) * 100);
    if (name.trim() === "" || Number.isNaN(kobo) || kobo <= 0) return;
    try {
      await api.post("/api/school/fees/schedules", {
        name,
        amountKobo: kobo,
        session,
        term,
        classArmId: armId === "" ? null : Number(armId),
      });
      setName("");
      setAmountNaira("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to create fee schedule.");
    }
  };

  const loadBalances = async (): Promise<void> => {
    if (studentId === "") return;
    try {
      const res = await api.get<{ items: SchoolFeeBalance[] }>(`/api/school/students/${studentId}/fees`);
      setBalances(res.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load student fees.");
    }
  };

  return (
    <div>
      <Card title="Fee schedules" sub="One charge per class arm (or the whole school), term and session. Money is stored in kobo and shown in naira. Payments are verified server-side only — the browser never marks a fee paid.">
        <Input label="Fee name" value={name} onChange={(e) => setName(e.target.value)} placeholder="Tuition" />
        <Input label="Amount (₦)" value={amountNaira} onChange={(e) => setAmountNaira(e.target.value)} placeholder="25000" />
        <Input label="Session" value={session} onChange={(e) => setSession(e.target.value)} />
        <Input label="Term" value={term} onChange={(e) => setTerm(e.target.value)} />
        <Select label="Class arm (optional)" value={armId} onChange={(e) => setArmId(e.target.value)}>
          <option value="">Whole school</option>
          {arms.map((a) => (
            <option key={a.id} value={String(a.id)}>{a.name}</option>
          ))}
        </Select>
        <Button onClick={() => void createSchedule()}>Add fee schedule</Button>
        <Table
          caption="Fee schedules"
          columns={[
            { key: "name", label: "Fee" },
            { key: "amount", label: "Amount" },
            { key: "term", label: "Term" },
            { key: "arm", label: "Class arm" },
          ]}
          rows={schedules.map((s) => ({
            name: s.name,
            amount: formatNaira(s.amountKobo),
            term: `${s.term} (${s.session})`,
            arm: s.classArmName || "Whole school",
          }))}
        />
      </Card>
      <Card title="Debtors" sub="Students with a verified-payment balance still outstanding.">
        {debtors.length === 0 ? (
          <EmptyState icon="check" title="No debtors" description="Every student is up to date on verified payments." />
        ) : (
          <Table
            caption="Debtors"
            columns={[
              { key: "student", label: "Student" },
              { key: "arm", label: "Class arm" },
              { key: "owed", label: "Outstanding" },
            ]}
            rows={debtors.map((d) => ({
              student: (
                <span>
                  <span className="row-title">{d.studentName}</span>
                  <span className="row-sub">{d.admissionNumber}</span>
                </span>
              ),
              arm: d.classArmName,
              owed: formatNaira(d.outstandingKobo),
            }))}
          />
        )}
      </Card>
      <Card title="Student fees" sub="Verified payments only count toward a balance.">
        <Input label="Student ID" value={studentId} onChange={(e) => setStudentId(e.target.value)} placeholder="Student record ID" />
        <Button onClick={() => void loadBalances()}>Load balances</Button>
        {balances.length > 0 ? (
          <Table
            caption="Balances"
            columns={[
              { key: "fee", label: "Fee" },
              { key: "charged", label: "Charged" },
              { key: "paid", label: "Paid (verified)" },
              { key: "owed", label: "Outstanding" },
            ]}
            rows={balances.map((b) => ({
              fee: b.feeName,
              charged: formatNaira(b.amountKobo),
              paid: formatNaira(b.paidKobo),
              owed: formatNaira(b.outstandingKobo),
            }))}
          />
        ) : null}
      </Card>
    </div>
  );
}

function ResultsTab({ onError }: { onError: (msg: string) => void }): React.ReactElement {
  const [arms, setArms] = useState<SchoolClassArm[]>([]);
  const [armId, setArmId] = useState("");
  const [term, setTerm] = useState("First Term");
  const [session, setSession] = useState("2026/2027");
  const [rows, setRows] = useState<SchoolBroadsheetRow[]>([]);
  const [studentId, setStudentId] = useState("");
  const [card, setCard] = useState<SchoolReportCard | null>(null);
  const [pin, setPin] = useState<SchoolResultPinIssue | null>(null);

  useEffect(() => {
    void (async () => {
      try {
        const a = await api.get<{ items: SchoolClassArm[] }>("/api/school/class-arms");
        setArms(a.items);
      } catch (err) {
        onError(err instanceof Error ? err.message : "Failed to load class arms.");
      }
    })();
  }, [onError]);

  const loadBroadsheet = async (): Promise<void> => {
    if (armId === "") return;
    try {
      const res = await api.get<{ items: SchoolBroadsheetRow[] }>(
        `/api/school/class-arms/${armId}/broadsheet?term=${encodeURIComponent(term)}&session=${encodeURIComponent(session)}`,
      );
      setRows(res.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load broadsheet.");
    }
  };

  const loadCard = async (): Promise<void> => {
    if (studentId === "") return;
    try {
      const c = await api.get<SchoolReportCard>(
        `/api/school/students/${studentId}/report-card?term=${encodeURIComponent(term)}&session=${encodeURIComponent(session)}`,
      );
      setCard(c);
      setPin(null);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load report card.");
    }
  };

  const publish = async (): Promise<void> => {
    if (studentId === "") return;
    try {
      const res = await api.post<{ reportCard: SchoolReportCard }>(
        `/api/school/report-cards/${studentId}/publish`,
        { term, session },
      );
      setCard(res.reportCard);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to publish report card.");
    }
  };

  const issuePin = async (): Promise<void> => {
    if (studentId === "") return;
    try {
      const p = await api.post<SchoolResultPinIssue>(`/api/school/report-cards/${studentId}/pin`, {
        term,
        session,
      });
      setPin(p);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to issue result PIN.");
    }
  };

  return (
    <div>
      <Card title="Broadsheet" sub="Every student's result in every exam for a class arm, term and session.">
        <Select label="Class arm" value={armId} onChange={(e) => setArmId(e.target.value)}>
          <option value="">Choose arm…</option>
          {arms.map((a) => (
            <option key={a.id} value={String(a.id)}>{a.name}</option>
          ))}
        </Select>
        <Input label="Term" value={term} onChange={(e) => setTerm(e.target.value)} />
        <Input label="Session" value={session} onChange={(e) => setSession(e.target.value)} />
        <Button onClick={() => void loadBroadsheet()}>Load broadsheet</Button>
        {rows.length > 0 ? (
          <Table
            caption="Broadsheet"
            columns={[
              { key: "student", label: "Student" },
              { key: "exam", label: "Exam" },
              { key: "score", label: "Score" },
              { key: "percent", label: "%" },
              { key: "passed", label: "Passed" },
            ]}
            rows={rows.map((r, i) => ({
              student: (
                <span key={i}>
                  <span className="row-title">{r.studentName}</span>
                  <span className="row-sub">{r.admissionNumber}</span>
                </span>
              ),
              exam: r.examTitle,
              score: r.score === null ? "—" : `${r.score}/${r.maxScore}`,
              percent: r.percent === null ? "—" : `${r.percent}%`,
              passed: r.passed === null ? "—" : r.passed ? "Yes" : "No",
            }))}
          />
        ) : null}
      </Card>
      <Card title="Report cards & PINs" sub="Publish a card, then issue a PIN the parent uses at /school/results/check. The PIN is shown once — only its hash is stored. Unpublished cards return nothing to the checker.">
        <Input label="Student ID" value={studentId} onChange={(e) => setStudentId(e.target.value)} placeholder="Student record ID" />
        <Input label="Term" value={term} onChange={(e) => setTerm(e.target.value)} />
        <Input label="Session" value={session} onChange={(e) => setSession(e.target.value)} />
        <Button onClick={() => void loadCard()}>Load report card</Button>{" "}
        <Button onClick={() => void publish()}>Publish</Button>{" "}
        <Button onClick={() => void issuePin()}>Issue PIN</Button>
        {pin !== null ? (
          <p>
            <strong>PIN for {pin.term} {pin.session}: {pin.pin}</strong> — give it to the parent
            once. It works {pin.maxUses} time(s)
            {pin.expiresAt !== null ? ` until ${pin.expiresAt}` : ""}.
          </p>
        ) : null}
        {card !== null ? (
          <div>
            <p>
              {card.studentName} ({card.admissionNumber}) — {card.classArmName}, {card.term}{" "}
              {card.session}. Average {card.averagePercent}%
              {card.position !== null ? `, position ${card.position} of ${card.classSize}` : ""}.{" "}
              {card.published ? "Published." : "Not published yet."}
            </p>
            <Table
              caption="Report card"
              columns={[
                { key: "exam", label: "Exam" },
                { key: "score", label: "Score" },
                { key: "percent", label: "%" },
                { key: "passed", label: "Passed" },
              ]}
              rows={card.entries.map((e) => ({
                exam: e.examTitle,
                score: `${e.score}/${e.maxScore}`,
                percent: `${e.percent}%`,
                passed: e.passed ? "Yes" : "No",
              }))}
            />
          </div>
        ) : null}
      </Card>
    </div>
  );
}

function PeopleTab({ onError }: { onError: (msg: string) => void }): React.ReactElement {
  const [staff, setStaff] = useState<SchoolStaffMember[]>([]);
  const [links, setLinks] = useState<SchoolParentLink[]>([]);
  const [notices, setNotices] = useState<SchoolNotice[]>([]);
  const [userId, setUserId] = useState("");
  const [jobTitle, setJobTitle] = useState("");
  const [department, setDepartment] = useState("");
  const [phone, setPhone] = useState("");
  const [parentUserId, setParentUserId] = useState("");
  const [linkStudentId, setLinkStudentId] = useState("");
  const [relationship, setRelationship] = useState("parent");
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [audience, setAudience] = useState("all");

  const load = useCallback(async () => {
    try {
      const s = await api.get<{ items: SchoolStaffMember[] }>("/api/school/staff");
      setStaff(s.items);
      const l = await api.get<{ items: SchoolParentLink[] }>("/api/school/parents");
      setLinks(l.items);
      const n = await api.get<{ items: SchoolNotice[] }>("/api/school/notices");
      setNotices(n.items);
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to load people.");
    }
  }, [onError]);

  useEffect(() => {
    void load();
  }, [load]);

  const addStaff = async (): Promise<void> => {
    const id = Number(userId);
    if (Number.isNaN(id) || jobTitle.trim() === "") return;
    try {
      await api.post("/api/school/staff", { userId: id, jobTitle, department, subjects: [], phone });
      setUserId("");
      setJobTitle("");
      setDepartment("");
      setPhone("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to add staff record.");
    }
  };

  const linkParent = async (): Promise<void> => {
    const p = Number(parentUserId);
    const s = Number(linkStudentId);
    if (Number.isNaN(p) || Number.isNaN(s)) return;
    try {
      await api.post("/api/school/parents/link", { parentUserId: p, studentId: s, relationship });
      setParentUserId("");
      setLinkStudentId("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to link parent.");
    }
  };

  const postNotice = async (): Promise<void> => {
    if (title.trim() === "" || body.trim() === "") return;
    try {
      await api.post("/api/school/notices", { title, body, audience });
      setTitle("");
      setBody("");
      await load();
    } catch (err) {
      onError(err instanceof Error ? err.message : "Failed to post notice.");
    }
  };

  return (
    <div>
      <Card title="Staff" sub="Staff records link a site user to a job title and department. The teacher role exists server-side: teachers can read and edit posts and upload files, but cannot publish, manage options or edit users.">
        <Input label="User ID" value={userId} onChange={(e) => setUserId(e.target.value)} placeholder="Site user ID" />
        <Input label="Job title" value={jobTitle} onChange={(e) => setJobTitle(e.target.value)} placeholder="Mathematics teacher" />
        <Input label="Department" value={department} onChange={(e) => setDepartment(e.target.value)} />
        <Input label="Phone" value={phone} onChange={(e) => setPhone(e.target.value)} />
        <Button onClick={() => void addStaff()}>Add staff record</Button>
        <Table
          caption="Staff"
          columns={[
            { key: "name", label: "Staff" },
            { key: "job", label: "Job" },
            { key: "dept", label: "Department" },
          ]}
          rows={staff.map((s) => ({
            name: `${s.displayName || s.login}`,
            job: s.jobTitle,
            dept: s.department || "—",
          }))}
        />
      </Card>
      <Card title="Parents" sub="A parent is a subscriber user linked to a child. Linked parents can check results with a PIN or by logging in.">
        <Input label="Parent user ID" value={parentUserId} onChange={(e) => setParentUserId(e.target.value)} placeholder="Site user ID of the parent" />
        <Input label="Student ID" value={linkStudentId} onChange={(e) => setLinkStudentId(e.target.value)} placeholder="Student record ID" />
        <Input label="Relationship" value={relationship} onChange={(e) => setRelationship(e.target.value)} />
        <Button onClick={() => void linkParent()}>Link parent</Button>
        <Table
          caption="Parent links"
          columns={[
            { key: "parent", label: "Parent" },
            { key: "student", label: "Student" },
            { key: "rel", label: "Relationship" },
          ]}
          rows={links.map((l) => ({
            parent: `${l.parentName || l.parentLogin}`,
            student: `${l.studentName} (${l.admissionNumber})`,
            rel: l.relationship,
          }))}
        />
      </Card>
      <Card title="Notices" sub="Notices go to the school inbox and, for the parents audience, by email through the Mail kernel.">
        <Input label="Title" value={title} onChange={(e) => setTitle(e.target.value)} />
        <Input label="Body" value={body} onChange={(e) => setBody(e.target.value)} />
        <Select label="Audience" value={audience} onChange={(e) => setAudience(e.target.value)}>
          <option value="all">Everyone</option>
          <option value="students">Students</option>
          <option value="parents">Parents</option>
          <option value="staff">Staff</option>
        </Select>
        <Button onClick={() => void postNotice()}>Post notice</Button>
        <Table
          caption="Notices"
          columns={[
            { key: "title", label: "Title" },
            { key: "audience", label: "Audience" },
            { key: "created", label: "Posted" },
          ]}
          rows={notices.map((n) => ({
            title: n.title,
            audience: n.audience,
            created: n.createdAt,
          }))}
        />
      </Card>
    </div>
  );
}
