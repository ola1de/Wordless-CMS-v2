#!/usr/bin/env node
// Round 3 radius verify: CDP driver.
// Usage: node cdp.mjs <url> <width> <mobile:true|false> <dark:true|false> <out-prefix> [hoverSelector] [hash]
// Writes <out-prefix>-info.json and <out-prefix>.png into /tmp/az-verify-r3/shots/.
// Screenshots are taken with the viewport resized to the full page height
// (after a scroll-through to trigger lazy images), so no image is an
// empty box. All hosts requested are recorded.
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";

const [url, widthArg, mobileArg, darkArg, prefix, hoverSel, hash] =
  process.argv.slice(2);
const width = parseInt(widthArg, 10);
const mobile = mobileArg === "true";
const dark = darkArg === "true";
const OUT = "/tmp/az-verify-r3/shots";
fs.mkdirSync(OUT, { recursive: true });

const CHROME =
  "/home/hatch/.cache/ms-playwright/chromium-1148/chrome-linux/chrome";
const PORT = 9333;

const chrome = spawn(CHROME, [
  "--headless=new",
  `--remote-debugging-port=${PORT}`,
  "--no-sandbox",
  "--disable-gpu",
  `--user-data-dir=/tmp/az-verify-r3/profile`,
  "--hide-scrollbars",
  "about:blank",
], { stdio: "ignore" });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function getJson(path) {
  return new Promise((resolve, reject) => {
    http.get({ host: "127.0.0.1", port: PORT, path }, (res) => {
      let d = "";
      res.on("data", (c) => (d += c));
      res.on("end", () => {
        try { resolve(JSON.parse(d)); } catch (e) { reject(e); }
      });
    }).on("error", reject);
  });
}

async function main() {
  // Wait for the DevTools endpoint.
  let targets = null;
  for (let i = 0; i < 50; i++) {
    try { targets = await getJson("/json/list"); break; } catch { await sleep(200); }
  }
  if (!targets) throw new Error("chrome devtools did not come up");
  const page = targets.find((t) => t.type === "page");
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
  let id = 0;
  const pending = new Map();
  const events = [];
  ws.onmessage = (ev) => {
    const m = JSON.parse(ev.data);
    if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); }
    else if (m.method) events.push(m);
  };
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      const mid = ++id;
      pending.set(mid, resolve);
      ws.send(JSON.stringify({ id: mid, method, params }));
    });
  const evalJs = async (expr) => {
    const r = await send("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true });
    if (r.result?.exceptionDetails) throw new Error("js error: " + JSON.stringify(r.result.exceptionDetails).slice(0, 500));
    return r.result?.result?.value;
  };

  await send("Page.enable");
  await send("Runtime.enable");
  await send("Network.enable");
  await send("Emulation.setDeviceMetricsOverride", {
    width, height: 900, deviceScaleFactor: 1, mobile,
  });
  const navUrl = hash ? url + hash : url;
  await send("Page.navigate", { url: navUrl });
  await sleep(2500);

  // Scroll through the page in steps so lazy images below the fold load.
  await evalJs(`(async () => {
    const h = document.documentElement.scrollHeight;
    for (let y = 0; y < h; y += 600) { window.scrollTo(0, y); await new Promise(r => setTimeout(r, 120)); }
    window.scrollTo(0, 0);
  })()`);
  await sleep(1200);

  if (dark) await evalJs(`document.body.classList.add('Night')`);
  await sleep(400);

  const info = await evalJs(`(() => {
    const q = (s) => document.querySelector(s);
    const qa = (s) => [...document.querySelectorAll(s)];
    const cs = (el) => el ? getComputedStyle(el).borderRadius : null;
    const box = (el) => { if (!el) return null; const r = el.getBoundingClientRect(); return {x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height)}; };
    const img = (sel) => { const el = q(sel); return el ? {radius: cs(el), box: box(el), natural: el.naturalWidth + 'x' + el.naturalHeight, loaded: el.complete && el.naturalWidth > 0} : null; };
    const out = {
      title: document.title,
      scrollW: document.documentElement.scrollWidth,
      innerW: window.innerWidth,
      scrollH: document.documentElement.scrollHeight,
      bodyClass: document.body.className,
      imgs: document.querySelectorAll('img').length,
      imgsBroken: qa('img').filter(i => i.complete && i.naturalWidth === 0).length,
      vars: ['--az-radius-sm','--az-radius-md','--az-radius-lg','--az-radius-round'].map(v => [v, getComputedStyle(document.documentElement).getPropertyValue(v).trim()]),
    };
    const home = location.pathname === '/' || location.pathname === '/index.html';
    if (home) {
      out.hero = { container: cs(q('.az-hero')), img: img('.az-hero-slide img'), badge: box(q('.az-hero-badge')), titleVisible: !!q('.az-hero-slide figcaption h2') };
      out.firstCard = { figure: cs(q('article.post-card:first-of-type .wp-block-post-featured-image')), img: img('article.post-card:first-of-type .wp-block-post-featured-image img') };
      out.card = { img: img('article.post-card:nth-of-type(2) .wp-block-post-featured-image img') };
      out.trending = { thumb: img('#PopularPosts1 .item-thumbnail img') };
      out.stories = { tile: cs(q('.az-story-media')), ring: cs(q('.az-story-ring')), img: img('.az-story-media img'), viewerDisplay: q('.az-story-viewer') ? getComputedStyle(q('.az-story-viewer')).display : 'absent' };
      out.catThumb = { img: img('.az-cat-thumb img') };
      out.popular = { thumb: img('.az-popular .item-thumbnail img'), pp2: img('#PopularPosts2 .item-thumbnail img') };
      out.multitab = { img: img('#populer .item-thumbnail img') };
    } else if (location.pathname === '/search' || location.pathname === '/search-thumb') {
      out.searchThumb = { img: img('.az-search-card-thumb img'), card: img('.az-search-results article.post-card .wp-block-post-featured-image img') };
    } else {
      out.singleFeatured = { img: img('.az-single .wp-block-post-featured-image img') };
      out.bodyImg = { img: img('.wl-post-body img') };
      out.related = { container: cs(q('.wl-related .item-thumbnail')), img: img('.wl-related .item-thumbnail img'), count: qa('.wl-related .item-thumbnail img').length };
      out.catThumb = { img: img('.az-cat-thumb img') };
      out.popular = { thumb: img('.az-popular .item-thumbnail img') };
    }
    out.logo = { header: img('#header-logo img'), footer: img('#footer1 img'), widgetImage: img('.widget-image img') };
    return out;
  })()`);

  // Hover check: hover the first post-card image; radius must not change.
  if (hoverSel) {
    const before = await evalJs(`(() => { const el = document.querySelector(${JSON.stringify(hoverSel)}); return el ? getComputedStyle(el).borderRadius : null; })()`);
    await evalJs(`(() => { const el = document.querySelector(${JSON.stringify(hoverSel)}); el.scrollIntoView({block: 'center'}); const r = el.getBoundingClientRect(); window.__hx = r.x + r.width / 2; window.__hy = r.y + r.height / 2; return true; })()`);
    const pt = await evalJs(`[window.__hx, window.__hy]`);
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: pt[0], y: pt[1] });
    await sleep(1100); // let the 1s scale transition run
    const after = await evalJs(`(() => { const el = document.querySelector(${JSON.stringify(hoverSel)}); return el ? getComputedStyle(el).borderRadius : null; })()`);
    const scale = await evalJs(`(() => { const el = document.querySelector(${JSON.stringify(hoverSel)}); return getComputedStyle(el).transform; })()`);
    const matchesHover = await evalJs(`(() => { const el = document.querySelector(${JSON.stringify(hoverSel)}); return el.matches(':hover'); })()`);
    info.hover = { selector: hoverSel, before, after, transform: scale, matchesHover, scrollWAfterHover: await evalJs(`document.documentElement.scrollWidth`) };
  }

  // Network hosts actually requested.
  const hosts = {};
  for (const e of events) {
    if (e.method === "Network.requestWillBeSent") {
      try { const h = new URL(e.params.request.url).host; hosts[h] = (hosts[h] || 0) + 1; } catch {}
    }
  }
  info.hosts = hosts;

  // Full-page screenshot: viewport tall enough to hold the page.
  const fullH = await evalJs(`document.documentElement.scrollHeight`);
  await send("Emulation.setDeviceMetricsOverride", { width, height: Math.min(fullH, 16000), deviceScaleFactor: 1, mobile });
  await sleep(800);
  const shot = await send("Page.captureScreenshot", { format: "png" });
  fs.writeFileSync(`${OUT}/${prefix}.png`, Buffer.from(shot.result.data, "base64"));
  fs.writeFileSync(`${OUT}/${prefix}-info.json`, JSON.stringify(info, null, 2));
  console.log(JSON.stringify(info, null, 2));
  ws.close();
  chrome.kill();
  process.exit(0);
}

main().catch((e) => { console.error(e); chrome.kill(); process.exit(1); });
