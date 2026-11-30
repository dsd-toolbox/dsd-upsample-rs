#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Release test plan item 1: every target in fuzz/ for FUZZ_HOURS (default 4) hours, all targets at once
# (one process each), -timeout=30, -rss_limit_mb=2048, leak detection on. Passes when every target
# ends without a crash, hang, out-of-memory or leak. Evidence in $GATE_OUT/fuzz/: one log per target
# with libFuzzer's final stats (runs, coverage, corpus size, time), the corpus size, any artifacts.
# Needs the nightly pinned in ci.yml (FUZZ_NIGHTLY) as the default toolchain and cargo-fuzz.
set -eu
cd "$(dirname "$0")/../../fuzz"
out=${GATE_OUT:-../target/gate-out}/fuzz; mkdir -p "$out"
secs=${FUZZ_SECONDS:-$(( ${FUZZ_HOURS:-4} * 3600 ))}  # FUZZ_SECONDS only to test this script; the workflow never sets it
targets=$(cargo fuzz list)
cargo fuzz build
for t in $targets; do
  mkdir -p "corpus/$t" "artifacts/$t"
  # the binary cargo-fuzz built, run directly: the same libFuzzer and sanitizer as `cargo fuzz run`
  ( rc=0
    "target/x86_64-unknown-linux-gnu/release/$t" "corpus/$t" -artifact_prefix="artifacts/$t/" \
      -max_total_time="$secs" -timeout=30 -rss_limit_mb=2048 -print_final_stats=1 -detect_leaks=1 \
      > "$out/$t.log" 2>&1 || rc=$?
    echo "$rc" > "$out/$t.exit" ) &
done
wait
bad=0
for t in $targets; do
  rc=$(cat "$out/$t.exit")
  find "corpus/$t" -type f 2>/dev/null | wc -l > "$out/$t.corpus-files"
  echo "== $t: exit $rc, corpus files $(cat "$out/$t.corpus-files")"
  grep -E "^stat::|Done [0-9]+ runs" "$out/$t.log" | tail -12 || true
  [ "$rc" -eq 0 ] || { bad=1; tail -30 "$out/$t.log"; }
done
if [ -d artifacts ] && [ -n "$(find artifacts -type f | head -1)" ]; then echo "crash artifacts:"; find artifacts -type f; bad=1; cp -r artifacts "$out/"; fi
[ "$bad" -eq 0 ] && echo "fuzz: all targets clean" || { echo "fuzz: FAILED" >&2; exit 1; }
