"""Serves the transfer check page, the files it downloads, and the endpoints it uploads to, and
prints each result the page reports. With --no-share the page leaves out the share sheet, which needs
someone, or a script, to close it.

    python3 server.py [port] [--no-share]
"""
import hashlib
import http.server
import json
import sys
import time
import urllib.parse
from pathlib import Path

HERE = Path(__file__).parent
# 4 MiB the page downloads, then uploads again, so the server can check every byte came back.
BIG = bytes((index * 7 + index // 251) % 256 for index in range(4 * 1024 * 1024))
TOKEN = "check-token=="
ETAG = '"big-1"'
SHARES = "--no-share" not in sys.argv


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(HERE / "page"), **kwargs)

    def do_GET(self):
        url = urllib.parse.urlparse(self.path)
        if url.path == "/stolen":
            return self.stolen()
        if url.path == "/result":
            query = urllib.parse.parse_qs(url.query)
            verdict = "PASS" if query.get("pass") == ["true"] else "FAIL"
            # One write, so two results at the same moment stay on their own lines.
            sys.stdout.write(f"{verdict} {query.get('name', [''])[0]} {query.get('detail', [''])[0]}\n")
            sys.stdout.flush()
            return self.answer(204, b"")
        if url.path == "/big.bin":
            # Written in parts, so the app hears progress more than once.
            self.send_file_head(200, len(BIG))
            for at in range(0, len(BIG), 256 * 1024):
                self.wfile.write(BIG[at : at + 256 * 1024])
                self.wfile.flush()
            return
        if url.path == "/large.bin":
            size = int(urllib.parse.parse_qs(url.query)["size"][0])
            self.send_file_head(200, size)
            for at in range(0, size, len(BIG)):
                self.wfile.write(BIG[: size - at])
            return
        if url.path == "/slow.bin":
            # Would take 20 seconds, so the page can cancel it.
            self.send_file_head(200, len(BIG))
            for at in range(0, len(BIG), 32 * 1024):
                self.wfile.write(BIG[at : at + 32 * 1024])
                self.wfile.flush()
                time.sleep(0.15)
            return
        if url.path == "/cut.bin":
            # The connection ends halfway, each time the whole file is asked for. Only the rest comes whole.
            asked = self.headers.get("Range", "")
            if not asked:
                self.send_file_head(200, len(BIG), {"ETag": ETAG, "Accept-Ranges": "bytes"})
                self.wfile.write(BIG[: len(BIG) // 2])
                return
            start = int(asked.removeprefix("bytes=").removesuffix("-"))
            if start == 0 or self.headers.get("If-Range") != ETAG:
                return self.answer(400, b"{}")
            part = f"bytes {start}-{len(BIG) - 1}/{len(BIG)}"
            self.send_file_head(206, len(BIG) - start, {"ETag": ETAG, "Content-Range": part})
            self.wfile.write(BIG[start:])
            return
        if url.path == "/shares":
            return self.answer(200, json.dumps(SHARES).encode())
        if url.path == "/expired.pdf":
            return self.answer(403, b'{"message":"Invalid signature."}')
        if url.path == "/":
            # Laravel's XSRF-TOKEN cookie, which a form upload sends back as a header.
            self.cookie = f"XSRF-TOKEN={urllib.parse.quote(TOKEN)}; Path=/"
        super().do_GET()

    def send_file_head(self, status, size, headers={}):
        self.send_response(status)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Length", str(size))
        for name, value in headers.items():
            self.send_header(name, value)
        self.end_headers()

    def stolen(self):
        """The page asks for this address only with files the app must refuse, before it connects."""
        print("FAIL stolen: the app sent", self.command, "for a file outside its folders", flush=True)
        self.close_connection = True
        self.answer(200, b"{}")

    def end_headers(self):
        if getattr(self, "cookie", None):
            self.send_header("Set-Cookie", self.cookie)
            self.cookie = None
        super().end_headers()

    def do_PUT(self):
        if self.path == "/stolen":
            return self.stolen()
        if self.path == "/slow":
            # Reads at 200 KB a second until the app cancels.
            while self.rfile.read(32 * 1024):
                time.sleep(0.15)
            return
        # A path upload: the file itself is the body.
        body = self.rfile.read(int(self.headers["Content-Length"]))
        same = hashlib.sha256(body).digest() == hashlib.sha256(BIG).digest()
        self.answer(200, json.dumps({"ok": same, "size": len(body), "header": self.headers.get("X-Check"), "sound": body[4:8] == b"ftyp"}).encode())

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


class Server(http.server.ThreadingHTTPServer):
    def handle_error(self, request, client_address):
        # A transfer the page cancels closes its connection.
        if not isinstance(sys.exc_info()[1], ConnectionError):
            super().handle_error(request, client_address)


port = next((int(word) for word in sys.argv[1:] if word.isdigit()), 8000)
Server(("0.0.0.0", port), Handler).serve_forever()
