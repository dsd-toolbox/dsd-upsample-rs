[dsd-upsample-rs](../README.md) › [Documentation](README.md) › Release process

# Release process

The maintainer's steps to publish a release, and where its builds go. The
process shared by all DSD Toolbox projects is in
[dsd-toolbox: CI/CD](https://github.com/dsd-toolbox/dsd-toolbox/blob/main/docs/ci-cd.md).

## Making a release

1. CI green on main; `docs/measurements.md` current (`python tools/measure_suite.py`). The three
   crates (`dsd-dsp`, `dsd-upsample`, `dsd-upsample-cli`) share the workspace version; check that
   `cargo publish --dry-run -p dsd-dsp` passes and `cargo package -p dsd-dsp --list` shows only
   sources, tests, README, NOTICE and the licence files.
2. Bump the workspace version, update `CHANGELOG.md` (the release notes come from it: the
   `## X.Y.Z - YYYY-MM-DD` section, dated, not `LAUNCH-DATE`), tag `vX.Y.Z` and push the
   tag. `.github/workflows/release.yml` then:
   - on `ubuntu-24.04` (x86_64), checks that `CHANGELOG.md` has that section
     (`.github/scripts/release-notes.sh`), runs the full test suite
     in release, golden hashes included, then builds the CLI and the C library, both linked with
     cargo-zigbuild against glibc 2.17 (`.github/scripts/build-linux.sh`),
     checks that they need no newer glibc and packages a `.tar.gz` with its `.sha256`;
   - on `macos-26`, runs the full test suite in release (arm64) and builds a universal (arm64
     and x86_64) CLI and library; this job has no environment and no secrets, and it hands
     the unsigned files to the next job with a SHA-256 manifest;
   - in `macos-sign`, checks those files against the manifest, signs and notarises them and
     packages a `.zip`, with no checkout and no build; without its signing secrets the job
     fails rather than ship an unsigned macOS binary;
   - on `windows-2025`, runs the full test suite in release and builds the x86_64 CLI and
     library, again with no environment and no secrets. With the repository variable
     `WINDOWS_SIGNING` set to `off`, it packages the unsigned `.zip`, named `-unsigned`
     (`dsd-upsample-vX.Y.Z-unsigned-x86_64-pc-windows-msvc.zip`). With `required` (the
     default), `windows-sign` takes the files with their manifest, signs them with SSL.com
     eSigner (cloud signing; the `ES_*` secrets; missing secrets fail the job), checks each
     signature, its timestamp and the signer against the repository variable
     `WINDOWS_SIGNER_THUMBPRINT`, and packages the `.zip`. Windows on ARM is not built;
   - in the `publish` job (environment `release`, tag pushes only, after the build and
     Linux and Windows jobs), checks the sums and the exact list of four files, adds
     build provenance attestations and creates a draft release with the notes from that
     section; it stops if the section is missing, empty or undated. The notes end with a line
     saying that the Linux aarch64 and the macOS files follow, then the block "Tested before release": what ran
     on the tagged commit, and [what no release job tests](release-test-plan.md#what-no-release-job-tests).
     The job `tested` makes that text with read rights only (`.github/scripts/tested-before-release.sh`,
     which counts the job records). A figure that cannot be read is left out, and a missing block never
     stops a release: both jobs warn.
   The same tag also starts `.github/workflows/release-arm.yml` (see below). A release candidate tag
   (`vX.Y.Z-rcN` or `vX.Y.Z-rc.N`) starts neither workflow, and `release-arm.yml` refuses one given by hand.
3. Check the draft and publish it. The crates need no hand step: the `crates` job of `release.yml`
   runs after `publish` on the same tag, enters the environment `release` and gets a short-lived
   crates.io token by trusted publishing (`rust-lang/crates-io-auth-action`; crates.io trusts
   `release.yml` with that environment for all three crates; no token is stored in CI). It publishes
   `dsd-dsp`, waits for the index, then `dsd-upsample`, then `dsd-upsample-cli` (each depends on the
   one before at the exact release version); a version already listed is
   skipped, so re-running the failed job finishes a partial publish. The environment (`release` for
   the `crates` job, `crates-io` for the manual `publish-crates.yml`) needs required reviewers, and
   `publish-crates.yml` refuses a tag whose commit is not an ancestor of `main`. You do not need to wait for
   the ARM files: the ARM step works on the draft and on the published release.

## The macOS files follow

GitHub is often short of macOS machines, so nothing waits for them. The jobs `macos` and `macos-sign` run in
parallel. When the release exists and the signed files are there, `publish-macos` checks its own exact list of two files
(`check-release-files.sh macos`), adds the build provenance attestation, adds the files to the release and removes the
"macOS files follow" line from the notes.

- **If GitHub gives a macOS job up, or it fails:** the job `macos-issue` opens one issue, "Release vX.Y.Z: macOS files
  are not out yet", and closes it when the files are out. Re-run the failed jobs of the release run; the finished
  platforms are not built again, and no new version is needed.
- **A fault that only macOS shows:** the release stays as it is; the repair goes into the next patch version.
- **Tests on macOS** run every night and on the tag in a workflow of their own, `macos.yml`.
- **Dry run:** a manual run of `release.yml` leaves macOS out unless its input `macos` is set.

## Linux aarch64 follows

Linux aarch64 is built by `release-arm.yml`, on the same tag and commit, apart from
`release.yml`, so a red ARM job never holds up the other platforms. It runs the same full test
suite natively on `ubuntu-24.04-arm`, packs the archive the same way (`package-linux.sh`),
checks its own exact list of two files (`check-release-files.sh arm`), adds the build
provenance attestation, waits for the release to exist (up to five hours), adds the two files
to it and removes the "ARM files follow" line from the notes.

- **If it fails:** the workflow opens one issue, "Release vX.Y.Z: Linux aarch64 files are not out
  yet", and closes it when the files are out. Run it again, no new
  version: Actions, "Release (Linux aarch64)", Run workflow, `tag` = `vX.Y.Z`. It builds the
  tag again, so the files come from the tagged commit.
- **Immutable releases:** if the release is published and GitHub's immutable releases are on,
  files cannot be added to it (a draft still takes them). The upload then fails and the
  workflow puts the files in a release of their own, `arm-vX.Y.Z`, on the same commit, and the
  notes of the main release link to it. This path has not been run against an immutable
  release yet; check the repository setting and, if it is on, expect it.
- **Dry run:** a manual run with `tag` empty builds and tests aarch64 and keeps the archive as an
  artifact; `simulate_failure` fails the ARM job on purpose. A manual run of `release.yml`
  does not need the ARM job, so it completes for the other platforms either way.

A manual run of the workflow (workflow_dispatch) is a dry run: it builds and tests every
platform (macOS only when asked) and keeps the archives as workflow artifacts, the macOS and Windows ones unsigned and
named `-UNSIGNED`; it never creates a release. It accepts
`LAUNCH-DATE` in the `CHANGELOG.md` section; a tag does not. CI checks on pushes to main and on
pull requests that the section for the workspace version exists and is not empty.

Actions are pinned to commit SHAs, and the Rust toolchain comes from rustup at the version in
`RUST_STABLE`. Signing secrets live in the GitHub environment `release` (required reviewers).
Only the signing jobs and the publishing jobs enter it, and only on a tag push, so a dry run reads no
environment secret; the names are at the top of `release.yml`.

## Distribution

- **Linux:** the release archives for x86_64, and for aarch64 shortly after (glibc 2.17 or
  later), and
  `cargo install dsd-upsample-cli`.
- **macOS:** the universal release archive, signed and notarised, and `cargo install`. Never
  an unsigned macOS binary: Gatekeeper holds a quarantined unsigned binary behind a dialog.
- **Windows:** the x64 release zip (not code-signed yet, so no `.exe` installer for browser
  download) and `cargo install`. Until the project's code-signing certificate is in place,
  releases are made with the repository variable `WINDOWS_SIGNING` set to `off`: the zips are
  named `-unsigned`, and the install guide leads with the SHA-256 check.

## See also

- [Install guides](install/README.md)
- [Measurements](measurements.md): refreshed before each release
- [Releases](https://github.com/dsd-toolbox/dsd-upsample-rs/releases)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
