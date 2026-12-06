// Azuranook round-2 integration CDP driver.
// Usage: node cdp-r2.mjs <scenario> <1920|390>
// Scenarios: home, dark-toggle, dark-persist, dark-server, light-osdark,
//   osdark, drawer, search, search-empty, category, category-empty,
//   stories, single
// Prints one JSON object with measurements + failures to stdout.
// Screenshots to /tmp/az-r2/shots/<scenario>-<width>.png
import WebSocket from '/home/hatch/workspace/wordless/wordless-rust/node_modules/ws/index.js';
import { spawn } from 'child_process';
import fs from 'fs';

const [,, scenario, widthArg] = process.argv;
const WIDTH = parseInt(widthArg, 10);
const MOBILE = WIDTH === 390;
const CH = '/home/hatch/.cache/ms-playwright/chromium-1148/chrome-linux/chrome';
const PORT = 9800 + Math.floor(Math.random() * 100);
const BASE = 'http://127.0.0.1:8945';
const OUT = `/tmp/az-r2/shots/${scenario}-${WIDTH}.png`;

const URLS = {
  home: `${BASE}/`,
  'dark-toggle': `${BASE}/`,
  'dark-persist': `${BASE}/`,
  'dark-server': `${BASE}/home-dark`,
  'light-osdark': `${BASE}/home-light`,
  osdark: `${BASE}/`,
  drawer: `${BASE}/`,
  search: `${BASE}/search?q=Osimhen`,
  'search-empty': `${BASE}/search?q=zzz-no-match`,
  category: `${BASE}/category/entertainment`,
  'category-empty': `${BASE}/category/scholarships`,
  stories: `${BASE}/`,
  single: `${BASE}/adekunle-gold-appreciates-olamide-for-career-boost`,
};

const chrome = spawn(CH, ['--headless=new', '--no-sandbox', '--disable-gpu',
  `--remote-debugging-port=${PORT}`, `--window-size=${WIDTH},950`, '--hide-scrollbars',
  `--user-data-dir=/tmp/az-r2/profile-${PORT}`, 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const fail = [];
const res = { scenario, width: WIDTH };
let targets;
for (let i = 0; i < 40; i++) {
  await sleep(500);
  try { targets = await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json(); break; } catch (e) {}
}
const target = targets.find((t) => t.type === 'page');
const ws = new WebSocket(target.webSocketDebuggerUrl, { perMessageDeflate: false });
let id = 0; const pending = new Map();
const send = (m, p = {}) => new Promise((res2, rej) => {
  const i = ++id; pending.set(i, { res: res2, rej }); ws.send(JSON.stringify({ id: i, method: m, params: p }));
});
ws.on('message', (d) => {
  const m = JSON.parse(d);
  if (m.id && pending.has(m.id)) { pending.get(m.id).res(m.result); pending.delete(m.id); }
});
await new Promise((r) => ws.on('open', r));
await send('Page.enable'); await send('Runtime.enable'); await send('Network.enable');
const requests = [];
ws.on('message', (d) => {
  const m = JSON.parse(d);
  if (m.method === 'Network.requestWillBeSent') requests.push(m.params.request.url);
});
const ev = async (e) => (await send('Runtime.evaluate', { expression: e, returnByValue: true, awaitPromise: true })).result.value;
const check = (name, cond, extra = {}) => { res[name] = { pass: !!cond, ...extra }; if (!cond) fail.push(name); };
const shot = async () => {
  const s = await send('Page.captureScreenshot', { format: 'png' });
  fs.writeFileSync(OUT, Buffer.from(s.data, 'base64'));
};
const load = async (url) => {
  await send('Page.navigate', { url });
  await sleep(2500);
};

if (MOBILE) await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
if (scenario === 'osdark' || scenario === 'light-osdark') {
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'dark' }] });
}
await load(URLS[scenario]);

const overflow = await ev(`({scrollW: document.documentElement.scrollWidth, innerW: window.innerWidth, scrollH: document.documentElement.scrollHeight})`);
res.overflow = overflow;
check('no-sideways-scroll', overflow.scrollW === overflow.innerW, overflow);

if (scenario === 'home' || scenario === 'stories' || scenario === 'dark-toggle' || scenario === 'dark-persist' || scenario === 'dark-server' || scenario === 'light-osdark' || scenario === 'osdark' || scenario === 'drawer') {
  const basic = await ev(`({
    stories: document.querySelectorAll('.az-story-tile').length,
    storyImgsLoaded: [...document.querySelectorAll('.az-story-tile img')].filter(i => i.complete && i.naturalWidth > 0).length,
    hero: !!document.querySelector('.az-hero'),
    toggle: !!document.getElementById('modedark'),
    searchBox: !!document.getElementById('wl-search-q'),
    drawer: !!document.getElementById('css-menu'),
    scripts: document.querySelectorAll('script[src]').length,
    inlineScripts: [...document.querySelectorAll('script')].filter(s => !s.src).length,
    bodyBg: getComputedStyle(document.body).backgroundColor,
    toggleChecked: document.getElementById('modedark') ? document.getElementById('modedark').checked : null,
    htmlClass: document.documentElement.className,
    bodyClass: document.body.className,
  })`);
  res.basic = basic;
  check('stories-exactly-5', basic.stories === 5, { n: basic.stories });
  check('story-images-loaded', basic.storyImgsLoaded === 5, { n: basic.storyImgsLoaded });
  check('hero-present', basic.hero);
  check('toggle-present', basic.toggle);
  check('search-box-present', basic.searchBox);
  check('one-script-src', basic.scripts === 1, { n: basic.scripts });
  check('no-inline-scripts', basic.inlineScripts === 0, { n: basic.inlineScripts });
}

if (scenario === 'dark-server') {
  check('server-dark-body', res.basic.bodyBg === 'rgb(21, 32, 43)', { bg: res.basic.bodyBg });
  check('server-dark-checked', res.basic.toggleChecked === true);
  check('server-dark-html-class', res.basic.htmlClass === 'wl-theme-set');
  check('server-dark-body-class', res.basic.bodyClass === 'Night');
}

if (scenario === 'light-osdark') {
  check('stored-light-beats-os-dark', res.basic.bodyBg === 'rgb(241, 241, 241)', { bg: res.basic.bodyBg });
  check('stored-light-html-class', res.basic.htmlClass === 'wl-theme-set');
  check('stored-light-unchecked', res.basic.toggleChecked === false);
}

if (scenario === 'osdark') {
  check('os-dark-first-visit', res.basic.bodyBg === 'rgb(21, 32, 43)', { bg: res.basic.bodyBg });
  check('os-dark-no-theme-set-class', res.basic.htmlClass === '');
}

if (scenario === 'dark-toggle' || scenario === 'dark-persist') {
  const before = await ev(`getComputedStyle(document.body).backgroundColor`);
  // Light body is #f1f1f1 on desktop, #fff on mobile (the theme's
  // own mobile rule, style.css:911).
  const lightBg = MOBILE ? 'rgb(255, 255, 255)' : 'rgb(241, 241, 241)';
  check('starts-light', before === lightBg, { bg: before });
  await ev(`document.querySelector('label.iconmode').click()`);
  await sleep(600);
  const after = await ev(`({
    bg: getComputedStyle(document.body).backgroundColor,
    checked: document.getElementById('modedark').checked,
    cookie: document.cookie,
    sunVisible: getComputedStyle(document.querySelector('.closemode')).display !== 'none',
  })`);
  res.toggle = after;
  check('toggle-flips-dark', after.bg === 'rgb(21, 32, 43)', { bg: after.bg });
  check('toggle-checked-after-click', after.checked === true);
  check('toggle-sets-cookie', after.cookie.includes('wl-theme=dark'), { cookie: after.cookie });
  check('toggle-shows-sun', after.sunVisible === true);
  if (scenario === 'dark-persist') {
    await load(`${BASE}/`);
    const reloaded = await ev(`({
      bg: getComputedStyle(document.body).backgroundColor,
      checked: document.getElementById('modedark').checked,
      htmlClass: document.documentElement.className,
      bodyClass: document.body.className,
    })`);
    res.persist = reloaded;
    check('persist-across-reload', reloaded.bg === 'rgb(21, 32, 43)', { bg: reloaded.bg });
    check('persist-checked-after-reload', reloaded.checked === true);
    check('persist-classes-after-reload', reloaded.htmlClass === 'wl-theme-set' && reloaded.bodyClass === 'Night', reloaded);
  }
  // Toggle back to light so the profile is left clean.
  await ev(`document.querySelector('label.iconmode').click()`);
  await sleep(400);
}

if (scenario === 'drawer') {
  const closed = await ev(`document.getElementById('css-menu').getBoundingClientRect().x`);
  check('drawer-closed-offscreen', closed < 0, { x: closed });
  await ev(`document.querySelector('label.menu').click()`);
  await sleep(700);
  const opened = await ev(`({
    x: document.getElementById('css-menu').getBoundingClientRect().x,
    locked: getComputedStyle(document.body).overflow === 'hidden',
    links: [...document.querySelectorAll('#css-menu .linkcepat a')].map(a => a.textContent.trim()),
  })`);
  res.drawerOpen = opened;
  check('drawer-opens', opened.x === 0, { x: opened.x });
  check('drawer-scroll-lock', opened.locked);
  check('drawer-quick-links', JSON.stringify(opened.links) === JSON.stringify(['Home', 'Latest', 'Most Popular']), { links: opened.links });
  await ev(`document.querySelector('label.close-menu').click()`);
  await sleep(700);
  const shut = await ev(`document.getElementById('css-menu').getBoundingClientRect().x`);
  check('drawer-closes', shut < 0, { x: shut });
}

if (scenario === 'search' || scenario === 'search-empty') {
  const page = await ev(`({
    cards: document.querySelectorAll('article.post-card').length,
    heading: (document.querySelector('.wp-block-query-title') || {}).textContent || '',
    marks: document.querySelectorAll('mark').length,
    emptyHintVisible: !!document.querySelector('.az-search-empty-hint') && getComputedStyle(document.querySelector('.az-search-empty-hint')).display !== 'none',
    noPosts: document.body.textContent.includes('No posts found.'),
    pills: document.querySelectorAll('.az-search-empty-topics a').length,
  })`);
  res.searchPage = page;
  if (scenario === 'search') {
    check('search-one-card', page.cards === 1, { n: page.cards });
    check('search-heading-count', page.heading.includes('result for'), { heading: page.heading });
    check('search-marks', page.marks >= 1, { n: page.marks });
  } else {
    check('search-empty-count', page.heading.includes('0 results for'), { heading: page.heading });
    check('search-empty-state', page.noPosts === true);
    check('search-empty-pills', page.pills === 7, { n: page.pills });
  }
  // Live suggestions: type in the header box (open it first — the
  // toggle is a checkbox label).
  await ev(`document.querySelector('label.az-search-btn').click()`);
  await sleep(300);
  await ev(`document.getElementById('wl-search-q').focus()`);
  await send('Input.insertText', { text: 'osi' });
  await sleep(1200);
  const sugg = await ev(`({
    options: [...document.querySelectorAll('#wl-suggest option')].map(o => o.value),
    boxValue: document.getElementById('wl-search-q').value,
  })`);
  res.suggest = sugg;
  check('header-suggests', sugg.options.length >= 1 && sugg.options[0].includes('osimhen'), sugg);
  if (scenario === 'search') {
    // Rich dropdown on the results-page box (scoped to its own
    // list — the header box has a second list; close() hides the
    // list without removing its nodes, so visibility, not node
    // count, is the signal).
    await ev(`document.getElementById('wl-search-q-main').focus()`);
    await send('Input.insertText', { text: 'osi' });
    await sleep(1200);
    const dd = await ev(`(function(){
      var box = document.getElementById('wl-search-q-main').closest('.az-search-box');
      var list = box.querySelector('.az-search-suggest-list');
      return {
        hidden: list.hidden,
        expanded: document.getElementById('wl-search-q-main').getAttribute('aria-expanded'),
        items: list.querySelectorAll('.az-search-suggest-item').length,
        titles: [...list.querySelectorAll('.az-search-suggest-item-title')].map(t => t.textContent),
        prefilled: document.getElementById('wl-search-q-main').value,
      };
    })()`);
    res.dropdown = dd;
    check('dropdown-open', dd.hidden === false && dd.expanded === 'true', dd);
    check('dropdown-post-titles', dd.items >= 1, { items: dd.items });
    check('dropdown-title-text', dd.titles.join(' ').includes('Osimhen'), dd);
    // Escape closes the dropdown (hidden + aria-expanded).
    await send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await sleep(300);
    const closedDd = await ev(`(function(){
      var box = document.getElementById('wl-search-q-main').closest('.az-search-box');
      var list = box.querySelector('.az-search-suggest-list');
      return { hidden: list.hidden, expanded: document.getElementById('wl-search-q-main').getAttribute('aria-expanded') };
    })()`);
    check('dropdown-esc-closes', closedDd.hidden === true && closedDd.expanded === 'false', closedDd);
    // "/" focuses the visible box. Close the header box first
    // (it was opened for the suggestion check above) so the
    // results-page box is the first visible one.
    await ev(`document.querySelector('label.az-search-close').click()`);
    await sleep(300);
    await ev(`document.activeElement.blur()`);
    await send('Input.dispatchKeyEvent', { type: 'keyDown', key: '/', code: 'Slash', windowsVirtualKeyCode: 191 });
    await send('Input.dispatchKeyEvent', { type: 'keyUp', key: '/', code: 'Slash', windowsVirtualKeyCode: 191 });
    await sleep(300);
    const focused = await ev(`document.activeElement.id`);
    check('slash-focuses-visible-box', focused === 'wl-search-q-main', { focused });
  }
}

if (scenario === 'category' || scenario === 'category-empty') {
  const cat = await ev(`({
    h1: (document.querySelector('h1') || {}).textContent || '',
    subline: (document.querySelector('.wp-block-site-tagline') || {}).textContent || '',
    cards: document.querySelectorAll('.az-cat-list article.post-card').length,
    figures: document.querySelectorAll('.az-cat-list article.post-card figure').length,
    sidebar: !!document.querySelector('#sidebar-outer, .wl-sidebar'),
    older: !!document.querySelector('a[href*="page=2"]'),
    emptyCta: !!document.querySelector('.az-cat-empty-cta a'),
    noPosts: document.body.textContent.includes('No posts found.'),
  })`);
  res.category = cat;
  if (scenario === 'category') {
    check('cat-h1', cat.h1 === 'Entertainment', { h1: cat.h1 });
    check('cat-count', cat.subline.includes('11 posts'), { subline: cat.subline });
    check('cat-10-cards', cat.cards === 10, { n: cat.cards });
    check('cat-10-figures', cat.figures === 10, { n: cat.figures });
    check('cat-sidebar', cat.sidebar);
    check('cat-pagination-older', cat.older);
    // Follow pagination to page 2: 1 card, Newer back.
    await ev(`document.querySelector('a[href*="page=2"]').click()`);
    await sleep(1500);
    const p2 = await ev(`({
      cards: document.querySelectorAll('.az-cat-list article.post-card').length,
      newer: !!document.querySelector('a[href*="page=1"]'),
      page3: !!document.querySelector('a[href*="page=3"]'),
      url: location.href,
    })`);
    res.categoryP2 = p2;
    check('cat-p2-one-card', p2.cards === 1, { n: p2.cards });
    check('cat-p2-newer', p2.newer);
    check('cat-p2-no-page3', p2.page3 === false);
  } else {
    check('cat-empty-h1', cat.h1 === 'Scholarships', { h1: cat.h1 });
    check('cat-empty-subline', cat.subline.includes('No posts yet'), { subline: cat.subline });
    check('cat-empty-state', cat.noPosts === true);
    check('cat-empty-no-cards', cat.cards === 0, { n: cat.cards });
    check('cat-empty-cta', cat.emptyCta === true);
  }
}

if (scenario === 'stories') {
  // Open tile 2 via click.
  await ev(`document.querySelectorAll('[data-az-story-open]')[1].click()`);
  await sleep(600);
  const opened = await ev(`({
    hash: location.hash,
    display: getComputedStyle(document.querySelector('#az-story-2')).display,
    focusedInDialog: document.querySelector('#az-story-2').contains(document.activeElement),
    scrollLocked: getComputedStyle(document.body).overflow === 'hidden',
  })`);
  res.viewerOpen = opened;
  check('viewer-opens', opened.hash === '#az-story-2' && opened.display === 'flex', opened);
  check('viewer-focus-moves-in', opened.focusedInDialog === true);
  // Auto-advance: wait past the 6s interval.
  await sleep(7000);
  const advanced = await ev(`location.hash`);
  res.autoAdvance = { hash: advanced };
  check('viewer-auto-advances', advanced === '#az-story-3', { hash: advanced });
  // Escape closes, focus returns to the tile.
  await send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await sleep(500);
  const closed = await ev(`({
    hash: location.hash,
    display2: getComputedStyle(document.querySelector('#az-story-2')).display,
    focusedTile: document.activeElement && document.activeElement.hasAttribute('data-az-story-open'),
    viewed: document.querySelectorAll('[data-az-story-open]')[1].classList.contains('az-viewed'),
  })`);
  res.viewerClosed = closed;
  check('viewer-esc-closes', closed.hash === '#az-stories', { hash: closed.hash });
  check('viewer-focus-returns', closed.focusedTile === true);
  // Wrap: open 5, next -> 1.
  await ev(`document.querySelectorAll('[data-az-story-open]')[4].click()`);
  await sleep(500);
  await ev(`document.querySelector('#az-story-5 .az-story-viewer-next').click()`);
  await sleep(500);
  const wrapped = await ev(`location.hash`);
  res.wrap = { hash: wrapped };
  check('viewer-wraps-5-to-1', wrapped === '#az-story-1', { hash: wrapped });
  // Close button.
  await ev(`document.querySelector('#az-story-1 .az-story-viewer-close').click()`);
  await sleep(500);
  const shut = await ev(`location.hash`);
  check('viewer-close-button', shut === '#az-stories', { hash: shut });
}

if (scenario === 'single') {
  const s = await ev(`({
    h1: (document.querySelector('h1') || {}).textContent || '',
    shareLinks: [...document.querySelectorAll('a[href*="facebook.com/sharer"], a[href*="twitter.com/intent"], a[href*="wa.me"]')].map(a => a.href),
    related: document.querySelectorAll('#related-posts li, .wl-related li').length,
  })`);
  res.single = s;
  check('single-h1', s.h1.includes('Adekunle Gold'), { h1: s.h1 });
  check('single-no-localhost-share', s.shareLinks.every(h => !h.includes('localhost')), { links: s.shareLinks });
}

res.requests = requests;
// data: URIs (the category empty-state icon) have no host and are
// not network requests; only http(s) hosts count.
const hosts = [...new Set(requests.map((u) => { try { const x = new URL(u); return x.protocol.startsWith('http') ? x.host : null; } catch { return '(bad)'; } }).filter(Boolean))];
res.hosts = hosts;
check('zero-third-party-requests', hosts.length === 1 && hosts[0] === '127.0.0.1:8945', { hosts });
res.failed = fail;
await shot();
console.log(JSON.stringify(res, null, 2));
chrome.kill();
process.exit(fail.length ? 1 : 0);
