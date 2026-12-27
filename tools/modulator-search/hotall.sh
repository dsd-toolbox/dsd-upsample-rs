#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# hotall.sh WORK RATE HOTDIR: run hot.sh for every candidate of WORK that has no WORK/ID/hot yet, PAR at a time
# (default 6); rank.sh then fails every candidate that diverged on a hot signal. Needs DSDUP_CLI, AUDIOPROOF.
set -eu
work=$1; rate=$2; hot=$3; here=$(cd "$(dirname "$0")" && pwd)
export DSDUP_CLI AUDIOPROOF; export REFCACHE=${REFCACHE:-$work/refcache}
for d in "$work"/c[0-9]*; do
  [ -s "$d/hot" ] && continue
  while [ "$(jobs -rp | wc -l)" -ge "${PAR:-6}" ]; do wait -n || true; done
  ( "$here/hot.sh" "$DSDUP_CLI" "$rate" "$(cat "$d/args")" "$hot" > "$d/hot.tmp" 2>/dev/null && mv "$d/hot.tmp" "$d/hot" ) &
done
wait
