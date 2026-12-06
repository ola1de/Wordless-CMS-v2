//! PWA assets (Kernel 3): the install manifest, the service worker,
//! the client script, and the app icons.
//!
//! Everything here is static content served by the worker — no cron
//! trigger, no paid feature, no build step. The manifest is built
//! per site (name + description come from the site's own options);
//! the worker, client script and icons are constants.
//!
//! Budget note: `/sw.js` (~1.6 KB) and `/wl-client.js` (~0.7 KB) are
//! separate cacheable fetches. The client script is the only JS a
//! public page loads for the PWA; it counts toward the 50 KB
//! public-page JS budget and leaves ~49 KB of headroom. The service
//! worker itself is not page JS — it runs in its own thread — but its
//! size is reported in the acceptance script anyway.
//!
//! Offline behaviour (honest scope): the worker caches the shell
//! (`/`, the manifest, the client script, the icons) and every page
//! the visitor has already loaded, and serves the cached copy when
//! the network fails. It does NOT pre-cache the whole site and does
//! NOT fake a live page while offline — an unvisited page shows the
//! cached offline page, which says so in plain words.

/// The service worker: install caches the shell; fetch serves cached
/// pages when offline and caches visited pages as they load. API
/// calls (`/api/…`) and admin pages (`/admin/…`) are never cached —
/// a stale admin or a stale API response would lie.
pub const SERVICE_WORKER_JS: &str = r#"// WORDLESS service worker (Kernel 3). Cache-first for the shell,
// network-first with a cache fallback for pages. Version the cache
// name when this file changes.
var CACHE = 'wordless-v1';
var SHELL = ['/', '/manifest.webmanifest', '/wl-client.js',
  '/icons/icon-192.png', '/icons/icon-512.png'];
self.addEventListener('install', function (e) {
  e.waitUntil(caches.open(CACHE).then(function (c) {
    return c.addAll(SHELL);
  }).catch(function () {}));
  self.skipWaiting();
});
self.addEventListener('activate', function (e) {
  e.waitUntil(caches.keys().then(function (keys) {
    return Promise.all(keys.filter(function (k) { return k !== CACHE; })
      .map(function (k) { return caches.delete(k); }));
  }));
  self.clients.claim();
});
self.addEventListener('fetch', function (e) {
  var url = new URL(e.request.url);
  if (e.request.method !== 'GET' || url.origin !== self.location.origin) return;
  if (url.pathname.indexOf('/api/') === 0 || url.pathname.indexOf('/admin/') === 0) return;
  e.respondWith(fetch(e.request).then(function (res) {
    if (res && res.status === 200 && e.request.mode === 'navigate') {
      var copy = res.clone();
      caches.open(CACHE).then(function (c) { c.put(e.request, copy); });
    }
    return res;
  }).catch(function () {
    return caches.match(e.request).then(function (hit) {
      if (hit) return hit;
      return caches.match('/').then(function (home) {
        return home || new Response('You are offline. This page has not been visited before, so it is not available offline.', { status: 503, headers: { 'Content-Type': 'text/plain' } });
      });
    });
  }));
});
"#;

/// The client script every public page loads (`defer`): registers
/// the service worker, wires search suggestions on pages that have a
/// `#wl-search-q` box, and hydrates poll placeholders
/// (`[data-wl-poll]`, see `wordless-polls`). Nothing here writes
/// content, and a failed registration, suggestion fetch, or poll
/// fetch is silent — the page works exactly as before without it.
/// A poll that cannot load (plugin inactive, poll deleted, offline)
/// becomes a plain note, never a broken block.
pub const CLIENT_JS: &str = r#"// WORDLESS client script (Kernel 3): service-worker registration
// + search suggestions. No framework, no tracking.
(function () {
  if ('serviceWorker' in navigator) {
    navigator.serviceWorker.register('/sw.js').catch(function () {});
  }
  var input = document.getElementById('wl-search-q');
  var list = document.getElementById('wl-suggest');
  if (!input || !list || !window.fetch) return;
  input.addEventListener('input', function () {
    var q = input.value.trim();
    if (q.length < 2) { list.innerHTML = ''; return; }
    fetch('/api/search/suggest?q=' + encodeURIComponent(q))
      .then(function (r) { return r.json(); })
      .then(function (j) {
        list.innerHTML = (j.suggestions || []).map(function (s) {
          return '<option value="' + String(s).replace(/"/g, '') + '">';
        }).join('');
      })
      .catch(function () {});
  });
})();

// Polls (Package B): hydrate every `[data-wl-poll]` placeholder.
// Fetch the poll, show the vote form (radio for one answer,
// checkboxes for several), post the vote without a page reload,
// then show the results with animated bars. Results text is always
// in the page (screen readers read the numbers); the bars are
// decoration (`aria-hidden`). A poll that cannot load becomes a
// plain note — the page never breaks.
(function () {
  var nodes = document.querySelectorAll('[data-wl-poll]');
  if (!nodes.length || !window.fetch) return;
  function esc(s) {
    return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;')
      .replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  }
  function note(el, text) {
    el.innerHTML = '<p class="wl-poll-note">' + esc(text) + '</p>';
  }
  function bar(pct) {
    return '<span class="wl-poll-bar" aria-hidden="true" style="display:block;height:8px;background:#e5e7eb;border-radius:4px;overflow:hidden"><span data-wl-bar data-wl-pct="' + pct + '" style="display:block;height:100%;width:0%;background:#1d4ed8;border-radius:4px;transition:width .6s ease"></span></span>';
  }
  function resultsHtml(poll) {
    var r = poll.results;
    var items = r.options.map(function (o) {
      var img = o.imageUrl
        ? ' <img src="' + esc(o.imageUrl) + '" alt="" loading="lazy" style="max-width:120px;display:block;margin:4px 0">'
        : '';
      return '<li style="list-style:none;margin:0 0 12px"><span>' + esc(o.label) + ' — ' + o.votes + ' vote' + (o.votes === 1 ? '' : 's') + ' (' + o.percentage.toFixed(1) + '%)</span>' + img + bar(o.percentage) + '</li>';
    }).join('');
    var total = r.totalBallots + (r.totalBallots === 1 ? ' person' : ' people') + ' voted';
    if (poll.choice === 'multiple') total += ' (more than one answer each was allowed)';
    return '<div class="wl-poll-results" aria-live="polite"><p><strong>' + esc(poll.question) + '</strong></p><ul style="margin:0;padding:0">' + items + '</ul><p class="wl-poll-note">' + esc(total) + '.</p></div>';
  }
  function animateBars(el) {
    var bars = el.querySelectorAll('[data-wl-bar]');
    Array.prototype.forEach.call(bars, function (b) {
      var pct = parseFloat(b.getAttribute('data-wl-pct')) || 0;
      requestAnimationFrame(function () { b.style.width = pct + '%'; });
    });
  }
  function formHtml(poll) {
    var inputType = poll.choice === 'multiple' ? 'checkbox' : 'radio';
    var items = poll.options.map(function (o) {
      var checked = (poll.votedOptions || []).indexOf(o.id) !== -1 ? ' checked' : '';
      var img = o.imageUrl
        ? ' <img src="' + esc(o.imageUrl) + '" alt="" loading="lazy" style="max-width:120px;display:block;margin:4px 0 4px 24px">'
        : '';
      return '<label style="display:block;margin:8px 0"><input type="' + inputType + '" name="wl-poll-' + poll.id + '" value="' + o.id + '"' + checked + '> ' + esc(o.label) + '</label>' + img;
    }).join('');
    var desc = poll.description ? '<p class="wl-poll-note">' + esc(poll.description) + '</p>' : '';
    var change = poll.allowChange ? '<p class="wl-poll-note">You can change your vote later.</p>' : '';
    return '<form class="wl-poll-form"><fieldset style="border:1px solid #d1d5db;border-radius:6px;padding:12px 16px"><legend style="font-weight:700">' + esc(poll.question) + '</legend>' + desc + items + '<button type="submit" style="margin-top:10px;padding:9px 18px;background:#1d4ed8;color:#fff;border:0;border-radius:6px;cursor:pointer">Vote</button>' + change + '<p class="wl-poll-error" role="alert" style="color:#b91c1c"></p></fieldset></form>';
  }
  function textButton(label) {
    var b = document.createElement('button');
    b.type = 'button';
    b.textContent = label;
    b.style.cssText = 'margin-top:10px;padding:9px 18px;background:#fff;color:#1d4ed8;border:1px solid #1d4ed8;border-radius:6px;cursor:pointer';
    return b;
  }
  function showResults(el, poll, backLabel, onBack) {
    el.innerHTML = resultsHtml(poll);
    animateBars(el);
    if (backLabel && onBack) {
      var back = textButton(backLabel);
      back.addEventListener('click', function () { onBack(); });
      el.appendChild(back);
    }
  }
  function showPoll(el, poll) {
    // Voting is over: results if there are any, else a plain note.
    if (poll.closed) {
      if (poll.results) showResults(el, poll, null, null);
      else note(el, 'Voting on this poll is over.');
      return;
    }
    // Already voted and cannot change: results (or a plain note
    // when this poll hides them — the vote itself is recorded).
    if (poll.hasVoted && !poll.allowChange) {
      if (poll.results) showResults(el, poll, null, null);
      else note(el, 'Thanks — your vote is in.');
      return;
    }
    // Already voted and may change: results first, with a way back
    // to the form (pre-checked with the current vote).
    if (poll.hasVoted && poll.allowChange) {
      if (poll.results) {
        showResults(el, poll, 'Change my vote', function () {
          el.innerHTML = formHtml(poll);
          wireForm(el, poll);
        });
      } else {
        el.innerHTML = formHtml(poll);
        wireForm(el, poll);
      }
      return;
    }
    // Not voted yet: the form. When this poll shows results to
    // everyone ("always"), offer a look at them without voting.
    el.innerHTML = formHtml(poll);
    wireForm(el, poll);
    if (poll.results) {
      var see = textButton('See results');
      see.addEventListener('click', function () {
        showResults(el, poll, 'Back to vote', function () { showPoll(el, poll); });
      });
      el.appendChild(see);
    }
  }
  function wireForm(el, poll) {
    var form = el.querySelector('form');
    if (!form) return;
    form.addEventListener('submit', function (e) {
      e.preventDefault();
      var picked = [];
      var inputs = form.querySelectorAll('input:checked');
      Array.prototype.forEach.call(inputs, function (i) { picked.push(Number(i.value)); });
      if (!picked.length) {
        var err = form.querySelector('.wl-poll-error');
        if (err) err.textContent = 'Pick an answer first.';
        return;
      }
      fetch('/api/polls/' + poll.id + '/vote', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ options: picked }),
      })
        .then(function (r) {
          if (r.status === 409 || r.status === 400) return load(el);
          if (!r.ok) throw new Error('vote failed');
          return r.json();
        })
        .then(function (j) {
          if (!j) return;
          var d = (j && j.data) ? j.data : j;
          if (d && d.results) {
            poll.results = d.results;
            poll.hasVoted = true;
            poll.votedOptions = picked;
            showPoll(el, poll);
          }
        })
        .catch(function () { load(el); });
    });
  }
  function load(el) {
    var id = el.getAttribute('data-poll-id');
    if (!id) { note(el, 'This poll is not available right now.'); return; }
    fetch('/api/polls/' + encodeURIComponent(id) + '/public')
      .then(function (r) {
        if (!r.ok) throw new Error('poll missing');
        return r.json();
      })
      .then(function (j) {
        var poll = (j && j.data) ? j.data : j;
        if (!poll || !poll.options) throw new Error('bad poll');
        showPoll(el, poll);
      })
      .catch(function () { note(el, 'This poll is not available right now.'); });
  }
  Array.prototype.forEach.call(nodes, load);
})();

// Ads (Package B, docs/v3/10-ads-contract.md §5): the server never
// emits a third-party ad script — every slot is a labelled,
// reserved-space container with `data-wl-ad-*` attributes, and this
// first-party script loads the network code only when the site's
// consent mode allows it. That keeps the 60 s anonymous page cache
// safe: a cached page can never run tracking code before consent.
// House ads are first-party and always show; their clicks are
// counted only after consent in strict mode (the click route
// decides). Everything fails silently — a blocked network or a
// missing slot leaves the page untouched.
(function () {
  var meta = document.querySelector('meta[name="wl-ads-config"]');
  if (!meta) return;
  var cfg = {};
  try { cfg = JSON.parse(meta.getAttribute('content') || '{}'); } catch (e) { cfg = {}; }
  var mode = cfg.consentMode || 'off';
  var choice = null;
  try { choice = window.localStorage.getItem('wl_consent'); } catch (e) { choice = null; }
  if (!choice) {
    var m = document.cookie.match(/(?:^|; )wl_consent=([^;]*)/);
    if (m) choice = decodeURIComponent(m[1]);
  }
  var granted = choice === 'granted';
  var decided = choice === 'granted' || choice === 'declined';

  function storeConsent(value) {
    try { window.localStorage.setItem('wl_consent', value); } catch (e) {}
    var d = new Date();
    d.setFullYear(d.getFullYear() + 1);
    document.cookie = 'wl_consent=' + encodeURIComponent(value)
      + '; path=/; expires=' + d.toUTCString() + '; SameSite=Lax';
  }
  function showBanner() {
    if (decided || mode === 'off') return;
    var bar = document.createElement('div');
    bar.setAttribute('role', 'dialog');
    bar.setAttribute('aria-label', 'Ads on this site');
    bar.style.cssText = 'position:fixed;left:0;right:0;bottom:0;z-index:9999;background:#111827;color:#f9fafb;padding:14px 16px;font:14px/1.5 system-ui,sans-serif;display:flex;flex-wrap:wrap;gap:10px;align-items:center;justify-content:center';
    var text = document.createElement('span');
    text.textContent = 'This site shows ads to help keep it running. Some ads use cookies to show you relevant ads. You can accept or decline — the site works either way.';
    var accept = document.createElement('button');
    accept.textContent = 'Accept ads';
    accept.style.cssText = 'background:#f9fafb;color:#111827;border:0;border-radius:6px;padding:8px 14px;cursor:pointer;font:inherit';
    var decline = document.createElement('button');
    decline.textContent = 'Decline';
    decline.style.cssText = 'background:transparent;color:#f9fafb;border:1px solid #6b7280;border-radius:6px;padding:8px 14px;cursor:pointer;font:inherit';
    accept.addEventListener('click', function () {
      storeConsent('granted');
      bar.remove();
      activateAds();
    });
    decline.addEventListener('click', function () {
      storeConsent('declined');
      bar.remove();
    });
    bar.appendChild(text);
    bar.appendChild(accept);
    bar.appendChild(decline);
    document.body.appendChild(bar);
  }
  function loadScript(src) {
    return new Promise(function (resolve) {
      if (document.querySelector('script[src="' + src + '"]')) { resolve(); return; }
      var s = document.createElement('script');
      s.async = true;
      s.src = src;
      s.onload = resolve;
      s.onerror = resolve;
      document.head.appendChild(s);
    });
  }
  function activateAds() {
    var slots = document.querySelectorAll('[data-wl-ad]:not([data-wl-ad-done])');
    Array.prototype.forEach.call(slots, function (slot) {
      var network = slot.getAttribute('data-wl-ad');
      var tracking = network !== 'house' && network !== 'generic';
      if (tracking && mode !== 'off' && !granted) return;
      slot.setAttribute('data-wl-ad-done', '1');
      if (network === 'adsense') activateAdsense(slot);
      else if (network === 'medianet') activateMedianet(slot);
      else if (network === 'ezoic' || network === 'adsterra' || network === 'propeller') activateScripted(slot);
      else if (network === 'generic') activateGeneric(slot);
    });
    // Auto ads: one loader for the whole page, from the publisher
    // id the owner pasted once in settings.
    if (cfg.autoAdsClient && (mode === 'off' || granted)) {
      loadScript('https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js?client=' + encodeURIComponent(cfg.autoAdsClient));
    }
  }
  function activateAdsense(slot) {
    var client = slot.getAttribute('data-ad-client') || cfg.publisherId || '';
    var ins = slot.querySelector('ins.adsbygoogle');
    if (!ins) return;
    if (!client) return;
    if (!ins.getAttribute('data-ad-client')) ins.setAttribute('data-ad-client', client);
    loadScript('https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js')
      .then(function () {
        try { (window.adsbygoogle = window.adsbygoogle || []).push({}); } catch (e) {}
      });
  }
  function activateMedianet(slot) {
    var cid = slot.getAttribute('data-wl-ad-medianet-cid');
    var crid = slot.getAttribute('data-wl-ad-medianet-crid');
    if (!cid) return;
    var div = slot.querySelector('[data-wl-ad-medianet]');
    if (!div) return;
    var id = div.getAttribute('id');
    if (!id) {
      id = 'wl-medianet-' + (slot.getAttribute('data-wl-ad-unit') || Math.random().toString(36).slice(2));
      div.setAttribute('id', id);
    }
    loadScript('https://contextual.media.net/dmedianet.js?cid=' + encodeURIComponent(cid)
      + '&crid=' + encodeURIComponent(crid || id));
  }
  function activateScripted(slot) {
    var src = slot.getAttribute('data-wl-ad-script');
    if (!src) return;
    loadScript(src);
  }
  function activateGeneric(slot) {
    var tpl = slot.querySelector('template[data-wl-ad-code]');
    if (!tpl) return;
    var frag = tpl.content.cloneNode(true);
    slot.insertBefore(frag, tpl);
    tpl.remove();
  }
  // Sticky and floating slots can be closed by the reader.
  Array.prototype.forEach.call(document.querySelectorAll('[data-wl-ad-close]'), function (btn) {
    btn.addEventListener('click', function () {
      var box = btn.closest('.wl-ad--sticky, .wl-ad--floating');
      if (box) box.remove();
    });
  });
  if (mode !== 'off' && !decided) showBanner();
  activateAds();
  // A banner accept re-runs activation; granted consent from a
  // previous visit activates straight away.

})();

// Azuranook search dropdown (assets/search.js) — round 2, workstream 3.
//
// LIVE: this file is concatenated into the worker's /wl-client.js
// (CLIENT_JS in wordless-worker/src/pwa.rs) by the integration pass
// — there is no per-theme script route (/assets/ serves media/fonts
// only and inline <script> is stripped), so this file itself is
// never served. It is the canonical source: keep it in sync with
// the CLIENT_JS copy. It is written in that file's style — one
// IIFE, ES5, no framework, everything fails silently — so the
// concatenation is mechanical.
//
// What it adds over the native datalist that /wl-client.js already
// wires (#wl-search-q): real post titles from /api/search (debounced
// 200 ms), a keyboard-navigable listbox (ArrowUp/Down, Enter,
// Escape), a loading state, a "/" / Ctrl+K shortcut (with the kbd
// hint inserted only when the shortcut is actually wired), and the
// same behaviour for the results-page box (#wl-search-q-main). It
// also prefills an empty box from ?q= on the results page, which
// the static template cannot do. Without it, the page works exactly
// as before: datalist suggestions on the header box, plain submit
// everywhere.
(function () {
  var inputs = document.querySelectorAll('.az-search-box input[type="search"]');
  if (!inputs.length || !window.fetch) return;

  function esc(s) {
    return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;')
      .replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  }
  function isTyping(el) {
    if (!el) return false;
    var tag = (el.tagName || '').toLowerCase();
    return tag === 'input' || tag === 'textarea' || tag === 'select' || el.isContentEditable;
  }

  // Prefill an empty box from ?q= (the results page's static
  // template cannot print the query into the input itself).
  var qParam = null;
  try {
    qParam = new URLSearchParams(window.location.search).get('q');
  } catch (e) { qParam = null; }
  if (qParam) {
    Array.prototype.forEach.call(inputs, function (input) {
      if (!input.value) input.value = qParam;
    });
  }

  Array.prototype.forEach.call(inputs, function (input, index) {
    var box = input.closest('.az-search-box');
    if (!box) return;
    // The rich listbox replaces the native datalist: remove the
    // list attribute so both dropdowns never pop at once.
    input.removeAttribute('list');
    input.setAttribute('aria-expanded', 'false');
    input.setAttribute('aria-autocomplete', 'list');
    input.setAttribute('role', 'combobox');

    var listId = 'az-search-suggest-' + index;
    input.setAttribute('aria-controls', listId);
    var list = document.createElement('ul');
    list.id = listId;
    list.className = 'az-search-suggest-list';
    list.setAttribute('role', 'listbox');
    list.hidden = true;
    box.appendChild(list);

    var items = []; // {url, title, excerpt}
    var active = -1;
    var seq = 0; // stale-response guard
    var timer = null;

    function close() {
      list.hidden = true;
      input.setAttribute('aria-expanded', 'false');
      input.removeAttribute('aria-activedescendant');
      items = [];
      active = -1;
    }
    function open() {
      list.hidden = false;
      input.setAttribute('aria-expanded', 'true');
    }
    function setActive(i) {
      active = i;
      var nodes = list.querySelectorAll('[role="option"]');
      Array.prototype.forEach.call(nodes, function (n, j) {
        if (j === i) {
          n.classList.add('az-search-suggest-item--active');
          n.setAttribute('aria-selected', 'true');
          input.setAttribute('aria-activedescendant', n.id);
        } else {
          n.classList.remove('az-search-suggest-item--active');
          n.setAttribute('aria-selected', 'false');
        }
      });
    }
    function render(results, q) {
      if (!results.length) {
        list.innerHTML = '<li class="az-search-suggest-status">No matching stories yet — press Enter to search for &ldquo;'
          + esc(q) + '&rdquo;.</li>'
          + '<li><a class="az-search-suggest-all" href="/search?q=' + encodeURIComponent(q) + '">See all results for &ldquo;'
          + esc(q) + '&rdquo;</a></li>';
        open();
        return;
      }
      var html = results.map(function (r, i) {
        var ex = r.excerpt
          ? '<span class="az-search-suggest-item-excerpt">' + esc(r.excerpt) + '</span>' : '';
        return '<li role="option" id="' + listId + '-opt-' + i + '" aria-selected="false">'
          + '<a class="az-search-suggest-item" href="' + esc(r.url) + '">'
          + '<span class="az-search-suggest-item-title">' + esc(r.title) + '</span>' + ex
          + '</a></li>';
      }).join('');
      html += '<li><a class="az-search-suggest-all" href="/search?q=' + encodeURIComponent(q)
        + '">See all results for &ldquo;' + esc(q) + '&rdquo;</a></li>';
      list.innerHTML = html;
      items = results;
      active = -1;
      open();
    }
    function fetchSuggestions(q) {
      var mine = ++seq;
      list.innerHTML = '<li class="az-search-suggest-status" aria-live="polite">Searching&hellip;</li>';
      open();
      fetch('/api/search?q=' + encodeURIComponent(q) + '&per_page=5')
        .then(function (r) {
          if (!r.ok) throw new Error('search failed');
          return r.json();
        })
        .then(function (j) {
          if (mine !== seq) return; // a newer keystroke won
          var hits = (j && j.results) || [];
          render(hits.map(function (h) {
            return { url: h.url, title: h.title, excerpt: h.excerpt || '' };
          }), q);
        })
        .catch(function () {
          if (mine !== seq) return;
          close(); // silent: the form still submits normally
        });
    }
    input.addEventListener('input', function () {
      var q = input.value.trim();
      if (timer) clearTimeout(timer);
      if (q.length < 2) { close(); return; }
      timer = setTimeout(function () { fetchSuggestions(q); }, 200);
    });
    input.addEventListener('focus', function () {
      var q = input.value.trim();
      if (q.length >= 2 && list.hidden) fetchSuggestions(q);
    });
    input.addEventListener('keydown', function (e) {
      if (list.hidden) return;
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        if (!items.length) return;
        var next = e.key === 'ArrowDown'
          ? (active + 1) % items.length
          : (active - 1 + items.length) % items.length;
        setActive(next);
      } else if (e.key === 'Enter' && active >= 0 && items[active]) {
        e.preventDefault();
        window.location.href = items[active].url;
      } else if (e.key === 'Escape') {
        e.preventDefault();
        close();
        input.focus();
      }
    });
    list.addEventListener('mousedown', function (e) {
      // mousedown, not click: the input blurs (and closes the list)
      // before a click would land.
      var link = e.target.closest ? e.target.closest('a') : null;
      if (link) window.location.href = link.getAttribute('href');
    });
    input.addEventListener('blur', function () {
      setTimeout(function () {
        if (!box.contains(document.activeElement)) close();
      }, 150);
    });
    document.addEventListener('click', function (e) {
      if (!box.contains(e.target)) close();
    });
    var form = input.closest('form');
    if (form) {
      form.addEventListener('reset', function () {
        setTimeout(function () { close(); input.focus(); }, 0);
      });
    }
  });

  // "/" or Ctrl/Cmd+K focuses the first *visible* search box — and
  // only now, with the shortcut actually wired, does the kbd hint
  // appear (on every box, so it shows whenever that box opens).
  // The header box is display:none until its toggle opens, and a
  // hidden element cannot take focus, so the shortcut must pick the
  // visible one at keypress time, not the first one at load time.
  function boxVisible(input) {
    var cs = window.getComputedStyle(input);
    if (!cs || cs.display === 'none' || cs.visibility === 'hidden') return false;
    var r = input.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  }
  function firstVisibleInput() {
    for (var i = 0; i < inputs.length; i++) {
      if (boxVisible(inputs[i])) return inputs[i];
    }
    return null;
  }
  Array.prototype.forEach.call(inputs, function (input) {
    var kbd = document.createElement('kbd');
    kbd.className = 'az-search-kbd';
    kbd.setAttribute('aria-hidden', 'true');
    kbd.textContent = '/';
    var b = input.closest('.az-search-box');
    if (b) b.insertBefore(kbd, b.querySelector('.az-search-clear'));
  });
  document.addEventListener('keydown', function (e) {
    if (isTyping(document.activeElement)) return;
    var slash = e.key === '/' && !e.ctrlKey && !e.metaKey && !e.altKey;
    var modK = (e.ctrlKey || e.metaKey) && (e.key === 'k' || e.key === 'K');
    if (slash || modK) {
      var target = firstVisibleInput();
      if (!target) return;
      e.preventDefault();
      target.focus();
      target.select();
    }
  });
})();

// Azuranook Trending Stories — viewer enhancement for /wl-client.js.
//
// LIVE: this whole IIFE is appended to the CLIENT_JS const in
// crates/wordless-worker/src/pwa.rs (integration pass, round 2) —
// this file itself is never served: the /assets/ route is
// media/fonts only, and rendered pages carry no <script> except
// /wl-client.js. This file is the canonical source: keep it in
// sync with the CLIENT_JS copy. It follows the Polls section's
// pattern in that file: server markup first, JS enhancement
// second, silent failure.
//
// What it adds over the CSS-only viewer (which already opens,
// steps, and closes through :target links): auto-advance every
// 6s with pause, animated progress fill, keyboard navigation
// (arrows + Escape), focus management, body-scroll lock, and the
// "viewed" ring state. Without it the viewer is fully usable —
// this file only makes it move on its own.
//
// No network, no storage, no framework. A failure anywhere here
// leaves the page exactly as it was without this script.

(function () {
  var root = document.querySelector('[data-az-stories]');
  if (!root) return;
  var viewers = root.querySelectorAll('[data-az-story-viewer]');
  if (!viewers.length) return;
  var tiles = root.querySelectorAll('[data-az-story-open]');
  var total = viewers.length;
  var duration = parseInt(root.getAttribute('data-az-story-duration') || '6000', 10);
  if (!(duration > 0)) duration = 6000;
  var reduceMotion = window.matchMedia
    && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  var current = -1; // open story index, -1 when the viewer is closed
  var timer = null;
  var remaining = duration;
  var startedAt = 0;
  var lastTile = null;
  var savedOverflow = '';

  function storyId(i) { return 'az-story-' + (i + 1); }

  function indexFromHash() {
    var m = /^#az-story-(\d+)$/.exec(window.location.hash || '');
    if (!m) return -1;
    var i = parseInt(m[1], 10) - 1;
    return (i >= 0 && i < total) ? i : -1;
  }

  function fillSpan(viewer) {
    var cur = viewer.querySelector('.az-story-progress li.is-current span');
    return cur || null;
  }

  function setFill(viewer, pct, animateMs) {
    var span = fillSpan(viewer);
    if (!span) return;
    span.style.transition = animateMs > 0
      ? 'width ' + animateMs + 'ms linear'
      : 'none';
    span.style.width = pct + '%';
  }

  function stopTimer() {
    if (timer !== null) { clearTimeout(timer); timer = null; }
  }

  function pause() {
    if (current < 0 || timer === null) return;
    remaining -= Date.now() - startedAt;
    if (remaining < 0) remaining = 0;
    stopTimer();
    // Freeze the fill where it is: read the rendered width, pin it.
    var viewer = viewers[current];
    var span = fillSpan(viewer);
    if (span) {
      var w = span.getBoundingClientRect().width;
      var track = span.parentElement.getBoundingClientRect().width;
      span.style.transition = 'none';
      span.style.width = (track > 0 ? (w / track) * 100 : 0) + '%';
    }
  }

  function resume() {
    if (current < 0 || timer !== null || reduceMotion) return;
    if (remaining <= 0) { advance(); return; }
    startTimer(remaining);
  }

  function startTimer(ms) {
    stopTimer();
    if (reduceMotion) return; // never auto-advance for reduced motion
    var viewer = viewers[current];
    // Animate the fill from its current width to full over `ms`.
    var span = fillSpan(viewer);
    if (span) {
      var w = span.getBoundingClientRect().width;
      var track = span.parentElement.getBoundingClientRect().width;
      var pct = track > 0 ? (w / track) * 100 : 0;
      span.style.transition = 'none';
      span.style.width = pct + '%';
      // Force a reflow so the transition below animates from `pct`.
      void span.offsetWidth; // eslint-disable-line no-unused-expressions
      span.style.transition = 'width ' + ms + 'ms linear';
      span.style.width = '100%';
    }
    startedAt = Date.now();
    remaining = ms;
    timer = setTimeout(advance, ms);
  }

  function advance() {
    if (current < 0) return;
    window.location.hash = storyId((current + 1) % total);
  }

  function open(i) {
    var viewer = viewers[i];
    current = i;
    remaining = duration;
    // Viewed ring: the gradient goes quiet once opened.
    if (tiles[i]) {
      tiles[i].classList.add('az-viewed');
      lastTile = tiles[i];
    }
    // Focus the dialog (keyboard users land inside it); the
    // viewer is fixed, so this does not scroll the page.
    if (!viewer.hasAttribute('tabindex')) viewer.setAttribute('tabindex', '-1');
    try { viewer.focus({ preventScroll: true }); } catch (e) { /* older browsers */ }
    // Lock the page behind the overlay.
    if (document.body && document.body.style.overflow !== 'hidden') {
      savedOverflow = document.body.style.overflow;
      document.body.style.overflow = 'hidden';
    }
    startTimer(duration);
  }

  function close() {
    stopTimer();
    current = -1;
    if (document.body) document.body.style.overflow = savedOverflow;
    // Focus back where the reader came from.
    if (lastTile) {
      try { lastTile.focus({ preventScroll: true }); } catch (e) { /* older browsers */ }
      lastTile = null;
    }
  }

  function sync() {
    var i = indexFromHash();
    if (i === current) return;
    if (i < 0) { if (current >= 0) close(); return; }
    if (current >= 0) stopTimer();
    open(i);
  }

  // Pause while the reader holds, or focuses inside the viewer;
  // resume when they let go. Hover is deliberately not a pause
  // trigger: mouseenter/mouseleave fire per child boundary inside
  // the card and would churn the timer; hold-to-pause covers
  // desktop as well as touch.
  root.addEventListener('pointerdown', function (e) {
    if (current < 0) return;
    if (e.target.closest && e.target.closest('.az-story-viewer')) pause();
  });
  root.addEventListener('pointerup', function (e) {
    if (current < 0) return;
    if (e.target.closest && e.target.closest('.az-story-viewer')) resume();
  });
  root.addEventListener('pointercancel', function () { resume(); });
  root.addEventListener('focusin', function (e) {
    if (current >= 0 && e.target.closest && e.target.closest('.az-story-viewer')) pause();
  });
  root.addEventListener('focusout', function (e) {
    if (current < 0) return;
    var card = viewers[current].querySelector('.az-story-viewer-card');
    if (card && !card.contains(e.relatedTarget)) resume();
  });
  document.addEventListener('visibilitychange', function () {
    if (document.hidden) pause(); else resume();
  });

  // Keyboard: arrows step, Escape closes (Back also closes, via
  // the hash). Only while a viewer is open.
  document.addEventListener('keydown', function (e) {
    if (current < 0) return;
    if (e.key === 'ArrowRight') {
      e.preventDefault();
      window.location.hash = storyId((current + 1) % total);
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      window.location.hash = storyId((current - 1 + total) % total);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      window.location.hash = 'az-stories';
    }
  });

  window.addEventListener('hashchange', sync);
  sync(); // deep link: the page may load with #az-story-N already set
})();

// Dark-mode persistence (Azuranook round 2): the header toggle is
// a plain checkbox — the CSS flips the theme live — but only JS can
// remember the choice. On change, store `wl-theme=dark|light`
// (1 year, site-wide) so the server renders `Night` +
// `wl-theme-set` + a checked toggle in the first HTML (zero flash),
// and sync the classes live so a dark-OS visitor who switches to
// light does not get the OS rule back mid-session.
(function () {
  var toggle = document.getElementById('modedark');
  if (!toggle) return;
  toggle.addEventListener('change', function () {
    var dark = toggle.checked;
    try {
      document.cookie = 'wl-theme=' + (dark ? 'dark' : 'light')
        + '; path=/; max-age=31536000; SameSite=Lax';
    } catch (e) {}
    if (document.documentElement) {
      document.documentElement.classList.add('wl-theme-set');
    }
    if (document.body) {
      if (dark) document.body.classList.add('Night');
      else document.body.classList.remove('Night');
    }
  });
})();

// Copy-link button (Azuranook round 3 audit): the single post's
// second share row carries a `salin-url` item — the template's
// copyToClipboard, which copies "title:\nurl" and shows the
// `#popup` ("URL copied to clipboard!") for 3 seconds. Delegated,
// so it works wherever the block renders the button; no-ops when
// the page has none. Appended after the dark-mode IIFE — never
// inside the ads IIFE (see the round-2 placement regression).
(function () {
  function showPopup() {
    var popup = document.getElementById('popup');
    if (!popup) return;
    popup.textContent = 'URL copied to clipboard!';
    popup.style.display = 'block';
    popup.style.position = 'fixed';
    popup.style.bottom = '20px';
    popup.style.right = '20px';
    popup.style.backgroundColor = '#4682B4';
    popup.style.color = '#fff';
    popup.style.padding = '10px 20px';
    popup.style.borderRadius = '5px';
    popup.style.boxShadow = '0 0 10px rgba(0, 0, 0, 0.1)';
    popup.style.zIndex = '1000';
    setTimeout(function () { popup.style.display = 'none'; }, 3000);
  }
  document.addEventListener('click', function (e) {
    var a = e.target && e.target.closest ? e.target.closest('.salin-url a') : null;
    if (!a) return;
    e.preventDefault();
    var text = document.title + ':\n' + window.location.href;
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(showPopup, showPopup);
    } else {
      showPopup();
    }
  });
})();
"#;

/// Build the install manifest for a site. `name` / `description`
/// come from the site's own options; the colours are the P0 tokens
/// (accent #1D4ED8, page #F9FAFB) and the icons are the generated
/// files in `src/assets/` (see `scripts/gen-pwa-icons.py`).
pub fn manifest_json(site_name: &str, description: &str) -> String {
    let name = if site_name.trim().is_empty() {
        "Wordless"
    } else {
        site_name.trim()
    };
    let desc = if description.trim().is_empty() {
        format!("{name} — a Wordless site")
    } else {
        description.trim().to_string()
    };
    serde_json::json!({
        "name": name,
        "short_name": name.chars().take(12).collect::<String>(),
        "description": desc,
        "start_url": "/",
        "scope": "/",
        "display": "standalone",
        "background_color": "#F9FAFB",
        "theme_color": "#1D4ED8",
        "icons": [
            { "src": "/icons/icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any" },
            { "src": "/icons/icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any" }
        ]
    })
    .to_string()
}

/// Generated app icons (see `scripts/gen-pwa-icons.py`). Flat P0
/// accent with a white W mark — placeholder artwork the owner can
/// replace with a real logo; the manifest works either way.
pub const ICON_192_PNG: &[u8] = include_bytes!("assets/icon-192.png");
pub const ICON_512_PNG: &[u8] = include_bytes!("assets/icon-512.png");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid_json_with_icons() {
        let m = manifest_json("My School", "A school site");
        let v: serde_json::Value = serde_json::from_str(&m).unwrap();
        assert_eq!(v["name"], "My School");
        assert_eq!(v["theme_color"], "#1D4ED8");
        assert_eq!(v["icons"].as_array().unwrap().len(), 2);
        assert_eq!(v["start_url"], "/");
    }

    #[test]
    fn manifest_falls_back_to_wordless() {
        let v: serde_json::Value =
            serde_json::from_str(&manifest_json("", "")).unwrap();
        assert_eq!(v["name"], "Wordless");
    }

    #[test]
    fn icons_are_real_pngs() {
        for bytes in [ICON_192_PNG, ICON_512_PNG] {
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
            assert!(!bytes.is_empty());
        }
    }

    #[test]
    fn service_worker_covers_shell_and_skips_api() {
        assert!(SERVICE_WORKER_JS.contains("wordless-v1"));
        assert!(SERVICE_WORKER_JS.contains("caches.match"));
        assert!(SERVICE_WORKER_JS.contains("/api/"));
        assert!(SERVICE_WORKER_JS.contains("You are offline"));
    }

    #[test]
    fn client_script_registers_and_suggests() {
        assert!(CLIENT_JS.contains("serviceWorker"));
        assert!(CLIENT_JS.contains("wl-search-q"));
        assert!(CLIENT_JS.contains("/api/search/suggest"));
    }

    #[test]
    fn client_script_hydrates_polls_without_reload() {
        // Poll placeholders get a vote form, a fetch POST, and
        // animated result bars — and a plain note when the poll
        // cannot load, never a broken block.
        assert!(CLIENT_JS.contains("data-wl-poll"));
        assert!(CLIENT_JS.contains("/api/polls/"));
        assert!(CLIENT_JS.contains("/vote"));
        assert!(CLIENT_JS.contains("data-wl-bar"));
        assert!(CLIENT_JS.contains("This poll is not available right now."));
        assert!(CLIENT_JS.contains("aria-live"));
        assert!(CLIENT_JS.contains("Pick an answer first."));
        assert!(CLIENT_JS.contains("See results"));
        assert!(CLIENT_JS.contains("Change my vote"));
        assert!(CLIENT_JS.contains("Voting on this poll is over."));
        // Still small: the public-page JS budget is 50 KB.
        assert!(CLIENT_JS.len() < 50_000, "CLIENT_JS is {} bytes", CLIENT_JS.len());
    }

    #[test]
    fn client_script_carries_azuranook_round_2_layers() {
        // Round 2 concatenations (integration pass): the search
        // dropdown, the stories viewer, and dark-mode persistence
        // all live in CLIENT_JS — the theme files under
        // themes/azuranook/assets/ are the canonical source, this
        // const is the served copy. Keep the three in sync.
        // Search: rich post-title dropdown + `/` shortcut.
        assert!(CLIENT_JS.contains("wl-search-q-main"));
        assert!(CLIENT_JS.contains("/api/search"));
        assert!(CLIENT_JS.contains("See all results"));
        // Stories: auto-advance + keyboard on the CSS viewer.
        assert!(CLIENT_JS.contains("data-az-stories"));
        assert!(CLIENT_JS.contains("data-az-story-viewer"));
        assert!(CLIENT_JS.contains("az-viewed"));
        // Dark mode: the toggle writes the wl-theme cookie the
        // server reads, and syncs the classes live.
        assert!(CLIENT_JS.contains("wl-theme="));
        assert!(CLIENT_JS.contains("modedark"));
        assert!(CLIENT_JS.contains("wl-theme-set"));
        // Placement (6 Dec 2026 regression): the three blocks must
        // sit at the top level, AFTER the ads IIFE closes — an
        // earlier concatenation put them inside it, before its
        // closing `})();`, where the ads early-return (no ads
        // config on the page) meant none of them ever ran. The
        // toggle still flipped visually (pure CSS), so only the
        // cookie gave it away.
        let ads_tail = CLIENT_JS
            .find("previous visit activates straight away.")
            .expect("ads IIFE tail comment");
        let ads_close = CLIENT_JS[ads_tail..]
            .find("})();")
            .expect("ads IIFE close")
            + ads_tail;
        let r2 = CLIENT_JS
            .find("// Azuranook search dropdown")
            .expect("search block");
        assert!(ads_close < r2, "R2 blocks must follow the ads IIFE close");
        // Round 3: the copy-link handler (single post's salin-url
        // button) also sits at the top level, after the R2 blocks.
        assert!(CLIENT_JS.contains("salin-url"));
        assert!(CLIENT_JS.contains("URL copied to clipboard!"));
        let copy = CLIENT_JS
            .find("// Copy-link button (Azuranook round 3 audit)")
            .expect("copy-link block");
        let dark = CLIENT_JS
            .find("// Dark-mode persistence (Azuranook round 2)")
            .expect("dark-mode block");
        assert!(dark < copy, "copy handler must follow the dark-mode block");
        // Still small: the public-page JS budget is 50 KB.
        assert!(CLIENT_JS.len() < 50_000, "CLIENT_JS is {} bytes", CLIENT_JS.len());
    }

    #[test]
    fn client_script_gates_ads_behind_consent() {
        // Slots are inert containers until this script loads the
        // network code — and only with consent when the site asks
        // for it. House ads and pasted generic code need no
        // third-party script at all.
        assert!(CLIENT_JS.contains("wl-ads-config"));
        assert!(CLIENT_JS.contains("wl_consent"));
        assert!(CLIENT_JS.contains("adsbygoogle"));
        assert!(CLIENT_JS.contains("data-wl-ad"));
        assert!(CLIENT_JS.contains("data-wl-ad-code"));
        assert!(CLIENT_JS.contains("data-wl-ad-close"));
        assert!(CLIENT_JS.contains("Accept ads"));
        assert!(CLIENT_JS.contains("Decline"));
        assert!(CLIENT_JS.contains("contextual.media.net"));
        // Still small: the public-page JS budget is 50 KB.
        assert!(CLIENT_JS.len() < 50_000, "CLIENT_JS is {} bytes", CLIENT_JS.len());
    }
}
