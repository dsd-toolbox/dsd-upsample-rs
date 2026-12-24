# Rules for contributors and agents

- **Before every push run `make check`** (format, clippy with `-D warnings`, the debug tests and the
  Python unit tests; quiet when green). Before merge, CI also builds the release profile, runs the C
  smoke test, a short Miri subset, 60 seconds of fuzz, a Rust 1.83 compile check (1.85 for the CLI crate), the musl library
  link check and a short AddressSanitizer loop. Release tests, the full musl suite, full MSRV tests,
  ThreadSanitizer, full Miri, the longer fuzz, and macOS and Windows run every night (`CONTRIBUTING.md`).
  `tools/local-ci.sh` still runs the full Linux set on one machine.
- **Licence boundary.** No GPL or LGPL code, tables or coefficients are copied into this
  repository's crates. Designs come from published literature and permissively licensed
  tools; record the source of every borrowed idea, design method or table in
  `PROVENANCE.md`.
- **Determinism.** Within a release, output must be byte-identical across platforms, SIMD
  levels and build profiles. No fused multiply-add, no runtime-generated filter coefficients from platform
  libm, no FFT libraries that choose algorithms per CPU in the output path. The golden
  hashes in `crates/dsd-upsample/tests` change only on purpose, in a change that says why and
  adds the change and its measured effect to `CHANGELOG.md`.
- **Pull requests** need green checks for `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, the debug tests (`make check`), `cargo doc` and a
  release build, plus the other short jobs in that workflow. Release tests on macOS and Windows,
  and the rest of the full set, run every night (`CONTRIBUTING.md`).
- **Unsafe code** in what ships lives only in `crates/dsd-upsample-capi`; every `unsafe` block there
  carries a `SAFETY:` comment. Tests may use it for a counting allocator or a system call, nothing else.
- Every change updates the README and docs where needed.
