#!/usr/bin/env bash
# WORDLESS v2 — build the Rust worker (WASM + JS entry) via worker-build.
#
# MUST run from the crate directory: worker-build 0.9.0 resolves its
# staging/output paths relative to the crate root. Invoking it with a PATH
# argument from the workspace root breaks its staging flow — the wasm pkg
# lands in the real out_dir while the shim step looks for staging/index.js
# and fails with a bare "No such file or directory". (Found 2026-11-19.)
set -euo pipefail
# Resolve the script's own directory BEFORE the cd below (dirname is
# relative to the caller's cwd; after cd it no longer resolves).
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR/../crates/wordless-worker"

# Toolchain: worker 0.9.0 + worker-build 0.9.0 (see Cargo.toml note — the
# doc §2 pinned worker 0.5, but worker-build 0.9 requires worker >= 0.9).
# worker-build 0.9.0's pinned wasm-bindgen CLI is 0.2.130, exactly the
# workspace version.
#
# VM-only workarounds (2026-11-19): this VM cannot download from GitHub
# releases or the npm registry (TLS "UnknownIssuer"), so worker-build's
# pinned wasm-bindgen CLI and esbuild are supplied from local installs
# when present. On a normal machine these overrides are unset and
# worker-build downloads its own tools.
if [ -z "${WASM_BINDGEN_BIN:-}" ] && [ -x "$HOME/.cargo-wb01/bin/wasm-bindgen" ]; then
  export WASM_BINDGEN_BIN="$HOME/.cargo-wb01/bin/wasm-bindgen"
fi
if [ -z "${ESBUILD_BIN:-}" ]; then
  if command -v esbuild >/dev/null 2>&1; then
    export ESBUILD_BIN="esbuild"
  elif [ -x "$HOME/workspace/wordless/wordless-cms/node_modules/.bin/esbuild" ]; then
    # The v1 repo's Vite dependency ships esbuild 0.28.2 — the version
    # worker-build 0.9.0 expects. Read-only reuse; nothing is installed.
    export ESBUILD_BIN="$HOME/workspace/wordless/wordless-cms/node_modules/.bin/esbuild"
  fi
fi

# CI / clean checkout: worker-build 0.9.0 is a required toolchain step
# (docs/cutover-runbook.md prerequisites, docs/DEPLOYMENT.md), but the
# workflow installs Rust and wasm-pack only — not worker-build. Install
# it once if it is missing (cargo install puts it in ~/.cargo/bin).
# Machines that already have it (user's Windows box, this VM) skip this.
if ! command -v worker-build >/dev/null 2>&1; then
  echo "worker-build not found; installing worker-build 0.9.0 (one-time)..."
  cargo install worker-build --version 0.9.0
  export PATH="$HOME/.cargo/bin:$PATH"
fi

# --no-opt: worker-build's own wasm-opt download is skipped; we run
# wasm-opt ourselves below (binaryen is a project devDependency, so it is
# present after `npm install` on any machine — including this VM, where the
# npm registry works even though direct GitHub-release downloads do not).
# wasm-opt needs the wasm-bindgen exception-handling / bulk-memory feature
# flags: without them it rejects the module (try_table / memory.copy).
# Measured 2026-11-19 on the P5 build (3,328,519 bytes):
#   -Oz 2,906,063 (-12.7%) | -Os 3,007,454 | -O3 3,067,749. -Oz wins
#   and is the default. The pass adds ~90 s to the build; skip it only
#   with WORDLESS_NO_WASM_OPT=1.
# Size gate (integration pass, 2026-12-04): the real Cloudflare
# Workers limit is 64 MiB (67,108,864 B — changelog 2026-09-04).
# The gate used to enforce the old smaller limit and failed the
# build at ~3.9 MB; the main worker is ~3,908,850 B optimized (P3),
# 6.1% of the real limit.
worker-build --release --no-opt

# wasm-opt -Oz (size reduction, 64 MiB Cloudflare gate). Resolves in order:
#   $WASM_OPT_BIN, <workspace>/node_modules/.bin/wasm-opt, system wasm-opt.
WASM_OPT_BIN="${WASM_OPT_BIN:-}"
if [ -z "$WASM_OPT_BIN" ]; then
  for candidate in \
    "$SCRIPT_DIR/../node_modules/.bin/wasm-opt" \
    "$(command -v wasm-opt || true)"; do
    if [ -n "$candidate" ] && [ -x "$candidate" ]; then
      WASM_OPT_BIN="$candidate"
      break
    fi
  done
fi
WASM_OUT="build/index_bg.wasm"
if [ -n "${WORDLESS_NO_WASM_OPT:-}" ]; then
  echo "build-worker: WORDLESS_NO_WASM_OPT=1 — skipping wasm-opt (build will be unoptimized; the 64 MiB gate is not checked on an unoptimized build)"
elif [ -z "$WASM_OPT_BIN" ]; then
  echo "build-worker: WARNING — wasm-opt not found; WASM is unoptimized and larger than the optimized build (still far under the 64 MiB Cloudflare limit)." >&2
  echo "build-worker: run 'npm install' (binaryen is a devDependency) or set WASM_OPT_BIN." >&2
else
  BEFORE_BYTES="$(stat -c %s "$WASM_OUT")"
  "$WASM_OPT_BIN" \
    --enable-exception-handling --enable-bulk-memory \
    --enable-nontrapping-float-to-int --enable-sign-ext --enable-multivalue \
    --enable-reference-types --enable-simd --enable-tail-call --enable-gc \
    --enable-extended-const \
    --enable-strings --enable-multimemory --enable-mutable-globals \
    --enable-bulk-memory-opt \
    -Oz "$WASM_OUT" -o "$WASM_OUT.opt"
  mv "$WASM_OUT.opt" "$WASM_OUT"
  AFTER_BYTES="$(stat -c %s "$WASM_OUT")"
  echo "build-worker: wasm-opt -Oz: $BEFORE_BYTES -> $AFTER_BYTES bytes (limit 67108864)"
  if [ "$AFTER_BYTES" -gt 67108864 ]; then
    echo "build-worker: ERROR — optimized WASM ($AFTER_BYTES bytes) still exceeds the 64 MiB Cloudflare limit (67108864)." >&2
    exit 1
  fi
fi
