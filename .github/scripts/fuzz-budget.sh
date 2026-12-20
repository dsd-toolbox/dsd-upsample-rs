#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Run every fuzz target for a fixed number of seconds, one after another.
#
#   .github/scripts/fuzz-budget.sh SECONDS
#
# Needs cargo-fuzz on PATH and the nightly toolchain as default (FUZZ_NIGHTLY in
# .github/workflows/ci.yml). New corpus entries go to fuzz/corpus/<target>/, which is
# gitignored. Committed seeds are only read. A crash, timeout, oom or leak fails the run.
set -euo pipefail
cd "$(dirname "$0")/../.."

budget=${1:-}
if [[ ! $budget =~ ^[0-9]+$ ]] || [ "$budget" -lt 1 ]; then
  echo "usage: fuzz-budget.sh SECONDS" >&2
  exit 2
fi

cd fuzz
command -v cargo >/dev/null
cargo fuzz list >/dev/null
echo "== fuzz build"
cargo fuzz build
host=$(rustc -vV | sed -n 's/^host: //p')
[ -n "$host" ] || { echo "fuzz-budget: rustc -vV has no host" >&2; exit 1; }

find_bin() {
  # cargo-fuzz follows CARGO_TARGET_DIR when it is set, and otherwise writes under fuzz/target.
  # Take the newest binary so a leftover copy in the other directory is not what runs.
  t=$1
  best=""
  best_m=0
  candidates=()
  if [ -n "${CARGO_TARGET_DIR:-}" ]; then
    candidates+=("$CARGO_TARGET_DIR/$host/release/$t" "$CARGO_TARGET_DIR/release/$t")
  fi
  candidates+=("target/$host/release/$t" "target/release/$t")
  for p in "${candidates[@]}"; do
    if [ -x "$p" ]; then
      m=$(stat -c %Y "$p")
      if [ "$m" -ge "$best_m" ]; then
        best=$p
        best_m=$m
      fi
    fi
  done
  [ -n "$best" ] || return 1
  printf '%s\n' "$best"
}

targets=$(cargo fuzz list)
for t in $targets; do
  bin=$(find_bin "$t") || { echo "fuzz-budget: no binary for $t" >&2; exit 1; }
  mkdir -p "corpus/$t" "artifacts/$t"
  args=("corpus/$t")
  if [ -d "seeds/$t" ]; then
    args+=("seeds/$t")
  fi
  echo "== $t for ${budget}s ($bin)"
  "$bin" "${args[@]}" \
    -artifact_prefix="artifacts/$t/" \
    -max_total_time="$budget" \
    -timeout=30 \
    -rss_limit_mb=2048 \
    -print_final_stats=1 \
    -detect_leaks=1
done

if [ -d artifacts ]; then
  fails=$(find artifacts -type f ! -name 'slow-unit-*' || true)
  if [ -n "$fails" ]; then
    echo "fuzz-budget: crash artifacts:" >&2
    printf '%s\n' "$fails" >&2
    exit 1
  fi
fi
echo "fuzz-budget: all targets finished ${budget}s clean"
