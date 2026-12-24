// SPDX-License-Identifier: MIT OR Apache-2.0
//! Room correction: the filter's effect on the output (measured on the bits), its delay
//! removal, the refusals, threads and streams, and a golden hash of a conversion with a
//! test filter (the same on every platform).

use dsd_upsample::dsd2pcm::wav::{WavFormat, WavReader};
use dsd_upsample::io::{DsdRead, DsdWrite, PcmRead};
use dsd_upsample::testsignal::{self, Sine};
use dsd_upsample::Input;
use dsd_upsample::{convert, InputFormat, Options, Output, Room, Stream};
use sha2::{Digest, Sha256};
use std::io::Cursor;
use std::sync::Arc;

const MULT: u32 = 128;
const FOUT: f64 = 44_100.0 * 128.0;

/// Collects every channel's bytes.
struct Collect(Vec<Vec<u8>>);

impl DsdWrite for Collect {
    fn write_bytes(&mut self, d: &[Vec<u8>]) -> dsd_upsample::dsd2pcm::Result<()> {
        if self.0.is_empty() {
            self.0 = vec![Vec::new(); d.len()];
        }
        for (a, b) in self.0.iter_mut().zip(d) {
            a.extend_from_slice(b);
        }
        Ok(())
    }
    fn finish(&mut self, _: u64) -> dsd_upsample::dsd2pcm::Result<()> {
        Ok(())
    }
}

fn wav(fs: u32, freq: u32, level_db: f64, seconds: f64, channels: u16) -> Vec<u8> {
    testsignal::write_wav_to(
        Cursor::new(Vec::new()),
        fs,
        WavFormat::F32,
        &Sine {
            freq,
            level_db,
            seconds,
            channels,
        },
    )
    .unwrap()
    .into_inner()
}

fn pcm(w: &[u8]) -> Input {
    Input::Pcm(Box::new(WavReader::new(Cursor::new(w.to_vec())).unwrap()))
}

fn opts(room: Option<Room>) -> Options {
    let mut o = Options::new(Output::Dsd { mult: MULT });
    o.room = room.map(Arc::new);
    o
}

fn run(w: &[u8], o: &Options) -> (Vec<Vec<u8>>, dsd_upsample::Report) {
    let mut sink = Collect(Vec::new());
    let rep = convert(pcm(w), &mut sink, o).unwrap();
    (sink.0, rep)
}

/// A one-pole low-pass added to the signal: gain 2 (+6.02 dB) at DC, 1 above a few
/// hundred Hz; corner near 100 Hz at 44.1 kHz. Built from additions and multiplications
/// only, so the taps are the same everywhere.
fn shelf(len: usize) -> Vec<f64> {
    shelf_with(len, 0.985_858)
}

/// A shelf with pole `p`; the channels of one filter must have the same length.
fn shelf_with(len: usize, p: f64) -> Vec<f64> {
    let g = 1.0 - p;
    let mut h = vec![0.0; len];
    let mut pk = 1.0;
    for v in h.iter_mut() {
        *v = g * pk;
        pk *= p;
    }
    h[0] += 1.0;
    h
}

/// The filter's gain at `f` Hz (taps at `fs`), from the taps.
fn gain_at(h: &[f64], fs: f64, f: f64) -> f64 {
    let w = std::f64::consts::TAU * f / fs;
    let (mut re, mut im) = (0.0, 0.0);
    for (k, v) in h.iter().enumerate() {
        re += v * (w * k as f64).cos();
        im -= v * (w * k as f64).sin();
    }
    re.hypot(im)
}

/// Amplitude and phase of the tone `f` Hz in a bit stream, over `t0..t1` seconds (a whole
/// number of cycles).
fn tone(bytes: &[u8], f: f64, t0: f64, t1: f64) -> (f64, f64) {
    tone_at(bytes, FOUT, f, t0, t1)
}

/// [`tone`] in a bit stream of `fout` bits per second.
fn tone_at(bytes: &[u8], fout: f64, f: f64, t0: f64, t1: f64) -> (f64, f64) {
    let (a, b) = ((t0 * fout) as usize, (t1 * fout) as usize);
    let w = std::f64::consts::TAU * f / fout;
    let (mut c, mut s) = (0.0, 0.0);
    for n in a..b {
        let bit = (bytes[n / 8] >> (7 - n % 8)) & 1;
        let v = if bit == 1 { 1.0 } else { -1.0 };
        let ph = w * n as f64;
        c += v * ph.cos();
        s += v * ph.sin();
    }
    let k = 2.0 / (b - a) as f64;
    ((c * k).hypot(s * k), s.atan2(c))
}

fn db(x: f64) -> f64 {
    20.0 * x.log10()
}

#[test]
fn the_filter_shows_in_the_output() {
    let h = shelf(4096);
    for (f, secs) in [(50u32, 1.5), (5000, 1.5)] {
        let w = wav(44_100, f, -20.0, secs, 1);
        let plain = run(&w, &opts(None)).0;
        let (out, rep) = run(&w, &opts(Some(Room::new(44_100, vec![h.clone()]).unwrap())));
        assert!(rep.counters.iter().all(|k| k.limited == 0 && k.resets == 0));
        let (a0, _) = tone(&plain[0], f64::from(f), 0.5, 1.4);
        let (a1, _) = tone(&out[0], f64::from(f), 0.5, 1.4);
        let want = db(gain_at(&h, 44_100.0, f64::from(f)));
        let got = db(a1 / a0);
        assert!(
            (got - want).abs() < 0.1,
            "{f} Hz: measured {got:.3} dB, filter {want:.3} dB"
        );
    }
}

/// The filter's delay is removed: a pure delay of 100 samples leaves the tone's phase
/// where it was.
#[test]
fn delay_is_removed() {
    let w = wav(44_100, 1000, -20.0, 1.5, 1);
    let plain = run(&w, &opts(None)).0;
    let mut h = vec![0.0; 300];
    h[100] = 1.0;
    let room = Room::new(44_100, vec![h]).unwrap();
    assert_eq!(room.delay(), 100);
    let (out, rep) = run(&w, &opts(Some(room)));
    assert_eq!(rep.out_samples, plain_len(&w));
    let (a0, p0) = tone(&plain[0], 1000.0, 0.5, 1.4);
    let (a1, p1) = tone(&out[0], 1000.0, 0.5, 1.4);
    assert!((db(a1 / a0)).abs() < 0.05, "{}", db(a1 / a0));
    assert!((p1 - p0).abs() < 0.01, "phase {p0} -> {p1}");
    assert_eq!(out[0].len(), plain[0].len());
}

fn plain_len(w: &[u8]) -> u64 {
    let r = WavReader::new(Cursor::new(w.to_vec())).unwrap();
    r.info().frames * u64::from(MULT) * 44_100 / 44_100
}

/// A filter at 88.2 kHz works on 44.1 kHz and 88.2 kHz input; one at 44.1 kHz does not fit
/// 88.2 kHz input, nor DSD input; a PCM output and wrong channel counts are refused.
#[test]
fn rates_and_channels_that_do_not_fit_are_refused() {
    let one = |rate| Room::new(rate, vec![shelf(64)]).unwrap();
    let w44 = wav(44_100, 1000, -20.0, 0.1, 1);
    let w88 = wav(88_200, 1000, -20.0, 0.1, 1);
    let mut sink = Collect(Vec::new());
    assert!(convert(pcm(&w44), &mut sink, &opts(Some(one(88_200)))).is_ok());
    assert!(convert(pcm(&w88), &mut sink, &opts(Some(one(88_200)))).is_ok());
    assert!(convert(pcm(&w88), &mut sink, &opts(Some(one(176_400)))).is_ok());
    let e = convert(pcm(&w88), &mut sink, &opts(Some(one(44_100)))).unwrap_err();
    assert!(e.to_string().contains("does not fit"), "{e}");
    // a mono filter serves two channels; two filters do not serve one or three
    let w2 = wav(44_100, 1000, -20.0, 0.1, 2);
    assert!(convert(pcm(&w2), &mut sink, &opts(Some(one(44_100)))).is_ok());
    let two = Room::new(44_100, vec![shelf(64), shelf(64)]).unwrap();
    assert!(convert(pcm(&w2), &mut sink, &opts(Some(two.clone()))).is_ok());
    assert!(convert(pcm(&w44), &mut sink, &opts(Some(two))).is_err());
    // DSD input
    let mut d =
        dsd_upsample::dsd2pcm::dsf::DsfWriter::new(Cursor::new(Vec::new()), 1, 2_822_400, None)
            .unwrap();
    testsignal::write_dsd_to(
        &mut d,
        64,
        &Sine {
            freq: 1000,
            level_db: -6.0,
            seconds: 0.05,
            channels: 1,
        },
    )
    .unwrap();
    let bytes = d.into_inner().into_inner();
    let dsd = Input::Dsd(Box::new(
        dsd_upsample::dsd2pcm::dsf::DsfReader::new(Cursor::new(bytes.clone())).unwrap(),
    ));
    assert!(convert(dsd, &mut sink, &opts(Some(one(44_100)))).is_err());
    let dsd = Input::Dsd(Box::new(
        dsd_upsample::dsd2pcm::dsf::DsfReader::new(Cursor::new(bytes)).unwrap(),
    ));
    assert!(convert(dsd, &mut sink, &opts(Some(one(352_800)))).is_ok());
    // PCM output
    let mut o = Options::new(Output::Pcm(dsd_upsample::dsd2pcm::PcmRate::Hz88200));
    o.room = Some(Arc::new(one(44_100)));
    assert!(o.validate().is_err());
}

/// The longest filter with its peak at the last tap, on DSD256 input: the idle chunks after
/// the end of the input are shortest there (2048 samples at 352.8 kHz), and 64 of them cover
/// only the filter's delay. The conversion, on one thread and on several, and the stream end
/// normally, and the tone is where it was.
#[test]
fn the_longest_delay_at_dsd256_completes() {
    let mut d =
        dsd_upsample::dsd2pcm::dsf::DsfWriter::new(Cursor::new(Vec::new()), 1, 11_289_600, None)
            .unwrap();
    let s = Sine {
        freq: 1000,
        level_db: -6.0,
        seconds: 0.03,
        channels: 1,
    };
    testsignal::write_dsd_to(&mut d, 256, &s).unwrap();
    let bytes = d.into_inner().into_inner();
    let open = || dsd_upsample::dsd2pcm::dsf::DsfReader::new(Cursor::new(bytes.clone())).unwrap();
    let mut h = vec![0.0; dsd_upsample::room::MAX_TAPS];
    *h.last_mut().unwrap() = 1.0;
    let room = Room::new(352_800, vec![h]).unwrap();
    let mut o = Options::new(Output::Dsd { mult: 256 });
    let conv = |o: &Options| {
        let mut sink = Collect(Vec::new());
        let rep = convert(Input::Dsd(Box::new(open())), &mut sink, o).unwrap();
        (sink.0, rep.out_samples)
    };
    let (plain, n) = conv(&o);
    o.room = Some(Arc::new(room));
    let (out, n_room) = conv(&o);
    assert_eq!((n_room, out[0].len()), (n, plain[0].len()));
    let (a0, p0) = tone_at(&plain[0], 11_289_600.0, 1000.0, 0.01, 0.02);
    let (a1, p1) = tone_at(&out[0], 11_289_600.0, 1000.0, 0.01, 0.02);
    assert!(db(a1 / a0).abs() < 0.05, "{}", db(a1 / a0));
    assert!((p1 - p0).abs() < 0.01, "phase {p0} -> {p1}");

    o.threads = false;
    assert_eq!(conv(&o).0, out, "one thread");

    let mut ch = vec![Vec::new()];
    let mut r = open();
    while r.read_bytes(4096, &mut ch).unwrap() > 0 {}
    let mut st = Stream::new(InputFormat::Dsd { rate: 11_289_600 }, 1, &o).unwrap();
    let mut got = Collect(Vec::new());
    let mut emit = |d: &[Vec<u8>]| Ok(got.write_bytes(d)?);
    st.push_dsd(&[&ch[0]], &mut emit).unwrap();
    assert_eq!(st.finish_exact(n, &mut emit).unwrap(), n);
    assert_eq!(got.0, out, "stream");
}

#[test]
fn threads_and_streams_give_the_same_bytes() {
    let w = wav(44_100, 1000, -20.0, 0.4, 2);
    let room = Room::new(44_100, vec![shelf(3000), shelf_with(3000, 0.98)]).unwrap();
    let mut o = opts(Some(room));
    let (a, _) = run(&w, &o);
    o.threads = false;
    let (b, _) = run(&w, &o);
    assert_eq!(a, b, "threads");
    // the same through a Stream, pushed in odd pieces
    let mut r = WavReader::new(Cursor::new(w)).unwrap();
    let mut ch = vec![Vec::new(), Vec::new()];
    while r.read_frames(4096, &mut ch).unwrap() > 0 {}
    let mut st = Stream::new(InputFormat::Pcm { rate: 44_100 }, 2, &o).unwrap();
    let mut got = Collect(Vec::new());
    let mut emit = |d: &[Vec<u8>]| got.write_bytes(d).map_err(dsd_upsample::Error::from);
    let mut at = 0;
    for n in [1usize, 999, 2048, 5000, 777].iter().cycle() {
        if at >= ch[0].len() {
            break;
        }
        let to = (at + n).min(ch[0].len());
        st.push_pcm(&[&ch[0][at..to], &ch[1][at..to]], &mut emit)
            .unwrap();
        at = to;
    }
    st.finish(&mut emit).unwrap();
    assert_eq!(got.0, a, "stream");
}

/// Golden hash of a conversion with the test filter (stereo, two different filters, the
/// 48 kHz family and the 44.1 kHz family), the same on x86-64 and AArch64.
#[test]
fn golden_hash_with_a_filter() {
    let room = Room::new(88_200, vec![shelf(2500), shelf_with(2500, 0.98)]).unwrap();
    let mut h = Sha256::new();
    for fs in [44_100u32, 48_000] {
        let w = wav(fs, 1000, -20.0, 0.1, 2);
        let (out, _) = run(&w, &opts(Some(room.clone())));
        for c in &out {
            h.update(c);
        }
    }
    let got: String = h.finalize().iter().map(|x| format!("{x:02x}")).collect();
    assert_eq!(got, GOLDEN, "golden hash with a room filter");
}

const GOLDEN: &str = "804acaa889518ebf32851a8568a06ab674c39edd9cd67df00ef5b0acef0ac33b";
