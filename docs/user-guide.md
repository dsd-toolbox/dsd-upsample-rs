# User guide

How to convert files with the `dsd-upsample` command, one at a time or in batches, and what its report means.
To install it, see [Install](install.md). Every option is in [Options](options.md).

## Convert your music

This section is for a first conversion of your own files. The rest of the page has the details.

1. **Install the command.** Take the archive for your system from the latest release, as [Install](install.md)
   shows. You need Rust only for `cargo install`.
2. **Open a terminal and go to the folder with your music.** Put a path with spaces in quotes.
   - Linux: open a terminal, then `cd "/home/alice/Music/My Album"`, with your own folder.
   - macOS: open Terminal (in Applications, Utilities), then `cd "/Users/alice/Music/My Album"`, with your own
     folder. Not run by us.
   - Windows: open PowerShell from the Start menu, then `cd "C:\Music\My Album"`, with your own folder. Not run
     by us.
3. **Convert one file** to DSD256, into a new folder `first-try`. Type your file's name in place of
   `01 - First song.flac`:

   ```sh
   mkdir first-try
   dsd-upsample "01 - First song.flac" "first-try/01 - First song.dsf" --rate 256
   ```

4. **Convert the whole folder** into another new folder, `dsd256`. On Linux and macOS:

   ```sh
   mkdir dsd256
   dsd-upsample *.dsf *.flac --out-dir dsd256 --rate 256
   ```

   Name only the kinds of file that the folder holds (`*.dsf`, `*.flac`, `*.wav`, `*.dff`): a pattern that
   matches no file is reported as a failed file, and the others still convert. On Windows the command does not
   expand `*` itself, and PowerShell does not do it for a program, so let PowerShell list the files (not run by
   us):

   ```powershell
   mkdir dsd256
   dsd-upsample (Get-ChildItem *.dsf, *.flac).FullName --out-dir dsd256 --rate 256
   ```

   *You should see* one report per file, then a line such as `2 of 2 files converted`. Each output has the name
   of its input, with `.dsf`. Files in subfolders are not converted, and a folder given as an input is
   refused: run the command once in each folder. Keep the outputs in a folder of their own, as here: a
   converted file that lies beside the inputs is converted again by the next `*.dsf`.

What to know before you convert a library:

- **The result is quieter, by design.** At the default settings the output is 6 dB quieter than the source.
  The room this leaves keeps loud music from being cut off. Turn the volume up by 6 dB on your player or amplifier.
  Nothing is wrong with the file.
- **Check that your DAC and player accept the rate** as DSD. If they do not, choose a lower `--rate`.
- **Size.** DSD256 in stereo takes 169 MB for each minute: about 680 MB for a track of 4 minutes and about
  10 GB for an album of 60 minutes. That is many times the size of the FLAC files.
- **Time.** Measured on 24 November 2026 on an Intel Core i9-13900H, one stereo file converted to DSD256 at 8.6
  times playing speed: about 30 seconds for a track of 4 minutes and about 7 minutes for an album of 60 minutes,
  one file after the other. A slower or busy computer takes longer; the report of your first file shows your
  own speed ("x real time"). With `--out-dir` several files convert at a time, so a folder is faster.
- **Tags.** The tag of a DSF input is copied to DSF output. The tags and the cover picture of a FLAC or WAV
  input are not copied; tag the new files with your tag editor.
- **Options to leave alone.** `--order`, `--filter`, `--modulator`, `--limit`, `--cutoff`, `--dither` and
  `--single-thread` all have defaults that fit. You need only `--rate`, and `--out-dir` for a folder.
- **Louder files.** `--gain -3` or `--gain 0` gives a louder file. The report then counts the samples that
  were too loud and had to be limited; if the counts are not 0, go back to the default.

## Inputs and outputs

- **Inputs:** DSF and DFF (DSDIFF) at DSD64, DSD128 and DSD256. WAV and FLAC at 44.1, 88.2, 176.4 or 352.8 kHz,
  or at 48, 96, 192 or 384 kHz (see [48 kHz-family input](#48-khz-family-input)).
- **Outputs:** DSD128, DSD256, DSD512 or DSD1024 as DSF or DFF, and DSD64 from PCM input. Also 24-bit PCM WAV at
  88.2, 176.4 or 352.8 kHz from DSD64 input. Read [DSD512 and DSD1024](#dsd512-and-dsd1024) before you choose
  the two highest rates.
- The output rate need not be higher than the input rate: DSD256 input also converts to DSD128 or DSD256.
- The output format follows the output file's extension (`.dsf`, `.dff`, `.wav`), or `--format`.
- **Channels:** the channel count is kept. A channel layout in a WAV, FLAC or DSF input is passed on to DSF
  output.

## Convert a file

Give the input, the output and the rate. These two commands write a DSD64 test tone and convert it to DSD256:

```sh
dsd-upsample gen tone.dsf --rate 64 --freq 1000 --level -6 --seconds 5
dsd-upsample tone.dsf tone256.dsf --rate 256
```

The second command prints a report:

```
2822400 Hz -> 11289600 Hz: 5.00 s of audio in 0.67 s, 7.45x real time
  channel 0: limited 0 clipped 0 resets 0
  channel 1: limited 0 clipped 0 resets 0
```

The speed depends on your machine. [The report](#the-report) explains the counts.

**The output is quieter than the source.** At the default settings the output is 6 dB quieter than the source: full scale of a PCM file becomes −6 dB SACD, and DSD input comes out 6 dB lower than it went in.
(0 dB SACD is the reference level of Super Audio CD, 50 % of the highest level DSD can hold; −6 dB SACD is
25 %.) This headroom keeps loud material from being limited: PCM whose true peak, the highest level between
two samples, is up to +6 dB above full scale, and DSD up to 100 % modulation. Turn the volume up by 6 dB on
your player or amplifier to compare with the source. `--gain -3` or `--gain 0` gives a louder file, and the
report then counts the samples that were limited.

While it runs, the converter writes to a hidden temporary file next to the output, named
`.dsd-upsample-XXXXXX.part` with other characters in place of the Xs. It renames the file when the conversion
has finished. If the conversion fails or you press Ctrl-C, the temporary file is removed. So no half-written file appears under the output's name, and an
existing output (with `--overwrite`) is replaced only by a complete one. A second Ctrl-C quits at once with
status 130 and may leave the temporary file.

`--tag KEY=VALUE` writes ID3v2 tags into DSF output. Without it, the tag of a DSF input is copied. Tags and
pictures of FLAC and WAV input are not copied.

## Convert many files

`--out-dir` converts every input into one folder:

```sh
mkdir out
dsd-upsample tone.dsf tone256.dsf --out-dir out --rate 128
```

Each output is named after its input, with the extension of the output format (`out/tone.dsf`,
`out/tone256.dsf`). `--suffix TEXT` adds text between the name and the extension. `--jobs N` sets how many
files convert at a time (default: the number of CPU threads divided by 4). The folder must exist. Inputs whose
outputs would have the same name, or would replace an input, are refused before anything starts. So is the whole
command when one of the outputs exists already, unless you add `--overwrite`. Ctrl-C stops
the files in progress, removes their temporary files and starts no more.

## Follow progress from another program

`--json` (with `--out-dir`) prints one JSON object per line on stdout: a progress event (input, percent) every
5 %, and a done event per file. The done event has `input`, `output` and `ok`. A failed file adds `error`; a
converted one adds:

| Field | Meaning |
|---|---|
| `samples` | Output samples per channel |
| `limited` | Samples limited before the modulator, all channels together |
| `clipped` | Samples with clipped modulator states, all channels together |
| `resets` | Modulator resets, all channels together |
| `clamped` | PCM output: samples clamped to 24 bits, all channels together (0 for DSD output) |
| `damaged` | Only with `--salvage`: whether the input had gaps |
| `gaps` | Only with `--salvage`: a list of `{position, length, reason}` entries |
| `warning` | Only when present: the warning that the report prints |

```json
{"event":"done","input":"in.dsf","output":"out/in.dsf","ok":true,"samples":564480,"limited":0,"clipped":0,"resets":0,"clamped":0}
```

## The report

Each conversion prints its speed as a multiple of real time and, per channel, three counts:

- **limited:** samples that were too loud for the converter and were cut down to its input limit (with
  `--bound hard` or `soft`, also samples that were lowered for a moment after a loud one). At the
  default gain this takes a PCM true peak more than 6.17 dB above full scale, a DC offset in the source, or a
  raised `--gain`. A lower `--gain` avoids it.
- **clipped** and **resets:** the modulator, the part that turns the audio into the one-bit DSD stream,
  overloaded. With the defaults this did not happen on the test signals
  ([Measured quality](quality.md#dsd512-and-dsd1024)). `crfb-dsd64-h144`, `crfb-dsd128-h144`, `crfb-dsd256-h140` and `search4-n9` with `--bound clip` can overload
  on input over full scale ([Modulators](#modulators)).

When any sample was limited, a line gives the count and the share for the file, and batch mode ends with the
total over all files. When 1 % or more of a channel's samples were limited, a warning names the likely cause:
a DC offset in the source, or a source too loud for the input limit. The warning changes nothing in the output.

## 48 kHz-family input

WAV or FLAC at 48, 96, 192 or 384 kHz converts like any other input. The converter first changes the rate by
exactly 147/160 to 44.1, 88.2, 176.4 or 352.8 kHz, with a linear-phase filter that is flat to 20 kHz at 48 kHz
input, and then runs the chain for that rate. The output has `input samples × output rate / input rate`
samples, rounded down, and starts at the same instant as the input. The rate change adds no measurable noise or
distortion ([figures](quality.md#48-khz-family-input)).

## Filter presets

`--filter NAME` chooses the filter that shapes the audio band. It applies to DSD output only and cannot be
combined with `--cutoff`.

| Name | What it is | Use it when |
|---|---|---|
| `linear` | Linear phase, flat to 20 kHz, stop band from 22.05 kHz (at 44.1 kHz input). The default | you have no reason to choose another |
| `minimum` | The same magnitude response with minimum phase: no ringing before an edge, more after it, and a delay that rises towards 20 kHz | you dislike pre-ringing and accept more ringing after an edge |
| `apodizing` | Linear phase, flat to 17.6 kHz and 6 dB down at 19.8 kHz (at 44.1 kHz input) | the source came through a steep filter of its own, as most CD material did, and you want its ringing damped at the cost of the top of the band |
| `long` | Linear phase with a much steeper edge (21.8 to 22.05 kHz at 44.1 kHz input) and about eight times the taps | you want the flattest band and the sharpest edge, and accept more ringing |

Where a preset acts:

- **PCM input at 44.1, 88.2 or 176.4 kHz:** on the first ×2 stage, which is the reconstruction filter of the
  input. At 88.2 and 176.4 kHz the edges in the table scale with the rate. PCM at 352.8 kHz has no such stage
  and comes out the same for every preset.
- **PCM input at 48, 96, 192 or 384 kHz:** on the ×2 stage after the rate change. The rate change itself stays
  linear phase.
- **DSD input:** on the filter that takes the DSD down to 352.8 kHz. `linear` and `minimum` are flat to
  30 kHz, `apodizing` to 20 kHz; `long` stops from 40 kHz instead of 70 kHz.

The output starts at the same instant as the input for every preset. The measured figures of the four filters
are in [Measured quality](quality.md#filter-presets). `--list-filters` prints the names.

## Modulators

The modulator is the part that turns the audio into the one-bit DSD stream. `--modulator NAME` chooses it:

- `crfb` (the default at DSD512 and DSD1024): order 5 to 8 with `--order` (5 to 7 at DSD128). The order is the number of
  noise-shaping stages. Keep the default, 6.
- `second-order`: two integrators. It has far more noise in the audio band (THD+N of a 1 kHz tone at DSD512:
  −107.6 dB against −177.1 dB for `crfb`) and ignores `--order`.
- `crfb-dsd64-h144` (the default at DSD64): for DSD64 output only, of order 7; it ignores `--order`. It has less
  noise in the audio band than `crfb` of order 6 (dynamic range 132 dB against 108 dB). Input over full scale at a
  high sample rate can overload it. So, from input above 48 kHz, samples above the limit are not cut off:
  the gain goes down for a moment (`--bound soft`). At the default gain only true peaks above +6 dBTP
  do that. With a raised `--gain`, loud music can come out about 2 dB quieter, or more, while it lasts; `--bound clip` keeps
  the level ([figures](quality.md#the-dsd64-modulator-crfb-dsd64-h144)).
- `crfb-dsd128-h144` (the default at DSD128): the same design for DSD128 output only. It has less noise than `crfb` of order 6
  up to 100 kHz (dynamic range in the audio band 173 dB against 155 dB). Samples above the limit always
  lower the gain for a moment (`--bound soft`), as above
  ([figures](quality.md#the-dsd128-modulator-crfb-dsd128-h144)).
- `crfb-dsd256-h140` (the default at DSD256): for DSD256 output only, of order 8; it ignores `--order`. It has much less noise
  above the audio band than `crfb` of order 6 (dynamic range to 100 kHz 98 dB against 76 dB). In the audio band both are far
  below any source file. Conversion takes 11 to 19 % more time. Samples above the limit always lower the gain for a moment
  (`--bound soft`), as above ([figures](quality.md#the-dsd256-modulator-crfb-dsd256-h140)).
- `crfb-dsd64-o8` (an option, never a default): order 8, for DSD64 output only. It has less noise in the audio band: dynamic range
  137 dB against 132 dB for the default. The price is 7 to 10 dB more noise from 20 to 50 kHz, above hearing. Take it if only the
  audio band counts for you, and the default if your amplifier or tweeter should get as little noise above 20 kHz as possible. Samples above
  the limit always lower the gain for a moment (`--bound soft`), as above
  ([figures](quality.md#the-dsd64-option-crfb-dsd64-o8)).
- `search4-n9`: for DSD64 and DSD128 output only, the choice for the least noise when time does not matter. At DSD64, against the default, THD+N of a
  1 kHz tone is 8 dB lower, and with a tone the noise is about 10 dB lower from 20 to 50 kHz and 13 dB lower from 50 to 100 kHz. At
  DSD128 the gain is above the audio band: 16 to 18 dB less noise from 50 to 100 kHz. A conversion takes 2.1 to 2.5 times as long. Samples above the limit always lower the gain for a moment (`--bound soft`), as above
  ([figures](quality.md#the-search-modulator-search4-n9)).

At DSD64, DSD128 and DSD256, `--order 6` gives the output of version 0.4.2 and earlier. Without `--modulator`, an `--order` or
`--limit`, also one in a preset, selects `crfb`.

`--list-modulators` prints the names.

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

Every key is optional: `rate` (as `--rate`), `filter`, `order`, `gain` and `limit`. Lines that start with `#`
and empty lines are ignored. A key that appears twice, an unknown key or a bad value is a usage error (exit
status 2) that names the line. The file is plain text of at most 4096 bytes and is never run. An option on the
command line overrides the file, and with a preset `--rate` is optional:

```sh
dsd-upsample tone.dsf tone-min.dsf --preset my-minimum.preset
```

`--preset NAME` takes a built-in preset. A file with the name of a built-in preset is reached as `./NAME`.

| Name | Rate | Filter |
|---|---|---|
| `compact` | DSD128 | linear |
| `reference` | DSD256 | linear |
| `minimum-phase` | DSD256 | minimum |
| `apodizing` | DSD256 | apodizing |
| `long-sinc` | DSD256 | long |

## Room correction

`--room FILE` applies a room-correction filter to the music before the modulator, so that the DSD file already
carries the correction. It is for DSD output only.

**Export a filter from REW.** Make the filter in REW as usual, then in the filter window choose *Export filter
impulse response as WAV*. Pick the sample rate (see Rate below), a bit depth of 24 or 32 (float) and, for
stereo, either one file per channel or a two-channel file. Acourate and rePhase export an impulse response in
the same form (WAV or FLAC, mono or multichannel).

```sh
dsd-upsample music.flac music.dsf --rate 256 --room left.wav --room right.wav
dsd-upsample music.flac music.dsf --rate 256 --room stereo-filter.wav
```

- **Channels.** One mono file is applied to every channel. One file with as many channels as the music, or one
  `--room` per channel in channel order, gives each channel its own filter. At most 6 channels and 131072 taps.
- **Rate.** The filter must be made for 44.1, 88.2, 176.4 or 352.8 kHz, at or above the rate of the input. For
  48 kHz-family input that is the rate after its change to the 44.1 kHz family. DSF and DFF input needs a
  filter made for 352.8 kHz. A filter at any other rate is refused; nothing is resampled silently.
- **Delay.** The filter's delay (the position of its largest value) is removed, so the output stays in time
  with the input. This is a plain delay trim, not a phase correction.
- **Headroom.** A filter that adds gain is not scaled down for you. The start of the run prints the filter's
  peak gain; lower `--gain` by that much. Samples above the limit are limited and counted in the report.
- **Speed.** A long filter at a high rate slows the conversion ([figures](quality.md#speed)).

## DSD512 and DSD1024

`--rate 512` writes DSD512 (22.5792 MHz) and `--rate 1024` writes DSD1024 (45.1584 MHz), from every input the
converter accepts. As input the converter reads DSD64, DSD128 and DSD256 only. Three things differ from the
lower rates:

- **Few devices play them.** Check that your player and your DAC accept the rate as native DSD before you
  convert a library. DSD over PCM (DoP), a way to send DSD to a DAC inside a PCM stream, needs PCM rates at these DSD rates that
  typical hardware does not have.
- **Files are large:**

  | Output | Stereo, per minute | 6 channels, per minute | Stereo audio reaches 4 GiB after |
  |---|--:|--:|--:|
  | DSD256 | 169 MB | 508 MB | 25.3 min |
  | DSD512 | 339 MB | 1.02 GB | 12.7 min |
  | DSD1024 | 677 MB | 2.03 GB | 6.3 min |

  DSF and DFF hold files over 4 GiB, and the converter writes them. Some players read no file over 4 GiB, and a
  FAT32 drive cannot store one, so the converter prints a warning when the audio of an output is larger.
- **Conversion is slower.** On an AMD Ryzen 9 5950X, a stereo file converts to DSD512 at about 5 times real
  time and to DSD1024 at about 2.7 times ([conditions](quality.md#speed)).

**What you gain.** Measured on 23 December 2026 with order 6 and read at the level of the input,
the noise from 20 Hz to 20 kHz is −170.8 dBFS at DSD256, −179.8 at DSD512 and −180.5 at DSD1024. Up to 100 kHz
it is −89.8, −128.8 and −167.2 dBFS. The newer default at DSD256, `crfb-dsd256-h140`, has
−109.1 dBFS there. So the gain over DSD256 is above the audio band; inside the band all three are far below the noise
of any source ([Measured quality](quality.md#dsd512-and-dsd1024)).

**Which order.** Keep the default, order 6, or use 7 or 8. Order 5 misses one limit of the quality check at
DSD512: at the default gain its dynamic range up to 100 kHz is 109 dB, and the limit is 114 dB. At DSD1024
order 5 meets every limit.

## PCM output

`--rate pcm88`, `pcm176` or `pcm352` converts DSD64 to a 24-bit WAV file. The default gain is 0 dB. An output
larger than 4 GiB is written as RF64, which is the form of WAV for large files; smaller files are plain WAV.

## Memory

A conversion holds a fixed amount of audio between its threads, so memory does not grow with the length of a
file. A stereo conversion to DSD256 peaks at about 45 to 55 MiB, to DSD512 at about 75 to 105 MiB; six channels
need about three times that ([table](quality.md#memory-and-long-runs)). A tag of a DSF input that is larger
than 16 MiB is not copied.

## Damaged input: salvage mode

By default a damaged input is refused with an error. With `--salvage` the converter gets all the audio it can
from a file that ends early, for example after an interrupted copy:

- The file is converted up to its last good data, and the output ends there.
- Every gap is reported on stderr with its position, its length and its reason (`truncated` or `corrupt`).
  With `--json`, the done event carries `damaged` and `gaps`.
- The exit status is 3 when any file had a gap. A file that could not be converted at all still gives
  status 1.
- A whole file converts exactly as without `--salvage`.
- With `--salvage-note` and DSF output, the tag of a damaged file also gets a `salvage` note with the number
  of gaps, the samples missing per channel and the first gap. A tag copied from a DSF input is kept as it is,
  without the note.

Salvage handles DSF, DFF, WAV and FLAC files that end before the length they declare, and FLAC files with
damaged frames in the middle. A DSF file is cut at its last whole block (about 93 ms of DSD64); the others lose
less than 256 DSD bytes or 64 PCM frames at the end. A FLAC frame that fails its checksum becomes silence of
the same length, so everything after the damage is kept and the timing stays right. A good frame next to the
damage may be lost with it. DSF, DFF and WAV have no checksums, so damage inside their audio is not found, and
the file converts as it is.

## Troubleshooting

- **`dsd-upsample` is not found:** the folder that holds the command is not on your `PATH`, the list of
  folders where the system looks for commands. [Install](install.md) shows how to add it for each system.
- **`song.dsf: I/O error: No such file or directory (os error 2)`:** the input file does not exist under that
  name. Check the spelling, and put names with spaces in quotes.
- **`song.dsf: I/O error: cannot write out/song.dsf: ...`:** the output cannot be written, for example because its
  folder does not exist. Create the folder first.
- **`music: I/O error: Is a directory (os error 21)`:** an input is a folder. Name the files, for example `*.dsf`.
- **`--rate 64` is refused:** DSD64 output needs PCM input (WAV or FLAC).
- **`unsupported: PCM input at 32000 Hz`** (or another rate): PCM input must be at 44.1, 88.2, 176.4, 352.8, 48,
  96, 192 or 384 kHz. Convert other rates to one of these first.
- **`the DSF header declares 0 samples per channel, but its data chunk holds N bytes`:** the file's header is
  damaged. Nothing is converted, because the real length of the audio is unknown. Extract or download the file
  again.
- **`--jobs, --suffix and --json need --out-dir`:** these options are for batch mode.
- **`--tag is for single files, not --out-dir`:** tag files one at a time.
- **`--out-dir out: not a directory`:** the folder must exist. Create it first.
- **`DSD output needs a .dsf or .dff file (or --format)`**, **`PCM output needs a .wav file (or --format
  wav)`**: DSD rates write DSF or DFF, PCM rates write WAV.
- **A batch is refused before it starts:** two inputs would write the same output, or an output would replace
  an input. Use `--suffix` or another `--out-dir`.
- **`tone256.dsf exists and would be replaced`** (exit status 2): since 0.4.2 an existing output is replaced only
  with `--overwrite`. Nothing was written. The usual cause is a wildcard: `dsd-upsample --rate 256 *.dsf` in a
  folder with two files takes the second file as the output. Use `--out-dir` to convert several files. Do not
  add `--overwrite` to such a command: it would replace the second file. Version 0.4.1 and earlier replaced the
  file unless `--no-overwrite` was given.
- **A `.dsd-upsample-XXXXXX.part` file is left over:** the converter was killed, or Ctrl-C was pressed twice,
  before it could clean up. Delete the file. It is hidden: `ls -a` shows it.
- **Exit status 130:** Ctrl-C stopped the conversion, and unfinished outputs were removed.
- **Limited samples in the report:** see [The report](#the-report).

The exit status is 0 for success, 1 for a failed conversion, 2 for a mistake on the command line, 3 for a
salvaged file with gaps and 130 after Ctrl-C ([Options](options.md)).

If you find a fault, open an issue on [GitHub](https://github.com/dsd-toolbox/dsd-upsample-rs/issues) with the
line that `dsd-upsample --version` prints, the full command and the full message.
