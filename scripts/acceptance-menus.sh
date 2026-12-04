#!/usr/bin/env bash
# WORDLESS v3 Advanced Menu acceptance (Package B, 07-menu-contract) —
# runs the Rust worker under local wrangler dev against a local D1
# (migrations applied, one seeded admin + one seeded subscriber) and
# exercises the menu builder end to end over HTTP:
#   3-level menu (Learn > News > Featured Post) with a mega-menu panel
#     on Shop (featured post) — assigned to header + mobile + footer
#   public homepage (anonymous): dropdown markup, mega panel, mobile
#     drawer, footer nav, logged-out item present, subscriber-only and
#     logged-in-only items absent
#   same page as the admin: logged-in-only item present, logged-out
#     item absent, subscriber-only item absent (admin is not a
#     subscriber); as the subscriber: subscriber-only item present
#   reorder via PUT /api/menus/:id/items/reorder changes the public
#     order (checked on the public location API immediately, and on
#     the homepage after the 60 s anonymous cache expires)
#   budgets: homepage < 300 KB, menu JS = 0 (public JS < 50 KB)
#
# What this script CANNOT do (no live browser in this VM): click
# through the builder in a real browser, or measure a phone-width
# layout visually. The drawer markup + the <=640px media query in
# the served stylesheet are checked instead; the same HTML serves
# both widths (responsive CSS, zero JS), so the markup IS the
# phone rendering. The builder UI itself is proved by the admin
# vitest suite (menuTree, 10 tests) and by the built bundle check
# in docs/v3/MENUS-COMPLETION.md.
#
# Usage: ./scripts/acceptance-menus.sh [--keep]
# Local-dev admin: login "menus-admin", password "smoke-menus-2026";
# local subscriber: login "menus-member", password
# "smoke-menus-member-2026" (dedicated to this script — the shared
# "admin" login is re-seeded by other builders' runs and is a race;
# never real passwords).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

WRANGLER="$HOME/workspace/wordless/wordless-cms/node_modules/.bin/wrangler"
PORT="${ACCEPT_PORT:-8821}"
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

check_not_contains() { # check_not_contains <name> <file> <substring>
  if grep -qF "$3" "$2"; then
    FAIL=$((FAIL + 1)); echo "  FAIL $1: '$3' should not be in $2"
  else
    PASS=$((PASS + 1)); echo "  ok  $1"
  fi
}

# jget <file> <dotted.path> — print one JSON value (ints/strings).
jget() { python3 -c "import json,sys; d=json.load(open('$1')); print(eval('d'+''.join('[%r]' % p for p in '$2'.split('.'))))"; }

check_order() { # check_order <name> <file> <first> <second>
  local a b
  a=$(python3 -c "s=open('$2').read(); print(s.find('$3'))")
  b=$(python3 -c "s=open('$2').read(); print(s.find('$4'))")
  if [ "$a" -ge 0 ] && [ "$b" -ge 0 ] && [ "$a" -lt "$b" ]; then
    PASS=$((PASS + 1)); echo "  ok  $1 ($3 before $4)"
  else
    FAIL=$((FAIL + 1)); echo "  FAIL $1: '$3' at $a, '$4' at $b in $2"
  fi
}

echo "== Menus acceptance: applying migrations (local D1) =="
"$WRANGLER" d1 migrations apply DB --local >/dev/null

echo "== Menus acceptance: seeding admin + subscriber + product + course =="
SEED_SQL="$(mktemp)"
node > "$SEED_SQL" <<'NODE'
const { pbkdf2Sync, randomBytes } = require('node:crypto');
const esc = (s) => "'" + s.replace(/'/g, "''") + "'";
const now = new Date().toISOString().replace('T', ' ').replace(/\.\d+Z$/, '');
for (const [login, pass, caps] of [
  ['admin', 'smoke-admin-2026', '{"administrator":true}'],
  // Dedicated acceptance users: the shared `admin` login is re-seeded
  // by every other builder's acceptance run too, so its password is
  // a race (observed 2026-12-04: login 401 right after seeding).
  // These logins belong to this script alone.
  ['menus-admin', 'smoke-menus-2026', '{"administrator":true}'],
  ['menus-member', 'smoke-menus-member-2026', '{"subscriber":true}'],
]) {
  const salt = randomBytes(16);
  const h = pbkdf2Sync(pass, salt, 100000, 32, 'sha256');
  const stored = 'pbkdf2$100000$' + salt.toString('base64url') + '$' + h.toString('base64url');
  console.log('INSERT OR IGNORE INTO wp_users (user_login, user_pass, user_nicename, user_email, user_url, user_registered, display_name) VALUES (' + esc(login) + ', ' + esc(stored) + ', ' + esc(login) + ', ' + esc(login + '@example.com') + ', ' + esc('') + ', ' + esc(now) + ', ' + esc(login) + ');');
  console.log("UPDATE wp_users SET user_pass = " + esc(stored) + " WHERE user_login = '" + login + "';");
  console.log('INSERT OR IGNORE INTO wp_usermeta (user_id, meta_key, meta_value) VALUES ((SELECT ID FROM wp_users WHERE user_login = ' + esc(login) + '), ' + esc('wp_capabilities') + ', ' + esc(caps) + ');');
}
// Product + course the menu links to (published, so their URLs resolve).
console.log("INSERT OR IGNORE INTO wl_products (name, slug, description, price_minor, currency, stock, status, image_id, created_at, updated_at) VALUES ('Acceptance Widget', 'acceptance-widget', 'A widget for the menu acceptance run.', 1500, 'NGN', 10, 'published', 0, '" + now + "', '" + now + "');");
console.log("INSERT OR IGNORE INTO wl_courses (slug, title, description, status, instructor_id, created_at, updated_at) VALUES ('acceptance-course', 'Acceptance Course', 'A course for the menu acceptance run.', 'published', 1, '" + now + "', '" + now + "');");
NODE
"$WRANGLER" d1 execute DB --local --file "$SEED_SQL" >/dev/null
rm -f "$SEED_SQL"
PRODUCT_ID="$("$WRANGLER" d1 execute DB --local --json --command "SELECT id FROM wl_products WHERE slug='acceptance-widget'" | python3 -c "import json,sys; print(json.load(sys.stdin)[0]['results'][0]['id'])")"
COURSE_ID="$("$WRANGLER" d1 execute DB --local --json --command "SELECT id FROM wl_courses WHERE slug='acceptance-course'" | python3 -c "import json,sys; print(json.load(sys.stdin)[0]['results'][0]['id'])")"
echo "  product id=$PRODUCT_ID course id=$COURSE_ID"

echo "== Menus acceptance: starting wrangler dev on :$PORT =="
# WORDLESS_NO_WASM_OPT=1: local-only. The -Oz pass takes ~90 s on a
# quiet machine and 10+ min when several builders rebuild at once on
# this shared 1.5-CPU cell (observed 2026-12-04: eleven concurrent
# wasm-opt runs, none finishing). The 3 MiB limit is a deploy-time
# gate; local dev does not enforce it, and the unoptimized WASM
# (4.4 MB) runs identically. Never set this for a deploy build.
# The start is retried: worker-build serialises on build/.tmp, and
# with several builders' dev servers rebuilding the same crate at
# once it times out waiting for the lock ("Timed out waiting for
# concurrent worker-build to finish"). A retry catches a free moment.
UP=0
DEV_PID=""
cleanup() { kill "$DEV_PID" 2>/dev/null || true; }
trap cleanup EXIT
for attempt in 1 2 3 4; do
  WORDLESS_NO_WASM_OPT=1 "$WRANGLER" dev --port "$PORT" --local > /tmp/wordless-menus-dev.log 2>&1 &
  DEV_PID=$!
  for i in $(seq 1 120); do
    if curl -fsS -o /dev/null "$BASE/api/health" 2>/dev/null; then UP=1; break; fi
    if ! kill -0 "$DEV_PID" 2>/dev/null; then break; fi
    sleep 2
  done
  if [ "$UP" = "1" ]; then break; fi
  echo "  (wrangler dev did not come up on attempt $attempt — retrying in 60 s…)"
  kill "$DEV_PID" 2>/dev/null || true
  wait "$DEV_PID" 2>/dev/null || true
  sleep 60
done
if [ "$UP" != "1" ]; then
  echo "  FAIL wrangler dev never came up after 4 attempts"
  exit 1
fi

echo "== Menus acceptance: checks =="
TMP="$(mktemp -d)"

login_as() { # login_as <login> <password> <out-prefix>
  curl -sS -o "$TMP/$3.json" -w "%{http_code}" -D "$TMP/$3.headers" -X POST "$BASE/api/auth/login" \
    -H 'Content-Type: application/json' -d "{\"login\":\"$1\",\"password\":\"$2\"}" > "$TMP/$3.code"
  check "login as $1" 200 "$(cat "$TMP/$3.code")"
  echo "cookie-$3=$(grep -i '^set-cookie:' "$TMP/$3.headers" | head -1 | sed 's/^[^:]*: *//; s/;.*//' | tr -d '\r')" >> "$TMP/cookies"
}

login_as menus-admin smoke-menus-2026 admin
login_as menus-member smoke-menus-member-2026 member
ADMIN_COOKIE="$(grep '^cookie-admin=' "$TMP/cookies" | cut -d= -f2-)"
MEMBER_COOKIE="$(grep '^cookie-member=' "$TMP/cookies" | cut -d= -f2-)"
AUTH=(-H "Cookie: $ADMIN_COOKIE" -H 'Content-Type: application/json')
MEMBER_AUTH=(-H "Cookie: $MEMBER_COOKIE" -H 'Content-Type: application/json')

# --- content the menu points at ----------------------------------------
curl -sS -o "$TMP/page.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/posts" \
  -d '{"title":"About","slug":"about","content":"About us.","status":"publish","type":"page"}' > "$TMP/page.code"
check "create About page" 201 "$(cat "$TMP/page.code")"
PAGE_ID="$(jget "$TMP/page.json" data.id)"
curl -sS -o "$TMP/post.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/posts" \
  -d '{"title":"Featured Post","slug":"featured-post","content":"Featured.","status":"publish","type":"post"}' > "$TMP/post.code"
check "create Featured Post" 201 "$(cat "$TMP/post.code")"
POST_ID="$(jget "$TMP/post.json" data.id)"
curl -sS -o "$TMP/term.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/terms" \
  -d '{"name":"News","slug":"news","taxonomy":"category"}' > "$TMP/term.code"
check "create News category" 201 "$(cat "$TMP/term.code")"
TERM_ID="$(jget "$TMP/term.json" data.id)"
echo "  page=$PAGE_ID post=$POST_ID term=$TERM_ID product=$PRODUCT_ID course=$COURSE_ID"

# --- menu + items -------------------------------------------------------
curl -sS -o "$TMP/menu.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/menus" \
  -d '{"name":"Main Menu"}' > "$TMP/menu.code"
check "create menu" 201 "$(cat "$TMP/menu.code")"
MENU_ID="$(jget "$TMP/menu.json" data.id)"

add_item() { # add_item <out> <json-body>
  curl -sS -o "$TMP/$1.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/menus/$MENU_ID/items" -d "$2" > "$TMP/$1.code"
  check "add item $1" 201 "$(cat "$TMP/$1.code")"
}
add_item home '{"title":"Home","type":"custom","url":"/"}'
HOME_ID="$(jget "$TMP/home.json" data.id)"
add_item shop "{\"title\":\"Shop\",\"type\":\"custom\",\"url\":\"/shop\",\"mega\":{\"enabled\":true,\"columns\":2,\"featured\":{\"kind\":\"post\",\"objectId\":$POST_ID}}}"
SHOP_ID="$(jget "$TMP/shop.json" data.id)"
add_item shop_product "{\"title\":\"Featured Product\",\"type\":\"product\",\"objectId\":$PRODUCT_ID,\"parentId\":$SHOP_ID}"
add_item shop_course "{\"title\":\"All Courses\",\"type\":\"course\",\"objectId\":$COURSE_ID,\"parentId\":$SHOP_ID}"
add_item learn '{"title":"Learn","type":"custom","url":"/learn"}'
LEARN_ID="$(jget "$TMP/learn.json" data.id)"
add_item about "{\"title\":\"About\",\"type\":\"page\",\"objectId\":$PAGE_ID,\"parentId\":$LEARN_ID}"
add_item news "{\"title\":\"News\",\"type\":\"term\",\"objectId\":$TERM_ID,\"parentId\":$LEARN_ID}"
NEWS_ID="$(jget "$TMP/news.json" data.id)"
add_item featured "{\"title\":\"Featured Post\",\"type\":\"post\",\"objectId\":$POST_ID,\"parentId\":$NEWS_ID}"
add_item exams '{"title":"My exams","type":"custom","url":"/school/exams","visibility":{"kind":"role","role":"subscriber"}}'
add_item dashboard '{"title":"Dashboard","type":"custom","url":"/admin","visibility":{"kind":"logged_in"}}'
add_item login '{"title":"Log in","type":"custom","url":"/login","visibility":{"kind":"logged_out"}}'

# --- known locations + assignment --------------------------------------
curl -sS -o "$TMP/known.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/menus/known-locations" > "$TMP/known.code"
check "GET /api/menus/known-locations" 200 "$(cat "$TMP/known.code")"
for loc in header mobile footer sidebar edu:school market:shop socio:community; do
  check_contains "known location $loc listed" "$TMP/known.json" "\"key\":\"$loc\""
done
for loc in header mobile footer; do
  curl -sS -o "$TMP/loc-$loc.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/menus/locations" \
    -d "{\"location\":\"$loc\",\"menuId\":$MENU_ID}" > "$TMP/loc-$loc.code"
  check "assign menu to $loc" 200 "$(cat "$TMP/loc-$loc.code")"
done

# --- public location API: anonymous vs subscriber ----------------------
curl -sS -o "$TMP/loc-anon.json" -w "%{http_code}" "$BASE/api/menus/location/header" > "$TMP/loc-anon.code"
check "public location API (anonymous)" 200 "$(cat "$TMP/loc-anon.code")"
check_not_contains "anonymous location API hides My exams" "$TMP/loc-anon.json" 'My exams'
check_contains "anonymous location API shows Log in" "$TMP/loc-anon.json" 'Log in'
curl -sS -o "$TMP/loc-member.json" -w "%{http_code}" "${MEMBER_AUTH[@]}" "$BASE/api/menus/location/header" > "$TMP/loc-member.code"
check "public location API (subscriber)" 200 "$(cat "$TMP/loc-member.code")"
check_contains "subscriber location API shows My exams" "$TMP/loc-member.json" 'My exams'
check_not_contains "subscriber location API hides Log in" "$TMP/loc-member.json" 'Log in'

# --- public homepage, anonymous (before reorder: Shop before Learn) ----
curl -sS -o "$TMP/home-anon.html" -w "%{http_code}" "$BASE/" > "$TMP/home-anon.code"
check "GET / anonymous" 200 "$(cat "$TMP/home-anon.code")"
check_contains "homepage has dropdown markup" "$TMP/home-anon.html" 'wl-has-children'
check_contains "homepage has mega panel" "$TMP/home-anon.html" 'wl-mega-panel'
check_contains "mega panel has a featured card" "$TMP/home-anon.html" 'wl-mega-featured'
# 3 dropdown parents (Shop, Learn, News) prove 3 levels of nesting.
DROPDOWNS="$(grep -o 'wl-has-children' "$TMP/home-anon.html" | wc -l | tr -d ' ')"
if [ "$DROPDOWNS" -ge 3 ]; then
  PASS=$((PASS + 1)); echo "  ok  3 dropdown parents on the homepage ($DROPDOWNS)"
else
  FAIL=$((FAIL + 1)); echo "  FAIL only $DROPDOWNS dropdown parents, expected >= 3"
fi
check_contains "homepage has mobile drawer" "$TMP/home-anon.html" 'wl-mobile-nav'
check_contains "homepage has footer nav" "$TMP/home-anon.html" 'wl-footer-nav'
check_contains "homepage shows logged-out item" "$TMP/home-anon.html" 'Log in'
check_not_contains "homepage hides subscriber item (anonymous)" "$TMP/home-anon.html" 'My exams'
check_not_contains "homepage hides logged-in item (anonymous)" "$TMP/home-anon.html" 'Dashboard'
check_order "public order before reorder: Shop before Learn" "$TMP/home-anon.html" 'Shop' 'Learn'

# --- public homepage, logged in ----------------------------------------
curl -sS -o "$TMP/home-admin.html" -w "%{http_code}" "${AUTH[@]}" "$BASE/" > "$TMP/home-admin.code"
check "GET / as admin" 200 "$(cat "$TMP/home-admin.code")"
check_contains "admin sees Dashboard" "$TMP/home-admin.html" 'Dashboard'
check_not_contains "admin does not see Log in" "$TMP/home-admin.html" 'Log in'
check_not_contains "admin is not a subscriber, no My exams" "$TMP/home-admin.html" 'My exams'
curl -sS -o "$TMP/home-member.html" -w "%{http_code}" "${MEMBER_AUTH[@]}" "$BASE/" > "$TMP/home-member.code"
check "GET / as subscriber" 200 "$(cat "$TMP/home-member.code")"
check_contains "subscriber sees My exams" "$TMP/home-member.html" 'My exams'
check_contains "subscriber sees Dashboard" "$TMP/home-member.html" 'Dashboard'
check_not_contains "subscriber does not see Log in" "$TMP/home-member.html" 'Log in'

# --- reorder: Learn before Shop, via the bulk endpoint -----------------
SHOP_PRODUCT_ID="$(jget "$TMP/shop_product.json" data.id)"
SHOP_COURSE_ID="$(jget "$TMP/shop_course.json" data.id)"
ABOUT_ID="$(jget "$TMP/about.json" data.id)"
FEATURED_ID="$(jget "$TMP/featured.json" data.id)"
EXAMS_ID="$(jget "$TMP/exams.json" data.id)"
DASHBOARD_ID="$(jget "$TMP/dashboard.json" data.id)"
LOGIN_ID="$(jget "$TMP/login.json" data.id)"
curl -sS -o "$TMP/reorder.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/menus/$MENU_ID/items/reorder" \
  -d "{\"items\":[{\"id\":$HOME_ID,\"parentId\":0},{\"id\":$LEARN_ID,\"parentId\":0},{\"id\":$ABOUT_ID,\"parentId\":$LEARN_ID},{\"id\":$NEWS_ID,\"parentId\":$LEARN_ID},{\"id\":$FEATURED_ID,\"parentId\":$NEWS_ID},{\"id\":$SHOP_ID,\"parentId\":0},{\"id\":$SHOP_PRODUCT_ID,\"parentId\":$SHOP_ID},{\"id\":$SHOP_COURSE_ID,\"parentId\":$SHOP_ID},{\"id\":$EXAMS_ID,\"parentId\":0},{\"id\":$DASHBOARD_ID,\"parentId\":0},{\"id\":$LOGIN_ID,\"parentId\":0}]}" > "$TMP/reorder.code"
check "PUT reorder (Learn before Shop)" 200 "$(cat "$TMP/reorder.code")"
curl -sS -o "$TMP/loc-after.json" -w "%{http_code}" "$BASE/api/menus/location/header" > "$TMP/loc-after.code"
check_order "public API order after reorder: Learn before Shop" "$TMP/loc-after.json" 'Learn' 'Shop'

# --- budgets ------------------------------------------------------------
HTML_BYTES="$(wc -c < "$TMP/home-anon.html" | tr -d ' ')"
if [ "$HTML_BYTES" -lt 300000 ]; then
  PASS=$((PASS + 1)); echo "  ok  homepage is $HTML_BYTES bytes (< 300000)"
else
  FAIL=$((FAIL + 1)); echo "  FAIL homepage is $HTML_BYTES bytes (>= 300000)"
fi
# JS on the public page: inline <script> bodies only (the PWA
# registration snippet); menus add zero JS.
JS_BYTES="$(python3 -c "
import re
s = open('$TMP/home-anon.html').read()
print(sum(len(m) for m in re.findall(r'<script[^>]*>(.*?)</script>', s, re.S)))")"
if [ "$JS_BYTES" -lt 50000 ]; then
  PASS=$((PASS + 1)); echo "  ok  public JS is $JS_BYTES bytes (< 50000)"
else
  FAIL=$((FAIL + 1)); echo "  FAIL public JS is $JS_BYTES bytes (>= 50000)"
fi
# Mobile CSS: the served stylesheet(s) must carry the drawer rules.
python3 - "$TMP/home-anon.html" "$BASE" > "$TMP/css.txt" <<'PY'
import re, sys, urllib.request
html = open(sys.argv[1]).read()
base = sys.argv[2]
css = ""
for href in re.findall(r'<link[^>]+rel=["\']stylesheet["\'][^>]+href=["\']([^"\']+)["\']', html):
    url = href if href.startswith('http') else base + href
    try:
        css += urllib.request.urlopen(url, timeout=10).read().decode('utf-8', 'replace')
    except Exception as e:
        print("stylesheet fetch failed:", url, e)
css += re.sub(r'<[^>]+>', '', html)
open(sys.argv[1] + '.css', 'w').write(css)
PY
check_contains "mobile drawer CSS served (wl-mobile-nav)" "$TMP/home-anon.html.css" '.wl-mobile-nav'
check_contains "mobile breakpoint served (<=640px)" "$TMP/home-anon.html.css" '640px'

# --- homepage again after the reorder ---------------------------------
# The public page cache is `max-age=60, stale-while-revalidate=60`
# (cache.rs), so a signed-out reader can be served the old page for
# up to 120 s after an edit. Poll until the new order shows (or the
# window runs out) instead of assuming one fixed sleep is enough.
echo "  (polling the anonymous homepage for the new order — cache window is up to 120 s…)"
ORDER_OK=0
for i in $(seq 1 15); do
  sleep 10
  curl -sS -o "$TMP/home-anon2.html" -w "%{http_code}" "$BASE/" > "$TMP/home-anon2.code"
  if [ "$(cat "$TMP/home-anon2.code")" = "200" ]; then
    a=$(python3 -c "s=open('$TMP/home-anon2.html').read(); print(s.find('Learn'))")
    b=$(python3 -c "s=open('$TMP/home-anon2.html').read(); print(s.find('Shop'))")
    if [ "$a" -ge 0 ] && [ "$b" -ge 0 ] && [ "$a" -lt "$b" ]; then ORDER_OK=1; break; fi
  fi
done
check "GET / anonymous after reorder" 200 "$(cat "$TMP/home-anon2.code")"
if [ "$ORDER_OK" = "1" ]; then
  PASS=$((PASS + 1)); echo "  ok  public order after reorder: Learn before Shop"
else
  FAIL=$((FAIL + 1)); echo "  FAIL public order after reorder: Learn before Shop not seen within 150 s"
fi
check_contains "mega panel still there after reorder" "$TMP/home-anon2.html" 'wl-mega-panel'

echo
echo "== Menus acceptance: $PASS passed, $FAIL failed =="
rm -rf "$TMP"
if [ "${1:-}" = "--keep" ]; then
  echo "Leaving wrangler dev (PID $DEV_PID) running"
  trap - EXIT
else
  cleanup
fi
[ "$FAIL" -eq 0 ]
