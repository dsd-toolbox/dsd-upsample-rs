# Contributing

How to build and test dsd-upsample, which checks run when, and the rules a change must keep. Report bugs and
propose changes on [GitHub](https://github.com/dsd-toolbox/dsd-upsample-rs/issues). Report a security problem
as [SECURITY.md](SECURITY.md) says.

## Build and test

You need Rust (the libraries build with 1.83 or later, the command with 1.85 or later) and Python 3.11 or
later for the tests of the tools, which use only Python's standard library. `make` and the scripts need a POSIX
shell.

```sh
git clone https://github.com/dsd-toolbox/dsd-upsample-rs.git
cd dsd-upsample-rs
cargo build --release
make check
```

`make check` uses the Rust on your `PATH`. Our checks run it with Rust 1.100.0, so another version may give
other clippy warnings. The measurement scripts need more: their Python packages are in
`tools/requirements.txt`.

`cargo build --release` writes the command to `target/release/dsd-upsample`. `make check` is the one command a
change must pass before it is pushed: `cargo fmt --check`, clippy with warnings as errors, the tests in debug,
and the unit tests of the scripts in `tools/`. It prints one line per step, and the full output of a step that
fails.

More, when your change touches that part:

| Command | What it checks |
|---|---|
| `cargo test --workspace --release` | The tests in release, as the release builds run them |
| `RUSTDOCFLAGS="-D warnings" cargo doc --locked -p dsd-dsp -p dsd-upsample --no-deps` | The Rust documentation builds without warnings |
| `tools/c-smoke.sh` | The C library: a C test and the C example, with AddressSanitizer when clang is installed |
| `tools/c-leak.sh 100` | The C library in a leak loop under AddressSanitizer |
| `tools/musl-check.sh` | The tests and the C library on musl |
| `tools/local-ci.sh` | The full Linux set on one machine |

## Which checks run when

**Before a merge**, on our own test machines (Linux x86_64): `make check`; a release build with the C smoke
test; the Rust documentation build and the tests of the release scripts; a short Miri run; 60 seconds of
fuzzing; a compile check with Rust 1.83 (1.85 for the command); a link check of the C library on musl; the leak
loop with 100 rounds; and `cargo deny` (licences and security advisories). A pull request that changes only
Markdown files under `docs/` skips the Rust jobs, unless it touches `docs/options.md`, `docs/quality.md`,
`docs/measurements.md` or a page in `docs/quality/`, which tests and scripts read. These checks do not run on
GitHub: on a pull request there you see only the CodeQL scan.

**After a merge**, on every push to `main`, these checks run again on our machines: the release build with the C
smoke test, the documentation build, all script tests, the compile check with Rust 1.83 and 1.85, the link check
on musl and `cargo deny`. On the same push, GitHub runs format, clippy, the build and the debug tests (`check`),
and the documentation build, some script tests and the workflow lint (`lint`). A release tag waits for both of
GitHub's jobs. GitHub runs Miri, fuzzing and the leak loop every night, the first two in a longer form than before
a merge.

**Every night**, on GitHub's machines:

- the tests in debug and release on Linux x86_64, Linux arm64, macOS 15 (arm64) and Windows Server 2025;
- the full test suite on musl, and with Rust 1.83 and 1.85;
- the public Rust interface against the last version on crates.io (`cargo-semver-checks`);
- the full Miri run, 30 minutes of fuzzing, the leak loop with 100 rounds, ThreadSanitizer and CodeQL.

So a change that breaks only macOS or Windows is found the next night, not before the merge.

**Every week**, GitHub runs OpenSSF Scorecard, which rates the repository's supply-chain practices. It publishes the
score and sends its findings to code scanning.

**For a release candidate**, on our own test machines:

- the quality checks of [Measured quality](docs/quality.md#what-is-measured-again-for-every-release);
- the long stability set, longer fuzzing and leak runs;
- the soak test (`crates/dsd-upsample/tests/soak.rs`): 1,200 conversions in one process. The thread count
  must return to its start after every conversion. In the last quarter
  of the run the counted live heap may be at most 64 KiB above that of the second quarter, and resident memory
  after `malloc_trim` at most 4 MiB above it. Leaks put in on purpose must fail both checks in every run. The
  live heap finds a leak from 110 bytes per conversion on. Resident memory is for memory taken past the
  allocator; it is no measure for a leak on the heap;
- valgrind, Miri and ThreadSanitizer;
- a speed measurement;
- a run on an ARM board, whose result is reported and does not block a release.

While these checks run, an issue "How to prepare for X.Y.Z" is opened from the changelog, and the tests of the
known projects that use dsd-upsample are started against the candidate. The final tag waits for their answers,
24 hours at most.

**For a release**, on GitHub: each archive is built on its own system, all tests run there in release before
the archive is packed, the macOS files are signed and notarised, every archive gets a build provenance
attestation, and the crates are published. The release does not wait for the macOS files or the Linux arm64
files: its notes say that they follow, and separate jobs add them later. An open issue on GitHub names files that
are still missing. A release candidate tag (`vX.Y.Z-rcN` or `vX.Y.Z-rc.N`) starts no
release workflow, and the ARM release workflow refuses one given by hand.

The release page gets a block "Tested before release": what ran on the tagged commit, counted from the job
records. A figure that cannot be read is left out, and the block never stops a release.

### What no release job tests

The release page lists these as "Not covered" (`NOT_COVERED` in `.github/workflows/release.yml`; change both
together):

- real music: the jobs convert generated signals, and music is converted by hand before a release;
- playback on a DAC;
- installing the archives on clean machines, which is done by hand;
- the Intel half of the macOS archive, which is built but not run;
- Windows 10, and Windows on ARM, which is not built.

## Rules

- **The same bytes everywhere.** Within a release, output must be byte-identical on every system and in every
  build profile. No fused multiply-add, no filter coefficients computed at run time with the system's maths
  library, no FFT library that picks an algorithm per CPU in the output path. The stored hashes in
  `crates/dsd-upsample/tests` change only on purpose, in a change that says why and adds the change and its
  measured effect to `CHANGELOG.md`.
- **Provenance.** No GPL or LGPL code, tables or coefficients are copied into the crates. Designs come from
  published literature and from tools with permissive licences. Record the source of every borrowed idea,
  design method or table in [PROVENANCE.md](PROVENANCE.md).
- **Unsafe code** in what ships lives only in `crates/dsd-upsample-capi`, and every `unsafe` block there has a
  `SAFETY:` comment.
- **Changelog.** Projects that use dsd-upsample prepare for a release from `CHANGELOG.md`. Name new and changed
  API, new error and warning codes, changed defaults, and what does not change. An entry that breaks callers
  starts with `**Breaking`, as in `**Breaking (Rust): ...**`.
- **Documentation.** A change updates the pages it makes untrue. A new option needs a row in
  `docs/options.md`; a test fails without it.

## Measure the quality

[Measured quality](docs/quality.md#measure-it-yourself) has the commands. Measure a
change of a modulator on [passages of real music](tools/passages/README.md) as well, with the build of `main` as
the reference, and put the table in the pull request. A change that moves a measured
figure by more than 0.1 dB fails the comparison with the previous release, unless
[`suites/upconverter.toml`](suites/upconverter.toml) records the decision that explains it (an entry
`[[quality.explained]]` with the version, the figures, the expected range and a link to the decision).

## Adding a filter or a modulator

The filters and modulators are listed in `crates/dsd-dsp/src/registry.rs`. To add one:

1. Add its `Entry` (name, description, source, the page with its figures).
2. Add the selectable kind (`FilterPreset` or `ModulatorKind`), in the same order.
3. Record the source of the design in `PROVENANCE.md`.
4. Run `cargo test`.

The test `crates/dsd-upsample/tests/registry_gate.rs` then checks the new entry without further change. A
modulator must not clip a state or reset on full-scale squares, a step, a 20 kHz sine and full-scale sines at
100 and 150 kHz, and must reach a SINAD of 45 dB for a 1 kHz tone at DSD64. A filter must be as stable on
squares, a step and a 20 kHz sine, and must keep tones at 1 kHz and 16 kHz within 0.1 dB of each other. An
entry that cannot meet a limit for a reason in its design says so in `gate_exception`; the reason is reviewed
with the change.
