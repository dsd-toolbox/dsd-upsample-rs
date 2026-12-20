#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Miri on the C interface tests (crates/dsd-upsample-capi, the only unsafe code).
#
#   .github/scripts/miri-capi.sh fast
#   .github/scripts/miri-capi.sh all
#   .github/scripts/miri-capi.sh capi:K/N
#   .github/scripts/miri-capi.sh list
#
# `fast` skips the five tests that dominate a full run. `capi:K/N` is partition K of N
# (1-based) over the sorted test list, round-robin. GitHub runs K/5. The split is locked
# by .github/scripts/test_miri_partition.py.
#
# Needs cargo-miri on the default toolchain. MIRIFLAGS is passed through.
# MIRI_DRY=1 prints the test names and does not call cargo.
# MIRI_LIST_FILE, when set, is a `cargo test -- --list --format terse` capture
# (lines ending in `: test`) and replaces the live list. Used by the partition check.
set -euo pipefail
cd "$(dirname "$0")/../.."

SLOW=(
  tests::no_callback_dsd128_finish
  tests::no_callback_dsd128_free
  tests::no_callback_pcm352_finish
  tests::no_callback_pcm352_free
  tests::queries_from_the_callback
)

usage() {
  echo "usage: miri-capi.sh fast|all|capi:K/N|list" >&2
  exit 2
}

list_tests() {
  if [ -n "${MIRI_LIST_FILE:-}" ]; then
    sed -n 's/: test$//p' "$MIRI_LIST_FILE" | LC_ALL=C sort -u
  else
    cargo miri test --locked -p dsd-upsample-capi --lib -- --list --format terse \
      | sed -n 's/: test$//p' | LC_ALL=C sort -u
  fi
}

[ $# -eq 1 ] || usage
mode=$1
start=$(date +%s)
case $mode in
  list)
    list_tests
    ;;
  fast)
    if [ "${MIRI_DRY:-}" = 1 ]; then
      skip=$(mktemp)
      trap 'rm -f "$skip"' EXIT
      printf '%s\n' "${SLOW[@]}" >"$skip"
      got=$(list_tests | grep -v -F -x -f "$skip" || true)
      [ -n "$got" ] || { echo "miri-capi: fast selected nothing" >&2; exit 1; }
      printf '%s\n' "$got"
    else
      args=()
      for s in "${SLOW[@]}"; do
        args+=(--skip "$s")
      done
      cargo miri test --locked -p dsd-upsample-capi --lib -- "${args[@]}"
    fi
    ;;
  all)
    if [ "${MIRI_DRY:-}" = 1 ]; then
      list_tests
    else
      cargo miri test --locked -p dsd-upsample-capi --lib
    fi
    ;;
  capi:*)
    if [[ ! $mode =~ ^capi:([0-9]+)/([0-9]+)$ ]]; then
      usage
    fi
    k=$((10#${BASH_REMATCH[1]}))
    n=$((10#${BASH_REMATCH[2]}))
    if [ "$k" -lt 1 ] || [ "$n" -lt 1 ] || [ "$k" -gt "$n" ]; then
      echo "miri-capi: want K in 1..=N, got $k/$n" >&2
      exit 2
    fi
    mapfile -t selected < <(list_tests | awk -v k="$k" -v n="$n" '(NR - 1) % n == k - 1')
    if [ "${#selected[@]}" -eq 0 ]; then
      echo "miri-capi: empty shard $k/$n" >&2
      exit 1
    fi
    if [ "${MIRI_DRY:-}" = 1 ]; then
      printf '%s\n' "${selected[@]}"
    else
      cargo miri test --locked -p dsd-upsample-capi --lib -- --exact "${selected[@]}"
    fi
    ;;
  *)
    usage
    ;;
esac
end=$(date +%s)
echo "miri-capi: $mode took $((end - start))s"
