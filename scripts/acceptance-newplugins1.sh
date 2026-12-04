#!/usr/bin/env bash
# WORDLESS v3 new-plugins builder #1 — Newsletter / Forms / Events
# acceptance (Package B). Runs the Rust worker under local wrangler
# dev against a local D1 (migrations applied, one seeded admin) and
# exercises the three plugins end to end over HTTP:
#
#   Newsletter — inactive plugin answers 404 plugin_inactive (zero
#     queries); activate; create a list; subscribe (double opt-in:
#     pending + confirm mail queued); confirm via the token from D1
#     (welcome mail queued + series scheduled); duplicate subscribe
#     is honest (alreadySubscribed); campaign to the confirmed
#     subscriber (delivered via the generic echo provider);
#     unsubscribe via token; stats are real counts; the open pixel
#     returns a 1x1 GIF and counts an aggregate open; deactivate
#     returns the routes to 404.
#   Forms — build a contact form in the dashboard (published);
#     public page renders the fields; challenge + submit (honeypot
#     empty, correct answer) -> entry listed + notification mail
#     queued; CSV export contains the entry; wrong challenge answer
#     is refused; a filled honeypot is silently dropped (no entry).
#   Events — create an event (capacity 2) + a slot (capacity 1);
#     public page lists it; book the slot (confirmation mail queued,
#     reference EVT-YYYY-000001); second booking of the same slot is
#     refused (full); event-level booking works; reminder queues one
#     mail per confirmed booking; cancel frees the place.
#   Budgets — every public page < 300 KB; admin first-load JS
#     (index chunk, gzip) < 500 KB.
#
# What this script CANNOT do (no live browser, no real provider key
# in this VM): send a real email through Resend/SendGrid/etc, or
# click through the dashboard in a real browser. The generic-provider
# echo server proves the HTTP send path (same fetch, same payload
# shape); the named providers are proved at the Rust level
# (cargo test -p wordless-mail). A live send still needs a real
# provider key on staging.
#
# Usage: ./scripts/acceptance-newplugins1.sh [--keep]
# Local-dev admin: login "admin", password "smoke-admin-2026" (same
# fixed local-only seed as scripts/acceptance-mail.sh; never a real
# password). The echo server's key is "acceptance-test-key" (fake).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

WRANGLER="$HOME/workspace/wordless/wordless-cms/node_modules/.bin/wrangler"
# High ports: the usual 87xx range is shared by every other builder's
# acceptance run on this box, and two wrangler devs on one port silently
# split nothing — one wins the bind and the loser dies, while the
# readiness loop then happily tests the WINNER's database. 18798/18898
# are (as of 2026-12-04) unused by the other scripts.
PORT="${ACCEPT_PORT:-18798}"
BASE="http://127.0.0.1:$PORT"
ECHO_PORT="${ECHO_PORT:-18898}"
# Isolated local state: other builders run their own wrangler dev on
# this box (e.g. :8797 on the default state dir, :8813 on
# state-toggles). Sharing the default .wrangler/state D1 with a live
# dev server hangs workerd startup, so every D1/dev command below
# uses this dedicated persist dir.
STATE_DIR="$ROOT/.wrangler/state-newplugins1"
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
    echo "    (first 300 bytes of $2:)"; head -c 300 "$2" 2>/dev/null; echo
  fi
}

check_not_contains() { # check_not_contains <name> <file> <substring>
  if grep -qF "$3" "$2"; then
    FAIL=$((FAIL + 1)); echo "  FAIL $1: '$3' should not be in $2"
    echo "    (matching lines:)"; grep -F "$3" "$2" | head -3
  else
    PASS=$((PASS + 1)); echo "  ok  $1"
  fi
}

d1_value() { # d1_value <sql> -> first value of the first row, or ""
  "$WRANGLER" d1 execute DB --local --persist-to "$STATE_DIR" --command "$1" --json 2>/dev/null \
    | python3 -c "import json,sys
try:
  d=json.load(sys.stdin)
  rows=d[0]['results']
  print(list(rows[0].values())[0] if rows else '')
except Exception:
  print('')" 2>/dev/null || echo ""
}

echo "== New-plugins acceptance: applying migrations (local D1) =="
# Fresh scratch state on every run: the seeded slugs (weekly-letter,
# contact, carol-night) are UNIQUE per site, so a second run against
# old data would fail on create. The state dir is dedicated to this
# script (see STATE_DIR above); nothing else uses it.
rm -rf "$STATE_DIR"
"$WRANGLER" d1 migrations apply DB --local --persist-to "$STATE_DIR" >/dev/null

echo "== New-plugins acceptance: seeding admin + admin_email =="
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
console.log("INSERT OR IGNORE INTO wp_options (option_name, option_value, autoload) VALUES ('admin_email', '\"admin@example.com\"', 'yes');");
NODE
"$WRANGLER" d1 execute DB --local --persist-to "$STATE_DIR" --file "$SEED_SQL" >/dev/null
rm -f "$SEED_SQL"

echo "== New-plugins acceptance: starting local echo provider on :$ECHO_PORT =="
ECHO_LOG="$(mktemp)"
cat > /tmp/wordless-newplugins-echo.py <<'PY'
import http.server, sys
log_path = sys.argv[1]
class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        n = int(self.headers.get('Content-Length', 0))
        body = self.rfile.read(n).decode('utf-8', 'replace')
        with open(log_path, 'a') as f:
            f.write(self.path + ' ' + body + '\n')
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
python3 /tmp/wordless-newplugins-echo.py "$ECHO_LOG" "$ECHO_PORT" > /tmp/wordless-newplugins-echo.out 2>&1 &
ECHO_PID=$!

echo "== New-plugins acceptance: pre-building the worker (warms the cargo cache so wrangler's custom build is fast) =="
# The custom build inside `wrangler dev` shares one cargo lock with
# every other agent building on this box; on a loaded box it can take
# longer than the readiness loop below. Pre-build here (no timeout
# on this step) so the dev server's own rebuild is a cache hit.
env -u http_proxy -u https_proxy -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u all_proxy \
  WRANGLER_SEND_METRICS=false WORDLESS_NO_WASM_OPT=1 \
  bash scripts/build-worker.sh > /tmp/wordless-newplugins-prebuild.log 2>&1
echo "== New-plugins acceptance: starting wrangler dev on :$PORT =="
# Fail fast if a stale dev server already holds the port: two servers
# on one port (one orphaned, one fresh) silently split the traffic
# and the checks then read a mix of two databases.
if curl -fsS -o /dev/null -m 3 "$BASE/api/health" 2>/dev/null; then
  echo "ERROR: something already answers on :$PORT — kill the stale wrangler dev first (ps aux | grep 'wrangler dev')." >&2
  exit 1
fi
# Local-acceptance env: no telemetry POST (hangs on this box's egress
# proxy), no proxy for local work, and NO wasm-opt — the -Oz pass
# takes minutes under this box's load and the current optimized WASM
# (3,753,765 B) is already over the 3 MiB free-tier limit (a
# pre-existing, whole-worker condition — see the completion note);
# wrangler dev --local does not enforce the deploy size gate.
env -u http_proxy -u https_proxy -u HTTP_PROXY -u HTTPS_PROXY -u ALL_PROXY -u all_proxy \
  WRANGLER_SEND_METRICS=false WORDLESS_NO_WASM_OPT=1 \
  "$WRANGLER" dev --port "$PORT" --local --persist-to "$STATE_DIR" --var MAIL_API_KEY:acceptance-test-key > /tmp/wordless-newplugins-acceptance-wrangler.log 2>&1 &
DEV_PID=$!
# Killing the wrangler shim does not kill its node child (cli.js);
# take both, or the child keeps the port and the next run splits
# traffic between the stale server and the new one.
cleanup() { kill "$DEV_PID" "$ECHO_PID" 2>/dev/null || true; pkill -f "cli.js dev --port $PORT" 2>/dev/null || true; }
trap cleanup EXIT

for i in $(seq 1 150); do
  if ! kill -0 "$DEV_PID" 2>/dev/null; then
    echo "wrangler dev died during startup; last log lines:"
    tail -30 /tmp/wordless-newplugins-acceptance-wrangler.log
    exit 1
  fi
  if curl -fsS -o /dev/null "$BASE/api/health" 2>/dev/null; then break; fi
  sleep 2
done

echo "== New-plugins acceptance: checks =="
TMP="$(mktemp -d)"

curl -sS -o "$TMP/login.json" -w "%{http_code}" -D "$TMP/login.headers" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d '{"login":"admin","password":"smoke-admin-2026"}' > "$TMP/login.code"
check "login as seeded admin" 200 "$(cat "$TMP/login.code")"
COOKIE=$(grep -i '^set-cookie:' "$TMP/login.headers" | head -1 | sed 's/^[^:]*: *//;s/;.*//' | tr -d '\r')
AUTH=(-H "Cookie: $COOKIE" -H 'Content-Type: application/json')

# --- inactive plugins ship nothing --------------------------------------
curl -sS -o "$TMP/inactive1.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/newsletter/stats" > "$TMP/inactive1.code"
check "inactive Newsletter answers 404" 404 "$(cat "$TMP/inactive1.code")"
check_contains "inactive Newsletter names plugin_inactive" "$TMP/inactive1.json" 'plugin_inactive'
curl -sS -o "$TMP/inactive2.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/forms" > "$TMP/inactive2.code"
check "inactive Forms answers 404" 404 "$(cat "$TMP/inactive2.code")"
curl -sS -o "$TMP/inactive3.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/events" > "$TMP/inactive3.code"
check "inactive Events answers 404" 404 "$(cat "$TMP/inactive3.code")"

# --- activate all three --------------------------------------------------
for slug in newsletter forms events; do
  curl -sS -o "$TMP/act-$slug.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/plugins/v3/$slug/activate" \
    -d '{"approved":true}' > "$TMP/act-$slug.code"
  check "activate $slug" 200 "$(cat "$TMP/act-$slug.code")"
  check_contains "$slug activation is active" "$TMP/act-$slug.json" '"status":"active"'
done

# --- generic mail provider (echo server) --------------------------------
curl -sS -o "$TMP/gen.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d "{\"provider\":\"generic\",\"apiUrl\":\"http://127.0.0.1:$ECHO_PORT/send\",\"fromName\":\"Faith and Love College\",\"fromEmail\":\"hello@faithandlove.example\"}" > "$TMP/gen.code"
check "PUT mail settings (generic provider)" 200 "$(cat "$TMP/gen.code")"

# --- Newsletter ----------------------------------------------------------
curl -sS -o "$TMP/list.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/newsletter/lists" \
  -d '{"name":"Weekly Letter","slug":"weekly-letter","description":"One letter a week."}' > "$TMP/list.code"
check "create newsletter list" 201 "$(cat "$TMP/list.code")"
LIST_ID="$(python3 -c "import json;print(json.load(open('$TMP/list.json'))['data']['id'])")"
echo "  (list id $LIST_ID)"

curl -sS -o "$TMP/sub.json" -w "%{http_code}" -H 'Content-Type: application/json' -X POST "$BASE/api/newsletter/subscribe" \
  -d "{\"listSlug\":\"weekly-letter\",\"email\":\"ada@example.com\",\"name\":\"Ada Okafor\"}" > "$TMP/sub.code"
check "subscribe (double opt-in)" 200 "$(cat "$TMP/sub.code")"
check_contains "subscribe needs confirmation" "$TMP/sub.json" '"needsConfirmation":true'
CONFIRM_TOKEN="$(d1_value "SELECT confirm_token FROM wl_newsletter_subscribers WHERE email = 'ada@example.com'")"
if [ -z "$CONFIRM_TOKEN" ]; then FAIL=$((FAIL + 1)); echo "  FAIL confirm token not in D1"; else PASS=$((PASS + 1)); echo "  ok  confirm token stored in D1"; fi
curl -sS -o "$TMP/subs.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/newsletter/lists/$LIST_ID/subscribers" > "$TMP/subs.code"
check_contains "subscriber is pending before confirm" "$TMP/subs.json" '"status":"pending"'

curl -sS -o "$TMP/confirm.html" -w "%{http_code}" "$BASE/newsletter/confirm?token=$CONFIRM_TOKEN" > "$TMP/confirm.code"
check "confirm via token (public page)" 200 "$(cat "$TMP/confirm.code")"
check_contains "confirm page says confirmed" "$TMP/confirm.html" 'subscription is confirmed'
check_contains "welcome mail reached the echo provider" "$ECHO_LOG" 'Welcome to Weekly Letter'
curl -sS -o "$TMP/subs2.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/newsletter/lists/$LIST_ID/subscribers" > "$TMP/subs2.code"
check_contains "subscriber is confirmed after confirm" "$TMP/subs2.json" '"status":"confirmed"'

curl -sS -o "$TMP/sub2.json" -w "%{http_code}" -H 'Content-Type: application/json' -X POST "$BASE/api/newsletter/subscribe" \
  -d '{"listSlug":"weekly-letter","email":"ada@example.com"}' > "$TMP/sub2.code"
check_contains "duplicate subscribe is honest" "$TMP/sub2.json" '"alreadySubscribed":true'

curl -sS -o "$TMP/camp.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/newsletter/campaigns" \
  -d "{\"listId\":$LIST_ID,\"subject\":\"First letter\",\"bodyText\":\"Welcome to the first Weekly Letter.\"}" > "$TMP/camp.code"
check "create campaign" 201 "$(cat "$TMP/camp.code")"
CAMP_ID="$(python3 -c "import json;print(json.load(open('$TMP/camp.json'))['data']['id'])")"
curl -sS -o "$TMP/send.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/newsletter/campaigns/$CAMP_ID/send" -d '{}' > "$TMP/send.code"
check "send campaign" 200 "$(cat "$TMP/send.code")"
check_contains "campaign sent to 1 recipient" "$TMP/send.json" '"recipients":1'
check_contains "campaign delivered via generic provider" "$TMP/send.json" '"delivered":1'
check_contains "echo server got the campaign" "$ECHO_LOG" 'First letter'

curl -sS -o "$TMP/pixel.gif" -w "%{http_code}" "$BASE/newsletter/track/open?c=$CAMP_ID" > "$TMP/pixel.code"
check "open pixel returns 200" 200 "$(cat "$TMP/pixel.code")"
PIXEL_SIZE="$(wc -c < "$TMP/pixel.gif" | tr -d ' ')"
if [ "$PIXEL_SIZE" = "43" ]; then PASS=$((PASS + 1)); echo "  ok  open pixel is a 43-byte GIF"; else FAIL=$((FAIL + 1)); echo "  FAIL open pixel size: expected 43, got $PIXEL_SIZE"; fi
curl -sS -o "$TMP/stats.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/newsletter/stats" > "$TMP/stats.code"
check_contains "stats count the aggregate open" "$TMP/stats.json" '"opens":1'
curl -sS -o "$TMP/subpage2.html" -w "%{http_code}" "$BASE/newsletter/subscribe" > "$TMP/subpage2.code"
check "public subscribe page renders" 200 "$(cat "$TMP/subpage2.code")"
SUB_SIZE="$(wc -c < "$TMP/subpage2.html" | tr -d ' ')"
if [ "$SUB_SIZE" -lt 300000 ]; then PASS=$((PASS + 1)); echo "  ok  public subscribe page $SUB_SIZE B < 300 KB"; else FAIL=$((FAIL + 1)); echo "  FAIL public subscribe page $SUB_SIZE B >= 300 KB"; fi

UNSUB_TOKEN="$(d1_value "SELECT unsubscribe_token FROM wl_newsletter_subscribers WHERE email = 'ada@example.com'")"
curl -sS -o "$TMP/unsub.html" -w "%{http_code}" "$BASE/newsletter/unsubscribe?token=$UNSUB_TOKEN" > "$TMP/unsub.code"
check "unsubscribe via token" 200 "$(cat "$TMP/unsub.code")"
check_contains "unsubscribe page confirms" "$TMP/unsub.html" 'You have been unsubscribed'

# --- Forms ---------------------------------------------------------------
curl -sS -o "$TMP/form.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/forms" \
  -d '{"name":"Contact us","slug":"contact","notificationEmail":"hello@faithandlove.example","status":"published","fields":[{"key":"name","label":"Full name","type":"text","required":true},{"key":"email","label":"Email address","type":"email","required":true},{"key":"message","label":"Message","type":"textarea","required":true}]}' > "$TMP/form.code"
check "create contact form (published)" 201 "$(cat "$TMP/form.code")"
FORM_ID="$(python3 -c "import json;print(json.load(open('$TMP/form.json'))['data']['id'])")"
echo "  (form id $FORM_ID)"

curl -sS -o "$TMP/formpage.html" -w "%{http_code}" "$BASE/forms/contact" > "$TMP/formpage.code"
check "public form page renders" 200 "$(cat "$TMP/formpage.code")"
check_contains "public form page shows the name field" "$TMP/formpage.html" 'Full name'
check_contains "public form page shows the anti-spam check" "$TMP/formpage.html" 'Anti-spam check'
FORM_SIZE="$(wc -c < "$TMP/formpage.html" | tr -d ' ')"
if [ "$FORM_SIZE" -lt 300000 ]; then PASS=$((PASS + 1)); echo "  ok  public form page $FORM_SIZE B < 300 KB"; else FAIL=$((FAIL + 1)); echo "  FAIL public form page $FORM_SIZE B >= 300 KB"; fi

CHAL="$(curl -sS "$BASE/api/forms/contact/challenge")"
NONCE="$(python3 -c "import json,sys;print(json.loads(sys.argv[1])['data']['nonce'])" "$CHAL")"
ANSWER="$(d1_value "SELECT answer FROM wl_forms_challenges WHERE nonce = '$NONCE'")"
curl -sS -o "$TMP/submit.json" -w "%{http_code}" -H 'Content-Type: application/json' -X POST "$BASE/api/forms/contact/submit" \
  -d "{\"data\":{\"name\":\"Ada Okafor\",\"email\":\"ada@example.com\",\"message\":\"Please call me back.\"},\"nonce\":\"$NONCE\",\"answer\":\"$ANSWER\",\"honeypot\":\"\"}" > "$TMP/submit.code"
check "submit the form (challenge ok)" 201 "$(cat "$TMP/submit.code")"
check_contains "submit returns an entry id" "$TMP/submit.json" '"submitted":true'
check_contains "submit delivered the notification mail" "$TMP/submit.json" '"mailDelivered":true'
check_contains "echo server got the form notification" "$ECHO_LOG" 'New Contact us submission'

curl -sS -o "$TMP/entries.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/forms/$FORM_ID/entries" > "$TMP/entries.code"
check "entries listed in the dashboard" 200 "$(cat "$TMP/entries.code")"
check_contains "entry data arrived" "$TMP/entries.json" 'Please call me back'
curl -sS -o "$TMP/entries.csv" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/forms/$FORM_ID/entries.csv" > "$TMP/csv.code"
check "entries export to CSV" 200 "$(cat "$TMP/csv.code")"
check_contains "CSV has the entry" "$TMP/entries.csv" 'Please call me back'
check_contains "CSV has the field header" "$TMP/entries.csv" 'Full name'

CHAL2="$(curl -sS "$BASE/api/forms/contact/challenge")"
NONCE2="$(python3 -c "import json,sys;print(json.loads(sys.argv[1])['data']['nonce'])" "$CHAL2")"
curl -sS -o "$TMP/badsubmit.json" -w "%{http_code}" -H 'Content-Type: application/json' -X POST "$BASE/api/forms/contact/submit" \
  -d "{\"data\":{\"name\":\"Bot\",\"email\":\"bot@example.com\",\"message\":\"spam\"},\"nonce\":\"$NONCE2\",\"answer\":\"999\",\"honeypot\":\"\"}" > "$TMP/badsubmit.code"
check "wrong challenge answer is refused" 400 "$(cat "$TMP/badsubmit.code")"
CHAL3="$(curl -sS "$BASE/api/forms/contact/challenge")"
NONCE3="$(python3 -c "import json,sys;print(json.loads(sys.argv[1])['data']['nonce'])" "$CHAL3")"
ANSWER3="$(d1_value "SELECT answer FROM wl_forms_challenges WHERE nonce = '$NONCE3'")"
curl -sS -o "$TMP/honey.json" -w "%{http_code}" -H 'Content-Type: application/json' -X POST "$BASE/api/forms/contact/submit" \
  -d "{\"data\":{\"name\":\"Bot\",\"email\":\"bot@example.com\",\"message\":\"spam\"},\"nonce\":\"$NONCE3\",\"answer\":\"$ANSWER3\",\"honeypot\":\"http://spam.example\"}" > "$TMP/honey.code"
check "filled honeypot is silently accepted" 200 "$(cat "$TMP/honey.code")"
ENTRIES_AFTER="$(d1_value "SELECT COUNT(*) FROM wl_forms_entries WHERE form_id = $FORM_ID")"
if [ "$ENTRIES_AFTER" = "1" ]; then PASS=$((PASS + 1)); echo "  ok  honeypot submission stored nothing (1 entry)"; else FAIL=$((FAIL + 1)); echo "  FAIL honeypot stored an entry (count $ENTRIES_AFTER)"; fi

# --- Events --------------------------------------------------------------
curl -sS -o "$TMP/event.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/events" \
  -d '{"title":"Christmas Carol Night","slug":"carol-night","venue":"Main Hall, Ado-Ekiti","startsAt":"2026-12-20T18:00:00.000Z","endsAt":"2026-12-20T21:00:00.000Z","capacity":2,"description":"An evening of carols.","status":"published"}' > "$TMP/event.code"
check "create event (published, capacity 2)" 201 "$(cat "$TMP/event.code")"
EVENT_ID="$(python3 -c "import json;print(json.load(open('$TMP/event.json'))['data']['id'])")"
echo "  (event id $EVENT_ID)"

curl -sS -o "$TMP/slot.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/events/$EVENT_ID/slots" \
  -d '{"startsAt":"2026-12-20T18:00:00.000Z","endsAt":"2026-12-20T19:00:00.000Z","capacity":1}' > "$TMP/slot.code"
check "create a calendar slot (capacity 1)" 201 "$(cat "$TMP/slot.code")"
SLOT_ID="$(python3 -c "import json;print(json.load(open('$TMP/slot.json'))['data']['id'])")"

curl -sS -o "$TMP/eventpage.html" -w "%{http_code}" "$BASE/events/carol-night" > "$TMP/eventpage.code"
check "public event page renders" 200 "$(cat "$TMP/eventpage.code")"
check_contains "public event page shows the venue" "$TMP/eventpage.html" 'Main Hall, Ado-Ekiti'
EVENT_SIZE="$(wc -c < "$TMP/eventpage.html" | tr -d ' ')"
if [ "$EVENT_SIZE" -lt 300000 ]; then PASS=$((PASS + 1)); echo "  ok  public event page $EVENT_SIZE B < 300 KB"; else FAIL=$((FAIL + 1)); echo "  FAIL public event page $EVENT_SIZE B >= 300 KB"; fi

curl -sS -o "$TMP/book1.json" -w "%{http_code}" -H 'Content-Type: application/json' -X POST "$BASE/api/events/carol-night/book" \
  -d "{\"name\":\"Ada Okafor\",\"email\":\"ada@example.com\",\"phone\":\"08030000000\",\"slotId\":$SLOT_ID}" > "$TMP/book1.code"
check "book the slot" 201 "$(cat "$TMP/book1.code")"
check_contains "booking returns a reference" "$TMP/book1.json" '"reference":"EVT-2026-'
check_contains "booking delivered the confirmation mail" "$TMP/book1.json" '"mailDelivered":true'
check_contains "echo server got the booking confirmation" "$ECHO_LOG" 'Your booking is confirmed'

curl -sS -o "$TMP/book2.json" -w "%{http_code}" -H 'Content-Type: application/json' -X POST "$BASE/api/events/carol-night/book" \
  -d "{\"name\":\"Bola Ade\",\"email\":\"bola@example.com\",\"slotId\":$SLOT_ID}" > "$TMP/book2.code"
check "second booking of a full slot is refused" 400 "$(cat "$TMP/book2.code")"
check_contains "full slot names the reason" "$TMP/book2.json" 'fully booked'

curl -sS -o "$TMP/book3.json" -w "%{http_code}" -H 'Content-Type: application/json' -X POST "$BASE/api/events/carol-night/book" \
  -d '{"name":"Bola Ade","email":"bola@example.com"}' > "$TMP/book3.code"
check "event-level booking works (no slot)" 201 "$(cat "$TMP/book3.code")"

curl -sS -o "$TMP/remind.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/events/$EVENT_ID/remind" -d '{}' > "$TMP/remind.code"
check "remind queues reminder mails" 200 "$(cat "$TMP/remind.code")"
check_contains "reminders queued for 2 bookings" "$TMP/remind.json" '"reminders":2'
check_contains "echo server got the reminders" "$ECHO_LOG" 'Reminder: Christmas Carol Night'

BOOKING_ID="$(python3 -c "import json;print(json.load(open('$TMP/book1.json'))['data']['bookingId'])")"
curl -sS -o "$TMP/cancel.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/events/bookings/$BOOKING_ID/cancel" -d '{}' > "$TMP/cancel.code"
check "cancel a booking" 200 "$(cat "$TMP/cancel.code")"
curl -sS -o "$TMP/book4.json" -w "%{http_code}" -H 'Content-Type: application/json' -X POST "$BASE/api/events/carol-night/book" \
  -d "{\"name\":\"Chidi Eze\",\"email\":\"chidi@example.com\",\"slotId\":$SLOT_ID}" > "$TMP/book4.code"
check "cancel frees the slot" 201 "$(cat "$TMP/book4.code")"

# --- budgets: admin JS ---------------------------------------------------
INDEX_JS="$(ls "$ROOT/admin/dist/admin/assets/index-"*.js | head -1)"
INDEX_GZIP="$(gzip -c "$INDEX_JS" | wc -c | tr -d ' ')"
if [ "$INDEX_GZIP" -lt 500000 ]; then PASS=$((PASS + 1)); echo "  ok  dashboard first-load JS $INDEX_GZIP B gzip < 500 KB"; else FAIL=$((FAIL + 1)); echo "  FAIL dashboard first-load JS $INDEX_GZIP B gzip >= 500 KB"; fi
NEWS_JS="$(ls "$ROOT/admin/dist/admin/assets/Newsletter-"*.js | head -1)"
check_contains "built JS ships the Newsletter page" "$NEWS_JS" 'Double opt-in'
FORMS_JS="$(ls "$ROOT/admin/dist/admin/assets/Forms-"*.js | head -1)"
check_contains "built JS ships the Forms page" "$FORMS_JS" 'Export CSV'
EVENTS_JS="$(ls "$ROOT/admin/dist/admin/assets/Events-"*.js | head -1)"
check_contains "built JS ships the Events page" "$EVENTS_JS" 'Bookings'

# --- deactivate: routes go back to 404 -----------------------------------
# NOTE (lib.rs:669): the worker falls back ANY 404 for a non-/api,
# non-/admin path to the CMS page renderer, so a deactivated plugin's
# PUBLIC page answers 200 with the theme's generic page — not the
# plugin's page. What "inactive ships nothing" means there is that no
# plugin content, form or list is rendered and no plugin table is
# read; the API routes (which never fall back) answer 404
# plugin_inactive. Both are asserted below.
for slug in newsletter forms events; do
  curl -sS -o "$TMP/deact-$slug.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/plugins/v3/$slug/deactivate" -d '{}' > "$TMP/deact-$slug.code"
  check "deactivate $slug" 200 "$(cat "$TMP/deact-$slug.code")"
done
curl -sS -o "$TMP/inactive4.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/newsletter/stats" > "$TMP/inactive4.code"
check "deactivated Newsletter answers 404 again" 404 "$(cat "$TMP/inactive4.code")"
# The worker caches anonymous public GETs with
# `Cache-Control: public, max-age=60, stale-while-revalidate=60`
# (wordless-render/src/cache.rs), so the pages fetched while the
# plugins were active can still be served stale for up to 120 s
# after deactivation. Wait past the whole window before asserting
# the deactivated pages ship nothing; the API routes above are never
# cached, which is why they 404 immediately.
echo "  (waiting 125 s for the 60 s cache + 60 s stale-while-revalidate window to pass…)"
sleep 125
curl -sS -o "$TMP/subpage.html" -w "%{http_code}" "$BASE/newsletter/subscribe" > "$TMP/subpage.code"
check_not_contains "deactivated subscribe page ships no list" "$TMP/subpage.html" 'Weekly Letter'
check_not_contains "deactivated subscribe page ships no subscribe form" "$TMP/subpage.html" 'listSlug'
curl -sS -o "$TMP/formpage-off.html" -w "%{http_code}" "$BASE/forms/contact" > "$TMP/formpage-off.code"
check_not_contains "deactivated form page ships no fields" "$TMP/formpage-off.html" 'Full name'
curl -sS -o "$TMP/eventpage-off.html" -w "%{http_code}" "$BASE/events/carol-night" > "$TMP/eventpage-off.code"
check_not_contains "deactivated event page ships no venue" "$TMP/eventpage-off.html" 'Main Hall, Ado-Ekiti'
curl -sS -o "$TMP/sub-off.json" -w "%{http_code}" -H 'Content-Type: application/json' -X POST "$BASE/api/newsletter/subscribe" \
  -d '{"listSlug":"weekly-letter","email":"nobody@example.com"}' > "$TMP/sub-off.code"
check "deactivated subscribe API answers 404" 404 "$(cat "$TMP/sub-off.code")"
curl -sS -o "$TMP/book-off.json" -w "%{http_code}" -H 'Content-Type: application/json' -X POST "$BASE/api/events/carol-night/book" \
  -d '{"name":"Nobody","email":"nobody@example.com"}' > "$TMP/book-off.code"
check "deactivated booking API answers 404" 404 "$(cat "$TMP/book-off.code")"

echo
echo "== New-plugins acceptance: $PASS passed, $FAIL failed =="
rm -rf "$TMP"
if [ "${1:-}" = "--keep" ]; then
  echo "Leaving wrangler dev (PID $DEV_PID) and echo server (PID $ECHO_PID) running"
  trap - EXIT
else
  cleanup
fi
[ "$FAIL" -eq 0 ]
