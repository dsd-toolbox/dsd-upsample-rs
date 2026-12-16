# Image for the lab-gate and lab-perf runner labels (see docs/lab-ci.md). The stock lab-container-rust image
# has Rust and clang but no rustup, no AddressSanitizer runtime, no valgrind and no Python.
# Build on the runner host:  podman build -t saturn.home.arpa:30160/lab/ci-gate:3 -f .forgejo/gate.Containerfile .forgejo
FROM quay.io/fedora/fedora:44
RUN dnf -y install --setopt=install_weak_deps=False \
      rustup clang compiler-rt gcc gcc-c++ make cmake pkgconf-pkg-config openssl-devel \
      valgrind musl-gcc binutils diffutils git nodejs python3 python3-pip python3-numpy python3-scipy pipx \
      curl findutils tar gzip xz which ca-certificates procps-ng jq util-linux-core flac \
 && dnf clean all && rm -rf /var/cache/dnf
# Toolchains the repository pins (ci.yml RUST_STABLE, FUZZ_NIGHTLY, the MSRV), group-writable so the
# unprivileged job user can add more.
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN rustup-init -y --no-modify-path --profile minimal --default-toolchain none \
 && rustup toolchain install 1.100.0 --profile minimal -c clippy,rustfmt \
 && rustup toolchain install 1.83 --profile minimal \
 && rustup toolchain install nightly-2026-11-01 --profile minimal -c miri,rust-src \
 && rustup target add --toolchain 1.100.0 x86_64-unknown-linux-musl \
 && rustup default 1.100.0 \
 && cargo install --locked cargo-fuzz --version 0.13.2 \
 && rm -rf /opt/cargo/registry /opt/cargo/git \
 && chgrp -R 0 /opt/rustup /opt/cargo && chmod -R g+rwX /opt/rustup /opt/cargo
RUN useradd -u 1001 -g 0 -m -d /home/default default
USER 1001
WORKDIR /home/default
