#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# grid.sh: print the candidate grid, one line of dsd-upsample options per candidate (the first line, empty,
# is the shipped default). Every option the CLI has today that touches the modulator or the signal into it:
# --order, --limit, --modulator, --filter, --dither. --gain is not a parameter: audioproof corrects its
# signals for the declared gain, so the modulator sees the same level. A line the CLI refuses (order 8 at
# DSD128) fails hard in the search and shows in the table as refused.
# Override a list from the environment: ORDERS="5 6" LIMITS="0.51" FILTERS="linear" DITHERS="no yes".
set -eu
: "${ORDERS:=5 6 7 8}" "${LIMITS:=0.45 0.48 0.51 0.54 0.57}" "${FILTERS:=linear minimum apodizing long}" "${DITHERS:=no yes}"
echo ""
for o in $ORDERS; do for l in $LIMITS; do for f in $FILTERS; do for d in $DITHERS; do
  x="--order $o --limit $l --filter $f"; [ "$d" = yes ] && x="$x --dither"; echo "$x"
done; done; done; done
for f in $FILTERS; do for d in $DITHERS; do
  x="--modulator second-order --filter $f"; [ "$d" = yes ] && x="$x --dither"; echo "$x"
done; done
