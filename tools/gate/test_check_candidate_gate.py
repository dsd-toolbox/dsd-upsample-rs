#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Tests for check-candidate-gate.py with a stub of the Forgejo statuses API and a scratch git repo."""
import json
import os
import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
GREEN = set()


class H(BaseHTTPRequestHandler):
    def do_GET(self):
        sha = self.path.split("/commits/")[1].split("/")[0]
        rows = [{"context": "candidate-gate / verdict", "status": "success", "created_at": "2026-11-30T00:00:00Z"}] if sha in GREEN else \
               [{"context": "CI / test (push)", "status": "success", "created_at": "2026-11-30T00:00:00Z"}]
        body = json.dumps(rows).encode()
        self.send_response(200); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)

    def log_message(self, *a):
        pass


def sh(cwd, *a):
    return subprocess.run(a, cwd=cwd, check=True, capture_output=True, text=True,
                          env={**os.environ, "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t"}).stdout.strip()


def commit(d, files, msg):
    for p, t in files.items():
        os.makedirs(os.path.dirname(os.path.join(d, p)) or d, exist_ok=True)
        open(os.path.join(d, p), "w").write(t)
    sh(d, "git", "add", "-A"); sh(d, "git", "commit", "-qm", msg)
    return sh(d, "git", "rev-parse", "HEAD")


def check(d, port, ref):
    env = {**os.environ, "FORGEJO_API": f"http://127.0.0.1:{port}/api/v1", "REPO": "o/r", "FORGEJO_TOKEN": "x"}
    return subprocess.run([sys.executable, os.path.join(HERE, "check-candidate-gate.py"), ref], cwd=d, env=env, capture_output=True, text=True).returncode


def main():
    srv = HTTPServer(("127.0.0.1", 0), H); port = srv.server_port
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    d = tempfile.mkdtemp(); sh(d, "git", "init", "-q", "-b", "main")
    rc = commit(d, {"Cargo.toml": 'version = "1.0.0"\n', "src/lib.rs": "a\n", "CHANGELOG.md": "x\n"}, "candidate")
    sh(d, "git", "tag", "-a", "-m", "rc", "v1.0.0-rc1")
    ok = []
    ok.append(("no verdict is refused", check(d, port, "HEAD") == 1))
    GREEN.add(rc)
    ok.append(("the candidate itself passes", check(d, port, "v1.0.0-rc1") == 0))
    commit(d, {"Cargo.toml": 'version = "1.0.1"\n', "CHANGELOG.md": "y\n", "docs/quality/1.0.1.md": "q\n"}, "release edits")
    ok.append(("version, changelog and quality page only: passes", check(d, port, "HEAD") == 0))
    commit(d, {"src/lib.rs": "b\n"}, "code change")
    ok.append(("a source change after the candidate is refused", check(d, port, "HEAD") == 1))
    d2 = tempfile.mkdtemp(); sh(d2, "git", "init", "-q", "-b", "main")
    rc2 = commit(d2, {"Cargo.toml": 'version = "1.0.0"\nserde = "1"\n'}, "candidate"); sh(d2, "git", "tag", "-a", "-m", "rc", "v1.0.0-rc1"); GREEN.add(rc2)
    commit(d2, {"Cargo.toml": 'version = "1.0.0"\nserde = "2"\n'}, "dependency bump")
    ok.append(("a dependency change in Cargo.toml is refused", check(d2, port, "HEAD") == 1))
    for name, good in ok:
        print(("ok   " if good else "FAIL ") + name)
    sys.exit(0 if all(g for _, g in ok) else 1)


main()
