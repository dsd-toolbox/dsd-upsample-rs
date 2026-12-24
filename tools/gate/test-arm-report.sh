#!/usr/bin/env bash
# Tests the step "ARM status" of job `arm-report` in .forgejo/workflows/candidate-gate.yml: the step's own
# shell is cut out of the workflow and run against a fake server on 127.0.0.1. As on the real server, the
# token that posts the status may not touch issues.
# Usage: tools/gate/test-arm-report.sh   (no lab needed; ends in a few seconds)
set -u
cd "$(dirname "$0")/../.." || exit 1
wf=.forgejo/workflows/candidate-gate.yml
tmp=$(mktemp -d); server=
trap '[ -z "$server" ] || kill "$server" 2>/dev/null; rm -rf "$tmp"' EXIT
fail=0
awk '
  $0 == "      - name: ARM status" {s=1; next}
  s && /^( {0,5}[^ ]|      - )/ {exit}
  s && /^        run: \|/ {r=1; next}
  r {sub(/^          /, ""); print}
' "$wf" > "$tmp/step.sh"
[ -s "$tmp/step.sh" ] || { echo "FAIL: step \"ARM status\" not found in $wf"; exit 1; }
# the label is named in the workflow only; the fake server offers the one the step looks for, next to another
label=$(sed -n 's/.*l\["name"\] == "\([^"]*\)".*/\1/p' "$tmp/step.sh")
[ -n "$label" ] || { echo "FAIL: the step names no label for the issue"; exit 1; }
cat > "$tmp/server.py" <<'PY'
import http.server, json, os, sys
tmp, label = sys.argv[1:]
class H(http.server.BaseHTTPRequestHandler):
    def answer(self, code, data):
        raw = json.dumps(data).encode()
        self.send_response(code)
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)
    def handle_one(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
        who = (self.headers.get("Authorization") or "").replace("token ", "")
        path = self.path.split("?")[0].replace("/repos/o/r", "")
        allowed = who == ("status-token" if path.startswith("/statuses/") else "job-token")
        with open(tmp + "/calls", "a") as f:
            print(self.command, path, who, body, file=f)
        if not allowed:
            return self.answer(403, {})
        if self.command == "POST":
            return self.answer(201, {"number": 7})
        if path == "/labels":
            return self.answer(200, [{"id": 5, "name": label}, {"id": 6, "name": "other"}])
        return self.answer(200, [{"title": "ARM red on 01234567: arm64=failure"}] if os.path.exists(tmp + "/open") else [])
    do_GET = do_POST = handle_one
    def log_message(self, *a):
        pass
s = http.server.HTTPServer(("127.0.0.1", 0), H)
with open(tmp + "/port.new", "w") as f:
    f.write(str(s.server_port))
os.rename(tmp + "/port.new", tmp + "/port")
s.serve_forever()
PY
python3 -I "$tmp/server.py" "$tmp" "$label" & server=$!
for _ in $(seq 100); do [ -e "$tmp/port" ] && break; sleep 0.1; done
[ -e "$tmp/port" ] || { echo "FAIL: the fake server did not start"; exit 1; }
step() { # result of job arm64, wanted exit code
  : > "$tmp/calls"
  RESULTS=$1 NAMES=arm64 SHA=0123456789abcdef TOKEN=status-token ISSUE_TOKEN=job-token REPO=o/r \
    API="http://127.0.0.1:$(cat "$tmp/port")" RUN_URL=http://lab/runs/1 no_proxy='*' \
    timeout 20 bash -e "$tmp/step.sh" > "$tmp/out" 2>&1; rc=$?
  [ "$rc" = "$2" ] && return
  echo "FAIL arm64=$1: exit $rc, wanted $2"; sed 's/^/     /' "$tmp/out"; fail=1
}
calls() { # name, pattern, wanted number of calls
  n=$(grep -cE -- "$2" "$tmp/calls")
  if [ "$n" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1 ($n calls, wanted $3)"; sed 's/^/     /' "$tmp/calls"; fail=1; fi
}
step success 0
calls "a green result posts a green status" '^POST /statuses/0123456789abcdef .*"state":"success"' 1
calls "a green result opens no issue" '/issues' 0
step cancelled 0
calls "a red result posts a red status" '^POST /statuses/0123456789abcdef .*"state":"failure"' 1
calls "a red result opens one labelled issue" '^POST /issues .*"ARM red on 01234567: arm64=cancelled".*"labels": \[5\]' 1
touch "$tmp/open"
step failure 0
calls "an open issue for the commit is not repeated" '^POST /issues' 0
# the link in the status and the issue: the server's run pages use the run number, not the run id
if awk '/^  arm-report:$/ {j=1} j' "$wf" | grep -qF "/actions/runs/\${{ github.run_number }}"; then echo "ok   link to the run"
else echo "FAIL link to the run"; fail=1; fi
exit $fail
