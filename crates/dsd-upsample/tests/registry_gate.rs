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
//! For every registered filter (a `FilterPreset`, selected through `Options::filter`):
//! - stability: full-scale squares and a step from 44.1 kHz and 352.8 kHz PCM never clip a
//!   state or reset the modulator;
//! - pass band: tones at 1 kHz and 16 kHz (inside every preset's flat band) come out at the
//!   same level within 0.1 dB, and SINAD over 20 Hz to 20 kHz meets the same floor.
//!
//! An entry that cannot meet a limit declares a reasoned `gate_exception` in its registry
//! record; the gate prints it and skips the entry. The registry lists must name exactly the
//! kinds the code can select. How to add an entry: `CONTRIBUTING.md`, "Adding a filter or a modulator".

use dsd_upsample::registry::{self, ModulatorKind};
use dsd_upsample::{FilterPreset, InputFormat, Options, Output, Stream};

/// Lowest in-band SINAD (dB) any registered modulator may show in this measurement.
const SINAD_FLOOR_DB: f64 = 45.0;

const DSD64_RATE: f64 = 2_822_400.0;
const FFT_LEN: usize = 1 << 19;

/// The registry record of the modulator or filter called `name`.
fn exception(list: &[registry::Entry], name: &str) -> Option<&'static str> {
    let why = list.iter().find(|e| e.name == name)?.gate_exception?;
    println!("registry-gate: {name}: exception: {why}");
    Some(why)
}

fn options(kind: ModulatorKind, mult: u32) -> Options {
    let mut o = Options::new(Output::Dsd { mult });
    o.modulator = kind;
    o
}

/// Every modulator without an exception, at DSD64 or at each rate it is made for.
fn modulators() -> impl Iterator<Item = (ModulatorKind, u32)> {
    ModulatorKind::ALL
        .into_iter()
        .filter(|kind| exception(registry::modulators(), kind.name()).is_none())
        .flat_map(|kind| {
            let rates = kind.only_rates().unwrap_or(&[64]);
            rates.iter().map(move |&mult| (kind, mult))
        })
}

fn filter_options(filter: FilterPreset) -> Options {
    let mut o = Options::new(Output::Dsd { mult: 64 });
    o.filter = filter;
    o
}

/// Hann-windowed power spectrum of the last `FFT_LEN` bits of `bytes` (MSB first, 1 = +1).
fn spectrum(bytes: &[u8]) -> Vec<f64> {
    let nbits = bytes.len() * 8;
    assert!(nbits > FFT_LEN + 65_536, "only {nbits} bits");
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
    re.iter().zip(&im).map(|(a, b)| a * a + b * b).collect()
}

/// Power of the tone at `f` (11 bins) and the power over 20 Hz to 20 kHz outside the tones
/// at `tones`, from the spectrum of bits at `rate` Hz.
fn tone_and_noise(p: &[f64], rate: f64, f: f64, tones: &[f64]) -> (f64, f64) {
    let df = rate / FFT_LEN as f64;
    let bin = |f: f64| (f / df).round() as usize;
    let t = bin(f);
    let sig: f64 = (t - 5..=t + 5).map(|i| p[i]).sum();
    let noise: f64 = (bin(20.0)..=bin(20_000.0))
        .filter(|i| tones.iter().all(|&g| i.abs_diff(bin(g)) > 5))
        .map(|i| p[i])
        .sum();
    (sig, noise)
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
    o: &Options,
    fs: u32,
    sigs: &[Vec<f64>],
) -> (Vec<dsd_upsample::modulator::Counters>, Vec<u8>) {
    let mut s = Stream::new(InputFormat::Pcm { rate: fs }, sigs.len() as u16, o).unwrap();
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

/// Full-scale squares and a step at `fs`, then each must leave the modulator untouched.
fn stability_signals(fs: f64) -> (Vec<Vec<f64>>, [&'static str; 4]) {
    let n = fs as usize / 2;
    let square = |half: usize| -> Vec<f64> {
        (0..n)
            .map(|i| if (i / half) % 2 == 0 { 1.0 } else { -1.0 })
            .collect()
    };
    let sigs = vec![
        square(1),
        square(4),
        square(fs as usize / 200),
        sine(fs, 20_000.0, 1.0, n),
    ];
    (
        sigs,
        ["square fs/2", "square fs/8", "step 100 Hz", "sine 20 kHz"],
    )
}

#[test]
fn registry_names_exactly_the_selectable_filters() {
    let names: Vec<&str> = registry::filters().iter().map(|e| e.name).collect();
    let presets: Vec<&str> = FilterPreset::ALL.iter().map(|f| f.name()).collect();
    assert_eq!(names, presets);
}

#[test]
fn every_registered_modulator_is_stable_on_hot_and_ultrasonic_input() {
    let mut bad = Vec::new();
    for (kind, mult) in modulators() {
        let o = options(kind, mult);
        // 88.2 kHz: full-scale squares and steps.
        let (sigs, names) = stability_signals(88_200.0);
        let (k, _) = convert(&o, 88_200, &sigs);
        for (c, name) in k.iter().zip(names) {
            if c.clipped > 0 || c.resets > 0 {
                bad.push(format!("{kind} DSD{mult}: {name}: {c:?}"));
            }
        }
        // 352.8 kHz: ultrasonic full-scale sines.
        let fs = 352_800.0;
        let n = 176_400;
        let sigs = vec![sine(fs, 100_000.0, 1.0, n), sine(fs, 150_000.0, 1.0, n)];
        let (k, _) = convert(&o, 352_800, &sigs);
        for (c, name) in k.iter().zip(["sine 100 kHz", "sine 150 kHz"]) {
            if c.clipped > 0 || c.resets > 0 {
                bad.push(format!("{kind} DSD{mult}: {name}: {c:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "overload:\n{}", bad.join("\n"));
}

#[test]
fn every_registered_modulator_meets_the_in_band_sinad_floor() {
    let mut bad = Vec::new();
    for (kind, mult) in modulators() {
        let x = vec![sine(88_200.0, 1000.0, 0.5, 88_200 / 2 + 10_000)];
        let (_, bytes) = convert(&options(kind, mult), 88_200, &x);
        let p = spectrum(&bytes);
        let (sig, noise) = tone_and_noise(&p, 44_100.0 * f64::from(mult), 1000.0, &[1000.0]);
        let sinad = 10.0 * (sig / noise).log10();
        println!(
            "registry-gate: {kind} sinad_db={sinad:.1} (1 kHz, -6 dBFS, 20 Hz-20 kHz, DSD{mult})"
        );
        if sinad.is_nan() || sinad < SINAD_FLOOR_DB {
            bad.push(format!(
                "{kind} DSD{mult}: SINAD {sinad:.1} dB < {SINAD_FLOOR_DB}"
            ));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn every_registered_filter_is_stable_on_hot_input() {
    let mut bad = Vec::new();
    for filter in FilterPreset::ALL {
        if exception(registry::filters(), filter.name()).is_some() {
            continue;
        }
        let o = filter_options(filter);
        for fs in [44_100.0, 352_800.0] {
            let (sigs, names) = stability_signals(fs);
            let (k, _) = convert(&o, fs as u32, &sigs);
            for (c, name) in k.iter().zip(names) {
                if c.clipped > 0 || c.resets > 0 {
                    bad.push(format!("{filter}: {name} at {fs}: {c:?}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "overload:\n{}", bad.join("\n"));
}

/// Two tones inside every preset's flat band (1 kHz and 16 kHz, a quarter of full scale
/// each) must come out at one level, and the band between them must be clean.
#[test]
fn every_registered_filter_is_flat_in_band_and_clean() {
    const FLAT_DB: f64 = 0.1;
    let mut bad = Vec::new();
    for filter in FilterPreset::ALL {
        if exception(registry::filters(), filter.name()).is_some() {
            continue;
        }
        let fs = 44_100.0;
        let n = 44_100 / 2 + 20_000;
        let x: Vec<f64> = sine(fs, 1000.0, 0.25, n)
            .iter()
            .zip(sine(fs, 16_000.0, 0.25, n))
            .map(|(a, b)| a + b)
            .collect();
        let (_, bytes) = convert(&filter_options(filter), 44_100, &[x]);
        let p = spectrum(&bytes);
        let tones = [1000.0, 16_000.0];
        let (s1, noise) = tone_and_noise(&p, DSD64_RATE, 1000.0, &tones);
        let (s16, _) = tone_and_noise(&p, DSD64_RATE, 16_000.0, &tones);
        let diff = 10.0 * (s16 / s1).log10();
        let sinad = 10.0 * ((s1 + s16) / noise).log10();
        println!(
            "registry-gate: {filter} 16k-vs-1k_db={diff:.3} sinad_db={sinad:.1} (44.1 kHz PCM to DSD64)"
        );
        if diff.is_nan() || diff.abs() > FLAT_DB {
            bad.push(format!(
                "{filter}: 16 kHz is {diff:.3} dB from 1 kHz (limit {FLAT_DB})"
            ));
        }
        if sinad.is_nan() || sinad < SINAD_FLOOR_DB {
            bad.push(format!("{filter}: SINAD {sinad:.1} dB < {SINAD_FLOOR_DB}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
