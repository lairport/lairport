"""Serves the @lairport/core check page, the article native.opener opens, the file native.files.download
saves and the page a corecheck:// link opens, and prints each result.

    python3 server.py [port]
"""
import http.server
import sys
import urllib.parse
from pathlib import Path

HERE = Path(__file__).parent
ARTICLE = b"""<!doctype html><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Acme terms</title><body style="font: 18px system-ui; padding: 16px">
<h1>Acme terms of service</h1><p>Opened in the in-app browser.</p></body>"""

REPORT = b"Receipts for December\n"


class Handler(http.server.SimpleHTTPRequestHandler):
    # How many times a browser loaded the article, which the page reads back.
    visits = 0

    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(HERE / "page"), **kwargs)

    def do_GET(self):
        url = urllib.parse.urlparse(self.path)
        if url.path == "/result":
            query = urllib.parse.parse_qs(url.query)
            verdict = "PASS" if query.get("pass") == ["true"] else "FAIL"
            print(verdict, query.get("name", [""])[0], query.get("detail", [""])[0], flush=True)
            return self.reply(204, b"")
        if url.path == "/terms":
            Handler.visits += 1
            print("VISIT", Handler.visits, flush=True)
            return self.reply(200, ARTICLE, "text/html")
        if url.path == "/report.txt":
            return self.reply(200, REPORT, "text/plain")
        if url.path.startswith("/linked/"):
            return self.reply(200, (HERE / "page" / "linked.html").read_bytes(), "text/html")
        if url.path == "/visits":
            return self.reply(200, str(Handler.visits).encode(), "text/plain")
        super().do_GET()

    def reply(self, status, body, kind=None):
        self.send_response(status)
        if kind:
            self.send_header("Content-Type", kind)
            self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


port = int(sys.argv[1]) if len(sys.argv) > 1 else 8000
http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler).serve_forever()
