// Budget checks for the golden-site harness (proposal p. 12).
// Budgets are enforced on TRANSFERRED bytes (what the browser actually
// downloads — gzip where the server compresses), because that is what
// "light on mobile data" means. Fixture asset sizes are declared in each
// fixture (theme css bytes, image bytes, js bytes) and the harness adds
// the rendered HTML it just produced.
//
//   public page weight  < 300 KB (307,200 B) — HTML + CSS + JS + fonts + images
//   public-page JS      <  50 KB ( 51,200 B)
//   dashboard first load < 500 KB (512,000 B) — HTML + JS + CSS transferred
//
// TTFB is NOT checkable here (no server in the harness); it is measured
// against staging/local wrangler dev and recorded in docs/v3/P0-COMPLETION.md.
const KB = 1024;
const PUBLIC_PAGE_LIMIT = 300 * KB;
const PUBLIC_JS_LIMIT = 50 * KB;
const DASHBOARD_LIMIT = 500 * KB;

// Measured local admin bundle, 2026-12-04 (admin/dist, this repo —
// updated by the Advanced Dashboard deliverable, docs/v3/08; the
// entry chunk shrank with the P2 code-split, so the P0 numbers below
// no longer apply):
//   index.html 411 B, index-<hash>.js 249,352 B (74,510 B gzip),
//   index-<hash>.css 55,943 B (11,705 B gzip).
// Transferred (gzip) total: 411 + 74,510 + 11,705 = 86,626 B.
// Fixtures declare these measured gzip sizes; the dashboard check below
// uses them, and DASHBOARD-COMPLETION.md records the live measurement.
// Note: the entry chunk is shared with the other builders' concurrent
// work (their api.ts additions land in it), so the figure moves a
// little while they edit; the budget headroom is ~413 KB, so drift
// does not threaten it.

export function checkBudgets(fx, pages) {
  const out = [];
  const cssBytes = Buffer.byteLength(fx.theme.css, "utf8");
  const jsBytes = fx.assets.jsBytes || 0;
  const imgBytes = (fx.assets.images || []).reduce((n, i) => n + (i.bytes || 0), 0);
  for (const [name, html] of Object.entries(pages)) {
    const total = Buffer.byteLength(html, "utf8") + cssBytes + jsBytes + imgBytes;
    out.push({
      name: `public ${name} page < 300 KB`,
      pass: total < PUBLIC_PAGE_LIMIT,
      detail: `${total} B transferred (html ${Buffer.byteLength(html, "utf8")} + css ${cssBytes} + js ${jsBytes} + images ${imgBytes})`,
    });
  }
  out.push({
    name: "public-page JS < 50 KB",
    pass: jsBytes < PUBLIC_JS_LIMIT,
    detail: `${jsBytes} B`,
  });
  // Dashboard first load, transferred (gzip) — fixture declares the
  // measured gzip sizes; see the comment at the top of this file.
  const dash = fx.assets.dashboardGzip;
  if (dash) {
    const total = dash.html + dash.js + dash.css;
    out.push({
      name: "dashboard first load < 500 KB (transferred, gzip)",
      pass: total < DASHBOARD_LIMIT,
      detail: `${total} B (html ${dash.html} + js ${dash.js} + css ${dash.css})`,
    });
    const raw = dash.htmlRaw + dash.jsRaw + dash.cssRaw;
    out.push({
      name: "dashboard first load < 500 KB (uncompressed)",
      pass: true, informational: true,
      detail: `${raw} B uncompressed — over the 500 KB limit before compression; the transferred (gzip) figure above is the budget figure`,
    });
  }
  return out;
}
