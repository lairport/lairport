"""Serves the microphone check page, prints each result it reports, and keeps the recordings it
uploads in out/: the form upload as form.m4a, the upload of the recording's path as raw.m4a, and the
one that was running when the app closed as found.m4a.

    python3 server.py [port]
"""
import email.parser
import email.policy
import http.server
import json
import sys
import urllib.parse
from pathlib import Path

HERE = Path(__file__).parent
OUT = HERE / "out"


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
        super().do_GET()

    def do_POST(self):
        url = urllib.parse.urlparse(self.path)
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        if url.path == "/upload":
            # A Laravel form: the recording in the `file` field, as `native.files.upload` posts a File.
            head = f"Content-Type: {self.headers['Content-Type']}\r\n\r\n".encode()
            form = email.parser.BytesParser(policy=email.policy.default).parsebytes(head + body)
            part = next((p for p in form.iter_parts() if p.get_param("name", header="content-disposition") == "file"), None)
            data, name, kind = (part.get_payload(decode=True), part.get_filename(), part.get_content_type()) if part else (b"", "", "")
            self.save("form.m4a", data, {"name": name, "type": kind})
        elif url.path in ("/raw", "/found"):
            self.save(f"{url.path[1:]}.m4a", body, {})
        else:
            self.send_response(404)
            self.end_headers()

    do_PUT = do_POST

    def save(self, file, data, extra):
        OUT.mkdir(exist_ok=True)
        (OUT / file).write_bytes(data)
        answer = json.dumps({"size": len(data), "mp4": data[4:8] == b"ftyp", **extra}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(answer)))
        self.end_headers()
        self.wfile.write(answer)

    def log_message(self, *args):
        pass


port = int(sys.argv[1]) if len(sys.argv) > 1 else 8000
http.server.ThreadingHTTPServer(("0.0.0.0", port), Handler).serve_forever()
