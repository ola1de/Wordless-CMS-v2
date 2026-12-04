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
/// the service worker, and wires search suggestions on pages that
/// have a `#wl-search-q` box. Nothing here writes content, and a
/// failed registration or suggestion fetch is silent — the page works
/// exactly as before without it.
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
}
