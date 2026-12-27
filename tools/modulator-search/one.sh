#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# one.sh WORK RATE IN_RATE ID "OPTIONS": measure one candidate with audioproof (class B, profile quick).
# Writes WORK/ID/{args,suite.toml,run.log,<device>/results.json}. Needs DSDUP_CLI and AUDIOPROOF.
set -u
work=$1; rate=$2; inrate=$3; id=$4; args=$5
cli=${DSDUP_CLI:?}; ap=${AUDIOPROOF:-audioproof}; here=$(cd "$(dirname "$0")" && pwd)
case $rate in 64) dr=2822400;; 128) dr=5644800;; 256) dr=11289600;; *) echo "rate $rate" >&2; exit 2;; esac
d=$work/$id; rm -rf "$d"; mkdir -p "$d"; echo "$args" > "$d/args"
# audioproof's 0 dB SACD is 6.0206 dB above WAV full scale at the CLI's gain 0; the CLI's default gain is -6.
gain=-6; gdb=12.0206
abl=""; rest=$args; case $args in ABL=*) abl=${args%% *}; rest=${args#* };; esac
cat > "$d/suite.toml" <<T
[suite]
name = "$id"
profile = "quick"
in_rate = $inrate
out = "$d/report"

[[device]]
name = "dev"
adapter = "cli"
class = "B"
dsd_rate = $dr
gain_db = $gdb
command = "$here/cand.sh $cli {input} {output} $rate $abl --gain $gain $rest"
T
nice -n 19 "$ap" run "$d/suite.toml" -j "${APJOBS:-4}" -o "$d/report" > "$d/run.log" 2>&1
rc=$?
# The hot-signal check (HOT=DIR with the full-scale signals): DIVERGED/TOTAL into WORK/ID/hot.
[ -n "${HOT:-}" ] && "$here/hot.sh" "$cli" "$rate" "$args" "$HOT" > "$d/hot" 2>/dev/null
echo "$rc $id $args"
