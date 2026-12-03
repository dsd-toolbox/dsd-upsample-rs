# Rules for contributors and agents

- **Before every push run `make check`** (format, clippy with `-D warnings`, the debug tests and the
  Python unit tests; quiet when green). CI runs heavier checks on top: release tests, heap-flat, the C
  smoke test and leak loop, musl, docs, fuzz build, MSRV and Miri (`tools/local-ci.sh` runs most on one machine).
- **Licence boundary.** No GPL or LGPL code, tables or coefficients are copied into this
  repository's crates. Designs come from published literature and permissively licensed
  tools; record the source of every borrowed idea, design method or table in
  `PROVENANCE.md`.
- **Determinism.** Within a release, output must be byte-identical across platforms, SIMD
  levels and build profiles. No fused multiply-add, no runtime-generated filter coefficients from platform
  libm, no FFT libraries that choose algorithms per CPU in the output path. The golden
  hashes in `crates/dsd-upsample/tests` change only on purpose, in a change that says why and
  adds the change and its measured effect to `CHANGELOG.md`.
- **Pull requests** with green required checks: `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, tests in debug and release on Linux
  (x86_64), macOS (arm64) and Windows x64, and the C smoke test (`tools/c-smoke.sh`).
- **Unsafe code** lives only in `crates/dsd-upsample-capi`; every `unsafe` block carries a
  `SAFETY:` comment.
- Every change updates the README and docs where needed.

## Where the truth lives (pipeline, 1 Dec 2026)
- Internal main of this repository is public main plus the merged, not yet released work. GitHub receives it by the mirror; nothing is merged on GitHub. Issues are worked on the internal twin here, never on GitHub.
- The old `-dev` and `-work` repositories of this product are reference only. Do not push to them.
- Never delete history (branch, tag, commit): decide, then move the branch under `archive/`.
- The first job of a Developer here is the issue "Reconcile the local repositories with the public one" (it carries `RECONCILE-SURVEY.md`).
