#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# The one command a change must pass before it is pushed (`make check`): format, lints and the fast
# unit tests, in debug. Quiet when green (one line per step); the full output of the step that fails.
# CI's `test` job runs this same script, so the two cannot drift. Release tests, the full musl
# suite, the full MSRV tests, full Miri and the long fuzz run after merge (docs/ci.md).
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
  else
    printf 'FAIL  %s: %s\n' "$name" "$*"
    cat "$log"
    exit 1
  fi
}
step fmt cargo fmt --all --check
step clippy cargo clippy --locked --workspace --all-targets -- -D warnings
step test cargo test --locked --workspace
step quality-compare-tests python3 -I tools/quality/test_compare.py
step modcheck-tests python3 -I tools/quality/test_modcheck.py
step gate-tests python3 -I tools/gate/test_check_candidate_gate.py
step speed-tests python3 -I tools/speed/test_timeit.py
step miri-partition python3 -I .github/scripts/test_miri_partition.py
echo "check: all steps passed"
