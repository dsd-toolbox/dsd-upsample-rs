#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Builds the SoX fork with DSD output (the pinned source of sox-dsd.Containerfile) where neither a container nor
# autotools is at hand: gcc, cmake, make and curl are enough. A measuring instrument only; nothing of it is shipped.
# The last line of the output is the path of the binary.
#   tools/measure/build-sox-dsd.sh DIR
set -eu
dir=$1
here=$(cd "$(dirname "$0")" && pwd)
commit=$(sed -n 's/^ARG SOX_COMMIT=//p' "$here/sox-dsd.Containerfile")
sum=$(sed -n 's/^ARG SOX_SHA256=//p' "$here/sox-dsd.Containerfile")
mkdir -p "$dir/src"
cd "$dir"
curl -fsSL -o sox.tar.gz "https://github.com/mansr/sox/archive/$commit.tar.gz"
echo "$sum  sox.tar.gz" | sha256sum -c - >&2
tar xzf sox.tar.gz --strip-components=1 -C src
# the fork's CMake files do not know its own additions
sed -i -e 's/^  silence$/  sdm\n  dop\n  silence/' -e 's/^  dat$/  dat\n  dsf\n  dsdiff/' src/src/CMakeLists.txt
cmake -S src -B build -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
  -DCMAKE_C_FLAGS="-std=gnu99 -w -Wno-implicit-function-declaration -Wno-incompatible-pointer-types" >&2
make -C build -j"$(nproc)" sox >&2
echo "$PWD/build/src/sox"
