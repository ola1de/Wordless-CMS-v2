#!/usr/bin/env bash
# WORDLESS v3 P1 acceptance — runs the Rust worker under local wrangler dev
# against a local D1 (migrations applied, one seeded admin + one seeded
# media attachment) and exercises the P1 surface end to end over HTTP:
#   create draft with a v3 document (04-document-model.md)
#   autosave a second version, then re-read the post (the "close the
#     tab mid-draft, reload, lose nothing" check — server side)
#   revisions list shows the autosave revision
#   PUT /api/posts/:id/featured-image set / read-back / clear / bad id
#   publish, then GET /?p=<id> renders the v3 document as HTML
#   GET /admin/ serves the built admin SPA (Writer Studio + shell)
#   build-level mobile checks: bottom nav, six-tool ribbon, bottom
#     sheet and the 640px breakpoint exist in the built CSS
#
# What this script CANNOT do (no live browser in this VM — stated
# plainly in docs/v3/P1-COMPLETION.md): click through Writer Studio
# in a real browser, type in a contentEditable, or test the
# localStorage draft backup / phone rendering on a real phone. The
# mobile checks here are the built CSS breakpoints + the shell markup
# the admin serves; a real-phone pass is still an open P2 item.
#
# Usage: ./scripts/acceptance-p1.sh [--keep]   (--keep leaves wrangler dev running)
# Local-dev admin: login "admin", password "smoke-admin-2026" (same
# fixed local-only seed as scripts/smoke-p1.sh; never a real password).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

WRANGLER="$HOME/workspace/wordless/wordless-cms/node_modules/.bin/wrangler"
PORT="${ACCEPT_PORT:-8797}"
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

check_contains() { # check_contains <name> <file> <substring>
  if grep -qF "$3" "$2"; then
    PASS=$((PASS + 1)); echo "  ok  $1"
  else
    FAIL=$((FAIL + 1)); echo "  FAIL $1: '$3' not found in $2"
  fi
}

echo "== P1 acceptance: applying migrations (local D1) =="
"$WRANGLER" d1 migrations apply DB --local >/dev/null

echo "== P1 acceptance: seeding admin + one attachment =="
SEED_SQL="$(mktemp)"
node > "$SEED_SQL" <<'NODE'
const { pbkdf2Sync, randomBytes } = require('node:crypto');
const salt = randomBytes(16);
const h = pbkdf2Sync('smoke-admin-2026', salt, 100000, 32, 'sha256');
const stored = 'pbkdf2$100000$' + salt.toString('base64url') + '$' + h.toString('base64url');
const esc = (s) => "'" + s.replace(/'/g, "''") + "'";
const now = new Date().toISOString().replace('T', ' ').replace(/\.\d+Z$/, '');
console.log('INSERT OR IGNORE INTO wp_users (user_login, user_pass, user_nicename, user_email, user_url, user_registered, display_name) VALUES (' + esc('admin') + ', ' + esc(stored) + ', ' + esc('admin') + ', ' + esc('admin@example.com') + ', ' + esc('') + ', ' + esc(now) + ', ' + esc('admin') + ');');
// The local D1 is shared scratch: an earlier run (e.g. the parity
// corpus seed, admin / parity-admin-2026) may already own the admin
// row, in which case INSERT OR IGNORE does nothing and the login
// below would 401. Reset the password deterministically so this
// script always knows the local admin password. Other local users
// (ed, carol) are untouched.
console.log("UPDATE wp_users SET user_pass = " + esc(stored) + " WHERE user_login = 'admin';");
console.log('INSERT OR IGNORE INTO wp_usermeta (user_id, meta_key, meta_value) VALUES ((SELECT ID FROM wp_users WHERE user_login = ' + esc('admin') + '), ' + esc('wp_capabilities') + ', ' + esc('{"administrator":true}') + ');');
// One media attachment the featured-image endpoint can point at.
// (The file itself is not uploaded — the endpoint validates the id is
// an attachment row; rendering the image needs a real upload.)
console.log("INSERT OR IGNORE INTO wp_posts (ID, post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt, post_status, post_name, post_type, post_mime_type) VALUES (9001, 1, '" + now + "', '" + now + "', '', 'P1 test image', '', 'inherit', 'p1-test-image', 'attachment', 'image/jpeg');");
console.log("INSERT OR IGNORE INTO wp_postmeta (post_id, meta_key, meta_value) VALUES (9001, '_wp_attached_file', '2026/12/p1-test-image.jpg');");
NODE
"$WRANGLER" d1 execute DB --local --file "$SEED_SQL" >/dev/null
rm -f "$SEED_SQL"

echo "== P1 acceptance: starting wrangler dev on :$PORT =="
"$WRANGLER" dev --port "$PORT" --local > /tmp/wordless-p1-acceptance-wrangler.log 2>&1 &
DEV_PID=$!
cleanup() { kill "$DEV_PID" 2>/dev/null || true; }
trap cleanup EXIT

for i in $(seq 1 150); do
  if curl -fsS -o /dev/null "$BASE/api/health" 2>/dev/null; then break; fi
  sleep 2
done

echo "== P1 acceptance: checks =="
TMP="$(mktemp -d)"

curl -sS -o "$TMP/login.json" -w "%{http_code}" -D "$TMP/login.headers" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d '{"login":"admin","password":"smoke-admin-2026"}' > "$TMP/login.code"
check "login as seeded admin" 200 "$(cat "$TMP/login.code")"
COOKIE="$(grep -i '^set-cookie:' "$TMP/login.headers" | head -1 | sed 's/^[^:]*: *//; s/;.*//' | tr -d '\r')"
AUTH=(-H "Cookie: $COOKIE" -H 'Content-Type: application/json')

# --- v3 document, draft 1 --------------------------------------------
cat > "$TMP/doc1.json" <<'JSON'
{"version":3,"blocks":[
 {"id":"b1","type":"heading","attrs":{"level":1},"content":"P1 acceptance post"},
 {"id":"b2","type":"paragraph","attrs":{},"content":"First *bold* draft with a [link](https://example.com)."},
 {"id":"b3","type":"paragraph","attrs":{},"content":""}
]}
JSON
DOC1="$(cat "$TMP/doc1.json")"
python3 - "$TMP/doc1.json" > "$TMP/create.json" <<'PY'
import json, sys
doc = open(sys.argv[1]).read()
print(json.dumps({"title": "P1 acceptance post", "slug": "p1-acceptance-post",
                  "content": doc, "status": "draft", "type": "post"}))
PY
curl -sS -o "$TMP/post.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/posts" -d @"$TMP/create.json" > "$TMP/post.code"
check "create draft with v3 document" 201 "$(cat "$TMP/post.code")"
POST_ID="$(python3 -c "import json;print(json.load(open('$TMP/post.json'))['data']['id'])")"
echo "  (post id $POST_ID)"

# --- autosave, draft 2 (the mid-draft edit) ---------------------------
cat > "$TMP/doc2.json" <<'JSON'
{"version":3,"blocks":[
 {"id":"b1","type":"heading","attrs":{"level":1},"content":"P1 acceptance post"},
 {"id":"b2","type":"paragraph","attrs":{},"content":"First *bold* draft with a [link](https://example.com)."},
 {"id":"b3","type":"paragraph","attrs":{},"content":"Second paragraph added after autosave."}
]}
JSON
python3 - "$TMP/doc2.json" > "$TMP/autosave.json" <<'PY'
import json, sys
print(json.dumps({"title": "P1 acceptance post", "content": open(sys.argv[1]).read()}))
PY
curl -sS -o "$TMP/autosave.out.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/posts/$POST_ID/autosave" -d @"$TMP/autosave.json" > "$TMP/autosave.code"
check "autosave second version" 200 "$(cat "$TMP/autosave.code")"

# "Close the tab, reload": the post row still holds the last SAVED
# version (autosaves never overwrite the post — WordPress semantics),
# but the autosave revision holds the newer draft, flagged
# isAutosave, and that is what Writer Studio loads on open.
curl -sS -o "$TMP/reread.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/posts/$POST_ID" > "$TMP/reread.code"
check "re-read post after autosave" 200 "$(cat "$TMP/reread.code")"
check_contains "saved post still holds the first draft" "$TMP/reread.json" 'First *bold* draft'
if grep -q 'Second paragraph added after autosave.' "$TMP/reread.json"; then
  FAIL=$((FAIL + 1)); echo "  FAIL autosave must not overwrite the saved post row"
else
  PASS=$((PASS + 1)); echo "  ok  autosave did not overwrite the saved post row"
fi

curl -sS -o "$TMP/revs.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/posts/$POST_ID/revisions" > "$TMP/revs.code"
check "list revisions" 200 "$(cat "$TMP/revs.code")"
check_contains "revisions include the autosave" "$TMP/revs.json" 'autosave'
check_contains "autosave revision is flagged isAutosave" "$TMP/revs.json" '"isAutosave":true'
check_contains "autosave revision holds the newer draft" "$TMP/revs.json" 'Second paragraph added after autosave.'
AUTOSAVE_ID="$(python3 -c "
import json
revs = json.load(open('$TMP/revs.json'))['data']
a = [r for r in revs if r.get('isAutosave')]
print(a[0]['id'] if a else '')")"
curl -sS -o "$TMP/autosave-rev.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/revisions/$AUTOSAVE_ID" > "$TMP/autosave-rev.code"
check "read the autosave revision directly" 200 "$(cat "$TMP/autosave-rev.code")"
check_contains "autosave revision content is the newer draft" "$TMP/autosave-rev.json" 'Second paragraph added after autosave.'

# --- featured image (P1 endpoint) --------------------------------------
curl -sS -o "$TMP/feat.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/posts/$POST_ID/featured-image" -d '{"featuredImageId":9001}' > "$TMP/feat.code"
check "PUT featured-image (set)" 200 "$(cat "$TMP/feat.code")"
check_contains "featured image attached on write" "$TMP/feat.json" '"featuredImageId":9001'
curl -sS -o "$TMP/feat2.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/posts/$POST_ID" > "$TMP/feat2.code"
check_contains "featured image read back" "$TMP/feat2.json" '"featuredImageId":9001'
curl -sS -o "$TMP/featbad.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/posts/$POST_ID/featured-image" -d '{"featuredImageId":999999}' > "$TMP/featbad.code"
check "PUT featured-image (bad id rejected)" 400 "$(cat "$TMP/featbad.code")"
curl -sS -o "$TMP/featclear.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/posts/$POST_ID/featured-image" -d '{"featuredImageId":null}' > "$TMP/featclear.code"
check "PUT featured-image (clear)" 200 "$(cat "$TMP/featclear.code")"
curl -sS -o "$TMP/feat3.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/posts/$POST_ID" > "$TMP/feat3.code"
if grep -q '"featuredImageId"' "$TMP/feat3.json"; then
  FAIL=$((FAIL + 1)); echo "  FAIL featured image cleared from read-back: featuredImageId still present"
else
  PASS=$((PASS + 1)); echo "  ok  featured image cleared from read-back"
fi

# --- publish + public render -------------------------------------------
curl -sS -o "$TMP/pub.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/posts/$POST_ID" -d '{"status":"publish"}' > "$TMP/pub.code"
check "publish post" 200 "$(cat "$TMP/pub.code")"
curl -sS -o "$TMP/public.html" -w "%{http_code}" "$BASE/?p=$POST_ID" > "$TMP/public.code"
check "public post page" 200 "$(cat "$TMP/public.code")"
check_contains "public page renders v3 heading" "$TMP/public.html" 'P1 acceptance post'
check_contains "public page renders v3 bold" "$TMP/public.html" '<strong>bold</strong>'
check_contains "public page renders v3 link" "$TMP/public.html" 'href="https://example.com"'
# The public page shows the last SAVED version: the autosaved
# paragraph must NOT leak onto the public site before a save.
if grep -q 'Second paragraph added after autosave.' "$TMP/public.html"; then
  FAIL=$((FAIL + 1)); echo "  FAIL public page must not show unsaved autosave text"
else
  PASS=$((PASS + 1)); echo "  ok  public page does not show unsaved autosave text"
fi

# --- admin SPA + mobile-width build checks ------------------------------
curl -sS -o "$TMP/admin.html" -w "%{http_code}" "$BASE/admin/" > "$TMP/admin.code"
check "GET /admin/ serves the built admin" 200 "$(cat "$TMP/admin.code")"
CSS="$(ls "$ROOT/admin/dist/admin/assets/"*.css | head -1)"
JS="$(ls "$ROOT/admin/dist/admin/assets/"*.js | head -1)"
check_contains "built CSS has the bottom nav" "$CSS" '.bottom-nav'
check_contains "built CSS has the six-tool mobile ribbon" "$CSS" '.ribbon-mobile'
check_contains "built CSS has the settings bottom sheet" "$CSS" '.sheet'
check_contains "built CSS has the 640px mobile breakpoint" "$CSS" 'max-width:640px'
check_contains "built CSS has the placeholder rule" "$CSS" 'data-placeholder'
check_contains "built CSS has the writer canvas" "$CSS" '.writer-canvas'
check_contains "built JS ships Writer Studio" "$JS" 'writer-topbar'
check_contains "built JS restores the server autosave on open" "$JS" 'Restored the autosave from'

echo
echo "== P1 acceptance: $PASS passed, $FAIL failed =="
rm -rf "$TMP"
if [ "${1:-}" = "--keep" ]; then
  echo "Leaving wrangler dev running (PID $DEV_PID) on :$PORT"
  trap - EXIT
else
  cleanup
fi
[ "$FAIL" -eq 0 ]
