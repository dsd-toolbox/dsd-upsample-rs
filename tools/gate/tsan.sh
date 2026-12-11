#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Release test plan item 2: ThreadSanitizer over the CLI's batch workers (shared atomic counters, the
# cancel flag, the signal handler). Builds the CLI with -Zsanitizer=thread -Zbuild-std on the pinned
# nightly, runs a multi-file batch and a batch cancelled by SIGINT, and is red on any reported race.
# A positive control (tools/gate/racer.c, a deliberate data race) must fail the same TSAN_OPTIONS.
#   tools/gate/tsan.sh
# Needs clang, rust-src for $FUZZ_NIGHTLY (default nightly-2026-11-01). Evidence goes to $GATE_OUT.
set -eu
cd "$(dirname "$0")/../.."
out=${GATE_OUT:-target/gate-out}; mkdir -p "$out"
nightly=${FUZZ_NIGHTLY:-nightly-2026-11-01}
w=$(mktemp -d); trap 'rm -rf "$w"' EXIT
export TSAN_OPTIONS="halt_on_error=0:exitcode=66:report_signal_unsafe=0"

echo "== positive control: a program with a data race must fail under the same TSAN_OPTIONS"
clang -fsanitize=thread -g -O1 -o "$w/racer" tools/gate/racer.c
if "$w/racer" > "$out/tsan-control.log" 2>&1; then
  echo "POSITIVE CONTROL NOT CAUGHT: ThreadSanitizer did not report the race" >&2; exit 1
fi
grep -m1 "WARNING: ThreadSanitizer" "$out/tsan-control.log" || { echo "control failed without a race report" >&2; exit 1; }
echo "tsan control: caught as expected"

host=$(rustc +"$nightly" -vV | sed -n 's/^host: //p')
RUSTFLAGS="-Zsanitizer=thread" cargo +"$nightly" build --locked -Zbuild-std --target "$host" \
  --target-dir "$w/target" -p dsd-upsample-cli > "$out/tsan-build.log" 2>&1 || { tail -30 "$out/tsan-build.log"; echo "tsan build failed" >&2; exit 1; }
cli="$w/target/$host/debug/dsd-upsample"

"$cli" gen "$w/in.dsf" --rate 64 --seconds 1 --level -6 > /dev/null
i=0; : > "$w/list"
while [ "$i" -lt 24 ]; do ln -sf in.dsf "$w/f$i.dsf"; echo "$w/f$i.dsf" >> "$w/list"; i=$((i+1)); done

echo "== multi-file batch, 4 workers"
mkdir "$w/o1"
rc=0
# shellcheck disable=SC2046
"$cli" $(cat "$w/list") --out-dir "$w/o1" --rate 128 --jobs 4 > "$out/tsan-batch.log" 2>&1 || rc=$?
if [ "$rc" -ne 0 ] || grep -q "WARNING: ThreadSanitizer" "$out/tsan-batch.log"; then
  tail -60 "$out/tsan-batch.log"; echo "tsan: batch run failed or reported a race (exit $rc)" >&2; exit 1
fi
echo "batch: no race"

echo "== batch cancelled by SIGINT while the workers run"
n=0
while [ "$n" -lt 3 ]; do
  rm -rf "$w/o2"; mkdir "$w/o2"
  # shellcheck disable=SC2046
  "$cli" $(cat "$w/list") --out-dir "$w/o2" --rate 128 --jobs 4 > "$out/tsan-cancel-$n.log" 2>&1 &
  pid=$!
  sleep 2
  kill -INT "$pid" 2>/dev/null || true
  rc=0; wait "$pid" || rc=$?
  # 0 (finished first), 130 (interrupted) are the clean ends; 66 is a reported race
  if [ "$rc" -ne 130 ] && [ "$rc" -ne 0 ] || grep -q "WARNING: ThreadSanitizer" "$out/tsan-cancel-$n.log"; then
    tail -60 "$out/tsan-cancel-$n.log"; echo "tsan: cancelled batch reported a race or ended badly (exit $rc)" >&2; exit 1
  fi
  echo "cancel round $n: exit $rc, no race"
  n=$((n+1))
done
echo "tsan: no data race in the batch and cancel paths"
