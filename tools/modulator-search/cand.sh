#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# cand.sh CLI IN OUT.dsf RATE [dsd-upsample options...]: one candidate as an audioproof class B converter.
# Exit 1 (the device failed) when the CLI refuses or fails, when its stderr reports any clipped modulator
# state or reset (instability is a hard fail), or when OUT is empty.
set -u
cli=$1; in=$2; out=$3; rate=$4; shift 4
rm -f "$out"
# An option string may start with ABL=spec (commas for the semicolons): the DSDUP_ABL setting of the
# ablation branch (agent/ablation-laminar), needed for the H_inf family; unset otherwise.
abl=""; case ${1:-} in ABL=*) abl=${1#ABL=}; abl=${abl//,/;}; shift;; esac
export DSDUP_ABL="$abl"
err=$(mktemp); trap 'rm -f "$err"' EXIT
"$cli" "$in" "$out" --rate "$rate" --overwrite "$@" >/dev/null 2>"$err" || { cat "$err" >&2; exit 1; }
# "channel 0: limited 0 clipped 0 resets 0": a clipped state or a reset means the loop overloaded.
if grep -E 'clipped [1-9]|resets [1-9]' "$err" >/dev/null; then cat "$err" >&2; echo "cand.sh: modulator overloaded" >&2; exit 1; fi
[ -s "$out" ]
