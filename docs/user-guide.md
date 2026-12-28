[dsd-upsample-rs](../README.md) › [Documentation](README.md) › User guide

# User guide

How to convert files with the `dsd-upsample` command, one at a time or in batches, and what
its report means. Installing is in the [install guides](install/README.md); every option is
in [options](options.md).

## Inputs and outputs

- **Inputs:** DSF and DFF (DSDIFF) at DSD64, DSD128 and DSD256; WAV or FLAC at 44.1, 88.2,
  176.4 or 352.8 kHz, or at 48, 96, 192 or 384 kHz (see
  [48 kHz-family input](#48-khz-family-input)).
- **Outputs:** DSD64 (PCM input only), DSD128, DSD256, DSD512 or DSD1024 as DSF or DFF; 24-bit
  PCM WAV at 88.2, 176.4 or 352.8 kHz from DSD64. See [DSD512 and DSD1024](#dsd512-and-dsd1024)
  before you choose the two highest rates.
- The output format follows OUT's extension (`.dsf`, `.dff`, `.wav`), or `--format`.
- **Channel layouts:** the channel count is kept. A WAV or FLAC input with a channel mask, or a
  DSF input with a channel type, passes its layout on to DSF output. A 4-channel 3.1 layout
  (front left, front right, centre, LFE) is written as DSF channel type 5 and, in DFF output,
  with the channel IDs MLFT, MRGT, C and LFE; other layouts are written by channel count.

## Convert a file

Give the input, the output and the rate. This writes a DSD64 test tone and converts it to
DSD256:

```sh
dsd-upsample gen tone.dsf --rate 64 --freq 1000 --level -6 --seconds 5
dsd-upsample tone.dsf tone256.dsf --rate 256
```

While it runs, the converter writes to a temporary file next to the output,
a hidden `.dsd-upsample-XXXXXX.part` file, and renames it to the output's name when
it has finished. If the conversion fails or you press Ctrl-C, the temporary file is removed:
no half-written file is left under the output's name, and an existing output (with
`--overwrite`) is replaced only by a complete one. SIGTERM and (on Unix) SIGHUP cancel the same way. No "stopping" line is
printed on the first signal; a second signal quits at once with status 130 and may leave the
temporary file.

The defaults (order 6; gain -6 dB; input limit 0.51) suit most material; the
[measurements](measurements.md) show what changing them does. The output is 6 dB quieter
than the reference level: PCM full scale lands at −6 dB SACD (25 % modulation; a gain of
0 dB would put it at 0 dB SACD, 50 %), and DSD input comes out 6 dB lower than it went
in. That headroom is what keeps loud material from being limited (PCM true peaks up to
+6 dBTP, DSD up to 100 % modulation); turn the volume up by 6 dB to compare with the
source. `--gain -3` or `--gain 0` gives a louder file, and
the report then counts the samples that were limited. `--tag KEY=VALUE` writes
ID3v2 tags into DSF output.

## Convert many files

`--out-dir DIR` converts every input to `DIR/<name><suffix>.<format>`, `--jobs N` files at a
time (default: CPU threads / 4). DIR must exist: create it first (`mkdir DIR`). Inputs whose outputs would collide, or overwrite an input,
are refused before anything starts. Ctrl-C stops the files in progress (removing their
temporary files) and starts no more.

## Follow progress from another program

`--json` (with `--out-dir`) prints one JSON object per line on stdout: a progress event
(input, percent) every 5 % and a done event per file. The done event has `input`, `output`
and `ok`; a failed file adds `error`, a converted one adds:

| Field | Meaning |
|---|---|
| `samples` | Output samples per channel |
| `limited` | Samples limited before the modulator, all channels together |
| `clipped` | Samples with clipped modulator states, all channels together |
| `resets` | Modulator resets, all channels together |
| `clamped` | PCM output: samples clamped to 24 bits, all channels together (0 for DSD output) |
| `damaged` | Only with `--salvage`: whether the input had gaps |
| `gaps` | Only with `--salvage`: list of `{position, length, reason}` entries |
| `warning` | Only when present: the warning the report prints (see below) |

```json
{"event":"done","input":"in.dsf","output":"out/in.dsf","ok":true,"samples":564480,"limited":0,"clipped":0,"resets":0,"clamped":0}
```

## 48 kHz-family input

WAV or FLAC at 48, 96, 192 or 384 kHz converts like any other input. The converter first
changes the rate by 147/160 to 44.1, 88.2, 176.4 or 352.8 kHz with a synchronous polyphase
filter (linear phase, flat to 20 kHz at 48 kHz input and to 40, 80 or 160 kHz at the
higher rates, stopband 244.6 dB below the signal at the new rate's Nyquist frequency and
256 dB below from the input's), then
runs the chain it uses for that rate. The output has `input samples x output rate / input
rate` samples, rounded down, and starts at the same instant as the input. The rate change
adds no measurable noise or distortion, and with the default threads no measurable time:
[measurements](measurements.md#48-khz-family-input) and
[resampler design](resampler-design.md).

## Filter presets

`--filter NAME` chooses the filter that shapes the audio band. The default, `linear`, is the
filter set every earlier release used, and the output with it is byte-identical to them. The
other three are fixed tables designed offline (`tools/gen_filters.py`, Kaiser window method, minimum
phase by the cepstral method, BSD-licensed tools only), so every platform and SIMD level
gives the same bytes. A preset applies to DSD output only and cannot be combined with `--cutoff`.

| Name | What it is | Use it when |
|---|---|---|
| `linear` | Linear phase, flat to 20 kHz, stop from 22.05 kHz (at 44.1 kHz input), 140 dB. The default | you want the filter that every earlier release gave |
| `minimum` | The same magnitude response with minimum phase: no ringing before an edge, more after it, and a group delay that rises towards 20 kHz | you dislike pre-ringing and accept more ringing after it |
| `apodizing` | Linear phase, flat to 0.4 x the source rate (17.6 kHz at 44.1 kHz), 6 dB down at 19.8 kHz, stop from 22.05 kHz | the source came through a steep filter of its own (most CD material) and you want its ringing damped, at the cost of the top octave |
| `long` | Linear phase, 21.8 kHz to 22.05 kHz transition at 44.1 kHz: a much steeper edge, about eight times the taps | you want the flattest band and the sharpest edge, and accept a delay of about 18 ms and more ringing |

Where a preset acts, and what it leaves alone:

- **PCM input at 44.1, 88.2 or 176.4 kHz:** the first x2 stage, which is the input's own
  reconstruction filter, with the edges in the table (at 88.2 and 176.4 kHz they scale with the
  rate). PCM at 352.8 kHz has no such stage and comes out the same for every preset.
- **PCM input at 48 kHz-family rates:** the 147/160 resampler stays linear phase, and the preset
  acts on the x2 stage after it. A minimum-phase preset therefore removes the ringing of that
  stage, not the resampler's own.
- **DSD input:** the decimator to 352.8 kHz (at DSD64, DSD128 and DSD256). `minimum` and
  `linear` have the same edges (flat to 30 kHz, stop from 70 kHz); `apodizing` is flat to 20 kHz
  with the same stop edge; `long` has its stop edge at 40 kHz.
- **Everything above** (the half-band stages, the modulator) is the same for every preset.
- **Delay:** the output starts at the same instant as the input for every preset. The minimum-phase
  stage's delay is removed to the nearest sample of the stage's rate (at most 5.7 us at 44.1 kHz
  input), and its delay at higher audio frequencies is longer, as for any minimum-phase filter.

The designs, measured on a dense FFT of each table (pass band, stop band, group delay, and the
step response of each x2 stage), are in [Filter presets](quality/filter-presets.md).

What they cost: the filters run before the modulator, which dominates the run time at DSD256 and
above, so any difference between presets shows mostly at DSD128 and below and in PCM input at
higher rates. `long` has about eight times the taps of the others, so it is the one to expect a
difference from. Run time per preset has not been measured yet; [speed](measurements.md#speed) has
the figures for the default filter.

From Rust, set `Options::filter` to a `FilterPreset`; from C, `dsdup_settings.filter` to
`DSDUP_FILTER_LINEAR`, `DSDUP_FILTER_MINIMUM`, `DSDUP_FILTER_APODIZING` or `DSDUP_FILTER_LONG`
([C API](c-api.md)). `--list-filters` prints the registered filters.

## Modulators

`--modulator NAME` chooses the sigma-delta modulator for DSD output (`--list-modulators` prints
the registered names and descriptions):

- `crfb` (default): cascade of resonators with distributed feedback, order 5 to 8 (5 to 7 at
  DSD128). Output is byte-identical to earlier releases.
- `second-order`: two integrators, noise transfer function (1 − z⁻¹)²; ignores `--order`, has
  more in-band noise than `crfb`.
- `crfb-dsd64-h144`: DSD64 only, CRFB order 7 with audio-band zeros (0–20 kHz) and H_inf 1.44;
  ignores `--order`. Passes the within-full-scale stability checks (`-6 dB`, 0 dB SACD sines,
  and `-3 dB`) with the default `clip` bound, with no clipped states and no resets; requires
  `--bound soft` (`Options::input_bound`) to avoid clipped states and resets on over-full-scale
  wideband input at 176.4–384 kHz. The C interface has no input bound setting yet and always uses
  `clip`.

Figures and stability checks for each registered modulator are in
[Modulators](quality/modulators.md). From Rust, set `Options::modulator` to a `ModulatorKind`;
from C, set `dsdup_settings.modulator` (`DSDUP_MODULATOR_CRFB`, `DSDUP_MODULATOR_SECOND_ORDER`,
`DSDUP_MODULATOR_CRFB_DSD64_H144`)
or `dsdup_settings.modulator_name` (a NUL-terminated registry name, which takes precedence when
non-empty; [C API](c-api.md)).

## Saved settings (presets)

`--preset FILE` reads a small settings file, so that a setup can be kept and shared:

```
# my-minimum.preset
rate = 256
filter = minimum
order = 6
gain = -6
limit = 0.51
```

Every key is optional: `rate` (as `--rate`), `filter`, `order`, `gain` and `limit`. Lines starting
with `#` and empty lines are ignored; a key that appears twice, an unknown key or a bad value is
a usage error (exit status 2) that names the line. The file is plain text of at most 4096 bytes
and is never run. An option on the command line overrides the file, and without `--rate` the
preset's rate is used.

`--preset NAME` takes a built-in preset instead (a file called like a built-in one is reached as
`./NAME`):

| Name | Rate | Filter |
|---|---|---|
| `compact` | DSD128 | linear |
| `reference` | DSD256 | linear |
| `minimum-phase` | DSD256 | minimum |
| `apodizing` | DSD256 | apodizing |
| `long-sinc` | DSD256 | long |

## Room correction

`--room FILE` applies a room-correction filter to the music before the modulator, so that the
DSD file you listen to already carries the correction. DSD output only (`--room` with PCM output
is a usage error). Without `--room` the output is byte-identical to a conversion that never had
the option.

**Export a filter from REW.** Measure and make the filter in REW as usual, then in the filter
window choose *Export filter impulse response as WAV*. Pick the sample rate the filter was made
for (see below), a bit depth of 24 or 32 (float) and, for stereo, either one file per channel or
a two-channel file. Acourate and rePhase export an impulse response in the same form
(WAV or FLAC, mono or multichannel).

```
dsd-upsample --rate 256 --room left.wav --room right.wav music.flac music.dsf
dsd-upsample --rate 256 --room stereo-filter.wav music.flac music.dsf
```

- **Channels.** One mono file is applied to every channel; one file with one channel per channel
  of the music, or one `--room` per channel in channel order, applies each its own filter.
  At most 6 channels and 131072 taps (3 s at 44.1 kHz).
- **Rate.** The filter must be made for 44.1, 88.2, 176.4 or 352.8 kHz, at or above the rate of
  the input (48 kHz family: after its resampling to the 44.1 kHz family), and is applied at that
  rate. DSF and DFF input is 352.8 kHz PCM inside the converter, so it needs a filter made for
  352.8 kHz. A filter at any other rate is refused with a message; nothing is resampled silently.
- **Delay.** The filter's delay (the position of its largest value; with several channels the
  smallest, so the time alignment between channels stays as the filters set it) is removed, so
  the output stays in time with the input. This suits linear-phase and mixed-phase filters; it
  is a plain delay trim, not a phase correction.
- **Headroom.** A filter that adds gain is not scaled down for you. The start of the run prints
  the filter's peak gain; lower `--gain` by that much if you want it unlimited. Samples above
  the limit are limited and counted in the report, as with `--gain`.
- **Identical everywhere.** The convolution is the library's own, in double precision with a
  fixed order of operations and no fused multiply-add, so the same input and filter give the
  same bytes on x86 and ARM, on every platform.

**Cost.** Measured on one machine (AMD Ryzen 9 5950X, 10 threads), 176.4 kHz stereo input to
DSD256, 20 s of audio, a 65536-tap filter on one channel: 6.6× real time without `--room`,
5.6× with a filter at 176.4 kHz and 2.8× with a filter at 352.8 kHz. The cost grows with the
filter's rate, because a filter at a higher rate has more taps to run per second.
`tools/speed/room_speed.sh` repeats the measurement.

From Rust, set `Options::room` to `Some(Arc::new(room))` with a `Room` from `Room::from_file`,
`Room::from_files` or `Room::new`; from C, use `dsdup_room_load` or `dsdup_room_from_taps` and
`dsdup_convert_file_room` or `dsdup_stream_new_room` ([C API](c-api.md)).

## Report and speed

Each conversion prints its speed as a multiple of real time and, per channel, how many input
samples were limited, how many samples had clipped modulator states and how many resets
occurred. Whenever any sample was limited, however few, a line gives the count and the share
for the file (`limited: 7884 of 8288870400 samples (9.5e-5 %) were above the input limit;
a lower --gain avoids it`), and batch mode ends with the total over all files and how many
files it concerns. When 1 % or more of a channel's samples were limited, it also prints a warning
with the likely cause: a DC offset in the source (an input mean of 0.1 of full scale or more,
named with its value and channel; some releases carry one) or a source too loud for the
input limit. The warning changes nothing in the output; a lower `--gain` reduces the
limiting. Each channel runs on two threads (front end and modulator); the modulator sets the
pace: a stereo file converts to DSD256 at about 8.6 × real time with the default threads (2 ch / 4
threads) on an Intel Core i9-13900H ([speed](measurements.md#speed) has the conditions), so batch
mode is what uses a large machine.

## DSD512 and DSD1024

**Quality:** orders 6 (the default), 7 and 8 meet all limits of audioproof's check for DSD512 and DSD1024 modulators, and
order 5 all but one: at DSD512 and the default gain its dynamic range up to 100 kHz is 109 dB, and the limit is 114
([report](quality/dsd512-1024.md)). With the defaults, from PCM, read at the level of the input:

| | DSD256 | DSD512 | DSD1024 |
|---|--:|--:|--:|
| Noise 20 Hz to 20 kHz, dBFS | −170.8 | −179.8 | −180.5 |
| Noise 20 Hz to 100 kHz, dBFS | −89.8 | −128.8 | −167.2 |
| THD+N, 1 kHz at 0 dB SACD input, dB | −167.2 | −177.1 | −173.1 |

The `second-order` modulator does not meet them. The gain over DSD256 is above the audio band; in the band all three are far below any source.

`--rate 512` writes DSD512 (22.5792 MHz) and `--rate 1024` writes DSD1024 (45.1584 MHz), from
every input the converter accepts. Three things differ from the lower rates:

- **Files are large.** The audio takes the output rate divided by 8 in bytes per second and
  channel:

  | Output | Stereo, per minute | 6 channels, per minute | Stereo audio reaches 4 GiB after |
  |---|--:|--:|--:|
  | DSD256 | 169 MB | 508 MB | 25.3 min |
  | DSD512 | 339 MB | 1.02 GB | 12.7 min |
  | DSD1024 | 677 MB | 2.03 GB | 6.3 min |

  DSF and DFF hold files over 4 GiB, and the converter writes them, one file per input as at
  every rate. Some players read no file over 4 GiB, and a FAT32 drive cannot store one, so the
  converter prints a warning when the audio of an output is larger than that.
- **Conversion is slower.** Measured on a Ryzen 9 5950X (30 s stereo, release build,
  [measurements](measurements.md#baseline-at-dsd512-and-dsd1024)): with default threads
  (2 ch / 4 threads), DSD512 runs at 5.31× real time (DSD64 DSF input) / 5.13× (176.4 kHz PCM)
  and DSD1024 at 2.72× / 2.66×; with `--single-thread` (2 ch / 1 thread), DSD512 runs at
  2.11× / 2.14× and DSD1024 at 1.09× / 1.09×.
- **Few devices play them.** Check that your player and DAC accept the rate as native DSD
  before you convert a library; DSD over PCM (DoP) at these rates needs PCM carrier rates that
  typical hardware does not have ([design note, players and DACs](dsd512-1024-design.md#players-and-dacs)).

The settings are the same as at the other rates: order 6 by default, orders 5 to 8 accepted,
gain −6 dB.
DSD512 and DSD1024 are output rates only; as input the converter reads DSD64, DSD128 and
DSD256.

## Memory

Each conversion holds a bounded queue of audio blocks between its threads. In a one-hour batch
run under a heap profiler, heaptrack (two stereo DSD64, DSD128 and DSD256 files at a time, to
DSD128) the live heap peaked at 40 to 49 MiB, and nothing grew with the number of files.
Multichannel files need about twice that: two files at a time from a mix that includes 5- and
6-channel files peaked at 99 to 104 MiB, measured with an exact counting allocator. A DSF
input's metadata tag (ID3) is copied to DSF output (unless `--tag` replaces it) and is held in
memory twice while the file converts; a tag larger than 16 MiB is not carried over.

## Damaged input: salvage mode

By default a damaged input is refused with an error. With `--salvage` the converter gets all
the audio it can from a file that ends early (an interrupted copy or download):

- the file is converted up to its last good data, and the output ends there;
- every gap is reported on stderr (position and length in input samples and seconds, and the
  reason, `truncated` or `corrupt`), and with `--json` the `done` event carries `damaged` and `gaps`;
- the exit status is 3 ("converted, with damage") when any file had a gap, instead of 0; a
  file that could not be converted at all is still status 1 and wins in a batch;
- a whole file converts exactly as without `--salvage`;
- with `--salvage-note` and DSF output, a damaged file's tag also gets a `salvage` note (a user
  text frame: number of gaps, samples missing per channel, the first gap). The note is added to
  the `--tag` values, or written alone; a tag carried over from a DSF input is kept as it is,
  without the note. Library: `FileOutput::salvage_note`.

What is covered: DSF, DFF, WAV and FLAC files that end before the length they declare, and FLAC files with damaged frames in the
middle. A DSF
file is cut at the last whole block (4096 bytes per channel, about 93 ms of DSD64); DFF, WAV and
FLAC lose less than 256 DSD bytes or 64 PCM frames at the end. A FLAC frame
that fails its checks (header or frame checksum) is skipped: the converter looks for the next
frame that passes its checks, resumes there and fills the lost stretch with silence of exactly
the lost length, so everything after the damage is kept and the timing is right. The gap is
reported as `corrupt`; a damaged end of the file is `truncated`. A good frame next to damage
may be given up with it. DSF, DFF and WAV carry no checksums, so damage inside their audio
cannot be detected and the file converts as it is. Salvage is not in the plug-ins:
there the host decodes the input.

C programs use `dsdup_convert_file_salvage` ([C API](c-api.md)); Rust code sets
`Options::salvage`.

## Troubleshooting

- **`--rate 64` is refused:** DSD64 output needs PCM input (WAV or FLAC).
- **`unsupported: PCM input at 32000 Hz`** (or another rate): PCM input must be at 44.1,
  88.2, 176.4, 352.8, 48, 96, 192 or 384 kHz; resample other rates to one of them first.
- **`the DSF header declares 0 samples per channel, but its data chunk holds N bytes`:** the
  file's header is damaged; nothing is converted, because the audio's real length is unknown.
  Re-extract or re-download the file.
- **`--jobs, --suffix and --json need --out-dir`:** these options apply to batch mode only.
- **`--tag is for single files, not --out-dir`:** tag files one at a time.
- **`--out-dir out: not a directory`:** DIR must exist; create it first (`mkdir out`).
- **`--format ... does not fit --rate`** (batch mode), **`DSD output needs a .dsf or .dff file
  (or --format)`** or **`PCM output needs a .wav file (or --format wav)`** (one file): DSD
  rates write DSF or DFF, PCM rates write WAV.
- **A batch is refused before it starts:** two inputs would write the same output, or an
  output would replace an input; use `--suffix` or another `--out-dir`.
- **`X exists and would be replaced`** (exit status 2): since 0.4.2 an output that exists is
  never replaced unless you pass `--overwrite`; nothing was written. The usual cause is a
  wildcard: `dsd-upsample --rate 256 *.dsf` in a folder with two files names the second file
  as OUT. Convert several files with `--out-dir`, for example
  `dsd-upsample --rate 256 *.dsf --out-dir DIR`. A script that replaces its own results on
  purpose adds `--overwrite`; with a wildcard use `--out-dir`, because `--overwrite` with `*.dsf`
  that matches exactly two files still replaces the second. The input is never replaced, with
  or without `--overwrite`.
  In 0.4.1 and earlier the file was replaced unless `--no-overwrite` was given.
- **A `.dsd-upsample-XXXXXX.part` file is left over:** the converter was killed (or Ctrl-C was pressed
  twice, or once during `gen`) before it could clean up; delete the file.
- **Interrupted, exit status 130:** Ctrl-C stopped the conversion; unfinished outputs were
  removed.
- **Limited samples in the report:** at the default gain this takes a PCM true peak above
  +6.17 dBTP, a DC offset in the source, or a raised `--gain`; lower `--gain`. Clipped
  states or resets mean the modulator overloaded, which no accepted setting did on the
  test set. See [modulator design](modulator-design.md#stability-study).

## See also

- [Options](options.md)
- [Install guides](install/README.md)
- [Measurements](measurements.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
