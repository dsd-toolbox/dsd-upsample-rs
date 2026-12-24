// SPDX-License-Identifier: MIT OR Apache-2.0
//! The examples of docs/library.md, as a program: convert a file to DSD256, then convert one
//! second of a 1 kHz tone block by block with a [`Stream`].
//!
//!     cargo run --release -p dsd-upsample --example convert_file -- in.dsf out.dsf

use dsd_upsample::dsd2pcm::prodash;
use dsd_upsample::{convert_file_with, InputFormat, Options, Output, Stream};
use std::path::Path;
use std::sync::atomic::AtomicBool;

// A stream may be moved to another thread, and its settings may be shared between threads.
fn assert_send<T: Send>() {}
fn assert_sync<T: Sync>() {}

fn main() -> Result<(), dsd_upsample::Error> {
    assert_send::<Stream>();
    assert_send::<Options>();
    assert_sync::<Options>();
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("usage: convert_file IN OUT");
        std::process::exit(2);
    }

    // A whole file. `convert_file` does the same without progress and cancel.
    let options = Options::new(Output::Dsd { mult: 256 });
    let cancel = AtomicBool::new(false);
    let report = convert_file_with(
        Path::new(&args[1]),
        Path::new(&args[2]),
        &options,
        &mut prodash::progress::Discard,
        &cancel,
    )?;
    println!(
        "{} Hz -> {} Hz, {:.2} s of audio",
        report.in_rate, report.out_rate, report.seconds
    );

    // Block by block: 44.1 kHz stereo PCM in, DSD128 bytes out. PCM samples are f64 with full
    // scale at +-1.0. The output lags the input by `delay()` DSD samples; `finish` hands back
    // the bytes that were held back, so the total is exact.
    let options = Options::new(Output::Dsd { mult: 128 });
    let mut stream = Stream::new(InputFormat::Pcm { rate: 44_100 }, 2, &options)?;
    println!("stream: the output lags by {} DSD samples", stream.delay());
    let tone: Vec<f64> = (0..44_100)
        .map(|n| 0.25 * (2.0 * std::f64::consts::PI * 1000.0 * n as f64 / 44_100.0).sin())
        .collect();
    let mut out = vec![Vec::new(), Vec::new()];
    let mut bytes = 0;
    for block in tone.chunks(441) {
        stream.push_pcm_into(&[block, block], &mut out)?;
        bytes += out[0].len();
        // A player sends `out` to its output here: one vector per channel, most significant
        // bit first. The first pushes give fewer bytes than later ones, because of the delay.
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
