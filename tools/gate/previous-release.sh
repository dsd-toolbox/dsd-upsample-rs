#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Prints the previous release's tag for a candidate commit: the highest final tag (vX.Y.Z, no suffix)
# below the version in Cargo.toml, looked up in this repository's tags first and then in the public
# repository (a read-only ls-remote). Before the first release the plan says "the previous candidate"; this
# script then prints nothing and exits 1.
set -eu
cd "$(dirname "$0")/../.."
v=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
tags=$( { git tag -l 'v[0-9]*' ; git ls-remote --tags https://github.com/dsd-toolbox/dsd-upsample-rs 2>/dev/null | sed -n 's|.*refs/tags/\(v[0-9.]*\)$|\1|p' ; } | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sort -uV)
prev=$(printf '%s\nv%s\n' "$tags" "$v" | sort -uV | grep -B1 -x "v$v" | head -n 1)
[ -n "$prev" ] && [ "$prev" != "v$v" ] || exit 1
echo "$prev"
