#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# rank.sh WORK: table of every candidate, best fitness first, hard fails last (TSV on stdout).
# Training figures (audioproof class B, quick profile; dB; "up" = higher is better):
#   S0  SINAD 1 kHz at 0 dB SACD (up)        SP  SINAD 1 kHz at +3.1 dB SACD peak (up)
#   NZ  noise 20 Hz-20 kHz, zero input, dBFS (down)    IM  CCIF IMD 19+20 kHz (down)
#   US  ultrasonic power 20-40 kHz, dBFS (down)        MT  multitone distortion-free range (up)
# Fitness F = 0.20*min(S0,CAP) + 0.10*min(SP,CAP) + 0.15*(-NZ) + 0.15*(-IM) + 0.15*(-US) + 0.10*min(MT,CAP)
#           + 0.15*min(DR,CAP), where DR is the dynamic range (-60 dB tone method), CAP = 130 dB: the DSD ruler
# check finds SINAD above about 130 dB inconclusive (float32 and window floor), so differences above it are
# not ranked, and a row with S0, SP or MT above 130 is flagged "ok-prov". Noise in silence NZ is floored at
# -150 dBFS and the ultrasonic power US at -100 dBFS: an order-5 loop falls into a perfect idle pattern on zero
# input and reads -488 dBFS, a measuring artefact (it has idle tones, not 340 dB of quality), which the
# dynamic-range term (noise next to a tone) does not share. Higher F is better.
# Hard fail (no F, listed last): audioproof failed or reported an error, a modulator state clipped or reset
# (cand.sh), any stability level not stable, a figure missing.
set -eu
work=$1
printf 'id\targs\tF\tS0\tSP\tNZ\tIM\tUS\tMT\tDR\tstatus\thot\n'
for d in "$work"/c[0-9]*; do
  id=$(basename "$d"); args=$(cat "$d/args"); r=$d/report/dev/results.json; hot=$(cat "$d/hot" 2>/dev/null || echo -)
  if [ ! -s "$r" ]; then printf '%s\t%s\t\t\t\t\t\t\t\t\tFAIL no result (refused or failed: %s)\t%s\n' "$id" "$args" "$(grep -a -m1 -oE 'order [0-9]+[^"]*|exit status[^"]*' "$d/run.log" 2>/dev/null | head -1)" "$hot"; continue; fi
  jq -r --arg id "$id" --arg args "$args" --arg hot "$hot" '
    def cap: if . > 130 then 130 else . end;
    .metrics as $m
    | ($m.tone_0dbsacd.sinad_db) as $s0 | ($m.tone_peak.sinad_db) as $sp | (($m.noise_zero_input) | if . != null and . < -150 then -150 else . end) as $nz
    | ($m.imd_ccif.imd_db) as $im | (($m.ultrasonic.integrated_dbfs["20000-40000"]) | if . != null and . < -100 then -100 else . end) as $us | ($m.dynamic_range.dr_db) as $dr
    | ($m.multitone.headline.distortion_free_range_db // $m.multitone.distortion_free_range_db) as $mt
    | (((.errors // {}) | length) == 0 and ([$m.stability.levels[]?.is_stable] | length > 0 and all)
       and ([$s0,$sp,$nz,$im,$us,$mt,$dr] | all(. != null))) as $ok
    | [$id, $args,
       (if $ok then (0.20*($s0|cap) + 0.10*($sp|cap) - 0.15*$nz - 0.15*$im - 0.15*$us + 0.10*($mt|cap) + 0.15*($dr|cap)) else "" end),
       $s0,$sp,$nz,$im,$us,$mt,$dr, (if ($ok|not) then "FAIL" elif ($hot|test("^0/")|not) and $hot != "-" then "HOT-FAIL" elif ($s0>130 or $sp>130 or $mt>130) then "ok-prov" else "ok" end), $hot]
    | map(if type=="number" then (.*10|round/10) else . end) | @tsv' "$r" || printf '%s\t%s\t\t\t\t\t\t\t\t\tFAIL unreadable\t-\n' "$id" "$args"
done | { IFS= read -r h; echo "$h"; awk -F'\t' '{c=($11 ~ /^ok/)?0:($11=="HOT-FAIL"?1:2); print c "\t" $0}' | sort -t$'\t' -k1,1n -k4,4gr -k2,2 | cut -f2-; }
