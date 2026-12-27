#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# search.sh WORK RATE [IN_RATE]: run the whole grid (grid.sh) at DSD RATE (64 or 128) on the TRAINING signals
# (audioproof quick profile at IN_RATE, default 44100), PAR candidates at a time (default 6). A candidate that
# already has a results.json is not run again. Needs DSDUP_CLI and AUDIOPROOF in the environment.
set -eu
work=$1; rate=$2; inrate=${3:-44100}; here=$(cd "$(dirname "$0")" && pwd)
: "${DSDUP_CLI:?}" "${AUDIOPROOF:?}"; export DSDUP_CLI AUDIOPROOF; mkdir -p "$work"
"$here/${GRID:-grid.sh}" | awk '{printf "c%03d\t%s\n", NR-1, $0}' > "$work/grid.tsv"
while IFS=$'\t' read -r id args; do
  [ -s "$work/$id/report/dev/results.json" ] && continue
  while [ "$(jobs -rp | wc -l)" -ge "${PAR:-6}" ]; do wait -n || true; done
  "$here/one.sh" "$work" "$rate" "$inrate" "$id" "$args" >> "$work/done.log" &
done < "$work/grid.tsv"
wait
echo "search: $(wc -l < "$work/grid.tsv") candidates, $(find "$work" -name results.json | wc -l) with a result" >&2
