#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# pin-previous.sh TAG: fail unless TAG's commit equals the one pinned in previous-releases.txt.
# A previous release not listed there is refused: add its line in a reviewed change first.
set -eu
cd "$(dirname "$0")/../.."
tag=$1
want=$(awk -v t="$tag" '$1 == t { print $2 }' tools/gate/previous-releases.txt)
[ -n "$want" ] || { echo "pin-previous: $tag is not pinned in tools/gate/previous-releases.txt"; exit 1; }
got=$(git rev-parse "refs/tags/$tag^{commit}")
[ "$got" = "$want" ] || { echo "pin-previous: $tag is $got, pinned $want: the tag moved"; exit 1; }
echo "pin-previous: $tag = $got"
