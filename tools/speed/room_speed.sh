#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Cost of --room: x real time at DSD256 with and without a 65536-tap filter (issue 201).
# input is 176.4 kHz PCM, so the filter rates that fit are 176400 and 352800.
# usage: room_speed.sh BIN WORKDIR [SECONDS]
set -eu
bin=$1; work=$2; secs=${3:-20}
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$work"
rm -f "$work/o.dsf"  # left by a stopped run; an existing output is refused since 0.4.2
python3 "$here/gen_signals.py" "$work/pcm.wav" 176400 2 "$secs"
for fs in 176400 352800; do
python3 -I - "$work/ir$fs.wav" "$fs" <<'PY'
import math, struct, sys, wave
n = 65536
w = wave.open(sys.argv[1], "wb")
w.setnchannels(1); w.setsampwidth(2); w.setframerate(int(sys.argv[2]))
p = 0.9998
w.writeframes(b"".join(struct.pack("<h", int(500 * (p ** i) * math.cos(0.01 * i))) for i in range(n)))
w.close()
PY
done
echo "host: $(lscpu | sed -n 's/^Model name: *//p'), $(nproc) threads; $(date -u +%F)"
echo "| Filter | Wall s | x real time |"
echo "|---|--:|--:|"
run() {
  python3 -I "$here/timeit.py" "$work/t.txt" "$bin" "$work/pcm.wav" "$work/o.dsf" --rate 256 "$@"
  set -- $(cat "$work/t.txt")
  awk -v b="$1" -v d="$secs" -v l="$LABEL" 'BEGIN{printf "| %s | %.2f | %.2f |\n", l, b, d / b}'
  rm -f "$work/o.dsf"
}
LABEL="none"; run
for fs in 176400 352800; do LABEL="65536 taps at $fs Hz"; run --room "$work/ir$fs.wav"; done
