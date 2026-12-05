// Reference block -> HTML renderer for the golden-site harness.
// Implements 04-document-model.md §2-§3 (block rendering + inline markers)
// and 01-design-tokens.md (tokens as CSS custom properties, no gradients).
// Pure and deterministic: same fixture in -> same bytes out. This is a
// TEST ORACLE, not the product renderer — the P1/P2 Rust renderer must
// produce the same HTML for the same fixture documents; when it does not,
// the golden test fails and the difference is a bug in one of the two.

export function escapeHtml(s) {
  return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

function inline(text) {
  // Order: links first, then code, then bold, then italic (04 §2.3).
  // Markers are parsed on escaped text so a marker can never inject HTML.
  let out = escapeHtml(text);
  out = out.replace(/\[([^\]]+)\]\((https?:\/\/[^)\s]+|\/[^)\s]*)\)/g,
    (_m, label, url) => `<a href="${escapeHtml(url)}">${label}</a>`);
  out = out.replace(/`([^`]+)`/g, (_m, c) => `<code>${c}</code>`);
  out = out.replace(/\*([^*]+)\*/g, (_m, c) => `<strong>${c}</strong>`);
  out = out.replace(/_([^_]+)_/g, (_m, c) => `<em>${c}</em>`);
  return out;
}

export function renderBlock(b) {
  const a = b.attrs || {};
  switch (b.type) {
    case "paragraph": {
      if (!b.content) return "";
      const align = a.align && a.align !== "left" ? ` style="text-align:${a.align}"` : "";
      return `<p${align}>${inline(b.content)}</p>`;
    }
    case "heading": {
      const tag = `h${a.level}`;
      return `<${tag}>${escapeHtml(b.content)}</${tag}>`;
    }
    case "image": {
      const alt = a.decorative === true ? "" : escapeHtml(a.alt || "");
      const img = `<img src="/media/${a.mediaId}.jpg" alt="${alt}" loading="lazy" decoding="async">`;
      const fig = a.link
        ? `<a href="${escapeHtml(a.link)}">${img}</a>`
        : img;
      const cap = b.content ? `<figcaption>${escapeHtml(b.content)}</figcaption>` : "";
      return `<figure>${fig}${cap}</figure>`;
    }
    case "gallery": {
      const imgs = a.mediaIds.map((id) =>
        `<img src="/media/${id}.jpg" alt="" loading="lazy" decoding="async">`).join("");
      return `<figure class="wl-gallery" style="--wl-gallery-columns:${a.columns || 3}">${imgs}</figure>`;
    }
    case "table": {
      const rows = a.rows.map((r, i) => {
        const cells = r.map((c) => (a.hasHeader && i === 0
          ? `<th>${escapeHtml(c)}</th>` : `<td>${escapeHtml(c)}</td>`)).join("");
        return `<tr>${cells}</tr>`;
      }).join("");
      return `<table>${rows}</table>`;
    }
    case "embed": {
      // Self-hosting rule (2026-12-05): no third-party player loads
      // on page view. A local card naming the host with a plain
      // link out — byte-identical to the Rust renderer in
      // crates/wordless-render/src/document.rs.
      if (!a.url) return "";
      const label = a.provider === "youtube" ? "YouTube"
        : a.provider === "vimeo" ? "Vimeo"
        : a.provider === "dailymotion" ? "Dailymotion"
        : a.provider || "the original site";
      return `<div class="wl-embed" data-wl-embed-provider="${escapeHtml(a.provider || "")}"><p class="wl-embed-note">This video lives on ${escapeHtml(label)}. Nothing loads from there until you open it.</p><p><a href="${escapeHtml(a.url)}" rel="noopener">Watch on ${escapeHtml(label)}</a></p></div>`;
    }
    case "quote": {
      const cite = a.cite ? `<cite>${escapeHtml(a.cite)}</cite>` : "";
      return `<blockquote><p>${inline(b.content)}</p>${cite}</blockquote>`;
    }
    case "list": {
      const tag = a.ordered ? "ol" : "ul";
      const items = a.items.map((it) => `<li>${inline(it)}</li>`).join("");
      return `<${tag}>${items}</${tag}>`;
    }
    case "code": {
      const lang = a.language ? ` data-language="${escapeHtml(a.language)}"` : "";
      return `<pre><code${lang}>${escapeHtml(b.content)}</code></pre>`;
    }
    case "poll": {
      // The canonical placeholder, byte-identical to the Rust
      // renderer's poll_placeholder_html (wordless-polls). The
      // client script hydrates it; when Polls is inactive it stays
      // a plain loading note, never a broken block.
      const id = Number(a.pollId);
      if (!Number.isInteger(id) || id <= 0) return "";
      return `<div class="wl-poll" data-wl-poll data-poll-id="${id}" role="group" aria-label="Poll"><p class="wl-poll-note">Poll loading — please wait a moment.</p></div>`;
    }
    case "raw":
      // P2 (04 §2.2): preservation block — stored verbatim, renders as
      // nothing, its HTML is never injected into the page.
      return "";
    default:
      // Unknown block: preserved in storage, renders as nothing (04 §2.1).
      return "";
  }
}

export function renderDocumentHtml(doc) {
  return doc.blocks.map(renderBlock).filter(Boolean).join("\n");
}

function themeCssVars(theme) {
  const lines = [];
  for (const [name, v] of Object.entries(theme.tokens)) {
    if (typeof v === "object" && v !== null && "light" in v) lines.push(`  ${name}: ${v.light};`);
    else lines.push(`  ${name}: ${v};`);
  }
  return `:root {\n${lines.join("\n")}\n}\n`;
}

// Suite frontends: one reference render per frontend page declared in
// a fixture's `frontendPages`. The nav lists only the suite's own
// links (plus Home) — an Edu page never links to the shop, a shop
// page never links to the community, and nothing links to a suite
// that is not this site's. Deterministic like renderPage.
const SUITE_NAV = {
  campus: [["Home", "/"], ["School", "/school"], ["Admissions", "/school/admissions"], ["Check a result", "/school/results/check"]],
  storefront: [["Home", "/"], ["Shop", "/shop"], ["Cart", "/shop/cart"], ["My orders", "/shop/account"]],
  community: [["Home", "/"], ["Members", "/members"], ["Groups", "/groups"], ["Activity", "/activity"], ["My dashboard", "/members/me"]],
};

export function renderSuitePage(fx, page) {
  const css = themeCssVars(fx.theme) + fx.theme.css;
  const nav = (SUITE_NAV[fx.theme.slug] || [["Home", "/"]])
    .map(([label, href]) => `<a href="${escapeHtml(href)}">${escapeHtml(label)}</a>`).join("");
  const sections = page.sections.map((s) => {
    const rows = s.rows.map((r) => `<li>${escapeHtml(r)}</li>`).join("");
    return `<section><h2>${escapeHtml(s.heading)}</h2><ul>${rows}</ul></section>`;
  }).join("\n");
  return `<!DOCTYPE html>
<html lang="en" data-wl-theme="light">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escapeHtml(page.title)} — ${escapeHtml(fx.site.title)}</title>
<meta name="description" content="${escapeHtml(fx.site.description)}">
<style>${css}</style>
</head>
<body>
<header><p class="wl-site-name">${escapeHtml(fx.site.title)}</p><nav>${nav}</nav></header>
<main>
<h1>${escapeHtml(page.title)}</h1>
<p><a href="${escapeHtml(page.route)}">${escapeHtml(page.route)}</a></p>
${sections}
</main>
<footer><p>${escapeHtml(fx.site.title)} — ${fx.site.year}</p></footer>
</body>
</html>
`;
}

export function renderPage(fx, which) {
  const doc = which === "home" ? fx.documents[0] : fx.documents[fx.documents.length - 1];
  const body = renderDocumentHtml(doc);
  const css = themeCssVars(fx.theme) + fx.theme.css;
  const pluginNote = which === "plugin" && fx.pluginPage
    ? `<section class="wl-plugin-note"><h2>${escapeHtml(fx.pluginPage.title)}</h2><p>${escapeHtml(fx.pluginPage.body)}</p></section>`
    : "";
  const title = which === "home" ? fx.site.title : `${doc.title} — ${fx.site.title}`;
  return `<!DOCTYPE html>
<html lang="en" data-wl-theme="light">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escapeHtml(title)}</title>
<meta name="description" content="${escapeHtml(fx.site.description)}">
<style>${css}</style>
</head>
<body>
<header><p class="wl-site-name">${escapeHtml(fx.site.title)}</p><nav><a href="/">Home</a></nav></header>
<main>
${body}
${pluginNote}
</main>
<footer><p>${escapeHtml(fx.site.title)} — ${fx.site.year}</p></footer>
</body>
</html>
`;
}
