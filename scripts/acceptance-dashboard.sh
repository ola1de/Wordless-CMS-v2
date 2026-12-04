#!/usr/bin/env bash
# WORDLESS v3 Advanced Dashboard acceptance (Package B) — runs the Rust
# worker under local wrangler dev against a local D1 (migrations
# applied, one seeded admin + one editor created through the API) and
# exercises the dashboard contract (docs/v3/08-dashboard-contract.md)
# over HTTP, plus the build weight and the unit tests:
#   fresh site: posts/drafts/comments/activity totals are 0 (real empty
#     states, never fake numbers); Market and Edu are inactive, so the
#     orders and school endpoints refuse (the widgets must not appear)
#   theme round-trip per user: PUT /api/users/:id/profile {theme} then
#     GET the profile — admin midnight stays midnight while the
#     editor's forest is separate (per user, not per site)
#   editor login: sees posts (content) but not orders (no
#     manage_options + Market inactive) — the live half of the
#     per-role dashboard check
#   global-search source endpoints: posts search works; products and
#     courses refuse while their plugins are inactive (the fan-out
#     must tolerate that); users list works for the admin
#   built admin JS ships the dashboard widgets, the empty-state copy,
#     the customise controls and the global-search placeholder
#   dashboard first load (index.html + entry CSS + entry JS, gzip)
#     stays under the 500 KB budget
#   admin vitest suite passes (incl. dashboard.test.ts: role defaults,
#     layout persistence round-trip, urgency sort, quick actions)
#
# What this script CANNOT do (stated plainly in
# docs/v3/DASHBOARD-COMPLETION.md): drive a real browser, so
# rearrange → reload → layout persists and the theme switch in the UI
# are covered by dashboard.test.ts (in-memory storage round-trip) plus
# the theme API round-trip here — a real-browser pass is still an open
# manual check. It also cannot log in as a teacher or shop manager:
# those roles do not exist server-side yet (Role::from_str accepts
# only the five v2 roles), so the teacher/shop-manager defaults are
# unit-tested only (contract §7.2). The script prints that as a NOTE,
# it does not fake it.
#
# GATE: the live half needs the worker to compile. Several builders
# edit this codebase concurrently; the worker-independent checks
# (vitest, admin build + weight, built-JS strings) run first, then
# `cargo check -p wordless-worker --lib` gates the wrangler-dev half.
# If the gate fails, the script prints the exact errors and exits
# non-zero with the completed checks reported — the live checks are
# BLOCKED on the other builders' half-landed edits, not skipped
# silently. Do not "fix" their work from this script.
#
# Usage: ./scripts/acceptance-dashboard.sh [--keep]
# Local-dev admin: login "admin", password "smoke-admin-2026" (same
# fixed local-only seed as scripts/acceptance-p1.sh and
# scripts/acceptance-mail.sh; never a real password). Editor:
# "edward", password "smoke-editor-2026", created through POST
# /api/users by the admin.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

WRANGLER="$HOME/workspace/wordless/wordless-cms/node_modules/.bin/wrangler"
PORT="${ACCEPT_PORT:-8798}"
BASE="http://127.0.0.1:$PORT"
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

check_not_200() { # check_not_200 <name> <actual-status>
  if [ "$2" != "200" ]; then
    PASS=$((PASS + 1)); echo "  ok  $1 (HTTP $2, refused as expected)"
  else
    FAIL=$((FAIL + 1)); echo "  FAIL $1: expected a refusal, got 200"
  fi
}

check_contains() { # check_contains <name> <file> <substring>
  if grep -qF "$3" "$2"; then
    PASS=$((PASS + 1)); echo "  ok  $1"
  else
    FAIL=$((FAIL + 1)); echo "  FAIL $1: '$3' not found in $2"
  fi
}

echo "== Dashboard acceptance: admin unit tests (vitest) =="
(cd admin && npm test > /tmp/wordless-dashboard-vitest.log 2>&1)
VITEST_LINE="$(grep -E "Tests  " /tmp/wordless-dashboard-vitest.log | tail -1)"
echo "  $VITEST_LINE"
if grep -qE "Tests +[0-9]+ passed" /tmp/wordless-dashboard-vitest.log && ! grep -qE "failed" /tmp/wordless-dashboard-vitest.log; then
  PASS=$((PASS + 1)); echo "  ok  vitest suite green"
else
  FAIL=$((FAIL + 1)); echo "  FAIL vitest suite (see /tmp/wordless-dashboard-vitest.log)"
fi
check_contains "dashboard role-default tests ran" /tmp/wordless-dashboard-vitest.log "dashboard.test.ts"

echo "== Dashboard acceptance: build admin + weigh the first load =="
bash scripts/build-admin.sh > /tmp/wordless-dashboard-build.log 2>&1
ENTRY_JS="$(ls "$ROOT/admin/dist/admin/assets/index-"*.js)"
ENTRY_CSS="$(ls "$ROOT/admin/dist/admin/assets/index-"*.css)"
GZIP_TOTAL=$(( $(gzip -c "$ROOT/admin/dist/admin/index.html" | wc -c) + $(gzip -c "$ENTRY_JS" | wc -c) + $(gzip -c "$ENTRY_CSS" | wc -c) ))
echo "  first load gzip: index.html $(gzip -c "$ROOT/admin/dist/admin/index.html" | wc -c) B + JS $(gzip -c "$ENTRY_JS" | wc -c) B + CSS $(gzip -c "$ENTRY_CSS" | wc -c) B = $GZIP_TOTAL B (budget 500000 B)"
if [ "$GZIP_TOTAL" -lt 500000 ]; then
  PASS=$((PASS + 1)); echo "  ok  dashboard first load < 500 KB gzip"
else
  FAIL=$((FAIL + 1)); echo "  FAIL dashboard first load over budget: $GZIP_TOTAL B"
fi
for s in "Content queue" "What needs attention" "No drafts yet" "Customise dashboard" "Enrolments & exams" "Mail queue" "Quick actions" "Reset to role default"; do
  check_contains "built JS ships '$s'" "$ENTRY_JS" "$s"
done
check_contains "built JS ships the global-search placeholder" "$ENTRY_JS" "Search posts, pages, products, courses, users"

echo "== Dashboard acceptance: worker compile gate (live checks need it) =="
if ! cargo check -p wordless-worker --lib > /tmp/wordless-dashboard-cargo-check.log 2>&1; then
  echo "BLOCKED: the worker does not compile right now (another builder's half-landed edits)."
  echo "Exact errors:"
  grep -E "^error" /tmp/wordless-dashboard-cargo-check.log | head -20
  echo "Full log: /tmp/wordless-dashboard-cargo-check.log"
  echo "Live checks below did NOT run. The checks above ($PASS passed, $FAIL failed) are real and complete on their own."
  echo "Re-run this script once the worker compiles again."
  exit 1
fi
echo "  ok  worker compiles"

echo "== Dashboard acceptance: applying migrations (local D1) =="
"$WRANGLER" d1 migrations apply DB --local >/dev/null

echo "== Dashboard acceptance: seeding admin =="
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
"$WRANGLER" d1 execute DB --local --file "$SEED_SQL" >/dev/null
rm -f "$SEED_SQL"

echo "== Dashboard acceptance: starting wrangler dev on :$PORT =="
"$WRANGLER" dev --port "$PORT" --local > /tmp/wordless-dashboard-acceptance-wrangler.log 2>&1 &
DEV_PID=$!
cleanup() { kill "$DEV_PID" 2>/dev/null || true; }
trap cleanup EXIT

for i in $(seq 1 150); do
  if curl -fsS -o /dev/null "$BASE/api/health" 2>/dev/null; then break; fi
  sleep 2
done

echo "== Dashboard acceptance: checks =="
TMP="$(mktemp -d)"

curl -sS -o "$TMP/login.json" -w "%{http_code}" -D "$TMP/login.headers" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d '{"login":"admin","password":"smoke-admin-2026"}' > "$TMP/login.code"
check "login as seeded admin" 200 "$(cat "$TMP/login.code")"
COOKIE="$(grep -i '^set-cookie:' "$TMP/login.headers" | head -1 | sed 's/^[^:]*: *//; s/;.*//' | tr -d '\r')"
AUTH=(-H "Cookie: $COOKIE" -H 'Content-Type: application/json')
ADMIN_ID="$(python3 -c "import json;print(json.load(open('$TMP/login.json'))['data']['user']['id'])")"

# --- fresh site: real zeros, never fake numbers -------------------------
curl -sS -o "$TMP/posts.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/posts?per_page=1" > "$TMP/posts.code"
check "GET /api/posts (fresh site)" 200 "$(cat "$TMP/posts.code")"
check_contains "fresh site has 0 posts" "$TMP/posts.json" '"total":0'
curl -sS -o "$TMP/drafts.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/posts?status=draft&per_page=1" > "$TMP/drafts.code"
check_contains "fresh site has 0 drafts" "$TMP/drafts.json" '"total":0'
curl -sS -o "$TMP/comments.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/comments?status=pending&per_page=1" > "$TMP/comments.code"
check "GET /api/comments?status=pending" 200 "$(cat "$TMP/comments.code")"
check_contains "fresh site has 0 pending comments" "$TMP/comments.json" '"total":0'
curl -sS -o "$TMP/activity.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/activity?per_page=8" > "$TMP/activity.code"
check "GET /api/activity" 200 "$(cat "$TMP/activity.code")"
check_contains "fresh site has 0 activity entries" "$TMP/activity.json" '"total":0'
curl -sS -o "$TMP/health.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/site-health" > "$TMP/health.code"
check "GET /api/site-health" 200 "$(cat "$TMP/health.code")"
curl -sS -o "$TMP/approvals.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/ai/approvals?status=pending" > "$TMP/approvals.code"
check "GET /api/ai/approvals?status=pending" 200 "$(cat "$TMP/approvals.code")"
check_contains "fresh site has 0 AI approvals" "$TMP/approvals.json" '"total":0'
curl -sS -o "$TMP/mailq.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/queue?status=queued&page=1&per_page=50" > "$TMP/mailq.code"
check "GET /api/mail/queue?status=queued" 200 "$(cat "$TMP/mailq.code")"
check_contains "fresh site has 0 queued mail" "$TMP/mailq.json" '"total":0'

# --- plugin gates: Market and Edu inactive on a fresh site --------------
curl -sS -o "$TMP/plugins.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/plugins/v3" > "$TMP/plugins.code"
check "GET /api/plugins/v3" 200 "$(cat "$TMP/plugins.code")"
check_contains "Market plugin listed" "$TMP/plugins.json" '"slug":"market"'
check_contains "Edu plugin listed" "$TMP/plugins.json" '"slug":"edu"'
curl -sS -o /dev/null -w "%{http_code}" "${AUTH[@]}" "$BASE/api/commerce/orders?per_page=1" > "$TMP/orders.code"
check_not_200 "orders refuse while Market is inactive" "$(cat "$TMP/orders.code")"
curl -sS -o /dev/null -w "%{http_code}" "${AUTH[@]}" "$BASE/api/school/courses?page=1&per_page=20" > "$TMP/courses.code"
check_not_200 "courses refuse while Edu is inactive" "$(cat "$TMP/courses.code")"

# --- theme round-trip per user (not per site) ---------------------------
curl -sS -o "$TMP/theme1.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/users/$ADMIN_ID/profile" -d '{"theme":"midnight"}' > "$TMP/theme1.code"
check "PUT admin theme midnight" 200 "$(cat "$TMP/theme1.code")"
curl -sS -o "$TMP/theme1get.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/users/$ADMIN_ID" > "$TMP/theme1get.code"
check "GET admin profile" 200 "$(cat "$TMP/theme1get.code")"
check_contains "admin theme persists as midnight" "$TMP/theme1get.json" '"theme":"midnight"'
# Editor, created through the API: a different user, a different theme.
curl -sS -o "$TMP/editor.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/users" \
  -d '{"login":"edward","email":"edward@example.com","password":"smoke-editor-2026","role":"editor"}' > "$TMP/editor.code"
check "create editor user via API" 201 "$(cat "$TMP/editor.code")"
EDITOR_ID="$(python3 -c "import json;print(json.load(open('$TMP/editor.json'))['data']['id'])")"
curl -sS -o "$TMP/edlogin.json" -w "%{http_code}" -D "$TMP/edlogin.headers" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d '{"login":"edward","password":"smoke-editor-2026"}' > "$TMP/edlogin.code"
check "login as editor" 200 "$(cat "$TMP/edlogin.code")"
EDCOOKIE="$(grep -i '^set-cookie:' "$TMP/edlogin.headers" | head -1 | sed 's/^[^:]*: *//; s/;.*//' | tr -d '\r')"
EDAUTH=(-H "Cookie: $EDCOOKIE" -H 'Content-Type: application/json')
curl -sS -o "$TMP/theme2.json" -w "%{http_code}" "${EDAUTH[@]}" -X PUT "$BASE/api/users/$EDITOR_ID/profile" -d '{"theme":"forest"}' > "$TMP/theme2.code"
check "PUT editor theme forest" 200 "$(cat "$TMP/theme2.code")"
curl -sS -o "$TMP/theme2get.json" -w "%{http_code}" "${EDAUTH[@]}" "$BASE/api/users/$EDITOR_ID" > "$TMP/theme2get.code"
check_contains "editor theme persists as forest" "$TMP/theme2get.json" '"theme":"forest"'
curl -sS -o "$TMP/theme1again.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/users/$ADMIN_ID" > "$TMP/theme1again.code"
check_contains "admin theme still midnight (per user, not per site)" "$TMP/theme1again.json" '"theme":"midnight"'
# Restore the admin default so the next run starts clean.
curl -sS -o "$TMP/theme3.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/users/$ADMIN_ID/profile" -d '{"theme":"teal"}' > "$TMP/theme3.code"
check "restore admin theme to teal" 200 "$(cat "$TMP/theme3.code")"

# --- editor sees content, not the shop (live half of §7) ----------------
curl -sS -o /dev/null -w "%{http_code}" "${EDAUTH[@]}" "$BASE/api/posts?per_page=1" > "$TMP/edposts.code"
check "editor can read posts" 200 "$(cat "$TMP/edposts.code")"
curl -sS -o /dev/null -w "%{http_code}" "${EDAUTH[@]}" "$BASE/api/commerce/orders?per_page=1" > "$TMP/edorders.code"
check_not_200 "editor cannot read orders" "$(cat "$TMP/edorders.code")"

# --- global-search source endpoints --------------------------------------
curl -sS -o "$TMP/search.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/posts?type=post&search=hello&per_page=5" > "$TMP/search.code"
check "posts search endpoint" 200 "$(cat "$TMP/search.code")"
curl -sS -o /dev/null -w "%{http_code}" "${AUTH[@]}" "$BASE/api/users?page=1&per_page=20" > "$TMP/users.code"
check "users list endpoint (admin)" 200 "$(cat "$TMP/users.code")"
curl -sS -o /dev/null -w "%{http_code}" "${AUTH[@]}" "$BASE/api/commerce/products?status=all&page=1" > "$TMP/products.code"
check_not_200 "products refuse while Market is inactive (fan-out must tolerate)" "$(cat "$TMP/products.code")"

# --- admin SPA ships the dashboard ---------------------------------------
curl -sS -o "$TMP/admin.html" -w "%{http_code}" "$BASE/admin/" > "$TMP/admin.code"
check "GET /admin/ serves the built admin" 200 "$(cat "$TMP/admin.code")"

echo
echo "NOTE: no live login as a teacher or shop manager is possible yet —"
echo "those roles do not exist server-side (Role::from_str accepts only the"
echo "five v2 roles). Their defaults are covered by dashboard.test.ts."
echo "NOTE: rearrange-reload persistence and the theme switch in the UI are"
echo "covered by dashboard.test.ts (storage round-trip) + the theme API"
echo "round-trip above; a real-browser pass is still an open manual check."
echo
echo "== Dashboard acceptance: $PASS passed, $FAIL failed =="
rm -rf "$TMP"
if [ "${1:-}" = "--keep" ]; then
  echo "Leaving wrangler dev (PID $DEV_PID) running"
  trap - EXIT
else
  cleanup
fi
[ "$FAIL" -eq 0 ]
