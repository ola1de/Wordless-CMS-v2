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
