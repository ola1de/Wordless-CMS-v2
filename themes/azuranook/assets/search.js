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
