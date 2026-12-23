#!/usr/bin/env bash
# Tests the "Wait until the perf host is drained" step of .forgejo/workflows/candidate-gate.yml:
# the step's own shell is cut out of the workflow and run against a fake state file.
# Usage: tools/gate/test-perf-drain-wait.sh   (no lab needed; each case ends in under a second)
set -u
cd "$(dirname "$0")/../.."
wf=.forgejo/workflows/candidate-gate.yml
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
# the run block of the step named "Wait until the perf host is drained", up to the next step
awk '
  /- name: Wait until the perf host is drained/ {s=1; next}
  s && /^        run: \|/ {r=1; next}
  r && /^      - / {exit}
  r {sub(/^          /, ""); print}
' "$wf" > "$tmp/step.sh"
[ -s "$tmp/step.sh" ] || { echo "FAIL: wait step not found in $wf"; exit 1; }
sed -i "s#/perf-drain/state#$tmp/state#g; s#sleep 20#sleep 0.1#" "$tmp/step.sh"
fail=0
check() { # name, expected exit, expected log text, state file content ("-" = no file)
  rm -f "$tmp/state"
  [ "$4" = "-" ] || printf '%b' "$4" > "$tmp/state"
  timeout 5 bash -e "$tmp/step.sh" > "$tmp/out" 2>&1; rc=$?
  if [ "$rc" = "$2" ] && grep -q -- "$3" "$tmp/out"; then echo "ok   $1"
  else echo "FAIL $1 (exit $rc, wanted $2 and '$3')"; sed 's/^/     /' "$tmp/out"; fail=1; fi
}
check "drained with extra lines" 0 "state: state=drained" 'state=drained\nwaited=12\nunits=0\n'
check "bare drained" 0 "state: drained" 'drained\n'
check "cap-reached exits at once" 1 "hit its drain cap" 'state=cap-reached\nwaited=14400\nunits=2\n'
check "cap-reached shows the state file" 1 "units=2" 'state=cap-reached\nunits=2\n'
# no state ever, or an empty one: reads as missing and keeps waiting (the 5 s timeout ends it: exit 124)
check "missing file keeps waiting" 124 "state: missing" "-"
check "empty file reads as missing" 124 "state: missing" ''
check "draining keeps waiting" 124 "state: state=draining" 'state=draining\nstate=drained\n'
exit $fail
