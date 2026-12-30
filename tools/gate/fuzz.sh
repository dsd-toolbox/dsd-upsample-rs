#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Release test plan item 1: every target in fuzz/ for FUZZ_HOURS (default 4) hours, all targets at once
# (one process each), -timeout=30, -rss_limit_mb=2048, leak detection on. Passes when every target
# ends with exit 0 and leaves no crash-, timeout-, oom- or leak- artifact (slow-unit-* is a warning). Evidence in $GATE_OUT/fuzz/: one log per target
# with libFuzzer's final stats (runs, coverage, corpus size, time), the corpus size, any artifacts.
# A second stage (corpus/ already holds the first one's inputs) also reads the inputs that earlier fuzz runs saved on the
# branch deep-corpus of `origin`; without that branch it says so and runs as before. The first stage never reads them: it
# searches on its own. The number of attempts depends on the inputs a run collects, so it says little by itself: the table
# at the end (also coverage.txt) shows the code reached beside the last release's (fuzz-coverage.txt). Less is a warning.
# Needs the nightly pinned in ci.yml (FUZZ_NIGHTLY) as the default toolchain, cargo-fuzz and taskset (util-linux).
# Every target runs on one CPU of its own: with threads on, the threads of a conversion all count coverage in the same memory, and on
# several CPUs that costs ten times the CPU time (an input of 7 s took 41 s, over the limit). So this stage
# hardly ever finds a race between threads: that is the part of the `tsan` job, whose conversions run with threads on several CPUs.
set -eu
cd "$(dirname "$0")/../../fuzz"
out=${GATE_OUT:-../target/gate-out}/fuzz; mkdir -p "$out"
secs=${FUZZ_SECONDS:-$(( ${FUZZ_HOURS:-4} * 3600 ))}  # FUZZ_SECONDS only to test this script; the workflow never sets it
targets=$(cargo fuzz list)
cargo fuzz build
# the CPUs this job may use, one per line in random order, so that two jobs on one machine do not take the same ones
cpus=$(taskset -cp $$ | sed 's/.*: //' | tr ',' '\n' | while IFS=- read -r a b; do seq "$a" "${b:-$a}"; done | shuf)
[ -n "$cpus" ] || { echo "fuzz: no CPU list from taskset" >&2; exit 1; }
stage=first; saved=
if [ -n "$(find corpus -type f 2>/dev/null | head -n 1)" ]; then
  stage=second; saved=target/saved-inputs; rm -rf "$saved"; mkdir -p "$saved"
  if git fetch -q origin deep-corpus && git -C .. archive -o "$PWD/target/saved-inputs.tar" FETCH_HEAD corpus &&
    tar -xf target/saved-inputs.tar --strip-components=1 -C "$saved"; then
    echo "fuzz: second stage, with $(find "$saved" -type f | wc -l) saved inputs of deep-corpus $(git rev-parse FETCH_HEAD)"
  else
    rm -rf "$saved"; saved=
    echo "::warning::fuzz: second stage without saved inputs: the branch deep-corpus could not be read"
  fi
fi
n=0
for t in $targets; do
  cpu=$(echo "$cpus" | sed -n "$((n % $(echo "$cpus" | wc -l) + 1))p"); n=$((n + 1)); echo "$t: CPU $cpu"
  mkdir -p "corpus/$t" "artifacts/$t"
  # committed seed inputs (fuzz/seeds/<target>/), read in addition to the corpus; new inputs go to corpus/
  seeds=; [ -d "seeds/$t" ] && seeds="seeds/$t"
  more=; [ -n "$saved" ] && [ -d "$saved/$t" ] && more="$saved/$t"
  # the binary cargo-fuzz built, run directly: the same libFuzzer and sanitizer as `cargo fuzz run`
  ( rc=0
    taskset -c "$cpu" "target/x86_64-unknown-linux-gnu/release/$t" "corpus/$t" ${seeds:+"$seeds"} ${more:+"$more"} -artifact_prefix="artifacts/$t/" \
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
# The table: attempts and code reached, for the second stage beside the last release that fuzz-coverage.txt lists.
{
  echo "# $stage stage, $secs s per target: target attempts code-reached release its-attempts its-code-reached"
  for t in $targets; do
    runs=$(sed -n 's/^stat::number_of_executed_units: *//p' "$out/$t.log" | tail -n 1)
    cov=$(grep -oE ' cov: [0-9]+' "$out/$t.log" | tail -n 1 | tr -dc 0-9 || true)
    prev=; [ "$stage" = first ] || prev=$(awk -v t="$t" '$2 == t { l = $1 " " $3 " " $4 } END { print l }' ../tools/gate/fuzz-coverage.txt)
    echo "$t ${runs:--} ${cov:--} ${prev:-- - -}"
  done
} > "$out/coverage.txt"
cat "$out/coverage.txt"
awk '/^#/ || $6 == "-" { next }
  $3 == "-" { print "::warning::fuzz: " $1 ": no figure for the code reached in its log"; next }
  $3 < $6 { print "::warning::fuzz: " $1 " reached less code than in " $4 ": " $3 ", then " $6 " (not a failure)" }' "$out/coverage.txt"
# Failure classes: crash, timeout, out-of-memory, leak. libFuzzer's slow-unit-* files only report an
# input slower than about 1 s (the real limit is -timeout=30); they are a warning, not a failure.
if [ -d artifacts ]; then
  slow=$(find artifacts -type f -name 'slow-unit-*')
  if [ -n "$slow" ]; then
    echo "warning: slow units (not a failure):"
    for f in $slow; do echo "  $f ($(wc -c < "$f") bytes)"; done
    grep -h "slow-unit\|Slowest unit" "$out"/*.log 2>/dev/null | tail -10 || true
  fi
  fails=$(find artifacts -type f ! -name 'slow-unit-*')
  if [ -n "$fails" ]; then echo "crash artifacts:"; echo "$fails"; bad=1; fi
  cp -r artifacts "$out/"
fi
[ "$bad" -eq 0 ] && echo "fuzz: all targets clean" || { echo "fuzz: FAILED" >&2; exit 1; }
