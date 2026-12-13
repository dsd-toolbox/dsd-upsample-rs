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
`NAME.partN.EXT` (for example `tone256.part1.dsf`), and renames it to the output's name when
it has finished. If the conversion fails or you press Ctrl-C, the temporary file is removed:
no half-written file is left under the output's name, and an existing output is replaced
only by a complete one. A second Ctrl-C quits at once and may leave the temporary file.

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
pace: a stereo file converts to DSD256 at about 8.6 × real time with the default threads on
an Intel Core i9-13900H (both channels in parallel; [speed](measurements.md#speed) has the
conditions), so batch mode is what uses a large machine.

## DSD512 and DSD1024

**Not yet quality-checked:** the dsd-measure validation of these two rates follows in 0.2.1.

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
- **Conversion is slower.** The modulator's work grows with the output rate, so expect about
  half the speed of DSD256 at DSD512 and a quarter at DSD1024. The measured speeds will be
  in [measurements](measurements.md#speed) with the validation report; until then this is an
  estimate ([design note, cost](dsd512-1024-design.md#cost)).
- **Few devices play them.** Check that your player and DAC accept the rate as native DSD
  before you convert a library; DSD over PCM (DoP) at these rates needs PCM carrier rates that
  typical hardware does not have ([design note, players and DACs](dsd512-1024-design.md#players-and-dacs)).

The settings are the same as at the other rates: order 6 by default, orders 5 to 8 accepted,
gain −6 dB. The noise and distortion figures of the two rates are not published yet: they
come with the validation report ([design note, validation plan](dsd512-1024-design.md#validation-plan)).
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
- **The output exists already:** it is replaced when the conversion succeeds, unless you
  pass `--no-overwrite`, which also refuses to replace a file that appears while the
  conversion runs.
- **A `NAME.part1.dsf` file is left over:** the converter was killed (or Ctrl-C was pressed
  twice) before it could clean up; delete the file.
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
