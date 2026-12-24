#!/bin/sh
# Build the Linux release files (CLI and C library) for glibc 2.17 or later, with cargo-zigbuild:
# zig links against the symbol versions of the glibc named in the target, whatever the build
# machine has. Used by release.yml (x86_64) and release-arm.yml (aarch64), each natively.
#   sh .github/scripts/build-linux.sh setup          Rust target, zig and cargo-zigbuild, all pinned
#   sh .github/scripts/build-linux.sh test [ARG...]  the full test suite in release, linked the same way
#                                                    (or the part that cargo test's ARGs select)
#   sh .github/scripts/build-linux.sh build          the files, in target/TARGET/release, and the glibc check
# zig goes to $RUNNER_TEMP (or $TMPDIR or /tmp); its archive is checked against a SHA-256.
set -eu
glibc=2.17
zig_version=0.16.0
zigbuild_version=0.24.0
arch=$(uname -m)
case $arch in
  x86_64) zig_sha256=70e49664a74374b48b51e6f3fdfbf437f6395d42509050588bd49abe52ba3d00 ;;
  aarch64) zig_sha256=ea4b09bfb22ec6f6c6ceac57ab63efb6b46e17ab08d21f69f3a48b38e1534f17 ;;
  *) echo "error: no zig checksum for $arch" >&2; exit 2 ;;
esac
target=$arch-unknown-linux-gnu
tools=${RUNNER_TEMP:-${TMPDIR:-/tmp}}
zig=zig-$arch-linux-$zig_version
PATH=$tools/$zig:$PATH
export PATH
case ${1:-} in
  setup)
    rustup target add "$target"
    curl -sSfL --proto '=https' --tlsv1.2 -o "$tools/$zig.tar.xz" "https://ziglang.org/download/$zig_version/$zig.tar.xz"
    echo "$zig_sha256  $tools/$zig.tar.xz" | sha256sum -c
    tar -C "$tools" -xJf "$tools/$zig.tar.xz"
    zig version
    cargo install --locked cargo-zigbuild --version "$zigbuild_version" ;;
  test)
    shift
    cargo-zigbuild test --locked --workspace --release --target "$target.$glibc" "$@" ;;
  build)
    cargo-zigbuild build --locked --release -p dsd-upsample-cli -p dsd-upsample-capi --target "$target.$glibc"
    sh tools/glibc-floor.sh "$glibc" "target/$target/release/dsd-upsample" "target/$target/release/libdsd_upsample.so" ;;
  *) echo "usage: $0 setup|test [ARG...]|build" >&2; exit 2 ;;
esac
