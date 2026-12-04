#!/usr/bin/env bash
# WORDLESS v3 Package B — Layouts acceptance (docs/v3/05-layout-contract.md).
#
# Runs the Rust worker under local wrangler dev against a local D1
# (migrations applied, one seeded admin) and exercises the Layouts
# surface end to end over HTTP:
#   GET /api/themes/layouts — the 6 default-theme layouts, kernel
#     defaults flag off, header/footer defaults, server diagrams
#   create a page, pick a right-sidebar wide layout via _wl_layout,
#     publish; the public page (block theme) renders themed, with no
#     undeclared-region flag
#   switch to a classic theme: the same page renders through the
#     kernel layout shell — wl-layout--sidebar-right, <aside>, the
#     1024px grid rule, region order header -> content -> sidebar ->
#     footer matching the server diagram, page < 300 KB, no external JS
#   header/footer builder: announcement bar + button on, search off —
#     the public page shows them and drops the search form
#   switch back to the default block theme: the page renders via its
#     declared template, never unstyled
#   undeclared region: a block theme whose single.html references a
#     "promo" template-part the layout does not declare — the public
#     page carries the flag comment AND still renders
#   plugin layouts: a fabricated active Market row registers a
#     Storefront layout (source "plugin"); deleting the row hides it;
#     an active Market row with no layouts yields the kernel
#     Storefront fallback (fallbackInUse true)
#
# What this script CANNOT do (no live browser in this VM — stated
# plainly in docs/v3/LAYOUTS-COMPLETION.md): click through Writer
# Studio in a real browser, or screenshot phone/desktop widths. The
# phone checks here are the phone-first CSS the shell ships (base is
# a single column; the grid only exists inside the 1024px media
# query; <aside> follows <main> in the DOM, so it sits below the
# content at phone width) plus the admin's built layout-diagram CSS.
#
# Usage: ./scripts/acceptance-layouts.sh [--keep]   (--keep leaves wrangler dev running)
# Local-dev admin: login "admin", password "smoke-admin-2026" (same
# fixed local-only seed as scripts/smoke-p1.sh; never a real password).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

WRANGLER="$HOME/workspace/wordless/wordless-cms/node_modules/.bin/wrangler"
# Theme import (block + classic) requires the converter Worker
# (registry.rs: the converter is mandatory, not optional). Start it
# first via the shared helper, like the smoke scripts do.
# shellcheck source=converter-dev.sh
source "$ROOT/scripts/converter-dev.sh"
# Isolated local D1 state: several builders run wrangler dev
# concurrently and the default local D1 is shared — a second dev
# server on the default state never comes up (it stalls in miniflare
# D1 setup). Same pattern as the Toggles builder's state-toggles.
PERSIST="$ROOT/.wrangler/state-layouts"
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

check_contains() { # check_contains <name> <file> <substring>
  if grep -qF "$3" "$2"; then
    PASS=$((PASS + 1)); echo "  ok  $1"
  else
    FAIL=$((FAIL + 1)); echo "  FAIL $1: '$3' not found in $2"
  fi
}

check_absent() { # check_absent <name> <file> <substring>
  if grep -qF "$3" "$2"; then
    FAIL=$((FAIL + 1)); echo "  FAIL $1: '$3' unexpectedly present in $2"
  else
    PASS=$((PASS + 1)); echo "  ok  $1"
  fi
}

echo "== Layouts acceptance: applying migrations (local D1) =="
"$WRANGLER" d1 migrations apply DB --local --persist-to "$PERSIST" >/dev/null

echo "== Layouts acceptance: seeding admin =="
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
"$WRANGLER" d1 execute DB --local --persist-to "$PERSIST" --file "$SEED_SQL" >/dev/null
rm -f "$SEED_SQL"

echo "== Layouts acceptance: starting wrangler dev on :$PORT =="
# Local-only: skip the wasm-opt -Oz pass (build-worker.sh honours
# WORDLESS_NO_WASM_OPT=1). The pass only shrinks the WASM for the
# 3 MiB free-tier deploy gate, which does not apply to local dev —
# and several builders run build-worker.sh concurrently, racing on
# the shared build/ output while wasm-opt holds the CPU for minutes.
export WORDLESS_NO_WASM_OPT=1
start_converter
"$WRANGLER" dev --port "$PORT" --local --persist-to "$PERSIST" --var "WORDLESS_CONVERTER_URL:$CONVERTER_URL" > /tmp/wordless-layouts-acceptance-wrangler.log 2>&1 &
DEV_PID=$!
cleanup() { kill "$DEV_PID" 2>/dev/null || true; stop_converter; }
trap cleanup EXIT

# 900 s: under concurrent-builder load the custom worker build
# (cargo + wasm-pack, wasm-opt skipped locally) can take minutes.
for i in $(seq 1 450); do
  if curl -fsS -o /dev/null "$BASE/api/health" 2>/dev/null; then break; fi
  sleep 2
done

echo "== Layouts acceptance: checks =="
TMP="$(mktemp -d)"

curl -sS -o "$TMP/login.json" -w "%{http_code}" -D "$TMP/login.headers" -X POST "$BASE/api/auth/login" \
  -H 'Content-Type: application/json' -d '{"login":"admin","password":"smoke-admin-2026"}' > "$TMP/login.code"
check "login as seeded admin" 200 "$(cat "$TMP/login.code")"
COOKIE="$(grep -i '^set-cookie:' "$TMP/login.headers" | head -1 | sed 's/^[^:]*: *//; s/;.*//' | tr -d '\r')"
AUTH=(-H "Cookie: $COOKIE" -H 'Content-Type: application/json')
# Multipart uploads must NOT carry the JSON content-type (curl sets
# multipart/form-data with the boundary itself); sending the JSON
# header makes the server reject the body as not multipart.
COOKIE_H=(-H "Cookie: $COOKIE")
# Unique slugs per run: the isolated D1 persists across runs, and a
# re-run must not collide with an earlier run's page/post.
RUN_ID="$(date +%s)"

# Reset the active theme to the default first: the isolated D1
# persists across runs, and a live inspection (or an earlier run)
# can leave another theme active.
curl -sS -o "$TMP/act0.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/themes/wordless-default/activate" > "$TMP/act0.code"
check "reset active theme to wordless-default" 200 "$(cat "$TMP/act0.code")"

# Reset the header/footer config to the defaults first: the
# isolated D1 persists across runs, and an earlier run's step (d)
# leaves an announcement + button behind.
curl -sS -o "$TMP/hf-reset.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/appearance/header-footer" \
  -d '{"menuLocation":"primary","showSearch":true,"buttons":[],"announcementBar":null}' > "$TMP/hf-reset.code"
check "reset header/footer to defaults" 200 "$(cat "$TMP/hf-reset.code")"

# --- (a) layouts API: default theme -----------------------------------
curl -sS -o "$TMP/layouts.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/themes/layouts" > "$TMP/layouts.code"
check "GET /api/themes/layouts" 200 "$(cat "$TMP/layouts.code")"
if python3 - "$TMP/layouts.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))["data"]
assert d["theme"] == "wordless-default", d["theme"]
assert [l["slug"] for l in d["layouts"]] == ["blog-home", "single-post", "page", "landing", "search", "not-found"], [l["slug"] for l in d["layouts"]]
assert d["isKernelDefault"] is False, d["isKernelDefault"]
assert d["issues"] == [], d["issues"]
page = [l for l in d["layouts"] if l["slug"] == "page"][0]
assert page["source"] == "theme"
# The declared page layout has no sidebar; the sidebar on the public
# page (step c) comes from the _wl_layout override.
assert page["regions"] == ["header", "content", "footer"], page["regions"]
assert page["diagram"]["rows"], "page layout has no diagram rows"
assert d["headerFooter"]["showSearch"] is True, d["headerFooter"]
assert d["headerFooter"]["menuLocation"] == "primary", d["headerFooter"]
assert d["headerFooter"]["buttons"] == [], d["headerFooter"]
print("layouts API: 6 default-theme layouts, kernel-default off, header/footer defaults")
PY
then PASS=$((PASS + 1)); echo "  ok  layouts API shape (6 layouts, defaults, diagram)"; else FAIL=$((FAIL + 1)); echo "  FAIL layouts API shape"; fi

# --- (b) create a page, pick a right-sidebar wide layout, publish -----
cat > "$TMP/pagedoc.json" <<'JSON'
{"version":3,"blocks":[
 {"id":"b1","type":"heading","attrs":{"level":1},"content":"Layouts acceptance page"},
 {"id":"b2","type":"paragraph","attrs":{},"content":"A page with a right sidebar, wide."}
]}
JSON
python3 - "$TMP/pagedoc.json" "$RUN_ID" > "$TMP/create.json" <<'PY'
import json, sys
print(json.dumps({"title": "Layouts acceptance page", "slug": "layouts-acceptance-page-" + sys.argv[2],
                  "content": open(sys.argv[1]).read(), "status": "draft", "type": "page"}))
PY
curl -sS -o "$TMP/page.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/posts" -d @"$TMP/create.json" > "$TMP/page.code"
check "create page" 201 "$(cat "$TMP/page.code")"
PAGE_ID="$(python3 -c "import json;print(json.load(open('$TMP/page.json'))['data']['id'])" 2>/dev/null || echo '')"
echo "  (page id $PAGE_ID)"
# _wl_layout is a JSON string in postmeta (05 §5).
curl -sS -o "$TMP/meta.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/posts/$PAGE_ID/meta" \
  -d '{"_wl_layout":"{\"layout\":\"page\",\"sidebar\":\"right\",\"width\":\"wide\"}"}' > "$TMP/meta.code"
check "set _wl_layout (right sidebar, wide)" 200 "$(cat "$TMP/meta.code")"
check_contains "meta read-back holds the layout choice" "$TMP/meta.json" 'sidebar'
curl -sS -o "$TMP/pub.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/posts/$PAGE_ID" -d '{"status":"publish"}' > "$TMP/pub.code"
check "publish page" 200 "$(cat "$TMP/pub.code")"

# Block theme (default) active: the page renders through its declared
# template, themed, with no undeclared-region flag.
curl -sS -o "$TMP/public-block.html" -w "%{http_code}" "$BASE/?p=$PAGE_ID" > "$TMP/public-block.code"
check "public page (block theme)" 200 "$(cat "$TMP/public-block.code")"
check_contains "public page renders the title (block theme)" "$TMP/public-block.html" 'Layouts acceptance page'
check_contains "public page links the theme stylesheet" "$TMP/public-block.html" '/theme.css?v='
check_contains "public page renders the template main" "$TMP/public-block.html" 'wp-block-group'
check_absent "no undeclared-region flag on the declared page layout" "$TMP/public-block.html" 'wordless-layout: undeclared region'

# --- (c) classic theme: the kernel layout shell ------------------------
# A style.css-only theme has no block templates, so finish_page falls
# back to layout_page — the diagram, rendered.
if python3 - "$TMP/classic.zip" <<'PY'
import zipfile, sys
css = """/*
Theme Name: Layouts Classic
Text Domain: layouts-classic
Version: 1.0.0
*/
body { margin: 0; }
"""
with zipfile.ZipFile(sys.argv[1], "w") as z:
    z.writestr("style.css", css)
PY
curl -sS -o "$TMP/classic.json" -w "%{http_code}" "${COOKIE_H[@]}" -X POST "$BASE/api/themes/import-classic" \
  -F "file=@$TMP/classic.zip;filename=layouts-classic.zip" > "$TMP/classic.code"
check "import classic theme" 201 "$(cat "$TMP/classic.code")"
CLASSIC_SLUG="$(python3 -c "import json;d=json.load(open('$TMP/classic.json')).get('data') or {};print(d.get('theme',{}).get('slug') or d.get('slug','layouts-classic'))" 2>/dev/null || echo layouts-classic)"
echo "  (classic slug $CLASSIC_SLUG)"
curl -sS -o "$TMP/act.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/themes/$CLASSIC_SLUG/activate" > "$TMP/act.code"
check "activate classic theme" 200 "$(cat "$TMP/act.code")"
curl -sS -o "$TMP/public.html" -w "%{http_code}" "${AUTH[@]}" "$BASE/?p=$PAGE_ID" > "$TMP/public.code"
check "public page (classic theme)" 200 "$(cat "$TMP/public.code")"
check_contains "layout shell class: right sidebar" "$TMP/public.html" 'wl-layout--sidebar-right'
check_contains "layout shell class: wide width" "$TMP/public.html" 'wl-layout--width-wide'
check_contains "layout shell renders the sidebar element" "$TMP/public.html" '<aside class="wl-sidebar"'
check_contains "layout shell marks the sidebar region" "$TMP/public.html" 'data-wl-region="sidebar-right"'
check_contains "layout shell marks the content region" "$TMP/public.html" 'data-wl-region="content"'
check_contains "layout shell marks the layout slug" "$TMP/public.html" 'data-wl-layout="page"'
check_contains "layout CSS has the 1024px desktop grid rule" "$TMP/public.html" '@media (min-width:1024px)'
check_contains "layout CSS grids content 2fr + sidebar 1fr" "$TMP/public.html" 'grid-template-columns:2fr 1fr'
check_contains "layout CSS caps the wide width (kernel default 1140px)" "$TMP/public.html" 'max-width:1140px'
curl -sS -o "$TMP/wl-client.js" -w "%{http_code}" "$BASE/wl-client.js" > "$TMP/wl-client.code"
check "GET /wl-client.js (the one external script)" 200 "$(cat "$TMP/wl-client.code")"
WLJS_SIZE="$(stat -c %s "$TMP/wl-client.js")"
python3 - "$TMP/public.html" "$TMP/layouts.json" "$WLJS_SIZE" <<'PY'
import json, re, sys
html = open(sys.argv[1]).read()
d = json.load(open(sys.argv[2]))["data"]
# Region order on the page must match the server diagram for the page
# layout PLUS the _wl_layout override (sidebar right, wide): the
# declared page layout has no sidebar; the override adds the
# sidebar-right cell after the content — exactly what the Writer
# Studio picker diagram shows for the same override.
order = re.findall(r'data-wl-region="([a-z-]+)"', html)
order = [r for r in order if r != "announcement"]
page = [l for l in d["layouts"] if l["slug"] == "page"][0]
diagram = [c["region"] for row in page["diagram"]["rows"] for c in row["cells"]]
assert diagram == ["header", "content", "footer"], diagram
assert order == ["header", "content", "sidebar-right", "footer"], f"page regions {order}"
# Phone-first: <aside> follows </main> in the DOM, so at phone width
# (base single column, no grid until 1024px) the sidebar sits below
# the content.
assert html.index("</main>") < html.index("<aside"), "sidebar must follow main in the DOM"
# Budgets (05 §11): public page < 300 KB; JS < 50 KB — the only
# external script is Kernel 3's /wl-client.js (~0.7 KB), measured
# below; the only inline script is the ~130 B PWA snippet.
size = len(html.encode())
assert size < 300_000, f"public page {size} B exceeds 300 KB"
srcs = re.findall(r'<script src="([^"]+)"', html)
assert srcs == ["/wl-client.js"], f"external scripts {srcs}"
js_size = int(sys.argv[3])
assert js_size < 50_000, f"/wl-client.js {js_size} B exceeds 50 KB"
print(f"diagram matches public page: {order}; page {size} B (<300 KB), JS /wl-client.js {js_size} B (<50 KB)")
PY
then PASS=$((PASS + 1)); echo "  ok  diagram matches public page, budgets hold (phone-first DOM order)"; else FAIL=$((FAIL + 1)); echo "  FAIL diagram/budget check on public page"; fi

# --- (d) header/footer builder -----------------------------------------
curl -sS -o "$TMP/hf.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/appearance/header-footer" \
  -d '{"menuLocation":"primary","showSearch":false,"buttons":[{"label":"Join the pack","url":"https://example.com/join"}],"announcementBar":{"text":"New: the Layouts issue is out","url":"https://example.com/layouts"}}' > "$TMP/hf.code"
check "PUT header/footer config" 200 "$(cat "$TMP/hf.code")"
check_contains "header/footer save returns the announcement" "$TMP/hf.json" 'New: the Layouts issue is out'
curl -sS -o "$TMP/public-hf.html" -w "%{http_code}" "${AUTH[@]}" "$BASE/?p=$PAGE_ID" > "$TMP/public-hf.code"
check "public page (header/footer set)" 200 "$(cat "$TMP/public-hf.code")"
check_contains "announcement bar renders" "$TMP/public-hf.html" 'New: the Layouts issue is out'
check_contains "header button renders" "$TMP/public-hf.html" 'Join the pack'
check_absent "search form gone when showSearch is false" "$TMP/public-hf.html" 'role="search"'
# A bad value is rejected with the field named; the good value stays.
curl -sS -o "$TMP/hfbad.json" -w "%{http_code}" "${AUTH[@]}" -X PUT "$BASE/api/appearance/header-footer" \
  -d '{"menuLocation":"sideways","showSearch":true,"buttons":[]}' > "$TMP/hfbad.code"
check "PUT header/footer (bad menuLocation rejected)" 400 "$(cat "$TMP/hfbad.code")"
check_contains "rejection names the field" "$TMP/hfbad.json" 'header_footer_bad_menuLocation'
curl -sS -o "$TMP/hf2.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/appearance/header-footer" > "$TMP/hf2.code"
check_contains "previous good header/footer value kept after rejection" "$TMP/hf2.json" 'New: the Layouts issue is out'

# --- (e) switch back to the default block theme -------------------------
curl -sS -o "$TMP/act2.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/themes/wordless-default/activate" > "$TMP/act2.code"
check "activate default block theme again" 200 "$(cat "$TMP/act2.code")"
curl -sS -o "$TMP/public-back.html" -w "%{http_code}" "${AUTH[@]}" "$BASE/?p=$PAGE_ID" > "$TMP/public-back.code"
check "public page (back on block theme)" 200 "$(cat "$TMP/public-back.code")"
check_contains "page still renders its title after the theme switch" "$TMP/public-back.html" 'Layouts acceptance page'
check_contains "page renders via its declared template, not the bare shell" "$TMP/public-back.html" 'wp-block-group'
check_absent "no undeclared-region flag after the switch back" "$TMP/public-back.html" 'wordless-layout: undeclared region'

# --- (f) undeclared region is flagged, not silently rendered ------------
# A copy of the default theme whose single.html references a "promo"
# template-part the single-post layout does not declare.
FLAG_DIR="$TMP/flag-theme"
cp -r "$ROOT/themes/wordless-default" "$FLAG_DIR"
if python3 - "$FLAG_DIR" <<'PY'
import sys
d = sys.argv[1]
css = open(d + "/style.css").read()
open(d + "/style.css", "w").write(css.replace("Theme Name: Wordless", "Theme Name: Layouts Flag").replace("Text Domain: wordless", "Text Domain: layouts-flag"))
single = open(d + "/templates/single.html").read()
open(d + "/templates/single.html", "w").write(single + '\n<!-- wp:template-part {"slug":"promo"} /-->\n')
open(d + "/parts/promo.html", "w").write('<div class="promo">Promo part, not a declared region.</div>\n')
PY
(cd "$FLAG_DIR" && zip -qr "$TMP/flag.zip" .)
curl -sS -o "$TMP/flag.json" -w "%{http_code}" "${COOKIE_H[@]}" -X POST "$BASE/api/themes/import" \
  -F "file=@$TMP/flag.zip;filename=layouts-flag.zip" > "$TMP/flag.code"
check "import flag theme (block)" 201 "$(cat "$TMP/flag.code")"
FLAG_SLUG="$(python3 -c "import json;d=json.load(open('$TMP/flag.json')).get('data') or {};print(d.get('theme',{}).get('slug') or d.get('slug','layouts-flag'))" 2>/dev/null || echo layouts-flag)"
echo "  (flag slug $FLAG_SLUG)"
curl -sS -o "$TMP/act3.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/themes/$FLAG_SLUG/activate" > "$TMP/act3.code"
check "activate flag theme" 200 "$(cat "$TMP/act3.code")"
python3 - "$TMP/pagedoc.json" "$RUN_ID" > "$TMP/create-post.json" <<'PY'
import json, sys
print(json.dumps({"title": "Layouts acceptance post", "slug": "layouts-acceptance-post-" + sys.argv[2],
                  "content": open(sys.argv[1]).read(), "status": "publish", "type": "post"}))
PY
curl -sS -o "$TMP/post.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/posts" -d @"$TMP/create-post.json" > "$TMP/post.code"
check "create published post (flag theme)" 201 "$(cat "$TMP/post.code")"
POST_ID2="$(python3 -c "import json;print(json.load(open('$TMP/post.json'))['data']['id'])" 2>/dev/null || echo '')"
curl -sS -o "$TMP/public-flag.html" -w "%{http_code}" "$BASE/?p=$POST_ID2" > "$TMP/public-flag.code"
check "public post (flag theme)" 200 "$(cat "$TMP/public-flag.code")"
check_contains "undeclared region is flagged in an HTML comment" "$TMP/public-flag.html" '<!-- wordless-layout: undeclared region "promo" in template "single.html" (layout "single-post") -->'
check_contains "flagged page still renders its title" "$TMP/public-flag.html" 'Layouts acceptance post'
# Back to the default theme so the local site is left sane.
curl -sS -o "$TMP/act4.json" -w "%{http_code}" "${AUTH[@]}" -X POST "$BASE/api/themes/wordless-default/activate" > "$TMP/act4.code"
check "activate default theme (cleanup)" 200 "$(cat "$TMP/act4.code")"

# --- (g) plugin layouts: register, hide, fallback -----------------------
# A fabricated active Market row (05 §9 proof — the Market plugin
# itself is built by another builder; this proves the registration
# hook + fallback rule end to end).
python3 > "$TMP/market.sql" <<'PY'
import json
manifest = {
    "slug": "market", "version": "3.0.0",
    "layouts": [{
        "slug": "storefront", "name": "Storefront", "kinds": ["product"],
        "regions": ["header", "content", "sidebar-right", "footer"],
        "grid": {"columns": 12, "gap": "1rem", "maxWidth": "720px", "wideMaxWidth": "1120px"},
        "breakpoints": {"phone": 0, "tablet": 640, "desktop": 1024},
        "width": "wide",
    }],
}
now = "2026-12-04 12:00:00"
esc = lambda s: "'" + s.replace("'", "''") + "'"
print("DELETE FROM wl_extension_instances WHERE site_id = 1 AND slug = 'market';")
print("INSERT INTO wl_extension_instances (site_id, slug, version, status, permissions_json, script_key, host_token_hash, token_epoch, dev_url, manifest_json, migrations_applied_json, templates_json, failure_reason, runtime_disabled, created_at, updated_at) VALUES (1, 'market', '3.0.0', 'active', '[]', '', '', 0, NULL, " + esc(json.dumps(manifest)) + ", '[]', '{}', NULL, 0, '" + now + "', '" + now + "');")
PY
"$WRANGLER" d1 execute DB --local --persist-to "$PERSIST" --file "$TMP/market.sql" >/dev/null
curl -sS -o "$TMP/layouts2.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/themes/layouts" > "$TMP/layouts2.code"
check "layouts API with Market active" 200 "$(cat "$TMP/layouts2.code")"
python3 - "$TMP/layouts2.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))["data"]
found = [l for l in d["pluginLayouts"] if l["slug"] == "storefront"]
assert found, "storefront not listed"
assert found[0]["source"] == "plugin", found[0]["source"]
assert found[0]["plugin"] == "market", found[0]["plugin"]
assert found[0]["fallbackInUse"] is False
print("plugin layout registered: storefront (market), source plugin")
PY
then PASS=$((PASS + 1)); echo "  ok  plugin layout registered on activation"; else FAIL=$((FAIL + 1)); echo "  FAIL plugin layout registration"; fi
# Deactivating (deleting the row) hides it.
cat > "$TMP/market-del.sql" <<'SQL'
DELETE FROM wl_extension_instances WHERE site_id = 1 AND slug = 'market';
SQL
"$WRANGLER" d1 execute DB --local --persist-to "$PERSIST" --file "$TMP/market-del.sql" >/dev/null
curl -sS -o "$TMP/layouts3.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/themes/layouts" > "$TMP/layouts3.code"
if python3 - "$TMP/layouts3.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))["data"]
assert not [l for l in d["pluginLayouts"] if l.get("plugin") == "market"], "market layouts still listed after deactivation"
print("market layouts hidden after deactivation")
PY
then PASS=$((PASS + 1)); echo "  ok  plugin layout hidden on deactivation"; else FAIL=$((FAIL + 1)); echo "  FAIL plugin layout still listed after deactivation"; fi
# An active Market row with NO layouts: the kernel Storefront
# fallback is listed and flagged, because the theme has no layout
# for the "product" kind.
if python3 > "$TMP/market-nolayout.sql" <<'PY'
manifest = {"slug": "market", "version": "3.0.0"}
now = "2026-12-04 12:00:00"
esc = lambda s: "'" + s.replace("'", "''") + "'"
import json
print("DELETE FROM wl_extension_instances WHERE site_id = 1 AND slug = 'market';")
print("INSERT INTO wl_extension_instances (site_id, slug, version, status, permissions_json, script_key, host_token_hash, token_epoch, dev_url, manifest_json, migrations_applied_json, templates_json, failure_reason, runtime_disabled, created_at, updated_at) VALUES (1, 'market', '3.0.0', 'active', '[]', '', '', 0, NULL, " + esc(json.dumps(manifest)) + ", '[]', '{}', NULL, 0, '" + now + "', '" + now + "');")
PY
"$WRANGLER" d1 execute DB --local --persist-to "$PERSIST" --file "$TMP/market-nolayout.sql" >/dev/null
curl -sS -o "$TMP/layouts4.json" -w "%{http_code}" "${AUTH[@]}" "$BASE/api/themes/layouts" > "$TMP/layouts4.code"
python3 - "$TMP/layouts4.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))["data"]
# The kernel fallback slug follows the "{plugin}-fallback"
# convention (05 §9); its name is "Storefront (Market fallback)".
found = [l for l in d["pluginLayouts"] if l["slug"] == "market-fallback"]
assert found, "market-fallback not listed"
assert found[0]["source"] == "fallback", found[0]["source"]
assert found[0]["fallbackInUse"] is True
assert "Storefront" in found[0]["name"], found[0]["name"]
assert "product" in found[0]["kinds"]
print("fallback in use: market-fallback (Storefront), source fallback, fallbackInUse true")
PY
then PASS=$((PASS + 1)); echo "  ok  plugin fallback layout listed and flagged"; else FAIL=$((FAIL + 1)); echo "  FAIL plugin fallback layout"; fi
cat > "$TMP/market-restore.sql" <<'SQL'
DELETE FROM wl_extension_instances WHERE site_id = 1 AND slug = 'market';
INSERT INTO wl_extension_instances (site_id, slug, version, status, permissions_json, script_key, host_token_hash, token_epoch, dev_url, manifest_json, migrations_applied_json, templates_json, failure_reason, runtime_disabled, created_at, updated_at) VALUES (1, 'market', '1.0.0', 'active', '[]', '', '', 0, NULL, '', '[]', '{}', NULL, 0, '2026-12-04T00:00:00Z', '2026-12-04T00:00:00Z');
SQL
"$WRANGLER" d1 execute DB --local --persist-to "$PERSIST" --file "$TMP/market-restore.sql" >/dev/null

# --- admin build: the picker + diagram ship -----------------------------
# (The admin is code-split: grep every built chunk, not just the first.)
if grep -qF '.layout-diagram' "$ROOT"/admin/dist/admin/assets/*.css; then
  PASS=$((PASS + 1)); echo "  ok  built CSS has the layout diagram"
else
  FAIL=$((FAIL + 1)); echo "  FAIL built CSS has the layout diagram"
fi
if grep -qF 'layout-diagram' "$ROOT"/admin/dist/admin/assets/*.js; then
  PASS=$((PASS + 1)); echo "  ok  built JS ships the layout picker"
else
  FAIL=$((FAIL + 1)); echo "  FAIL built JS ships the layout picker"
fi

echo
echo "== Layouts acceptance: $PASS passed, $FAIL failed =="
rm -rf "$TMP"
if [ "${1:-}" = "--keep" ]; then
  echo "Leaving wrangler dev running (PID $DEV_PID) on :$PORT"
  trap - EXIT
else
  cleanup
fi
[ "$FAIL" -eq 0 ]
