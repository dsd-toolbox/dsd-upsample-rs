#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Acceptance gate of a modulator option (step 4 of the best-of-best plan): one pass/fail per
# check and one summary table, for DSD64/128/256 and PCM input from 44.1 to 384 kHz.
# Needs: bash, jq, GNU time, the dsd-upsample binary, the gate_signals example and audioproof
# (no Python). Reuses audioproof's `modcheck` (idle tones, DC, burst recovery, noise, determinism).
#
#   tools/gate/modulator-gate.sh --out DIR --cand 'order8=--order 8' [--cand NAME=ARGS ...] [options]
#   tools/gate/modulator-gate.sh --out DIR --summary         # rebuild the table from finished runs
#
# The candidate "default" (no extra arguments) always runs: it is the baseline of every
# relative check. A finished combination (candidate, rate, input rate) is skipped, so a run can
# be resumed. Options:
#   --bin PATH      dsd-upsample (default target/release/dsd-upsample)
#   --sig PATH      gate_signals (default target/release/examples/gate_signals)
#   --proof PATH    audioproof (default: audioproof on PATH)
#   --rates "64 128 256"     --inputs "44100 48000 88200 96000 176400 192000 352800 384000"
#   --hot-secs 60   --long-secs 600   --jobs N   --tmp DIR (scratch for signals and outputs)
#
# Checks (all must pass in a cell; a refused option is REFUSED, not a pass):
#  hot      60 s each of squares (1 kHz, FS/4, FS/2), random signs, white noise, a clipped sine,
#           a 20 kHz sine and 19+20 kHz, peak 2.0 = +6 dB over full scale, default gain: no
#           modulator state clipped, no reset (limited samples are allowed and counted).
#  idle     audioproof modcheck figures at its published limits: no idle tone above -140 dBFS
#           (20 Hz-20 kHz) or -130 dBFS (20-100 kHz) on zero input or on -100 dB SACD with DC,
#           DC with zero input at most -120 dBFS, bitstream not saturated at +3.1 dB SACD.
#  impulse  one impulse of 2.0 after silence: nothing clipped or reset, and audioproof's
#           burst-recovery check holds.
#  cycle    a 600 s slow DC ramp (-0.02..+0.02): nothing clipped or reset, 20 Hz-20 kHz level
#           and its largest line above the median (200 Hz-20 kHz, so the ramp itself is excluded) no more than the default's +1 / +6 dB.
#  ultra    ultrasonic power no more than the default's +1 dB (UL_TOL_DB): modcheck noise
#           20-50 and 20-100 kHz and 100 kHz-1 MHz on zero input, and audioproof file's bands
#           20-50, 50-100 and above 100 kHz on the hot white-noise output. The limit is
#           RELATIVE to the shipped default, whose design rule is "ultrasonic noise no worse than
#           the reference converter" (docs/modulator-design.md). No public primary figure for an
#           absolute tweeter limit was found (the Scarlet Book is not public); audioproof's own
#           absolute limit for DSD512/1024 (-25 dBFS above 100 kHz) is not applied at 64-256.
#  cpu      user+system time of 60 s of a -20 dB sine, one thread, median of 3, at most 1.25x the
#           default's (CPU_MAX).
#  det      two runs of the white-noise file give byte-identical output (sha-256), and
#           modcheck's own two-run check holds.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); ROOT=$(cd "$HERE/../.." && pwd)
BIN=$ROOT/target/release/dsd-upsample; SIG=$ROOT/target/release/examples/gate_signals
PROOF=audioproof; OUT=; TMP=; RATES="64 128 256"
INPUTS="44100 48000 88200 96000 176400 192000 352800 384000"
HOT_SECS=60; LONG_SECS=600; JOBS=4; SUMMARY=0; CANDS=("default=")
CPU_MAX=1.25; UL_TOL_DB=1; CYC_LEVEL_DB=1; CYC_PEAK_DB=6
HOT_KINDS="sq1k sqfs4 sqfs2 randsign white clipsine sine20k twotone"
JOB=

while [ $# -gt 0 ]; do case $1 in
  --out) OUT=$2; shift 2;; --tmp) TMP=$2; shift 2;; --bin) BIN=$2; shift 2;; --sig) SIG=$2; shift 2;;
  --proof) PROOF=$2; shift 2;; --rates) RATES=$2; shift 2;; --inputs) INPUTS=$2; shift 2;;
  --hot-secs) HOT_SECS=$2; shift 2;; --long-secs) LONG_SECS=$2; shift 2;; --jobs) JOBS=$2; shift 2;;
  --cand) CANDS+=("$2"); shift 2;; --summary) SUMMARY=1; shift;;
  --job) JOB=$2; shift 2;;
  *) echo "unknown option $1" >&2; exit 2;; esac; done
[ -n "$OUT" ] || { echo "--out DIR is required" >&2; exit 2; }
BIN=$(realpath "$BIN"); SIG=$(realpath "$SIG"); [ "${PROOF#/}" != "$PROOF" ] && PROOF=$(realpath "$PROOF")
mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd); : "${TMP:=$OUT/tmp}"; mkdir -p "$TMP"

# ---------------------------------------------------------------- one combination
conv() { # conv ARGS... : run the converter, set CNT_C CNT_R CNT_L RC (summed over channels)
  local err; err=$("$@" 2>&1 >/dev/null); RC=$?
  CNT_L=$(sed -n 's/.*channel [0-9]*: limited \([0-9]*\) clipped.*/\1/p' <<<"$err" | paste -sd+ | bc 2>/dev/null); : "${CNT_L:=0}"
  CNT_C=$(sed -n 's/.*clipped \([0-9]*\) resets.*/\1/p' <<<"$err" | paste -sd+ | bc 2>/dev/null); : "${CNT_C:=0}"
  CNT_R=$(sed -n 's/.*resets \([0-9]*\).*/\1/p' <<<"$err" | paste -sd+ | bc 2>/dev/null); : "${CNT_R:=0}"
}
bands() { # bands DSF -> JSON {b1,b2,b3,inband,peaky}
  local j; j=$(mktemp -p "$W" XXXXXX.json)
  "$PROOF" file "$1" -o "$j" >/dev/null 2>&1 || { echo null; return; }
  jq -c '{b1:.bands[1].db[0], b2:.bands[2].db[0], b3:.bands[3].db[0], inband:.bands[0].db[0],
     peaky:([.spectrum.f, .spectrum.db[0]] | transpose | map(select(.[0]>=200 and .[0]<=20000) | .[1]) as $d
             | ($d|max) - ($d|sort|.[length/2|floor]))}' "$j"
  rm -f "$j"
}
job() { # job CAND RATE FIN
  local cand=${1%%=*} args=${1#*=} R=$2 F=$3; [ "$args" = "$1" ] && args=
  local res=$OUT/$cand/${R}_${F}.json; [ -s "$res" ] && return 0; mkdir -p "$OUT/$cand"
  W=$(mktemp -d -p "$TMP" "g${cand}_${R}_${F}_XXXXXX"); trap 'rm -rf "$W"' RETURN
  local ro; ro="--rate $R $args"
  # refused option? (usage error, status 2, on a one-second signal)
  "$SIG" dczero "$F" 1 "$W/z.wav"
  conv "$BIN" "$W/z.wav" "$W/z.dsf" $ro --overwrite
  if [ "$RC" = 2 ]; then jq -n --arg c "$cand" --argjson r "$R" --argjson f "$F" '{cand:$c,rate:$r,in:$f,refused:true}' >"$res"; return 0; fi
  # hot signals
  local hot='[]' det=null ultra=null k
  for k in $HOT_KINDS; do
    "$SIG" "$k" "$F" "$HOT_SECS" "$W/h.wav"
    conv "$BIN" "$W/h.wav" "$W/h.dsf" $ro --overwrite
    hot=$(jq -c --arg k "$k" --argjson rc "$RC" --argjson l "$CNT_L" --argjson c "$CNT_C" --argjson r "$CNT_R" \
      '. + [{kind:$k,rc:$rc,limited:$l,clipped:$c,resets:$r}]' <<<"$hot")
    if [ "$k" = white ]; then
      ultra=$(bands "$W/h.dsf"); local s1; s1=$(sha256sum <"$W/h.dsf")
      conv "$BIN" "$W/h.wav" "$W/h2.dsf" $ro --overwrite
      [ "$s1" = "$(sha256sum <"$W/h2.dsf")" ] && det=true || det=false; rm -f "$W/h2.dsf"
    fi
    rm -f "$W/h.wav" "$W/h.dsf"
  done
  # impulse
  "$SIG" impulse "$F" 10 "$W/i.wav"; conv "$BIN" "$W/i.wav" "$W/i.dsf" $ro --overwrite
  local imp; imp=$(jq -nc --argjson rc "$RC" --argjson c "$CNT_C" --argjson r "$CNT_R" '{rc:$rc,clipped:$c,resets:$r}'); rm -f "$W/i."*
  # cpu: median of three, one thread
  "$BIN" gen "$W/s.wav" --fs "$F" --freq 1000 --level -20 --seconds "$HOT_SECS" --channels 1 --bits f32 >/dev/null 2>&1
  local t=()
  for _ in 1 2 3; do t+=("$(/usr/bin/time -f '%U %S' "$BIN" "$W/s.wav" "$W/s.dsf" $ro --single-thread --overwrite 2>&1 >/dev/null | tail -1 | awk '{print $1+$2}')"); done
  local cpu; cpu=$(printf '%s\n' "${t[@]}" | sort -n | sed -n 2p); rm -f "$W/s."*
  # slow limit cycle
  "$SIG" dcramp "$F" "$LONG_SECS" "$W/l.wav"; conv "$BIN" "$W/l.wav" "$W/l.dsf" $ro --overwrite
  local lc=$CNT_C lr=$CNT_R lrc=$RC lb=null; rm -f "$W/l.wav"
  [ "$lrc" = 0 ] && lb=$(bands "$W/l.dsf"); rm -f "$W/l.dsf"
  local cyc; cyc=$(jq -nc --argjson rc "$lrc" --argjson c "$lc" --argjson r "$lr" --argjson b "$lb" '{rc:$rc,clipped:$c,resets:$r,bands:$b}')
  # audioproof modcheck: idle tones, DC, burst recovery, noise, determinism
  "$PROOF" modcheck --rates "$R" --in-rate "$F" --gain-db 6.0206 -o "$W/mc" \
    --command "$BIN {input} {output} $ro --overwrite" >/dev/null 2>&1
  local mc; mc=$(jq -c '.rates[0].figures // null' "$W/mc/modcheck.json" 2>/dev/null); : "${mc:=null}"
  jq -n --arg c "$cand" --argjson r "$R" --argjson f "$F" --argjson hot "$hot" --argjson imp "$imp" \
    --argjson cyc "$cyc" --argjson ultra "$ultra" --argjson det "$det" --argjson cpu "${cpu:-null}" --argjson mc "$mc" \
    '{cand:$c,rate:$r,in:$f,refused:false,hot:$hot,impulse:$imp,cycle:$cyc,ultra:$ultra,det:$det,cpu:$cpu,modcheck:$mc}' >"$res"
}
if [ -n "$JOB" ]; then job "$JOB" "${RATES%% *}" "${INPUTS%% *}"; exit 0; fi

# ---------------------------------------------------------------- run
if [ $SUMMARY = 0 ]; then
  for c in "${CANDS[@]}"; do for R in $RATES; do for F in $INPUTS; do echo "$c|$R|$F"; done; done; done |
    xargs -P "$JOBS" -I{} bash -c 'IFS="|" read -r c R F <<<"$1"; exec "$0" --out "$2" --tmp "$3" --bin "$4" --sig "$5" --proof "$6" --hot-secs "$7" --long-secs "$8" --rates "$R" --inputs "$F" --job "$c"' \
      "$0" {} "$OUT" "$TMP" "$BIN" "$SIG" "$PROOF" "$HOT_SECS" "$LONG_SECS"
fi

# ---------------------------------------------------------------- summary
summary() {
  jq -rs --arg tol "$UL_TOL_DB" --arg cpumax "$CPU_MAX" --arg cl "$CYC_LEVEL_DB" --arg cp "$CYC_PEAK_DB" '
    def le(v; lim): (v == null) or (v <= lim);
    ($tol|tonumber) as $T | ($cpumax|tonumber) as $CM | ($cl|tonumber) as $CL | ($cp|tonumber) as $CP |
    (map(select(.cand=="default")) | map({key:"\(.rate)_\(.in)", value:.}) | from_entries) as $B |
    def checks($c; $b):
      if $c.refused then null else
      ($c.modcheck // {}) as $m | ($b.modcheck // {}) as $bm |
      { hot: ($c.hot|length>0 and all(.[]; .rc==0 and .clipped==0 and .resets==0)),
        idle: ($c.modcheck != null and le($m.idle_line_20k_dbfs; -140) and le($m.idle_line_100k_dbfs; -130)
               and le($m.tiny_line_20k_dbfs; -140) and le($m.tiny_line_100k_dbfs; -130)
               and ($m.dc_zero_dbfs <= -120) and $m.stable_peak == true),
        impulse: ($c.impulse.rc==0 and $c.impulse.clipped==0 and $c.impulse.resets==0 and $m.overload_recovered == true),
        cycle: ($c.cycle.rc==0 and $c.cycle.clipped==0 and $c.cycle.resets==0 and $c.cycle.bands != null
                and ($b.cycle.bands == null or ($c.cycle.bands.inband <= $b.cycle.bands.inband + $CL
                     and $c.cycle.bands.peaky <= $b.cycle.bands.peaky + $CP))),
        ultra: ($c.modcheck != null and $c.ultra != null
                and le($m.noise_50k_dbfs; ($bm.noise_50k_dbfs // 1e9) + $T)
                and le($m.noise_100k_dbfs; ($bm.noise_100k_dbfs // 1e9) + $T)
                and le($m.oob_100k_1m_dbfs; ($bm.oob_100k_1m_dbfs // 1e9) + $T)
                and ($b.ultra == null or ($c.ultra.b1 <= $b.ultra.b1 + $T and $c.ultra.b2 <= $b.ultra.b2 + $T
                                          and $c.ultra.b3 <= $b.ultra.b3 + $T))),
        cpu: ($c.cpu != null and ($b.cpu == null or $c.cpu <= $b.cpu * $CM)),
        det: ($c.det == true and $m.deterministic == true) } end;
    group_by(.cand) | .[] | . as $rows | $rows[0].cand as $name |
    ("\n### " + $name + "\n"),
    ("| Check | " + ([$rows[].rate]|unique|map("DSD\(.*64/64|tostring)")|join(" | ")) + " |"),
    ("|---|" + ([$rows[].rate]|unique|map("---")|join("|")) + "|"),
    ( [$rows[].rate]|unique) as $rates |
    ( ["hot","idle","impulse","cycle","ultra","cpu","det"][] as $k |
      "| \($k) | " + ($rates | map(. as $r | [$rows[] | select(.rate==$r)] as $cs |
          if all($cs[]; .refused) then "REFUSED"
          else ($cs | map(select(.refused|not)) | map(checks(.; ($B["\(.rate)_\(.in)"] // {}))[$k]) ) as $v
               | if all($v[]; .) then "pass \($v|length)/\($v|length)"
                 else "FAIL \([$v[]|select(.|not)]|length)/\($v|length)" end end) | join(" | ")) + " |"),
    ( "| **all** | " + ($rates | map(. as $r | [$rows[] | select(.rate==$r)] as $cs |
          if all($cs[]; .refused) then "REFUSED"
          else ($cs | map(select(.refused|not)) | map(checks(.; ($B["\(.rate)_\(.in)"] // {})) | all(.[]; .))) as $v
               | if all($v[]; .) then "PASS" else "FAIL" end end) | join(" | ")) + " |")
  ' "$OUT"/*/*.json
}
summary | tee "$OUT/summary.md"
