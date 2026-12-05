#!/usr/bin/env node
/**
 * WORDLESS v2.0 deploy guard (Phase P5; converter split added 2026-11-20).
 *
 * Usage (from the wordless-rust directory):
 *   npm run deploy:staging      deploy to staging
 *   npm run deploy:production   deploy to production
 *   node scripts/deploy.mjs --env staging --confirm [--paid]
 *
 * Deliberately refuses to deploy without ALL of:
 *   1. --env staging|production (the top-level config carries local-dev
 *      placeholder ids — deploying it anywhere would be wrong), and
 *   2. --confirm (a plain `npm run deploy` never deploys), and
 *   3. a successful `wrangler whoami` (proves a Cloudflare login exists), and
 *   4. a real database_id in the chosen [env.*] block (not the placeholder).
 *
 * Before touching Cloudflare it runs the pre-deploy checks: the full
 * cargo test suite, the golden-site oracle, ALL SIX Rust/WASM builds,
 * and the WASM SIZE GATE for all six Workers — Cloudflare allows a
 * 64 MiB uncompressed script per Worker on Free and Paid alike
 * (changelog 2026-09-04; the old 3 MiB cap is gone, gate updated
 * 2026-12-04). The size decision was resolved by the converter split
 * (2026-11-20) and the social+Woo split the same day, and the school
 * split later the same day, and the SEO split later the same
 * day: the PHP → TypeScript engine + Elementor renderer run in
 * their own Worker (wordless-converter), social networking in
 * wordless-social, WooCommerce in wordless-woocommerce, the school
 * portal + CBT in wordless-school, and the SEO Engine in
 * wordless-seo, each bound to the main Worker as a service
 * binding. --paid is still accepted for CLI compatibility but no
 * longer raises the size limit: since 2026-09-04 both Free and Paid
 * allow 64 MiB uncompressed per Worker. See
 * docs/cutover-runbook.md prerequisite 1.
 *
 * Then: remote D1 migrations for that environment (0011_p3.sql,
 * 0012 (P6 extensions), 0013 (P7 social), 0014 (P8 Woo) and 0015
 * (P9 school) and 0016 (P10 SEO audit runs) are new on top of
 * a v1 database — the upgrade path rehearsed locally in
 * tests/parity/rollback.mjs) → deploy SOCIAL, then WOO, then
 * SCHOOL, then SEO, then the CONVERTER (`wrangler deploy
 * --env <name>` from each sub-worker crate, which binds the service
 * name wordless-<name>-<env>) → deploy the MAIN Worker → verify
 * /api/health on the main URL and /__social/health, /__woo/health,
 * /__school/health, /__seo/health, /__convert/health on the
 * sub-worker URLs, and print them all.
 *
 * No credentials are read, stored or printed. Never run this from the
 * development VM — there are no Cloudflare credentials there by design;
 * deployment runs from the user's own machine.
 */
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const ARGS = process.argv.slice(2);
const KNOWN_ENVS = new Set(["staging", "production"]);
const FREE_LIMIT = 64 * 1024 * 1024; // Cloudflare Workers: 64 MiB uncompressed script, Free and Paid (changelog 2026-09-04)
const PAID_LIMIT = 64 * 1024 * 1024; // --paid kept for CLI compatibility; it no longer raises the limit above 64 MiB
const MAIN_WASM = "crates/wordless-worker/build/index_bg.wasm";
const CONVERTER_WASM = "crates/wordless-converter/build/index_bg.wasm";
const SOCIAL_WASM = "crates/wordless-social-worker/build/index_bg.wasm";
const WOO_WASM = "crates/wordless-woocommerce-worker/build/index_bg.wasm";
const SCHOOL_WASM = "crates/wordless-school-worker/build/index_bg.wasm";
const SEO_WASM = "crates/wordless-seo-worker/build/index_bg.wasm";
const PLACEHOLDER_ID = "00000000-0000-0000-0000-000000000000";

function fail(msg) {
  console.error(`\n  ✗ ${msg}`);
  process.exit(1);
}
function ok(msg) {
  console.log(`  ✓ ${msg}`);
}
function log(msg = "") {
  console.log(msg);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** GET a health URL, retrying while the new version propagates to the
 * edge. `wrangler deploy` returns as soon as the upload succeeds, but
 * the new version can take seconds to go live on workers.dev — a
 * single immediate fetch 404s on a fresh deploy (staging run #4,
 * 2026-11-21: GET /api/health returned 404 once, then served 200
 * seconds later with no code change; all six health endpoints were
 * verified live afterwards). Retries every 5s for ~90s, then fails
 * with the caller's message. `label` is the short name used in the
 * log lines ("Main", "Converter", "social", ...). */
const HEALTH_ATTEMPTS = 18;
const HEALTH_DELAY_MS = 5000;
async function checkHealth(url, label, failMsg) {
  for (let i = 1; i <= HEALTH_ATTEMPTS; i++) {
    try {
      const res = await fetch(url);
      if (res.ok) {
        ok(`${label} health check passed: GET ${url} returned 200${i > 1 ? ` (attempt ${i}/${HEALTH_ATTEMPTS})` : ""}`);
        return;
      }
      log(`  … ${label} health check returned ${res.status} (attempt ${i}/${HEALTH_ATTEMPTS}); retrying…`);
    } catch (e) {
      log(`  … ${label} health check unreachable (${e.message}) (attempt ${i}/${HEALTH_ATTEMPTS}); retrying…`);
    }
    if (i < HEALTH_ATTEMPTS) await sleep(HEALTH_DELAY_MS);
  }
  fail(`${label} health check failed: ${failMsg}`);
}

/** Quote one argument for a Windows shell command line (MSVC rules). */
function quoteArg(arg) {
  if (arg === "") return '""';
  if (!/[\s"]/.test(arg)) return arg;
  let out = '"';
  let backslashes = 0;
  for (const ch of arg) {
    if (ch === "\\") { backslashes++; continue; }
    if (ch === '"') { out += "\\".repeat(backslashes * 2 + 1) + '"'; backslashes = 0; continue; }
    out += "\\".repeat(backslashes) + ch;
    backslashes = 0;
  }
  out += "\\".repeat(backslashes * 2) + '"';
  return out;
}

/** Fail fast when Wrangler is not installed locally: without it `npx`
 * tries to download wrangler, which fails confusingly (EPIPE) in
 * restricted environments. Run `npm install` in this directory first. */
function requireWrangler() {
  const bin = join(ROOT, "node_modules", ".bin", process.platform === "win32" ? "wrangler.cmd" : "wrangler");
  if (!existsSync(bin)) {
    fail("Wrangler is not installed in this directory. Run `npm install` here first (it installs wrangler 4.165.0 as a project dependency).");
  }
}

function run(cmd, args, { stdio = "pipe", cwd = ROOT } = {}) {
  // On Windows, npm/npx are .cmd shims and Node cannot spawn them without
  // a shell (ENOENT for `npm`, EINVAL for `npm.cmd` — confirmed on a real
  // Windows install for the v1 installer). Run through cmd.exe on Windows,
  // quoting arguments first: with shell:true Node concatenates args
  // unescaped, so values with spaces (e.g. Windows paths) need quoting.
  // Cargo lives in ~/.cargo/bin on Unix (rustup) — prepend it so the
  // script works from a plain shell — and point TMPDIR at a real
  // directory: /tmp is a 512 MB tmpfs on the development VM and cargo
  // builds spill over it. Both are harmless on Windows (rustup puts
  // cargo on PATH there; TMPDIR is ignored).
  const home = process.env.HOME ?? process.env.USERPROFILE ?? "";
  const env = {
    ...process.env,
    PATH: `${home}/.cargo/bin:${process.env.PATH ?? ""}`,
    TMPDIR: `${home}/.tmp-cargo`,
  };
  const useShell = process.platform === "win32";
  const finalArgs = useShell ? args.map(quoteArg) : args;
  const result = spawnSync(cmd, finalArgs, { cwd, stdio, encoding: "utf8", shell: useShell, env });
  return { ok: result.status === 0, code: result.status ?? 1, stdout: result.stdout ?? "", stderr: result.stderr ?? "" };
}

/** Read a --flag value (or null when absent). */
function flag(name) {
  const i = ARGS.indexOf(name);
  return i >= 0 && i + 1 < ARGS.length ? ARGS[i + 1] : null;
}

async function main() {
  if (ARGS.includes("--help") || ARGS.includes("-h")) {
    log("Usage: npm run deploy:staging | npm run deploy:production");
    log("  node scripts/deploy.mjs --env staging|production --confirm [--paid]");
    log("  --paid is accepted for compatibility but no longer changes the");
    log("  size limit: the 64 MiB limit applies to EACH Worker and an oversize");
    log("  build is refused. Deploys the social, Woo, school, and converter Workers");
    log("  first, then the main Worker. Pre-deploy checks (cargo tests + all five WASM builds +");
    log("  size gates) run first. Requires a Cloudflare login (`npx wrangler login`) first.");
    return;
  }
  requireWrangler();
  const env = flag("--env");
  if (env === null || !KNOWN_ENVS.has(env)) {
    fail(
      "Refusing to deploy: --env staging|production is required\n" +
        "  npm run deploy:staging\n" +
        "  npm run deploy:production\n" +
        "  (The top-level wrangler.toml carries local-dev placeholder ids.)",
    );
  }
  if (!ARGS.includes("--confirm")) {
    fail(
      "Refusing to deploy: re-run with --confirm\n" +
        `  npm run deploy:${env}\n` +
        "  (A plain `npm run deploy` never deploys.)",
    );
  }
  const paid = ARGS.includes("--paid");
  const limit = paid ? PAID_LIMIT : FREE_LIMIT;
  const envArgs = ["--env", env];

  log(`  Deploying v2.0.0 to environment: ${env} (64 MiB limit per Worker)`);

  log("\n  0. Pre-deploy checks (cargo tests + golden sites + admin SPA + all six WASM builds + size gates)");
  // v3 PWA icons: pwa.rs embeds icon-192.png / icon-512.png via
  // include_bytes!, and the PNGs are generated (not committed — the
  // snapshot push handles text only), so a fresh clone / CI runner
  // has no icons until they are generated. Generate them here first
  // (pure-stdlib, deterministic) so `cargo test` can compile.
  let r = run("python3", ["scripts/gen-pwa-icons.py"], { stdio: "inherit" });
  if (!r.ok) fail("`python3 scripts/gen-pwa-icons.py` failed. Fix the icon generator and retry.");
  ok("PWA icons generated");
  // v3 Azuranook theme assets: registry.rs embeds the theme's fonts +
  // header logo via include_bytes!, and the binaries are not committed
  // (the snapshot push handles text only), so a fresh clone / CI runner
  // has no asset files until they are fetched. Download them here first
  // (pure-stdlib, deterministic, SHA256-verified) so `cargo test` can compile.
  r = run("python3", ["scripts/fetch-azuranook-assets.py"], { stdio: "inherit" });
  if (!r.ok) fail("`python3 scripts/fetch-azuranook-assets.py` failed. Fix the asset fetcher and retry.");
  ok("Azuranook theme assets fetched");
  r = run("cargo", ["test", "--workspace", "--lib"], { stdio: "inherit" });
  if (!r.ok) fail("`cargo test --workspace --lib` failed. Fix the failing tests before deploying.");
  ok("Cargo tests pass");
  // v3 P1: the golden-site oracle (tests/golden) runs before any deploy —
  // a release that changes a golden page, API response or document
  // without an approved snapshot update fails here, not on staging.
  r = run("npm", ["run", "test:golden"], { stdio: "inherit" });
  if (!r.ok) fail("`npm run test:golden` failed. Fix the failing golden check (or approve a snapshot change and record it in tests/golden/snapshots/CHANGES.md) before deploying.");
  ok("Golden-site tests pass");
  // The main Worker's wrangler.toml serves the React admin from admin/dist
  // ([assets] directory). admin/dist is gitignored build output, so a fresh
  // clone does not have it and the deploy fails with "assets.directory ...
  // does not exist". Build it here so deploys work from a fresh clone.
  r = run("bash", ["scripts/build-admin.sh"], { stdio: "inherit" });
  if (!r.ok) fail("`bash scripts/build-admin.sh` failed (on Windows: run from Git Bash, or add it to PATH). Fix the build errors and retry.");
  ok("Admin SPA build passed");
  r = run("bash", ["scripts/build-worker.sh"], { stdio: "inherit" });
  if (!r.ok) fail("`bash scripts/build-worker.sh` failed (on Windows: run from Git Bash, or add it to PATH). Fix the build errors and retry.");
  ok("Main WASM build passed");
  r = run("bash", ["scripts/build-converter.sh"], { stdio: "inherit" });
  if (!r.ok) fail("`bash scripts/build-converter.sh` failed. Fix the build errors and retry.");
  ok("Converter WASM build passed");
  r = run("bash", ["scripts/build-social.sh"], { stdio: "inherit" });
  if (!r.ok) fail("`bash scripts/build-social.sh` failed. Fix the build errors and retry.");
  ok("Social WASM build passed");
  r = run("bash", ["scripts/build-woo.sh"], { stdio: "inherit" });
  if (!r.ok) fail("`bash scripts/build-woo.sh` failed. Fix the build errors and retry.");
  ok("Woo WASM build passed");
  r = run("bash", ["scripts/build-school.sh"], { stdio: "inherit" });
  if (!r.ok) fail("`bash scripts/build-school.sh` failed. Fix the build errors and retry.");
  ok("School WASM build passed");
  r = run("bash", ["scripts/build-seo.sh"], { stdio: "inherit" });
  if (!r.ok) fail("`bash scripts/build-seo.sh` failed. Fix the build errors and retry.");
  ok("SEO WASM build passed");
  // Size gate: EACH Worker must fit the limit on its own.
  for (const [label, wasmPath] of [["main", MAIN_WASM], ["converter", CONVERTER_WASM], ["social", SOCIAL_WASM], ["woo", WOO_WASM], ["school", SCHOOL_WASM], ["seo", SEO_WASM]]) {
    let wasmBytes;
    try {
      wasmBytes = statSync(`${ROOT}/${wasmPath}`).size;
    } catch {
      fail(`Build produced no ${wasmPath}. The build script or wrangler.toml [build] command is broken.`);
    }
    if (wasmBytes > limit) {
      fail(
        `WASM size gate (${label}): ${wasmPath} is ${wasmBytes.toLocaleString("en-US")} bytes, over the 64 MiB limit (${limit.toLocaleString("en-US")} bytes).\n` +
          "  Resolve the size problem first (docs/cutover-runbook.md prerequisite 1):\n" +
          "    - wasm-opt -Oz (binaryen) — run 'npm install' (binaryen is a devDependency) then rebuild; or\n" +
          "    - move more code out of the oversize Worker (the conversion engine was already split out 2026-11-20); or\n" +
          "    - split more code out of the oversize Worker (the conversion engine was already split out 2026-11-20).",
      );
    }
    ok(`${label} WASM size ${wasmBytes.toLocaleString("en-US")} bytes is within the 64 MiB limit`);
  }

  log("\n  1. Environment configuration check");
  const toml = readFileSync(`${ROOT}/wrangler.toml`, "utf8");
  // The env's configuration spans its [env.X] header plus its [[env.X.*]]
  // subsections, up to the next [env.Y] header (or end of file).
  const envBlock = toml.split(`[env.${env}]`)[1]?.split("\n[env.")[0] ?? "";
  // P5 guard-test catch: env sections use REPLACE-ME, not the zero UUID
  // the top-level placeholder uses — reject both (and a missing id).
  if (
    !envBlock.includes("database_id") ||
    envBlock.includes("REPLACE-ME") ||
    envBlock.includes(PLACEHOLDER_ID)
  ) {
    fail(
      `wrangler.toml [env.${env}] still carries a placeholder database_id.\n` +
        "  Fill in the real ids first (docs/cutover-runbook.md step 2):\n" +
        `  staging: create wordless-staging D1/R2/KV and paste their ids;\n` +
        "  production: the SAME D1 id, R2 bucket and KV namespace as the live v1 worker.",
    );
  }
  ok(`[env.${env}] has a real database_id`);
  // The converter Worker is stateless (no D1/R2), but its [env.*] must
  // still name the service the main Worker's binding points at.
  const converterToml = readFileSync(`${ROOT}/crates/wordless-converter/wrangler.toml`, "utf8");
  if (!converterToml.includes(`[env.${env}]`) || converterToml.includes("REPLACE-ME")) {
    fail(`crates/wordless-converter/wrangler.toml has no clean [env.${env}] section. Fill in the converter's service name for ${env} first.`);
  }
  ok(`converter wrangler.toml has a clean [env.${env}] section`);
  for (const [label, tomlPath] of [["social", `${ROOT}/crates/wordless-social-worker/wrangler.toml`], ["woo", `${ROOT}/crates/wordless-woocommerce-worker/wrangler.toml`], ["school", `${ROOT}/crates/wordless-school-worker/wrangler.toml`], ["seo", `${ROOT}/crates/wordless-seo-worker/wrangler.toml`]]) {
    const subToml = readFileSync(tomlPath, "utf8");
    // Scope the check to this env's block (same as the main wrangler.toml
    // check above): the OTHER env's placeholders — e.g. production's
    // REPLACE-ME while deploying staging — must not fail this deploy.
    const subEnvBlock = subToml.split(`[env.${env}]`)[1]?.split("\n[env.")[0] ?? "";
    if (!subEnvBlock || subEnvBlock.includes("REPLACE-ME") || subEnvBlock.includes(PLACEHOLDER_ID)) {
      fail(`${tomlPath} has no clean [env.${env}] section. Fill in the ${label} Worker's database_id for ${env} first.`);
    }
    ok(`${label} wrangler.toml has a clean [env.${env}] section`);
  }

  log("\n  2. Cloudflare login check");
  const whoami = run("npx", ["wrangler", "whoami"]);
  // P5 guard-test catch: `wrangler whoami` exits 0 even when NOT
  // authenticated — it just prints "You are not authenticated." Trust
  // the output: a real login prints an Account ID line.
  const authed =
    whoami.ok &&
    /account id/i.test(whoami.stdout) &&
    !/not authenticated/i.test(whoami.stdout);
  if (!authed) {
    fail("Not logged in to Cloudflare (`wrangler whoami` shows no authenticated account). Run `npx wrangler login` first — official browser OAuth, never paste a token here.");
  }
  ok(`Logged in to Cloudflare:\n${whoami.stdout.trim().split("\n").map((l) => `     ${l}`).join("\n")}`);

  log(`\n  3. Remote D1 migrations (${env})`);
  r = run("npx", ["wrangler", "d1", "migrations", "apply", "DB", "--remote", ...envArgs], { stdio: "inherit" });
  if (!r.ok) fail("Remote D1 migrations failed. Check the output above.");
  ok("Remote D1 migrations applied (on a v1 database 0011_p3.sql, 0012 (P6), 0013 (P7), 0014 (P8), 0015 (P9 school) and 0016 (P10 SEO audit runs) are new)");

  // Social, Woo, school, SEO, then converter FIRST: the main
  // Worker's SOCIAL / WOO / SCHOOL / SEO / CONVERTER service
  // bindings resolve to wordless-<name>-<env>, so each target must
  // exist before the main Worker deploys. Social, Woo, school and
  // SEO share the main Worker's D1 — the main Worker still runs all
  // migrations (their wrangler.tomls declare no migrations_dir), so
  // deploy order among the sub-workers does not matter, only that
  // all five precede main.
  let socialUrl = null;
  let wooUrl = null;
  let schoolUrl = null;
  let seoUrl = null;
  for (const [label, dir] of [["social", "wordless-social-worker"], ["woo", "wordless-woocommerce-worker"], ["school", "wordless-school-worker"], ["seo", "wordless-seo-worker"]]) {
    log(`\n  4. Deploy ${label} (${env})`);
    r = run("npx", ["wrangler", "deploy", ...envArgs], { cwd: `${ROOT}/crates/${dir}` });
    if (!r.ok) {
      // The deploy runs with piped stdio, so wrangler's own error is
      // captured, not printed — print it here or the failure is
      // undiagnosable (staging run #3: school failed with no error).
      if (r.stdout) console.error(r.stdout);
      if (r.stderr) console.error(r.stderr);
      fail(`"wrangler deploy" (${label}) failed. See the wrangler output above.`);
    }
    const subUrlMatch = (r.stdout + r.stderr).match(/https:\/\/[A-Za-z0-9-]+\.[A-Za-z0-9-]+\.workers\.dev/);
    if (!subUrlMatch) {
      fail(`${label} deploy reported success but no workers.dev URL was found in the output. Run \`npx wrangler deploy\` in crates/${dir} and check the printed URL.`);
    }
    ok(`${label} deployed to ${subUrlMatch[0]}`);
    if (label === "social") socialUrl = subUrlMatch[0];
    else if (label === "woo") wooUrl = subUrlMatch[0];
    else if (label === "school") schoolUrl = subUrlMatch[0];
    else seoUrl = subUrlMatch[0];
  }
  log(`\n  5. Deploy converter (${env})`);
  r = run("npx", ["wrangler", "deploy", ...envArgs], { cwd: `${ROOT}/crates/wordless-converter` });
  if (!r.ok) {
    if (r.stdout) console.error(r.stdout);
    if (r.stderr) console.error(r.stderr);
    fail("`wrangler deploy` (converter) failed. See the wrangler output above.");
  }
  const converterUrlMatch = (r.stdout + r.stderr).match(/https:\/\/[A-Za-z0-9-]+\.[A-Za-z0-9-]+\.workers\.dev/);
  const converterUrl = converterUrlMatch ? converterUrlMatch[0] : null;
  if (!converterUrl) {
    fail("Converter deploy reported success but no workers.dev URL was found in the output. Run `npx wrangler deploy` in crates/wordless-converter and check the printed URL.");
  }
  ok(`Converter deployed to ${converterUrl}`);

  log(`\n  6. Deploy main (${env})`);
  r = run("npx", ["wrangler", "deploy", ...envArgs]);
  if (!r.ok) {
    if (r.stdout) console.error(r.stdout);
    if (r.stderr) console.error(r.stderr);
    fail("`wrangler deploy` (main) failed. See the wrangler output above.");
  }
  const urlMatch = (r.stdout + r.stderr).match(/https:\/\/[A-Za-z0-9-]+\.[A-Za-z0-9-]+\.workers\.dev/);
  const url = urlMatch ? urlMatch[0] : null;
  if (!url) {
    fail("Main deploy reported success but no workers.dev URL was found in the output. Run `npx wrangler deploy` and check the printed URL.");
  }
  ok(`Main deployed to ${url}`);

  log("\n  7. Verify");
  await checkHealth(
    `${url}/api/health`,
    "Main",
    `GET ${url}/api/health did not return 200 after ${HEALTH_ATTEMPTS} attempts (~90s). The deploy may be broken — check the dashboard and roll back if needed.`,
  );
  await checkHealth(
    `${converterUrl}/__convert/health`,
    "Converter",
    `GET ${converterUrl}/__convert/health did not return 200 after ${HEALTH_ATTEMPTS} attempts (~90s). The main Worker will fail conversion jobs — check the dashboard and roll back if needed.`,
  );
  for (const [label, url2, path] of [["social", socialUrl, "/__social/health"], ["woo", wooUrl, "/__woo/health"], ["school", schoolUrl, "/__school/health"], ["seo", seoUrl, "/__seo/health"]]) {
    await checkHealth(
      `${url2}${path}`,
      label,
      `GET ${url2}${path} did not return 200 after ${HEALTH_ATTEMPTS} attempts (~90s). The main Worker will fail ${label} routes — check the dashboard and roll back if needed.`,
    );
  }

  log(`\n  Done. Next: the verification + soak checklist in docs/cutover-runbook.md (step ${env === "staging" ? "5" : "7"}).`);
  log(`  Rollback, if anything is wrong: npx wrangler rollback --env ${env} (main) and the same in crates/wordless-social-worker (social), crates/wordless-woocommerce-worker (woo), crates/wordless-school-worker (school), crates/wordless-seo-worker (seo), and crates/wordless-converter (converter).`);
}

main();
