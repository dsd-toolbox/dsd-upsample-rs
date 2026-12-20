// SPDX-License-Identifier: MIT OR Apache-2.0
//! Salvage mode: a damaged (truncated) input is converted up to its last good data, the gap
//! is reported exactly, and the output equals the conversion of a clean file holding the
//! same samples. Without salvage the same input is refused.

use dsd_upsample::dsd2pcm::dff::DffWriter;
use dsd_upsample::dsd2pcm::dsf::{DsfReader, DsfWriter};
use dsd_upsample::dsd2pcm::wav::WavFormat;
use dsd_upsample::io::{DsdRead, DsdWrite};
use dsd_upsample::salvage::salvage_with;
use dsd_upsample::testsignal::{self, Sine};
use dsd_upsample::{convert, convert_file, Gap, GapReason, InputFormat, Options, Output, Stream};
use dsd_upsample::{open_input, Input};
use std::io::Cursor;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::Builder::new()
        .prefix(&format!("dsdup-{name}-"))
        .tempdir()
        .unwrap();
    let d = t.path().to_path_buf();
    (t, d)
}

fn sine(seconds: f64) -> Sine {
    Sine {
        freq: 1000,
        level_db: -6.0,
        seconds,
        channels: 2,
    }
}

fn dsf_bytes(seconds: f64) -> Vec<u8> {
    let mut w = DsfWriter::new(Cursor::new(Vec::new()), 2, 44_100 * 64, None).unwrap();
    testsignal::write_dsd_to(&mut w, 64, &sine(seconds)).unwrap();
    w.into_inner().into_inner()
}

/// Every DSD byte per channel of a file, and its declared sample count.
fn dsd_data(path: &Path) -> (Vec<Vec<u8>>, u64) {
    let Input::Dsd(mut r) = open_input(path).unwrap() else {
        panic!("not DSD")
    };
    let samples = r.info().samples;
    let mut bufs = vec![Vec::new(); usize::from(r.info().channels)];
    while r.read_bytes(4096, &mut bufs).unwrap() > 0 {}
    (bufs, samples)
}

fn opts(salvage: bool) -> Options {
    let mut o = Options::new(Output::Dsd { mult: 128 });
    o.salvage = salvage;
    o
}

#[test]
fn dsf_truncated_is_converted_up_to_the_last_whole_block() {
    let (_guard, d) = scratch("dsf");
    let full = dsf_bytes(0.5);
    let (inp, whole) = (d.join("in.dsf"), d.join("whole.dsf"));
    std::fs::write(&whole, &full).unwrap();
    let (data, declared) = dsd_data(&whole);
    // header 92 bytes, then blocks of 4096 bytes per channel; cut inside the 21st group
    let cut = 92 + 20 * 8192 + 1000;
    std::fs::write(&inp, &full[..cut]).unwrap();
    let good_bits = 20 * 4096 * 8;

    // refused without salvage
    let out = d.join("refused.dsf");
    assert!(convert_file(&inp, &out, &opts(false)).is_err());
    assert!(!out.exists());

    // with salvage: one gap, exact
    let out = d.join("salvaged.dsf");
    let rep = convert_file(&inp, &out, &opts(true)).unwrap();
    assert_eq!(
        rep.gaps,
        vec![Gap {
            position: good_bits,
            length: declared - good_bits,
            reason: GapReason::Truncated
        }]
    );
    assert!(rep.damaged());

    // the output is the conversion of a clean file with the same samples
    let clean = d.join("clean.dsf");
    let mut w =
        DsfWriter::new(std::fs::File::create(&clean).unwrap(), 2, 44_100 * 64, None).unwrap();
    let n = (good_bits / 8) as usize;
    let part: Vec<Vec<u8>> = data.iter().map(|c| c[..n].to_vec()).collect();
    w.write_bytes(&part).unwrap();
    w.finish(good_bits).unwrap();
    drop(w);
    let ref_out = d.join("ref.dsf");
    let r = convert_file(&clean, &ref_out, &opts(false)).unwrap();
    assert!(r.gaps.is_empty());
    assert_eq!(
        std::fs::read(&out).unwrap(),
        std::fs::read(&ref_out).unwrap()
    );
}

#[test]
fn dff_truncated_is_converted_up_to_the_end_of_the_file() {
    let (_guard, d) = scratch("dff");
    let whole = d.join("whole.dff");
    testsignal::write_dsd(&whole, 64, &sine(0.5)).unwrap();
    let full = std::fs::read(&whole).unwrap();
    let (data, declared) = dsd_data(&whole);
    let inp = d.join("in.dff");
    std::fs::write(&inp, &full[..full.len() * 6 / 10]).unwrap();

    assert!(convert_file(&inp, &d.join("refused.dsf"), &opts(false)).is_err());

    let out = d.join("salvaged.dff");
    let rep = convert_file(&inp, &out, &opts(true)).unwrap();
    assert_eq!(rep.gaps.len(), 1, "{:?}", rep.gaps);
    let g = rep.gaps[0];
    assert_eq!(g.reason, GapReason::Truncated);
    assert_eq!(g.position + g.length, declared);
    // whole bytes per channel; the last step may be partial
    assert_eq!(g.position % 8, 0);
    // about 60 % of the audio, less the header and less than one step per channel
    assert!(
        g.position > declared * 55 / 100 && g.position < declared * 6 / 10,
        "{g:?} of {declared}"
    );

    let clean = d.join("clean.dff");
    let mut w = DffWriter::new(std::fs::File::create(&clean).unwrap(), 2, 44_100 * 64).unwrap();
    let n = (g.position / 8) as usize;
    let part: Vec<Vec<u8>> = data.iter().map(|c| c[..n].to_vec()).collect();
    w.write_bytes(&part).unwrap();
    w.finish(g.position).unwrap();
    drop(w);
    let ref_out = d.join("ref.dff");
    convert_file(&clean, &ref_out, &opts(false)).unwrap();
    assert_eq!(
        std::fs::read(&out).unwrap(),
        std::fs::read(&ref_out).unwrap()
    );
}

#[test]
fn dff_with_unpatched_sizes_is_converted_to_the_end_of_the_file() {
    // a writer interrupted before it patched the sizes leaves them at 0
    let (_guard, d) = scratch("dff-placeholder");
    let whole = d.join("whole.dff");
    testsignal::write_dsd(&whole, 64, &sine(0.25)).unwrap();
    let mut bytes = std::fs::read(&whole).unwrap();
    let (_, declared) = dsd_data(&whole);
    let audio = (declared / 8 * 2) as usize;
    let at = bytes.len() - audio - 12;
    assert_eq!(&bytes[at..at + 4], b"DSD ");
    bytes[4..12].fill(0);
    bytes[at + 4..at + 12].fill(0);
    let inp = d.join("in.dff");
    std::fs::write(&inp, &bytes).unwrap();

    assert!(convert_file(&inp, &d.join("refused.dsf"), &opts(false)).is_err());

    let out = d.join("salvaged.dff");
    convert_file(&inp, &out, &opts(true)).unwrap();
    let ref_out = d.join("ref.dff");
    convert_file(&whole, &ref_out, &opts(false)).unwrap();
    assert_eq!(
        std::fs::read(&out).unwrap(),
        std::fs::read(&ref_out).unwrap()
    );
}

#[test]
fn wav_truncated_reports_the_missing_frames() {
    let (_guard, d) = scratch("wav");
    let full =
        testsignal::write_wav_to(Cursor::new(Vec::new()), 44_100, WavFormat::I24, &sine(1.0))
            .unwrap()
            .into_inner();
    let inp = d.join("in.wav");
    // 68-byte header (WAVE_FORMAT_EXTENSIBLE), 6 bytes per frame; 5 bytes of a partial frame
    std::fs::write(&inp, &full[..68 + 20_000 * 6 + 5]).unwrap();
    let out = d.join("salvaged.dsf");
    let rep = convert_file(&inp, &out, &opts(true)).unwrap();
    assert_eq!(
        rep.gaps,
        vec![Gap {
            position: 20_000,
            length: 44_100 - 20_000,
            reason: GapReason::Truncated
        }]
    );
    // the same audio as a plain conversion of the same file
    let plain = d.join("plain.dsf");
    let r = convert_file(&inp, &plain, &opts(false)).unwrap();
    assert!(r.gaps.is_empty());
    assert_eq!(std::fs::read(&out).unwrap(), std::fs::read(&plain).unwrap());
}

#[test]
fn a_whole_input_converts_as_without_salvage() {
    let (_guard, d) = scratch("whole");
    let inp = d.join("in.dsf");
    std::fs::write(&inp, dsf_bytes(0.2)).unwrap();
    let (a, b) = (d.join("a.dsf"), d.join("b.dsf"));
    let ra = convert_file(&inp, &a, &opts(true)).unwrap();
    let rb = convert_file(&inp, &b, &opts(false)).unwrap();
    assert!(ra.gaps.is_empty() && !ra.damaged());
    assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
    assert_eq!(ra.out_samples, rb.out_samples);
}

#[test]
fn nothing_readable_is_an_error() {
    let (_guard, d) = scratch("none");
    let inp = d.join("in.dsf");
    std::fs::write(&inp, &dsf_bytes(0.2)[..92 + 100]).unwrap();
    let out = d.join("out.dsf");
    assert!(convert_file(&inp, &out, &opts(true)).is_err());
    assert!(!out.exists());
}

#[test]
fn salvage_is_for_file_conversions_only() {
    let o = opts(true);
    let mut w = DsfWriter::new(Cursor::new(Vec::new()), 2, 44_100 * 128, None).unwrap();
    let inp = Input::Dsd(Box::new(
        dsd_upsample::dsd2pcm::dsf::DsfReader::new(Cursor::new(dsf_bytes(0.05))).unwrap(),
    ));
    assert!(convert(inp, &mut w, &o).is_err());
    assert!(Stream::new(InputFormat::Dsd { rate: 44_100 * 64 }, 2, &o).is_err());
}

/// A file cut at any length: never a panic; when it opens, the gap and the declared length
/// agree and every sample the input promises can be read.
#[test]
fn every_cut_is_bounded_and_consistent() {
    let full = dsf_bytes(0.1);
    let mut dff = Vec::new();
    {
        let (_guard, d) = scratch("cuts");
        let p = d.join("a.dff");
        testsignal::write_dsd(&p, 64, &sine(0.1)).unwrap();
        dff.extend(std::fs::read(&p).unwrap());
    }
    for bytes in [full, dff] {
        let step = (bytes.len() / 211).max(1);
        for cut in (0..=bytes.len()).step_by(step).chain([bytes.len() - 1]) {
            let src = bytes[..cut].to_vec();
            let Ok((inp, gaps)) = salvage_with(&mut || Ok(Cursor::new(src.clone()))) else {
                continue;
            };
            let Input::Dsd(mut r) = inp else {
                panic!("DSD expected")
            };
            let samples = r.info().samples;
            let mut bufs = vec![Vec::new(); usize::from(r.info().channels)];
            let mut got = 0u64;
            loop {
                let n = r.read_bytes(32_768, &mut bufs).unwrap();
                if n == 0 {
                    break;
                }
                got += n as u64;
            }
            assert_eq!(got, samples.div_ceil(8), "cut {cut}");
            for g in gaps {
                assert_eq!(g.position, samples, "cut {cut}");
            }
        }
    }
}

/// Converts `inp` without salvage to `out` and returns the bytes.
fn clean_output(inp: &Path, out: &Path) -> Vec<u8> {
    convert_file(inp, out, &opts(false)).unwrap();
    std::fs::read(out).unwrap()
}

#[test]
fn dff_chunk_after_the_audio_is_not_converted_as_audio() {
    let (_guard, d) = scratch("dff-trailing");
    let whole = d.join("whole.dff");
    testsignal::write_dsd(&whole, 64, &sine(0.2)).unwrap();
    let mut bytes = std::fs::read(&whole).unwrap();
    let reference = clean_output(&whole, &d.join("ref.dff"));
    // a placeholder FRM8 size (interrupted writer) and a chunk after the audio
    bytes[4..12].copy_from_slice(&0u64.to_be_bytes());
    bytes.extend_from_slice(b"DIIN");
    bytes.extend_from_slice(&4096u64.to_be_bytes());
    bytes.extend_from_slice(&[0xFF; 4096]);
    let inp = d.join("in.dff");
    std::fs::write(&inp, &bytes).unwrap();

    let out = d.join("out.dff");
    let rep = convert_file(&inp, &out, &opts(true)).unwrap();
    assert!(rep.gaps.is_empty(), "{:?}", rep.gaps);
    assert_eq!(std::fs::read(&out).unwrap(), reference);
}

#[test]
fn dsf_tag_after_the_data_is_not_converted_as_audio() {
    let (_guard, d) = scratch("dsf-trailing");
    let whole = d.join("whole.dsf");
    std::fs::write(&whole, dsf_bytes(0.2)).unwrap();
    let (_, samples) = dsd_data(&whole);
    // the data chunk holds whole blocks; the clean file counts all of them
    let samples = samples.div_ceil(4096 * 8) * 4096 * 8;
    let mut bytes = std::fs::read(&whole).unwrap();
    bytes[64..72].copy_from_slice(&samples.to_le_bytes());
    let clean = d.join("clean.dsf");
    std::fs::write(&clean, &bytes).unwrap();
    let reference = clean_output(&clean, &d.join("ref.dff"));
    // a sample count larger than the data chunk, and a tag after the data
    bytes[64..72].copy_from_slice(&(samples * 2).to_le_bytes());
    bytes.extend_from_slice(&[0xFF; 20_000]);
    let inp = d.join("in.dsf");
    std::fs::write(&inp, &bytes).unwrap();

    let out = d.join("out.dff");
    let rep = convert_file(&inp, &out, &opts(true)).unwrap();
    assert_eq!(rep.gaps.len(), 1, "{:?}", rep.gaps);
    assert_eq!(rep.gaps[0].position, samples);
    assert_eq!(std::fs::read(&out).unwrap(), reference);
}

#[test]
fn truncated_dsf_declaring_zero_samples_is_refused() {
    let (_guard, d) = scratch("dsf-zero");
    let mut bytes = dsf_bytes(0.2);
    bytes[64..72].copy_from_slice(&0u64.to_le_bytes());
    bytes.truncate(bytes.len() * 6 / 10);
    let inp = d.join("in.dsf");
    std::fs::write(&inp, &bytes).unwrap();
    let out = d.join("out.dff");
    let e = convert_file(&inp, &out, &opts(true)).unwrap_err();
    assert!(e.to_string().contains("declares 0 samples"), "{e}");
    assert!(!out.exists());
}

// ---- FLAC: resync after damaged frames -------------------------------------------------

const BS: usize = 4096;

fn crc8(data: &[u8]) -> u8 {
    let mut c = 0u8;
    for &b in data {
        c ^= b;
        for _ in 0..8 {
            c = if c & 0x80 != 0 {
                (c << 1) ^ 0x07
            } else {
                c << 1
            };
        }
    }
    c
}

fn crc16(data: &[u8]) -> u16 {
    let mut c = 0u16;
    for &b in data {
        c ^= u16::from(b) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 {
                (c << 1) ^ 0x8005
            } else {
                c << 1
            };
        }
    }
    c
}

fn utf8_num(n: u64) -> Vec<u8> {
    if n < 0x80 {
        return vec![n as u8];
    }
    assert!(n < 0x800);
    vec![0xC0 | (n >> 6) as u8, 0x80 | (n & 0x3F) as u8]
}

/// A 16-bit stereo 44.1 kHz FLAC of verbatim frames of `BS` samples: the frame start offsets
/// are returned with the bytes.
fn flac_bytes(samples: &[[i16; 2]]) -> (Vec<u8>, Vec<usize>) {
    flac_bytes_bs(samples, BS)
}

/// The same with frames of `bs` samples (4096, or 1 to 256).
fn flac_bytes_bs(samples: &[[i16; 2]], bs: usize) -> (Vec<u8>, Vec<usize>) {
    assert_eq!(samples.len() % bs, 0);
    assert!(bs == 4096 || (1..=256).contains(&bs));
    let total = samples.len() as u64;
    let mut out = b"fLaC".to_vec();
    out.extend_from_slice(&[0x80, 0, 0, 34]);
    out.extend_from_slice(&(bs as u16).to_be_bytes());
    out.extend_from_slice(&(bs as u16).to_be_bytes());
    out.extend_from_slice(&[0; 6]);
    let packed: u64 = (44_100u64 << 44) | (1u64 << 41) | (15u64 << 36) | total;
    out.extend_from_slice(&packed.to_be_bytes());
    out.extend_from_slice(&[0; 16]);
    let mut starts = Vec::new();
    for (n, blk) in samples.chunks(bs).enumerate() {
        starts.push(out.len());
        // block size code: 12 is 4096 samples, 6 is "one byte follows, holding the size - 1"
        let mut f = vec![0xFF, 0xF8, if bs == 4096 { 0xC9 } else { 0x69 }, 0x18];
        f.extend(utf8_num(n as u64));
        if bs != 4096 {
            f.push((bs - 1) as u8);
        }
        f.push(crc8(&f));
        for ch in 0..2 {
            f.push(0x02); // verbatim subframe
            for s in blk {
                f.extend_from_slice(&s[ch].to_be_bytes());
            }
        }
        let c = crc16(&f);
        f.extend_from_slice(&c.to_be_bytes());
        out.extend(f);
    }
    (out, starts)
}

fn tone(frames: usize) -> Vec<[i16; 2]> {
    (0..frames)
        .map(|i| {
            let x = (i as f64 * 2.0 * std::f64::consts::PI * 1000.0 / 44_100.0).sin();
            [(x * 12_000.0) as i16, (x * 8_000.0) as i16 ^ (i as i16 & 3)]
        })
        .collect()
}

const NFRAMES: usize = 12;

fn flac_case(
    name: &str,
    damage: impl Fn(&mut Vec<u8>, &[usize]),
) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let (guard, d) = scratch(name);
    let (mut bytes, starts) = flac_bytes(&tone(NFRAMES * BS));
    damage(&mut bytes, &starts);
    let inp = d.join("in.flac");
    std::fs::write(&inp, &bytes).unwrap();
    (guard, d, inp)
}

/// The conversion of a clean FLAC holding `samples`.
fn reference(d: &Path, samples: &[[i16; 2]]) -> Vec<u8> {
    let (clean, _) = flac_bytes(samples);
    let p = d.join("ref.flac");
    std::fs::write(&p, clean).unwrap();
    clean_output(&p, &d.join("ref.dsf"))
}

fn silenced(from: usize, to: usize) -> Vec<[i16; 2]> {
    let mut s = tone(NFRAMES * BS);
    s[from..to].iter_mut().for_each(|x| *x = [0, 0]);
    s
}

#[test]
fn flac_corrupt_frame_becomes_silence_of_the_same_length() {
    let (_guard, d, inp) = flac_case("flac-mid", |b, st| b[st[5] + 100] ^= 0x55);
    assert!(convert_file(&inp, &d.join("refused.dsf"), &opts(false)).is_err());
    let out = d.join("out.dsf");
    let rep = convert_file(&inp, &out, &opts(true)).unwrap();
    assert_eq!(
        rep.gaps,
        vec![Gap {
            position: (5 * BS) as u64,
            length: BS as u64,
            reason: GapReason::Corrupt
        }]
    );
    assert_eq!(
        std::fs::read(&out).unwrap(),
        reference(&d, &silenced(5 * BS, 6 * BS))
    );
}

#[test]
fn flac_damaged_header_loses_sync_and_resumes_at_the_next_frame() {
    let (_guard, d, inp) = flac_case("flac-hdr", |b, st| {
        b[st[7] + 1] = 0x00; // no sync code any more
    });
    let out = d.join("out.dsf");
    let rep = convert_file(&inp, &out, &opts(true)).unwrap();
    assert_eq!(
        rep.gaps,
        vec![Gap {
            position: (7 * BS) as u64,
            length: BS as u64,
            reason: GapReason::Corrupt
        }]
    );
    assert_eq!(
        std::fs::read(&out).unwrap(),
        reference(&d, &silenced(7 * BS, 8 * BS))
    );
}

#[test]
fn flac_adjacent_damaged_frames_are_one_gap() {
    let (_guard, d, inp) = flac_case("flac-adj", |b, st| {
        b[st[3] + 50] ^= 0xFF;
        b[st[4] + 3000] ^= 0x01;
    });
    let out = d.join("out.dsf");
    let rep = convert_file(&inp, &out, &opts(true)).unwrap();
    assert_eq!(
        rep.gaps,
        vec![Gap {
            position: (3 * BS) as u64,
            length: (2 * BS) as u64,
            reason: GapReason::Corrupt
        }]
    );
    assert_eq!(
        std::fs::read(&out).unwrap(),
        reference(&d, &silenced(3 * BS, 5 * BS))
    );
}

#[test]
fn flac_truncated_in_the_last_frame_and_damaged_before() {
    let (_guard, d, inp) = flac_case("flac-cut", |b, st| {
        b[st[2] + 10] ^= 0x80;
        b.truncate(st[NFRAMES - 1] + 1000);
    });
    let out = d.join("out.dsf");
    let rep = convert_file(&inp, &out, &opts(true)).unwrap();
    assert_eq!(
        rep.gaps,
        vec![
            Gap {
                position: (2 * BS) as u64,
                length: BS as u64,
                reason: GapReason::Corrupt
            },
            Gap {
                position: ((NFRAMES - 1) * BS) as u64,
                length: BS as u64,
                reason: GapReason::Truncated
            }
        ]
    );
    let mut want = silenced(2 * BS, 3 * BS);
    want.truncate((NFRAMES - 1) * BS);
    assert_eq!(std::fs::read(&out).unwrap(), reference(&d, &want));
}

#[test]
fn flac_whole_file_converts_as_without_salvage() {
    let (_guard, d, inp) = flac_case("flac-whole", |_, _| {});
    let (a, b) = (d.join("a.dsf"), d.join("b.dsf"));
    let ra = convert_file(&inp, &a, &opts(true)).unwrap();
    convert_file(&inp, &b, &opts(false)).unwrap();
    assert!(ra.gaps.is_empty());
    assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
}

#[test]
fn flac_garbage_after_the_header_is_bounded() {
    let (_guard, d, inp) = flac_case("flac-junk", |b, st| {
        for (i, x) in b[st[1] + 10..].iter_mut().enumerate() {
            *x = (i * 7 + 3) as u8;
        }
    });
    let out = d.join("out.dsf");
    let rep = convert_file(&inp, &out, &opts(true)).unwrap();
    assert_eq!(rep.gaps.len(), 1);
    assert_eq!(rep.gaps[0].position, BS as u64);
}

/// A reader that counts the bytes it returns.
struct Counting {
    inner: Cursor<Vec<u8>>,
    n: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl std::io::Read for Counting {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let k = self.inner.read(buf)?;
        self.n
            .fetch_add(k as u64, std::sync::atomic::Ordering::Relaxed);
        Ok(k)
    }
}

impl std::io::Seek for Counting {
    fn seek(&mut self, p: std::io::SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(p)
    }
}

fn utf8_wide(n: u64) -> Vec<u8> {
    match n {
        0..=0x7F => vec![n as u8],
        0x80..=0x7FF => vec![0xC0 | (n >> 6) as u8, 0x80 | (n & 0x3F) as u8],
        0x800..=0xFFFF => vec![
            0xE0 | (n >> 12) as u8,
            0x80 | ((n >> 6) & 0x3F) as u8,
            0x80 | (n & 0x3F) as u8,
        ],
        _ => vec![
            0xF0 | (n >> 18) as u8,
            0x80 | ((n >> 12) & 0x3F) as u8,
            0x80 | ((n >> 6) & 0x3F) as u8,
            0x80 | (n & 0x3F) as u8,
        ],
    }
}

#[test]
fn flac_many_tiny_frames_with_a_huge_block_size_cost_bounded_reads() {
    // 8 channels, 32 bits, blocks of 65536 samples: a frame may be about 2.6 MB long, but
    // each frame here is about a dozen bytes (header, one byte, CRC-16)
    const N: u64 = 200_000;
    let mut f = b"fLaC".to_vec();
    f.extend_from_slice(&[0x80, 0, 0, 34]);
    f.extend_from_slice(&65_535u16.to_be_bytes());
    f.extend_from_slice(&65_535u16.to_be_bytes());
    f.extend_from_slice(&[0; 6]);
    // declares more samples than the frames can decode to
    let packed: u64 = (44_100u64 << 44) | (7u64 << 41) | (31u64 << 36) | (N * 65_536);
    f.extend_from_slice(&packed.to_be_bytes());
    f.extend_from_slice(&[0; 16]);
    for n in 0..N {
        let mut h = vec![0xFF, 0xF8, 0x70, 0x70];
        h.extend(utf8_wide(n));
        h.extend_from_slice(&[0xFF, 0xFF]);
        h.push(crc8(&h));
        h.push(0x00);
        let c = crc16(&h);
        h.extend_from_slice(&c.to_be_bytes());
        f.extend(h);
    }
    let len = f.len() as u64;
    let n = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let started = std::time::Instant::now();
    let _ = salvage_with(&mut || {
        Ok(Counting {
            inner: Cursor::new(f.clone()),
            n: n.clone(),
        })
    });
    let read = n.load(std::sync::atomic::Ordering::Relaxed);
    // the walk's budget is 32 times the length plus 16 MiB; the rest is the small reads
    assert!(
        read <= 40 * len + (40 << 20),
        "read {read} bytes of a {len}-byte file"
    );
    assert!(started.elapsed().as_secs() < 60, "took too long");
}

// ---- FLAC: truncation alone -------------------------------------------------------------

/// A FLAC cut at `cut(frame starts)` bytes keeps its first `kept` frames: the rest is one
/// truncation gap, and the output is the conversion of a clean file of those frames.
fn flac_cut_keeps(name: &str, cut: impl Fn(&[usize]) -> usize, kept: usize) {
    let (_guard, d, inp) = flac_case(name, |b, st| b.truncate(cut(st)));
    let out = d.join("out.dsf");
    let rep = convert_file(&inp, &out, &opts(true)).unwrap();
    assert!(rep.damaged());
    assert_eq!(
        rep.gaps,
        vec![Gap {
            position: (kept * BS) as u64,
            length: ((NFRAMES - kept) * BS) as u64,
            reason: GapReason::Truncated
        }]
    );
    assert_eq!(
        std::fs::read(&out).unwrap(),
        reference(&d, &tone(kept * BS))
    );
}

#[test]
fn flac_truncated_at_a_frame_boundary_keeps_every_whole_frame() {
    flac_cut_keeps("flac-cut-boundary", |st| st[7], 7);
}

#[test]
fn flac_truncated_inside_a_frame_keeps_the_frames_before_it() {
    flac_cut_keeps("flac-cut-inside", |st| st[4] + 5000, 4);
}

#[test]
fn flac_truncated_inside_a_frame_header_keeps_the_frames_before_it() {
    // The reader only knows a frame is whole once it has seen the next frame's header, so a
    // cut inside that header costs the frame before it too: 8 frames are kept, not 9.
    flac_cut_keeps("flac-cut-header", |st| st[9] + 3, 8);
}

#[test]
fn flac_truncated_before_the_end_of_its_first_frame_is_an_error() {
    for (name, cut) in [("flac-cut-first", 42 + 9000), ("flac-cut-streaminfo", 30)] {
        let (_guard, d, inp) = flac_case(name, |b, _| b.truncate(cut));
        let out = d.join("out.dsf");
        assert!(convert_file(&inp, &out, &opts(true)).is_err(), "{name}");
        assert!(!out.exists(), "{name}");
    }
}

// ---- FLAC seeds of the salvage fuzz target ----------------------------------------------

/// Frame length of the seed files: small, so that the fuzzer's inputs stay short.
const SEED_BS: usize = 16;
const SEED_FRAMES: usize = 8;

/// The audio of the seed files: integers only, so the bytes are the same on every platform.
fn seed_samples() -> Vec<[i16; 2]> {
    (0..(SEED_FRAMES * SEED_BS) as i32)
        .map(|i| {
            [
                ((i * 37 % 200 - 100) * 50) as i16,
                ((i * 53 % 160 - 80) * 40) as i16,
            ]
        })
        .collect()
}

/// The seed files of the salvage fuzz target, by name: a whole FLAC, one with a damaged
/// frame in the middle, and one cut inside its last but one frame.
fn seeds() -> [(&'static str, Vec<u8>); 3] {
    let (clean, st) = flac_bytes_bs(&seed_samples(), SEED_BS);
    let mut corrupt = clean.clone();
    corrupt[st[3] + 20] ^= 0x55;
    let cut = clean[..st[6] + 30].to_vec();
    [
        ("flac-clean.flac", clean),
        ("flac-corrupt-frame.flac", corrupt),
        ("flac-truncated.flac", cut),
    ]
}

/// What salvage makes of `bytes`: the frames the input declares (all of them readable) and
/// the gaps.
fn salvaged_pcm(bytes: &[u8]) -> Option<(u64, Vec<Gap>)> {
    let src = bytes.to_vec();
    let (inp, gaps) = salvage_with(&mut || Ok(Cursor::new(src.clone()))).ok()?;
    let Input::Pcm(mut r) = inp else {
        panic!("PCM expected")
    };
    let frames = r.info().frames;
    let mut bufs = vec![Vec::new(); usize::from(r.info().channels)];
    let mut got = 0u64;
    loop {
        let n = r.read_frames(4096, &mut bufs).unwrap();
        if n == 0 {
            break;
        }
        got += n as u64;
        bufs.iter_mut().for_each(Vec::clear);
    }
    assert_eq!(got, frames);
    Some((frames, gaps))
}

/// The seeds are what this file generates, and salvage reads them as designed. The fuzz
/// directory is not part of the published crate: without it there is nothing to compare.
#[test]
fn flac_fuzz_seeds_are_current_and_salvage_as_designed() {
    let (bs, total) = (SEED_BS as u64, (SEED_FRAMES * SEED_BS) as u64);
    let want = [
        (total, vec![]),
        (
            total,
            vec![Gap {
                position: 3 * bs,
                length: bs,
                reason: GapReason::Corrupt,
            }],
        ),
        (
            6 * bs,
            vec![Gap {
                position: 6 * bs,
                length: 2 * bs,
                reason: GapReason::Truncated,
            }],
        ),
    ];
    let fuzz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz");
    for ((name, bytes), want) in seeds().into_iter().zip(want) {
        assert_eq!(salvaged_pcm(&bytes), Some(want), "{name}");
        if fuzz.is_dir() {
            let file = fuzz.join("seeds/salvage").join(name);
            assert_eq!(
                std::fs::read(&file).ok().as_deref(),
                Some(&bytes[..]),
                "{} is not the seed this test generates",
                file.display()
            );
        }
    }
}

// ---- DSF and DFF seeds of the salvage fuzz target ---------------------------------------

/// The DSF and DFF seed files of the salvage fuzz target: 0.004 s of a stereo sine at DSD64
/// (one DSF block per channel), whole, and for DFF cut three quarters in. A DSF file this short
/// has no whole block to keep when cut, so there is no cut DSF seed; the fuzzer makes those.
fn dsd_seeds() -> [(&'static str, Vec<u8>); 3] {
    let s = Sine {
        freq: 1000,
        level_db: -6.0,
        seconds: 0.004,
        channels: 2,
    };
    let mut w = DsfWriter::new(Cursor::new(Vec::new()), 2, 44_100 * 64, None).unwrap();
    testsignal::write_dsd_to(&mut w, 64, &s).unwrap();
    let dsf = w.into_inner().into_inner();
    let d = scratch("seeds");
    let p = d.join("seed.dff");
    testsignal::write_dsd(&p, 64, &s).unwrap();
    let dff = std::fs::read(&p).unwrap();
    let _ = std::fs::remove_dir_all(&d);
    let dff_cut = dff[..dff.len() / 4 * 3].to_vec();
    [
        ("dsf-clean.dsf", dsf),
        ("dff-clean.dff", dff),
        ("dff-truncated.dff", dff_cut),
    ]
}

/// The DSF and DFF seeds are what `dsd_seeds` generates, and salvage reads them as
/// designed: the whole ones without a gap, the cut ones with one truncation gap. Run with
/// `DSDUP_WRITE_SEEDS=1` to write them into `fuzz/seeds/salvage` (after a change on purpose).
#[test]
fn dsd_fuzz_seeds_are_current_and_salvage_as_designed() {
    let fuzz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz");
    for (name, bytes) in dsd_seeds() {
        let src = bytes.clone();
        let (inp, gaps) = salvage_with(&mut || Ok(Cursor::new(src.clone()))).expect(name);
        let Input::Dsd(r) = inp else {
            panic!("{name}: DSD expected")
        };
        assert!(r.info().samples > 0, "{name}");
        if name.contains("clean") {
            assert!(gaps.is_empty(), "{name}: {gaps:?}");
        } else {
            assert_eq!(gaps.len(), 1, "{name}: {gaps:?}");
            assert_eq!(gaps[0].reason, GapReason::Truncated, "{name}");
        }
        if fuzz.is_dir() {
            let file = fuzz.join("seeds/salvage").join(name);
            if std::env::var_os("DSDUP_WRITE_SEEDS").is_some() {
                std::fs::write(&file, &bytes).unwrap();
            }
            assert_eq!(
                std::fs::read(&file).ok().as_deref(),
                Some(&bytes[..]),
                "{} is not the seed this test generates",
                file.display()
            );
        }
    }
}

/// A small FLAC cut at every length: never a panic; when it opens, it holds exactly the
/// whole frames before the cut and reports the rest as one truncation gap.
#[test]
fn flac_every_cut_keeps_exactly_the_whole_frames() {
    let (full, st) = flac_bytes_bs(&seed_samples(), SEED_BS);
    let (bs, total) = (SEED_BS as u64, (SEED_FRAMES * SEED_BS) as u64);
    for cut in 0..full.len() {
        // frames that end at or before the cut
        let whole = st[1..].iter().filter(|&&s| s <= cut).count() as u64;
        let got = salvaged_pcm(&full[..cut]);
        if whole == 0 {
            assert_eq!(got, None, "cut {cut}");
            continue;
        }
        let gap = Gap {
            position: whole * bs,
            length: total - whole * bs,
            reason: GapReason::Truncated,
        };
        assert_eq!(got, Some((whole * bs, vec![gap])), "cut {cut}");
    }
    assert_eq!(salvaged_pcm(&full), Some((total, vec![])));
}

/// The tag note (`FileOutput::salvage_note`): written into a damaged file's DSF output, alone
/// or with the `--tag` values; absent when off, and absent when the input was whole. The audio
/// is the same either way.
#[test]
fn salvage_note_is_written_to_the_tag_of_a_damaged_output() {
    use dsd_upsample::{convert_file_to, FileOutput};
    let (_guard, d) = scratch("note");
    let full = dsf_bytes(0.5);
    let (inp, whole) = (d.join("in.dsf"), d.join("whole.dsf"));
    std::fs::write(&whole, &full).unwrap();
    let (_, declared) = dsd_data(&whole);
    std::fs::write(&inp, &full[..92 + 20 * 8192 + 1000]).unwrap();
    let good_bits = 20 * 4096 * 8;
    let missing = declared - good_bits;
    let note = format!(
        "damaged input converted in salvage mode: 1 gap(s), {missing} samples per channel \
         missing; first gap at sample {good_bits}, {missing} samples, truncated"
    );
    let tag_of = |p: &Path| {
        let r = DsfReader::new(std::io::BufReader::new(std::fs::File::open(p).unwrap())).unwrap();
        r.metadata().map(<[u8]>::to_vec)
    };
    let run = |name: &str, file: FileOutput, src: &Path| {
        let out = d.join(name);
        let rep = convert_file_to(src, &out, &opts(true), &file, None).unwrap();
        (tag_of(&out), rep)
    };
    let on = FileOutput {
        salvage_note: true,
        ..FileOutput::default()
    };
    // off: no tag; on: the note alone
    assert_eq!(run("off.dsf", FileOutput::default(), &inp).0, None);
    let n = ("salvage".to_string(), note);
    let (t, rep) = run("on.dsf", on.clone(), &inp);
    assert!(rep.damaged());
    assert_eq!(
        t,
        Some(dsd_upsample::id3::tag(std::slice::from_ref(&n)).unwrap())
    );
    // with --tag values: appended after them
    let mut tags = vec![("title".to_string(), "T".to_string())];
    let with = FileOutput {
        tags: tags.clone(),
        salvage_note: true,
        ..FileOutput::default()
    };
    tags.push(n);
    assert_eq!(
        run("tags.dsf", with, &inp).0,
        Some(dsd_upsample::id3::tag(&tags).unwrap())
    );
    // a whole input: no note
    assert_eq!(run("whole_out.dsf", on, &whole).0, None);
}
