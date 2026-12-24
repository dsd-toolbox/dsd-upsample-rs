#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds audioproof at the commit suites/upconverter.toml pins and prints the path of the binary.
#   tools/quality/build-audioproof.sh DIR [REPOSITORY]
# REPOSITORY defaults to the public one; a commit that is not there yet needs another address.
set -eu
dir=$1 repo=${2:-https://github.com/dsd-toolbox/audioproof}
pin=$(sed -n 's/^audioproof_commit = "\([0-9a-f]\{40\}\)"$/\1/p' "$(dirname "$0")/../../suites/upconverter.toml")
[ -n "$pin" ] || { echo "build-audioproof: no audioproof_commit in the suite" >&2; exit 2; }
mkdir -p "$dir"
git -C "$dir" init -q
git -C "$dir" fetch -q --depth 1 "$repo" "$pin"
git -C "$dir" checkout -q --detach FETCH_HEAD
[ "$(git -C "$dir" rev-parse HEAD)" = "$pin" ] || { echo "build-audioproof: not the pinned commit" >&2; exit 2; }
(cd "$dir" && cargo build --release --locked -p audioproof >&2)
echo "$(cd "$dir" && pwd)/target/release/audioproof"
