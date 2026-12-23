#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Release test plan item 2: the checks of the candidate gate that need a build of our own, each with
# a positive control that must FAIL the same check.
#   tools/gate/memory-controls.sh asan      C leak loop under AddressSanitizer: 1,000 iterations; control: a leaking C program
#   tools/gate/memory-controls.sh exit      bytes at exit with the counting allocator for 1, 10 and 130 conversions
#   tools/gate/memory-controls.sh valgrind  valgrind memcheck of the 130 run; control: a program leaking one block
#                                           VG_SHARD=K/N runs only every N-th file starting at the K-th (the control runs in shard 1)
#   tools/gate/memory-controls.sh partition K N   reads a list on stdin, prints shard K of N (lines K, K+N, K+2N ...); the one
#                                           definition of the shard split, used by `valgrind` and by the dry job of the gate
# Needs target/release/dsd-upsample (cargo build --release -p dsd-upsample-cli). Evidence goes to $GATE_OUT (default target/gate-out).
set -eu
cd "$(dirname "$0")/../.."
if [ "${1:-}" = partition ]; then # the shard split, alone: no build, no temp files (the dry job of the gate calls it)
  k=${2:?partition K N}; n=${3:?partition K N}
  case "$k$n" in *[!0-9]*|"") echo "partition: K and N must be numbers, got $k $n" >&2; exit 2 ;; esac
  [ "$k" -ge 1 ] && [ "$k" -le "$n" ] || { echo "partition: K out of range: $k/$n" >&2; exit 2; }
  exec awk -v k="$k" -v n="$n" '(NR - k) % n == 0'
fi
out=${GATE_OUT:-target/gate-out}; mkdir -p "$out"
w=$(mktemp -d); trap 'rm -rf "$w"' EXIT
cli=$PWD/target/release/dsd-upsample
cc -O2 -g -o "$w/leaker" tools/gate/leaker.c
cc -O2 -shared -fPIC tools/gate/count-alloc.c -o "$w/count-alloc.so"

inputs() { # inputs N: N symlinks to one 1 s DSD64 file, so a batch of N conversions has N different outputs
  [ -f "$w/in.dsf" ] || "$cli" gen "$w/in.dsf" --rate 64 --seconds 1 --level -6 >/dev/null
  i=0; : > "$w/list"
  while [ "$i" -lt "$1" ]; do ln -sf in.dsf "$w/f$i.dsf"; echo "$w/f$i.dsf" >> "$w/list"; i=$((i+1)); done
}

case "${1:?asan|exit|valgrind}" in
asan)
  rc=0; tools/c-leak.sh 1000 > "$out/c-leak-1000.log" 2>&1 || rc=$?   # no pipe: sh has no pipefail
  tail -5 "$out/c-leak-1000.log"; [ "$rc" -eq 0 ] || { echo "c-leak: FAILED (exit $rc)" >&2; exit 1; }
  echo "== positive control: a program that leaks must fail under the same ASAN_OPTIONS"
  clang -fsanitize=address -g -O0 -o "$w/leaker-asan" tools/gate/leaker.c
  if ASAN_OPTIONS=detect_leaks=1:halt_on_error=1 "$w/leaker-asan" 1000 > "$out/asan-control.log" 2>&1; then
    echo "POSITIVE CONTROL NOT CAUGHT: AddressSanitizer did not report the leak" >&2; exit 1
  fi
  grep -m1 "LeakSanitizer" "$out/asan-control.log"; echo "asan control: caught as expected" ;;
exit)
  measure() { # measure N -> live bytes at exit
    inputs "$1"; rm -rf "$w/o"; mkdir "$w/o"
    # shellcheck disable=SC2046
    LD_PRELOAD="$w/count-alloc.so" "$cli" $(cat "$w/list") --out-dir "$w/o" --rate 128 --jobs 1 2> "$w/err" >/dev/null
    sed -n 's/^count-alloc: live_bytes=\([0-9]*\) live_blocks=\([0-9]*\)$/\1/p' "$w/err" | tail -1
  }
  check() { # check TOOL: the bytes at exit for 1, 10 and 130 conversions must be equal
    a=$("$@" 1); b=$("$@" 10); c=$("$@" 130)
    echo "bytes at exit: 1 conversion=$a, 10=$b, 130=$c"
    [ -n "$a" ] && [ "$a" = "$b" ] && [ "$b" = "$c" ]
  }
  rc=0; check measure > "$out/bytes-at-exit.log" 2>&1 || rc=$?
  cat "$out/bytes-at-exit.log"
  [ "$rc" -eq 0 ] || { echo "bytes at exit depend on the number of conversions" >&2; exit 1; }
  echo "exit bytes: independent of the number of conversions"
  echo "== positive control: a program that leaks 16 bytes per conversion must fail the same comparison"
  control() { LD_PRELOAD="$w/count-alloc.so" "$w/leaker" "$1" 2>&1 | sed -n 's/^count-alloc: live_bytes=\([0-9]*\).*/\1/p'; }
  if check control > "$out/bytes-at-exit-control.log" 2>&1; then
    cat "$out/bytes-at-exit-control.log"; echo "POSITIVE CONTROL NOT CAUGHT" >&2; exit 1
  fi
  cat "$out/bytes-at-exit-control.log"; echo "exit-bytes control: caught as expected" ;;
valgrind)
  vg() { valgrind --leak-check=full --show-leak-kinds=all --errors-for-leak-kinds=definite,indirect \
         --error-exitcode=9 --num-callers=30 "$@"; }
  shard=${VG_SHARD:-1/1}; k=${shard%/*}; n=${shard#*/}
  case "$k$n" in *[!0-9]*|"") echo "VG_SHARD must be K/N, got $shard" >&2; exit 2 ;; esac
  [ "$k" -ge 1 ] && [ "$k" -le "$n" ] || { echo "VG_SHARD out of range: $shard" >&2; exit 2; }
  inputs 130; mkdir "$w/o"
  # shard K of N: lines K, K+N, K+2N ... of the list; together the shards cover each of the 130 files exactly once
  sh tools/gate/memory-controls.sh partition "$k" "$n" < "$w/list" > "$w/list.shard"
  echo "valgrind shard $k/$n: $(wc -l < "$w/list.shard") of 130 conversions"
  # shellcheck disable=SC2046
  vg "$cli" $(cat "$w/list.shard") --out-dir "$w/o" --rate 128 --jobs 1 > "$out/valgrind-130-shard$k.log" 2>&1 || { tail -40 "$out/valgrind-130-shard$k.log"; echo "valgrind: errors or lost bytes" >&2; exit 1; }
  grep -E "definitely lost|indirectly lost|still reachable|ERROR SUMMARY" "$out/valgrind-130-shard$k.log"
  [ "$k" -eq 1 ] || exit 0
  echo "== positive control: a program that leaks one block must fail under the same flags"
  if vg "$w/leaker" 1 once > "$out/valgrind-control.log" 2>&1; then
    echo "POSITIVE CONTROL NOT CAUGHT: valgrind did not report the leak" >&2; exit 1
  fi
  grep -E "definitely lost" "$out/valgrind-control.log"; echo "valgrind control: caught as expected" ;;
esac
