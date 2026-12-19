[dsd-upsample-rs](../README.md) › [Documentation](README.md) › Lab CI

# CI on the lab's own runners

The lab's Forgejo server runs the checks of [the release test plan](release-test-plan.md) that
need no person. The GitHub workflows stay as they are: `.forgejo/workflows/` takes precedence on
Forgejo, `.github/workflows/` is what GitHub runs (macOS, Windows, release).

| Workflow | Trigger | What it runs |
|---|---|---|
| `ci.yml` | every push and pull request | The Linux x86-64 change checks of `tools/local-ci.sh` and of GitHub's `ci.yml`: format, lints, tests, heap-flat, C smoke test, C leak loop (100), musl, docs, fuzz build, MSRV |
| `miri.yml` | pull requests that change `crates/dsd-upsample-capi`, `Cargo.lock` or the file itself; nightly on `main`; by hand | Miri over the C interface's unit tests (all the unsafe code; the core crate forbids it) |
| `candidate-gate.yml` | a tag `vX.Y.Z-rcN`, or by hand (workflow dispatch with a ref) | the candidate gate: one job per item below (the ARM release check on judy is the job `arm64`), then `candidate-gate / verdict` |
| `arm64.yml` | by hand only (no pull request trigger, no nightly schedule); the ARM release check is the job `arm64` of `candidate-gate.yml` | the aarch64 Linux legs on label `lab-arm64`; skipped with a notice while no runner has the label ([ARM test plan](arm64-test-plan.md)) |

Candidate gate jobs, each at the plan's own size: `fuzz` (item 1: `stream`, `convert` and `cli_args`,
four hours each, in parallel), `heap-flat` (100 rounds, three positive controls), `soak`
(`SOAK_N=1200`), `c-leak` (`tools/c-leak.sh 1000` with a leaking control), `bytes-at-exit` (1, 10
and 130 conversions under a counting allocator, with a leaking control), `valgrind` (memcheck of
the 130-conversion run, with a leaking control), `hour-run` (item 2, batch rounds for an hour),
`tsan` (ThreadSanitizer over the CLI batch workers and the SIGINT cancel path, with a racing control),
`stability` (item 8), `quality` (item 7, dsd-measure 0.1.2 as the suite pins it, previous release
against the candidate), `perf` (the candidate against the previous release on a quiet host) and
`verdict`. The scripts are in `tools/gate/`.

## Documentation-only pull requests

A `changes` job in the pull request workflow lists the files of the pull request. When every file is a
Markdown file under `docs/` (not `docs/quality/` or `docs/options.md`, which tests and gate scripts read),
`test`, `musl` and `msrv` are skipped. Any other change, a push to main, or a listing that fails runs all jobs.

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
NumPy and SciPy. Per-change jobs use that same image on `lab-container` (`test`, `musl`, `msrv`, `doc`
and `fuzz-build` in `ci.yml`, and `miri` in `miri.yml`), so a pull request or a push to the default
branch does not take a `lab-gate` slot. `lab-gate` runs the candidate gate, and the hand-started `try`
workflow. `lab-perf` has one slot: performance jobs never overlap.

`lab-bigmem` (one slot, container limit 38 GiB) runs `quality-dsd256` and `quality-low`: one PCM to DSD256 conversion peaks at
33 to 36 GiB, above the 24 GB cap of `lab-gate`. The `quality` merge job stays on `lab-gate`.

A second recipe, `.forgejo/gpu.Containerfile`, builds `ci-gpu` on top of the gate image (named by the `BASE`
build argument, default `<lab-registry>/lab/ci-gate@sha256:7091f8af73ead6a8cdfb3ae96f736603cead9462c10870eee2942d1e3dd5eb81`): `ci-gate` plus `mesa-vulkan-drivers`, `vulkan-loader` and
`vulkan-tools`, `libXext` and `libX11` (the last two for NVIDIA's Vulkan driver; Vulkan for AMD and Intel, and the lavapipe software device). `gate.Containerfile` stays a single
stage, so a plain build of it gives the gate image. Until the GPU lanes exist and map to `ci-gpu`, GPU code runs its
CPU fallback in the normal lanes. NVIDIA's Vulkan driver comes from the host through the container toolkit.
