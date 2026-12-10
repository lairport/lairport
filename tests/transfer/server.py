"""Serves the transfer check page, the files it downloads, and the endpoints it uploads to, and
prints each result the page reports.

    python3 server.py [port]
"""
import hashlib
import http.server
import json
import sys
import urllib.parse
from pathlib import Path

HERE = Path(__file__).parent
# 4 MiB the page downloads, then uploads again, so the server can check every byte came back.
BIG = bytes((index * 7 + index // 251) % 256 for index in range(4 * 1024 * 1024))
TOKEN = "check-token=="


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(HERE / "page"), **kwargs)

    def do_GET(self):
        url = urllib.parse.urlparse(self.path)
        if url.path == "/result":
            query = urllib.parse.parse_qs(url.query)
            verdict = "PASS" if query.get("pass") == ["true"] else "FAIL"
            print(verdict, query.get("name", [""])[0], query.get("detail", [""])[0], flush=True)
            return self.answer(204, b"")
        if url.path == "/big.bin":
            # Written in parts, so the app hears progress more than once.
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Length", str(len(BIG)))
            self.end_headers()
            for at in range(0, len(BIG), 256 * 1024):
                self.wfile.write(BIG[at : at + 256 * 1024])
                self.wfile.flush()
            return
        if url.path == "/expired.pdf":
            return self.answer(403, b'{"message":"Invalid signature."}')
        if url.path == "/":
            # Laravel's XSRF-TOKEN cookie, which a form upload sends back as a header.
            self.cookie = f"XSRF-TOKEN={urllib.parse.quote(TOKEN)}; Path=/"
        super().do_GET()

    def end_headers(self):
        if getattr(self, "cookie", None):
            self.send_header("Set-Cookie", self.cookie)
            self.cookie = None
        super().end_headers()

    def do_PUT(self):
        # A path upload: the file itself is the body.
        body = self.rfile.read(int(self.headers["Content-Length"]))
        same = hashlib.sha256(body).digest() == hashlib.sha256(BIG).digest()
        self.answer(200, json.dumps({"ok": same, "size": len(body), "header": self.headers.get("X-Check")}).encode())

    def do_POST(self):
        # A File upload: a multipart form, as Laravel parses it.
        body = self.rfile.read(int(self.headers["Content-Length"]))
        if self.path == "/invalid":
            return self.answer(422, b'{"errors":{"photo":["The photo must be an image."]}}')
        checks = {
            "multipart": self.headers.get("Content-Type", "").startswith("multipart/form-data; boundary="),
            "csrf": self.headers.get("X-XSRF-TOKEN") == TOKEN,
            "file": b'name="clip"; filename="clip.bin"' in body and BIG[:65536] in body,
            "method": b'name="_method"\r\n\r\nPUT\r\n' in body,
            "caption": b'name="caption"\r\n\r\nLunch\r\n' in body,
        }
        self.answer(201, json.dumps({"ok": all(checks.values()), "checks": checks, "size": len(body)}).encode())

    def answer(self, status, body):
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


port = int(sys.argv[1]) if len(sys.argv) > 1 else 8000
http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler).serve_forever()
