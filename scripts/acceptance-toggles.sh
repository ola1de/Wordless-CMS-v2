#!/usr/bin/env bash
# WORDLESS v3 Advanced Toggles acceptance (Package B, docs/v3/06-toggles-contract.md)
# — runs the Rust worker under local wrangler dev against a local D1
# (migrations applied, one seeded admin, one seeded order, one analytics
# config) plus the SEO Worker (shared local D1) and exercises every
# toggle effect end to end over HTTP:
#   Market off -> /shop + /api/commerce/orders answer 404 plugin_inactive
#     within one request, the order row is still in D1, Market on brings it back
#   maintenance on -> visitors get the 503 maintenance page, admins can still
#     sign in and use /admin/; coming-soon on -> the coming-soon page
#   every toggle change appears in GET /api/activity with user + time
#   comment_notifications is disabled + reason while Mail is Test Mode,
#     flips on only after a real provider is configured
#   Mail off -> mail is queued with the "switched off" reason, no HTTP call
#     reaches the provider, the retry sweep skips it; Mail on -> it delivers
#   AI off -> /api/ai/* answers 403 ai_disabled; public API off -> anonymous
#     /api/* answers 403 public_api_disabled while signed-in calls still work
#   search indexing off -> X-Robots-Tag: noindex on pages, robots.txt
#     disallow-all, sitemaps 404 search_indexing_disabled
#   comments off -> POST comment 403 comments_disabled; on -> 201
#   registration stores + shows its "no sign-up page yet" note
#   analytics off -> no analytics snippet on the home page
#   network default vs site override vs reset
#   the built admin ships the Toggles page (Settings > Toggles)
#
# What this script CANNOT do (no live browser — stated plainly in
# docs/v3/TOGGLES-COMPLETION.md): click the switches in Settings >
# Toggles, or watch the admin nav hide a plugin in a real browser.
# The HTTP checks above prove the same effects the screen drives
# (same PUT /api/toggles/:id the screen calls); the screen itself is
# proved by tsc + the admin build + the shipped-JS checks at the end.
#
# Usage: ./scripts/acceptance-toggles.sh [--keep]
# Local-dev admin: login "admin", password "smoke-admin-2026" (same
# fixed local-only seed as scripts/acceptance-mail.sh; never a real
# password). The echo server's key is "acceptance-test-key" (fake).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

# Local acceptance only: skip the wasm-opt -Oz pass (deploy size
# gate, not an acceptance concern). Without this the build step
# grinds for many minutes under contention and the waits below
# expire before the server ever listens.
export WORDLESS_NO_WASM_OPT=1
WRANGLER="$HOME/workspace/wordless/wordless-cms/node_modules/.bin/wrangler"
# Ports + state dir are deliberately NOT the defaults (8798/8812/8898):
# other builders are running wrangler dev against the shared local D1
# on 8797/8798 right now, and the shared D1 file locks (SQLITE_BUSY)
# under them. This run is fully isolated via --persist-to.
PORT="${ACCEPT_PORT:-9123}"
BASE="http://127.0.0.1:$PORT"
SEO_PORT="${SEO_PORT:-9124}"
ECHO_PORT="${ECHO_PORT:-9125}"
STATE_DIR="$ROOT/.wrangler/state-toggles"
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

toggle() { # toggle <id> <true|false> <site|network> <true|false-confirm> [out-file]
  local id="$1" enabled="$2" scope="$3" confirm="$4" out="${5:-$TMP/toggle.json}"
  curl -sS -o "$out" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/toggles/$id" \
    -d "{\"enabled\":$enabled,\"scope\":\"$scope\",\"confirm\":$confirm}" > "$out.code"
}

echo "== Toggles acceptance: applying migrations (local D1) =="
"$WRANGLER" d1 migrations apply DB --local --persist-to "$STATE_DIR" >/dev/null

echo "== Toggles acceptance: seeding admin + order + analytics config =="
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
// One order so "Market off keeps its data" is checkable in D1.
console.log("INSERT OR IGNORE INTO wl_orders (id, customer_name, customer_email, total_minor, currency, status, created_at, updated_at) VALUES ('ORD-ACCEPT-1', 'Ada Okafor', 'ada@example.com', 2500000, 'NGN', 'pending', '" + now + "', '" + now + "');");
// Reset run state so runs are independent: a previous run leaves
// the mail provider configured and toggles flipped, which made the
// dependency checks pass vacuously. Site 1 stores toggles in
// wp_options; wl_mail is the mail settings option (mock = Test Mode).
console.log("DELETE FROM wp_options WHERE option_name LIKE 'wl_toggle%';");
console.log("DELETE FROM wl_site_options WHERE option_name LIKE 'wl_toggle%';");
console.log("DELETE FROM wp_options WHERE option_name = 'wl_mail';");
// An analytics config so the snippet is present while the switch is on.
console.log("INSERT OR IGNORE INTO wp_options (option_name, option_value, autoload) VALUES ('wl_integration_analytics', '{\"provider\":\"ga4\",\"measurementId\":\"G-TOGGLES123\"}', 'yes');");
NODE
"$WRANGLER" d1 execute DB --local --persist-to "$STATE_DIR" --file "$SEED_SQL" >/dev/null
rm -f "$SEED_SQL"

echo "== Toggles acceptance: starting local echo provider on :$ECHO_PORT =="
ECHO_LOG="$(mktemp)"
# Same tiny echo provider as scripts/acceptance-mail.sh, written here so
# this script is self-contained (nothing in /tmp survives a restart).
cat > /tmp/wordless-toggles-echo.py <<'PY'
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
python3 /tmp/wordless-toggles-echo.py "$ECHO_LOG" "$ECHO_PORT" > /tmp/wordless-toggles-echo.out 2>&1 &
ECHO_PID=$!

echo "== Toggles acceptance: starting SEO worker on :$SEO_PORT =="
(cd "$ROOT/crates/wordless-seo-worker" && exec "$WRANGLER" dev --port "$SEO_PORT" --local --persist-to "$STATE_DIR" > /tmp/wordless-toggles-seo.log 2>&1 &)
SEO_PID=$!
for i in $(seq 1 400); do
  if curl -fsS -o /dev/null "http://127.0.0.1:$SEO_PORT/__seo/health" 2>/dev/null; then break; fi
  sleep 2
done
if ! curl -fsS -o /dev/null "http://127.0.0.1:$SEO_PORT/__seo/health" 2>/dev/null; then
  echo "  FAIL SEO worker never answered on :$SEO_PORT — check /tmp/wordless-toggles-seo.log (another agent may hold the port)"
  exit 1
fi

echo "== Toggles acceptance: starting wrangler dev on :$PORT =="
"$WRANGLER" dev --port "$PORT" --local --persist-to "$STATE_DIR" \
  --var "WORDLESS_SEO_URL:http://127.0.0.1:$SEO_PORT" \
  --var MAIL_API_KEY:acceptance-test-key > /tmp/wordless-toggles-acceptance-wrangler.log 2>&1 &
DEV_PID=$!
cleanup() { kill "$DEV_PID" "$SEO_PID" "$ECHO_PID" 2>/dev/null || true; }
trap cleanup EXIT

for i in $(seq 1 400); do
  if curl -fsS -o /dev/null "$BASE/api/health" 2>/dev/null; then break; fi
  sleep 2
done
if ! curl -fsS -o /dev/null "$BASE/api/health" 2>/dev/null; then
  echo "  FAIL main worker never answered on :$PORT — check /tmp/wordless-toggles-acceptance-wrangler.log"
  exit 1
fi

echo "== Toggles acceptance: checks =="
TMP="$(mktemp -d)"

curl -sS -o "$TMP/login.json" -w "%{http_code}" -D "$TMP/login.headers" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d '{"login":"admin","password":"smoke-admin-2026"}' > "$TMP/login.code"
check "login as seeded admin" 200 "$(cat "$TMP/login.code")"
COOKIE="$(grep -i '^set-cookie:' "$TMP/login.headers" | head -1 | sed 's/^[^:]*: *//; s/;.*//' | tr -d '\r')"
AUTH=(-H "Cookie: $COOKIE" -H 'Content-Type: application/json')

# --- the list: all 18 switches, grouped, with defaults -----------------
curl -sS -o "$TMP/list.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/toggles" > "$TMP/list.code"
check "GET /api/toggles" 200 "$(cat "$TMP/list.code")"
COUNT="$(python3 -c "import json;print(len(json.load(open('$TMP/list.json'))['data']['toggles']))")"
if [ "$COUNT" = "18" ]; then PASS=$((PASS + 1)); echo "  ok  toggles list has 18 switches ($COUNT)"; else FAIL=$((FAIL + 1)); echo "  FAIL toggles list has 18 switches: got $COUNT"; fi
for id in maintenance coming_soon comments_posts comments_pages comment_notifications registration search_indexing plugin_market plugin_edu plugin_socio plugin_seo plugin_writer mail analytics ai public_api login_social_buttons login_back_link; do
  check_contains "toggle $id listed" "$TMP/list.json" "\"id\":\"$id\""
done
check_contains "maintenance listed with its name" "$TMP/list.json" '"name":"Maintenance mode"'
check_contains "maintenance defaults off" "$TMP/list.json" '"defaultValue":false'
check_contains "writer toggle is locked" "$TMP/list.json" 'cannot be switched off'

# --- Market: on -> shop works; off -> 404 within one request, data kept --
toggle plugin_market true site true "$TMP/market-on.json"
check "PUT plugin_market on (confirm)" 200 "$(cat "$TMP/market-on.json.code")"
check_contains "plugin_market on" "$TMP/market-on.json" '"enabled":true'
curl -sS -o "$TMP/shop-on.html" -w "%{http_code}" "$BASE/shop" > "$TMP/shop-on.code"
check "GET /shop while Market on" 200 "$(cat "$TMP/shop-on.code")"
curl -sS -o "$TMP/orders-on.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/commerce/orders" > "$TMP/orders-on.code"
check "GET /api/commerce/orders while Market on" 200 "$(cat "$TMP/orders-on.code")"
check_contains "seeded order listed while Market on" "$TMP/orders-on.json" 'ORD-ACCEPT-1'
curl -sS -o "$TMP/plugins-on.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/plugins/v3" > "$TMP/plugins-on.code"
check_contains "plugins v3 list shows Market active" "$TMP/plugins-on.json" '"slug":"market"'
toggle plugin_market false site true "$TMP/market-off.json"
check "PUT plugin_market off (confirm)" 200 "$(cat "$TMP/market-off.json.code")"
check_contains "plugin_market off" "$TMP/market-off.json" '"enabled":false'
curl -sS -o "$TMP/shop-off.html" -w "%{http_code}" "$BASE/shop" > "$TMP/shop-off.code"
check "GET /shop while Market off" 404 "$(cat "$TMP/shop-off.code")"
check_contains "shop 404 renders the not-found page" "$TMP/shop-off.html" '<title>Not found — Wordless</title>'
curl -sS -o "$TMP/orders-off.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/commerce/orders" > "$TMP/orders-off.code"
check "GET /api/commerce/orders while Market off" 404 "$(cat "$TMP/orders-off.code")"
check_contains "orders 404 names plugin_inactive" "$TMP/orders-off.json" 'plugin_inactive'
curl -sS -o "$TMP/plugins-off.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/plugins/v3" > "$TMP/plugins-off.code"
check_not_contains "plugins v3 list no longer shows Market active" "$TMP/plugins-off.json" '"slug":"market","status":"active"'
ORDER_COUNT="?"
for _try in 1 2 3; do
  ORDER_COUNT="$("$WRANGLER" d1 execute DB --local --persist-to "$STATE_DIR" --command "SELECT COUNT(*) AS n FROM wl_orders WHERE id = 'ORD-ACCEPT-1';" 2>"$TMP/d1-count.err" | sed -n '/^\[/,$p' | python3 -c "import json,sys
try:
    d=json.load(sys.stdin)
    rows=d[0]['results'] if isinstance(d,list) else d.get('results',[])
    print(rows[0]['n'] if rows else '?')
except Exception:
    print('?')" 2>/dev/null || echo "?")"
  [ "$ORDER_COUNT" = "1" ] && break
  sleep 5
done
if [ "$ORDER_COUNT" != "1" ]; then echo "  (d1 count error: $(tail -2 "$TMP/d1-count.err" | tr '\n' ' '))"; fi
if [ "$ORDER_COUNT" = "1" ]; then PASS=$((PASS + 1)); echo "  ok  order row still in D1 while Market off ($ORDER_COUNT)"; else FAIL=$((FAIL + 1)); echo "  FAIL order row still in D1 while Market off: got $ORDER_COUNT"; fi
toggle plugin_market true site true "$TMP/market-back.json"
check "PUT plugin_market back on" 200 "$(cat "$TMP/market-back.json.code")"
curl -sS -o "$TMP/shop-back.html" -w "%{http_code}" "$BASE/shop" > "$TMP/shop-back.code"
check "GET /shop after Market back on" 200 "$(cat "$TMP/shop-back.code")"
curl -sS -o "$TMP/orders-back.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/commerce/orders" > "$TMP/orders-back.code"
check_contains "seeded order back after Market on" "$TMP/orders-back.json" 'ORD-ACCEPT-1'
toggle plugin_market false site true "$TMP/market-final.json"
check "PUT plugin_market off again (restore default)" 200 "$(cat "$TMP/market-final.json.code")"

# --- maintenance: visitors 503, admins still sign in --------------------
toggle maintenance true site true "$TMP/maint-on.json"
check "PUT maintenance on (confirm)" 200 "$(cat "$TMP/maint-on.json.code")"
curl -sS -o "$TMP/home-maint.html" -w "%{http_code}" "$BASE/" > "$TMP/home-maint.code"
check "anonymous GET / while maintenance on" 503 "$(cat "$TMP/home-maint.code")"
check_contains "maintenance page says back soon" "$TMP/home-maint.html" 'We will be back soon'
curl -sS -o "$TMP/health-maint.json" -w "%{http_code}" "$BASE/api/health" > "$TMP/health-maint.code"
check "GET /api/health still works under maintenance" 200 "$(cat "$TMP/health-maint.code")"
curl -sS -o "$TMP/login2.json" -w "%{http_code}" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d '{"login":"admin","password":"smoke-admin-2026"}' > "$TMP/login2.code"
check "admin can still sign in under maintenance" 200 "$(cat "$TMP/login2.code")"
curl -sS -o "$TMP/admin-maint.html" -w "%{http_code}" "${AUTH[@]}" "$BASE/admin/" > "$TMP/admin-maint.code"
check "GET /admin/ still serves under maintenance" 200 "$(cat "$TMP/admin-maint.code")"
toggle maintenance false site true "$TMP/maint-off.json"
check "PUT maintenance off (confirm)" 200 "$(cat "$TMP/maint-off.json.code")"
curl -sS -o "$TMP/home-after.html" -w "%{http_code}" "$BASE/?toggles=after-maint" > "$TMP/home-after.code"
check "anonymous GET / after maintenance off" 200 "$(cat "$TMP/home-after.code")"

# --- coming soon ---------------------------------------------------------
toggle coming_soon true site false "$TMP/soon-on.json"
check "PUT coming_soon on" 200 "$(cat "$TMP/soon-on.json.code")"
curl -sS -o "$TMP/home-soon.html" -w "%{http_code}" "$BASE/" > "$TMP/home-soon.code"
check "anonymous GET / while coming-soon on" 503 "$(cat "$TMP/home-soon.code")"
check_contains "coming-soon page" "$TMP/home-soon.html" 'Coming soon'
toggle coming_soon false site false "$TMP/soon-off.json"
check "PUT coming_soon off" 200 "$(cat "$TMP/soon-off.json.code")"

# --- dependency: comment_notifications needs Mail configured ------------
curl -sS -o "$TMP/list2.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/toggles" > "$TMP/list2.code"
check_contains "comment_notifications unavailable in Test Mode" "$TMP/list2.json" 'Needs Mail configured'
toggle comment_notifications true site false "$TMP/notif-fail.json"
check "PUT comment_notifications on with unmet dependency" 409 "$(cat "$TMP/notif-fail.json.code")"
check_contains "dependency failure names the code" "$TMP/notif-fail.json" 'toggle_dependency_unmet'
curl -sS -o "$TMP/gen.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/mail/settings" \
  -d "{\"provider\":\"generic\",\"apiUrl\":\"http://127.0.0.1:$ECHO_PORT/send\",\"fromName\":\"Wordless\",\"fromEmail\":\"hello@example.com\"}" > "$TMP/gen.code"
check "configure generic mail provider" 200 "$(cat "$TMP/gen.code")"
curl -sS -o "$TMP/list3.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/toggles" > "$TMP/list3.code"
check_not_contains "comment_notifications available after Mail configured" "$TMP/list3.json" 'Needs Mail configured'
toggle comment_notifications true site false "$TMP/notif-on.json"
check "PUT comment_notifications on after Mail configured" 200 "$(cat "$TMP/notif-on.json.code")"
toggle comment_notifications false site false "$TMP/notif-off.json"
check "PUT comment_notifications off again" 200 "$(cat "$TMP/notif-off.json.code")"

# --- Mail off: queued with the reason, nothing sent, sweep skips --------
toggle mail false site false "$TMP/mail-off.json"
check "PUT mail off" 200 "$(cat "$TMP/mail-off.json.code")"
curl -sS -o "$TMP/send-off.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/mail/send" \
  -d '{"template":"edu.admission-letter","plugin":"edu","to":"ada@example.com","data":{"student_name":"Ada Okafor","class_name":"JSS 1A","session":"2026/2027","admission_number":"FLC/2026/0999","deadline":"12 December 2026"}}' > "$TMP/send-off.code"
check "POST /api/mail/send while Mail off" 200 "$(cat "$TMP/send-off.code")"
check_contains "mail-off send is queued, not delivered" "$TMP/send-off.json" '"queued":true'
check_contains "mail-off send names the reason" "$TMP/send-off.json" 'switched off'
if grep -q 'FLC/2026/0999' "$ECHO_LOG"; then
  FAIL=$((FAIL + 1)); echo "  FAIL mail-off send must not reach the echo provider"
else
  PASS=$((PASS + 1)); echo "  ok  mail-off send did not reach the echo provider"
fi
curl -sS -o "$TMP/retry-off.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/mail/retry-due" -d '{}' > "$TMP/retry-off.code"
check "POST /api/mail/retry-due while Mail off" 200 "$(cat "$TMP/retry-off.code")"
check_contains "retry sweep skips the queued mail while off" "$TMP/retry-off.json" '"stillQueued":1'
if grep -q 'FLC/2026/0999' "$ECHO_LOG"; then
  FAIL=$((FAIL + 1)); echo "  FAIL retry sweep must not deliver while Mail off"
else
  PASS=$((PASS + 1)); echo "  ok  retry sweep did not deliver while Mail off"
fi
toggle mail true site false "$TMP/mail-on.json"
check "PUT mail back on" 200 "$(cat "$TMP/mail-on.json.code")"
curl -sS -o "$TMP/retry-on.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/mail/retry-due" -d '{}' > "$TMP/retry-on.code"
check "POST /api/mail/retry-due after Mail on" 200 "$(cat "$TMP/retry-on.code")"
check_contains "retry sweep delivers after Mail on" "$TMP/retry-on.json" '"sent":1'
check_contains "echo server got the queued admission" "$ECHO_LOG" 'FLC/2026/0999'

# --- AI off: every /api/ai/* route refuses -------------------------------
toggle ai false site false "$TMP/ai-off.json"
check "PUT ai off" 200 "$(cat "$TMP/ai-off.json.code")"
curl -sS -o "$TMP/ai-off.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/ai/providers" > "$TMP/ai-off.code"
check "GET /api/ai/providers while AI off" 403 "$(cat "$TMP/ai-off.code")"
check_contains "AI refusal names ai_disabled" "$TMP/ai-off.json" 'ai_disabled'
toggle ai true site false "$TMP/ai-on.json"
check "PUT ai back on" 200 "$(cat "$TMP/ai-on.json.code")"
curl -sS -o "$TMP/ai-on.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/ai/providers" > "$TMP/ai-on.code"
check "GET /api/ai/providers after AI on" 200 "$(cat "$TMP/ai-on.code")"

# --- public API off: anonymous refused, signed-in still works -----------
toggle public_api false site false "$TMP/api-off.json"
check "PUT public_api off" 200 "$(cat "$TMP/api-off.json.code")"
curl -sS -o "$TMP/posts-anon-off.json" -w "%{http_code}" "$BASE/api/posts" > "$TMP/posts-anon-off.code"
check "anonymous GET /api/posts while public API off" 403 "$(cat "$TMP/posts-anon-off.code")"
check_contains "public API refusal names public_api_disabled" "$TMP/posts-anon-off.json" 'public_api_disabled'
curl -sS -o "$TMP/posts-admin-off.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/posts" > "$TMP/posts-admin-off.code"
check "signed-in GET /api/posts while public API off" 200 "$(cat "$TMP/posts-admin-off.code")"
toggle public_api true site false "$TMP/api-on.json"
check "PUT public_api back on" 200 "$(cat "$TMP/api-on.json.code")"

# --- search indexing off: robots, sitemap, X-Robots-Tag ------------------
toggle search_indexing false site false "$TMP/seo-off.json"
check "PUT search_indexing off" 200 "$(cat "$TMP/seo-off.json.code")"
curl -sS -o "$TMP/home-seo.html" -w "%{http_code}" -D "$TMP/home-seo.headers" "$BASE/?toggles=seo-off" > "$TMP/home-seo.code"
check "GET / while indexing off" 200 "$(cat "$TMP/home-seo.code")"
check_contains "X-Robots-Tag noindex while indexing off" "$TMP/home-seo.headers" 'noindex'
curl -sS -o "$TMP/robots-off.txt" -w "%{http_code}" "$BASE/robots.txt" > "$TMP/robots-off.code"
check "GET /robots.txt while indexing off" 200 "$(cat "$TMP/robots-off.code")"
check_contains "robots.txt is disallow-all while indexing off" "$TMP/robots-off.txt" 'Disallow: /'
curl -sS -o "$TMP/sitemap-off.xml" -w "%{http_code}" "$BASE/sitemap.xml" > "$TMP/sitemap-off.code"
check "GET /sitemap.xml while indexing off" 404 "$(cat "$TMP/sitemap-off.code")"
check_contains "sitemap 404 renders the not-found page" "$TMP/sitemap-off.xml" '<title>Not found — Wordless</title>'
curl -sS -o "$TMP/sitemap-direct.xml" -w "%{http_code}" "http://127.0.0.1:$SEO_PORT/sitemap.xml" > "$TMP/sitemap-direct.code"
check "GET /sitemap.xml direct from the SEO worker while indexing off" 404 "$(cat "$TMP/sitemap-direct.code")"
check_contains "SEO worker sitemap 404 names search_indexing_disabled" "$TMP/sitemap-direct.xml" 'search_indexing_disabled'
toggle search_indexing true site false "$TMP/seo-on.json"
check "PUT search_indexing back on" 200 "$(cat "$TMP/seo-on.json.code")"
curl -sS -o "$TMP/robots-on.txt" -w "%{http_code}" "$BASE/robots.txt?toggles=robots-on" > "$TMP/robots-on.code"
check_not_contains "robots.txt no longer disallow-all after indexing on" "$TMP/robots-on.txt" 'Disallow: /'

# --- comments: off -> 403, on -> 201 --------------------------------------
python3 > "$TMP/post.json" <<'PY'
import json
print(json.dumps({"title": "Toggles acceptance post", "slug": "toggles-acceptance-post",
                  "content": "Hello.", "status": "publish", "type": "post"}))
PY
curl -sS -o "$TMP/post.out.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/posts" -d @"$TMP/post.json" > "$TMP/post.code"
check "create published post" 201 "$(cat "$TMP/post.code")"
toggle comments_posts false site false "$TMP/comments-off.json"
check "PUT comments_posts off" 200 "$(cat "$TMP/comments-off.json.code")"
curl -sS -o "$TMP/comment-off.json" -w "%{http_code}" -X POST "$BASE/api/posts/toggles-acceptance-post/comments" \
  -H 'Content-Type: application/json' -d '{"author":"Ada","author_email":"ada@example.com","content":"Great post!"}' > "$TMP/comment-off.code"
check "POST comment while comments off" 403 "$(cat "$TMP/comment-off.code")"
check_contains "comment refusal names comments_disabled" "$TMP/comment-off.json" 'comments_disabled'
toggle comments_posts true site false "$TMP/comments-on.json"
check "PUT comments_posts back on" 200 "$(cat "$TMP/comments-on.json.code")"
curl -sS -o "$TMP/comment-on.json" -w "%{http_code}" -X POST "$BASE/api/posts/toggles-acceptance-post/comments" \
  -H 'Content-Type: application/json' -d '{"author":"Ada","author_email":"ada@example.com","content":"Great post!"}' > "$TMP/comment-on.code"
check "POST comment after comments on" 201 "$(cat "$TMP/comment-on.code")"

# --- registration: stores + shows its effect note -----------------------
toggle registration true network false "$TMP/reg-net.json"
check "PUT registration on (network scope)" 200 "$(cat "$TMP/reg-net.json.code")"
check_contains "registration network write shows source network" "$TMP/reg-net.json" '"source":"network"'
check_contains "registration shows its effect note" "$TMP/reg-net.json" 'No public sign-up page exists yet'
toggle registration false site false "$TMP/reg-site.json"
check "PUT registration off (site override)" 200 "$(cat "$TMP/reg-site.json.code")"
check_contains "registration site override shows source site" "$TMP/reg-site.json" '"source":"site"'
curl -sS -o "$TMP/reg-reset.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/toggles/registration/reset" -d '{}' > "$TMP/reg-reset.code"
check "POST /api/toggles/registration/reset" 200 "$(cat "$TMP/reg-reset.code")"
check_contains "reset returns to the network default" "$TMP/reg-reset.json" '"source":"network"'
check_contains "reset restores the network value (on)" "$TMP/reg-reset.json" '"enabled":true'
toggle registration false network false "$TMP/reg-restore.json"
check "PUT registration off (network, restore default)" 200 "$(cat "$TMP/reg-restore.json.code")"

# --- analytics: snippet present while on, gone while off -----------------
curl -sS -o "$TMP/home-analytics-on.html" -w "%{http_code}" "$BASE/?toggles=analytics-on" > "$TMP/home-analytics-on.code"
check_contains "analytics snippet present while on" "$TMP/home-analytics-on.html" 'G-TOGGLES123'
toggle analytics false site false "$TMP/analytics-off.json"
check "PUT analytics off" 200 "$(cat "$TMP/analytics-off.json.code")"
curl -sS -o "$TMP/home-analytics-off.html" -w "%{http_code}" "$BASE/?toggles=analytics-off" > "$TMP/home-analytics-off.code"
check_not_contains "analytics snippet gone while off" "$TMP/home-analytics-off.html" 'G-TOGGLES123'
toggle analytics true site false "$TMP/analytics-on.json"
check "PUT analytics back on" 200 "$(cat "$TMP/analytics-on.json.code")"

# --- audit: every change recorded with user + time ------------------------
curl -sS -o "$TMP/activity.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/activity?per_page=100" > "$TMP/activity.code"
check "GET /api/activity" 200 "$(cat "$TMP/activity.code")"
check_contains "audit log records toggle changes" "$TMP/activity.json" 'toggle.change'
check_contains "audit log names the maintenance change" "$TMP/activity.json" 'Maintenance mode'
check_contains "audit log names the Market change" "$TMP/activity.json" 'Market'
check_contains "audit log carries the admin user id" "$TMP/activity.json" '"actorId":1'

# --- admin SPA ships the Toggles page --------------------------------------
curl -sS -o "$TMP/admin.html" -w "%{http_code}" "$BASE/admin/" > "$TMP/admin.code"
check "GET /admin/ serves the built admin" 200 "$(cat "$TMP/admin.code")"
SETTINGS_JS="$(ls "$ROOT/admin/dist/admin/assets/"Settings-*.js 2>/dev/null | head -1)"
if [ -n "$SETTINGS_JS" ]; then
  check_contains "built Settings chunk ships the Toggles screen" "$SETTINGS_JS" 'Set for this site'
  check_contains "built Settings chunk ships the confirm copy" "$SETTINGS_JS" 'Switch off'
else
  FAIL=$((FAIL + 1)); echo "  FAIL built Settings chunk not found in admin/dist"
fi

echo
echo "== Toggles acceptance: $PASS passed, $FAIL failed =="
if [ "${1:-}" = "--keep" ]; then
  echo "Response files kept in $TMP"
  echo "Leaving wrangler dev (PID $DEV_PID), SEO worker (PID $SEO_PID) and echo server (PID $ECHO_PID) running"
  trap - EXIT
else
  rm -rf "$TMP"
  cleanup
fi
[ "$FAIL" -eq 0 ]
