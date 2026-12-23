#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds the Rust dsd-measure at the commit suites/upconverter.toml pins and prints the path of the binary.
#   tools/quality/build-dsd-measure.sh DIR [REPOSITORY]
# REPOSITORY defaults to the public one; a commit that is not there yet needs another address.
set -eu
dir=$1 repo=${2:-https://github.com/dsd-toolbox/dsd-measure}
pin=$(sed -n 's/^dsd_measure_commit = "\([0-9a-f]\{40\}\)"$/\1/p' "$(dirname "$0")/../../suites/upconverter.toml")
[ -n "$pin" ] || { echo "build-dsd-measure: no dsd_measure_commit in the suite" >&2; exit 2; }
mkdir -p "$dir"
git -C "$dir" init -q
git -C "$dir" fetch -q --depth 1 "$repo" "$pin"
git -C "$dir" checkout -q --detach FETCH_HEAD
[ "$(git -C "$dir" rev-parse HEAD)" = "$pin" ] || { echo "build-dsd-measure: not the pinned commit" >&2; exit 2; }
(cd "$dir/rust" && cargo build --release --locked -p dsd-measure >&2)
echo "$(cd "$dir" && pwd)/rust/target/release/dsd-measure"
