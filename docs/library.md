# Library

How to use dsd-upsample from Rust. The full reference is on [docs.rs](https://docs.rs/dsd-upsample). For C, see
[C interface](c-api.md).

<!-- TODO-RELEASE: 0.4.0. This page describes the interface of 0.4.0. Until the release workflow has published
the crates, crates.io and docs.rs show 0.2.0, where convert_file_with takes an optional callback and there is
no dsd-dsp crate. Remove this comment when crates.io shows dsd-upsample 0.4.0. -->

## Add it

```sh
cargo add dsd-upsample
```

The crate needs Rust 1.83 or later. It has no optional features. The library and the command give the same
bytes for the same input and settings.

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

`Options::new` gives the defaults of the command: order 6, gain −6 dB, the `linear` filter. Set fields to change
them (`options.order = 7`). The structs and enums of the interface are `#[non_exhaustive]`, so build them with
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

**Other settings.** `Options::filter` takes a `FilterPreset`, `Options::modulator` a `ModulatorKind`,
`Options::room` a `Room` (from `Room::from_file`, `Room::from_files` or `Room::new`) in an `Arc`, and
`Options::salvage` turns on salvage mode for file conversions. The [user guide](user-guide.md) says what each
one does.

## Convert block by block

`Stream` converts input as it arrives, on the calling thread, and gives the same bytes as a file conversion
however the input is split:

```rust
use dsd_upsample::{InputFormat, Options, Output, Stream};

fn main() -> Result<(), dsd_upsample::Error> {
    let options = Options::new(Output::Dsd { mult: 128 });
    let mut stream = Stream::new(InputFormat::Pcm { rate: 44_100 }, 2, &options)?;
    let block = vec![0.0_f64; 441];
    let mut out = vec![Vec::new(), Vec::new()];
    stream.push_pcm_into(&[&block, &block], &mut out)?;
    // `out` now holds DSD bytes, most significant bit first, one vector per channel.
    out.iter_mut().for_each(Vec::clear);
    let samples = stream.finish(&mut |_last_bytes| Ok(()))?;
    println!("{samples} DSD samples per channel");
    Ok(())
}
```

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
