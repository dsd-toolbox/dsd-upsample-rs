#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Baseline timings at DSD512 and DSD1024 (issue 185, step 1): stereo, from DSF (DSD64) and from PCM (176.4 kHz).
# usage: baseline.sh BIN WORKDIR [SECONDS] [REPS]
# Prints a markdown table: wall seconds (best of REPS), x real time, peak memory (MB), user+sys CPU seconds.
# Run it on a quiet host only (the lab-perf lane). Per-stage ns per sample is not measured here.
set -eu
bin=$1; work=$2; secs=${3:-30}; reps=${4:-3}
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$work"
python3 "$here/gen_signals.py" "$work/pcm.wav" 176400 2 "$secs"
rm -f "$work/dsd64.dsf" "$work/o.dsf"  # left by an earlier run; an existing output is refused since 0.4.2
"$bin" "$work/pcm.wav" "$work/dsd64.dsf" --rate 64
echo "host: $(lscpu | sed -n 's/^Model name: *//p'), $(nproc) threads; $(date -u +%F)"
echo "| Input | Output | Threads | Wall s (best) | x real time | Peak RSS MB | CPU s |"
echo "|---|---|---|--:|--:|--:|--:|"
for src in dsf pcm; do
  in=$work/dsd64.dsf; [ "$src" = pcm ] && in=$work/pcm.wav
  for rate in 512 1024; do
    for mode in all single; do
      flag=""; [ "$mode" = single ] && flag="--single-thread"
      best=""; rss=0; cpu=0
      i=0
      while [ "$i" -lt "$reps" ]; do
        python3 -I "$here/timeit.py" "$work/t.txt" "$bin" "$in" "$work/o.dsf" --rate "$rate" $flag
        set -- $(cat "$work/t.txt")
        if [ -z "$best" ] || awk -v a="$1" -v b="$best" 'BEGIN{exit !(a<b)}'; then best=$1; rss=$2; cpu=$(awk -v a="$3" -v b="$4" 'BEGIN{print a+b}'); fi
        rm -f "$work/o.dsf"
        i=$((i + 1))
      done
      awk -v s="$src" -v r="$rate" -v m="$mode" -v b="$best" -v d="$secs" -v k="$rss" -v c="$cpu" \
        'BEGIN{printf "| %s | DSD%s | %s | %s | %.2f | %d | %.1f |\n", s, r, m, b, d/b, k/1024, c}'
    done
  done
done
