[dsd-upsample-rs](../README.md) › [Documentation](README.md) › Lab CI

# CI on the lab's own runners

The lab's Forgejo server runs the short checks on every pull request. On a push to main it runs only `doc`. On push to the
default branch, GitHub runs only two short jobs (`check` and `lint`); the full portable suite
runs on GitHub's nightly schedule, by hand, and (except the duplicated 4-OS matrix) on `v*` tags.
Which check runs where, and why, is [CI](ci.md). `.forgejo/workflows/` is what runs here.
`.github/workflows/` is what GitHub runs.

| Workflow | Trigger | What it runs |
|---|---|---|
| `ci.yml` | every pull request; a push to main runs only `doc` | Short Linux x86-64 checks: format, lints, debug tests, a release build and the C smoke test, docs, a short Miri subset, 60 seconds of fuzz, a Rust 1.83 compile check (1.85 for the CLI crate), the musl library link, a 100-iteration AddressSanitizer loop, and `cargo deny`. See [CI](ci.md). |
| `candidate-gate.yml` | a tag `vX.Y.Z-rcN`, or by hand (workflow dispatch with a ref) | the candidate gate: one job per item below, then `candidate-gate / verdict`; the advisory ARM release check on judy (`arm64`) runs on release candidates only (never on nightly dispatches of `main`). With input `dry=true` (`forge dispatch REPO candidate-gate.yml BRANCH --input dry=true`) only the light job `dry` runs and no status is posted: this is the dry run expected of a pull request that changes the gate. No workflow runs the check `gate-dry-run` (`.forgejo/pipeline/gate_dry_run.py`) on pull requests yet, so the dry run is a convention the author and the Reviewer follow by hand, not a required check |
| `arm64.yml` | by hand only (no pull request trigger, no nightly schedule); the ARM release check is the job `arm64` of `candidate-gate.yml` | the aarch64 Linux legs on label `lab-arm64`; skipped with a notice while no runner has the label ([ARM test plan](arm64-test-plan.md)) |

Candidate gate jobs, each at the plan's own size: `fuzz` (item 1: `stream` and `convert`,
four hours each, in parallel), `heap-flat` (100 rounds, three positive controls), `soak`
(`SOAK_N=1200`), `c-leak` (`tools/c-leak.sh 1000` with a leaking control), `bytes-at-exit` (1, 10
and 130 conversions under a counting allocator, with a leaking control), `valgrind` (memcheck of
the 130-conversion set, run as three shards, each its own valgrind process of 43 or 44
conversions; the leaking control runs in shard 1), `hour-run` (item 2, batch rounds for an hour),
`tsan` (ThreadSanitizer over the CLI batch workers and the SIGINT cancel path, with a racing control),
`stability` (item 8), `quality` (item 7, dsd-measure 0.1.4 as the suite pins it, previous release
against the candidate), `perf` (the candidate against the previous release on a quiet host; it also warns when a case is
more than 3 % slower than the fastest earlier release, named in `tools/gate/fastest-release.txt`) and
`verdict`. The scripts are in `tools/gate/`.

`perf` builds both releases first, then asks the perf host for quiet with the host's shared script
(`perf-drain.sh wait`, at most 3 hours) and measures only when that succeeds; afterwards
`perf-drain.sh done` gives the host its other runners back. When the host works on request (it then has the
directory `/perf-drain-request`), both calls get `PERF_REQUEST_DIR` and the same `PERF_REQUEST_ID` (run id and
job name). `tools/gate/test-perf-drain-wait.sh` tests these steps.

## Documentation-only pull requests

A `changes` job in the pull request workflow lists the files of the pull request. When every file is a
Markdown file under `docs/` (not `docs/quality/` or `docs/options.md`, which tests and gate scripts read),
the Rust jobs are skipped. The `doc` job still runs its Python checks and the release-notes check.
Any other change, or a listing that fails, runs all jobs. A push to main runs only `doc`: the `changes` job is skipped on push and the other jobs require a pull request.

## Not run by the workflow

Item 3 (real music: the library is not on the runners), item 4 for macOS and Windows (virtual
machines), item 5 (the documentation walk-through), item 6 (independent review), the 8-file
heap-flat run and the music-set hour (the hour runs on a generated set instead). They stay manual.

## The rule for the final tag

The tag-by-rule workflow (`tag.yml`, `.forgejo/pipeline/pipeline.py`) creates the candidate tag,
waits for `candidate-gate / verdict` on exactly the tip and only then creates the final tag.
`tools/gate/check-candidate-gate.py` is the same rule as a step for other workflows (as the step `.forgejo/actions/check-candidate-gate`) succeeds
only if the commit to be tagged `vX.Y.Z` has a successful commit status `candidate-gate / verdict`,
or is a descendant of a candidate commit that has one and differs from it only by the edits the
plan allows after the last candidate (version lines, `CHANGELOG.md`, `CITATION.cff`, `docs/**`).
The step runs the checker from the default branch (a sparse checkout with the job token, in a separate folder), not from the commit it
judges, and takes the commit through `env:`. No workflow calls the step yet: `tag.yml` and `pipeline.py`
read the status themselves.

## Runner labels and image

`lab-gate` and `lab-perf` run the image built from `.forgejo/gate.Containerfile`: rustup with the
pinned toolchains, `cargo-fuzz`, clang with the AddressSanitizer runtime, valgrind, musl, Python with
NumPy and SciPy. Per-change jobs use that same image on `lab-container` (`test`, `build`, `doc`,
`miri-short`, `fuzz-smoke`, `msrv`, `musl`, `asan` and `deny` in `ci.yml`), so a pull request or a push to the default
branch does not take a `lab-gate` slot. `lab-gate` runs the candidate gate, and the hand-started `try`
workflow. `lab-perf` has one slot: performance jobs never overlap.

`lab-bigmem` (one slot, container limit 38 GiB) runs `quality-dsd256` and `quality-low`: with dsd-measure 0.1.2 one
PCM to DSD256 conversion needed 33 to 36 GiB, above the 24 GB cap of `lab-gate`. With 0.1.4 it stays under
5 GiB, so both jobs can go back to `lab-gate`; gates of tags older than that pin still need the large runner. The `quality` merge job stays on `lab-gate`.

`lab-long` runs the jobs of `deep-campaign.yml`, except the fuzzing itself. Its runners serve no pull
request jobs, so a suite of several hours holds no slot that a check waits for. They give way to other
work, so a job that runs for a set time would do less on a busy host and still pass. The `deep` job of the
suite `fuzz` therefore runs on `lab-soak` (1 CPU, 8 GB); its `plan` and `summary` stay on `lab-long`.

A second recipe, `.forgejo/gpu.Containerfile`, builds `ci-gpu` on top of the gate image (named by the `BASE`
build argument, default `<lab-registry>/lab/ci-gate@sha256:2dec6c217647a76b6f7135c9096cd537c5c9fc017dd8c69597c60e341b09232d`): `ci-gate` plus `mesa-vulkan-drivers`, `vulkan-loader` and
`vulkan-tools`, `libXext` and `libX11` (the last two for NVIDIA's Vulkan driver; Vulkan for AMD and Intel, and the lavapipe software device). `gate.Containerfile` stays a single
stage, so a plain build of it gives the gate image. Until the GPU lanes exist and map to `ci-gpu`, GPU code runs its
CPU fallback in the normal lanes. NVIDIA's Vulkan driver comes from the host through the container toolkit.
