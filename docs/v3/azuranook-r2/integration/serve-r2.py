"""Azuranook round-2 integration verification server.

Serves the seeded renders from /tmp/az-r2/out on 127.0.0.1:8945,
with the REAL served bytes where they matter:
  /theme.css    -> style.css + dark.css + search.css + stories.css
                   (the AZURANOOK_THEME_STYLE_CSS concat, /tmp/az-r2/theme.css)
  /wl-client.js -> the real CLIENT_JS const (/tmp/az-r2/wl-client.js)
  /assets/*     -> themes/azuranook/assets/* from disk (header-footer.css,
                   category.css now serve, like the real /assets/ route)
  /media/az/*   -> the verify media dir
  /             -> honours the wl-theme cookie (dark -> home-dark.html,
                   light -> home-light.html), like the real server-side
                   render — so a toggle + reload proves persistence.
  /api/search/suggest and /api/search -> canned JSON for the Osimhen
                   post, so the suggestion dropdown can be exercised.
Every request is logged to /tmp/az-r2/requests.log for the
zero-third-party check.
"""
import http.server, urllib.parse, os, json

ROOT = '/tmp/az-r2/out'
WS = '/home/hatch/workspace/wordless/wordless-rust'
MEDIA = os.path.join(WS, 'docs/v3/azuranook-verify/media')
LOG = open('/tmp/az-r2/requests.log', 'a')

SUGGEST = {"suggestions": ["osimhen", "osimhen news"]}
SEARCH = {"results": [{"url": "/osimhen-news",
                       "title": "Osimhen scores twice as Galatasaray edge rivals",
                       "excerpt": "Victor Osimhen was on target twice."}]}

class H(http.server.SimpleHTTPRequestHandler):
    def log_message(self, fmt, *args):
        LOG.write("%s %s\n" % (self.path, fmt % args)); LOG.flush()

    def do_GET(self):
        u = urllib.parse.urlparse(self.path)
        p = urllib.parse.unquote(u.path)
        q = urllib.parse.parse_qs(u.query)
        if p == '/':
            cookie = self.headers.get('Cookie', '')
            if 'wl-theme=dark' in cookie:
                return self._send(os.path.join(ROOT, 'home-dark.html'), 'text/html')
            if 'wl-theme=light' in cookie:
                return self._send(os.path.join(ROOT, 'home-light.html'), 'text/html')
            return self._send(os.path.join(ROOT, 'home.html'), 'text/html')
        if p == '/home-dark':
            return self._send(os.path.join(ROOT, 'home-dark.html'), 'text/html')
        if p == '/home-light':
            return self._send(os.path.join(ROOT, 'home-light.html'), 'text/html')
        if p == '/theme.css':
            return self._send('/tmp/az-r2/theme.css', 'text/css')
        if p == '/wl-client.js':
            return self._send('/tmp/az-r2/wl-client.js', 'text/javascript')
        if p == '/sw.js':
            self.send_response(404); self.end_headers(); return
        if p == '/manifest.webmanifest':
            return self._send_bytes(b'{"name":"x"}', 'application/manifest+json')
        if p == '/api/search/suggest':
            return self._send_bytes(json.dumps(SUGGEST).encode(), 'application/json')
        if p == '/api/search':
            return self._send_bytes(json.dumps(SEARCH).encode(), 'application/json')
        if p.startswith('/assets/'):
            return self._send(os.path.join(WS, 'themes/azuranook', p[1:]), self._mime(p))
        if p.startswith('/media/az/'):
            return self._send(os.path.join(MEDIA, os.path.basename(p)), 'image/jpeg')
        if p == '/adekunle-gold-appreciates-olamide-for-career-boost':
            return self._send(os.path.join(ROOT, 'single.html'), 'text/html')
        if p == '/search':
            term = (q.get('q') or [''])[0]
            if 'zzz' in term:
                return self._send(os.path.join(ROOT, 'search-empty.html'), 'text/html')
            return self._send(os.path.join(ROOT, 'search.html'), 'text/html')
        if p == '/category/entertainment':
            if q.get('page') == ['2']:
                return self._send(os.path.join(ROOT, 'entertainment-p2.html'), 'text/html')
            return self._send(os.path.join(ROOT, 'entertainment-p1.html'), 'text/html')
        if p == '/category/news':
            return self._send(os.path.join(ROOT, 'news-p1.html'), 'text/html')
        if p == '/category/scholarships':
            return self._send(os.path.join(ROOT, 'scholarships.html'), 'text/html')
        self.send_response(404); self.end_headers(); self.wfile.write(b'not found: ' + p.encode())

    def _mime(self, p):
        return {'woff2': 'font/woff2', 'png': 'image/png', 'css': 'text/css',
                'js': 'text/javascript'}.get(p.rsplit('.', 1)[-1], 'application/octet-stream')

    def _send(self, path, ct):
        try:
            data = open(path, 'rb').read()
        except FileNotFoundError:
            self.send_response(404); self.end_headers(); self.wfile.write(b'missing ' + path.encode()); return
        self.send_response(200); self.send_header('Content-Type', ct)
        self.send_header('Content-Length', str(len(data))); self.end_headers(); self.wfile.write(data)

    def _send_bytes(self, data, ct):
        self.send_response(200); self.send_header('Content-Type', ct)
        self.send_header('Content-Length', str(len(data))); self.end_headers(); self.wfile.write(data)

http.server.ThreadingHTTPServer(('127.0.0.1', 8945), H).serve_forever()
