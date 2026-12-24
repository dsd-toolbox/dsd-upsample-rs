#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Fails unless each universal file runs from the macOS versions every release so far does: 10.12 on x86_64 and
# 11.0 on arm64 (the values in the 0.2.0 files). The build machine's Xcode must not raise them unseen.
#   sh .github/scripts/check-macos-min.sh FILE...
set -eu
[ $# -gt 0 ] || { echo "usage: check-macos-min.sh FILE..." >&2; exit 2; }
fail=0
for f in "$@"; do
  for want in x86_64:10.12 arm64:11.0; do
    arch=${want%%:*} min=${want#*:}
    # LC_BUILD_VERSION has "minos", the older LC_VERSION_MIN_MACOSX has "version"
    got=$(otool -arch "$arch" -l "$f" | awk '/cmd LC_BUILD_VERSION/ { b = 1 } /cmd LC_VERSION_MIN_MACOSX/ { v = 1 }
      b && $1 == "minos" { print $2; exit } v && $1 == "version" { print $2; exit }')
    if [ "$got" = "$min" ]; then echo "ok    $f $arch: macOS $got"
    else echo "::error::$f $arch: needs macOS ${got:-unknown}, must stay at $min"; fail=1; fi
  done
done
exit $fail
