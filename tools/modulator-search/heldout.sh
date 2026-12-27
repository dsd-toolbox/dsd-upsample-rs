#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# heldout.sh WORK RATE MUSICDIR [N]: judge the top N (default 5) candidates of WORK (rank.sh) and the shipped
# default on the HELD-OUT set, which the ranking never saw: the audioproof quick profile at 88.2 kHz input
# (training: 44.1 kHz), read at frequencies and levels the fitness does not use (THD+N at 20 Hz, 100 Hz,
# 5, 10, 15 and 20 kHz; SMPTE IMD; level linearity down to -126 dB), plus the music excerpts (music.sh).
# With HOT=DIR (the nine full-scale signals) it adds hot.sh's DIVERGED/TOTAL. Writes WORK/heldout.tsv.
# Needs DSDUP_CLI and AUDIOPROOF.
set -eu
work=$1; rate=$2; music=$3; n=${4:-5}; here=$(cd "$(dirname "$0")" && pwd)
export DSDUP_CLI AUDIOPROOF
# the top N distinct rows (candidates with identical figures, such as the input limit changes, count once)
{ echo c000; "$here/rank.sh" "$work" | awk -F'\t' 'NR>1 && $11 ~ /^ok/ && $1!="c000"{k=$3 FS $4 FS $5 FS $6 FS $7 FS $8 FS $9 FS $10; if(!(k in s)){s[k]=1; print $1}}' | head -n "$n"; } | sort -u > "$work/heldout.ids"
: > "$work/held.tmp"
while read -r id; do
  args=$(cat "$work/$id/args")
  APJOBS=4 "$here/one.sh" "$work/held" "$rate" 88200 "$id" "$args" >> "$work/held/done.log" 2>/dev/null || true
done < <(mkdir -p "$work/held"; cat "$work/heldout.ids")
printf 'id\targs\tTHDN_worst_other_freq\tSMPTE\tlinearity_low\tstable_88k\tmusic_20-50k\tmusic_50-100k\tmusic_>100k\tmusic_events\thot_signals\n' > "$work/heldout.tsv"
while read -r id; do
  args=$(cat "$work/$id/args"); r=$work/held/$id/report/dev/results.json
  m=$("$here/music.sh" "$music" "$rate" "$args")
  if [ -s "$r" ]; then
    jq -r --arg id "$id" --arg args "$args" --arg m "$m" '.metrics as $x
      | [$id,$args,
         ([$x.thdn_vs_frequency|to_entries[]|select((.value|type)=="number" and .key!="1000")|.value]|max),
         ($x.imd_smpte|if type=="object" then .imd_db else . end), $x.linearity.lowest_level_within_0p5_db,
         (if ((.errors//{})|length)==0 and ([$x.stability.levels[]?.is_stable]|all) then "yes" else "NO" end)]
      | map(if type=="number" then (.*10|round/10) else . end)|@tsv' "$r" | tr '\n' '\t'
  else printf '%s\t%s\t\t\t\tNO\t' "$id" "$args"; fi
  printf '%s\t' "$m"; if [ -n "${HOT:-}" ]; then "$here/hot.sh" "$DSDUP_CLI" "$rate" "$args" "$HOT"; else echo -; fi
done < "$work/heldout.ids" >> "$work/heldout.tsv"
cat "$work/heldout.tsv"
