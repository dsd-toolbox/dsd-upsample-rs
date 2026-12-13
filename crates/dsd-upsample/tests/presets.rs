// SPDX-License-Identifier: MIT OR Apache-2.0
//! Filter presets: validation, golden hashes (the same on every platform) and the facts
//! that make them different filters.
//!
//! The golden SHA-256 values hold in debug and release builds and on x86_64 and aarch64; a
//! change to them is a change to the output and must be deliberate.

use dsd_upsample::dsd2pcm::dsf::{DsfReader, DsfWriter};
use dsd_upsample::dsd2pcm::wav::{WavFormat, WavReader};
use dsd_upsample::dsd2pcm::Input;
use dsd_upsample::testsignal::{self, Sine};
use dsd_upsample::{convert, FilterPreset, Options, Output};
use sha2::{Digest, Sha256};
use std::io::Cursor;

fn sine() -> Sine {
    Sine {
        freq: 1000,
        level_db: -6.0,
        seconds: 0.05,
        channels: 2,
    }
}

fn hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

fn dsd_in(mult: u32) -> Input {
    let s = sine();
    let mut w = DsfWriter::new(Cursor::new(Vec::new()), 2, 44_100 * mult, None).unwrap();
    testsignal::write_dsd_to(&mut w, mult, &s).unwrap();
    let r = DsfReader::new(Cursor::new(w.into_inner().into_inner())).unwrap();
    Input::Dsd(Box::new(r))
}

fn pcm_in(fs: u32) -> Input {
    let wav = testsignal::write_wav_to(Cursor::new(Vec::new()), fs, WavFormat::I24, &sine())
        .unwrap()
        .into_inner();
    Input::Pcm(Box::new(WavReader::new(Cursor::new(wav)).unwrap()))
}

fn run(input: Input, out_mult: u32, filter: FilterPreset) -> Vec<u8> {
    let mut o = Options::new(Output::Dsd { mult: out_mult });
    o.filter = filter;
    let mut w = DsfWriter::new(Cursor::new(Vec::new()), 2, 44_100 * out_mult, None).unwrap();
    let rep = convert(input, &mut w, &o).unwrap();
    assert!(
        rep.counters.iter().all(|k| k.limited == 0 && k.resets == 0),
        "{filter}: {:?}",
        rep.counters
    );
    w.into_inner().into_inner()
}

/// Input kinds: DSD64, DSD256 and PCM at 44.1, 88.2, 176.4, 352.8 and 48 kHz, to DSD128.
const INPUTS: &[&str] = &[
    "dsd64", "dsd256", "pcm44k", "pcm88k", "pcm176k", "pcm352k", "pcm48k",
];

fn input(name: &str) -> Input {
    match name {
        "dsd64" => dsd_in(64),
        "dsd256" => dsd_in(256),
        "pcm44k" => pcm_in(44_100),
        "pcm88k" => pcm_in(88_200),
        "pcm176k" => pcm_in(176_400),
        "pcm352k" => pcm_in(352_800),
        _ => pcm_in(48_000),
    }
}

/// `<input>-<filter>` to the golden SHA-256 of the DSD128 DSF output. Linear phase is not
/// listed: its hashes are the crate's existing goldens (`pipeline.rs`).
const GOLDEN: &[(&str, &str)] = &[];

#[test]
fn golden_hashes_per_preset() {
    let mut fails = Vec::new();
    for name in INPUTS {
        let linear = hex(&run(input(name), 128, FilterPreset::Linear));
        for f in [
            FilterPreset::Minimum,
            FilterPreset::Apodizing,
            FilterPreset::Long,
        ] {
            let h = hex(&run(input(name), 128, f));
            let key = format!("{name}-{f}");
            if *name == "pcm352k" {
                // 352.8 kHz PCM has no stage a preset replaces
                assert_eq!(h, linear, "{key}");
                continue;
            }
            assert_ne!(h, linear, "{key} must differ from linear phase");
            match GOLDEN.iter().find(|(n, _)| *n == key) {
                Some((_, g)) if *g == h => {}
                Some((_, g)) => fails.push(format!("golden FAILED: {key}: got {h}, golden {g}")),
                None => fails.push(format!("golden FAILED: {key}: no golden, got {h}")),
            }
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

/// The default and an explicit linear preset are the same bytes.
#[test]
fn default_is_linear() {
    assert_eq!(
        Options::new(Output::Dsd { mult: 128 }).filter,
        FilterPreset::Linear
    );
    for name in ["dsd64", "pcm44k"] {
        assert_eq!(
            run(input(name), 128, FilterPreset::default()),
            run(input(name), 128, FilterPreset::Linear)
        );
    }
}

#[test]
fn presets_are_refused_where_they_do_not_apply() {
    let mut o = Options::new(Output::Pcm(
        dsd_upsample::dsd2pcm::decimator::PcmRate::Hz88200,
    ));
    o.filter = FilterPreset::Long;
    assert!(o.validate().is_err());
    let mut o = Options::new(Output::Dsd { mult: 128 });
    o.filter = FilterPreset::Minimum;
    assert!(o.validate().is_ok());
    o.cutoff = Some(dsd_upsample::dsd2pcm::decimator::Cutoff::Wide);
    assert!(o.validate().is_err());
}
