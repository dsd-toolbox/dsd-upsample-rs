// SPDX-License-Identifier: MIT OR Apache-2.0
//! The bytes dsd-upsample 0.2.0 (crates.io) writes, pinned by SHA-256.
//!
//! The hashes below were produced by running this file's `all()` against the published
//! crate (`dsd-upsample =0.2.0`); the current source must give the same bytes. Only the call in
//! `run` differs between the two (0.2.0 took `None` for progress and cancellation). A change to
//! a hash is a change to the output and must be deliberate (and then 0.2.0's bytes are no
//! longer the reference: say so in the CHANGELOG).
//!
//! `BASELINE_PRINT=1 cargo test --test baseline_published -- --nocapture` prints the table (and still
//! compares: the variable never turns the check off).

use dsd_upsample::dsd2pcm::wav::WavFormat;
use dsd_upsample::dsd2pcm::{Cutoff, PcmRate};
use dsd_upsample::testsignal::{self, Sine};
use dsd_upsample::{convert_file, convert_file_to, FileOutput, FilterPreset, Options, Output};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

mod common;
use common::{Discard, NO};

fn hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

fn dir() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::Builder::new().prefix("dsdup-").tempdir().unwrap();
    let d = t.path().to_path_buf();
    (t, d)
}

fn sine(channels: u16, level_db: f64) -> Sine {
    Sine {
        freq: 1000,
        level_db,
        seconds: 0.05,
        channels,
    }
}

fn run(d: &Path, input: &Path, ext: &str, opts: &Options, file: &FileOutput) -> String {
    let out = d.join(format!("out.{ext}"));
    let _ = std::fs::remove_file(&out);
    convert_file_to(input, &out, opts, file, &mut Discard, &NO).unwrap();
    let h = hex(&std::fs::read(&out).unwrap());
    std::fs::remove_file(&out).unwrap();
    h
}

fn all() -> Vec<(String, String)> {
    let (_guard, d) = dir();
    let mut v: Vec<(String, String)> = Vec::new();
    let plain = FileOutput::default();

    // DSD inputs (DSF and DFF) to DSD outputs, with options.
    for (in_mult, ch, ext) in [
        (64u32, 2u16, "dsf"),
        (64, 6, "dsf"),
        (128, 2, "dsf"),
        (256, 2, "dff"),
    ] {
        let input = d.join(format!("in-{in_mult}-{ch}.{ext}"));
        testsignal::write_dsd(&input, in_mult, &sine(ch, -6.0)).unwrap();
        for out_mult in [128u32, 256, 512, 1024] {
            if out_mult <= in_mult {
                continue;
            }
            for (tag, order, dither) in [("o6", 6usize, false), ("o7d", 7, true)] {
                let mut o = Options::new(Output::Dsd { mult: out_mult });
                o.order = order;
                o.dither = dither;
                for oext in ["dsf", "dff"] {
                    v.push((
                        format!("dsd{in_mult}-{ch}ch-{ext}-to-dsd{out_mult}-{tag}-{oext}"),
                        run(&d, &input, oext, &o, &plain),
                    ));
                }
            }
        }
    }

    // Filter presets, the DSD64 decimator's cutoff, gain, input limit, threads off.
    let input = d.join("in-64-2.dsf");
    for p in FilterPreset::ALL {
        let mut o = Options::new(Output::Dsd { mult: 256 });
        o.filter = p;
        v.push((
            format!("preset-{}", p.name()),
            run(&d, &input, "dsf", &o, &plain),
        ));
    }
    for (n, c) in [
        ("standard", Cutoff::Standard),
        ("low", Cutoff::Low),
        ("wide", Cutoff::Wide),
    ] {
        let mut o = Options::new(Output::Dsd { mult: 128 });
        o.cutoff = Some(c);
        v.push((format!("cutoff-{n}"), run(&d, &input, "dsf", &o, &plain)));
    }
    let mut o = Options::new(Output::Dsd { mult: 128 });
    o.gain_db = -3.0;
    o.input_limit = Some(0.6);
    o.threads = false;
    v.push((
        "gain-limit-single-thread".into(),
        run(&d, &input, "dsf", &o, &plain),
    ));

    // PCM inputs (WAV 16 and 24 bit, rates of both families) to DSD.
    for (fs, fmt, ch, name) in [
        (44_100u32, WavFormat::I16, 2u16, "i16"),
        (48_000, WavFormat::I24, 2, "i24"),
        (88_200, WavFormat::I24, 2, "i24"),
        (96_000, WavFormat::I24, 6, "i24"),
        (176_400, WavFormat::I24, 2, "i24"),
        (192_000, WavFormat::I24, 2, "i24"),
    ] {
        let input = d.join(format!("in-{fs}-{ch}.wav"));
        testsignal::write_wav(&input, fs, fmt, &sine(ch, -6.0)).unwrap();
        for mult in [64u32, 128, 256] {
            let o = Options::new(Output::Dsd { mult });
            v.push((
                format!("pcm{fs}-{name}-{ch}ch-to-dsd{mult}"),
                run(&d, &input, "dsf", &o, &plain),
            ));
        }
    }

    // DSD64 to PCM.
    let input = d.join("in-64-2.dsf");
    for (n, r) in [
        ("88200", PcmRate::Hz88200),
        ("176400", PcmRate::Hz176400),
        ("352800", PcmRate::Hz352800),
    ] {
        let o = Options::new(Output::Pcm(r));
        v.push((
            format!("dsd64-to-pcm{n}"),
            run(&d, &input, "wav", &o, &plain),
        ));
    }

    // Tags: written on DSF output.
    let mut file = FileOutput::default();
    file.tags = vec![
        ("TIT2".into(), "Title".into()),
        ("TPE1".into(), "Artist \u{e9}\u{4e2d}".into()),
        ("TXXX:note".into(), "a note".into()),
    ];
    let o = Options::new(Output::Dsd { mult: 128 });
    v.push(("tags".into(), run(&d, &input, "dsf", &o, &file)));
    v.push(("tags-empty-and-long".into(), {
        let mut f = FileOutput::default();
        f.tags = vec![
            ("TIT2".into(), "x".repeat(300)),
            ("COMM".into(), String::new()),
        ];
        run(&d, &input, "dsf", &o, &f)
    }));

    // convert_file with defaults, as the command line does.
    let out = d.join("def.dsf");
    convert_file(&input, &out, &Options::new(Output::Dsd { mult: 128 })).unwrap();
    v.push((
        "convert_file-default".into(),
        hex(&std::fs::read(&out).unwrap()),
    ));

    std::fs::remove_dir_all(&d).unwrap();
    v
}

#[test]
fn output_equals_the_published_release() {
    let got = all();
    if std::env::var_os("BASELINE_PRINT").is_some() {
        for (n, h) in &got {
            println!("        (\"{n}\", \"{h}\"),");
        }
    }
    assert_eq!(got.len(), GOLDEN.len(), "case count");
    for ((n, h), (gn, gh)) in got.iter().zip(GOLDEN) {
        assert_eq!(n, gn);
        assert_eq!(h, gh, "{n}: output bytes differ from dsd-upsample 0.2.0");
    }
}

const GOLDEN: &[(&str, &str)] = &[
    (
        "dsd64-2ch-dsf-to-dsd128-o6-dsf",
        "877da956287c9604056cdb67b6d6aede4c74d6379f32ca35cf75bec9fcc392bf",
    ),
    (
        "dsd64-2ch-dsf-to-dsd128-o6-dff",
        "33e8eea852ab9a139a80ee7fbb12433e0fbac724e344634be2cf9f54380879a8",
    ),
    (
        "dsd64-2ch-dsf-to-dsd128-o7d-dsf",
        "b2664e00e129f7b212cebb661ec06b55455116fde58170681ad59b6de4e66820",
    ),
    (
        "dsd64-2ch-dsf-to-dsd128-o7d-dff",
        "93ddf353a3e7b9f08ddd754b67449548b386a804f5745f2530effe5f63b18753",
    ),
    (
        "dsd64-2ch-dsf-to-dsd256-o6-dsf",
        "4cfadce3c7585d4f7441a0f532fc1741792d5916fc6d482c28deca8b22e76180",
    ),
    (
        "dsd64-2ch-dsf-to-dsd256-o6-dff",
        "6d7a9a71c3043066f684243577379e0203451759dfe8b7050efcd66916a64d89",
    ),
    (
        "dsd64-2ch-dsf-to-dsd256-o7d-dsf",
        "4e38ad002911f4dec4177e928c22eced6d3c7f45e2363856c1c743a7ba8e7f19",
    ),
    (
        "dsd64-2ch-dsf-to-dsd256-o7d-dff",
        "1966e64dfc356035ac37a5d6e657a480d9ea373bbddfed1108774785a81c7170",
    ),
    (
        "dsd64-2ch-dsf-to-dsd512-o6-dsf",
        "5d75287fbc919908f310d171181c37d58d6034b3224eb5d71043b5f381c2de29",
    ),
    (
        "dsd64-2ch-dsf-to-dsd512-o6-dff",
        "0dd6c499a046709a2ce17e4ed039a16a2ed9fa9e467d98530103ab73e30aee2e",
    ),
    (
        "dsd64-2ch-dsf-to-dsd512-o7d-dsf",
        "7fb0e2ea9dfe37976546587e7a02909ca312cce3cf6d24b6da224f0389553fa8",
    ),
    (
        "dsd64-2ch-dsf-to-dsd512-o7d-dff",
        "e2def7d988acdd6930745bf94e497dd0ff163d77f14e1d19f91d26249bcaabfc",
    ),
    (
        "dsd64-2ch-dsf-to-dsd1024-o6-dsf",
        "04a29986d2692e9fd688f561386c65e7ce4e9f0e1f4dc4b7f20b3ed3df37217a",
    ),
    (
        "dsd64-2ch-dsf-to-dsd1024-o6-dff",
        "b2178679cfe54fb62ecb8cb7dadf8e7ca27652c12aab21bb994a081ec774e877",
    ),
    (
        "dsd64-2ch-dsf-to-dsd1024-o7d-dsf",
        "a4a458c19cb6a55884d8a12a474571ff9762ba3b974d6e4d6744fa11fd7e077b",
    ),
    (
        "dsd64-2ch-dsf-to-dsd1024-o7d-dff",
        "ed6298fc10b95c0de0d25d7a02c38da69a50f7fc7cc96ec2d7cd9af68a4c6e9d",
    ),
    (
        "dsd64-6ch-dsf-to-dsd128-o6-dsf",
        "3e8afbb2d6bcbdeea7d7e7b8959ca98679cb715e8c4704ab2b766f5dad31209f",
    ),
    (
        "dsd64-6ch-dsf-to-dsd128-o6-dff",
        "c7a83e3db5666ead16c85500dd77edd8fa5fd01fe80e4779feea44010391f291",
    ),
    (
        "dsd64-6ch-dsf-to-dsd128-o7d-dsf",
        "7909c328555f6eee65d9df02a39bdf5c9931935067b2e2752d7f0d12aec57cb3",
    ),
    (
        "dsd64-6ch-dsf-to-dsd128-o7d-dff",
        "e51174565c3f100750b76488715ba7f048c11c886fcc1949ce63c5900a22f25a",
    ),
    (
        "dsd64-6ch-dsf-to-dsd256-o6-dsf",
        "e6468915d1de420bfa485e04abd4280d40806ffcd22f965858154a610baf3716",
    ),
    (
        "dsd64-6ch-dsf-to-dsd256-o6-dff",
        "f6ef1084f6aa019b76c855602a48075b9e1625336d07d27b409d360e9c0047b2",
    ),
    (
        "dsd64-6ch-dsf-to-dsd256-o7d-dsf",
        "865734f48a5acfbf4c1fed38cf407995b0a1e56d9857f76cada75810db350ba1",
    ),
    (
        "dsd64-6ch-dsf-to-dsd256-o7d-dff",
        "6423939f050c80bbbc68fe4ed271d0bfe7b24e2581f532ea4ee4b35b863050d1",
    ),
    (
        "dsd64-6ch-dsf-to-dsd512-o6-dsf",
        "fd6f9231886d228190f65e6a04693e72cbcb15a0115c52f926aecc66bb9445e7",
    ),
    (
        "dsd64-6ch-dsf-to-dsd512-o6-dff",
        "d80e8d1c2795c1a0135e92bffa262477998c3649a04db317954ddc9fa98e33b0",
    ),
    (
        "dsd64-6ch-dsf-to-dsd512-o7d-dsf",
        "5773224d74096ccfca666e1a35081303223d535517c980802f994730a5b2d3f3",
    ),
    (
        "dsd64-6ch-dsf-to-dsd512-o7d-dff",
        "7615b65fee61dce5b49e70c84b1dc7806f055b6efd7071897bab9968e6966681",
    ),
    (
        "dsd64-6ch-dsf-to-dsd1024-o6-dsf",
        "8d1f097f47c1292c4f2ee4e81be33c62cff02de22c9b3042df0c1998b6106852",
    ),
    (
        "dsd64-6ch-dsf-to-dsd1024-o6-dff",
        "4470108132f1e5140a4b07c2e73cff23f12b02405dc28e78fc25052827d8d914",
    ),
    (
        "dsd64-6ch-dsf-to-dsd1024-o7d-dsf",
        "06e8935cec8a07853b6c5db709a2501402b7382d77ccd0388d7b9ab1d4e06031",
    ),
    (
        "dsd64-6ch-dsf-to-dsd1024-o7d-dff",
        "67299fc46ebe835885d41609305c06101993b0de0cf3c0ac27259ed9da85e093",
    ),
    (
        "dsd128-2ch-dsf-to-dsd256-o6-dsf",
        "3be6e554c0046e28173a7fa71b4109818e40a87e016bf109f1b6b58a7b3526cb",
    ),
    (
        "dsd128-2ch-dsf-to-dsd256-o6-dff",
        "bc36cf347710e5874eda0294eac0477908a9b6be874d51b29396a28a8e99a2e8",
    ),
    (
        "dsd128-2ch-dsf-to-dsd256-o7d-dsf",
        "665a2a3bdee7eb2c8404120afc850049b450d1077be5fd21d0000c75c1288ee5",
    ),
    (
        "dsd128-2ch-dsf-to-dsd256-o7d-dff",
        "2e897106bf83221db19e58eb39fb8883de2942eabc4f5b0f615cdd0d5c4f6999",
    ),
    (
        "dsd128-2ch-dsf-to-dsd512-o6-dsf",
        "eae16bc76269df4628caa1720348ab8a37baae4d30d713342dba158d1e5f4f99",
    ),
    (
        "dsd128-2ch-dsf-to-dsd512-o6-dff",
        "caf0e65bb42190cb79b1816b5f4037ab69f4cea4a5983d696eabc3a82f6eb7e2",
    ),
    (
        "dsd128-2ch-dsf-to-dsd512-o7d-dsf",
        "a9cd01872df497295937b10493e56c9e30bba29b1a0a1c6e2ac1418ef3f4f90c",
    ),
    (
        "dsd128-2ch-dsf-to-dsd512-o7d-dff",
        "8abbb06b4d682ffbaf3af8aecc9d5b17c78b4971558a53d0e98103f72f9f2cab",
    ),
    (
        "dsd128-2ch-dsf-to-dsd1024-o6-dsf",
        "7d4063a85ae1f7a5fb443678c287e6a5013dcaaeb50f6bcb5212c20d4d6fefbc",
    ),
    (
        "dsd128-2ch-dsf-to-dsd1024-o6-dff",
        "e70e00290e8ba7465e4963186a664488c999cdf5a172ab1473ce0fbaa3fdefb2",
    ),
    (
        "dsd128-2ch-dsf-to-dsd1024-o7d-dsf",
        "3fa21243f73a87b6688c1fcdcd748a2197d2625979f0630a3e86c2767b2f3f8a",
    ),
    (
        "dsd128-2ch-dsf-to-dsd1024-o7d-dff",
        "36b9f7ae4be80eb152e71d9872fc6467f0afc4f37816624315ac073888b49000",
    ),
    (
        "dsd256-2ch-dff-to-dsd512-o6-dsf",
        "97ec2f80c344b6950d2f903996cee27df205026e32897dc7eae782de5d75b477",
    ),
    (
        "dsd256-2ch-dff-to-dsd512-o6-dff",
        "daea924d0f2bbb6cada29047042a4edd309ddf9364e3dff024751db2ceed5826",
    ),
    (
        "dsd256-2ch-dff-to-dsd512-o7d-dsf",
        "3246271973c2191a2304ba81c4a65a37874fb7ada3a8bd87170af51648518120",
    ),
    (
        "dsd256-2ch-dff-to-dsd512-o7d-dff",
        "ce3c61ca5beaade64eb3371a2c23d76382d951d2065ad2404110fe916737c08a",
    ),
    (
        "dsd256-2ch-dff-to-dsd1024-o6-dsf",
        "456d0601023de4126a3bec2786189c0a1c1a68c04b7bd9cc7e9f9275d2c6289f",
    ),
    (
        "dsd256-2ch-dff-to-dsd1024-o6-dff",
        "b7bb98e80f056465739c16adfed1bfbbb1faf6fb14230385d3af2bd8e4e932d7",
    ),
    (
        "dsd256-2ch-dff-to-dsd1024-o7d-dsf",
        "f5797d15b7da547ce0445791136c294d8e4f83b632f3ee4336d20669bdc13bc1",
    ),
    (
        "dsd256-2ch-dff-to-dsd1024-o7d-dff",
        "1f3126b27400a87c063316e392bfdbec7cdb8f3ebbde52c9ed1e246f6b4e1fe7",
    ),
    (
        "preset-linear",
        "4cfadce3c7585d4f7441a0f532fc1741792d5916fc6d482c28deca8b22e76180",
    ),
    (
        "preset-minimum",
        "3eec489ae79dcfdfb6830bb95f8f3e9765c4a363aba21b708088296a8a70bb2e",
    ),
    (
        "preset-apodizing",
        "11760ee625546a57cbe77aa393c2ccbfa618cabf3e4827915d0764f7c4e321eb",
    ),
    (
        "preset-long",
        "c75dcc59f6c3dfca2266122d622349adddce8bef3f7585165f0a8eb36784b01c",
    ),
    (
        "cutoff-standard",
        "e43c3970d9c72bb646cb2cea4e9bb7efdb644367e7746dda93341dd72ac79300",
    ),
    (
        "cutoff-low",
        "3f1d393a03ae45a3986376dd2a0833e6c765de86128602ee6c49b785fe48308d",
    ),
    (
        "cutoff-wide",
        "afe33cb1e5daf959e6832bcf366ecb2f8aff8df54b52fa47baed4bdfe4e56e41",
    ),
    (
        "gain-limit-single-thread",
        "11fbfc9d4f89cd09eef9bb36d56022bceab4508a8fcbfaa3392bc99b641ac31b",
    ),
    (
        "pcm44100-i16-2ch-to-dsd64",
        "7f8f6e49198b808b5a557b48129cdb8219086ef3ab3be56eb36bd9638c3df35a",
    ),
    (
        "pcm44100-i16-2ch-to-dsd128",
        "0d7369bc4d3ec22cee7117ed542230751a237db722d33b49bb299ade4df4bb3b",
    ),
    (
        "pcm44100-i16-2ch-to-dsd256",
        "80a10ffbda0676b6d834caf3db48b334a148ad338397d77b1dfcef7dd53057bb",
    ),
    (
        "pcm48000-i24-2ch-to-dsd64",
        "ebd3f8500b3d9ea5b650f0e95ebccc03e42fcde0dc00758a140fda0faddce9bb",
    ),
    (
        "pcm48000-i24-2ch-to-dsd128",
        "191a08647386714d1d7885fca14bcb42dff5fdfa25004dc718fc08fca3dd10e9",
    ),
    (
        "pcm48000-i24-2ch-to-dsd256",
        "960bd09da7294f2ec3423229661cc3e26310e8594f9a8ea351aaab08a2ac6352",
    ),
    (
        "pcm88200-i24-2ch-to-dsd64",
        "b3732c8225081399059d50c884bc6adbe3da0de1c0871cfb7d7b397ac866db28",
    ),
    (
        "pcm88200-i24-2ch-to-dsd128",
        "4d126fcccc7b9bf742c0b142a0cd57b70792d51577a33e8071e55f235aba0da4",
    ),
    (
        "pcm88200-i24-2ch-to-dsd256",
        "69390faa3782efc5d1f9c458b75d85d50925c24e35ec7ee082e7d48d0f4ed88b",
    ),
    (
        "pcm96000-i24-6ch-to-dsd64",
        "991b1252fab943c70c11a0ed8b675674f68e0e4c619bb2ff94674c7f9bb2eca2",
    ),
    (
        "pcm96000-i24-6ch-to-dsd128",
        "7082799c286e042993a92a4f055c65acf99888223298a296fc61136ed46ac141",
    ),
    (
        "pcm96000-i24-6ch-to-dsd256",
        "89de71f29046b805c7fead7240aee258eed633df463e344760b086e45ef4e1a6",
    ),
    (
        "pcm176400-i24-2ch-to-dsd64",
        "32f059624ef00d283b72cb3991f6470366aa5c67c4f076e5d7c791e8cee5c1c2",
    ),
    (
        "pcm176400-i24-2ch-to-dsd128",
        "e762a90594287e067c7800abbfbbddec8e579131d47dcc12feb4384677f14f57",
    ),
    (
        "pcm176400-i24-2ch-to-dsd256",
        "02a74392d19824b5b443cd76bfd37382c81dadf29379e1ac44b4110330a0bf71",
    ),
    (
        "pcm192000-i24-2ch-to-dsd64",
        "54523766777ceb302c670257fd4cce3df3f4083ed9d8c9918e2044b216f3f9ea",
    ),
    (
        "pcm192000-i24-2ch-to-dsd128",
        "17fe5fbeeba3137e6a734be0d8a1637b174a4fdbdcf29a546b20f4af7ff04a6c",
    ),
    (
        "pcm192000-i24-2ch-to-dsd256",
        "a330a3d8133a82f9eff59b4b3943886b15eaef1a41e676a47cc8376a785d4856",
    ),
    (
        "dsd64-to-pcm88200",
        "d47c4434b9cb6d5e922f0a2b0102b57865fdda54f181d0fd2cead030a96bb5af",
    ),
    (
        "dsd64-to-pcm176400",
        "f1e0df2bbb03f532b9b092d2c2afbd50cf388411725cc20dd91da5b15a2ea413",
    ),
    (
        "dsd64-to-pcm352800",
        "e02a257fa677026a979f1b2217d865ebb445b86725dda2217a1064e41af584ab",
    ),
    (
        "tags",
        "29dde2da501727d90b55caa4c14738d57b91825aaf7900cfb2d8518f9ab9b2dc",
    ),
    (
        "tags-empty-and-long",
        "af6530e47f7bc456a5e29a87f654d6666e9b03ea9c3e5f37db61e67293f47260",
    ),
    (
        "convert_file-default",
        "877da956287c9604056cdb67b6d6aede4c74d6379f32ca35cf75bec9fcc392bf",
    ),
];
