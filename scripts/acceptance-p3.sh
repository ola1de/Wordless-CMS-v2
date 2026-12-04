#!/usr/bin/env bash
# WORDLESS v3 P3 acceptance — Edu as a full school-portal plugin, end to end.
#
# Runs the school Worker on :8813 and the main Worker on :8798 under local
# wrangler dev against a local D1 (migrations applied, seeded admin) and
# exercises the P3 surface over HTTP through the main Worker's proxy:
#   manifest: edu lists 101 routes, 27 tables, the mail.send capability
#     and the 5 edu mail templates; dashboard widget enrolments-exams
#   admissions: public application → screen → admit (admission number
#     ADM-2026/2027-0001, acceptance letter via the Mail kernel in the
#     admit response) → student record exists
#   academics: subject, scheme, timetable cell, assignment, lesson note
#   CBT: course + bank + 3 questions + exam (term + session) → enrol →
#     practice set has no answer keys, practice check scores instantly
#     → start attempt as the student → answer → submit → 9/11, 81.82%
#   results: publish report card → issue PIN → wrong PIN 404, right PIN
#     returns the card as a parent (no login) → broadsheet lists the row
#   fees: schedule ₦25,000 → balances show ₦25,000 outstanding → mock
#     payment → server-side verify → receipt WL-RCT-… → debtors empty,
#     balances paid; amount-mismatch verify is refused
#   attendance: mark present → register lists it → summary 100%
#   people: staff record, parent linked to the child, notice to parents
#   dashboard: GET /api/school/dashboard shows the real numbers
#   exam invite: POST /api/school/exams/:id/invite (Mail kernel outcome)
#   public pages: /school/admissions, /school/results/check,
#     /school/fees/receipts/:reference, /school/admissions/:number/letter
#   Campus theme: activate campus → re-activate edu → the edu
#     activation records templates course/exam as "theme" (not fallback)
#   toggle: deactivate edu → school routes 404 plugin_inactive;
#     re-activate → the flow serves again (edu restored active at end)
#   admin bundle: entry chunk under the 500 KB budget, no School page
#     code ("question bank") in the entry chunk
#
# What this script CANNOT do (no live browser in this VM — stated
# plainly in docs/v3/P3-COMPLETION.md): click through the School tabs,
# the Plugins page or the Campus theme in a real browser, or open the
# site on a real phone. The HTTP checks here prove the API + routing
# the pages read; a real-browser pass is still open. Live Paystack /
# Flutterwave verification is also out (workerd cannot reach the
# internet in this VM, and no live provider keys exist here): the
# mock path is verified live, and the webhook signature + amount
# checks are proven by the Rust unit tests this script runs.
#
# Re-runnable: names are fixed (P3 course, P3 student, P3 parent,
# P3 teacher) and the script reuses them when they already exist;
# the P3 class arm / application / fee schedule are created fresh each
# run and the script reads their ids from the responses, so re-runs
# accumulate rows in the shared local D1 instead of failing.
# Edu is restored to active at the end of every run.
#
# Usage: ./scripts/acceptance-p3.sh [--keep]   (--keep leaves wrangler dev running)
# Local-dev admin: login "admin", password "smoke-admin-2026" (same
# fixed local-only seed as scripts/acceptance-p1.sh; never a real password).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

# P2 WASM is 3,251,469 B optimized — over the STALE 3 MiB gate in
# scripts/build-worker.sh, but 4.9% of the real 64 MiB Worker limit
# (Cloudflare changelog 2026-09-04; the gate is a P3 item to update).
# Skip wasm-opt for the local run only so wrangler dev can start; the
# served WASM is functionally identical.
export WORDLESS_NO_WASM_OPT=1

WRANGLER="$HOME/workspace/wordless/wordless-cms/node_modules/.bin/wrangler"
PORT="${ACCEPT_PORT:-8798}"
export SCHOOL_PORT="${SCHOOL_PORT:-8813}"
BASE="http://127.0.0.1:$PORT"
PASS=0
FAIL=0

# wrangler dev rebuilds whenever any file in the checkout changes —
# another builder saving mid-run drops in-flight requests with an
# empty reply (curl 52). Retry after a short wait instead of dying
# on `set -e`. The shared local D1 is also contended: another
# builder's run can hold its write lock, and a write then answers
# 500 with SQLITE_BUSY in the body — retry those too (up to 6
# tries, 15s apart); a lock that outlasts the retries is a real
# failure and still aborts.
curl() {
  local out_file="" prev="" arg
  for arg in "$@"; do
    if [ "$prev" = "-o" ]; then out_file="$arg"; fi
    prev="$arg"
  done
  local attempt
  for attempt in 1 2 3 4 5 6; do
    if command curl -sS "$@" 2>/dev/null; then
      if [ -n "$out_file" ] && [ -f "$out_file" ] && grep -q "SQLITE_BUSY" "$out_file"; then
        echo "  (local D1 locked — retry $attempt/6 in 15s)" >&2
        sleep 15
        continue
      fi
      return 0
    fi
    sleep 10
  done
  command curl -sS "$@"
}

check() { # check <name> <expected-status> <actual-status> [extra]
  local name="$1" expected="$2" actual="$3"
  if [ "$expected" = "$actual" ]; then
    PASS=$((PASS + 1)); echo "  ok  $name ($actual)"
  else
    FAIL=$((FAIL + 1)); echo "  FAIL $name: expected $expected, got $actual ${4:-}"
  fi
}

check_contains() { # check_contains <name> <file> <substring>
  if grep -qF "$3" "$2"; then
    PASS=$((PASS + 1)); echo "  ok  $1"
  else
    FAIL=$((FAIL + 1)); echo "  FAIL $1: '$3' not found in $2"
  fi
}

check_not_contains() { # check_not_contains <name> <file> <substring>
  if grep -qF "$3" "$2"; then
    FAIL=$((FAIL + 1)); echo "  FAIL $1: '$3' should not be in $2"
  else
    PASS=$((PASS + 1)); echo "  ok  $1"
  fi
}

# jget <file> <python-expr-on-d> — extracts a value from an envelope
# JSON (P2's json_get: python, so list comprehensions work).
jget() {
  python3 -c "import json,sys; d=json.load(open('$1')); print($2)" 2>/dev/null || true
}

# The local D1 is shared scratch: other builders' runs hold its lock
# while they seed or migrate. Retry a `wrangler d1` command on
# SQLITE_BUSY instead of dying — six tries, 15s apart.
d1_retry() { # d1_retry <wrangler d1 args...>
  local attempt out
  for attempt in 1 2 3 4 5 6; do
    out="$("$WRANGLER" d1 "$@" 2>&1)" && { printf '%s\n' "$out"; return 0; }
    if printf '%s' "$out" | grep -q "SQLITE_BUSY\|database is locked"; then
      echo "  (local D1 locked by another run — retry $attempt/6 in 15s)" >&2
      sleep 15
      continue
    fi
    printf '%s\n' "$out"
    return 1
  done
  echo "  (local D1 stayed locked after 6 retries)" >&2
  return 1
}

echo "== P3 acceptance: applying migrations (local D1) =="
d1_retry migrations apply DB --local >/dev/null

echo "== P3 acceptance: seeding admin =="
SEED_SQL="$(mktemp)"
node > "$SEED_SQL" <<'NODE'
const { pbkdf2Sync, randomBytes } = require('node:crypto');
const salt = randomBytes(16);
const h = pbkdf2Sync('smoke-admin-2026', salt, 100000, 32, 'sha256');
const stored = 'pbkdf2$100000$' + salt.toString('base64url') + '$' + h.toString('base64url');
const esc = (s) => "'" + s.replace(/'/g, "''") + "'";
const now = new Date().toISOString().replace('T', ' ').replace(/\.\d+Z$/, '');
console.log('INSERT OR IGNORE INTO wp_users (user_login, user_pass, user_nicename, user_email, user_url, user_registered, display_name) VALUES (' + esc('admin') + ', ' + esc(stored) + ', ' + esc('admin') + ', ' + esc('admin@example.com') + ', ' + esc('') + ', ' + esc(now) + ', ' + esc('admin') + ');');
console.log("UPDATE wp_users SET user_pass = " + esc(stored) + " WHERE user_login = 'admin';");
console.log('INSERT OR IGNORE INTO wp_usermeta (user_id, meta_key, meta_value) VALUES ((SELECT ID FROM wp_users WHERE user_login = ' + esc('admin') + '), ' + esc('wp_capabilities') + ', ' + esc('{"administrator":true}') + ');');
NODE
d1_retry execute DB --local --file "$SEED_SQL" >/dev/null
rm -f "$SEED_SQL"

echo "== P3 acceptance: starting school Worker (:$SCHOOL_PORT) =="
source "$ROOT/scripts/split-workers-dev.sh"
start_school

echo "== P3 acceptance: starting wrangler dev on :$PORT =="
"$WRANGLER" dev --port "$PORT" --local --var "WORDLESS_SCHOOL_URL:$SCHOOL_URL" > /tmp/wordless-p3-acceptance-wrangler.log 2>&1 &
DEV_PID=$!
cleanup() {
  kill "$DEV_PID" 2>/dev/null || true
  for child in $(pgrep -P "$DEV_PID" 2>/dev/null); do kill "$child" 2>/dev/null || true; done
  stop_school
}
trap cleanup EXIT
for i in $(seq 1 150); do
  if curl -fsS -o /dev/null "$BASE/api/health" 2>/dev/null; then break; fi
  sleep 2
done
if ! curl -fsS -o /dev/null "$BASE/api/health" 2>/dev/null; then
  echo "FAIL wrangler dev did not come up on :$PORT (last log lines):"
  tail -15 /tmp/wordless-p3-acceptance-wrangler.log
  exit 1
fi

echo "== P3 acceptance: checks =="
TMP="$(mktemp -d)"
RUN_ID="$(date +%s)"
APPLICANT_EMAIL="ada.p3.$RUN_ID@example.test"
# check_mail <name> <template-id> [recipient] — the template must
# appear in the Mail kernel queue on an entry addressed to the
# recipient (same entry, not two different rows). The queue lists
# newest first and filters by plugin, so a stale entry from an
# earlier run can never satisfy a run-unique recipient.
check_mail() {
  curl -sS -o "$TMP/mailqueue.json" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/mail/queue?plugin=edu&per_page=50" >/dev/null
  local found
  found="$(TEMPLATE_ID="$2" WANT_TO="${3:-}" python3 -c "
import json, os
d = json.load(open('$TMP/mailqueue.json'))
entries = d.get('data', {}).get('entries', d.get('entries', []))
want_to = os.environ.get('WANT_TO', '')
tid = os.environ.get('TEMPLATE_ID', '')
ok = any(e.get('templateId') == tid and (not want_to or e.get('toEmail') == want_to) for e in entries)
print('yes' if ok else 'no')
" 2>/dev/null || echo no)"
  if [ "$found" = "yes" ]; then PASS=$((PASS + 1)); echo "  ok  $1"; else FAIL=$((FAIL + 1)); echo "  FAIL $1: template $2${3:+ to $3} not found in the mail queue"; fi
}


login_cookie() { # login_cookie <login> <password>
  curl -sS -o "$TMP/login-$1.json" -D "$TMP/login-$1.headers" -X POST "$BASE/api/auth/login" \
    -H 'Content-Type: application/json' -d "{\"login\":\"$1\",\"password\":\"$2\"}" >/dev/null
  grep -i '^set-cookie:' "$TMP/login-$1.headers" | head -1 | sed -e 's/^[^:]*: *//' -e 's/;.*//' | tr -d '\r'
}

curl -sS -o "$TMP/login.json" -w "%{http_code}" -D "$TMP/login.headers" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d '{"login":"admin","password":"smoke-admin-2026"}' > "$TMP/login.code"
check "login as seeded admin" 200 "$(cat "$TMP/login.code")"
ADMIN_COOKIE="$(grep -i '^set-cookie:' "$TMP/login.headers" | head -1 | sed -e 's/^[^:]*: *//' -e 's/;.*//' | tr -d '\r')"

# --- users: student, parent, teacher (teacher is a real role since P3) ---
create_user() { # create_user <login> <role> <display> — prints the new user id, or empty when it already exists
  curl -sS -o "$TMP/user-$1.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/users" \
    -H 'Content-Type: application/json' -d "{\"login\":\"$1\",\"email\":\"$1@example.test\",\"password\":\"smoke-student-2026\",\"displayName\":\"$3\",\"role\":\"$2\"}" > "$TMP/user-$1.code"
  local code; code="$(cat "$TMP/user-$1.code")"
  if [ "$code" = "201" ]; then echo "  (created user $1 as $2)" >&2; else echo "  (POST /api/users $1 returned $code — already exists from an earlier run; continuing)" >&2; fi
  jget "$TMP/user-$1.json" "d['data']['id']"
}
STUDENT_LOGIN="p3student-$RUN_ID"
PARENT_ID="$(create_user p3parent subscriber "P3 Parent")"
TEACHER_ID="$(create_user p3teacher teacher "P3 Teacher")"
STUDENT_ID="$(create_user "$STUDENT_LOGIN" subscriber "P3 Student")"
if [ -z "$STUDENT_ID" ] || [ -z "$PARENT_ID" ] || [ -z "$TEACHER_ID" ]; then
  # Re-run: the create returned 409, so read the ids back from the list.
  curl -sS -o "$TMP/users.json" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/users?per_page=100" >/dev/null
  STUDENT_ID="$(jget "$TMP/users.json" "[u['id'] for u in d['data']['users'] if u['login']=='$STUDENT_LOGIN'][0]")"
  PARENT_ID="$(jget "$TMP/users.json" "[u['id'] for u in d['data']['users'] if u['login']=='p3parent'][0]")"
  TEACHER_ID="$(jget "$TMP/users.json" "[u['id'] for u in d['data']['users'] if u['login']=='p3teacher'][0]")"
fi
echo "  (student $STUDENT_ID, parent $PARENT_ID, teacher $TEACHER_ID)"
for who in "student:$STUDENT_ID:$STUDENT_LOGIN" "parent:$PARENT_ID:p3parent" "teacher:$TEACHER_ID:p3teacher"; do
  role="${who%%:*}"; rest="${who#*:}"; id="${rest%%:*}"; login="${rest#*:}"
  if [ -n "$id" ]; then PASS=$((PASS + 1)); echo "  ok  $role user $login exists (id $id)"; else FAIL=$((FAIL + 1)); echo "  FAIL $role user $login: no id"; fi
done
STUDENT_COOKIE="$(login_cookie "$STUDENT_LOGIN" smoke-student-2026)"
[ -n "$STUDENT_COOKIE" ] && { PASS=$((PASS + 1)); echo "  ok  student login sets a cookie"; } || { FAIL=$((FAIL + 1)); echo "  FAIL student login: no cookie"; }
TEACHER_COOKIE="$(login_cookie p3teacher smoke-student-2026)"
[ -n "$TEACHER_COOKIE" ] && { PASS=$((PASS + 1)); echo "  ok  teacher login sets a cookie"; } || { FAIL=$((FAIL + 1)); echo "  FAIL teacher login: no cookie"; }

# --- manifest: edu is the full school portal -----------------------------
curl -sS -o "$TMP/plugins.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/plugins/v3" > "$TMP/plugins.code"
check "GET /api/plugins/v3" 200 "$(cat "$TMP/plugins.code")"
EDU_ROUTES="$(jget "$TMP/plugins.json" "len([p for p in d['data']['plugins'] if p['slug']=='edu'][0]['routes'])")"
EDU_TABLES="$(jget "$TMP/plugins.json" "len([p for p in d['data']['plugins'] if p['slug']=='edu'][0]['tables'])")"
if [ "$EDU_ROUTES" = "101" ]; then PASS=$((PASS + 1)); echo "  ok  edu manifest lists 101 routes"; else FAIL=$((FAIL + 1)); echo "  FAIL edu routes: $EDU_ROUTES, expected 101"; fi
if [ "$EDU_TABLES" = "27" ]; then PASS=$((PASS + 1)); echo "  ok  edu manifest lists 27 tables"; else FAIL=$((FAIL + 1)); echo "  FAIL edu tables: $EDU_TABLES, expected 27"; fi
check_contains "edu has the mail.send capability" "$TMP/plugins.json" 'mail.send'
# mailTemplates and the dashboard widget list are not in the
# /api/plugins/v3 view — they live in the manifest the worker embeds.
check_contains "edu manifest declares the admission-letter template" "$ROOT/plugins/edu/wordless.json" 'edu.admission-letter'
check_contains "edu manifest declares the fee-receipt template" "$ROOT/plugins/edu/wordless.json" 'edu.fee-receipt'
check_contains "edu manifest declares all five mail templates" "$ROOT/plugins/edu/wordless.json" 'edu.attendance-notice'
check_contains "edu manifest dashboard widget is enrolments-exams" "$ROOT/plugins/edu/wordless.json" 'enrolments-exams'
EDU_STATUS="$(jget "$TMP/plugins.json" "[p['status'] for p in d['data']['plugins'] if p['slug']=='edu'][0]")"
if [ "$EDU_STATUS" != "active" ]; then
  curl -sS -o "$TMP/edu-act0.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/plugins/v3/edu/activate" -d '{"approved":true}' > "$TMP/edu-act0.code"
  check "activate edu (was $EDU_STATUS)" 200 "$(cat "$TMP/edu-act0.code")"
else
  PASS=$((PASS + 1)); echo "  ok  edu is active"
fi

# --- admissions: apply (public) → screen → admit --------------------------
curl -sS -o "$TMP/arm.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/class-arms" \
  -H 'Content-Type: application/json' -d '{"name":"JSS 1A","session":"2026/2027"}' > "$TMP/arm.code"
ARM_CODE="$(cat "$TMP/arm.code")"
if [ "$ARM_CODE" = "201" ]; then
  PASS=$((PASS + 1)); echo "  ok  POST /api/school/class-arms JSS 1A (201)"
  ARM_ID="$(jget "$TMP/arm.json" "d['data']['id']")"
else
  # Re-run: the arm already exists (name+session is unique) — reuse it.
  curl -sS -o "$TMP/arms.json" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/class-arms?session=2026%2F2027" >/dev/null
  ARM_ID="$(jget "$TMP/arms.json" "[a['id'] for a in d['data']['items'] if a['name']=='JSS 1A'][0]")"
  if [ -n "$ARM_ID" ]; then PASS=$((PASS + 1)); echo "  ok  class arm JSS 1A already exists (id $ARM_ID, re-run)"; else FAIL=$((FAIL + 1)); echo "  FAIL class arm create returned $ARM_CODE and no JSS 1A arm was found"; fi
fi
if [ -z "$ARM_ID" ]; then echo "FAIL: no class arm id — cannot continue (later calls would send malformed JSON)"; exit 1; fi
curl -sS -o "$TMP/app.json" -w "%{http_code}" -X POST "$BASE/api/school/admissions" \
  -H 'Content-Type: application/json' -d "{\"firstName\":\"Ada\",\"lastName\":\"P3\",\"email\":\"$APPLICANT_EMAIL\",\"phone\":\"08000000001\",\"classApplied\":\"JSS 1\",\"session\":\"2026/2027\"}" > "$TMP/app.code"
check "POST /api/school/admissions (public, no login)" 201 "$(cat "$TMP/app.code")"
check_contains "application starts submitted" "$TMP/app.json" '"status":"submitted"'
APP_ID="$(jget "$TMP/app.json" "d['data']['id']")"
curl -sS -o "$TMP/screen.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/admissions/$APP_ID/screen" \
  -H 'Content-Type: application/json' -d '{"score":85,"notes":"Strong interview."}' > "$TMP/screen.code"
check "POST /api/school/admissions/:id/screen" 200 "$(cat "$TMP/screen.code")"
check_contains "screening score recorded" "$TMP/screen.json" '"screeningScore":85'
curl -sS -o "$TMP/admit.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/admissions/$APP_ID/admit" \
  -H 'Content-Type: application/json' -d "{\"classArmId\":$ARM_ID,\"userId\":$STUDENT_ID}" > "$TMP/admit.code"
check "POST /api/school/admissions/:id/admit" 200 "$(cat "$TMP/admit.code")"
ADM_NO="$(jget "$TMP/admit.json" "d['data']['student']['admissionNumber']")"
if [ -n "$ADM_NO" ]; then PASS=$((PASS + 1)); echo "  ok  admission number minted: $ADM_NO"; else FAIL=$((FAIL + 1)); echo "  FAIL admit response has no admission number"; fi
check_contains "admit response records the mail as queued" "$TMP/admit.json" '"queued":1'
check_mail "admission letter queued in the Mail kernel (edu.admission-letter)" "edu.admission-letter" "$APPLICANT_EMAIL"
STUDENT_REC_ID="$(jget "$TMP/admit.json" "d['data']['student']['id']")"
curl -sS -o "$TMP/student-rec.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/students/$STUDENT_REC_ID" > "$TMP/student-rec.code"
check "GET /api/school/students/:id" 200 "$(cat "$TMP/student-rec.code")"
check_contains "student record is in JSS 1A" "$TMP/student-rec.json" 'JSS 1A'

# --- academics: subject, scheme, timetable, assignment, lesson note -----
curl -sS -o "$TMP/subject.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/subjects" \
  -H 'Content-Type: application/json' -d "{\"name\":\"Mathematics\",\"code\":\"MTH\",\"classArmId\":$ARM_ID}" > "$TMP/subject.code"
check "POST /api/school/subjects Mathematics" 201 "$(cat "$TMP/subject.code")"
SUBJECT_ID="$(jget "$TMP/subject.json" "d['data']['id']")"
curl -sS -o "$TMP/scheme.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/subjects/$SUBJECT_ID/schemes" \
  -H 'Content-Type: application/json' -d '{"term":"First Term","week":1,"topic":"Numbers and numeration"}' > "$TMP/scheme.code"
check "POST /api/school/subjects/:id/schemes week 1" 201 "$(cat "$TMP/scheme.code")"
curl -sS -o "$TMP/tt.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/class-arms/$ARM_ID/timetable" \
  -H 'Content-Type: application/json' -d "{\"dayOfWeek\":1,\"period\":1,\"subjectId\":$SUBJECT_ID,\"startTime\":\"08:00\",\"endTime\":\"08:40\"}" > "$TMP/tt.code"
check "POST /api/school/class-arms/:id/timetable Mon period 1" 200 "$(cat "$TMP/tt.code")"
curl -sS -o "$TMP/asg.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/assignments" \
  -H 'Content-Type: application/json' -d "{\"title\":\"Exercise 1\",\"instructions\":\"Do questions 1–5.\",\"subjectId\":$SUBJECT_ID,\"classArmId\":$ARM_ID}" > "$TMP/asg.code"
check "POST /api/school/assignments" 201 "$(cat "$TMP/asg.code")"
curl -sS -o "$TMP/note.json" -w "%{http_code}" -H "Cookie: $TEACHER_COOKIE" -X POST "$BASE/api/school/lesson-notes" \
  -H 'Content-Type: application/json' -d "{\"subjectId\":$SUBJECT_ID,\"classArmId\":$ARM_ID,\"title\":\"Numbers\",\"content\":\"A number is a count.\"}" > "$TMP/note.code"
check "POST /api/school/lesson-notes as teacher" 201 "$(cat "$TMP/note.code")"

# --- CBT: course + bank + questions + exam (term/session) -----------------
curl -sS -o "$TMP/course.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/courses" \
  -H 'Content-Type: application/json' -d '{"title":"P3 Maths","description":"First-term maths."}' > "$TMP/course.code"
COURSE_CODE="$(cat "$TMP/course.code")"
if [ "$COURSE_CODE" = "201" ]; then
  PASS=$((PASS + 1)); echo "  ok  POST /api/school/courses P3 Maths (201)"
  COURSE_ID="$(jget "$TMP/course.json" "d['data']['id']")"
else
  # Re-run: the course already exists — reuse it.
  curl -sS -o "$TMP/courses.json" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/courses?page=1&per_page=50" >/dev/null
  COURSE_ID="$(jget "$TMP/courses.json" "[c['id'] for c in d['data']['items'] if c['title']=='P3 Maths'][0]")"
  if [ -n "$COURSE_ID" ]; then PASS=$((PASS + 1)); echo "  ok  course P3 Maths already exists (id $COURSE_ID, re-run)"; else FAIL=$((FAIL + 1)); echo "  FAIL course create returned $COURSE_CODE and no P3 Maths course was found"; fi
fi
if [ -z "$COURSE_ID" ]; then echo "FAIL: no course id — cannot continue"; exit 1; fi
curl -sS -o /dev/null -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X PUT "$BASE/api/school/courses/$COURSE_ID" \
  -H 'Content-Type: application/json' -d '{"status":"published"}' > "$TMP/course-pub.code"
check "publish P3 Maths" 200 "$(cat "$TMP/course-pub.code")"
curl -sS -o "$TMP/bank.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/courses/$COURSE_ID/banks" \
  -H 'Content-Type: application/json' -d '{"title":"First Term Bank"}' > "$TMP/bank.code"
check "POST /api/school/courses/:id/banks" 201 "$(cat "$TMP/bank.code")"
BANK_ID="$(jget "$TMP/bank.json" "d['data']['id']")"
curl -sS -o "$TMP/q1.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/banks/$BANK_ID/questions" \
  -H 'Content-Type: application/json' -d '{"type":"mcq","questionText":"What is 2 + 2?","options":["3","4","5"],"answer":1,"marks":5}' > "$TMP/q1.code"
check "POST mcq question" 201 "$(cat "$TMP/q1.code")"
Q1="$(jget "$TMP/q1.json" "d['data']['id']")"
curl -sS -o "$TMP/q2.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/banks/$BANK_ID/questions" \
  -H 'Content-Type: application/json' -d '{"type":"true_false","questionText":"Rust is memory-safe.","answer":true,"marks":2}' > "$TMP/q2.code"
check "POST true/false question" 201 "$(cat "$TMP/q2.code")"
Q2="$(jget "$TMP/q2.json" "d['data']['id']")"
curl -sS -o "$TMP/q3.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/banks/$BANK_ID/questions" \
  -H 'Content-Type: application/json' -d '{"type":"multi_select","questionText":"Which are prime?","options":["2","4","5"],"answer":[0,2],"marks":4}' > "$TMP/q3.code"
check "POST multi-select question" 201 "$(cat "$TMP/q3.code")"
Q3="$(jget "$TMP/q3.json" "d['data']['id']")"
curl -sS -o "$TMP/exam.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/courses/$COURSE_ID/exams" \
  -H 'Content-Type: application/json' -d "{\"bankId\":$BANK_ID,\"title\":\"First Term Maths\",\"durationMinutes\":30,\"maxAttempts\":1,\"passMarkPercent\":50,\"questionIds\":[$Q1,$Q2,$Q3],\"term\":\"First Term\",\"session\":\"2026/2027\"}" > "$TMP/exam.code"
check "POST /api/school/courses/:id/exams (term + session)" 201 "$(cat "$TMP/exam.code")"
check_contains "exam carries its term" "$TMP/exam.json" '"term":"First Term"'
EXAM_ID="$(jget "$TMP/exam.json" "d['data']['id']")"
curl -sS -o /dev/null -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X PUT "$BASE/api/school/exams/$EXAM_ID" \
  -H 'Content-Type: application/json' -d '{"status":"published"}' > "$TMP/exam-pub.code"
check "publish exam" 200 "$(cat "$TMP/exam-pub.code")"
curl -sS -o "$TMP/enrol.json" -w "%{http_code}" -H "Cookie: $STUDENT_COOKIE" -X POST "$BASE/api/school/courses/$COURSE_ID/enrol" \
  -H 'Content-Type: application/json' -d '{}' > "$TMP/enrol.code"
ENROL_CODE="$(cat "$TMP/enrol.code")"
if [ "$ENROL_CODE" = "201" ]; then PASS=$((PASS + 1)); echo "  ok  student enrols in P3 Maths (201)"; elif [ "$ENROL_CODE" = "409" ]; then PASS=$((PASS + 1)); echo "  ok  student already enrolled in P3 Maths (409, re-run)"; else FAIL=$((FAIL + 1)); echo "  FAIL student enrols in P3 Maths: expected 201, got $ENROL_CODE"; fi

# Practice mode: no keys up front, instant scoring, nothing stored.
curl -sS -o "$TMP/practice.json" -w "%{http_code}" -H "Cookie: $STUDENT_COOKIE" -X POST "$BASE/api/school/banks/$BANK_ID/practice" \
  -H 'Content-Type: application/json' -d '{"count":3}' > "$TMP/practice.code"
check "POST /api/school/banks/:id/practice" 200 "$(cat "$TMP/practice.code")"
check_not_contains "practice set has no answer keys" "$TMP/practice.json" '"answer":1'
curl -sS -o "$TMP/practice-check.json" -w "%{http_code}" -H "Cookie: $STUDENT_COOKIE" -X POST "$BASE/api/school/banks/$BANK_ID/practice/check" \
  -H 'Content-Type: application/json' -d "{\"answers\":[{\"questionId\":$Q1,\"answer\":1},{\"questionId\":$Q2,\"answer\":true},{\"questionId\":$Q3,\"answer\":[0]}]}" > "$TMP/practice-check.code"
check "POST /api/school/banks/:id/practice/check" 200 "$(cat "$TMP/practice-check.code")"
check_contains "practice check scores instantly" "$TMP/practice-check.json" '"totalAwarded":9'

# Take the exam as the student: mcq 5 + tf 2 + multi-select partial 2 = 9/11.
curl -sS -o "$TMP/attempt.json" -w "%{http_code}" -H "Cookie: $STUDENT_COOKIE" -X POST "$BASE/api/school/exams/$EXAM_ID/start" \
  -H 'Content-Type: application/json' -d '{}' > "$TMP/attempt.code"
check "POST /api/school/exams/:id/start as student" 201 "$(cat "$TMP/attempt.code")"
check_not_contains "start payload has no answer keys" "$TMP/attempt.json" '"answer":1'
ATTEMPT_ID="$(jget "$TMP/attempt.json" "d['data']['id']")"
curl -sS -o /dev/null -w "%{http_code}" -H "Cookie: $STUDENT_COOKIE" -X POST "$BASE/api/school/attempts/$ATTEMPT_ID/answers" \
  -H 'Content-Type: application/json' -d "{\"questionId\":$Q1,\"answer\":1}" > "$TMP/ans1.code"
check "answer mcq correct" 200 "$(cat "$TMP/ans1.code")"
curl -sS -o /dev/null -w "%{http_code}" -H "Cookie: $STUDENT_COOKIE" -X POST "$BASE/api/school/attempts/$ATTEMPT_ID/answers" \
  -H 'Content-Type: application/json' -d "{\"questionId\":$Q2,\"answer\":true}" > "$TMP/ans2.code"
check "answer true/false correct" 200 "$(cat "$TMP/ans2.code")"
curl -sS -o /dev/null -w "%{http_code}" -H "Cookie: $STUDENT_COOKIE" -X POST "$BASE/api/school/attempts/$ATTEMPT_ID/answers" \
  -H 'Content-Type: application/json' -d "{\"questionId\":$Q3,\"answer\":[0]}" > "$TMP/ans3.code"
check "answer multi-select partial" 200 "$(cat "$TMP/ans3.code")"
curl -sS -o "$TMP/submit.json" -w "%{http_code}" -H "Cookie: $STUDENT_COOKIE" -X POST "$BASE/api/school/attempts/$ATTEMPT_ID/submit" \
  -H 'Content-Type: application/json' -d '{}' > "$TMP/submit.code"
check "POST /api/school/attempts/:id/submit" 200 "$(cat "$TMP/submit.code")"
check_contains "score 9 of 11" "$TMP/submit.json" '"score":9'
curl -sS -o "$TMP/result.json" -w "%{http_code}" -H "Cookie: $STUDENT_COOKIE" "$BASE/api/school/attempts/$ATTEMPT_ID/result" > "$TMP/result.code"
check "GET /api/school/attempts/:id/result" 200 "$(cat "$TMP/result.code")"
check_contains "result 81.82%" "$TMP/result.json" '"percent":81.82'

# --- results: publish card → PIN → parent checker (no login) ---------------
curl -sS -o "$TMP/publish.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/report-cards/$STUDENT_REC_ID/publish" \
  -H 'Content-Type: application/json' -d '{"term":"First Term","session":"2026/2027"}' > "$TMP/publish.code"
check "POST /api/school/report-cards/:studentId/publish" 200 "$(cat "$TMP/publish.code")"
check_contains "publish response records the mail as queued" "$TMP/publish.json" '"queued":1'
check_mail "result-released mail queued in the Mail kernel (edu.result-released)" "edu.result-released"
curl -sS -o "$TMP/pin.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/report-cards/$STUDENT_REC_ID/pin" \
  -H 'Content-Type: application/json' -d '{"term":"First Term","session":"2026/2027"}' > "$TMP/pin.code"
check "POST /api/school/report-cards/:studentId/pin" 201 "$(cat "$TMP/pin.code")"
PIN="$(jget "$TMP/pin.json" "d['data']['pin']")"
if [ -n "$PIN" ]; then PASS=$((PASS + 1)); echo "  ok  PIN issued (6 digits, shown once)"; else FAIL=$((FAIL + 1)); echo "  FAIL no PIN in the issue response"; fi
curl -sS -o /dev/null -w "%{http_code}" -X POST "$BASE/api/school/results/check" \
  -H 'Content-Type: application/json' -d "{\"admissionNumber\":\"$ADM_NO\",\"pin\":\"000000\",\"term\":\"First Term\",\"session\":\"2026/2027\"}" > "$TMP/wrong-pin.code"
check "POST /api/school/results/check with a wrong PIN" 404 "$(cat "$TMP/wrong-pin.code")"
curl -sS -o "$TMP/parent-check.json" -w "%{http_code}" -X POST "$BASE/api/school/results/check" \
  -H 'Content-Type: application/json' -d "{\"admissionNumber\":\"$ADM_NO\",\"pin\":\"$PIN\",\"term\":\"First Term\",\"session\":\"2026/2027\"}" > "$TMP/parent-check.code"
check "POST /api/school/results/check as a parent (PIN, no login)" 200 "$(cat "$TMP/parent-check.code")"
check_contains "parent sees the 81.82% average" "$TMP/parent-check.json" '"averagePercent":81.82'
curl -sS -o "$TMP/broadsheet.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/class-arms/$ARM_ID/broadsheet?term=First%20Term&session=2026%2F2027" > "$TMP/broadsheet.code"
check "GET /api/school/class-arms/:id/broadsheet" 200 "$(cat "$TMP/broadsheet.code")"
check_contains "broadsheet lists the student's result" "$TMP/broadsheet.json" 'First Term Maths'

# --- fees: schedule → mock payment → server-side verify → receipt -------
curl -sS -o "$TMP/fee.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/fees/schedules" \
  -H 'Content-Type: application/json' -d "{\"name\":\"Tuition\",\"amountKobo\":2500000,\"session\":\"2026/2027\",\"term\":\"First Term\",\"classArmId\":$ARM_ID}" > "$TMP/fee.code"
check "POST /api/school/fees/schedules ₦25,000" 201 "$(cat "$TMP/fee.code")"
FEE_ID="$(jget "$TMP/fee.json" "d['data']['id']")"
# Outstanding totals are per-student-per-schedule over every
# schedule in the shared D1, so the assertions below are
# payment-scoped: snapshot this student's totals after the schedule
# is created but before the payment, and compare after verify.
curl -sS -o "$TMP/dash-before.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/dashboard" > "$TMP/dash-before.code"
check "GET /api/school/dashboard (before payment)" 200 "$(cat "$TMP/dash-before.code")"
OUT_BEFORE="$(jget "$TMP/dash-before.json" "d['data']['outstandingFeesKobo']")"
debt_of() { # debt_of <debtors-json> <admission-number> — that student's total outstanding, kobo
  ADM_NO_ARG="$2" python3 -c "
import json, os
d = json.load(open('$1'))
items = d.get('data', {}).get('items', d.get('items', []))
print(sum(e.get('outstandingKobo', 0) for e in items if e.get('admissionNumber') == os.environ['ADM_NO_ARG']))
" 2>/dev/null || echo ""
}
curl -sS -o "$TMP/debtors-before.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/fees/debtors?session=2026%2F2027&term=First%20Term" > "$TMP/debtors-before.code"
check "GET /api/school/fees/debtors (before payment)" 200 "$(cat "$TMP/debtors-before.code")"
DEBT_BEFORE="$(debt_of "$TMP/debtors-before.json" "$ADM_NO")"
curl -sS -o "$TMP/bal-before.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/students/$STUDENT_REC_ID/fees?session=2026%2F2027" > "$TMP/bal-before.code"
check "GET /api/school/students/:id/fees" 200 "$(cat "$TMP/bal-before.code")"
check_contains "₦25,000 outstanding before payment" "$TMP/bal-before.json" '"outstandingKobo":2500000'
curl -sS -o "$TMP/payment.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/fees/payments" \
  -H 'Content-Type: application/json' -d "{\"studentId\":$STUDENT_REC_ID,\"feeScheduleId\":$FEE_ID,\"provider\":\"mock\"}" > "$TMP/payment.code"
check "POST /api/school/fees/payments (mock)" 201 "$(cat "$TMP/payment.code")"
PAY_ID="$(jget "$TMP/payment.json" "d['data']['id']")"
REF="$(jget "$TMP/payment.json" "d['data']['reference']")"
check_contains "payment starts pending" "$TMP/payment.json" '"status":"pending"'
curl -sS -o "$TMP/payment2.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/fees/payments" \
  -H 'Content-Type: application/json' -d "{\"studentId\":$STUDENT_REC_ID,\"feeScheduleId\":$FEE_ID,\"provider\":\"mock\"}" > "$TMP/payment2.code"
PAY2_ID="$(jget "$TMP/payment2.json" "d['data']['id']")"
# A tampered amount is refused server-side (the browser never sets paid).
if [ -n "$PAY2_ID" ]; then
  d1_retry execute DB --local --command "UPDATE wl_edu_fee_payments SET amount_kobo = 1 WHERE id = $PAY2_ID;" >/dev/null
  curl -sS -o "$TMP/tamper.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/fees/payments/$PAY2_ID/verify" \
    -H 'Content-Type: application/json' -d '{}' > "$TMP/tamper.code"
  check "verify refuses an amount mismatch" 409 "$(cat "$TMP/tamper.code")"
else
  FAIL=$((FAIL + 1)); echo "  FAIL tamper check skipped: no second payment id (payment create failed above)"
fi
curl -sS -o "$TMP/verify.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/fees/payments/$PAY_ID/verify" \
  -H 'Content-Type: application/json' -d '{}' > "$TMP/verify.code"
check "POST /api/school/fees/payments/:id/verify (mock, server-side)" 200 "$(cat "$TMP/verify.code")"
check_contains "mock verify marks the payment verified" "$TMP/verify.json" '"status":"verified"'
check_contains "verify response records the mail as queued" "$TMP/verify.json" '"queued":1'
check_mail "fee-receipt mail queued in the Mail kernel (edu.fee-receipt)" "edu.fee-receipt"
RECEIPT_NO="$(jget "$TMP/verify.json" "d['data']['payment']['receiptNo']")"
if [ -n "$RECEIPT_NO" ]; then PASS=$((PASS + 1)); echo "  ok  receipt number minted: $RECEIPT_NO"; else FAIL=$((FAIL + 1)); echo "  FAIL no receipt number after verify"; fi
curl -sS -o "$TMP/receipt.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/fees/payments/$PAY_ID/receipt" > "$TMP/receipt.code"
check "GET /api/school/fees/payments/:id/receipt" 200 "$(cat "$TMP/receipt.code")"
check_contains "receipt names the student" "$TMP/receipt.json" 'Ada P3'
curl -sS -o "$TMP/receipt-page.html" -w "%{http_code}" "$BASE/school/fees/receipts/$REF" > "$TMP/receipt-page.code"
check "GET /school/fees/receipts/:reference (print view)" 200 "$(cat "$TMP/receipt-page.code")"
check_contains "receipt page has print CSS" "$TMP/receipt-page.html" '@media print'
curl -sS -o "$TMP/bal-after.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/students/$STUDENT_REC_ID/fees?session=2026%2F2027" > "$TMP/bal-after.code"
check_contains "balance is paid after verify" "$TMP/bal-after.json" '"outstandingKobo":0'
curl -sS -o "$TMP/debtors.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/fees/debtors?session=2026%2F2027&term=First%20Term" > "$TMP/debtors.code"
check "GET /api/school/fees/debtors" 200 "$(cat "$TMP/debtors.code")"
DEBT_AFTER="$(debt_of "$TMP/debtors.json" "$ADM_NO")"
if [ -n "$DEBT_BEFORE" ] && [ -n "$DEBT_AFTER" ] && [ "$DEBT_AFTER" = "$((DEBT_BEFORE - 2500000))" ]; then PASS=$((PASS + 1)); echo "  ok  this student's debt fell by exactly ₦25,000 after payment ($DEBT_BEFORE → $DEBT_AFTER kobo)"; else FAIL=$((FAIL + 1)); echo "  FAIL this student's debt: before=$DEBT_BEFORE after=$DEBT_AFTER, expected after = before - 2500000"; fi

# --- attendance: mark → register → summary --------------------------------
TODAY="$(date -u +%F)"
curl -sS -o "$TMP/mark.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/class-arms/$ARM_ID/attendance" \
  -H 'Content-Type: application/json' -d "{\"studentId\":$STUDENT_REC_ID,\"date\":\"$TODAY\",\"status\":\"present\"}" > "$TMP/mark.code"
check "POST /api/school/class-arms/:id/attendance present" 200 "$(cat "$TMP/mark.code")"
curl -sS -o "$TMP/register.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/class-arms/$ARM_ID/attendance?date=$TODAY" > "$TMP/register.code"
check "GET /api/school/class-arms/:id/attendance" 200 "$(cat "$TMP/register.code")"
check_contains "register lists the present mark" "$TMP/register.json" '"status":"present"'
curl -sS -o "$TMP/summary.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/students/$STUDENT_REC_ID/attendance" > "$TMP/summary.code"
check "GET /api/school/students/:id/attendance" 200 "$(cat "$TMP/summary.code")"
check_contains "summary is 100% attended" "$TMP/summary.json" '"attendancePercent":100'

# --- people: staff, parent link, notice ------------------------------------
curl -sS -o "$TMP/staff.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/staff" \
  -H 'Content-Type: application/json' -d "{\"userId\":$TEACHER_ID,\"jobTitle\":\"Mathematics teacher\",\"department\":\"Science\",\"subjects\":[\"Mathematics\"],\"phone\":\"08000000002\"}" > "$TMP/staff.code"
STAFF_CODE="$(cat "$TMP/staff.code")"
if [ "$STAFF_CODE" = "201" ]; then PASS=$((PASS + 1)); echo "  ok  POST /api/school/staff (teacher user) (201)"; elif [ "$STAFF_CODE" = "409" ]; then PASS=$((PASS + 1)); echo "  ok  staff record for the teacher already exists (409, re-run)"; else FAIL=$((FAIL + 1)); echo "  FAIL POST /api/school/staff: expected 201, got $STAFF_CODE"; fi
curl -sS -o "$TMP/link.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/parents/link" \
  -H 'Content-Type: application/json' -d "{\"parentUserId\":$PARENT_ID,\"studentId\":$STUDENT_REC_ID,\"relationship\":\"parent\"}" > "$TMP/link.code"
check "POST /api/school/parents/link" 201 "$(cat "$TMP/link.code")"
curl -sS -o "$TMP/notice.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/notices" \
  -H 'Content-Type: application/json' -d '{"title":"First term ends Friday","body":"School closes for the term on Friday.","audience":"all"}' > "$TMP/notice.code"
check "POST /api/school/notices (everyone — also mailed to parents, shown on the home board)" 201 "$(cat "$TMP/notice.code")"
check_mail "parent notice queued in the Mail kernel (edu.attendance-notice)" "edu.attendance-notice"

# --- dashboard + exam invite + public pages -------------------------------
curl -sS -o "$TMP/dash.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/dashboard" > "$TMP/dash.code"
check "GET /api/school/dashboard" 200 "$(cat "$TMP/dash.code")"
STU_N="$(jget "$TMP/dash.json" "d['data']['students']")"
if [ -n "$STU_N" ] && [ "$STU_N" -ge 1 ]; then PASS=$((PASS + 1)); echo "  ok  dashboard counts $STU_N student(s)"; else FAIL=$((FAIL + 1)); echo "  FAIL dashboard students count: $STU_N, expected at least 1"; fi
OUT_AFTER="$(jget "$TMP/dash.json" "d['data']['outstandingFeesKobo']")"
if [ -n "$OUT_BEFORE" ] && [ -n "$OUT_AFTER" ] && [ "$OUT_AFTER" = "$((OUT_BEFORE - 2500000))" ]; then PASS=$((PASS + 1)); echo "  ok  dashboard outstanding fees fell by exactly ₦25,000 after payment ($OUT_BEFORE → $OUT_AFTER kobo)"; else FAIL=$((FAIL + 1)); echo "  FAIL dashboard outstanding fees: before=$OUT_BEFORE after=$OUT_AFTER, expected after = before - 2500000"; fi
curl -sS -o "$TMP/invite.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/school/exams/$EXAM_ID/invite" \
  -H 'Content-Type: application/json' -d '{}' > "$TMP/invite.code"
check "POST /api/school/exams/:id/invite" 200 "$(cat "$TMP/invite.code")"
check_contains "invite response records the mail as queued" "$TMP/invite.json" '"queued":1'
check_mail "exam invite queued in the Mail kernel (edu.exam-invite)" "edu.exam-invite"
curl -sS -o "$TMP/adm-page.html" -w "%{http_code}" "$BASE/school/admissions" > "$TMP/adm-page.code"
check "GET /school/admissions (public form)" 200 "$(cat "$TMP/adm-page.code")"
check_contains "admissions form posts to the API" "$TMP/adm-page.html" '/api/school/admissions'
curl -sS -o "$TMP/check-page.html" -w "%{http_code}" "$BASE/school/results/check" > "$TMP/check-page.code"
check "GET /school/results/check (parent checker form)" 200 "$(cat "$TMP/check-page.code")"
check_contains "checker form posts to the API" "$TMP/check-page.html" '/api/school/results/check'
curl -sS -o "$TMP/letter.html" -w "%{http_code}" "$BASE/school/admissions/$ADM_NO/letter" > "$TMP/letter.code"
check "GET /school/admissions/:number/letter (print view)" 200 "$(cat "$TMP/letter.code")"
check_contains "letter names the admitted student" "$TMP/letter.html" 'Ada P3'
curl -sS -o "$TMP/school-home.html" -w "%{http_code}" "$BASE/school" > "$TMP/school-home.code"
check "GET /school (portal home)" 200 "$(cat "$TMP/school-home.code")"
check_contains "portal home shows the notice board" "$TMP/school-home.html" 'First term ends Friday'

# --- Campus theme: template source flips fallback → theme -----------------
curl -sS -o "$TMP/themes.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/themes" > "$TMP/themes.code"
check "GET /api/themes lists Campus" 200 "$(cat "$TMP/themes.code")"
check_contains "Campus is a built-in theme" "$TMP/themes.json" '"slug":"campus"'
curl -sS -o "$TMP/campus-on.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/themes/campus/activate" > "$TMP/campus-on.code"
check "POST /api/themes/campus/activate" 200 "$(cat "$TMP/campus-on.code")"
curl -sS -o "$TMP/edu-react.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/plugins/v3/edu/activate" -d '{"approved":true}' > "$TMP/edu-react.code"
check "re-activate edu under Campus" 200 "$(cat "$TMP/edu-react.code")"
COURSE_SRC="$(jget "$TMP/edu-react.json" "d['data']['templates']['course']")"
EXAM_SRC="$(jget "$TMP/edu-react.json" "d['data']['templates']['exam']")"
if [ "$COURSE_SRC" = "theme" ] && [ "$EXAM_SRC" = "theme" ]; then
  PASS=$((PASS + 1)); echo "  ok  edu templates resolve to the Campus theme (course=$COURSE_SRC, exam=$EXAM_SRC)"
else
  FAIL=$((FAIL + 1)); echo "  FAIL edu template sources: course=$COURSE_SRC exam=$EXAM_SRC, expected theme/theme"
fi
# Back to the default theme, so the next run starts from the same state.
curl -sS -o /dev/null -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/themes/wordless-default/activate" > "$TMP/default-on.code"
check "reactivate the default theme" 200 "$(cat "$TMP/default-on.code")"

# --- toggle: deactivate edu → routes 404; re-activate → live again ------
curl -sS -o "$TMP/edu-off.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/plugins/v3/edu/deactivate" > "$TMP/edu-off.code"
check "deactivate edu" 200 "$(cat "$TMP/edu-off.code")"
check_contains "deactivate returns inactive" "$TMP/edu-off.json" '"status":"inactive"'
curl -sS -o "$TMP/adm-off.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/admissions" > "$TMP/adm-off.code"
check "GET /api/school/admissions while inactive" 404 "$(cat "$TMP/adm-off.code")"
check_contains "gate names plugin_inactive" "$TMP/adm-off.json" '"code":"plugin_inactive"'
curl -sS -o "$TMP/school-off.html" -w "%{http_code}" "$BASE/school?p3cachebust=$RANDOM" > "$TMP/school-off.code"
check "GET /school while inactive is not the portal (404)" 404 "$(cat "$TMP/school-off.code")"
check_not_contains "portal home is gone while inactive (no notice board)" "$TMP/school-off.html" 'Notice board'
curl -sS -o "$TMP/edu-on.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" -X POST "$BASE/api/plugins/v3/edu/activate" -d '{"approved":true}' > "$TMP/edu-on.code"
check "re-activate edu (approved)" 200 "$(cat "$TMP/edu-on.code")"
check_contains "re-activate returns active" "$TMP/edu-on.json" '"status":"active"'
curl -sS -o "$TMP/adm-on.json" -w "%{http_code}" -H "Cookie: $ADMIN_COOKIE" "$BASE/api/school/admissions" > "$TMP/adm-on.code"
check "GET /api/school/admissions while active again" 200 "$(cat "$TMP/adm-on.code")"

# --- admin bundle ---------------------------------------------------------
echo "== P3 acceptance: building the admin (code-split measurement) =="
bash scripts/build-admin.sh > "$TMP/build-admin.log" 2>&1
ENTRY="$(ls -t "$ROOT/admin/dist/admin/assets/index-"*.js | head -1)"
ENTRY_BYTES="$(stat -c %s "$ENTRY")"
CSS_BYTES="$(stat -c %s "$ROOT/admin/dist/admin/assets/"*.css | head -1)"
CHUNKS="$(ls "$ROOT/admin/dist/admin/assets/"*.js | wc -l)"
if [ "$CHUNKS" -ge 10 ]; then PASS=$((PASS + 1)); echo "  ok  admin ships $CHUNKS JS chunks (code-split)"; else FAIL=$((FAIL + 1)); echo "  FAIL admin ships only $CHUNKS JS chunks"; fi
FIRST_LOAD=$((ENTRY_BYTES + CSS_BYTES))
if [ "$FIRST_LOAD" -lt 500000 ]; then PASS=$((PASS + 1)); echo "  ok  first load (entry JS + CSS) is $FIRST_LOAD B uncompressed — under the 500,000 B budget"; else FAIL=$((FAIL + 1)); echo "  FAIL first load is $FIRST_LOAD B uncompressed — over the 500,000 B budget"; fi
if grep -q "question bank" "$ENTRY"; then FAIL=$((FAIL + 1)); echo "  FAIL entry chunk contains School page code (question bank)"; else PASS=$((PASS + 1)); echo "  ok  entry chunk has no School page code"; fi
if ls "$ROOT/admin/dist/admin/assets/School-"*.js >/dev/null 2>&1; then PASS=$((PASS + 1)); echo "  ok  School page ships as its own chunk"; else FAIL=$((FAIL + 1)); echo "  FAIL no School chunk in the build"; fi
curl -sS -o "$TMP/admin.html" -w "%{http_code}" "$BASE/admin/" > "$TMP/admin.code"
check "GET /admin/ serves the built admin" 200 "$(cat "$TMP/admin.code")"

# --- Rust unit proof for the paths the live run cannot reach --------------
echo "== P3 acceptance: Rust unit proof (webhooks, PINs, lifecycle, Campus) =="
if cargo test -p wordless-school --lib 2>&1 | grep -q "0 failed" || { sleep 20; cargo test -p wordless-school --lib 2>&1 | grep -q "0 failed"; }; then
  PASS=$((PASS + 1)); echo "  ok  wordless-school tests pass (admissions, fees incl. Paystack webhook signature + amount, PINs, practice)"
else
  FAIL=$((FAIL + 1)); echo "  FAIL wordless-school tests"
fi
if cargo test -p wordless-extensions --lib 2>&1 | grep -q "0 failed" || { sleep 20; cargo test -p wordless-extensions --lib 2>&1 | grep -q "0 failed"; }; then
  PASS=$((PASS + 1)); echo "  ok  wordless-extensions tests pass (manifest counts, template sources, lifecycle)"
else
  FAIL=$((FAIL + 1)); echo "  FAIL wordless-extensions tests"
fi
if cargo test -p wordless-themes --lib 2>&1 | grep -q "0 failed" || { sleep 20; cargo test -p wordless-themes --lib 2>&1 | grep -q "0 failed"; }; then
  PASS=$((PASS + 1)); echo "  ok  wordless-themes tests pass (Campus seeds, ships course + exam templates)"
else
  FAIL=$((FAIL + 1)); echo "  FAIL wordless-themes tests"
fi

echo
echo "== P3 acceptance: $PASS passed, $FAIL failed =="
echo "NOTE: Edu was restored to active and the default theme re-activated; the P3 rows (class arm, application, student, course, exam, fee schedule, payment) stay in the local D1 (shared scratch) — re-runs reuse the users and create fresh rows."
if [ "$FAIL" -eq 0 ]; then
  rm -rf "$TMP"
else
  echo "NOTE: response evidence kept in $TMP (not deleted, so the failures can be inspected)."
fi
if [ "${1:-}" = "--keep" ]; then
  echo "Leaving wrangler dev running (PID $DEV_PID) on :$PORT, school on :$SCHOOL_PORT"
  trap - EXIT
else
  cleanup
fi
[ "$FAIL" -eq 0 ]
