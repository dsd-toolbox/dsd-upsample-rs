// SPDX-License-Identifier: MIT OR Apache-2.0
//! The registration gate: every entry of the registry is measured, and an entry that is not
//! stable fails this test, so it cannot be registered.
//!
//! For every registered modulator (selected by name through `Options::modulator`):
//! - stability on hot and ultrasonic input: full-scale squares, steps, and full-scale sines
//!   at 100 kHz and 150 kHz (352.8 kHz input) never clip a state or reset the modulator;
//! - in-band figures: SINAD of a -6 dBFS 1 kHz sine over 20 Hz to 20 kHz (Hann window), printed
//!   as `registry-gate: <name> ...` and held to a floor that every entry must meet.
//!
//! The registry lists must name exactly the kinds the code can select.

use dsd_upsample::registry::{self, ModulatorKind};
use dsd_upsample::{InputFormat, Options, Output, Stream};

/// Lowest in-band SINAD (dB) any registered modulator may show in this measurement.
const SINAD_FLOOR_DB: f64 = 45.0;

const DSD64_RATE: f64 = 2_822_400.0;
const FFT_LEN: usize = 1 << 19;

fn options(kind: ModulatorKind) -> Options {
    let mut o = Options::new(Output::Dsd { mult: 64 });
    o.modulator = kind;
    o
}

fn sine(fs: f64, f: f64, amp: f64, n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| amp * (2.0 * std::f64::consts::PI * f * i as f64 / fs).sin())
        .collect()
}

/// In-place radix-2 FFT.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// Converts the channels of `sigs` (PCM at `fs`) and returns the counters and channel 0's bits.
fn convert(
    kind: ModulatorKind,
    fs: u32,
    sigs: &[Vec<f64>],
) -> (Vec<dsd_upsample::modulator::Counters>, Vec<u8>) {
    let o = options(kind);
    let mut s = Stream::new(InputFormat::Pcm { rate: fs }, sigs.len() as u16, &o).unwrap();
    let mut bytes: Vec<u8> = Vec::new();
    let mut sink = |c: &[Vec<u8>]| {
        bytes.extend_from_slice(&c[0]);
        Ok(())
    };
    let n = sigs[0].len();
    let mut a = 0;
    while a < n {
        let b = (a + 8192).min(n);
        let chans: Vec<&[f64]> = sigs.iter().map(|x| &x[a..b]).collect();
        s.push_pcm(&chans, &mut sink).unwrap();
        a = b;
    }
    s.finish(&mut sink).unwrap();
    (s.counters(), bytes)
}

#[test]
fn registry_names_exactly_the_selectable_modulators() {
    let names: Vec<&str> = registry::modulators().iter().map(|e| e.name).collect();
    let kinds: Vec<&str> = ModulatorKind::ALL.iter().map(|k| k.name()).collect();
    assert_eq!(names, kinds);
    for e in registry::modulators() {
        e.check().unwrap();
    }
}

#[test]
fn every_registered_modulator_is_stable_on_hot_and_ultrasonic_input() {
    let mut bad = Vec::new();
    for kind in ModulatorKind::ALL {
        // 88.2 kHz: full-scale squares and steps.
        let fs = 88_200.0;
        let n = 44_100;
        let square = |half: usize| -> Vec<f64> {
            (0..n)
                .map(|i| if (i / half) % 2 == 0 { 1.0 } else { -1.0 })
                .collect()
        };
        let sigs = vec![
            square(1),
            square(4),
            square(441),
            sine(fs, 20_000.0, 1.0, n),
        ];
        let (k, _) = convert(kind, 88_200, &sigs);
        let names = ["square fs/2", "square fs/8", "step 100 Hz", "sine 20 kHz"];
        for (c, name) in k.iter().zip(names) {
            if c.clipped > 0 || c.resets > 0 {
                bad.push(format!("{kind}: {name}: {c:?}"));
            }
        }
        // 352.8 kHz: ultrasonic full-scale sines.
        let fs = 352_800.0;
        let n = 176_400;
        let sigs = vec![sine(fs, 100_000.0, 1.0, n), sine(fs, 150_000.0, 1.0, n)];
        let (k, _) = convert(kind, 352_800, &sigs);
        for (c, name) in k.iter().zip(["sine 100 kHz", "sine 150 kHz"]) {
            if c.clipped > 0 || c.resets > 0 {
                bad.push(format!("{kind}: {name}: {c:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "overload:\n{}", bad.join("\n"));
}

#[test]
fn every_registered_modulator_meets_the_in_band_sinad_floor() {
    let mut bad = Vec::new();
    for kind in ModulatorKind::ALL {
        let x = vec![sine(88_200.0, 1000.0, 0.5, 88_200 / 2 + 10_000)];
        let (_, bytes) = convert(kind, 88_200, &x);
        let nbits = bytes.len() * 8;
        assert!(nbits > FFT_LEN + 65_536, "{kind}: only {nbits} bits");
        // the last FFT_LEN bits, MSB first, 1 = +1
        let start = nbits - FFT_LEN;
        let mut re: Vec<f64> = (0..FFT_LEN)
            .map(|i| {
                let b = start + i;
                let bit = (bytes[b / 8] >> (7 - b % 8)) & 1;
                let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / FFT_LEN as f64).cos();
                if bit == 1 {
                    w
                } else {
                    -w
                }
            })
            .collect();
        let mut im = vec![0.0; FFT_LEN];
        fft(&mut re, &mut im);
        let df = DSD64_RATE / FFT_LEN as f64;
        let bin = |f: f64| (f / df).round() as usize;
        let (lo, hi, t) = (bin(20.0), bin(20_000.0), bin(1000.0));
        let p = |i: usize| re[i] * re[i] + im[i] * im[i];
        let sig: f64 = (t - 5..=t + 5).map(p).sum();
        let noise: f64 = (lo..=hi).filter(|i| i.abs_diff(t) > 5).map(p).sum();
        let sinad = 10.0 * (sig / noise).log10();
        println!("registry-gate: {kind} sinad_db={sinad:.1} (1 kHz, -6 dBFS, 20 Hz-20 kHz, DSD64)");
        if sinad.is_nan() || sinad < SINAD_FLOOR_DB {
            bad.push(format!("{kind}: SINAD {sinad:.1} dB < {SINAD_FLOOR_DB}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
