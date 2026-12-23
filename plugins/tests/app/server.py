"""Serves the packages check page and what its steps play, download and upload, and prints each
result the page reports.

    python3 server.py [port]
"""
import http.server
import io
import math
import re
import struct
import sys
import time
import urllib.parse
import wave
from pathlib import Path

HERE = Path(__file__).parent
REPORT = b"hello report"


def tone(seconds=120, rate=8000):
    """A quiet tone as a WAV file, which both phones play without a tool to make it."""
    second = b"".join(struct.pack("<h", int(3000 * math.sin(2 * math.pi * 440 * n / rate))) for n in range(rate))
    file = io.BytesIO()
    with wave.open(file, "wb") as audio:
        audio.setnchannels(1)
        audio.setsampwidth(2)
        audio.setframerate(rate)
        audio.writeframes(second * seconds)
    return file.getvalue()


TONE = tone()


class Handler(http.server.SimpleHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(HERE / "page"), **kwargs)

    def do_GET(self):
        url = urllib.parse.urlparse(self.path)
        if url.path == "/result":
            query = urllib.parse.parse_qs(url.query)
            print(*(query.get(part, [""])[0] for part in ("verdict", "name", "detail")), flush=True)
            self.send_response(204)
            self.end_headers()
        elif url.path == "/tone.wav":
            self.send_part(TONE, "audio/wav")
        elif url.path == "/report.txt":
            self.answer(REPORT)
        elif url.path == "/slow.txt":
            self.send_slowly()
        else:
            super().do_GET()

    def do_POST(self):
        # The upload step expects the file back.
        self.answer(self.rfile.read(int(self.headers["Content-Length"])))

    def answer(self, body, type="text/plain"):
        self.send_response(200)
        self.send_header("Content-Type", type)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.write(body)

    def send_part(self, body, type):
        """Answers `Range` requests, which the phones' players send to seek."""
        asked = re.fullmatch(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
        if not asked or int(asked[1]) >= len(body):
            return self.answer(body, type)
        start, end = int(asked[1]), min(int(asked[2] or len(body)), len(body) - 1)
        self.send_response(206)
        self.send_header("Content-Type", type)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Range", f"bytes {start}-{end}/{len(body)}")
        self.send_header("Content-Length", str(end - start + 1))
        self.end_headers()
        self.write(body[start : end + 1])

    def send_slowly(self):
        """Sends a part of the file and then no more, until the page cancels it."""
        self.send_response(200)
        self.send_header("Content-Type", "text/plain")
        self.send_header("Content-Length", str(1024 * 1024))
        self.end_headers()
        self.write(b"x" * 64 * 1024)
        time.sleep(20)
        self.close_connection = True

    def write(self, body):
        try:
            self.wfile.write(body)
        except ConnectionError:
            # The player has what it needs, or the page cancelled.
            self.close_connection = True

    def log_message(self, *args):
        pass


port = int(sys.argv[1]) if len(sys.argv) > 1 else 8000
http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler).serve_forever()
