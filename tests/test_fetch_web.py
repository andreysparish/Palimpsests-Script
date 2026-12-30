"""The real asking of a host, by the program that fetches a model's file."""

from __future__ import annotations

import hashlib
from pathlib import Path

import pytest

from palimpsests_script import fetch
from palimpsests_script.fetch import FetchRefused

FILE = b"GGUF" + bytes(range(256)) * 40
SHA = hashlib.sha256(FILE).hexdigest()


def test_the_web_asks_once_and_is_not_sent_on_by_itself(tmp_path: Path, monkeypatch) -> None:
    """The real asking, of a host on this machine with a certificate made for the test."""
    import http.server
    import shutil
    import ssl
    import subprocess
    import threading

    if shutil.which("openssl") is None:
        pytest.skip("no openssl to make a certificate with")
    made = subprocess.run(
        [
            shutil.which("openssl"),
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=localhost",
            "-addext",
            "subjectAltName=DNS:localhost",
            "-keyout",
            str(tmp_path / "key.pem"),
            "-out",
            str(tmp_path / "cert.pem"),
        ],
        capture_output=True,
    )
    if made.returncode != 0:
        pytest.skip("openssl made no certificate")
    asked: list[tuple[str, dict]] = []

    class Host(http.server.BaseHTTPRequestHandler):
        def do_GET(self) -> None:
            asked.append((self.path, {name.lower(): value for name, value in self.headers.items()}))
            if self.path == "/file.gguf":
                self.send_response(200)
                self.send_header("Content-Length", str(len(FILE)))
                self.send_header("Set-Cookie", "kept=1")
                self.end_headers()
                self.wfile.write(FILE)
            elif self.path == "/missing":
                self.send_response(404)
                self.end_headers()
            else:
                self.send_response(int(self.path.strip("/")))
                self.send_header("Location", "/file.gguf")
                self.end_headers()

        def log_message(self, *_: object) -> None:
            pass

    server = http.server.HTTPServer(("127.0.0.1", 0), Host)
    serving = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    serving.load_cert_chain(tmp_path / "cert.pem", tmp_path / "key.pem")
    server.socket = serving.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    for name in ("https_proxy", "HTTPS_PROXY", "http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setenv("no_proxy", "*")
    try:
        web = fetch.TheWeb(ssl.create_default_context(cafile=str(tmp_path / "cert.pem")))
        base = f"https://localhost:{server.server_address[1]}"
        for status in (301, 302, 303, 307, 308):
            answer = web.ask(f"{base}/{status}")
            assert (answer.status, answer.headers["location"], list(answer.body)) == (status, "/file.gguf", [])
            answer.close()
        assert [path for path, _ in asked] == ["/301", "/302", "/303", "/307", "/308"], "sent on by nobody"
        assert web.ask(f"{base}/missing").status == 404
        answer = web.ask(f"{base}/file.gguf")
        assert answer.status == 200 and b"".join(answer.body) == FILE
        answer.close()
        answer.close()
        # Nothing of the one who asks is sent, and nothing the host gave is sent back.
        web.ask(f"{base}/missing").close()
        last = asked[-1][1]
        assert "cookie" not in last and "authorization" not in last and last["user-agent"] == "pscript-fetch"
        # A host whose certificate the machine does not know is not spoken to.
        with pytest.raises(FetchRefused, match="could not be reached"):
            fetch.TheWeb().ask(f"{base}/file.gguf")
        for other in ("http://localhost/x", "file:///etc/passwd", "ftp://localhost/x"):
            with pytest.raises(FetchRefused, match="only https"):
                web.ask(other)
        with pytest.raises(FetchRefused, match="could not be reached"):
            web.ask(f"https://local\thost:{server.server_address[1]}/x")
    finally:
        server.shutdown()
        server.server_close()
