#!/usr/bin/env bash
# Tests the two perf-drain steps of job `perf` in .forgejo/workflows/candidate-gate.yml ("Wait until the
# perf host is drained", "Give the perf host its other runners back"): each step's own shell is cut out of
# the workflow and run against a fake perf-drain.sh. The real script lives on the perf host.
# Usage: tools/gate/test-perf-drain-wait.sh   (no lab needed; ends in under a second)
set -u
cd "$(dirname "$0")/../.." || exit 1
wf=.forgejo/workflows/candidate-gate.yml
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
fail=0
cut_step() { # step name, output file: the run block of that step, up to the next step
  awk -v name="      - name: $1" '
    $0 == name {s=1; next}
    s && /^      - / {exit}
    s && /^        run: \|/ {r=1; next}
    r {sub(/^          /, ""); print}
  ' "$wf" > "$2"
  [ -s "$2" ] || { echo "FAIL: step \"$1\" not found in $wf"; exit 1; }
  sed -i "s#/perf-drain/#$tmp/drain/#g" "$2"
}
cut_step "Wait until the perf host is drained" "$tmp/wait.sh"
cut_step "Give the perf host its other runners back" "$tmp/done.sh"
host() { # fresh fake host: "script" (exit code, state line), "state-only" or "none"
  rm -rf "$tmp/drain"
  case "$1" in
    script)
      mkdir "$tmp/drain"; echo "$3" > "$tmp/drain/state"
      printf 'echo "called: $*"; cat "$PERF_DRAIN_STATE"; exit %s\n' "$2" > "$tmp/drain/perf-drain.sh" ;;
    state-only) mkdir "$tmp/drain"; echo "state=drained" > "$tmp/drain/state" ;;
  esac
}
check() { # name, step, expected exit, expected log text ("" = no output at all)
  env -u PERF_DRAIN_STATE timeout 5 bash -e "$tmp/$2.sh" > "$tmp/out" 2>&1; rc=$?
  if [ "$rc" = "$3" ] && { if [ -n "$4" ]; then grep -qxF -- "$4" "$tmp/out"; else [ ! -s "$tmp/out" ]; fi; }; then echo "ok   $1"
  else echo "FAIL $1 (exit $rc, wanted $3 and '$4')"; sed 's/^/     /' "$tmp/out"; fail=1; fi
}
host script 0 state=drained
check "wait asks through the shared script" wait 0 "called: wait"
check "wait hands over the state file" wait 0 "state=drained"
check "done goes to the shared script" "done" 0 "called: done"
host script 1 state=cap-reached
check "a failed wait fails the job" wait 1 "state=cap-reached"
check "a refused done does not fail the job" "done" 0 "called: done"
host state-only
check "a state file without the script fails the job" wait 1 "this host has a drain state file but no perf-drain.sh to ask with: not measuring"
host none
check "a host without a drain goes on" wait 0 "no drain on this host"
check "done is silent without a drain" "done" 0 ""
# the order inside job `perf`: builds, wait, measurement, done
order=$(awk '
  /^  [a-z0-9-]+:$/ {job=$1}
  job != "perf:" {next}
  /- name: Build the previous release$/ {printf "build "}
  /- name: Wait until the perf host is drained$/ {printf "wait "}
  /- name: Performance against the previous release/ {printf "measure "}
  /- name: Give the perf host its other runners back$/ {printf "done "}
' "$wf")
if [ "$order" = "build wait measure done " ]; then echo "ok   step order"
else echo "FAIL step order: $order"; fail=1; fi
exit $fail
