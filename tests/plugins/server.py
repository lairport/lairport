"""Serves the plugins check page and what its steps ask for, and prints each result the page reports.

    python3 server.py [port]
"""
import base64
import hashlib
import http.server
import struct
import sys
import urllib.parse
from pathlib import Path

HERE = Path(__file__).parent


class Handler(http.server.SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(HERE / "page"), **kwargs)

    def do_GET(self):
        url = urllib.parse.urlparse(self.path)
        if url.path == "/result":
            query = urllib.parse.parse_qs(url.query)
            line = " ".join(query.get(part, [""])[0] for part in ("verdict", "name", "detail"))
            # One write, so two results at the same moment stay on their own lines.
            sys.stdout.write(line.replace("\n", " ") + "\n")
            sys.stdout.flush()
            self.answer(204)
        elif url.path == "/header":
            self.answer(200, self.headers.get("X-Check", "none").encode())
        elif url.path == "/socket":
            self.echo()
        elif url.path.startswith("/updates/"):
            # The app has the newest version.
            self.answer(204)
        else:
            super().do_GET()

    def answer(self, status, body=b""):
        self.send_response(status)
        if status != 204:
            self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def echo(self):
        """A WebSocket that sends each short message back, after the X-Check header it was opened with."""
        accept = self.headers["Sec-WebSocket-Key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", base64.b64encode(hashlib.sha1(accept.encode()).digest()).decode())
        self.end_headers()
        self.close_connection = True
        while head := self.rfile.read(2):
            kind, size = head[0] & 0x0F, head[1] & 0x7F
            if size == 126:
                size = struct.unpack("!H", self.rfile.read(2))[0]
            mask = self.rfile.read(4)
            data = bytes(byte ^ mask[at % 4] for at, byte in enumerate(self.rfile.read(size)))
            if kind == 1:
                data = f"{self.headers.get('X-Check')} {data.decode()}".encode()
            # Messages and the close go back as they came, and need no more than one length byte.
            if kind in (1, 8):
                self.wfile.write(bytes([0x80 | kind, len(data)]) + data)
            if kind == 8:
                return

    def log_message(self, *args):
        pass


port = int(sys.argv[1]) if len(sys.argv) > 1 else 8000
http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler).serve_forever()
