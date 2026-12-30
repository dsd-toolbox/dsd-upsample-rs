[dsd-upsample-rs](../README.md) › [Documentation](README.md) › CI

# Where each check runs

A pull request is checked by the short workflow in `.forgejo/workflows/ci.yml`. On a push to the
default branch, GitHub Actions runs only two short jobs (`check` and `lint`) of `ci.yml`, keeping the
shared Actions pool free, and no newer push cancels them. Heavy cross-OS and long
Linux-portable checks run on GitHub's nightly schedule (staggered on odd minutes), by hand
(`workflow_dispatch`), and—except the 4-OS `test` matrix already covered by the release
workflows—on `v*` tags. Pull-request commits are never pushed to GitHub.

The `github-checks` commit status gates a release tag for the two short jobs on `main`. Every
check moved off pull requests or off `push: main` still runs before a release tag, through the
release candidate gate (`.forgejo/workflows/candidate-gate.yml` on `v*-rcN`), the GitHub
nightly/tag workflows, and the release workflows (`release.yml`, `release-arm.yml`). Performance
timing and the candidate gate stay on the lab CI. No `.packit.yaml` is used in this repository.

## Job placement

| Job | Where | Trigger |
|---|---|---|
| `changes` | `.forgejo/workflows/ci.yml` | PR (skips Rust jobs on docs-only PRs) |
| `test` (`make check`: fmt, clippy, debug tests, Python tests) | `.forgejo/workflows/ci.yml` | PR (cancel-in-progress), push to `main` (15m cap) |
| `build` (release build, C smoke test, instruction count: a warning above 1 %) | `.forgejo/workflows/ci.yml` | PR, push to `main` (10m cap) |
| `doc` (licence files, `cargo doc`, Python checks, release notes) | `.forgejo/workflows/ci.yml` | PR, push to `main` (always runs, 10m cap) |
| `miri-short` (6 fast C interface tests under Miri) | `.forgejo/workflows/ci.yml` | PR, push to `main` (10m cap) |
| `fuzz-smoke` (4 fuzz targets, 60s each) | `.forgejo/workflows/ci.yml` | PR, push to `main` (15m cap; 4m fuzz + cold build headroom) |
| `msrv` (`cargo check --all-targets` on Rust 1.83; the CLI crate on 1.85) | `.forgejo/workflows/ci.yml` | PR, push to `main` (10m cap) |
| `musl` (musl shared library link check) | `.forgejo/workflows/ci.yml` | PR, push to `main` (10m cap) |
| `asan` (C leak loop, 100 iterations) | `.forgejo/workflows/ci.yml` | PR, push to `main` (10m cap) |
| `deny` (`cargo deny` workspace + `fuzz/`) | `.forgejo/workflows/ci.yml` | PR, push to `main` (10m cap) |
| `fast-ok` (every job above passed) | `.forgejo/workflows/ci.yml` | PR (5m cap) |
| `published-text`, `fast-lane`, `security-approvals`, `pipeline-selftest` | `.forgejo/workflows/` | PR (path-filtered where applicable, cancel-in-progress) |
| `gate-dry-run` (not a workflow check yet) | `.forgejo/pipeline/gate_dry_run.py` | no workflow runs it; a pull request that changes the candidate gate is dry-run by hand (see `docs/lab-ci.md`) |
| `check` (fmt, clippy, build, debug tests) | `.github/workflows/ci.yml` | push to `main` (never cancelled by a newer push), `v*` tags, nightly (`17 4 * * *`), `workflow_dispatch` |
| `lint` (licence files, `cargo doc`, Python tests, release notes, `zizmor`) | `.github/workflows/ci.yml` | push to `main` (never cancelled by a newer push), `v*` tags, nightly (`17 4 * * *`), `workflow_dispatch` |
| `test` (Linux x86_64, Linux aarch64, Windows: debug + release tests, `heap-flat` 10 rounds, C smoke, C leak 100) | `.github/workflows/ci.yml` | nightly (`17 4 * * *`), `workflow_dispatch` |
| `musl` (full musl test suite + C smoke) | `.github/workflows/ci.yml` | nightly (`17 4 * * *`), `workflow_dispatch`, `v*` tags |
| `msrv` (full release tests on Rust 1.83; the CLI crate on 1.85) | `.github/workflows/ci.yml` | nightly (`17 4 * * *`), `workflow_dispatch`, `v*` tags |
| `features` (`--all-features`, `--no-default-features`) | `.github/workflows/ci.yml` | nightly (`17 4 * * *`), `workflow_dispatch`, `v*` tags |
| `semver` (`cargo semver-checks`: the public interface of `dsd-dsp` and `dsd-upsample` against crates.io) | `.github/workflows/ci.yml` | nightly (`17 4 * * *`), `workflow_dispatch`, `v*` tags |
| `deny` (`cargo deny` workspace + `fuzz/`) | `.github/workflows/ci.yml` | nightly (`17 4 * * *`), `workflow_dispatch`, `v*` tags |
| `miri` (5 shards: `capi:1/5`–`capi:5/5`) | `.github/workflows/miri.yml` | nightly (`23 4 * * *`), `workflow_dispatch`, `v*` tags |
| `fuzz` (1800s nightly, 300s tag/dispatch) | `.github/workflows/fuzz.yml` | nightly (`41 4 * * *`), `workflow_dispatch`, `v*` tags |
| `tsan` (ThreadSanitizer on CLI batch workers) | `.github/workflows/sanitizers.yml` | nightly (`17 5 * * *`), `workflow_dispatch`, `v*` tags |
| `codeql` (CodeQL code scanning) | `.github/workflows/codeql.yml` | nightly (`29 5 * * *`), `workflow_dispatch`, `v*` tags, pull requests on GitHub |
| `linux`, `macos`, `macos-sign`, `windows`, `windows-sign`, `tested`, `publish`, `publish-macos`, `macos-issue`, `crates` | `.github/workflows/release.yml` | `v*` tags except `v*-rc*`, `workflow_dispatch` (dry run, macOS only with the input `macos`) |
| `test (macos-15)` (debug + release tests, C smoke) | `.github/workflows/macos.yml` | nightly (`43 5 * * *`), `workflow_dispatch`, `v*` tags except `v*-rc*`; nothing waits for it |
| `linux-aarch64`, `publish-arm`, `arm-issue` | `.github/workflows/release-arm.yml` | `v*` tags except `v*-rc*`, `workflow_dispatch` (dry run) |
| `publish-crates` | `.github/workflows/publish-crates.yml` | `workflow_dispatch` |
| `fuzz-a`, `fuzz-b` (4h/target), `heap-flat` (100 rounds), `soak` (`SOAK_N=1200`), `c-leak` (1000), `bytes-at-exit`, `valgrind`, `hour-run`, `stability`, `quality` (with audioproof), `perf`, `miri` (full), `tsan`, `verdict`, `arm64` (advisory, RC tags only) | `.forgejo/workflows/candidate-gate.yml` | `v*-rcN` tags, `workflow_dispatch` (`arm64`: RC tag refs only, skipped on nightly dispatches of `main`) |
| `nightly-gate`, `arm-watch` | `.forgejo/workflows/nightly-gate.yml` | nightly (`7 5 * * *`), `workflow_dispatch` |
| `perf-baseline` | `.forgejo/workflows/perf-baseline.yml` | push to `feat/perf-*`, `workflow_dispatch` |
| `plan`, `deep` (matrix `DEEP_SHARD=i/N`), `summary`: one long suite (`fuzz`, `miri`, `asan`, `lsan`, `tsan`, `valgrind`, `deny`, `mutants`) over the whole workspace | `.forgejo/workflows/deep-campaign.yml` | `workflow_dispatch`, by hand or while the runners are idle; not a merge or release check |
| `arm64` (`test-arm64`, `musl-arm64`, `userlands-arm64`) | `.forgejo/workflows/arm64.yml` | `workflow_dispatch` |
| `tag`, `release-major`, `try` | `.forgejo/workflows/` | push to `main`/`v*-rc*` + schedule (`tag`), `workflow_dispatch` |

### Release check covering each item moved off PRs

| Moved off PRs (or off `push: main`) | Covered before a release by |
|---|---|
| Release test suite on Linux x86_64 | `candidate-gate.yml` (`stability`, `heap-flat`, `soak`, etc.) on `v*-rcN`, `release.yml` (`linux`) on `v*`, and `.github/workflows/ci.yml` (`test`) nightly |
| macOS and Windows release tests | `release.yml` (`macos`, `windows`) on `v*` tags, and nightly `.github/workflows/macos.yml` and `ci.yml` (`test`, Windows) |
| Linux aarch64 release tests | `candidate-gate.yml` (`arm64`, advisory) on `v*-rcN`, `release-arm.yml` (`linux-aarch64`) on `v*`, and `.github/workflows/ci.yml` (`test`) nightly |
| `heap-flat` (10 rounds nightly, 100 rounds pre-tag) | `candidate-gate.yml` (`heap-flat`) on `v*-rcN`, and `.github/workflows/ci.yml` (`test`) nightly |
| Full soak (`SOAK_N=1200`) | `candidate-gate.yml` (`soak`) on `v*-rcN`; default 64-conversion soak inside `.github/workflows/ci.yml` (`test`) nightly |
| Full musl suite | `.github/workflows/ci.yml` (`musl`) on nightly, `workflow_dispatch`, and `v*` tags |
| Full MSRV tests (Rust 1.83; the CLI crate on 1.85) | `.github/workflows/ci.yml` (`msrv`) on nightly, `workflow_dispatch`, and `v*` tags |
| Feature-flag matrix | `.github/workflows/ci.yml` (`features`) on nightly, `workflow_dispatch`, and `v*` tags |
| `cargo deny` | PR CI (`deny`) and `.github/workflows/ci.yml` (`deny`) on nightly, `workflow_dispatch`, and `v*` tags |
| Full Miri (C interface) | `candidate-gate.yml` (`miri`) on `v*-rcN`, and `.github/workflows/miri.yml` (5 shards) on nightly, `workflow_dispatch`, and `v*` tags |
| Long fuzz | `candidate-gate.yml` (`fuzz-a`, `fuzz-b`, 4h/target) on `v*-rcN`, and `.github/workflows/fuzz.yml` (1800s nightly, 300s tag/dispatch) |
| ThreadSanitizer | `candidate-gate.yml` (`tsan`) on `v*-rcN`, and `.github/workflows/sanitizers.yml` (`tsan`) on nightly, `workflow_dispatch`, and `v*` tags |
| C leak loop (1000 iterations) | `candidate-gate.yml` (`c-leak`) on `v*-rcN`; PR CI (`asan`) runs 100 iterations |

## Before merge

`.forgejo/workflows/ci.yml` runs on every pull request and on every push to `main`. The jobs run at
the same time, so the wall clock is the slowest job, not the sum. A new push to a pull request
cancels the run already in progress. Runs on `main` are set to queue behind each other instead.
On 23 December 2026 three runs on `main` still ended cancelled after a newer merge, and the cause is
not known yet. A cancelled run says nothing about its commit: read the newest finished run on `main`.

The debug tests (`make check`) run in one job, `test`. It builds the tests once, then runs four groups
at the same time as separate processes, because two test programs take most of the time.
`mem_length-1` and `mem_length-2` each run part of the `mem_length` cases, `stability` runs the
stability tests, and `rest` runs every other test. A new test program runs in `rest` without any
change to the split. After the groups, `timing` runs `heap_flat` and `stream_realtime` alone, because
a busy machine can make them fail. Before the build, `tools/test-shard.py` fails when a `mem_length`
case is in no part or in two. One failed group fails the job. A plain `make check` on your own
machine runs the tests one after the other; `CHECK_PARALLEL=1 make check` runs them as CI does.

`fast-ok` runs last on a pull request and gives one result for the whole workflow. It is green only
when every other job succeeded: a failed, cancelled or unexpectedly skipped job makes it red. On a
push to `main` it does not run, so read the result of each job there.

A pull request that only edits Markdown under `docs/` (not `docs/quality/` or `docs/options.md`)
skips the Rust jobs, and `fast-ok` accepts those skips. The documentation job still runs the Python
checks and the release-notes check. A push to `main` always runs the Rust jobs.

Most jobs stop after 10 minutes. `test` stops after 15 minutes, because it runs every test group in
one job. `fuzz-smoke` stops after 15 minutes so a cold build plus four
60-second fuzz targets has headroom (5m10s measured warm). On the PR #359 head, measured durations
were: `changes` 5s, `doc` 20s, `msrv` 20s, `build` 34s, `musl` 39s, `miri-short` 1m6s, `asan`
2m36s, `test` 2m50s, `deny` 3m2s, `fuzz-smoke` 5m10s. The debug tests keep their assertions
(`CARGO_PROFILE_DEV_OPT_LEVEL=2`).

No macOS or Windows VM jobs run pre-merge.

## On GitHub

Only `codeql.yml` in `.github/workflows/` runs on pull requests (those opened on GitHub). Actions
are pinned to a commit, permissions are read-only except where publishing/attesting requires write,
and concurrency groups include `github.event_name` so a push to `main` never cancels a nightly
`schedule` run.

On push to `main`, `.github/workflows/ci.yml` runs only `check` and `lint`. Every commit pushed to
`main` keeps its own run, so a release candidate does not lose its checks when `main` moves on.
`cancel-in-progress` is limited to pull requests, and the concurrency group of any other run ends in
`github.run_id`. The run id matters because GitHub keeps only one waiting run per group: in a shared
group, a run that has not started yet is replaced by a newer one. `codeql.yml` uses the same rule.
`test` (the 4-OS matrix) runs on `schedule` and `workflow_dispatch` only, because `release.yml`
and `release-arm.yml` already run release tests on Linux x86_64, macOS, Windows and Linux aarch64
for every `v*` tag. `musl`, `msrv`, `features`, `deny`, `miri.yml`, `fuzz.yml`, `sanitizers.yml` and
`codeql.yml` run on `schedule` (odd minutes: `17 4`, `23 4`, `41 4`, `17 5`, `29 5`),
`workflow_dispatch`, and `v*` tags.

The full debug test runs on GitHub (`check`, the nightly `test` and `macos.yml`) set
`CARGO_PROFILE_DEV_OPT_LEVEL=2`, as the pull request checks do. Debug assertions and overflow checks
stay on. Without it the debug tests alone take about two hours, which is the limit of the nightly jobs.

There are no feature flags today. The two `features` rows run the library and binary tests, so a
flag added later is tested without running the slow suite twice.

### Miri, one job or five

A full Miri run of the C interface tests was measured at about 70 minutes of execution
(workflow run 22981). Six tests finished in under a second. `queries_from_the_callback` took
8.8 minutes. `no_callback_after_free_in_finish` took 61.6 minutes, and almost all of that was
two conversions. Those two are now four tests, one conversion each.

The five jobs take the sorted test list and deal it round-robin (`capi:1/5` through
`capi:5/5`). Each long conversion lands in its own job, and the 8.8 minute test lands in the
fifth. The slowest job is about 15 minutes of tests, against about 70 minutes as one job.
Each job also compiles once. Those compiles run side by side, so the wall clock is about 15
minutes plus one compile, not five compiles one after another. The shard stops itself after
45 minutes.

`miri-short`, before merge, runs the six quick tests and skips the five long ones.
`.github/scripts/test_miri_partition.py` fails the build if a new test puts two long tests in
the same shard.

The candidate gate still runs the whole Miri suite as one job. Splitting the tests does not
change how much work that job does.

A second successful Miri workflow (run 21969) took 87 minutes including the wait for a
machine. The per-test split of that run was not recorded.

### The deep campaign runs in small units

`deep-campaign.yml` runs one suite as up to 16 shards (8 by default), two at a time. Under Miri every
unit test of the three library crates is a unit of its own with a limit of one hour, so a slow test
cannot hide the others. The suites `miri`, `asan`, `lsan` and `valgrind` build with `--lib`, so the
unit tests of the command-line crate, which has no library, are in none of them. A unit counts only if it finished: `summary` lists each shard's scope, host and
duration, and is red when a shard failed, ran out of time or left no result. Tests marked
`#[ignore]` (studies and timings) are not units and are listed by name.

The signal tests use shorter inputs under Miri (`cfg!(miri)`), because the full lengths would take
hours there. When a unit does not finish, make it smaller in the same way; do not raise the limit.

### Sanitizers

The AddressSanitizer leak loop of 100 iterations took 2 minutes 5 seconds in the measured
`test` job, so it is one job on both tiers and is not split. ThreadSanitizer runs nightly, on
`workflow_dispatch`, and on `v*` tags, one job, and stops itself after 60 minutes. It was not
timed as its own job. The candidate gate still runs the 1000-iteration leak loop and full TSan.

## What a pull request used to cost

Counted from the last 300 workflow runs, out of 2258 stored.

A code pull request started 6 jobs in `ci.yml` (`changes`, `test`, `musl`, `doc`,
`fuzz-build`, `msrv`) and five one-job workflows. When the C interface, the lockfile or the
Miri workflow changed, it also started one Miri job. That is 11 jobs, or 12 with Miri.

Of 58 `ci.yml` runs in that window, 14 succeeded. Their durations, which include time waiting
for a machine, were 15, 15, 16, 24, 25, 39, 42, 45, 57, 74, 95, 104, 112 and 114 minutes.
The median of those successes is about 43 minutes. A run cancelled because a newer push
replaced it is often much shorter, so a median that includes cancellations is not the cost of
a pull request that finished.

One successful code pull request (run 22978) took 95 minutes end to end. The `test` job
itself ran for about 26 minutes: format and clippy a few seconds, debug tests 5.5 minutes,
the release suite apart from the stability tests about 1.5 minutes, the stability tests 12.8
minutes, and the leak loop 2 minutes 5 seconds.

## After this change

A code pull request runs 11 jobs in `.forgejo/workflows/ci.yml` plus the helper checks, finishing in
about 5 minutes wall clock (measured on PR #359). A push to `main` on GitHub starts
only 2 short jobs (`check` and `lint`) instead of the full matrix, Miri shards, fuzz and TSan.
Heavy checks stay on the GitHub nightly schedule (staggered on odd minutes), `workflow_dispatch`,
`v*` tags, and the release-candidate gate.

## Choosing a tier for a new check

Run a check before merge when a failure should stop the pull request and the job finishes within
10 minutes (with path filters and `cancel-in-progress`). Run only cheap Linux checks (`check` and
`lint`) on `push: main` on GitHub. Put cross-OS, coverage, CodeQL, ARM, fuzz, sharded Miri,
ThreadSanitizer, musl, MSRV and feature checks on the GitHub nightly schedule (odd minute),
`workflow_dispatch`, and `v*` tags (avoiding duplicating what `release.yml` and `release-arm.yml`
already test on tags). Keep performance timing and release-candidate gates in
`.forgejo/workflows/`. When a long job is a set of independent tests, split it so each piece is
about 15 minutes.
