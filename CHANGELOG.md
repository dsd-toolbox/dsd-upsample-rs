# Changelog

All notable changes to this project are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## Unreleased

### Changed
- **The command's default for `--rate 64` is now the modulator `crfb-dsd64-h144`**, so DSD64 files made without
  `--order`, `--limit` or `--modulator` have other bytes than before. Against the old default, order 6, from 44.1 and
  48 kHz (audioproof, full profile): SINAD of a 1 kHz tone about 125.7 instead of 109 dB, dynamic range (A-weighted) about
  128.5 instead of 111.5 dB, noise floor (A-weighted) about −141.7 instead of −117.2 dBFS, noise from 20 to 50 kHz about 12 dB lower.
  The noise above 100 kHz is about 2.7 dB higher (as high as that of SoX-DSD's `sdm-8`), and the conversion takes about
  3 to 13 % more time. `--order 6` gives the bytes of the old default. An `--order` or `--limit` on the command
  line or in a preset keeps `crfb`, as before. The defaults
  of the library and of the C interface do not change (order 6).
- **The command's default for `--rate 128` is now the modulator `crfb-dsd128-h144`** with the soft input bound, so DSD128 files
  made without `--order`, `--limit` or `--modulator` have other bytes than before. Against the old default, order 6, from
  44.1 and 48 kHz (audioproof, full profile): SINAD of a 1 kHz tone about 166.4 instead of 147.7 dB, dynamic range (A-weighted)
  about 167.5 instead of 149.3 dB, noise floor (A-weighted) about −173.2 instead of −165.3 dBFS. From DSD64 input the source
  sets the figures (SINAD +0.9 dB). Noise from 20 to 100 kHz is lower too. With a tone there is up to 1.2 dB more from 100 kHz
  to 1 MHz, and the conversion takes about 6 to 8 % more time. On 43 passages of music the error in the audible band is 0.6 to
  28.1 dB lower. `--order 6` gives the bytes of the old default. An `--order` or `--limit` keeps `crfb`. The defaults of the
  library and of the C interface stay at order 6.
- **The command's default for `--rate 256` is now the modulator `crfb-dsd256-h140`** with the soft input bound, so DSD256 files
  made without `--order`, `--limit` or `--modulator` have other bytes than before. The gain is above the audio band: about 23 dB less
  noise from 22 to 96 kHz with a tone, and a dynamic range to 100 kHz of 97.9 instead of 76.3 dB (audioproof with a 220 dB decoder). In the
  audio band both are far below any source file. With a tone there is up to 1.8 dB more noise from 100 kHz to 1 MHz, and the
  conversion takes about 11 % more time. On 11 passages of music the error in the audible band is up to 7.2 dB lower on the quiet
  ones and the same within 0.1 dB on the loud ones; on 27 more it is at most 0.2 dB higher. `--order 6` gives the bytes of the old default. An `--order` or `--limit` keeps
  `crfb`. The defaults of the library and of the C interface stay at order 6.
- `crfb-dsd64-h144` without `--bound` now uses `soft` from input above 48 kHz, where `clip` can overload it on input over
  full scale. From 44.1 and 48 kHz input it stays `clip`.

### Added
- DSD256 modulator `crfb-dsd256-h140` (`ModulatorKind::CrfbDsd256H140`, `DSDUP_MODULATOR_CRFB_DSD256_H140`): CRFB order 8,
  zeros over 0 to 20 kHz and one pair at 90 kHz, H_inf 1.40, from a committed table. Refused outside DSD256. With `clip`, input over
  full scale can overload it.
- Optional DSD64 modulator `crfb-dsd64-o8` (`ModulatorKind::CrfbDsd64O8`, `DSDUP_MODULATOR_CRFB_DSD64_O8`) for less noise
  in the audio band: CRFB order 8, zeros over 0 to 20 kHz, H_inf 1.42, from a committed table. Against the default
  `crfb-dsd64-h144`: dynamic range to 20 kHz 137.5 instead of 132.1 dB, THD+N of a 1 kHz tone −131.4 instead of −125.6 dB, and
  7 to 10 dB more noise from 20 to 50 kHz with a tone or in silence. The command uses the soft bound with it. Refused outside DSD64. No default changes.
- Modulator `search4-n9` for DSD64 and DSD128 (`ModulatorKind::Search4N9`, `DSDUP_MODULATOR_SEARCH4_N9`), an option for the lowest noise: a
  noise filter of order 9 made for a search that keeps the 4 cheapest paths. Against the default `crfb-dsd64-h144` (audioproof,
  44.1 kHz) at DSD64: THD+N of a 1 kHz tone about −133.7 instead of −125.6 dB, dynamic range about 134.6 instead of 132.1 dB. With a tone it has
  about 10 dB less noise from 20 to 50 kHz and 13 dB less from 50 to 100 kHz, and up to 1.4 dB more above.
  At DSD128, against `crfb-dsd128-h144`: 16 to 18 dB less noise from 50 to 100 kHz with a tone, 8 to 10 dB less from 20 to 50 kHz, up to 2.2 dB more from
  100 kHz to 1 MHz, THD+N about −177.6 instead of −170.8 dB. A conversion takes 2.1 to 2.5 times as long. The command uses the soft input bound with it. Refused at other rates. No default changes.
- DSD128 modulator `crfb-dsd128-h144` (`ModulatorKind::CrfbDsd128H144`, `DSDUP_MODULATOR_CRFB_DSD128_H144`): CRFB order 7,
  zeros over 0 to 20 kHz, H_inf 1.44, from a committed table. Refused outside DSD128. With `clip`, input over full scale
  can overload it.
- Optional DSD64 modulator registry entry `crfb-dsd64-h144` (`ModulatorKind::CrfbDsd64H144`,
  `DSDUP_MODULATOR_CRFB_DSD64_H144`): CRFB order 7 with audio-band Legendre zeros (0–20 kHz) and
  H_inf 1.44, backed by a precomputed bit-exact IEEE-754 `f64` table (no runtime `libm`).
  Refused outside DSD64; accepts `--bound` (`Options::input_bound`), and requires the soft bound to avoid clipped states
  and resets on over-full-scale wideband input at 176.4–384 kHz (the C interface has no input
  bound setting yet and always uses `clip`).
- Selectable input bound before the CRFB loop (`dsd_dsp::modulator::InputBound`,
  `Options::input_bound`, CLI `--bound clip|hard|soft`). The default stays `clip` (hard clip to
  `±limit`, unchanged). `hard` holds the ceiling below `limit` (`0.80 * limit`) for 1 ms after an
  excursion; `soft` is a per-channel gain-reduction limiter holding peaks at `0.80 * limit` for
  1 ms with a 10 ms exponential release time constant (reaching exact `1.0` after about 207 ms;
  during release legal input within `±limit` is never re-armed or counted as limited). A channel
  that stays within `±limit` produces byte-identical output under every mode; after an excursion,
  in-range samples are also reduced during hold and release.

### Fixed
- With `no_overwrite`, a file system without hard links now uses a no-replace rename where the
  platform supports it (`renameat2` with `RENAME_NOREPLACE` on Linux, `renameatx_np` with
  `RENAME_EXCL` on macOS, `MoveFileExW` without replace on Windows, through `tempfile`).
  Where none of those is available, the empty claim file's identity is checked right before the
  rename and the rename is refused if it changed or was replaced; a tiny window remains.

## 0.4.2 - 2026-12-25

**The command line no longer replaces an existing output file unless you ask with `--overwrite`.** This changes the
default for a script that writes over its own results on purpose: add `--overwrite` there. Everything else, the
converted bytes, the Rust interface and the C interface, is as in 0.4.1.

### Fixed
- **A file could be lost.** `dsd-upsample --rate 256 *.dsf` in a folder with exactly two files takes the second file
  as OUT and replaced it with the converted first one, exit status 0. This is so in every release from 0.1.0 to
  0.4.1. An OUT that exists is now refused with exit status 2 before anything is opened for writing; the message names
  the likely cause (a wildcard matched several files) and the right command (`--out-dir`).
- The same for `--out-dir`: every output of the command line is checked first, and one that exists refuses the whole
  command; before, such a file counted as failed (with `--no-overwrite`) or was replaced. And for `gen`,
  also for a file that appears while it writes.
- The error for a file that appears during a conversion names the output.
- The input file, a `--room` file and a `--preset` file are never replaced, not even with `--overwrite` (the same
  file by path, hard link or symlink). A dangling symlink as OUT counts as existing.
- A wildcard that the shell did not expand (Windows `cmd`) is named in the error for the missing input.

### Added
- `--overwrite`. `--no-overwrite` stays accepted and means the default; both together are a usage error.

### Documentation
- The library and the C interface keep replacing an existing output unless `no_overwrite` is set; this is now said in
  their documentation, with the advice to set it for output names that come from a user or a wildcard. No change of
  the interface.

### Tests
- `crates/dsd-upsample-cli/tests/overwrite.rs`: real small files, every original byte for byte intact after each
  refusal; the wildcard case, `--`, three files, hard link, symlink, dangling symlink, preset and room file,
  `--out-dir`, `gen`, and a file that appears while `gen` runs.

## 0.4.1 - 2026-12-24

Better error messages, and releases that no longer wait for a macOS machine. The Rust and C interfaces are those of
0.4.0, and files converted with the same settings are byte-identical.

### Fixed
- `--help`, `--version` and the lists ended with a panic (exit status 101) when the reader of a pipe had closed it.
  That is a success now; a full disk is an I/O error (exit status 1).
- An I/O error in single-file mode names the file, as in batch mode, and an output that cannot be created or put in
  place is named too.
- Control characters in a file name are escaped in every error message, not only where the name stands first.
- A mistake on the command line prints the error and one line that points to `--help`, not the whole help text.

### Documentation
- C interface: a build from source needs a link for the library's soname; the page gives the command.
- `gen`: the defaults of its options, and `--fs` is shown as optional. The help text says the same.
- Release test plan: what no release job tests.

### Tests and tools
- The soak test counts the memory that is allocated and not freed, and reads resident memory after freed memory is
  given back. It must find leaks put in on purpose, in every run. It was red once for 0.4.0 on a machine that gives
  every program large memory pages, with nothing leaked.
- A release candidate tag starts no release. The release page gets a block with the tests that ran.
- A release is published without waiting for the macOS files. They are built, tested, signed and notarised as
  before and are added to the release when they are ready; until then its notes say so.

## 0.4.0 - 2026-12-24

The move to dsd2pcm 0.3. The Rust interface changes in ways that break callers; the command line and the C
interface do not, and the converted bytes do not change: the 84 baseline conversions of 0.2.0 give the same hashes.

### Changed

- **Breaking (Rust): dsd2pcm 0.3.** `io::{DsdRead, DsdWrite, PcmRead, Input}` are now those of dsd2pcm,
  re-exported, and no longer this crate's own copies. `open_input` stays this crate's own: it refuses a
  truncated WAV file, which dsd2pcm takes as a shorter one. A source or sink of your own returns
  `dsd2pcm::Result`; build its errors with `dsd2pcm::Error::format`, `unsupported` or `invalid`. A `match` on
  `Input` needs a wildcard arm. `dsd_upsample::Error` stays, and converts from dsd2pcm's error.
- **Breaking (Rust): progress and cancellation.** `convert_with`, `convert_file_with` and `convert_file_to` take
  `progress: &mut impl prodash::Progress` and `cancel: &AtomicBool` instead of an optional callback, and the
  type `Progress` is gone. The progress gets the output samples per channel as its maximum and the samples
  written after every chunk or block. When the flag is set, the conversion stops at the next one with
  `Error::Cancelled`. `dsd2pcm::progress::FnProgress` wraps a function; for neither, pass
  `&mut prodash::progress::Discard` and `&AtomicBool::new(false)`. `prodash` is re-exported as
  `dsd2pcm::prodash`.
- **Breaking (Rust): `id3` is removed.** Use `dsd2pcm::id3::write_v24_utf8`, which writes the same bytes.
- The temporary output file is now hidden and named `.dsd-upsample-XXXXXX.part` (it was `NAME.partN.EXT`). As
  before, it is next to the output and is removed after an error, a cancel or a panic; a killed process can
  leave it behind.

### Fixed
- PCM output larger than 4 GiB is written as RF64. Before, the conversion failed when it reached 4 GiB, after all the
  time had been spent. Smaller files keep their bytes.

### Corrected
- **Not every order meets every limit at DSD512, as the notes of 0.3.0 said.** Order 5 misses one: its dynamic range
  up to 100 kHz is 109.0 dB at the default gain, and the limit is 114 dB (114.7 dB with `--gain 0`). Order 6 (the default), 7 and 8 meet all of them at both rates.
  The earlier check read noise and dynamic range at the level of the output, which the converter lowers by 12 dB at its
  defaults, and so 12 dB too kindly. The page, the README and the help say so now, and the release check judges every
  figure at the level of the input. The converted files are the same.

### Tests and tools
- Quality is measured with audioproof, the new name of dsd-measure, at a pinned commit. Its check for DSD512 and DSD1024 also judges
  the level, and measures order 6 from a DSD64 source again.
- The command line's batch mode, preset files and room files have tests of their own (#590).
- The release workflow publishes the crates itself. For 0.3.0 and 0.3.1 GitHub skipped that job, and they were
  published by hand.

## 0.3.1 - 2026-12-24

Fixes and older Linux systems. Files converted with the settings of 0.3.0 are byte-identical to those of 0.3.0.

### Changed
- The Linux release archives run on systems with glibc 2.17 or later (RHEL 7 and 8, older NAS
  systems); those of 0.3.0 need glibc 2.34 (#573).
- C interface: a misaligned pointer to PCM samples, filter taps or a `channels` array is refused with
  `DSDUP_ERR_INVALID_ARGUMENT`; reading it was undefined behaviour. The header states the rule (#573).
- `dsd-dsp`: the documentation names the public parts that are not stable yet (#573).

### Fixed
- A long room filter with a late peak on DSD256 input (131072 taps at 352.8 kHz, the peak at the end)
  ended with "input ended before its declared length" although the input was complete. The same
  limit is gone from `Stream::finish` and `Stream::finish_exact` (#573).
- `gen` with a channel count or rate it refuses no longer empties an existing file: the tone goes to
  a temporary file, which replaces the old one when it is complete (#573).

### Tests and tools
- The release comparison and the DSD512/DSD1024 check refuse a converted file whose rate, channels or length
  are not the ones asked for. dsd-measure takes the rate as it is told and would have measured a DSD512 file as
  DSD1024. All 110 files of that check, made with the 0.3.0 candidate, are right.

## 0.3.0 - 2026-12-24

Room correction, a choice of modulators, a real-time interface for players, and the DSP core as a crate of
its own. Files converted with the settings of 0.2.0 are byte-identical to those of 0.2.0; a test
compares 84 conversions. The Rust interface changes in ways that break callers (see "Changed").

### Added
- DSD512 and DSD1024 are measured: every order of the default modulator meets all limits of dsd-measure's
  check for these rates ([figures](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.3.0/docs/quality/dsd512-1024.md)). `tools/quality/modcheck.py` repeats the
  check for a release candidate, with a control that must fail (#71).
- Room correction: `--room FILE` (repeatable; Rust `Options::room`, C `dsdup_room`) applies a
  user's impulse response (REW, Acourate, rePhase) before the modulator, at the filter's own rate
  (44.1, 88.2, 176.4 or 352.8 kHz), with its delay removed. The convolution is the library's own and
  gives the same bytes on every platform. The user guide says how to export a filter from REW (#201).
- `--modulator crfb|second-order` and `Options::modulator` (`ModulatorKind`) select the modulator.
  `crfb` stays the default. `second-order` is a simple modulator with two integrators (noise transfer
  function (1 − z⁻¹)², Candy 1985) that ignores the order option; it has far more noise in the audio band.
- `--list-filters` and `--list-modulators` (C: `dsdup_registry_count`, `dsdup_registry_entry`) list the
  filters and modulators with a description, the source of the design and where its figures are. How to
  add one: `docs/design.md`.
- `Stream` for live playback: `push_pcm_into` and `push_dsd_into` borrow the input and append to
  vectors the caller owns, with no allocation once warmed up. `Stream::new_channel` builds channel `c` of
  `n`, so one mono stream per thread gives the bytes of one multi-channel stream, dither and room
  correction included. `Stream::reset` drops what it holds, for a seek. `last_push_time` and `worst_push_time`
  report how long a push took.
- The crate `dsd-dsp`: filter tables, polyphase FIR, decimator, resampler, filter presets,
  sigma-delta modulators, dither and the FFT convolution, moved out of `dsd-upsample` for other
  programs to use. `dsd_upsample::{modulator, preset, registry}` re-export it, so those paths are
  unchanged. [What is in it](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.3.0/docs/dsd-dsp-for-consumers.md), its version policy and its real-time rule.
- C interface: `dsdup_settings.modulator` selects a modulator by registry index (the field was
  `reserved`, so 0 is unchanged), and `dsdup_settings.modulator_name` (32 bytes, appended) by name. The struct grows
  from 56 to 88 bytes; older structs are still read. Example:
  `crates/dsd-upsample-capi/examples/modulators.c`.

### Changed
- **Breaking (Rust):** the crate moves from dsd2pcm 0.1.2 to dsd2pcm 0.2 and has its own `Error`,
  `Result`, `Input`, `open_input` and stream traits `DsdRead`, `DsdWrite` and `PcmRead` (at the crate
  root and in `dsd_upsample::io` and `dsd_upsample::error`; the error variants and messages are
  the same). To migrate: take these names from `dsd_upsample` instead of `dsd_upsample::dsd2pcm`, and build
  `DsdInfo` and `PcmInfo` with `new`. Code that passes dsd2pcm's readers and writers to `convert` and
  `convert_with` is unchanged.
- **Breaking (Rust):** `Options`, `Report`, `FileOutput`, `modulator::Counters`, `Gap` and the enums
  `Output`, `Container`, `InputFormat`, `FilterPreset` and `GapReason` are `#[non_exhaustive]`, so a later
  field or variant no longer breaks callers. Build `Options` and `FileOutput` with `new` or `default` and
  set fields; build a `Gap` with `Gap::new`; keep a wildcard arm in a match. `modulator::Modulator`
  and `testsignal` are hidden from the documentation and not covered by semantic versioning. The `dsd2pcm`
  types in the interface (`Output::Pcm`, `Options::cutoff`) follow `dsd2pcm`'s versions.
- Command line: the arguments are read with clap. Every option, short flag and exit status is the same,
  and `--opt=value` is accepted too. Building the command line needs Rust 1.85 (the libraries: 1.83).
- Command line: SIGINT and SIGTERM (and SIGHUP on Unix) cancel cleanly; a second signal quits with
  status 130. The line "stopping" is no longer printed.
- Command line: in the `--json` lines, U+2028 and U+2029 in a path or message are written as they are
  instead of as `\u2028` and `\u2029`. Both are valid JSON.

### Fixed
- A WAV file that ends before the length its header declares is refused, like DSF, DFF and FLAC files.
  Before, it was converted without a word up to where it ended. `--salvage` converts what is there and says
  what is missing. A streamed WAV without a length (size 0, 0xFFFFFFFF or the one SoX writes) is still accepted.
- `Stream`: an error from the `emit` callback makes every later call fail. Before, the output of that
  call was lost and the stream went on, with a gap and a wrong length. In the C interface, a callback
  that returns non-zero makes the stream unusable after `DSDUP_ERR_CANCELLED` (free it).

### Tests and tools
- The release comparison and the DSD512/DSD1024 check use the Rust version of dsd-measure, at the commit
  `suites/upconverter.toml` names. The comparison says whether two builds write the same bytes; it gives no null
  depth any more.
- A registered filter or modulator is measured before it can ship: stability, flatness and in-band
  noise (`tests/registry_gate.rs`).
- Peak memory does not grow with track length (`mem_length`): 44.1 to 192 kHz and DSD64 in, stereo and
  5.1, DSD128 to DSD1024 out.
- Every function of the C interface is called from a test, and a test keeps it so. `dsdup_room_free`
  catches a panic like every other function.
- Fuzzing covers DSD1024, both modulators, room filters, salvage and the C interface, and checks that the
  output does not depend on how the input is split into pushes.

## 0.2.0 - 2026-12-13

DSD512 and DSD1024 output, filter presets and saved settings, salvage mode for damaged input and several
channel-layout fixes. Output at DSD64, DSD128 and DSD256 is unchanged.

**DSD512 and DSD1024 are not yet quality-checked: the dsd-measure validation (#71) follows in 0.2.1.**
The rates work and have golden hashes and a stability gate, but no measured figures are published for them.

### Added
- Filter presets: `--filter linear|minimum|apodizing|long` (Rust `Options::filter` with
  `FilterPreset`, C `dsdup_settings.filter`) chooses the audio-band filter. `linear`, the default,
  is the filter of every earlier release, and the default output is byte-identical to it. The other
  three are fixed tables from `tools/gen_filters.py`, with golden hashes (`tests/presets.rs`). They
  act on the first x2 stage of 44.1-family PCM input and on the DSD decimator; see the user guide.
- Saved settings: `--preset FILE|NAME` reads rate, filter, order, gain and limit from a small text
  file or a built-in preset (`compact`, `reference`, `minimum-phase`, `apodizing`, `long-sinc`);
  `--rate` is then optional, and command-line options override the file.
- C API: `dsdup_settings` grows to 56 bytes (`filter` and a reserved field at the end). A caller
  built against the 48-byte struct of the first release still works: the library reads and writes
  only the size the caller gives, and the new fields read as their defaults.
- DSD512 and DSD1024: the clipped-state reset is a time rule (#107). The run that triggers a reset
  stays 64 samples at DSD64, DSD128 and DSD256 (so their output is unchanged) and is 128 at DSD512 and
  256 at DSD1024, the same 5.67 microseconds as at DSD256. The golden hashes of the new rates are
  expected not to change (no reset occurs in them); the stability study at the new rates is rerun by the
  `stability` job and its figures are in the pull request.
- DSD512 and DSD1024, step 4: the command-line help, the README, the user guide (a section on
  file size, speed and device support), the options page and the C header name the two rates.
  The command-line tool prints a warning when the audio of a DSD output is larger than 4 GiB
  (some players and FAT32 media cannot take such a file). No output changes.
- DSD512 and DSD1024, step 1 of [the design](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.2.0/docs/dsd512-1024-design.md): the rates are
  recognised by `Output::Dsd`, `--rate 512|1024` and `DSDUP_OUT_DSD512`/`DSDUP_OUT_DSD1024`, and
  refused with "not available yet" until the interpolation and modulator steps land. No output changes.
- DSD512 and DSD1024, step 2: the two extra ×2 half-band interpolator stages (to 22.5792 and
  45.1584 MHz) and their tables, generated by `tools/gen_tables.py`; a test checks level, delay and block-size
  independence through the chain. The rates stay refused until the modulator step. No output changes.
- DSD512 and DSD1024, step 3: modulator tables (audio band, orders 5 to 8, H_inf as at DSD256) for the
  two rates, with the state scaling measured by `tools/modulator/scale.py` (20 s per signal
  instead of 60 s, a stated shortcut: rerun at 60 s before a release), and the rates are no
  longer refused. The acceptance gate (`tests/stability.rs`) now covers them; new golden hashes at both
  rates. Output at DSD64, DSD128 and DSD256 is unchanged. The new tables were generated with numpy 2.5 and differ in the last bits from what the pinned numpy 1.21 gives for the existing ones, so `gen_tables.py --check` must be run in the pinned environment (tracked in the pull request). Quality figures follow in step 6; until then the
  README promises none.
- Salvage mode (`--salvage`, `Options::salvage`, [`dsd_upsample::salvage`]): an input that ends
  before its declared length is converted up to its last good data instead of being refused.
  `Report::gaps` lists what is missing; the command line prints it, adds it to the `--json`
  done event (`damaged`, `gaps`) and exits with status 3 ("converted, with damage"). Truncated
  DSF and DFF files (whose headers declare more than the file holds) are read with a repaired
  header. File conversions only; silence-filled gaps for damage in the middle of a stream are
  not part of this change. Output for undamaged input is unchanged.
- Salvage mode resynchronises FLAC input after a damaged frame: the next frame that passes its
  header and frame checksums is found, the lost stretch is converted as silence of the same
  length and reported as a `corrupt` gap (`GapReason::Corrupt`, `DSDUP_GAP_CORRUPT`, 2).
- Salvage mode converts a DSDIFF file whose sizes were never patched (a writer interrupted
  before it finished leaves the sizes at 0): the audio is taken to run to the end of the file.
  No gap is reported for it, since the declared length is unknown.
- C ABI: `dsdup_convert_file_salvage` (salvage mode; fills an array of `dsdup_gap` and returns
  `DSDUP_DAMAGED`, 10, when the output has gaps). It is a new function and a new struct; the
  layouts of `dsdup_settings` and `dsdup_report` do not change.
- Linux aarch64 release archives are not part of 0.2.0: the ARM build is suspended for now. Linux
  x86_64, macOS and Windows files are unchanged; on aarch64 use `cargo install dsd-upsample-cli`.

### Fixed
- DFF output from a 3.1 input (DSF type 5, or a 3.1 WAV or FLAC mask) names the channels
  MLFT, MRGT, C, LFE in the `CHNL` chunk instead of the four-channel IDs.
- DSF output from a WAV input reads the `WAVE_FORMAT_EXTENSIBLE` channel mask: a 4-channel
  3.1 WAV (FL, FR, C, LFE) is now written as DSF channel type 5 (3.1), not type 4 (quad).
  Masks for 3, 4, 5 and 5.1 channels map to types 3 to 7; any other mask keeps the type
  chosen from the channel count. The audio is unchanged. FLAC input is read the same way from its
  `WAVEFORMATEXTENSIBLE_CHANNEL_MASK` Vorbis comment. DFF channel IDs are not covered yet
  (the DFF writer takes no channel IDs).
- WAV output from a type-5 (3.1) DSF input carries the 3.1 channel mask, not the quad mask
  of four channels.
- `tests/heap_flat.rs`: the peak rule no longer fails on thread timing. With 10 rounds it
  compared 2 rounds with 2 rounds, and a kind whose peak sits near one of two levels (queues
  nearly empty or full) failed it without any growth (seen once in CI: 10.7 MB in the first two
  rounds, 18.4 MB in the last two). The windows are now at least 5 rounds (unchanged at 100
  rounds), and a new exact rule covers what timing hides: without threads the peak of each whole
  conversion must be the same number in every run, to the byte. The rules have their own controls.

## 0.1.1 - 2026-11-26

Release archives for macOS and Windows, and the fixes found after 0.1.0. The output is
byte-identical to 0.1.0's: the golden hashes are unchanged, and
[docs/quality/0.1.1.md](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.1.1/docs/quality/0.1.1.md) has the comparison.

### Added
- Release archives for macOS (universal, arm64 and x86_64; signed and notarised) and Windows
  (x64; not code-signed yet, named `-unsigned`), with the CLI and the C library, SHA-256 sums
  and build provenance attestations. Each build runs the full test suite in release, golden
  hashes included, on its runner before it is packaged. Windows on ARM is not supported; it
  comes in a later release, once tested on ARM64 Windows.
- CI runs the tests and golden hashes on macOS 15 (arm64) and Windows x64 as well as Linux
  x86_64.
- Install guides for [macOS](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.1.1/docs/install/macos.md) and [Windows](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.1.1/docs/install/windows.md).
- `dsd_upsample::VERSION` and `dsd_upsample::engine_id()` (`dsd-upsample/X.Y.Z`): the
  engine's identity at run time for a host's cache keys; `dsdup_version()` in C gives the
  same version.
- `examples/golden.rs`: SHA-256 hashes of conversions at the default settings (built-in
  stereo and 5.1 tones, or given files), for programs that pin the engine's bytes in their
  own tests. Its stereo cases are the crate's golden hashes.
- `tools/musl-check.sh` and a CI job: the test suite, golden hashes included, on
  `x86_64-unknown-linux-musl`. The C library built as a shared object on musl's libc is
  not covered yet and is tracked for 0.1.2.
- `tests/channels.rs`: a 1-channel stream gives the bytes of that channel in a
  multichannel stream without dither (DSD and PCM input); with dither only channel 0
  does, because each channel's dither is seeded with its index.
- `tests/heap_flat.rs`, in CI: after every conversion in one process, the live heap,
  counted exactly by a counting allocator, is back to its baseline to the byte, and the
  threads are back, over whole conversions of each input class, cancelled and failed
  conversions, and damaged files. Three positive controls (a leak per conversion, a leak on
  one error path, a thread left running) must be caught.

### Fixed
- A conversion joins its front-end threads, and batch mode its worker threads, before it
  returns, so every worker thread has ended when the call returns. No memory was lost before.
  In `tests/heap_flat.rs` with `HEAP_FLAT_N=100` (1,400 conversions in one process), the
  kernel still listed a worker thread at the moment of return 57 times before and 0 and 3
  times in two runs after (a joined thread can stay listed for a few milliseconds while the
  kernel reaps it).
- A DSF header whose fmt chunk size puts the data chunk past the end of the file (the file
  changed after it was opened) is reported as a damaged header (a format error), not as an
  I/O error.
- The `dsd-upsample` and `dsd-upsample-cli` crates include `LICENSE-MIT`, `LICENSE-APACHE`
  and `NOTICE`; CI checks the package lists.
- Install guides: a line to paste that puts `~/.cargo/bin` on the `PATH`, and the platform
  lines say what is tested (macOS 15 on arm64; Windows 11 and Windows Server 2025 on x64).

## 0.1.0 - 2026-11-25

First public release.

### Added
- Conversion of DSF, DFF, WAV and FLAC files to DSD128 or DSD256, and of PCM to DSD64.
  PCM input at 44.1, 88.2, 176.4 and 352.8 kHz, and at 48, 96, 192 and 384 kHz, which is
  resampled by 147/160 to the 44.1 kHz family with a synchronous linear-phase polyphase
  filter (stopband −244.6 dB at the new rate's Nyquist frequency, passband ripple within
  ±5e-12 dB). See [resampler design](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.1.0/docs/resampler-design.md).
- A one-bit CRFB sigma-delta modulator with an input limiter and optional TPDF dither. Its
  noise-shaping zeros lie over 0 to 20 kHz (library `Options::band`, C
  `dsdup_settings.band`: this release has that one band; the C value 1 is reserved and
  refused). Orders 5 to 8 at DSD64 and DSD256 and 5 to 7 at DSD128 (`accepted_orders`);
  each accepted combination clipped no modulator state and never reset on the legal
  signals of the 60 s stability study, and `tests/stability.rs` runs those signals on each
  of them for a shorter time. Defaults: order 6, an input limit of 0.51 and a gain of −6 dB
  at every rate. The gain leaves 6 dB of headroom so that legal input is not limited at
  the defaults (PCM with true peaks up to +6 dBTP, DSD tones held at +3.1 dB SACD;
  `tests/stability.rs` checks it); a higher `--gain` is louder, and what it limits is
  counted ([design, Decisions](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.1.0/docs/design.md#decisions)).
  SINAD of a 1 kHz tone at −3 dB SACD from 64-bit float input at 88.2 kHz 118.2, 157.1 and 195.8 dB at
  DSD64, DSD128 and DSD256 (188.0 dB at DSD256 from a 32-bit integer source). See
  [modulator design](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.1.0/docs/modulator-design.md).
- Output designed to be byte-identical within a release across platforms and with any
  number of threads (golden hashes checked in CI on Linux x86_64). Later
  releases may change the output where a measured improvement is found, and list each such
  change with its measured effect here.
- DSF and DFF output with ID3v2.4 tags, PCM output at 88.2, 176.4 and 352.8 kHz, and an
  option never to overwrite existing files. DSF input with an odd sample count: the padding
  bits after the last sample of a block are ignored (dsd2pcm 0.1.2).
- Outputs are written to a temporary file and renamed on success: an error, a cancel or
  Ctrl-C never leaves a partial output, and an existing output is replaced only by a
  complete one.
- The `dsd-upsample` command line tool, with a batch mode (`--jobs`, `--json`), a test
  signal generator (`gen`; DSD tones up to +3.1 dB SACD, made by modulators that do not
  overload), `--help`, `--version`, `--` to end the options, and distinct
  exit statuses (1 conversion or I/O error, 2 usage error, 130 interrupted). Each
  conversion reports per channel the limited samples, clipped modulator states and resets,
  and, whenever any sample was limited, their count and share (batch mode adds a total);
  `--json` done events carry the output length and the `limited`, `clipped`, `resets` and
  `clamped` totals. A warning (stderr, and `warning` in `--json`) when 1 % or more of a
  channel's samples were limited, naming a DC offset in the source when there is one.
- The Rust library `dsd-upsample`, with whole-file conversion, progress and cancellation,
  a streaming interface, and `Report::input_mean`, the input's mean per channel.
- Input checks: a DSF file whose header declares 0 samples while its data chunk holds audio
  is refused with both numbers; a custom `convert` source that ends before the length it
  declared, or gives its channels different lengths in one read, is refused with an error.
- A C library (`libdsd_upsample`) with a header, and a pkg-config file on Linux. Its
  structs have no implicit padding (`dsdup_report` has an explicit `reserved` field, and
  `band` completes `dsdup_settings`), so every byte is written.
- Release archives for Linux x86_64 (glibc), with SHA-256 sums and build provenance
  attestations. Linux x86_64 at 0.1.0; aarch64 follows when our ARM test machine arrives.
  Windows and macOS follow in a later release.
- Published measurements of noise, distortion, idle tones, overload and long-running memory
  use ([measurements](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.1.0/docs/measurements.md)), of the output through a reference software
  decoder next to SoX-DSD and 24-bit PCM ([DSD measurements](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.1.0/docs/measurements-dsd.md)),
  and controlled [speed](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/v0.1.0/docs/measurements.md#speed) timings on an Intel Core i9-13900H,
  with the tools that produce them: `tools/measure/`, `tools/stability/` (the stability
  study and the acceptance gate) and `tools/speed/`.
