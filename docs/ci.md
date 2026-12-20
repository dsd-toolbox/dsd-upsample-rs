[dsd-upsample-rs](../README.md) › [Documentation](README.md) › CI

# Where each check runs

A pull request is checked on the lab's CI (`.forgejo/workflows/`). After a merge to the default
branch, GitHub Actions runs the full checks, and runs them again on a nightly schedule. That
result is the `github-checks` commit status, which has to be green before a release tag. A
pull-request commit is not pushed to GitHub.

The candidate gate, performance timing and the GPU checks stay as they are.

## Before merge

`.forgejo/workflows/ci.yml` runs on every push and pull request. The jobs run at the same time,
so the wall clock is the slowest job, not the sum. A new push to the same branch cancels the
run already in progress.

A pull request that only edits Markdown under `docs/` (not `docs/quality/` or `docs/options.md`)
skips the Rust jobs. The documentation job still runs the Python checks and the release-notes check.

| Job | What |
|---|---|
| `test` | `make check`: format, clippy, debug tests, Python unit tests |
| `build` | release build, then the C smoke test |
| `doc` | licence files in the crate packages, `cargo doc`, Python checks, release notes |
| `miri-short` | Miri on the C interface tests that finish in under a second |
| `fuzz-smoke` | each fuzz target for 60 seconds |
| `msrv` | `cargo check` of every target on Rust 1.83 (the CLI crate on 1.85) |
| `musl` | the dynamic musl library link check (the test suite is skipped) |
| `asan` | the C leak loop, 100 iterations, under AddressSanitizer |
| `deny` | `cargo deny` for this workspace and for `fuzz/` |

Each of those jobs stops itself after 20 minutes. The one that should take the longest is
`test`: about 6 minutes when the build is warm, and longer on a cold build. The debug tests
keep their assertions (`CARGO_PROFILE_DEV_OPT_LEVEL=2`). The release tests, which spend most
of their time in the stability tests, wait until after merge.

## After merge, on GitHub

`.github/workflows/` runs on a push to the default branch, on a nightly schedule, and by hand.
It does not run on pull requests. Actions are pinned to a commit, and each job stops itself
well under six hours.

| Workflow | What |
|---|---|
| `ci.yml` | format, clippy, debug and release tests, heap-flat, the C smoke test and the 100-iteration leak loop, on Linux x86_64, Linux aarch64, macOS and Windows; the full musl suite; docs; Rust 1.83 (1.85 for the CLI crate) runs the full release tests; `cargo deny`; zizmor on these workflows |
| `ci.yml` (`features`) | library and binary tests once with `--all-features` and once with `--no-default-features` |
| `miri.yml` | full Miri of the C interface tests, five jobs at once |
| `fuzz.yml` | every fuzz target, 300 seconds on a push, 1800 seconds on the nightly schedule |
| `sanitizers.yml` | ThreadSanitizer on the CLI batch workers (`tools/gate/tsan.sh`) |

There are no feature flags today. The two feature rows run the same library and binary tests,
so a flag added later is tested on the default branch without running the slow suite twice.
The full test suite, including the stability tests, still runs once on each operating system
and once on Rust 1.83 (the CLI crate on 1.85).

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

### Sanitizers

The AddressSanitizer leak loop of 100 iterations took 2 minutes 5 seconds in the measured
`test` job, so it is one job on both tiers and is not split. ThreadSanitizer is post-merge
only, one job, and stops itself after 60 minutes. It was not timed as its own job. The
candidate gate still runs the 1000-iteration leak loop.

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

A code pull request starts 10 jobs in `ci.yml` plus the same five one-job workflows: 15 jobs,
all of them short. The 26 minute test job and the 70 minute Miri job are no longer on the
pull request. The expected run of the longest job is about 6 to 9 minutes, until this
change's own runs measure it. Machines should also free up sooner, because a job no longer
sits for an hour. Those new figures are estimates until the runs land. The `deny` job is the
licence and advisory check that already runs on the default branch; a docs-only pull request
skips it with the other Rust jobs.

## Choosing a tier for a new check

Run a check before merge when a failure should stop the pull request and the job finishes in
a few minutes. Run the full form after merge: a longer input, every test, another operating
system, or a long sanitizer. Pull-request commits are not pushed to GitHub for that. The
candidate gate, performance timing and the GPU checks stay on the lab. When a long job is a
set of independent tests, split it so each piece is about 15 minutes.
