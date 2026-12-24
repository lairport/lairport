"""Serves the custom plugin check page, and prints each result the page reports.

    python3 server.py [port]
"""
import http.server
import sys
import urllib.parse
from pathlib import Path

HERE = Path(__file__).parent


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(HERE / "page"), **kwargs)

    def do_GET(self):
        url = urllib.parse.urlparse(self.path)
        if url.path != "/result":
            return super().do_GET()
        query = urllib.parse.parse_qs(url.query)
        print(*(query.get(part, [""])[0] for part in ("verdict", "name", "detail")), flush=True)
        self.send_response(204)
        self.end_headers()

    def log_message(self, *args):
        pass


port = int(sys.argv[1]) if len(sys.argv) > 1 else 8000
http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler).serve_forever()
