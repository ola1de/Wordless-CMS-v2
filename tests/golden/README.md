# Golden-site tests (WORDLESS v3 P0)

The test oracle (proposal p. 3): four fixed golden sites — a blog, a school,
a shop, a portfolio — whose rendered pages, API responses and exports are
snapshotted on every release. If a change alters a golden page without an
approved reason, the release fails.

## Run

```sh
node tests/golden/run.mjs            # run, exit 1 on any failure
UPDATE_SNAPSHOTS=1 node tests/golden/run.mjs   # regenerate snapshots (approved change only)
npm run test:golden                  # same as the first line
```

No dependencies, no network, no deploy, no Cloudflare account. Plain
Node >= 20. Runs in under a second.

## Files

| File | What it is |
|---|---|
| `run.mjs` | Entry point. Validates, renders, compares, budgets, reports counts. |
| `validate.mjs` | Executable form of the P0 contracts: manifest (§02), theme (§03), document (§04). The Rust kernel must enforce the same rules at the API boundary in P1/P2. |
| `render.mjs` | Reference block→HTML renderer + page assembly. A test oracle, not the product renderer — the P1/P2 Rust renderer must produce the same HTML for the same fixtures. |
| `budgets.mjs` | Budget checks on transferred bytes (proposal p. 12). |
| `gen-fixtures.mjs` | Generates `fixtures/*.json` deterministically from one shared token set. Edit this, then re-run it. |
| `fixtures/*.json` | The four golden sites: theme, manifest, documents, API envelope, asset sizes, real copy. |
| `snapshots/*` | Stored expected outputs: `-home.html`, `-post.html`, `-plugin.html`, `-api.json`, `-document.json` per site. |
| `snapshots/CHANGES.md` | Log of every approved snapshot change, with the reason. |

## What is checked per site

1. Manifest, theme and every document validate against the contracts.
2. Home, post and plugin pages render and match their snapshots byte-for-byte.
3. Rendering is deterministic (render twice, compare bytes).
4. Every block has a defined .docx/PDF export mapping (no silent drops).
5. Budgets: public page < 300 KB, public JS < 50 KB, dashboard first load
   < 500 KB transferred (gzip). TTFB is measured live, not here.
6. Blog site (Writer + Themes only): inactive Edu/Market/Socio plugins
   leak zero code — no asset, class, route or API string from them.
7. Anti-AI-look rules: no gradients/glass/glow in theme CSS; no filler or
   AI-voice copy; money in naira, dates as `12 Dec 2026`.

## What it cannot do (honest scope)

It cannot render through the real Rust renderer, hit the live API, or
generate a real .docx/PDF — there is no running Worker here. The fixtures
carry the canonical document JSON and the expected API envelope so the
P1/P2 Worker-side golden tests compare against these same fixtures. The
harness checks export-mappability, not the export files themselves.

## Changing a snapshot

A snapshot change is a product change. To update one:

1. Change the fixture or the renderer with a reason.
2. Run with `UPDATE_SNAPSHOTS=1`.
3. Record the change in `snapshots/CHANGES.md` (date, what changed, why).
4. Commit the fixture + snapshot + CHANGES.md entry together.

Never update snapshots to make a failing test pass without a reason.
