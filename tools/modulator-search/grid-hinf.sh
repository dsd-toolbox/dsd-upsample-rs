#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# grid-hinf.sh: the H_inf family, one line per candidate. Needs the experimental binary of the branch
# agent/ablation-laminar (`--modulator laminar`, DSDUP_ABL): one IIR layer, Legendre zeros over 0-20 kHz and
# Butterworth poles bisected to H_inf, hard clamp at the input limit, no dither, no pull-back (the "NTF only"
# row of docs/ablation-laminar.md). The first line is the shipped default (our order 6 table, H_inf 1.36).
# The laminar loop exists for odd orders only (3, 5, 7, 9): of the 6-8 asked for, 7 is the only one in range.
# H_inf bounded by the design rules of Lee and Schreier: below 2, default 1.5, lower for high orders.
set -eu
: "${ORDERS:=5 7 9}" "${HINFS:=1.36 1.40 1.44 1.48 1.52 1.56 1.60}"
echo ""
for o in $ORDERS; do for h in $HINFS; do echo "ABL=l1=$o:$h:0.99,end=1.0,pull=0 --modulator laminar"; done; done
