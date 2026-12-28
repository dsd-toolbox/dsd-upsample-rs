[dsd-upsample-rs](../README.md) › [Documentation](README.md) › Options

# Options

Every option of the `dsd-upsample` command. Worked examples are in the
[user guide](user-guide.md).

## Synopsis

```sh
dsd-upsample IN OUT --rate 64|128|256|512|1024|pcm88|pcm176|pcm352 [options]
dsd-upsample IN... --out-dir DIR --rate ... [--format dsf|dff|wav] [--jobs N] [--suffix TEXT] [--json]
dsd-upsample gen OUT.dsf|OUT.dff [--rate 64|128|256] [--freq HZ] [--level DB] [--seconds S] [--channels N]
dsd-upsample gen OUT.wav [--fs HZ] [--freq HZ] [--level DB] [--seconds S] [--channels N] [--bits 16|24|32|f32|f64]
```

`dsd-upsample --help` (or `-h`) prints the same summary on stdout; `dsd-upsample --version`
(or `-V`) prints `dsd-upsample` and the version, such as `dsd-upsample 0.4.2`. `--list-filters` and `--list-modulators` print the registered filters and
modulators, one per line as name, a tab and a one-line description. All of them succeed
whatever else is on the command line. File names need not be valid UTF-8. `--` ends the
options: every argument after it is a file name, even one starting with `-`
(`dsd-upsample --rate 128 -- -take1.dsf out.dsf`). Options of the other mode are refused:
`--freq` on a conversion, or `--order` on `gen`, is a usage error, as is `--fs` or `--bits`
for a DSF or DFF test tone and `--rate` for a WAV one.

IN is DSF or DFF (DSD64, DSD128, DSD256), or WAV or FLAC at 44.1, 88.2, 176.4 or 352.8 kHz,
or at 48, 96, 192 or 384 kHz. No option selects the resampling of the 48 kHz family: it
is always the 147/160 filter of [resampler design](resampler-design.md) (stopband −244.6 dB
at the new rate's Nyquist frequency, ripple within ±5e-12 dB), and every option below applies after it as for the 44.1 kHz
family.

Every output is written to a hidden temporary `.dsd-upsample-XXXXXX.part` file next to it and renamed when the
conversion succeeds; a failure or Ctrl-C removes it. `gen` writes the same way, but Ctrl-C ends it
at once and can leave its temporary file.

| Exit status | Meaning |
|---|---|
| 0 | Success |
| 1 | A conversion or I/O error (an unreadable or invalid input, a write error, a file that appeared under OUT's name during the conversion); in batch mode, any file failed |
| 2 | A usage error: the command line is invalid (an unknown option, a value out of range, an output that is the input, an output that exists without `--overwrite`); nothing was converted |
| 3 | Converted with `--salvage`, but the input was damaged and has gaps (in batch mode: no file failed and at least one has gaps) |
| 130 | Interrupted: Ctrl-C, SIGTERM, or (on Unix) SIGHUP stopped a conversion before it finished; no "stopping" line is printed, and a second signal quits at once with status 130 (which may leave a temporary file). A signal after every conversion has finished changes nothing |

## Conversion

| Option | Meaning |
|---|---|
| `--rate 64\|128\|256\|512\|1024` | DSD64 (PCM input only), DSD128, DSD256, DSD512 or DSD1024 output. DSD512 and DSD1024 write 339 and 677 MB per stereo minute and few devices play them: see the [user guide](user-guide.md#dsd512-and-dsd1024). When the audio of an output is larger than 4 GiB, a warning says that some players and file systems cannot read the file |
| `--rate pcm88\|pcm176\|pcm352` | 24-bit PCM WAV output at 88.2, 176.4 or 352.8 kHz, from DSD64 |
| `--order 5..8` | Modulator order (default 6). DSD128 output accepts 5 to 7; DSD64, DSD256, DSD512 and DSD1024 accept 5 to 8. An accepted order clipped no modulator state on legal input in the 60 s [stability study](modulator-design.md#stability-study) (DSD512 and DSD1024: [their own 60 s runs](quality/dsd512-1024.md#stability)); order 8 at DSD128 did, so it is refused (exit status 2). At DSD512 order 5 misses one limit of the [quality check](quality/dsd512-1024.md), the dynamic range up to 100 kHz. Orders 7 and 8 lower the in-band noise but can overload on input above full scale; see [modulator design](modulator-design.md#orders-7-and-8) |
| `--gain DB` | Gain before the modulator: default -6 for DSD output, 0 for PCM. At 0 dB, PCM full scale is 0 dB SACD (50 % modulation), the reference level of Super Audio CD; at the default it is 6 dB lower (25 % modulation), and DSD input comes out 6 dB lower than it went in. The default leaves 6 dB of headroom, so that legal input is not limited: PCM true peaks up to +6 dBTP, and DSD up to 100 % modulation after the input filter ([design, Decisions](design.md#decisions)). A higher gain is the louder setting: for example `--gain -3` raises the signal 3 dB against the modulator's noise, and samples above the input limit are then limited and counted in the report |
| `--cutoff 30\|40\|wide` | DSD64 decimation filter: the 30, 40 or 80 kHz PCM filters (default for DSD output: a 140 dB Kaiser filter; for PCM output: 40). Against the default filter, they change the level of a 1 kHz tone by +0.0034 dB (30), -0.0026 dB (40) and -0.0009 dB (wide) |
| `--modulator crfb\|second-order\|crfb-dsd64-h144` | The modulator (default `crfb`, the modulator of every earlier release: the output is byte-identical to it). `second-order`: two integrators, noise transfer function (1 − z⁻¹)²; it ignores `--order`. `crfb-dsd64-h144`: DSD64 only, CRFB order 7 with audio-band zeros 0–20 kHz and H_inf 1.44; it ignores `--order`. DSD output only. `--list-modulators` lists the registered modulators with their sources; figures and input-bound note: [modulators](quality/modulators.md) |
| `--filter linear\|minimum\|apodizing\|long` | The filter of the audio band (default `linear`, the filter set of every earlier release: the output is byte-identical to it). `minimum`: the same magnitude response with minimum phase; `apodizing`: a gentle edge that removes the ringing of the source's own filter; `long`: a very steep edge with about eight times the taps. DSD output only, and not with `--cutoff`. How they differ and what they cost: [user guide](user-guide.md#filter-presets) |
| `--preset NAME\|FILE` | Settings from a built-in preset (`compact`, `reference`, `minimum-phase`, `apodizing`, `long-sinc`) or from a small text file, so that `--rate` becomes optional. A file has lines `key = value` with the keys `rate`, `filter`, `order`, `gain` and `limit`; empty lines and lines starting with `#` are ignored; a file is at most 4096 bytes. An option on the command line overrides the preset's value. See the [user guide](user-guide.md#saved-settings-presets) |
| `--room FILE` | Room correction: applies an impulse response (WAV or FLAC, as REW, Acourate and rePhase export it; up to 6 channels and 131072 taps) before the modulator. DSD output only. Mono for every channel, one channel per channel of the music, or repeat the option, one mono file per channel in channel order. The filter's rate must be 44.1, 88.2, 176.4 or 352.8 kHz and at or above the input's (DSF and DFF input: 352.8 kHz only); any other is refused. Its delay is removed. See the [user guide](user-guide.md#room-correction) |
| `--dither` | TPDF dither before the modulator |
| `--limit FRACTION` | Modulator input limit, default 0.51 (0.17 dB above 0 dB SACD; [modulator design](modulator-design.md#input-limit)). The stability results hold at the default; a higher limit lets more through to the modulator and can make it clip its states |
| `--bound clip\|hard\|soft` | How input above `--limit` is held before the CRFB loop: `clip` (default, hard clip to `±limit`, byte-identical to earlier releases), `hard` (short pullback ceiling below `--limit` for 1 ms), or `soft` (per-channel gain-reduction limiter holding peaks below `--limit` for 1 ms with a 10 ms exponential release time constant, reaching exact `1.0` after about 207 ms). A channel that stays within `±limit` produces identical bytes under all three; after an excursion, in-range samples are also reduced during hold and release. Wideband input just below `--limit` never triggers the bound and can still clip states on high-order loops; DSD output and `crfb` or `crfb-dsd64-h144` only |
| `--tag KEY=VALUE` | ID3v2 tag in DSF output, repeatable, replacing the source's: title, artist, album, albumartist, track, disc, date, genre, composer, comment, or any other key (stored as a user text frame); single files only |
| `--format dsf\|dff\|wav` | Container, regardless of OUT's name |
| `--overwrite` | Replace an existing OUT. Without it, an OUT that exists is refused with exit status 2 before anything is written, naming the likely cause (a wildcard such as `*.dsf` that matched several files makes the last one the OUT) and the right command (`--out-dir`). The input is never replaced, with or without this option (same file, hard link or symlink), nor is a `--room` or `--preset` file. With `--out-dir` every output is checked first; with `gen` the same holds |
| `--no-overwrite` | The default, accepted for scripts written for 0.4.1 and earlier: an existing OUT is refused, including one that appears during the conversion. With `--overwrite` it is a usage error |
| `--salvage` | Salvage mode: convert as much audio as can be read from a damaged input instead of refusing it ([user guide](user-guide.md#damaged-input-salvage-mode)). Exit status 3 means converted, with gaps |
| `--salvage-note` | With `--salvage` and DSF output: a damaged file's tag also gets a `salvage` note (a user text frame) with the number of gaps, the samples missing per channel and the first gap, added to the `--tag` values or written alone ([user guide](user-guide.md#damaged-input-salvage-mode)). Without `--salvage` it is a usage error (exit status 2) |
| `--single-thread` | Run each conversion on one thread, instead of two threads per channel (front end and modulator). The output is identical; it takes longer. In batch mode `--jobs` still runs several files at a time |

## Batch mode

| Option | Meaning |
|---|---|
| `--out-dir DIR` | Convert every IN to `DIR/<name><suffix>.<format>` (format default: DSF, or WAV for PCM rates); DIR must exist |
| `--jobs N` | Files converted at a time (default: CPU threads / 4) |
| `--suffix TEXT` | Text between the name and the extension; no path separators |
| `--json` | One JSON object per line on stdout: progress and done events; a done event carries the output length, the `limited`, `clipped`, `resets` and `clamped` totals, `damaged` and `gaps` with `--salvage`, and `warning` when present ([fields](user-guide.md#follow-progress-from-another-program)) |

`--jobs`, `--suffix` and `--json` need `--out-dir`.

## Test signals (`gen`)

| Option | Meaning |
|---|---|
| `--rate 64\|128\|256` | DSD rate of a DSF or DFF test tone (default 64) |
| `--fs HZ` | Sample rate of a WAV test tone (default 44100) |
| `--freq HZ` | Tone frequency, a whole number (default 1000) |
| `--level DB` | Level: dB re 0 dB SACD for DSD, dBFS for WAV (default -6). DSD tones go up to +3.1 dB SACD, the Super Audio CD peak level; a higher level is refused. Up to 0 dB SACD the tone comes from the order-7 modulator; above it from a second-order modulator, which is stable at that level and has more noise in the audio band (72 dB below a 1 kHz tone at DSD64, 87 dB at DSD128, 102 dB at DSD256) |
| `--seconds S` | Length in seconds (default 5) |
| `--channels N` | Channel count (default 2) |
| `--bits 16\|24\|32\|f32\|f64` | WAV sample format (default 24) |
| `--overwrite` | Replace an existing OUT. Without it, an OUT that exists is refused with exit status 2, and a file that appears under that name while the tone is written is kept (exit status 1) |
| `--no-overwrite` | The default, accepted for scripts. With `--overwrite` it is a usage error |

## See also

- [User guide](user-guide.md)
- [Measurements](measurements.md): what the gain, limit and order do to the output
- [Design](design.md): the processing chain behind the options
- [C interface](c-api.md): the same settings from C

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
