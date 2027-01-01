# Passages of real music

Test tones show a fault of a modulator precisely. They do not show what music does to it: long loud bass, dense
treble, minutes of near silence. `passages.py` measures two builds of the converter on the same passages of real
recordings and shows the difference. The same passages are used every time.

## With free recordings

On Linux, with Python 3.11 or later and about 300 MB of disk space, from the repository:

```sh
cargo build --release --locked -p dsd-upsample-cli
python3 -m venv target/venv && target/venv/bin/pip install numpy scipy soundfile
target/venv/bin/python tools/passages/passages.py fetch tools/passages/wanted-free.json --music target/music
target/venv/bin/python tools/passages/passages.py run tools/passages/free.json --music target/music \
    --base "target/release/dsd-upsample --order 6" --new "target/release/dsd-upsample" --rate 64 --out target/passages
```

`--base` is the reference, normally the build of `main` with its defaults. `--new` is the change. Each is a
program with its options in one string. The result is `results.md` (a table) and `results.json` (all figures).
`--only ID,ID` measures some of the passages, so that a long list can be spread over several computers.

| Exit status | Meaning |
|---|---|
| 0 | Every passage was measured |
| 1 | The new build clips states or resets more often than the reference on at least one passage |
| 2 | A passage could not be measured, or all were left out; the table says why |

No limit is set for the noise figures. Whether a difference is good enough is decided in the change that causes it.

## With your own recordings

1. Write a list like [`wanted-own.json`](wanted-own.json): for each passage what it tests, parts of the path that
   the recording must contain, the measure, and the length in seconds. The keys are in the next table.
2. Let the tool choose the passages:
   `passages.py choose WANTED.json --music FOLDER --out LIST.json`. It reads FLAC, WAV and DSF, no SACD images.
   Exit status 2: at least one wish has no recording; the message says how many files hold each of its words.
3. Measure: `passages.py run LIST.json --music FOLDER ...`, as above.

| Key | Meaning |
|---|---|
| `match` | Words the path must hold, all of them. A list inside the list: any one of these is enough. Case, accents and punctuation do not count, whole words do |
| `not` | Words the path must not hold, for example `live` |
| `rate` | Only files with this sample rate in Hz: tells apart versions of an album |
| `part` | `[from, to]` in seconds: choose inside this part of the recording. Below zero counts from the end, `null` is the end |

A result with the project's own list is complete only when `choose` ends with 0 and both `--rate 64` and
`--rate 128` were run: passages from an SACD are measured at DSD128 and higher only.

The music folder is only read. A passage is cut into a temporary folder (`--tmp`) and removed after it is
measured. The results hold figures and the list of passages (file, start, length), and no audio.

## How a passage is chosen

| Measure | The passage has |
|---|---|
| `bass` | the highest mean level from 20 to 80 Hz |
| `treble` | the highest mean level above 10 kHz |
| `loud` | the highest mean level |
| `quiet` | the lowest mean level, with at most a tenth of digital black |
| `step` | the largest rise from the 10 s before a moment to the 3 s after it |
| `black` | exact zeros before, between and after the first and the last seconds of the recording: a gap between two songs, made with a known length. PCM only |
| `fade` | as `loud`; then the last two thirds are faded evenly to −120 dB and end in exact zeros. A recording has the noise of its room, a computed fade has none. PCM only |

## What is measured

Both the source and the DSD output are brought to 352.8 kHz, the output with the reference decoder in
[`../measure`](../measure). The source is then shifted and scaled until it fits the output best. What is left is
the error. For the fit both ends are faded, because the clicks at the start and the stop of a DSD stream would pull the
delay. All levels are at the input, in dBFS of the source, so a different gain does not look like less noise.
With two channels, the worse one counts. Half a second at each end is not judged.

| Column | Meaning |
|---|---|
| Error, audible band | mean error up to 20 kHz over the whole passage (flat to 19.5 kHz) |
| Worst 50 ms | the same for the worst 50 ms: a reset or a step shows here |
| Quiet parts | error up to 20 kHz, and output from 20 to 50 and 50 to 100 kHz, in the quietest tenth of the passage |
| Digital black | the same where the source is exactly zero, from 0.2 s after the last sound |
| Source there | what the source itself holds in the quiet parts from 20 to 50 and 50 to 100 kHz, as far as its sample rate goes |
| Peak | the highest peak of the output below 20 kHz |
| Limited, Clipped, Resets | the converter's own counters |

Good to know:

- From 20 to 100 kHz the figures hold the output as it is, with any music in that band. The difference between
  two builds is not affected as long as the noise is louder than the music there: compare with "Source there".
- The comparison itself adds an error of about −150 dBFS (`passages.py selftest` prints it). The filter of the
  converter is part of the error, so compare builds that use the same `--filter`.
- A DSD64 source is converted to DSD128 and higher only. At `--rate 64` its passages are left out, and the table
  says so.

## The free recordings

`fetch` downloads them from the Internet Archive and Wikimedia Commons and checks each file. They are not part of
this repository.

| Recording | By | Licence |
|---|---|---|
| [Grieg, Peer Gynt, In the Hall of the Mountain King](https://commons.wikimedia.org/wiki/File:Grieg_-_Peer_Gynt_Suite_No._1%2C_Op._46_-_IV._In_the_Hall_of_the_Mountain_King_%28Musopen_Symphony%29.flac) | Musopen Symphony | Public domain |
| [Grieg, Peer Gynt, The Death of Aase](https://commons.wikimedia.org/wiki/File:Grieg_-_Peer_Gynt_Suite_No._1%2C_Op._46_-_II._The_Death_of_Aase_%28Musopen_Symphony%29.flac) | Musopen Symphony | Public domain |
| [Bach, Goldberg Variations, Aria da capo](https://archive.org/details/OpenGoldbergVariations) | Kimiko Ishizaka, Open Goldberg Variations | CC0 1.0 |
| [Bassdown](https://archive.org/details/sicmon017) | Sean Devine | CC BY-SA 4.0 |
| [Nfamoudou-Boudougou, track 9](https://archive.org/details/hr038) | Breuss Arrizabalaga Quintet | Public domain |
| [Unrestrained](https://archive.org/details/decent) | Scrap Heap | Public domain |
| [From Hell](https://archive.org/details/OMR002) | Balthasar | CC BY 3.0 |

There is no solo violin, no DSD recording and no full orchestra that enters suddenly among them.
