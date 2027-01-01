#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# The one command a change must pass before it is pushed (`make check`): format, lints and the fast
# unit tests, in debug. Quiet when green (one line per step); the full output of the step that fails.
# CI's `test` job runs this same script, so the two cannot drift. Release tests, the full musl
# suite, the full MSRV tests, full Miri and the long fuzz run every night (CONTRIBUTING.md).
# tools/local-ci.sh still runs the full Linux set on one machine.
# Uses the cargo on PATH (CI selects the pinned toolchain with rustup before calling it).
set -u
cd "$(dirname "$0")/.."
log=$(mktemp)
trap 'rm -f "$log"' EXIT
step() {
  name=$1; shift
  if "$@" >"$log" 2>&1; then
    printf 'ok    %s\n' "$name"
    # The log stays hidden, so say how many tests cargo counted in it (the release page adds it up from the jobs that ran on the released commit).
    awk '/^test result: ok\. [0-9]+ passed/ { n += $4 } END { if (n) print "release-figure: tests=" n }' "$log"
  else
    printf 'FAIL  %s: %s\n' "$name" "$*"
    cat "$log"
    exit 1
  fi
}
# CHECK_PARALLEL=1 (CI) builds the tests once and runs their groups at the same time (tools/test-shard.py parallel). CHECK_SHARD runs one group
# alone (`rest` also runs the lints and the Python tests); both unset: everything one after the other, as before.
case "${CHECK_SHARD:-}" in
  mem_length-1|mem_length-2|stability|timing) step "test ($CHECK_SHARD)" python3 -I tools/test-shard.py "$CHECK_SHARD"; echo "check: shard $CHECK_SHARD passed"; exit 0 ;;
esac
step fmt cargo fmt --all --check
step clippy cargo clippy --locked --workspace --all-targets -- -D warnings
if [ "${CHECK_SHARD:-}" = rest ]; then step shard-check python3 -I tools/test-shard.py --check; step "test (rest)" python3 -I tools/test-shard.py rest; elif [ "${CHECK_PARALLEL:-}" = 1 ]; then step "test (one build, groups at once)" python3 -I tools/test-shard.py parallel; else step test cargo test --locked --workspace; fi
step quality-compare-tests python3 -I tools/quality/test_compare.py
step modcheck-tests python3 -I tools/quality/test_modcheck.py
step dut-tests python3 -I tools/quality/test_dut.py
step passages-tests python3 -I tools/passages/test_plan.py
step gate-tests python3 -I tools/gate/test_check_candidate_gate.py
step perf-tests python3 -I tools/gate/test_perf.py
step speed-tests python3 -I tools/speed/test_timeit.py
step instruction-tests python3 -I tools/speed/test_instructions.py
step miri-partition python3 -I .github/scripts/test_miri_partition.py
echo "check: all steps passed"
