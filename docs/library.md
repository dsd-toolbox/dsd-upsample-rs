# Library

How to use dsd-upsample from Rust. The full reference is on [docs.rs](https://docs.rs/dsd-upsample). For C, see
[C interface](c-api.md).

## Add it

```sh
cargo add dsd-upsample
```

The crate needs Rust 1.83 or later (the command line program needs 1.85). It has no optional features. The
licence is MIT OR Apache-2.0. The library and the command give the same bytes for the same input and settings.

## Convert a file

```rust
use dsd_upsample::{convert_file, Options, Output};
use std::path::Path;

fn main() -> Result<(), dsd_upsample::Error> {
    let options = Options::new(Output::Dsd { mult: 256 });
    let report = convert_file(Path::new("in.dsf"), Path::new("out.dsf"), &options)?;
    println!("{} Hz -> {} Hz", report.in_rate, report.out_rate);
    Ok(())
}
```

`Options::new` gives order 6, gain −6 dB and the `linear` filter, the defaults of the command at DSD512 and DSD1024.
At DSD64, DSD128 and DSD256 the command uses other modulators ([why](quality.md#decisions)). For the same bytes at DSD64, set
`options.modulator = ModulatorKind::CrfbDsd64H144` and, for input above 48 kHz,
`options.input_bound = modulator::InputBound::default_soft(64, DEFAULT_INPUT_LIMIT)`. At DSD128, set
`ModulatorKind::CrfbDsd128H144` and, for every input, `InputBound::default_soft(128, DEFAULT_INPUT_LIMIT)`. At DSD256 it is
`ModulatorKind::CrfbDsd256H140` and `InputBound::default_soft(256, DEFAULT_INPUT_LIMIT)`. With
`ModulatorKind::Search4N9` (DSD64 and DSD128 only) use `InputBound::default_soft`, with 64 or 128, for every input. Set fields to change the
defaults (`options.order = 7`). The structs and enums of the interface are `#[non_exhaustive]`, so build them with
their constructors and keep a wildcard arm in a `match`.

| Function | Use |
|---|---|
| `convert_file` | One file to one file |
| `convert_file_with` | The same, with progress and a cancel flag |
| `convert_file_to` | The same, with a `FileOutput`: the container, tags, no overwrite, a salvage note |
| `convert`, `convert_with` | From an opened `Input` to a sink of your own that implements `DsdWrite` |
| `open_input` | Open a DSF, DFF, WAV or FLAC file as an `Input` |

**Progress and cancel.** The `_with` functions and `convert_file_to` take `&mut impl prodash::Progress` and
`&AtomicBool`. The progress gets the output samples per channel as its maximum and the samples written so far.
When the flag is set, the conversion stops with `Error::Cancelled`. `prodash` is re-exported as
`dsd_upsample::dsd2pcm::prodash`. For neither, pass `&mut prodash::progress::Discard` and
`&AtomicBool::new(false)`.

**Errors.** Every function returns `dsd_upsample::Error`, with these variants: `Io` (reading or writing
failed), `Format` (the input is not a valid file of its kind), `Unsupported` (valid, but not supported, for
example an input rate), `InvalidArgument` (a setting is out of range) and `Cancelled`. The enum is
`#[non_exhaustive]`.

**The output file.** A file conversion writes to a hidden temporary file next to the output and renames it at
the end. After an error or a cancel, no output and no temporary file are left; this was tried with the command
on a cut-off input and with Ctrl-C.

**Threads.** A file conversion runs each channel on two threads of its own. Set
`options.threads = false` to convert on the calling thread; the bytes are the same. `Options` is `Send` and
`Sync`, and a `Stream` is `Send`: it can move to another thread and is used by one thread at a time. The
example program checks both when it is compiled.

**Other settings.** `Options::filter` takes a `FilterPreset`, `Options::modulator` a `ModulatorKind`,
`Options::input_bound` a `modulator::InputBound` (the command's `--bound`),
`Options::room` a `Room` (from `Room::from_file`, `Room::from_files` or `Room::new`) in an `Arc`, and
`Options::salvage` turns on salvage mode for file conversions. The [user guide](user-guide.md) says what each
one does.

## Convert block by block

`Stream` converts input as it arrives, on the calling thread, and gives the same bytes as a file conversion
however the input is split:

```rust
use dsd_upsample::{InputFormat, Options, Output, Stream};

fn main() -> Result<(), dsd_upsample::Error> {
    // 44.1 kHz stereo PCM in, DSD128 bytes out.
    let options = Options::new(Output::Dsd { mult: 128 });
    let mut stream = Stream::new(InputFormat::Pcm { rate: 44_100 }, 2, &options)?;
    println!("stream: the output lags by {} DSD samples", stream.delay());

    // One second of a 1 kHz tone. PCM samples are f64, with full scale at +-1.0.
    let tone: Vec<f64> = (0..44_100)
        .map(|n| 0.25 * (2.0 * std::f64::consts::PI * 1000.0 * n as f64 / 44_100.0).sin())
        .collect();
    let mut out = vec![Vec::new(), Vec::new()];
    let mut bytes = 0;
    for block in tone.chunks(441) {
        stream.push_pcm_into(&[block, block], &mut out)?;
        bytes += out[0].len();
        // A player sends `out` to its output here: one vector per channel,
        // most significant bit first.
        out.iter_mut().for_each(Vec::clear);
    }
    // The end of the input. The closure gets the last bytes: a player must send them too.
    let samples = stream.finish(&mut |last| {
        bytes += last[0].len();
        Ok(())
    })?;
    println!("stream: {samples} DSD samples per channel in {bytes} bytes");
    Ok(())
}
```

It prints `stream: the output lags by 13869 DSD samples` and
`stream: 5644800 DSD samples per channel in 705600 bytes`.

- **Delay.** The stream holds back `delay()` output samples, the delay of its filters (60 more with `search4-n9`), so that the output
  starts at the same instant as the input. The first pushes therefore give fewer bytes than later ones, and
  `finish` hands back the rest. A push of 441 frames at 44.1 kHz gives 7056 bytes for each channel at DSD128
  once the delay has passed.
- **The end.** `finish` returns the number of DSD samples per channel and passes the last bytes to its
  closure. If you drop them, the end of the audio is missing. `finish_exact` is for DSD input whose last byte
  is partly padding.
- **Seek.** `reset()` starts the stream over, as after a seek. It allocates, so call it from the control
  thread and not from the audio thread.
- **DSD input.** `InputFormat::Dsd` with `push_dsd_into` takes DSD bytes, most significant bit first.
- **Errors.** If the closure of `push_pcm`, `push_dsd` or `finish` returns an error, that output is lost and
  every later call fails: make a new stream.

Both examples are compiled and run as one program,
[`crates/dsd-upsample/examples/convert_file.rs`](../crates/dsd-upsample/examples/convert_file.rs).

**For a real-time thread.** Build the stream off the audio thread. `push_pcm_into` and `push_dsd_into` borrow
the input and append to vectors that you own. After the first pushes have grown the buffers to the size of a
push, a push does not allocate, takes no lock and does no I/O; tests count the allocations
(`tests/stream_alloc.rs`). `last_push_time` and `worst_push_time` report how long pushes took. Whether a stream
keeps up with playback depends on the output rate and the processor: one thread converts one channel to DSD512
at about 3 times real time on a Ryzen 9 5950X and to DSD1024 at about 1.6 times ([conditions](quality.md#speed)). `Stream::new_channel` makes a
one-channel stream for a caller that runs each channel on its own thread.

## Golden hashes

Within one release the output for the same input and options is the same on every system
([where this is tested](quality.md#the-same-bytes-on-every-system)). Between releases it may change, and the
[changelog](../CHANGELOG.md) lists each change.

- `dsd_upsample::engine_id()` returns `dsd-upsample/X.Y.Z`. Use it in the key of a cache of converted audio.
- `cargo run --release -p dsd-upsample --example golden` prints SHA-256 hashes of conversions at the default
  settings, of built-in test tones or of files you name. Pin them in your own tests to notice a change.

## The dsd-dsp crate

`dsd-dsp` is the signal-processing core as a crate of its own: the filters, the rate change, the modulators,
FFT convolution with a filter of your own, and dither. It does no I/O and knows no file format. Use it when a
program needs these parts without the file conversion. `dsd-upsample` re-exports its modules `modulator`,
`preset` and `registry`.

- Take the same version of `dsd-dsp` and `dsd-upsample`. They are published together.
- After construction, a process call of a stage does not allocate once the buffers have their working size
  (`tests/no_alloc.rs` checks it).
- Not stable yet, and open to change in the next 0.x version: `registry::Entry`, `registry::Kind`, the traits
  `RateFilter` and `BitModulator`, and `modulator::SecondOrder`. Items marked `#[doc(hidden)]` are not part of
  the interface.

## Versions

The crates follow Semantic Versioning. Before 1.0, a minor version (0.x) may change the interface; a patch
version does not. Types of [dsd2pcm](https://github.com/dsd-toolbox/dsd2pcm-rs) appear in the interface
(`Input`, `DsdRead`, `DsdWrite`, `PcmRead`, `Output::Pcm`, `Options::cutoff`), so a breaking dsd2pcm release is
a new minor version of this crate. `dsd_upsample::dsd2pcm` is that crate, re-exported.
