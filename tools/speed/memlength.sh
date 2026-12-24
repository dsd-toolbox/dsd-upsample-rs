#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Peak RSS against track length (issue 242, step 1): the same conversion at several lengths.
# usage: memlength.sh BIN WORKDIR [MINUTES...]   (default minutes: 1 10)
# Prints a markdown table. Flat across the lengths is the pass; growth is a bug.
# Uses timeit.py (getrusage max RSS of the child), so /usr/bin/time is not needed.
set -eu
bin=$1; work=$2; shift 2
[ "$#" -gt 0 ] || set -- 1 10
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$work"
echo "host: $(nproc) threads; $(date -u +%F)"
echo "| Input | Output | Channels | Minutes | Wall s | Peak RSS MB |"
echo "|---|---|--:|--:|--:|--:|"
for ch in 2 6; do
  for min in "$@"; do
    secs=$((min * 60))
    python3 "$here/gen_signals.py" "$work/pcm.wav" 192000 "$ch" "$secs"
    rm -f "$work/dsd64.dsf" "$work/o.dsf"  # left by a stopped run; an existing output is refused since 0.4.2
    "$bin" "$work/pcm.wav" "$work/dsd64.dsf" --rate 64
    for src in pcm dsd64; do
      in=$work/pcm.wav; [ "$src" = dsd64 ] && in=$work/dsd64.dsf
      for rate in 256 512; do
        python3 -I "$here/timeit.py" "$work/t.txt" "$bin" "$in" "$work/o.dsf" --rate "$rate"
        read -r wall rss _ < "$work/t.txt"
        rm -f "$work/o.dsf"
        printf '| %s | DSD%s | %s | %s | %s | %d |\n' "$src" "$rate" "$ch" "$min" "$wall" "$((rss / 1024))"
      done
    done
    rm -f "$work/pcm.wav" "$work/dsd64.dsf"
  done
done
