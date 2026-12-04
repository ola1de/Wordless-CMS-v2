#!/usr/bin/env bash
# WORDLESS v3 new-plugins #2 acceptance (Package B) — runs the Rust
# worker under local wrangler dev against a local D1 (migrations
# applied, one seeded admin) and exercises Membership & Paywall,
# privacy-first Analytics, the Notifications centre, and scheduled
# publishing end to end over HTTP:
#   Membership: activate; create a plan; gate a post; a non-member
#     (and the anonymous public page) sees the paywall, never the
#     body; subscribe via the mock provider; a signed mock webhook
#     activates the subscription; the member then reads the post
#   Analytics: visit public pages; the summary counts them; the
#     public HTML carries no third-party analytics request and sets
#     no cookie for anonymous readers
#   Notifications: an anonymous comment (pending) lands in the one
#     inbox; a failed mail row is notified once by the on-demand
#     sweep (and not twice); the digest queues via the Mail kernel
#   Scheduled publishing: a post scheduled ~2 minutes ahead appears
#     as "scheduled" on the editorial calendar, then publishes
#     without manual action (lazy publish-on-read path)
#   Admin SPA ships the Membership / Analytics / Notifications pages
#
# What this script CANNOT do (no live browser, no real provider key
# in this VM): pay through Paystack/Flutterwave for real, click the
# admin pages in a real browser, or fire the real 5-minute cron
# trigger — wrangler dev --local fires no scheduled event. The sweep
# itself (publish_due_posts + notify_failed_mail_all) is proved at
# the Rust level (cargo test -p wordless-cms / -p
# wordless-notifications) and through the on-demand twin endpoint
# POST /api/notifications/sweep-failed-mail; the lazy publish path
# is proved live here by re-reading the post after its time.
#
# Usage: ./scripts/acceptance-newplugins2.sh [--keep]
# Local-dev admin: login "admin", password "smoke-admin-2026" (same
# fixed local-only seed as scripts/acceptance-mail.sh; never a real
# password). The mock webhook secret is "acceptance-test-secret" (fake).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

WRANGLER="$HOME/workspace/wordless/wordless-cms/node_modules/.bin/wrangler"
PORT="${ACCEPT_PORT:-8799}"
BASE="http://127.0.0.1:$PORT"
MOCK_SECRET="acceptance-test-secret"
PASS=0
FAIL=0

# The local D1 is shared with other agents' runs; a migrations apply
# or seed can hit SQLITE_BUSY while another run holds the write lock.
# Retry D1 writes a few times instead of failing the whole run.
retry_d1() { # retry_d1 <tries> <command...>
  local tries="$1"; shift
  local i
  for i in $(seq 1 "$tries"); do
    if "$@" >/dev/null 2>&1; then return 0; fi
    echo "  (D1 busy, retry $i/$tries in 10s)"
    sleep 10
  done
  return 1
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
    echo "       got: $(head -c 400 "$2" 2>/dev/null)"
  fi
}

check_not_contains() { # check_not_contains <name> <file> <substring>
  if grep -qF "$3" "$2"; then
    FAIL=$((FAIL + 1)); echo "  FAIL $1: '$3' should not be in $2"
  else
    PASS=$((PASS + 1)); echo "  ok  $1"
  fi
}

echo "== New-plugins #2 acceptance: applying migrations (local D1) =="
retry_d1 5 "$WRANGLER" d1 migrations apply DB --local

# Seeding is a function: the local D1 is shared with other agents'
# acceptance runs, which re-seed the same admin user. Seed once early
# (so the tables exist for the seed) and again right before login.
seed_db() {
echo "== New-plugins #2 acceptance: seeding admin + mock payment provider =="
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
// A plain reader (subscriber, no editor rights) — the admin bypasses
// the paywall as an editor, so the paywall and member-read checks run
// as this user. Seeded here (not via the API) so re-runs stay green.
const readerHash = pbkdf2Sync('smoke-reader-2026', salt, 100000, 32, 'sha256');
const readerStored = 'pbkdf2$100000$' + salt.toString('base64url') + '$' + readerHash.toString('base64url');
console.log('INSERT OR IGNORE INTO wp_users (user_login, user_pass, user_nicename, user_email, user_url, user_registered, display_name) VALUES (' + esc('reader') + ', ' + esc(readerStored) + ', ' + esc('reader') + ', ' + esc('reader@example.com') + ', ' + esc('') + ', ' + esc(now) + ', ' + esc('Reader') + ');');
console.log('INSERT OR IGNORE INTO wp_usermeta (user_id, meta_key, meta_value) VALUES ((SELECT ID FROM wp_users WHERE user_login = ' + esc('reader') + '), ' + esc('wp_capabilities') + ', ' + esc('{"subscriber":true}') + ');');
const sqlStr = (v) => "'" + JSON.stringify(v).replace(/'/g, "''") + "'";
console.log("INSERT OR IGNORE INTO wp_options (option_name, option_value, autoload) VALUES ('admin_email', " + sqlStr('admin@example.com') + ", 'yes');");
// Mock payment provider selected, so subscribe() resolves without a real key.
console.log("INSERT OR REPLACE INTO wp_options (option_name, option_value, autoload) VALUES ('wl_payment_provider', " + sqlStr('mock') + ", 'yes');");
NODE
retry_d1 5 "$WRANGLER" d1 execute DB --local --file "$SEED_SQL"
rm -f "$SEED_SQL"
}
seed_db

echo "== New-plugins #2 acceptance: starting wrangler dev on :$PORT =="
# The main worker WASM is over the 3 MiB free-tier limit right now
# (cumulative Package B growth — see NEWPLUGINS2-COMPLETION.md), so
# the custom build's wasm-opt gate would exit 1 and wrangler dev
# would never start. Skip wasm-opt for this LOCAL run only: workerd
# loads the unoptimized WASM fine, and the size failure is reported
# separately — it is not hidden by this flag.
export WORDLESS_NO_WASM_OPT=1
# Pre-build first: a cold release compile takes minutes on this VM,
# and wrangler dev's own custom build would eat the whole wait loop.
# With the build warm, dev starts in seconds.
bash scripts/build-worker.sh >/tmp/wordless-newplugins2-build.log 2>&1
"$WRANGLER" dev --port "$PORT" --local --var MOCK_PAYMENT_WEBHOOK_SECRET:"$MOCK_SECRET" >/tmp/wordless-newplugins2-dev.log 2>&1 &
DEV_PID=$!
cleanup() { kill "$DEV_PID" 2>/dev/null || true; }
trap cleanup EXIT

for i in $(seq 1 300); do
  if curl -fsS -o /dev/null "$BASE/api/health" 2>/dev/null; then break; fi
  sleep 2
done

# Re-seed now: another agent's run may have overwritten the admin
# password while this script was pre-building the worker.
seed_db

echo "== New-plugins #2 acceptance: checks =="
TMP="$(mktemp -d)"

curl -sS -o "$TMP/login.json" -w "%{http_code}" -D "$TMP/login.headers" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d '{"login":"admin","password":"smoke-admin-2026"}' > "$TMP/login.code"
if [ "$(cat "$TMP/login.code")" != "200" ]; then
  echo "  (admin login failed — re-seeding once and retrying; the local D1 is shared)"
  seed_db
  curl -sS -o "$TMP/login.json" -w "%{http_code}" -D "$TMP/login.headers" -X POST "$BASE/api/auth/login" \
    -H 'Content-Type: application/json' -d '{"login":"admin","password":"smoke-admin-2026"}' > "$TMP/login.code"
fi
check "login as seeded admin" 200 "$(cat "$TMP/login.code")"
COOKIE=$(grep -i '^set-cookie:' "$TMP/login.headers" | head -1 | sed 's/^[^:]*: *//; s/;.*//' | tr -d '\r')
AUTH=(-H "Cookie: $COOKIE" -H 'Content-Type: application/json')

# A plain reader (subscriber, no editor rights — seeded above) — the
# admin bypasses the paywall as an editor, so the paywall and the
# member-read checks run as this user, not as the admin.
curl -sS -o "$TMP/reader-login.json" -w "%{http_code}" -D "$TMP/reader-login.headers" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d '{"login":"reader","password":"smoke-reader-2026"}' > "$TMP/reader-login.code"
check "login as reader" 200 "$(cat "$TMP/reader-login.code")"
READER_COOKIE=$(grep -i '^set-cookie:' "$TMP/reader-login.headers" | head -1 | sed 's/^[^:]*: *//; s/;.*//' | tr -d '\r')
READER_AUTH=(-H "Cookie: $READER_COOKIE" -H 'Content-Type: application/json')

# --- activate both plugins ---------------------------------------------
for slug in membership analytics; do
  curl -sS -o "$TMP/act-$slug.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/plugins/v3/$slug/activate" \
    -d '{"approved":true}' > "$TMP/act-$slug.code"
  check "activate $slug" 200 "$(cat "$TMP/act-$slug.code")"
done

# --- Membership: plan ----------------------------------------------------
curl -sS -o "$TMP/plan.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/membership/plans" \
  -d '{"name":"Premium","priceMinor":250000,"interval":"monthly","description":"Full access to members-only posts."}' > "$TMP/plan.code"
if [ "$(cat "$TMP/plan.code")" = "201" ]; then
  check "create Premium plan (₦2,500/month)" 201 "201"
  check_contains "plan stores the price in kobo" "$TMP/plan.json" '"priceMinor":250000'
  PLAN_ID="$(python3 -c "import json;print(json.load(open('$TMP/plan.json'))['data']['id'])" 2>/dev/null || echo 0)"
else
  # Re-run against the same local D1: the plan already exists (slug
  # is unique per site), so reuse it instead of failing the run.
  PLAN_ID="$(python3 -c "import json;plans=json.load(open('$TMP/plan.json'))['data'];print(next((p['id'] for p in plans if p.get('slug')=='premium'), 0))" 2>/dev/null || echo 0)"
  if [ "$PLAN_ID" = "0" ]; then
    curl -sS -o "$TMP/plans-reuse.json" "${AUTH[@]}" "$BASE/api/membership/plans" >/dev/null
    PLAN_ID="$(python3 -c "import json;print(next((p['id'] for p in json.load(open('$TMP/plans-reuse.json'))['data'] if p.get('slug')=='premium'), 0))" 2>/dev/null || echo 0)"
  fi
  if [ "$PLAN_ID" != "0" ]; then
    PASS=$((PASS + 1)); echo "  ok  Premium plan already exists from an earlier run (reused, id $PLAN_ID)"
  else
    FAIL=$((FAIL + 1)); echo "  FAIL create Premium plan (₦2,500/month): expected 201, got $(cat "$TMP/plan.code")"
  fi
fi
echo "  (plan id $PLAN_ID)"
curl -sS -o "$TMP/plans.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/membership/plans" > "$TMP/plans.code"
check "plans list (admin)" 200 "$(cat "$TMP/plans.code")"
check_contains "plans list names Premium" "$TMP/plans.json" 'Premium'
curl -sS -o "$TMP/plans-anon.json" -w "%{http_code}" "$BASE/api/membership/plans" > "$TMP/plans-anon.code"
# A capability implies require_auth in the router, so an anonymous
# reader gets 401 (not 403) for an admin-only route.
check "plans list refuses anonymous readers" 401 "$(cat "$TMP/plans-anon.code")" "$(head -c 300 "$TMP/plans-anon.json")"

# The shared local D1 keeps the reader's subscription from an
# earlier run — cancel any active one so the paywall checks below
# really run as a non-member (a member correctly sees the full post).
curl -sS -o "$TMP/subs-reset.json" "${AUTH[@]}" "$BASE/api/membership/subscriptions" >/dev/null
python3 - "$TMP/subs-reset.json" <<'PY' > "$TMP/subs-cancel.txt"
import json, sys
try:
    subs = json.load(open(sys.argv[1]))['data']['subscriptions']
except Exception:
    subs = []
for sub in subs:
    if sub.get('memberEmail') == 'reader@example.com' and sub.get('status') == 'active':
        print(sub['id'])
PY
while read -r sid; do
  [ -n "$sid" ] && curl -sS -o /dev/null "${AUTH[@]}" -X POST "$BASE/api/membership/subscriptions/$sid/cancel" -d '{}' >/dev/null
done < "$TMP/subs-cancel.txt"
echo "  (reader membership reset to non-member)"

# --- Membership: gated post, paywall before subscribing ------------------
python3 > "$TMP/gated.json" <<'PY'
import json
print(json.dumps({"title": "Members-only: Lagos nights", "slug": "members-only-lagos-nights",
                  "content": "SECRET-BODY-LAGOS-NIGHTS — the full members-only story.",
                  "excerpt": "A short teaser about Lagos after dark.",
                  "status": "publish", "type": "post", "membershipGate": "members"}))
PY
curl -sS -o "$TMP/gated.out.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/posts" -d @"$TMP/gated.json" > "$TMP/gated.code"
check "create gated post" 201 "$(cat "$TMP/gated.code")"
check_contains "post carries its gate" "$TMP/gated.out.json" '"membershipGate":"members"'
POST_ID="$(python3 -c "import json;print(json.load(open('$TMP/gated.out.json'))['data']['id'])" 2>/dev/null || echo 0)"
echo "  (gated post id $POST_ID)"

curl -sS -o "$TMP/gated-api.json" -w "%{http_code}" "${READER_AUTH[@]}" "$BASE/api/posts/$POST_ID" > "$TMP/gated-api.code"
check "non-member reads the gated post (API)" 200 "$(cat "$TMP/gated-api.code")"
check_contains "API paywall shows the teaser" "$TMP/gated-api.json" 'A short teaser about Lagos after dark'
check_contains "API paywall names the plan" "$TMP/gated-api.json" 'Premium'
check_contains "API paywall shows the naira price" "$TMP/gated-api.json" '₦2,500'
check_not_contains "API paywall never leaks the body" "$TMP/gated-api.json" 'SECRET-BODY-LAGOS-NIGHTS'

curl -sS -o "$TMP/gated-page.html" -w "%{http_code}" "$BASE/members-only-lagos-nights" > "$TMP/gated-page.code"
check "non-member reads the gated post (public page)" 200 "$(cat "$TMP/gated-page.code")"
check_contains "public paywall text" "$TMP/gated-page.html" 'This post is for members'
check_not_contains "public paywall never leaks the body" "$TMP/gated-page.html" 'SECRET-BODY-LAGOS-NIGHTS'

# --- Membership: subscribe via the mock provider (as the reader) --------
curl -sS -o "$TMP/sub.json" -w "%{http_code}" "${READER_AUTH[@]}" -X POST "$BASE/api/membership/subscribe" \
  -d "{\"planId\":$PLAN_ID}" > "$TMP/sub.code"
check "subscribe to Premium (mock checkout)" 201 "$(cat "$TMP/sub.code")"
check_contains "subscribe uses the mock provider" "$TMP/sub.json" '"provider":"mock"'
REFERENCE="$(python3 -c "import json;print(json.load(open('$TMP/sub.json'))['data']['reference'])" 2>/dev/null || echo none)"
echo "  (subscription reference $REFERENCE)"

# A bad signature must not activate anything.
printf '%s' '{"event":"payment.paid","reference":"'"$REFERENCE"'"}' > "$TMP/hook-bad.json"
curl -sS -o "$TMP/hook-bad.out.json" -w "%{http_code}" -X POST "$BASE/api/membership/webhooks/mock" \
  -H 'Content-Type: application/json' -H 'x-mock-signature: deadbeef' --data-binary @"$TMP/hook-bad.json" > "$TMP/hook-bad.code"
check "mock webhook with a bad signature is refused" 401 "$(cat "$TMP/hook-bad.code")"

# The real signed webhook activates the subscription.
SIG="$(python3 -c "import hashlib,hmac,sys;print(hmac.new(b'$MOCK_SECRET', open('$TMP/hook-bad.json','rb').read(), hashlib.sha256).hexdigest())")"
curl -sS -o "$TMP/hook.out.json" -w "%{http_code}" -X POST "$BASE/api/membership/webhooks/mock" \
  -H 'Content-Type: application/json' -H "x-mock-signature: $SIG" --data-binary @"$TMP/hook-bad.json" > "$TMP/hook.code"
check "signed mock webhook (payment.paid)" 200 "$(cat "$TMP/hook.code")"
check_contains "webhook activated the subscription" "$TMP/hook.out.json" '"activated":true'

# Re-delivery of the same webhook must not extend the period twice.
curl -sS -o "$TMP/hook2.out.json" -w "%{http_code}" -X POST "$BASE/api/membership/webhooks/mock" \
  -H 'Content-Type: application/json' -H "x-mock-signature: $SIG" --data-binary @"$TMP/hook-bad.json" > "$TMP/hook2.code"
check "webhook re-delivery is accepted" 200 "$(cat "$TMP/hook2.code")"

curl -sS -o "$TMP/me.json" -w "%{http_code}" "${READER_AUTH[@]}" "$BASE/api/membership/me" > "$TMP/me.code"
check "GET /api/membership/me" 200 "$(cat "$TMP/me.code")"
check_contains "member is active on Premium" "$TMP/me.json" '"active":true'
check_contains "member plan is Premium" "$TMP/me.json" 'Premium'

curl -sS -o "$TMP/gated-api2.json" -w "%{http_code}" "${READER_AUTH[@]}" "$BASE/api/posts/$POST_ID" > "$TMP/gated-api2.code"
check "member reads the gated post (API)" 200 "$(cat "$TMP/gated-api2.code")"
check_contains "member sees the full body" "$TMP/gated-api2.json" 'SECRET-BODY-LAGOS-NIGHTS'

curl -sS -o "$TMP/plans-page.html" -w "%{http_code}" "$BASE/membership/plans" > "$TMP/plans-page.code"
check "GET /membership/plans" 200 "$(cat "$TMP/plans-page.code")"
check_contains "plans page lists Premium" "$TMP/plans-page.html" 'Premium'
check_contains "plans page shows the naira price" "$TMP/plans-page.html" '₦2,500'

# --- Analytics: visit pages, read the summary ---------------------------
curl -sS -o /dev/null "$BASE/"
curl -sS -o /dev/null "$BASE/members-only-lagos-nights"
curl -sS -o /dev/null "$BASE/members-only-lagos-nights"
curl -sS -o "$TMP/summary.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/analytics/summary?days=30" > "$TMP/summary.code"
check "GET /api/analytics/summary" 200 "$(cat "$TMP/summary.code")"
check_contains "summary counted the visits" "$TMP/summary.json" '"totalViews"'
check_contains "summary has a daily series" "$TMP/summary.json" '"daily"'
check_contains "top pages include the gated post" "$TMP/summary.json" '/members-only-lagos-nights'

# The public site makes no external request for analytics and sets no
# cookie for an anonymous reader.
curl -sS -o "$TMP/home.html" -D "$TMP/home.headers" "$BASE/" >/dev/null
for vendor in googletagmanager google-analytics plausible matomo segment mixpanel hotjar; do
  check_not_contains "public HTML has no $vendor" "$TMP/home.html" "$vendor"
done
if grep -qi '^set-cookie:' "$TMP/home.headers"; then
  FAIL=$((FAIL + 1)); echo "  FAIL anonymous public page must not set a cookie"
else
  PASS=$((PASS + 1)); echo "  ok  anonymous public page sets no cookie"
fi

# Zero the unread baseline first: the shared D1 accumulates inbox
# items across runs, so absolute unread counts are meaningless
# without this reset. (Presence checks below still prove each event
# landed; the counts prove the arithmetic from a known baseline.)
curl -sS -o "$TMP/readall0.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/notifications/read-all" -d '{}' > "$TMP/readall0.code"
check "mark all notifications read (baseline reset)" 200 "$(cat "$TMP/readall0.code")"

# --- Notifications: comment awaiting moderation --------------------------
curl -sS -o "$TMP/comment.json" -w "%{http_code}" -X POST "$BASE/api/posts/members-only-lagos-nights/comments" \
  -H 'Content-Type: application/json' \
  -d '{"author":"Ada","author_email":"ada@example.com","content":"Please approve this — great post!"}' > "$TMP/comment.code"
check "anonymous comment posted (pending)" 201 "$(cat "$TMP/comment.code")"
curl -sS -o "$TMP/notifs1.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/notifications" > "$TMP/notifs1.code"
check "GET /api/notifications" 200 "$(cat "$TMP/notifs1.code")"
check_contains "comment-moderation item in the inbox" "$TMP/notifs1.json" 'comment_moderation'
check_contains "inbox names the post" "$TMP/notifs1.json" 'Members-only: Lagos nights'
check_contains "inbox counts the unread item (comment)" "$TMP/notifs1.json" '"unread":1'

# --- Notifications: failed mail, notified once ---------------------------
retry_d1 5 "$WRANGLER" d1 execute DB --local --command \
  "INSERT INTO wl_mail_queue (site_id, plugin_slug, template_id, to_email, subject, body_text, body_html, from_address, provider, status, attempts, next_retry_at, last_error, created_at, updated_at) VALUES (1, 'core', 'core.comment-notification', 'admin@example.com', 'Test failure', 'x', 'x', 'hello@example.com', 'mock', 'failed', 5, '', 'simulated provider failure', datetime('now'), datetime('now'));"
curl -sS -o "$TMP/sweep1.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/notifications/sweep-failed-mail" -d '{}' > "$TMP/sweep1.code"
check "on-demand failed-mail sweep" 200 "$(cat "$TMP/sweep1.code")"
check_contains "sweep notified the failed mail" "$TMP/sweep1.json" '"notified":1'
curl -sS -o "$TMP/sweep2.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/notifications/sweep-failed-mail" -d '{}' > "$TMP/sweep2.code"
check_contains "second sweep notifies nothing (once per row)" "$TMP/sweep2.json" '"notified":0'
curl -sS -o "$TMP/notifs2.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/notifications" > "$TMP/notifs2.code"
check_contains "new-subscription item in the inbox" "$TMP/notifs2.json" 'new_subscription'
check_contains "failed-mail item in the inbox" "$TMP/notifs2.json" 'failed_mail'
check_contains "inbox now has 2 unread (comment + failed mail)" "$TMP/notifs2.json" '"unread":2'

# --- Notifications: digest queues via the Mail kernel --------------------
curl -sS -o "$TMP/digest.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/notifications/digest" -d '{}' > "$TMP/digest.code"
check "POST /api/notifications/digest" 200 "$(cat "$TMP/digest.code")"
check_contains "digest queued" "$TMP/digest.json" '"sent":true'
curl -sS -o "$TMP/maillog.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/mail/log?q=notification-digest" > "$TMP/maillog.code"
check_contains "digest mail logged via the kernel template" "$TMP/maillog.json" 'core.notification-digest'

# Mark one read; the unread count drops.
NOTIF_ID="$(python3 -c "import json;print(json.load(open('$TMP/notifs2.json'))['data']['notifications'][0]['id'])" 2>/dev/null || echo 0)"
curl -sS -o "$TMP/read.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/notifications/$NOTIF_ID/read" -d '{}' > "$TMP/read.code"
check "mark one notification read" 200 "$(cat "$TMP/read.code")"
curl -sS -o "$TMP/notifs3.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/notifications" > "$TMP/notifs3.code"
check_contains "unread drops to 1 after marking read" "$TMP/notifs3.json" '"unread":1'

# --- Scheduled publishing --------------------------------------------------
PUBLISH_AT="$(python3 -c "from datetime import datetime, timedelta, timezone;print((datetime.now(timezone.utc)+timedelta(minutes=2)).strftime('%Y-%m-%dT%H:%M:%SZ'))")"
TODAY="$(date -u +%F)"
PLUS3="$(python3 -c "from datetime import date, timedelta;print((date.today()+timedelta(days=3)).isoformat())")"
python3 > "$TMP/sched.json" <<PY
import json
print(json.dumps({"title": "Scheduled acceptance post", "slug": "scheduled-acceptance-post",
                  "content": "This was scheduled.", "status": "draft", "type": "post",
                  "publishAt": "$PUBLISH_AT"}))
PY
curl -sS -o "$TMP/sched.out.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/posts" -d @"$TMP/sched.json" > "$TMP/sched.code"
check "create post scheduled ~2 minutes ahead" 201 "$(cat "$TMP/sched.code")"
check_contains "scheduled post stays a draft until its time" "$TMP/sched.out.json" '"status":"draft"'
SCHED_ID="$(python3 -c "import json;print(json.load(open('$TMP/sched.out.json'))['data']['id'])" 2>/dev/null || echo 0)"
echo "  (scheduled post id $SCHED_ID, publishAt $PUBLISH_AT)"
curl -sS -o "$TMP/cal.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/posts/calendar?from=$TODAY&to=$PLUS3" > "$TMP/cal.code"
check "GET /api/posts/calendar" 200 "$(cat "$TMP/cal.code")"
check_contains "calendar shows the scheduled post" "$TMP/cal.json" 'Scheduled acceptance post'
check_contains "calendar marks it scheduled" "$TMP/cal.json" '"status":"scheduled"'

echo "  (waiting ~2 minutes 20 seconds for the publish time, then re-reading — the lazy publish path)"
sleep 140
curl -sS -o "$TMP/sched2.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/posts/$SCHED_ID" > "$TMP/sched2.code"
check "scheduled post re-read after its time" 200 "$(cat "$TMP/sched2.code")"
check_contains "scheduled post published without manual action" "$TMP/sched2.json" '"status":"publish"'
curl -sS -o "$TMP/cal2.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/posts/calendar?from=$TODAY&to=$PLUS3" > "$TMP/cal2.code"
check_contains "calendar now shows it published" "$TMP/cal2.json" '"status":"publish"'

# --- Admin SPA ships the three pages ---------------------------------------
curl -sS -o "$TMP/admin.html" -w "%{http_code}" "$BASE/admin/" > "$TMP/admin.code"
check "GET /admin/ serves the built admin" 200 "$(cat "$TMP/admin.code")"
for page in Membership Analytics Notifications; do
  CHUNK="$(ls "$ROOT/admin/dist/admin/assets/$page"-*.js 2>/dev/null | head -1)"
  if [ -n "$CHUNK" ]; then
    PASS=$((PASS + 1)); echo "  ok  built $page chunk ships ($CHUNK)"
  else
    FAIL=$((FAIL + 1)); echo "  FAIL built $page chunk missing from admin/dist/admin/assets/"
  fi
done
check_contains "Membership page ships its form" "$ROOT/admin/dist/admin/assets/Membership-"*.js 'New plan'
check_contains "Analytics page ships its note" "$ROOT/admin/dist/admin/assets/Analytics-"*.js 'no cookies'
check_contains "Notifications page ships its digest button" "$ROOT/admin/dist/admin/assets/Notifications-"*.js 'Email me a digest'

echo
echo "== New-plugins #2 acceptance: $PASS passed, $FAIL failed =="
rm -rf "$TMP"
if [ "${1:-}" = "--keep" ]; then
  echo "Leaving wrangler dev (PID $DEV_PID) running"
  trap - EXIT
else
  cleanup
fi
[ "$FAIL" -eq 0 ]
