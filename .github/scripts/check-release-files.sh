#!/bin/sh
# Exact file list of a release step, and the sums.
#   sh .github/scripts/check-release-files.sh main|macos|arm TAG DIR [off]
# main: the Linux x86_64 and Windows x86_64 archives, each with its .sha256 (four files).
# macos: the macOS archive with its .sha256 (two files).
# arm:  the Linux aarch64 archive with its .sha256 (two files).
# "off" (main only) names the Windows zip "-unsigned" (WINDOWS_SIGNING off).
# Fails on any missing or extra file, or a wrong sum.
set -eu
[ $# -ge 3 ] || { echo "usage: $0 main|macos|arm TAG DIR [off]" >&2; exit 2; }
step=$1; t=$2; dir=$3; sign=${4:-}
case $step in
  main)
    w=dsd-upsample-$t-x86_64-pc-windows-msvc.zip
    [ "$sign" = off ] && w=dsd-upsample-$t-unsigned-x86_64-pc-windows-msvc.zip
    list=$(printf '%s\n' "dsd-upsample-$t-x86_64-unknown-linux-gnu.tar.gz" "$w") ;;
  macos) list=dsd-upsample-$t-macos-universal.zip ;;
  arm) list=dsd-upsample-$t-aarch64-unknown-linux-gnu.tar.gz ;;
  *) echo "error: step must be main, macos or arm" >&2; exit 2 ;;
esac
want=$(printf '%s\n' "$list" | sed 'p;s/$/.sha256/' | sort)
have=$(find "$dir" -mindepth 1 -printf '%P\n' | sort)
if [ "$have" != "$want" ]; then
  printf 'want:\n%s\nhave:\n%s\n' "$want" "$have"; exit 1
fi
cd "$dir" && for f in *.sha256; do sha256sum -c "$f"; done
