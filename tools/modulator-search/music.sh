#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# music.sh MUSICDIR RATE "OPTIONS": convert every excerpt in MUSICDIR with the candidate and print one TSV row:
#   mean band power 20-50 kHz, 50-100 kHz and above 100 kHz of the DSF (audioproof file; dB re 0 dB SACD;
#   lower is better), then the number of limited, clipped and reset samples summed over the excerpts (all
#   must be 0; the row is FAIL when the CLI fails). No in-band figure: the music has no reference to null
#   against (the CLI cannot decode DSD256 to PCM, and a resampled source nulls to the same 80 dB for every
#   candidate, which was tried and dropped).
# Options may start with ABL=spec (see cand.sh). Needs DSDUP_CLI and AUDIOPROOF.
set -u
md=$1; rate=$2; args=$3; cli=${DSDUP_CLI:?}; ap=${AUDIOPROOF:?}
abl=""; case $args in ABL=*) abl=${args%% *}; abl=${abl#ABL=}; abl=${abl//,/;}; args=${args#* };; esac
export DSDUP_ABL="$abl"
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT; ev=0
for w in "$md"/*.wav; do
  b=$(basename "$w" .wav)
  # shellcheck disable=SC2086
  "$cli" "$w" "$t/$b.dsf" --rate "$rate" --gain 0 --overwrite $args 2> "$t/$b.err" >/dev/null || { echo "FAIL"; exit 0; }
  ev=$((ev + $(grep -oE '(limited|clipped|resets) [0-9]+' "$t/$b.err" | awk '{s+=$2} END{print s+0}')))
  "$ap" file "$t/$b.dsf" 2>/dev/null | jq -r '[.bands[]|.db|add/length]|@tsv' > "$t/$b.bands"
  rm -f "$t/$b.dsf"
done
cat "$t"/*.bands | awk -F'\t' '{for(i=2;i<=4;i++) s[i]+=$i; n++} END{printf "%.1f\t%.1f\t%.1f\t", s[2]/n, s[3]/n, s[4]/n}'
echo "$ev"
