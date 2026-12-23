"""Serves the media check page and its audio, and prints each result the page reports. It answers
`Range` requests, which the phones' players send, and refuses /refused.m4a with 403, as a server
does for private audio.

    python3 server.py [port]
"""
import http.server
import re
import sys
import urllib.parse
from pathlib import Path

HERE = Path(__file__).parent
PIECE = 64 * 1024


class Handler(http.server.SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(HERE / "page"), **kwargs)

    def do_GET(self):
        url = urllib.parse.urlparse(self.path)
        if url.path == "/result":
            query = urllib.parse.parse_qs(url.query)
            verdict = "PASS" if query.get("pass") == ["true"] else "FAIL"
            print(verdict, query.get("name", [""])[0], query.get("detail", [""])[0], flush=True)
            self.send_response(204)
            self.end_headers()
        elif url.path == "/refused.m4a":
            self.send_error(403)
        elif url.path.endswith(".m4a"):
            self.send_audio(Path(self.translate_path(self.path)))
        else:
            super().do_GET()

    def send_audio(self, file):
        if not file.is_file():
            return self.send_error(404)
        size = file.stat().st_size
        start, end = 0, size - 1
        # `bytes=100-199`, `bytes=100-` to the end, or `bytes=-100` for the last 100.
        asked = re.fullmatch(r"bytes=(\d*)-(\d*)", self.headers.get("Range", ""))
        if asked and any(asked.groups()):
            first, last = asked.groups()
            if first:
                start, end = int(first), min(int(last or end), end)
            else:
                start = max(0, size - int(last))
            if start > end:
                self.send_response(416)
                self.send_header("Content-Range", f"bytes */{size}")
                self.send_header("Content-Length", "0")
                self.end_headers()
                return
            self.send_response(206)
            self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
        else:
            self.send_response(200)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Type", "audio/mp4")
        self.send_header("Content-Length", str(end - start + 1))
        self.end_headers()
        left = end - start + 1
        with file.open("rb") as audio:
            audio.seek(start)
            try:
                while left and (piece := audio.read(min(PIECE, left))):
                    self.wfile.write(piece)
                    left -= len(piece)
            except ConnectionError:
                # The player has what it needs, and asks for another part.
                self.close_connection = True

    def log_message(self, *args):
        pass


port = int(sys.argv[1]) if len(sys.argv) > 1 else 8000
http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler).serve_forever()
