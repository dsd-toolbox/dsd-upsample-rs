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
const GOLDEN: &[(&str, &str)] = &[
    (
        "dsd256-apodizing",
        "a8c1881857e865d46d15d17ff0f96a617cedb33bc3cbefa87fd047acd43487d8",
    ),
    (
        "dsd256-long",
        "1860a844d5d9072f31e11adc90207dfbdd6fae6ef89dc0afa754a9343b2ca349",
    ),
    (
        "dsd256-minimum",
        "588860646475c553647be7f475b4a5d292cba70ca1cc151090885a8c80d59260",
    ),
    (
        "dsd64-apodizing",
        "c261dfd35b5c1eaa2b78212fa04762064d1ab2de02dcc16bf7f19a468381d4d9",
    ),
    (
        "dsd64-long",
        "3171a8364a8f098be49848bb021c7ba2d7631cc00e69fb9feedb4d4faa2663a9",
    ),
    (
        "dsd64-minimum",
        "c00e9072e76a02eeabf0697dba0e32fa5f8eb7f0317aed1f27656b1bcb7ff79a",
    ),
    (
        "pcm176k-apodizing",
        "894cb48ca940f7ce4617e6fb6fff95884997135844278a2cdf36cc646de7e7a1",
    ),
    (
        "pcm176k-long",
        "d04400b219fbffb1a0a9a64dcb9bc3efaf227fe17fa3b7d994da593a4aef44da",
    ),
    (
        "pcm176k-minimum",
        "726f19b19d3e62afe9a9f40b66bec8c596c625fcb36fc4e14c66c7819f8d8e68",
    ),
    (
        "pcm44k-apodizing",
        "cb2dc8dced287086e9563b3283c7b42c3f427c8d6bd6f7482154cab5ab7c35ab",
    ),
    (
        "pcm44k-long",
        "072647571c85f0d0933b22e971101d99421680535262fad56e78d05f18f20e11",
    ),
    (
        "pcm44k-minimum",
        "6f66bd34aa1326a6dc0b76e66993054258bc10a06643e6759a880a7a31d8e729",
    ),
    (
        "pcm48k-long",
        "59db4b59d0a06b688d6187135bfc769367cbf4bcd6eae6f781cc289bb97c9cd6",
    ),
    (
        "pcm88k-apodizing",
        "921b1ebee0eabffd93a0904c36fa090147346b9e1f2f2ab8c1334f14dc8ad300",
    ),
    (
        "pcm88k-long",
        "f6cf080fbd7f349119c6abc4f1e4879703d6da0da2f329af5032be82c1cfbda8",
    ),
    (
        "pcm88k-minimum",
        "1c4c6e6938da4cd902cbc91da8b33fe6923273e3bb1bc3b9a598616bf69e2b33",
    ),
    (
        "pcm48k-apodizing",
        "07d7964511ea6559e0910998c41c4e9f7696b984a3f2387aaa8900355044b989",
    ),
    (
        "pcm48k-minimum",
        "c715ce148062bfd0d86be588b1e507adf9a15450d566338b633484a4f9d22e8d",
    ),
    (
        "pcm48k-long",
        "59db4b59d0a06b688d6187135bfc769367cbf4bcd6eae6f781cc289bb97c9cd6",
    ),
];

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
