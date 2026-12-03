#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Release test plan item 2, "a one-hour run of the CLI's batch mode": rounds of the CLI's batch mode
# over a fixed set of generated files until HOUR_SECONDS (default 3600) have passed. Each round is one
# batch process under the counting allocator (tools/gate/count-alloc.c): the live heap at its exit
# (the idle point between rounds) must be equal every round, and the process's peak resident memory
# and the cgroup's peak are recorded every round as observations against a stated ceiling
# (CEILING_MB, default 2048). The set is generated (the music set is not on the runners): DSD64, DSD128
# and DSD256 stereo and 6-channel, PCM 44.1 to 352.8 kHz and 48 to 192 kHz, mono, stereo and 6-channel.
# Evidence: $GATE_OUT/hour-run.tsv. Needs target/release/dsd-upsample.
set -eu
cd "$(dirname "$0")/../.."
out=${GATE_OUT:-target/gate-out}; mkdir -p "$out"
secs=${HOUR_SECONDS:-3600}; ceiling=${CEILING_MB:-2048}
w=$(mktemp -d); trap 'rm -rf "$w"' EXIT
cli=$PWD/target/release/dsd-upsample
cc -O2 -shared -fPIC tools/gate/count-alloc.c -o "$w/count-alloc.so"
g() { "$cli" gen "$@" >/dev/null; }
mkdir "$w/in"
g "$w/in/d64s.dsf" --rate 64 --seconds 20 --channels 2 --level -12
g "$w/in/d64m6.dsf" --rate 64 --seconds 10 --channels 6 --level -18
g "$w/in/d128s.dff" --rate 128 --seconds 10 --channels 2 --level -9
g "$w/in/d256s.dsf" --rate 256 --seconds 8 --channels 2 --level -15
for fs in 44100 88200 176400 352800 48000 96000 192000; do
  g "$w/in/p$fs-24.wav" --fs "$fs" --seconds 10 --channels 2 --bits 24 --level -6
done
g "$w/in/p44100-16m.wav" --fs 44100 --seconds 10 --channels 1 --bits 16 --level -3
g "$w/in/p96000-m6.wav" --fs 96000 --seconds 6 --channels 6 --bits 24 --level -9
echo "round	seconds	exit	live_bytes_at_exit	live_blocks	peak_rss_kb	cgroup_peak_mb" > "$out/hour-run.tsv"
start=$(date +%s); n=0; first=; bad=0
while [ $(( $(date +%s) - start )) -lt "$secs" ]; do
  n=$((n+1)); rm -rf "$w/o"; mkdir "$w/o"
  t0=$(date +%s)
  # peak RSS of the batch process from /usr/bin/time-free /proc sampling: VmHWM at its end
  LD_PRELOAD="$w/count-alloc.so" "$cli" "$w"/in/* --out-dir "$w/o" --rate 128 --jobs 4 2> "$w/err" > /dev/null &
  pid=$!; hwm=0
  while kill -0 $pid 2>/dev/null; do
    v=$(sed -n 's/^VmHWM:[[:space:]]*\([0-9]*\) kB/\1/p' /proc/$pid/status 2>/dev/null || true); [ -n "$v" ] && hwm=$v
    sleep 1
  done
  rc=0; wait $pid || rc=$?
  live=$(sed -n 's/^count-alloc: live_bytes=\([0-9]*\) live_blocks=\([0-9]*\)$/\1\t\2/p' "$w/err" | tail -1)
  cg=$(cat /sys/fs/cgroup/memory.peak 2>/dev/null || echo 0); cg=$((cg / 1048576))
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$n" $(( $(date +%s) - t0 )) "$rc" "$live" "$hwm" "$cg" | tee -a "$out/hour-run.tsv"
  [ "$rc" -eq 0 ] || { echo "round $n: the batch failed (exit $rc)" >&2; tail -5 "$w/err" >&2; bad=1; }
  b=$(echo "$live" | cut -f1); [ -n "$first" ] || first=$b
  [ "$b" = "$first" ] || { echo "round $n: live heap at exit $b differs from round 1 ($first)" >&2; bad=1; }
  [ $((hwm / 1024)) -le "$ceiling" ] || { echo "round $n: peak RSS $((hwm / 1024)) MB above the ceiling $ceiling MB" >&2; bad=1; }
done
echo "hour-run: $n rounds in $(( $(date +%s) - start )) s"
[ "$bad" -eq 0 ] && echo "hour-run: passed" || { echo "hour-run: FAILED" >&2; exit 1; }
