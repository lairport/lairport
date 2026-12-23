"""Serves the camera check page, prints each result it reports, and keeps each upload it sends.

    python3 server.py [port]
"""
import email.parser
import email.policy
import http.server
import sys
import urllib.parse
from pathlib import Path

HERE = Path(__file__).parent
UPLOADS = HERE / "out" / "uploads"


class Handler(http.server.SimpleHTTPRequestHandler):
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
            return
        if url.path == "/clip.mp4":
            # A one-second video for the page to save to the library.
            data = (HERE / "fixtures" / "clip.mp4").read_bytes()
            self.send_response(200)
            self.send_header("Content-Type", "video/mp4")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return
        super().do_GET()

    def do_POST(self):
        # The page uploads each file as a multipart form, as an Inertia form with a File does.
        body = self.rfile.read(int(self.headers["Content-Length"]))
        if self.path == "/raw":
            # The app uploads a file by its path as the whole body, with no form around it.
            UPLOADS.mkdir(parents=True, exist_ok=True)
            (UPLOADS / "kept.mp4").write_bytes(body)
            print("UPLOAD", f"kept.mp4={len(body)}", flush=True)
            self.answer(str(len(body)))
            return
        head = f"Content-Type: {self.headers['Content-Type']}\r\n\r\n".encode()
        form = email.parser.BytesParser(policy=email.policy.HTTP).parsebytes(head + body)
        UPLOADS.mkdir(parents=True, exist_ok=True)
        sizes = []
        for part in form.iter_parts():
            if part.get_filename():
                data = part.get_payload(decode=True)
                (UPLOADS / Path(part.get_filename()).name).write_bytes(data)
                sizes.append(f"{part.get_filename()}={len(data)}")
        print("UPLOAD", " ".join(sizes), flush=True)
        self.answer(" ".join(sizes))

    def answer(self, text):
        self.send_response(200)
        self.send_header("Content-Type", "text/plain")
        self.end_headers()
        self.wfile.write(text.encode())

    def log_message(self, *args):
        pass


port = int(sys.argv[1]) if len(sys.argv) > 1 else 8000
http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler).serve_forever()
