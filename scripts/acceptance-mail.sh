#!/usr/bin/env bash
# WORDLESS v3 Mail acceptance (Package B) — runs the Rust worker under
# local wrangler dev against a local D1 (migrations applied, one seeded
# admin) and exercises the kernel mail service end to end over HTTP:
#   dashboard-only provider setup (no wrangler command for settings)
#   SMTP configured from the dashboard only, with the honest failure:
#     no relay -> Failed with the exact reason (Workers have no TCP)
#   secret fields rejected with 400 (never stored in D1)
#   mock (Test Mode) test email: logged, never claimed delivered
#   one generic HTTP provider (a local echo server stands in for the
#     provider API): Edu admission, Market order confirmation and
#     Socio notification all send through it; switching provider in
#     settings only switches all three
#   bad credentials (401) -> clear error, mail queued for retry, not
#     lost; retry after fixing the endpoint delivers it
#   daily cap queues instead of dropping
#   no provider configured -> mail is logged only, UI says Test Mode
#   comment notification + password-reset mail wired through the kernel
#   templates list (17), DNS guidance, queue/log search, retry-due
#
# What this script CANNOT do (no live browser, no real provider key in
# this VM — stated plainly in docs/v3/MAIL-COMPLETION.md): send a real
# email through Resend/SendGrid/etc, or click through Settings > Mail
# in a real browser. The generic-provider echo server proves the HTTP
# send path (same fetch, same payload shape); the named providers are
# proved at the Rust level with a fake client (cargo test -p
# wordless-mail). A live send still needs a real provider key on
# staging.
#
# Usage: ./scripts/acceptance-mail.sh [--keep]
# Local-dev admin: login "admin", password "smoke-admin-2026" (same
# fixed local-only seed as scripts/acceptance-p1.sh; never a real
# password). The echo server's key is "acceptance-test-key" (fake).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

WRANGLER="$HOME/workspace/wordless/wordless-cms/node_modules/.bin/wrangler"
PORT="${ACCEPT_PORT:-8797}"
BASE="http://127.0.0.1:$PORT"
ECHO_PORT="${ECHO_PORT:-8899}"
PASS=0
FAIL=0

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

echo "== Mail acceptance: applying migrations (local D1) =="
"$WRANGLER" d1 migrations apply DB --local >/dev/null

echo "== Mail acceptance: seeding admin + admin_email =="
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
// admin_email (JSON-encoded string, as get_option reads it) so the
// comment notification has a recipient.
console.log("INSERT OR IGNORE INTO wp_options (option_name, option_value, autoload) VALUES ('admin_email', '\"admin@example.com\"', 'yes');");
NODE
"$WRANGLER" d1 execute DB --local --file "$SEED_SQL" >/dev/null
rm -f "$SEED_SQL"

echo "== Mail acceptance: starting local echo provider on :$ECHO_PORT =="
ECHO_LOG="$(mktemp)"
cat > /tmp/wordless-mail-echo.py <<'PY'
import http.server, json, sys
log_path = sys.argv[1]
class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        n = int(self.headers.get('Content-Length', 0))
        body = self.rfile.read(n).decode('utf-8', 'replace')
        with open(log_path, 'a') as f:
            f.write(self.path + ' ' + body + '\n')
        if self.path == '/unauthorized':
            payload = b'{"error": "incorrect API key"}'
            self.send_response(401)
        else:
            payload = b'{"id": "echo-1"}'
            self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)
    def log_message(self, *a):
        pass
http.server.HTTPServer(('127.0.0.1', int(sys.argv[2])), H).serve_forever()
PY
python3 /tmp/wordless-mail-echo.py "$ECHO_LOG" "$ECHO_PORT" > /tmp/wordless-mail-echo.out 2>&1 &
ECHO_PID=$!

echo "== Mail acceptance: starting wrangler dev on :$PORT =="
"$WRANGLER" dev --port "$PORT" --local --var MAIL_API_KEY:acceptance-test-key > /tmp/wordless-mail-acceptance-wrangler.log 2>&1 &
DEV_PID=$!
cleanup() { kill "$DEV_PID" "$ECHO_PID" 2>/dev/null || true; }
trap cleanup EXIT

for i in $(seq 1 150); do
  if curl -fsS -o /dev/null "$BASE/api/health" 2>/dev/null; then break; fi
  sleep 2
done

echo "== Mail acceptance: checks =="
TMP="$(mktemp -d)"

curl -sS -o "$TMP/login.json" -w "%{http_code}" -D "$TMP/login.headers" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d '{"login":"admin","password":"smoke-admin-2026"}' > "$TMP/login.code"
check "login as seeded admin" 200 "$(cat "$TMP/login.code")"
COOKIE="$(grep -i '^set-cookie:' "$TMP/login.headers" | head -1 | sed 's/^[^:]*: *//; s/;.*//' | tr -d '\r')"
AUTH=(-H "Cookie: $COOKIE" -H 'Content-Type: application/json')

# Reset mail settings to a known state first: settings persist in the
# shared local D1, so a re-run would otherwise start with the previous
# run's from-address / dnsVerified and the "no from-address" and
# "NOT verified" checks below would fail on stale state (script fix
# 2026-12-04).
curl -sS -o "$TMP/reset-settings.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d '{"provider":"mock","fromName":"","fromEmail":"","apiUrl":"","dnsVerified":false,"dailyCap":500}' > "$TMP/reset-settings.code"
check "reset mail settings to a known state" 200 "$(cat "$TMP/reset-settings.code")"

# --- initial status: Test Mode -----------------------------------------
curl -sS -o "$TMP/status0.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/status" > "$TMP/status0.code"
check "GET /api/mail/status" 200 "$(cat "$TMP/status0.code")"
check_contains "initial status is test_mode" "$TMP/status0.json" '"status":"test_mode"'
check_contains "test mode reason is honest" "$TMP/status0.json" 'never delivered'

# --- templates: 17 ------------------------------------------------------
curl -sS -o "$TMP/templates.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/templates" > "$TMP/templates.code"
check "GET /api/mail/templates" 200 "$(cat "$TMP/templates.code")"
for t in edu.admission-letter market.order-confirmation socio.new-message core.password-reset core.comment-notification; do
  check_contains "template $t listed" "$TMP/templates.json" "$t"
done

# --- DNS guidance --------------------------------------------------------
curl -sS -o "$TMP/dns0.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/dns" > "$TMP/dns0.code"
check "GET /api/mail/dns (no from-address yet)" 200 "$(cat "$TMP/dns0.code")"
check_contains "DNS guidance waits for a from-address" "$TMP/dns0.json" 'Set a from-address'

# --- Phase A: mock mode — comment + password-reset wiring ---------------
# Create + publish a post, comment on it, reset a user password; all
# three mails must be logged (mock), never claimed delivered.
python3 > "$TMP/post.json" <<'PY'
import json
print(json.dumps({"title": "Mail acceptance post", "slug": "mail-acceptance-post",
                  "content": "Hello.", "status": "publish", "type": "post"}))
PY
curl -sS -o "$TMP/post.out.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/posts" -d @"$TMP/post.json" > "$TMP/post.code"
check "create published post" 201 "$(cat "$TMP/post.code")"
curl -sS -o "$TMP/comment.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/posts/mail-acceptance-post/comments" \
  -d '{"author":"Ada","author_email":"ada@example.com","content":"Great post, thank you!"}' > "$TMP/comment.code"
check "post a comment" 201 "$(cat "$TMP/comment.code")"
curl -sS -o "$TMP/log1.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/log?q=comment-notification" > "$TMP/log1.code"
check "mail log search works" 200 "$(cat "$TMP/log1.code")"
check_contains "comment notification logged via kernel template" "$TMP/log1.json" 'core.comment-notification'
check_contains "comment notification is logged, not sent" "$TMP/log1.json" '"status":"logged"'
ADMIN_ID="$(python3 -c "import json;print(json.load(open('$TMP/login.json'))['data']['user']['id'])")"
curl -sS -o "$TMP/reset.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/users/$ADMIN_ID/reset-password" -d '{}' > "$TMP/reset.code"
check "admin password reset" 200 "$(cat "$TMP/reset.code")"
check_contains "password reset not emailed in test mode" "$TMP/reset.json" '"emailed":false'
# The reset issues a new temporary password and invalidates the old
# session, so re-login with it before any further authenticated call
# (script fix 2026-12-04: without this every later check 401s).
TEMP_PASS="$(python3 -c "import json;print(json.load(open('$TMP/reset.json'))['data']['temporaryPassword'])")"
curl -sS -o "$TMP/relogin.json" -w "%{http_code}" -D "$TMP/relogin.headers" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d "{\"login\":\"admin\",\"password\":\"$TEMP_PASS\"}" > "$TMP/relogin.code"
check "re-login with the temporary password" 200 "$(cat "$TMP/relogin.code")"
COOKIE="$(grep -i '^set-cookie:' "$TMP/relogin.headers" | head -1 | sed 's/^[^:]*: *//; s/;.*//' | tr -d '\r')"
AUTH=(-H "Cookie: $COOKIE" -H 'Content-Type: application/json')
curl -sS -o "$TMP/log2.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/log?q=password-reset" > "$TMP/log2.code"
check_contains "password-reset mail logged via kernel template" "$TMP/log2.json" 'core.password-reset'

# --- Phase B: SMTP from the dashboard only, honest failure --------------
curl -sS -o "$TMP/smtp.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d '{"provider":"smtp","fromName":"Faith and Love College","fromEmail":"hello@faithandlove.example","smtpHost":"smtp.gmail.com","smtpPort":587,"smtpTls":"starttls","smtpUser":"user@gmail.com"}' > "$TMP/smtp.code"
check "PUT mail settings (SMTP, dashboard only)" 200 "$(cat "$TMP/smtp.code")"
check_contains "SMTP settings stored without wrangler" "$TMP/smtp.json" '"smtpHost":"smtp.gmail.com"'
curl -sS -o "$TMP/status1.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/status" > "$TMP/status1.code"
check_contains "SMTP without relay reports Failed" "$TMP/status1.json" '"status":"failed"'
check_contains "SMTP failure names the real reason" "$TMP/status1.json" 'cannot open SMTP connections directly'
curl -sS -o "$TMP/secret.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d '{"apiKey":"must-never-land"}' > "$TMP/secret.code"
check "secret field rejected with 400" 400 "$(cat "$TMP/secret.code")"
check_contains "secret rejection names wrangler secret put" "$TMP/secret.json" 'wrangler secret put'

# --- Phase C: one generic provider — Edu, Market, Socio -----------------
curl -sS -o "$TMP/gen.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d "{\"provider\":\"generic\",\"apiUrl\":\"http://127.0.0.1:$ECHO_PORT/send\",\"fromName\":\"Faith and Love College\",\"fromEmail\":\"hello@faithandlove.example\"}" > "$TMP/gen.code"
check "PUT mail settings (generic provider)" 200 "$(cat "$TMP/gen.code")"
curl -sS -o "$TMP/test.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/mail/test" \
  -d '{"to":"owner@example.com"}' > "$TMP/test.code"
check "POST /api/mail/test" 200 "$(cat "$TMP/test.code")"
check_contains "test email delivered via generic provider" "$TMP/test.json" '"delivered":true'
check_contains "echo server received the test POST" "$ECHO_LOG" 'Wordless test email'

send_template() { # send_template <template> <plugin> <data-json> <out-file>
  python3 - "$1" "$2" "$3" <<'PY' > "$TMP/send-body.json"
import json, sys
print(json.dumps({"template": sys.argv[1], "plugin": sys.argv[2],
                  "to": "ada@example.com", "data": json.loads(sys.argv[3])}))
PY
  curl -sS -o "$4" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/mail/send" -d @"$TMP/send-body.json" > "$4.code"
}
send_template "edu.admission-letter" "edu" '{"student_name":"Ada Okafor","class_name":"JSS 1A","session":"2026/2027","admission_number":"FLC/2026/0142","deadline":"12 December 2026"}' "$TMP/edu.json"
check "Edu admission letter sends" 200 "$(cat "$TMP/edu.json.code")"
check_contains "Edu admission delivered" "$TMP/edu.json" '"delivered":true'
check_contains "Edu admission used the generic provider" "$TMP/edu.json" '"provider":"generic"'
check_contains "echo server got the admission letter" "$ECHO_LOG" 'FLC/2026/0142'
send_template "market.order-confirmation" "market" '{"customer_name":"Ada","order_id":"ORD-1","amount":"₦25,000"}' "$TMP/market.json"
check "Market order confirmation sends" 200 "$(cat "$TMP/market.json.code")"
check_contains "Market order delivered" "$TMP/market.json" '"delivered":true'
check_contains "echo server got the order confirmation" "$ECHO_LOG" 'ORD-1'
send_template "socio.new-message" "socio" '{"name":"Ada","from_name":"Bola","message_excerpt":"Hello!"}' "$TMP/socio.json"
check "Socio notification sends" 200 "$(cat "$TMP/socio.json.code")"
check_contains "Socio notification delivered" "$TMP/socio.json" '"delivered":true'
curl -sS -o "$TMP/status2.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/status" > "$TMP/status2.code"
check_contains "status is Connected after real sends" "$TMP/status2.json" '"status":"connected"'

# Switching provider in settings only switches all three: mock now.
curl -sS -o "$TMP/mock2.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d '{"provider":"mock"}' > "$TMP/mock2.code"
check "switch provider to mock (settings only)" 200 "$(cat "$TMP/mock2.code")"
send_template "edu.admission-letter" "edu" '{"student_name":"Ada Okafor","class_name":"JSS 1A","session":"2026/2027","admission_number":"FLC/2026/0143","deadline":"12 December 2026"}' "$TMP/edu2.json"
check_contains "after switch, Edu mail is logged not sent" "$TMP/edu2.json" '"provider":"mock"'
check_contains "after switch, Edu mail not delivered" "$TMP/edu2.json" '"delivered":false'
if grep -q 'FLC/2026/0143' "$ECHO_LOG"; then
  FAIL=$((FAIL + 1)); echo "  FAIL mock send must not reach the echo provider"
else
  PASS=$((PASS + 1)); echo "  ok  mock send did not reach the echo provider"
fi
# Switch back to the generic provider.
curl -sS -o "$TMP/gen2.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d "{\"provider\":\"generic\",\"apiUrl\":\"http://127.0.0.1:$ECHO_PORT/send\"}" > "$TMP/gen2.code"
check "switch provider back to generic (settings only)" 200 "$(cat "$TMP/gen2.code")"

# --- Phase D: bad credentials -> clear error, queued, retried -----------
curl -sS -o "$TMP/bad.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d "{\"provider\":\"generic\",\"apiUrl\":\"http://127.0.0.1:$ECHO_PORT/unauthorized\"}" > "$TMP/bad.code"
check "point provider at the 401 endpoint" 200 "$(cat "$TMP/bad.code")"
send_template "edu.admission-letter" "edu" '{"student_name":"Ada Okafor","class_name":"JSS 1A","session":"2026/2027","admission_number":"FLC/2026/0144","deadline":"12 December 2026"}' "$TMP/edu3.json"
check_contains "bad credentials: not delivered" "$TMP/edu3.json" '"delivered":false'
check_contains "bad credentials: exact reason (wrong key)" "$TMP/edu3.json" 'wrong or revoked'
check_contains "bad credentials: mail queued" "$TMP/edu3.json" '"queued":true'
QID="$(python3 -c "import json;print(json.load(open('$TMP/edu3.json'))['data']['queueId'])")"
echo "  (queued mail id $QID)"
curl -sS -o "$TMP/queue1.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/queue?status=queued" > "$TMP/queue1.code"
check "GET /api/mail/queue" 200 "$(cat "$TMP/queue1.code")"
check_contains "queue shows the failed mail" "$TMP/queue1.json" 'edu.admission-letter'
# Fix the endpoint, retry the same queued mail: it delivers, nothing lost.
curl -sS -o "$TMP/fix.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d "{\"provider\":\"generic\",\"apiUrl\":\"http://127.0.0.1:$ECHO_PORT/send\"}" > "$TMP/fix.code"
check "point provider back at the good endpoint" 200 "$(cat "$TMP/fix.code")"
curl -sS -o "$TMP/retry.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/mail/queue/$QID/retry" -d '{}' > "$TMP/retry.code"
check "POST /api/mail/queue/:id/retry" 200 "$(cat "$TMP/retry.code")"
check_contains "retried mail delivered" "$TMP/retry.json" '"delivered":true'
check_contains "echo server got the retried admission" "$ECHO_LOG" 'FLC/2026/0144'

# --- Phase E: daily cap queues instead of dropping -----------------------
curl -sS -o "$TMP/cap.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d '{"dailyCap":1}' > "$TMP/cap.code"
check "set daily cap to 1" 200 "$(cat "$TMP/cap.code")"
send_template "market.order-confirmation" "market" '{"customer_name":"Ada","order_id":"ORD-2","amount":"₦5,000"}' "$TMP/capped.json"
check_contains "capped mail is queued, not dropped" "$TMP/capped.json" '"queued":true'
check_contains "capped mail names the cap" "$TMP/capped.json" 'Daily mail cap reached'
curl -sS -o "$TMP/cap2.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d '{"dailyCap":500}' > "$TMP/cap2.code"
check "restore daily cap to 500" 200 "$(cat "$TMP/cap2.code")"

# --- Phase F: no provider configured -> logged only, UI says so ---------
curl -sS -o "$TMP/mock3.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d '{"provider":"mock"}' > "$TMP/mock3.code"
check "back to mock (no provider)" 200 "$(cat "$TMP/mock3.code")"
send_template "socio.new-message" "socio" '{"name":"Ada","from_name":"Bola","message_excerpt":"Hello again!"}' "$TMP/socio2.json"
check_contains "no provider: mail logged only" "$TMP/socio2.json" '"delivered":false'
curl -sS -o "$TMP/status3.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/status" > "$TMP/status3.code"
check_contains "no provider: status says Test Mode" "$TMP/status3.json" '"status":"test_mode"'

# --- retry-due endpoint + DNS guidance with a from-domain ----------------
curl -sS -o "$TMP/retrydue.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/mail/retry-due" -d '{}' > "$TMP/retrydue.code"
check "POST /api/mail/retry-due" 200 "$(cat "$TMP/retrydue.code")"
check_contains "retry-due reports counts" "$TMP/retrydue.json" '"attempted"'
curl -sS -o "$TMP/dns1.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/dns" > "$TMP/dns1.code"
check_contains "DNS guidance built from the from-domain" "$TMP/dns1.json" 'faithandlove.example'
check_contains "DNS guidance includes SPF" "$TMP/dns1.json" 'v=spf1'
check_contains "DNS guidance says NOT verified" "$TMP/dns1.json" 'NOT verified'
curl -sS -o "$TMP/dns2.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d '{"dnsVerified":true}' > "$TMP/dns2.code"
check "confirm DNS records (owner confirmation)" 200 "$(cat "$TMP/dns2.code")"

# --- admin SPA ships the Mail page ---------------------------------------
curl -sS -o "$TMP/admin.html" -w "%{http_code}" "$BASE/admin/" > "$TMP/admin.code"
check "GET /admin/ serves the built admin" 200 "$(cat "$TMP/admin.code")"
# The Mail page is a lazy chunk (Mail-*.js), not the alphabetically
# first asset — head -1 used to pick it by luck and now lands on
# Activity-*.js (script fix 2026-12-04).
JS="$(ls "$ROOT/admin/dist/admin/assets/Mail-"*.js | head -1)"
check_contains "built JS ships the Mail page" "$JS" 'Send test email'
check_contains "built JS ships the DNS guidance" "$JS" 'SPF / DKIM / DMARC'
check_contains "built JS ships the SMTP honesty note" "$JS" 'cannot speak SMTP directly'

echo
echo "== Mail acceptance: $PASS passed, $FAIL failed =="
rm -rf "$TMP"
if [ "${1:-}" = "--keep" ]; then
  echo "Leaving wrangler dev (PID $DEV_PID) and echo server (PID $ECHO_PID) running"
  trap - EXIT
else
  cleanup
fi
[ "$FAIL" -eq 0 ]
