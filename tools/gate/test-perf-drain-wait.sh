#!/usr/bin/env bash
# Tests the two perf-drain steps of job `perf` in .forgejo/workflows/candidate-gate.yml ("Wait until the
# perf host is drained", "Give the perf host its other runners back"): each step's own shell is cut out of
# the workflow and run against a fake perf-drain.sh. The real script lives on the perf host.
# Job `baseline` of perf-baseline.yml must have the same two steps, word for word, around its timings.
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
  sed -i "s#/perf-drain/#$tmp/drain/#g; s#/perf-drain-request#$tmp/request#g" "$2"
}
cut_step "Wait until the perf host is drained" "$tmp/wait.sh"
cut_step "Give the perf host its other runners back" "$tmp/done.sh"
host() { # fresh fake host: "script" (exit code, state line), "state-only" or "none"
  rm -rf "$tmp/drain" "$tmp/request"; rm -f "$tmp"/perf-asked-*
  case "$1" in
    script)
      mkdir "$tmp/drain"; echo "$3" > "$tmp/drain/state"
      printf 'echo "called: $*"; echo "request: ${PERF_REQUEST_DIR-none} ${PERF_REQUEST_ID-none}"; cat "$PERF_DRAIN_STATE"; exit %s\n' "$2" > "$tmp/drain/perf-drain.sh" ;;
    state-only) mkdir "$tmp/drain"; echo "state=drained" > "$tmp/drain/state" ;;
  esac
}
check() { # name, step, expected exit, expected log text ("" = no output at all)
  env -u PERF_DRAIN_STATE -u PERF_REQUEST_DIR RUNNER_TEMP="$tmp" PERF_REQUEST_ID=7-perf timeout 5 bash -e "$tmp/$2.sh" > "$tmp/out" 2>&1; rc=$?
  if [ "$rc" = "$3" ] && { if [ -n "$4" ]; then grep -qxF -- "$4" "$tmp/out"; else [ ! -s "$tmp/out" ]; fi; }; then echo "ok   $1"
  else echo "FAIL $1 (exit $rc, wanted $3 and '$4')"; sed 's/^/     /' "$tmp/out"; fail=1; fi
}
host script 0 state=drained
check "done gives nothing back when the job never asked" "done" 0 ""
check "wait asks through the shared script" wait 0 "called: wait"
check "wait hands over the state file" wait 0 "state=drained"
check "done goes to the shared script" "done" 0 "called: done"
check "wait sends no request when the host has no request directory" wait 0 "request: none 7-perf"
check "done sends no request when the host has no request directory" "done" 0 "request: none 7-perf"
mkdir "$tmp/request"
check "wait names the request directory and the id" wait 0 "request: $tmp/request 7-perf"
check "done names the same directory and id" "done" 0 "request: $tmp/request 7-perf"
host script 1 state=cap-reached
check "a failed wait fails the job" wait 1 "state=cap-reached"
check "a refused done does not fail the job" "done" 0 "called: done"
host state-only
check "a state file without the script fails the job" wait 1 "this host has a drain state file but no perf-drain.sh to ask with: not measuring"
host none
check "a host without a drain goes on" wait 0 "no drain on this host"
check "done is silent without a drain" "done" 0 ""
# perf-baseline.yml has the same two steps, options such as `if: always()` included
whole_step() { # workflow, step name: the step's lines, without comments between steps
  awk -v name="      - name: $2" '$0 == name {s=1; print; next} s && /^      (- |#)/ {exit} s {print}' "$1"
}
base=.forgejo/workflows/perf-baseline.yml
for step in "Wait until the perf host is drained" "Give the perf host its other runners back"; do
  if [ -n "$(whole_step "$base" "$step")" ] && [ "$(whole_step "$wf" "$step")" = "$(whole_step "$base" "$step")" ]; then
    echo "ok   perf-baseline: same step \"$step\""
  else echo "FAIL perf-baseline: step \"$step\" is missing or differs from $wf"; fail=1; fi
done
# the order inside each job: builds, wait, measurement, done
order() { # workflow, job: one word per step that builds, waits, measures or gives back
  awk -v want="$2:" '
    /^  [a-z0-9-]+:$/ {job=$1}
    job != want {next}
    /- name: Build / {printf "build "}
    /- name: Wait until the perf host is drained$/ {printf "wait "}
    /- name: (Performance against the previous release|Time )/ {printf "measure "}
    /- name: Give the perf host its other runners back$/ {printf "done "}
  ' "$1"
}
# the id is set once for the whole job, so that both steps send the same one
ids() { # workflow, job
  awk -v want="$2:" '
    /^  [a-z0-9-]+:$/ {job=$1; part=""}
    job != want {next}
    /^    [a-z-]+:/ {part=$1}
    /PERF_REQUEST_ID:/ {printf "%s%s ", part, substr($0, index($0, ":") + 1)}
  ' "$1"
}
same() { # name, got, wanted
  if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: $2"; fail=1; fi
}
same "step order of perf" "$(order "$wf" perf)" "build wait measure done "
same "step order of baseline" "$(order "$base" baseline)" "build wait measure measure measure measure done "
# shellcheck disable=SC2016 # the workflow expression is compared as text
same "request id of perf" "$(ids "$wf" perf)" 'env: ${{ github.run_id }}-perf '
# shellcheck disable=SC2016
same "request id of baseline" "$(ids "$base" baseline)" 'env: ${{ github.run_id }}-baseline '
# every timed test build is made before the wait, with the flags and target directory it is timed with
timed=$(grep -c 'per_stage_times' "$base"); built=$(grep -c -- '--no-run$' "$base")
same "baseline builds each timed test first" "$built" "$timed"
exit $fail
