#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# hot.sh CLI RATE "OPTIONS" HOTDIR: the hot-signal check. HOTDIR holds full-scale signals (squares, steps, noise,
# clipped sine, ...; the nine of converter-bench/stress.py). Each is converted at gain 0 (hot for the modulator)
# by the shipped default and by the candidate; the candidate DIVERGED on a signal when the CLI reports a
# clipped state or reset, or when the level of 20 Hz-20 kHz in the DSF differs from the default's by more than
# 0.5 dB, or when 20-50 kHz is more than 20 dB above it (a loop that diverges does not come back and fills
# the file with garbage). Prints "DIVERGED/TOTAL". A signal that diverges and recovers within the file
# passes unless it clipped or reset: the check is on the whole file. Needs AUDIOPROOF; options may start with
# ABL=spec (see cand.sh).
set -u
cli=$1; rate=$2; args=$3; hot=$4; ap=${AUDIOPROOF:?}
abl=""; case $args in ABL=*) abl=${args%% *}; abl=${abl#ABL=}; abl=${abl//,/;}; args=${args#* };; esac
filter=$(echo "$args" | sed -n 's/.*--filter \([a-z]*\).*/\1/p')
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT; bad=0; n=0
lv() { "$ap" file "$1" 2>/dev/null | jq -c '[.bands[]|.db[0]]'; }
for w in "$hot"/*.wav; do
  b=$(basename "$w" .wav); n=$((n+1))
  # the default's levels are measured once per signal and rate and kept in REFCACHE (default: the temp folder)
  # (the default modulator with the candidate's own filter, so that a different filter is not read as divergence)
  rc=${REFCACHE:-$t}; mkdir -p "$rc"; ref=$rc/ref.$rate.${filter:-linear}.$b
  if [ ! -s "$ref" ]; then
    DSDUP_ABL="" "$cli" "$w" "$t/r.dsf" --rate "$rate" --gain 0 --overwrite ${filter:+--filter $filter} >/dev/null 2>&1; lv "$t/r.dsf" > "$ref.$$"; rm -f "$t/r.dsf"; mv "$ref.$$" "$ref"
  fi
  # shellcheck disable=SC2086
  DSDUP_ABL="$abl" "$cli" "$w" "$t/c.dsf" --rate "$rate" --gain 0 --overwrite $args >/dev/null 2> "$t/c.err" || { bad=$((bad+1)); continue; }
  if grep -E 'clipped [1-9]|resets [1-9]' "$t/c.err" >/dev/null; then bad=$((bad+1)); rm -f "$t/c.dsf"; continue; fi
  lv "$t/c.dsf" > "$t/c.lv"; rm -f "$t/c.dsf"
  jq -n --slurpfile r "$ref" --slurpfile c "$t/c.lv" '($c[0][0]-$r[0][0]|fabs) > 0.5 or ($c[0][1]-$r[0][1]) > 20' | grep -q true && bad=$((bad+1))
done
echo "$bad/$n"
