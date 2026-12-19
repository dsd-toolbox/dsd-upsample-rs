// SPDX-License-Identifier: MIT OR Apache-2.0
//! File output: the conversion writes a hidden temporary file (`.dsd-upsample-*.part`) next to the output and
//! renames it on success, so a failed, cancelled or panicking conversion leaves no partial
//! file, an existing output survives a failed run, and `no_overwrite` never replaces a file
//! that appears during the conversion.

use dsd_upsample::dsd2pcm::dsf::DsfWriter;
use dsd_upsample::testsignal::{self, Sine};
use dsd_upsample::{convert_file_to, is_cancelled, FileOutput, Options, Output};
use std::io::Cursor;
use std::path::{Path, PathBuf};

mod common;
use common::{Discard, Probe, NO};

/// A fresh directory, removed with the returned guard.
fn scratch(_name: &str) -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().to_path_buf();
    (t, p)
}

/// Whether `dir` holds a temporary file of a conversion.
fn has_temp(dir: &Path) -> bool {
    std::fs::read_dir(dir).unwrap().any(|e| {
        let n = e.unwrap().file_name().to_string_lossy().into_owned();
        n.starts_with(".dsd-upsample-") && n.ends_with(".part")
    })
}

/// A DSD64 DSF input of `seconds`, written to `dir/in.dsf`.
fn input(dir: &Path, seconds: f64) -> PathBuf {
    let s = Sine {
        freq: 1000,
        level_db: -6.0,
        seconds,
        channels: 2,
    };
    let mut w = DsfWriter::new(Cursor::new(Vec::new()), 2, 44_100 * 64, None).unwrap();
    testsignal::write_dsd_to(&mut w, 64, &s).unwrap();
    let p = dir.join("in.dsf");
    std::fs::write(&p, w.into_inner().into_inner()).unwrap();
    p
}

/// File names in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn opts(threads: bool) -> Options {
    let mut o = Options::new(Output::Dsd { mult: 128 });
    o.threads = threads;
    o
}

/// A cancel, an error and a panic part-way leave neither the output nor a temporary file.
#[test]
fn failure_midway_leaves_no_file_and_no_temp() {
    let (_guard, d) = scratch("fail");
    let inp = input(&d, 0.5);
    let out = d.join("out.dsf");
    for threads in [false, true] {
        // cancel after the first chunk
        let mut probe = {
            let (d, out) = (d.clone(), out.clone());
            Probe::hooked(move |n, _| {
                assert!(has_temp(&d), "writes to the temporary file");
                assert!(!out.exists(), "nothing under the final name yet");
                n >= 2
            })
        };
        let flag = probe.flag();
        let r = convert_file_to(
            &inp,
            &out,
            &opts(threads),
            &FileOutput::default(),
            &mut probe,
            &flag,
        );
        assert!(r.as_ref().is_err_and(is_cancelled), "{r:?}");
        assert_eq!(names(&d), ["in.dsf"]);
        // a panic in the callback unwinds through the conversion
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            convert_file_to(
                &inp,
                &out,
                &opts(threads),
                &FileOutput::default(),
                &mut Probe::hooked(|_, _| panic!("host failure")),
                &NO,
            )
        }));
        assert!(r.is_err());
        assert_eq!(names(&d), ["in.dsf"]);
    }
    // PCM output: cancelled part-way
    let wav = d.join("out.wav");
    let mut probe = Probe::cancelling(1);
    let flag = probe.flag();
    let r = convert_file_to(
        &inp,
        &wav,
        &Options::new(Output::Pcm(dsd_upsample::dsd2pcm::PcmRate::Hz176400)),
        &FileOutput::default(),
        &mut probe,
        &flag,
    );
    assert!(r.as_ref().is_err_and(is_cancelled), "{r:?}");
    assert_eq!(names(&d), ["in.dsf"]);
    // an input that ends before its header says: an error during the conversion
    let bytes = std::fs::read(&inp).unwrap();
    let short = d.join("short.dsf");
    std::fs::write(&short, &bytes[..bytes.len() * 2 / 3]).unwrap();
    let r = convert_file_to(
        &short,
        &out,
        &opts(true),
        &FileOutput::default(),
        &mut Discard,
        &NO,
    );
    assert!(r.is_err(), "{r:?}");
    assert_eq!(names(&d), ["in.dsf", "short.dsf"]);
}

/// An existing output is left as it was by a failed run, and replaced by a successful one.
#[test]
fn existing_output_survives_a_failed_run() {
    let (_guard, d) = scratch("keep");
    let inp = input(&d, 0.2);
    let out = d.join("out.dsf");
    std::fs::write(&out, b"the good old output").unwrap();
    let mut probe = Probe::cancelling(1);
    let flag = probe.flag();
    let r = convert_file_to(
        &inp,
        &out,
        &opts(true),
        &FileOutput::default(),
        &mut probe,
        &flag,
    );
    assert!(r.as_ref().is_err_and(is_cancelled), "{r:?}");
    assert_eq!(std::fs::read(&out).unwrap(), b"the good old output");
    assert_eq!(names(&d), ["in.dsf", "out.dsf"]);
    // success replaces it with the same bytes as a fresh output
    convert_file_to(
        &inp,
        &out,
        &opts(true),
        &FileOutput::default(),
        &mut Discard,
        &NO,
    )
    .unwrap();
    let fresh = d.join("fresh.dsf");
    convert_file_to(
        &inp,
        &fresh,
        &opts(true),
        &FileOutput::default(),
        &mut Discard,
        &NO,
    )
    .unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), std::fs::read(&fresh).unwrap());
    assert_eq!(names(&d), ["fresh.dsf", "in.dsf", "out.dsf"]);
}

/// The temporary file is hidden, unique, and another file of the same pattern is left alone.
#[test]
fn temporary_file_is_unique_and_others_are_left_alone() {
    let (_guard, d) = scratch("names");
    let inp = input(&d, 0.1);
    let out = d.join("out.dsf");
    std::fs::write(d.join(".dsd-upsample-abcdef.part"), b"someone else's").unwrap();
    let probe = {
        let d = d.clone();
        Probe::hooked(move |_, _| {
            let temps = names(&d)
                .into_iter()
                .filter(|n| n.starts_with(".dsd-upsample-") && n.ends_with(".part"))
                .count();
            assert_eq!(temps, 2, "ours next to the other one");
            false
        })
    };
    let mut probe = probe;
    let flag = probe.flag();
    convert_file_to(
        &inp,
        &out,
        &opts(false),
        &FileOutput::default(),
        &mut probe,
        &flag,
    )
    .unwrap();
    assert!(!probe.seen().is_empty());
    assert_eq!(
        std::fs::read(d.join(".dsd-upsample-abcdef.part")).unwrap(),
        b"someone else's"
    );
    assert_eq!(
        names(&d),
        [".dsd-upsample-abcdef.part", "in.dsf", "out.dsf"]
    );
}

/// no_overwrite: an existing output is refused up front; one that appears during the
/// conversion is not replaced at the end (the race), and no temporary file is left.
#[test]
fn no_overwrite_race() {
    let (_guard, d) = scratch("race");
    let inp = input(&d, 0.2);
    let out = d.join("out.dsf");
    let file = FileOutput {
        no_overwrite: true,
        ..FileOutput::default()
    };
    // free name: converted
    convert_file_to(&inp, &out, &opts(true), &file, &mut Discard, &NO).unwrap();
    let converted = std::fs::read(&out).unwrap();
    // existing: refused before any work, untouched
    let called = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut probe = {
        let called = called.clone();
        Probe::hooked(move |_, _| {
            called.store(true, std::sync::atomic::Ordering::Relaxed);
            false
        })
    };
    let flag = probe.flag();
    let r = convert_file_to(&inp, &out, &opts(true), &file, &mut probe, &flag);
    let e = r.unwrap_err();
    assert!(
        matches!(&e, dsd_upsample::Error::Io(io) if io.kind() == std::io::ErrorKind::AlreadyExists),
        "{e:?}"
    );
    assert!(!called.load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(std::fs::read(&out).unwrap(), converted);
    // appears during the conversion: the racer's file wins
    std::fs::remove_file(&out).unwrap();
    let mut probe = {
        let out = out.clone();
        let first = std::sync::atomic::AtomicBool::new(true);
        Probe::hooked(move |_, _| {
            if first.swap(false, std::sync::atomic::Ordering::Relaxed) {
                std::fs::write(&out, b"racer").unwrap();
            }
            false
        })
    };
    let flag = probe.flag();
    let r = convert_file_to(&inp, &out, &opts(true), &file, &mut probe, &flag);
    let e = r.unwrap_err();
    assert!(
        matches!(&e, dsd_upsample::Error::Io(io) if io.kind() == std::io::ErrorKind::AlreadyExists),
        "{e:?}"
    );
    assert_eq!(std::fs::read(&out).unwrap(), b"racer");
    assert_eq!(names(&d), ["in.dsf", "out.dsf"]);
}

/// A 4-channel WAV with a 3.1 channel mask gets DSF channel type 5; quad gets 4.
#[test]
fn wav_channel_mask_sets_dsf_type() {
    use dsd_upsample::dsd2pcm::dsf::DsfReader;
    use dsd_upsample::dsd2pcm::wav::{WavFormat, WavWriter};
    use dsd_upsample::io::DsdRead;
    let (_guard, d) = scratch("mask");
    for (mask, want) in [(0x0Fu32, 5u32), (0x33, 4)] {
        let mut w = WavWriter::new(Cursor::new(Vec::new()), WavFormat::I24, 4, 44_100).unwrap();
        w.write_raw(&vec![0u8; 4 * 3 * 4410]).unwrap();
        w.finish().unwrap();
        let mut b = w.into_inner().into_inner();
        // fmt chunk body starts at 20; the channel mask is 20 bytes into it.
        b[40..44].copy_from_slice(&mask.to_le_bytes());
        let inp = d.join("in.wav");
        std::fs::write(&inp, b).unwrap();
        let out = d.join("out.dsf");
        convert_file_to(
            &inp,
            &out,
            &opts(false),
            &FileOutput::default(),
            &mut Discard,
            &NO,
        )
        .unwrap();
        let r =
            DsfReader::new(std::io::BufReader::new(std::fs::File::open(&out).unwrap())).unwrap();
        assert_eq!(r.channel_type(), Some(want), "mask {mask:#x}");
    }
}

/// A type-5 (3.1) DSF gives a WAV with the 3.1 mask, not the quad mask of four channels.
#[test]
fn dsf_31_sets_wav_mask() {
    use dsd_upsample::dsd2pcm::wav::WavReader;
    use dsd_upsample::io::DsdWrite;
    let (_guard, d) = scratch("wavmask");
    for (ctype, want) in [(5u32, 0x0Fu32), (4, 0x33)] {
        let inp = d.join("in.dsf");
        let f = std::io::BufWriter::new(std::fs::File::create(&inp).unwrap());
        let mut w = DsfWriter::new(f, 4, 2_822_400, Some(ctype)).unwrap();
        let ch = vec![0x69u8; 35_280];
        w.write_bytes(&[ch.clone(), ch.clone(), ch.clone(), ch])
            .unwrap();
        w.finish(8 * 35_280).unwrap();
        drop(w);
        let out = d.join("out.wav");
        let o = Options::new(Output::Pcm(dsd_upsample::dsd2pcm::PcmRate::Hz176400));
        convert_file_to(&inp, &out, &o, &FileOutput::default(), &mut Discard, &NO).unwrap();
        let b = std::fs::read(&out).unwrap();
        let _ = WavReader::new(Cursor::new(&b)).unwrap();
        assert_eq!(u32::from_le_bytes(b[40..44].try_into().unwrap()), want);
        std::fs::remove_file(&out).unwrap();
    }
}

/// A type-5 (3.1) DSF written as DFF carries the 3.1 channel IDs; quad keeps its own.
#[test]
fn dsf_31_sets_dff_channel_ids() {
    use dsd_upsample::io::DsdWrite;
    let (_guard, d) = scratch("dffids");
    for (ctype, want) in [(5u32, *b"MLFTMRGTC   LFE "), (4, *b"C000C001C002C003")] {
        let inp = d.join("in.dsf");
        let f = std::io::BufWriter::new(std::fs::File::create(&inp).unwrap());
        let mut w = DsfWriter::new(f, 4, 2_822_400, Some(ctype)).unwrap();
        let ch = vec![0x69u8; 35_280];
        w.write_bytes(&[ch.clone(), ch.clone(), ch.clone(), ch])
            .unwrap();
        w.finish(8 * 35_280).unwrap();
        drop(w);
        let out = d.join("out.dff");
        let o = Options::new(Output::Dsd { mult: 128 });
        convert_file_to(&inp, &out, &o, &FileOutput::default(), &mut Discard, &NO).unwrap();
        let b = std::fs::read(&out).unwrap();
        let at = b.windows(4).position(|w| w == b"CHNL").unwrap();
        assert_eq!(&b[at + 12..at + 14], &[0, 4]);
        assert_eq!(&b[at + 14..at + 30], &want);
        std::fs::remove_file(&out).unwrap();
    }
}

/// A 4-channel WAV with a 3.1 mask written as DFF carries the 3.1 channel IDs.
#[test]
fn wav_31_sets_dff_channel_ids() {
    use dsd_upsample::dsd2pcm::wav::{WavFormat, WavWriter};
    let (_guard, d) = scratch("wavdff");
    let mut w = WavWriter::new(Cursor::new(Vec::new()), WavFormat::I24, 4, 44_100).unwrap();
    w.write_raw(&vec![0u8; 4 * 3 * 4410]).unwrap();
    w.finish().unwrap();
    let mut b = w.into_inner().into_inner();
    b[40..44].copy_from_slice(&0x0Fu32.to_le_bytes());
    let inp = d.join("in.wav");
    std::fs::write(&inp, b).unwrap();
    let out = d.join("out.dff");
    convert_file_to(
        &inp,
        &out,
        &opts(false),
        &FileOutput::default(),
        &mut Discard,
        &NO,
    )
    .unwrap();
    let b = std::fs::read(&out).unwrap();
    let at = b.windows(4).position(|w| w == b"CHNL").unwrap();
    assert_eq!(&b[at + 14..at + 30], b"MLFTMRGTC   LFE ");
}
