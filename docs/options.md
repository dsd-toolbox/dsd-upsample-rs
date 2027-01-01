# Options

Every option of the `dsd-upsample` command. Examples are in the [user guide](user-guide.md). A test compares
this page with the command's help text, so an option cannot be in one and missing in the other.

## Synopsis

```
dsd-upsample IN OUT --rate 64|128|256|512|1024|pcm88|pcm176|pcm352 [options]
dsd-upsample IN... --out-dir DIR --rate ... [--format dsf|dff|wav] [--jobs N] [--suffix TEXT] [--json]
dsd-upsample gen OUT.dsf|OUT.dff [--rate 64|128|256] [--freq HZ] [--level DB] [--seconds S] [--channels N]
dsd-upsample gen OUT.wav [--fs HZ] [--freq HZ] [--level DB] [--seconds S] [--channels N] [--bits 16|24|32|f32|f64]
```

IN is DSF or DFF (DSD64, DSD128, DSD256), or WAV or FLAC at 44.1, 88.2, 176.4 or 352.8 kHz, or at 48, 96, 192
or 384 kHz. File names need not be valid UTF-8. An option and its value can be written as `--rate 256` or
`--rate=256`. `--` ends the options: every argument after it is a file name, even one that starts with `-`
(`dsd-upsample --rate 128 -- -take1.dsf out.dsf`). Options of the other mode are refused: `--freq` on a
conversion, or `--order` on `gen`, is a usage error.

Every output is written to a hidden temporary file next to it (`.dsd-upsample-XXXXXX.part`) and renamed when
the conversion succeeds. A failure or Ctrl-C removes it. `gen` writes the same way, but Ctrl-C ends it at once
and can leave its temporary file.

## Information

| Option | Meaning |
|---|---|
| `--help`, `-h` | Print the help text on stdout |
| `--version`, `-V` | Print `dsd-upsample` and the version |
| `--list-filters` | Print the filters of `--filter`, one per line: name, a tab, a description |
| `--list-modulators` | Print the modulators of `--modulator` in the same form |

Each of them succeeds whatever else is on the command line.

## Conversion

| Option | Meaning |
|---|---|
| `--rate 64\|128\|256\|512\|1024` | DSD64 (from PCM input only), DSD128, DSD256, DSD512 or DSD1024 output. DSD512 and DSD1024 write 339 and 677 MB per stereo minute, and few devices play them: see the [user guide](user-guide.md#dsd512-and-dsd1024). When the audio of an output is larger than 4 GiB, a warning says that some players and file systems cannot take the file |
| `--rate pcm88\|pcm176\|pcm352` | 24-bit PCM WAV output at 88.2, 176.4 or 352.8 kHz, from DSD64 input |
| `--order 5..8` | Modulator order of `crfb` (default 6; at `--rate 64`, `128` and `256` without this option the default is [another modulator](user-guide.md#modulators)). DSD128 output accepts 5 to 7; the other rates accept 5 to 8. Order 8 at DSD128 clipped modulator states on a legal test signal, so it is refused (exit status 2). At DSD512 order 5 misses one limit of the [quality check](quality.md#dsd512-and-dsd1024), the dynamic range up to 100 kHz. Orders 7 and 8 lower the noise in the audio band but can overload on input above full scale |
| `--gain DB` | Gain before the modulator: default −6 for DSD output, 0 for PCM output. At 0 dB, full scale of a PCM file is 0 dB SACD (50 % modulation), the reference level of Super Audio CD. The default leaves 6 dB of headroom, so that PCM true peaks up to +6 dBTP and DSD up to 100 % modulation are not limited ([why](quality.md#decisions)). A higher gain is louder: samples above the input limit are then limited and counted in the report |
| `--limit FRACTION` | Input limit of the modulator as a fraction of full modulation, default 0.51 (0.17 dB above 0 dB SACD). The stability results hold at the default. A higher limit lets more through to the modulator and can make it overload |
| `--bound clip\|hard\|soft` | How input above `--limit` is held. The default is `clip`; for `crfb-dsd128-h144`, `crfb-dsd256-h140`, `crfb-dsd64-o8` and `search4-n9`, and for `crfb-dsd64-h144` from input above 48 kHz, it is `soft`. `clip` cuts it at the limit. `hard` lowers the ceiling to 80 % of the limit for 1 ms after a sample above the limit. `soft` lowers the gain so that peaks stay at 80 % of the limit, holds that for 1 ms and returns to the full gain in about 207 ms. A channel that never goes above the limit gives the same bytes with all three; after a sample above it, `hard` and `soft` also change samples below the limit for that time. Input just below the limit does not trigger it and can still overload a modulator of high order. DSD output only, and not with `second-order` |
| `--filter linear\|minimum\|apodizing\|long` | The filter of the audio band (default `linear`). DSD output only, and not with `--cutoff`. See the [user guide](user-guide.md#filter-presets) |
| `--modulator crfb\|second-order\|crfb-dsd64-h144\|crfb-dsd128-h144\|crfb-dsd256-h140\|crfb-dsd64-o8\|search4-n9` | The modulator. When neither `--order` nor `--limit` is given, the default is `crfb-dsd64-h144` at `--rate 64`, `crfb-dsd128-h144` at `--rate 128` and `crfb-dsd256-h140` at `--rate 256`. Otherwise it is `crfb`. `second-order` has far more noise in the audio band. `crfb-dsd64-h144` is for DSD64 output only, `crfb-dsd128-h144` for DSD128 output only and `crfb-dsd256-h140` for DSD256 output only; all three have less noise in the audio band than `crfb` of order 6. `crfb-dsd64-o8`, for DSD64 output only, has less noise in the audio band than the default and more from 20 to 50 kHz. `search4-n9`, for DSD64 and DSD128 output only, has the least noise up to 100 kHz there; a conversion takes 2.1 to 2.5 times as long. All but `crfb` ignore `--order`. DSD output only. See the [user guide](user-guide.md#modulators) |
| `--cutoff 30\|40\|wide` | For DSD64 input: use the 30, 40 or 80 kHz filter of PCM output as the first stage, in place of the default 140 dB filter. For PCM output: choose the filter (default 40). With DSD output these filters raise the noise in the audio band ([figures](quality.md#dsd64-input-filter)) |
| `--preset NAME\|FILE` | Settings from a built-in preset (`compact`, `reference`, `minimum-phase`, `apodizing`, `long-sinc`) or from a small text file; `--rate` is then optional. An option on the command line overrides the preset. See the [user guide](user-guide.md#saved-settings-presets) |
| `--room FILE` | Room correction: apply an impulse response (WAV or FLAC, up to 6 channels and 131072 taps) before the modulator. DSD output only. Repeat the option to give one mono file per channel. See the [user guide](user-guide.md#room-correction) |
| `--dither` | Add TPDF dither (±1 LSB at 24 bits) before the modulator |
| `--tag KEY=VALUE` | ID3v2 tag in DSF output, repeatable, in place of the source's tag: `title`, `artist`, `album`, `albumartist`, `track`, `disc`, `date`, `genre`, `composer`, `comment`, or any other key (stored as a user text frame). Single files only |
| `--format dsf\|dff\|wav` | The output format, whatever the output file is called |
| `--overwrite` | Replace an existing output. Without it, an output that exists is refused with exit status 2 before anything is written; with `--out-dir` every output is checked first. The input and the `--room` and `--preset` files are never replaced, not even with this option |
| `--no-overwrite` | The default since 0.4.2, still accepted for older scripts: an existing output is refused, also one that appears during the conversion (exit status 1). Together with `--overwrite` it is a usage error |
| `--salvage` | Convert as much audio as can be read from a damaged input instead of refusing it ([user guide](user-guide.md#damaged-input-salvage-mode)). Exit status 3 means converted, with gaps |
| `--salvage-note` | With `--salvage` and DSF output: write a `salvage` note into the tag of a damaged file. Without `--salvage` it is a usage error |
| `--single-thread` | Run each conversion on one thread instead of two threads per channel. The output is identical; it takes longer. In batch mode `--jobs` still runs several files at a time |

## Batch mode

| Option | Meaning |
|---|---|
| `--out-dir DIR` | Convert every input to `DIR/<name><suffix>.<format>` (format: DSF, or WAV for PCM rates). DIR must exist |
| `--jobs N` | Files converted at a time (default: CPU threads divided by 4) |
| `--suffix TEXT` | Text between the name and the extension; no path separators |
| `--json` | One JSON object per line on stdout: progress events and one done event per file ([fields](user-guide.md#follow-progress-from-another-program)) |

`--jobs`, `--suffix` and `--json` need `--out-dir`.

## Test signals (`gen`)

`dsd-upsample gen` writes a sine tone as DSF, DFF or WAV.

| Option | Meaning |
|---|---|
| `--rate 64\|128\|256` | DSD rate of a DSF or DFF tone (default 64) |
| `--fs HZ` | Sample rate of a WAV tone (default 44100) |
| `--freq HZ` | Tone frequency, a whole number (default 1000) |
| `--level DB` | Level (default −6): dB re 0 dB SACD for DSD, dBFS for WAV. DSD tones go up to +3.1 dB SACD, the peak level of Super Audio CD; a higher level is refused. Above 0 dB SACD the tone comes from a second-order modulator, which has more noise in the audio band |
| `--seconds S` | Length in seconds (default 5) |
| `--channels N` | Channel count (default 2) |
| `--bits 16\|24\|32\|f32\|f64` | WAV sample format (default 24) |
| `--overwrite` | Replace an existing output. Without it, an output that exists is refused with exit status 2, and a file that appears under that name while the tone is written is kept (exit status 1) |
| `--no-overwrite` | The default, accepted for scripts. Together with `--overwrite` it is a usage error |

## Exit status

| Status | Meaning |
|---|---|
| 0 | Success |
| 1 | A conversion or I/O error (an unreadable or invalid input, a write error, a file that appeared under the output's name during the conversion); in batch mode, any file failed |
| 2 | A usage error: the command line is invalid, or an output exists and `--overwrite` is not given; nothing was converted |
| 3 | Converted with `--salvage`, but the input was damaged and has gaps (in batch mode: no file failed and at least one has gaps) |
| 130 | Interrupted: Ctrl-C, SIGTERM or (on Unix) SIGHUP stopped a conversion before it finished. Unfinished outputs are removed. A second signal quits at once and may leave a temporary file |
