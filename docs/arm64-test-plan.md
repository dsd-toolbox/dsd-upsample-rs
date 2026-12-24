[dsd-upsample-rs](../README.md) › [Documentation](README.md) › ARM test plan

# ARM (aarch64 Linux) test plan

Status (18 Dec 2026): ARM is back, on real ARM hardware only (this lifts the suspension of 14 Dec). The release check is the job `arm64` of the candidate gate; `arm64.yml` stays by hand, with no nightly schedule. The ARM legs ran on the board since 11 Dec 2026 (`LAB_ARM64` is `true`; the `arm64.yml`
run on pull request #55 passed). The speed figures await a repeat with the method of
[measurements](measurements.md) before they are published. This page says per leg what it needs.

Decision (19 Dec 2026): the `arm64` job is advisory. ARM testing is slow, so it does not hold up a release, but it still gets done. The ARM board is slow and runs one job at a time, so it must not set the release pace; results are still required and tracked. `candidate-gate / verdict` is posted when the x86 jobs finish; the job `arm-report` posts `candidate-gate / arm` for the same commit, a red result opens an issue (for the product's developer), and the `arm-watch` job of `nightly-gate.yml` raises a lab anomaly when a candidate has no ARM status 48 hours after its tag. Release notes say "ARM: tested on hardware" only when the ARM status of that exact commit is green, otherwise "ARM: test pending" or "ARM: known issue #N". This is a manual rule: no tool reads the ARM status, so whoever writes the release notes checks `candidate-gate / arm` for the tagged commit.

Decision (20 Dec 2026): ARM jobs run for release candidates only. The `resolve` job of `candidate-gate.yml` computes `is_rc` (the ref is `vX.Y.Z-rcN`, or `vX.Y.Z-rc.N`); `arm64` and `arm-report` run only when it is true, so a gate started by hand on a branch or commit skips ARM and posts no `candidate-gate / arm` status.

## What the test machine is

A Jetson Orin Nano class board: aarch64, 6 cores, 7 GiB of memory, NVMe, RHEL 9.8 (image mode),
KVM and FUSE present. It has **one job slot**: legs run one after the other. Containers of 20
userlands (glibc 2.28 to 2.44, and musl) share the host's 5.14 kernel; virtual machine guests with
their own kernels (5.14 to 7.3, one at a time, 2 GiB each) are run by the lab's host scripts.

## The legs

Runner labels: `lab-arm64` (native, no mount) and `lab-arm64-fuse` (a mount is needed; no leg of
this product needs it today). The ARM board serves both since 10 Dec 2026. In the workflow `.forgejo/workflows/arm64.yml`
a `probe` job decides whether the legs run; if not, the legs are **skipped** and the `probe` job's log
says why. They do not fail and do not wait in the queue.

How `probe` decides, first match wins:

1. A run started by hand with the input `force` set: the legs run. Whoever starts it answers for the
   runner being online; with no runner the jobs wait in the queue.
2. The variable `LAB_ARM64` (repository or organisation): `true` runs the legs, `false` skips them.
3. The server's runner list: the legs run when a runner with the label is online. A job's own token
   may not read that list (HTTP 403 on every run so far), so this works only when the secret
   `RUNNERS_READ_TOKEN` holds a token that may. Without it the legs are skipped and the log says that
   the state of the runner is not known.

So when the runner is registered, one of these is needed before a leg runs: the variable, the secret,
or a forced run by hand. Until 9 December 2026 the workflow had only the third way with the job's own
token, which could never have said yes.

| Leg | What it runs | When | Release-blocking | Needs |
|---|---|---|---|---|
| `test-arm64` | `cargo test --release --workspace` (golden hashes), CLI and C library build, glibc 2.34 floor, C smoke test | by hand | no: blocks nothing | runner label `lab-arm64` |
| `musl-arm64` | the same tests on `aarch64-unknown-linux-musl` | by hand | no | runner label `lab-arm64` |
| `userlands-arm64` | the suite built and run in Debian 12, Ubuntu 24.04, Fedora 44 and Alpine 3.22 (UBI 9 is the image of `test-arm64`) | by hand | no | runner label `lab-arm64` |
| `product-arm64` | vector against scalar code (once it exists), heap-flat, memory and speed notes on 7 GiB | by hand | no | `lab-arm64` |
| `arm64` (job of `candidate-gate.yml`) | the ARM release check, one job so its steps run in sequence: native release build, full tests with the golden hashes, glibc 2.34 floor, C smoke test, a short soak (100 conversions), timings of a real conversion (DSD64 to DSD256 and DSD512, 30 s stereo) | release candidates only (`v*-rc*` tags, or candidate-gate dispatch with an RC tag `ref`); not nightly dispatches of `main` | no: advisory (posts `candidate-gate / arm`; see decision above) | `lab-arm64` (the ARM board: 6 cores, 7 GiB, 150-minute limit) |
| kernels 5.14 to 7.3 in virtual machines (RHEL 9.8/10.3, CentOS Stream, Alma, Rocky, Fedora, Debian, Ubuntu, openSUSE) | the same release binary inside each guest | by hand, before a minor release | no | `lab-arm64` with KVM; the lab's host scripts, not this repository |
| bare board, RHEL 9.8 | what `test-arm64` runs, with no container | every run of `test-arm64` | as above | `lab-arm64` |

Measured on the board (6 cores, 7 GiB) on 24 December 2026, the code of 0.3.0, run 3905 of `arm64.yml`, all jobs green:

| Job | Time |
|---|--:|
| `test-arm64` (RHEL 9 userland) | 35 min, of which the tests 31 min |
| `musl-arm64` | 34 min |
| `userlands-arm64`: Alpine 3.22, Debian 12, Ubuntu 24.04, Fedora 44 | 32 to 37 min each |
| `product-arm64` | 6 min |

The slowest tests: `mem_length` about 13 min, `stability` 7 min with the short signals, the unit tests 1.6 min. In the gate's
`arm64` job of `v0.3.0-rc7` a release build took 64 s; that job then hit a limit of one hour in the stability tests at their
full length. Its limit is 150 minutes now. All of the code is scalar on aarch64, as on x86-64: there is no NEON path, and
the golden hashes are the same on both.

The stability tests run with `STABILITY_SECONDS=0.2` on the board, in the `arm64` job and in `arm64.yml`: the same signals and combinations, 0.2 s per signal instead of 1.5 s, as in the debug tests of a pull request. The output is byte-identical on every platform, so the 1.5 s run and the 60 s set of the candidate gate on x86-64 cover the full length.

No valgrind, fuzzing, Miri or long soak on ARM (x86 covers them), no emulation, and no wide userland matrix in the gate.

Small set: `test-arm64` and `musl-arm64` (about 15 to 30 minutes of the one
slot). Wide matrix: everything else. Both run by hand only (`arm64.yml`); the release check (`candidate-gate.yml` `arm64`) runs on release candidates only.

## Not covered

- FreeBSD and other non-Linux guests on ARM; Windows on ARM (not a release target, never run).
- 32-bit ARM, and aarch64 CPUs other than the one in this board (other cores can differ in speed, not in output).
- Kernels in virtual machines are by hand, not part of the pull request workflow.
- Real music files (not on the runner), and DSD1024 speed (see below).

## What is published for ARM

| Artifact | Built by | Proved by | Status |
|---|---|---|---|
| macOS universal archive (arm64 and x86_64 slices) | release workflow on GitHub's macOS arm64 runner | the same tests on that runner (release, golden hashes) | tested on GitHub's runner only; no lab leg |
| Linux aarch64 archive | `release-arm.yml` on GitHub's `ubuntu-24.04-arm` runner, started by the release tag, apart from `release.yml` | the same tests on that runner (release, golden hashes), linked for glibc 2.17 or later; the `arm64` job of the candidate gate on the board | restored 18 Dec 2026; the files for v0.2.0 are added by a manual run of `release-arm.yml` |
| Windows on ARM | **not published** | none | not a release target |
| crates.io source | n/a | builds and tests with `test-arm64` | none |

The release does not wait for the board, and no workflow reads the ARM legs: the release workflow
builds and tests the Linux aarch64 files natively on GitHub's ARM runner, together with the other
files. The ARM check on the board is an advisory job of the candidate gate (posts `candidate-gate / arm`); `test-arm64` and the wide legs of `arm64.yml` are extra checks started by hand.

## Product specifics

- **NEON against the scalar reference.** The crate has no NEON (or other vector) code today, so there
  is nothing to compare: the output is the scalar code's, and the golden hashes in `crates/dsd-upsample/tests`
  already prove it byte-identical on aarch64 (macOS, and Linux with `test-arm64`). When vector code is
  added (including for DSD512 and DSD1024, [design note](dsd512-1024-design.md)), the rule in
  [AGENTS.md](../AGENTS.md) holds: byte-identical, no fused multiply-add, fixed summation order. The
  `product-arm64` leg then runs the vector path against the scalar one on the board; the comparison
  test is part of that change.
- **Speed and memory on 7 GiB.** `product-arm64` records memory and runs the heap-flat test; the speed
  figure comes from `tools/speed` and is kept as a note, not a gate: the README promises no speed on ARM.
  In the `arm64` job of `v0.3.1-rc2`, 30 s of stereo DSD64 took 19.8 s to DSD256 (1.5 times real time) and 36.3 s to
  DSD512 (0.8 times real time, so too slow for live conversion on this board). DSD1024 is not measured.
- **Quality with audioproof on ARM.** The comparison of `tools/quality` runs on x86-64 in the
  candidate gate. Because output is byte-identical, an ARM run of it would be a repeat; the plan is one
  run per minor release by hand, comparing the hash of the output files with the x86-64 run, not the
  measurements.

## Next steps

1. A runner with the labels (a lab change, outside this repository), and the variable `LAB_ARM64`
   set to `true` or the secret `RUNNERS_READ_TOKEN` (settings, also outside this repository).
2. The first `arm64` workflow run on the board (a forced run by hand is enough for it); link it from the issue and fix this page with what it showed.
3. No pull request or merge waits for the legs of `arm64.yml`; only the candidate gate carries the ARM release check. The per-push ARM check on the public repository runs on GitHub's ARM runner (`ci.yml`).
