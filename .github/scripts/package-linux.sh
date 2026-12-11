#!/bin/sh
# Package the Linux release archive from target/release (CLI and C library), with its sum.
#   sh .github/scripts/package-linux.sh TARGET TAG
# Writes dsd-upsample-TAG-TARGET.tar.gz and .tar.gz.sha256 in the current directory. Used by
# release.yml (x86_64) and release-arm.yml (aarch64), so both make the same archive.
set -eu
[ $# -eq 2 ] || { echo "usage: $0 TARGET TAG" >&2; exit 2; }
target=$1
tag=$2
d=dsd-upsample-$tag-$target
mkdir -p "$d/lib" "$d/include"
cp target/release/dsd-upsample "$d/"
cp target/release/libdsd_upsample.so "$d/lib/libdsd_upsample.so.1"
ln -s libdsd_upsample.so.1 "$d/lib/libdsd_upsample.so"
cp target/release/libdsd_upsample.a "$d/lib/"
mkdir -p "$d/lib/pkgconfig"
# ${pcfiledir} is pkg-config's own variable, written into the .pc file as is.
# shellcheck disable=SC2016
sed -e 's|^prefix=@PREFIX@$|prefix=${pcfiledir}/../..|' -e "s|@VERSION@|${tag#v}|" \
  crates/dsd-upsample-capi/dsd_upsample.pc.in > "$d/lib/pkgconfig/dsd_upsample.pc"
cp crates/dsd-upsample-capi/include/dsd_upsample.h "$d/include/"
cp README.md LICENSE-MIT LICENSE-APACHE NOTICE "$d/"
tar -czf "$d.tar.gz" "$d"
sha256sum "$d.tar.gz" > "$d.tar.gz.sha256"
