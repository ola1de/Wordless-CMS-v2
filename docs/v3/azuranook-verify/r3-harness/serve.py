#!/usr/bin/env python3
"""Round 3 radius verify server (local only).

Maps / -> out/home.html, /search -> out/search.html, any other
slug-like path -> out/single.html, /theme.css -> the dumped exact
served stylesheet (out/theme.css), /assets/* -> the theme assets,
/media/az/* -> the verify media dir. Ignores query strings.
"""
import http.server
import os
import urllib.parse

ROOT = "/home/hatch/workspace/wordless/wordless-rust"
OUT = os.path.join(ROOT, "docs/v3/azuranook-verify/out")
MEDIA = os.path.join(ROOT, "docs/v3/azuranook-verify/media")
ASSETS = os.path.join(ROOT, "themes/azuranook/assets")

MIME = {".html": "text/html", ".css": "text/css", ".js": "text/javascript",
        ".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".png": "image/png",
        ".woff2": "font/woff2", ".svg": "image/svg+xml"}


class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        # The renderer URL-encodes the media path (/media/az%2Fimg01_0.jpg),
        # so decode before routing.
        path = urllib.parse.unquote(urllib.parse.urlparse(self.path).path)
        if path in ("/", "/index.html"):
            f = os.path.join(OUT, "home.html")
        elif path == "/search":
            f = os.path.join(OUT, "search.html")
        elif path == "/search-thumb":
            # Round 3: minimal page carrying the exact
            # .az-search-card-thumb markup from search_page.rs:248,
            # for a computed-style check of that rule.
            f = "/tmp/az-verify-r3/search-thumb.html"
        elif path == "/theme.css":
            f = os.path.join(OUT, "theme.css")
        elif path.startswith("/assets/"):
            f = os.path.join(ASSETS, path[len("/assets/"):])
        elif path.startswith("/media/az/"):
            f = os.path.join(MEDIA, path[len("/media/az/"):])
        elif path in ("/favicon.ico",):
            self.send_response(204)
            self.end_headers()
            return
        else:
            # Any slug-like path renders the single post.
            f = os.path.join(OUT, "single.html")
        if not os.path.isfile(f):
            self.send_response(404)
            self.end_headers()
            self.wfile.write(b"not found: " + path.encode())
            return
        ext = os.path.splitext(f)[1].lower()
        self.send_response(200)
        self.send_header("Content-Type", MIME.get(ext, "application/octet-stream"))
        self.send_header("Content-Length", str(os.path.getsize(f)))
        self.end_headers()
        with open(f, "rb") as fh:
            self.wfile.write(fh.read())


if __name__ == "__main__":
    http.server.ThreadingHTTPServer(("127.0.0.1", 8932), H).serve_forever()
