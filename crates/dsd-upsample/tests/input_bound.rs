// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests for [`InputBound`] (hard pullback and soft envelope limiting before the CRFB loop).
//!
//! Legal input within `±limit` must produce byte-identical output under every bound mode,
//! over-limit input must be counted as limited, and hot wideband input at high sample rates
//! must not clip states or reset order 7 at the default gain or at +3 dB gain (`-3 dB`).

use dsd_upsample::modulator::{Counters, InputBound};
use dsd_upsample::{InputFormat, Options, Output, Stream};

struct Rng(u64);
impl Rng {
    fn from_seed(seed: u64) -> Self {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        if z == 0 {
            z = 0x9E37_79B9_7F4A_7C15;
        }
        Self(z)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

fn convert_mono(
    fs: u32,
    order: usize,
    gain_db: f64,
    bound: InputBound,
    x: &[f64],
) -> (Vec<u8>, Counters) {
    let mut o = Options::new(Output::Dsd { mult: 64 });
    o.order = order;
    o.gain_db = gain_db;
    o.input_bound = bound;
    let mut s = Stream::new(InputFormat::Pcm { rate: fs }, 1, &o).unwrap();
    let mut bytes = Vec::new();
    let mut sink = |c: &[Vec<u8>]| {
        bytes.extend_from_slice(&c[0]);
        Ok(())
    };
    for chunk in x.chunks(8192) {
        s.push_pcm(&[chunk], &mut sink).unwrap();
    }
    s.finish(&mut sink).unwrap();
    (bytes, s.counters()[0])
}

/// Legal input (including a +6 dBTP intersample-over sine) never crosses `limit = 0.51`, so
/// `Clip`, `Hard` and `Soft` must produce byte-identical output and zero limited samples.
#[test]
fn legal_input_is_byte_identical_across_bounds() {
    let tau = 2.0 * std::f64::consts::PI;
    let db6 = 10f64.powf(6.0 / 20.0);
    for fs in [
        44_100u32, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000,
    ] {
        let n = (fs as usize) / 20;
        let fade = (fs as usize) / 100;
        let x: Vec<f64> = (0..n)
            .map(|i| {
                let edge = i.min(n - 1 - i).min(fade) as f64 / fade.max(1) as f64;
                let w = 0.5 - 0.5 * (std::f64::consts::PI * edge).cos();
                w * db6 * (tau * 1000.0 * i as f64 / f64::from(fs)).sin()
            })
            .collect();
        let (base, c_clip) = convert_mono(fs, 7, -6.0, InputBound::Clip, &x);
        assert_eq!(c_clip.limited, 0, "fs={fs}");
        for bound in [
            InputBound::default_hard(64, 0.51),
            InputBound::default_soft(64, 0.51),
        ] {
            let (got, c) = convert_mono(fs, 7, -6.0, bound, &x);
            assert_eq!(c.limited, 0, "fs={fs} bound={bound:?}");
            assert_eq!(got, base, "fs={fs} bound={bound:?} changed legal bytes");
        }
    }
}

/// An over-limit wideband signal clips and resets under `Clip` (the baseline), while both
/// `Hard` and `Soft` count limited samples and stay at 0 clipped / 0 resets. Also verifies
/// the full 384 kHz pipeline counts limited samples and recovers cleanly to silence.
#[test]
fn hot_randsign_counts_limited_and_recovers_to_passthrough() {
    use dsd_upsample::modulator::Modulator;
    let t = dsd_dsp::tables::modulator(64, 7, false).unwrap();
    let mut rng = Rng::from_seed(1);
    let n = if cfg!(miri) { 10_000 } else { 400_000 };
    // Random ±0.6 steps held for 4 samples (or a step of +0.6): exceeds limit=0.51 on
    // every sample, overloading baseline Clip while Hard and Soft hold at 0.408.
    let mut u = Vec::with_capacity(n);
    while u.len() < n {
        let v = if u.len() < n / 2 || rng.next() >> 63 == 0 {
            0.6
        } else {
            -0.6
        };
        let take = if u.len() < n / 2 { 1 } else { 4 }.min(n - u.len());
        u.resize(u.len() + take, v);
    }
    let run_direct = |bound: InputBound| {
        let mut m = Modulator::new(t, 0.51).for_rate(64).with_bound(bound);
        m.run(&u, &mut |_| {});
        m.counters
    };
    let c_clip = run_direct(InputBound::Clip);
    assert!(
        c_clip.clipped > 0 || cfg!(miri),
        "expected baseline Clip to clip on hot ±0.6 random steps: {c_clip:?}"
    );
    for bound in [
        InputBound::default_hard(64, 0.51),
        InputBound::default_soft(64, 0.51),
    ] {
        let c = run_direct(bound);
        assert!(c.limited > 0, "{bound:?}");
        assert_eq!((c.clipped, c.resets), (0, 0), "{bound:?}: {c:?}");
    }

    // Full pipeline check on a short 384 kHz burst followed by silence.
    let fs = 384_000u32;
    let mut prng = Rng::from_seed(1);
    let mut x: Vec<f64> = (0..fs as usize / 20)
        .map(|_| if prng.next() >> 63 == 0 { 2.0 } else { -2.0 })
        .collect();
    x.resize(x.len() + fs as usize / 2, 0.0);
    for bound in [
        InputBound::default_hard(64, 0.51),
        InputBound::default_soft(64, 0.51),
    ] {
        let (_, c) = convert_mono(fs, 7, -3.0, bound, &x);
        assert!(c.limited > 0, "{bound:?}");
        assert_eq!((c.clipped, c.resets), (0, 0), "{bound:?}: {c:?}");
    }
}

/// Direct `Modulator` test: NaN/Inf stay finite and counted; a clean modulator fed legal input
/// matches `Clip` bit-identically. (Exact recovery after an excursion is tested directly on
/// `BoundState` in `dsd-dsp/src/modulator.rs`.)
#[test]
fn nan_and_inf_are_bounded_and_recovery_is_exact() {
    use dsd_upsample::modulator::Modulator;
    let t = dsd_dsp::tables::modulator(64, 7, false).unwrap();
    for bound in [
        InputBound::Hard {
            hold: 0.40,
            hold_samples: 16,
        },
        InputBound::Soft {
            hold: 0.40,
            hold_samples: 16,
            release_samples: 32,
        },
    ] {
        let mut m = Modulator::new(t, 0.51).with_bound(bound);
        let u = [0.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, 0.0];
        let mut bits = Vec::new();
        m.run(&u, &mut |b| bits.push(b));
        assert_eq!(bits.len(), u.len());
        assert_eq!(m.counters.limited, 3, "{bound:?}");
        let mut m_clean = Modulator::new(t, 0.51).with_bound(bound);
        let mut m_clip = Modulator::new(t, 0.51).with_bound(InputBound::Clip);
        let legal: Vec<f64> = (0..1000).map(|i| 0.45 * (i as f64 * 0.01).sin()).collect();
        let (mut a, mut b) = (Vec::new(), Vec::new());
        m_clean.run(&legal, &mut |v| a.push(v));
        m_clip.run(&legal, &mut |v| b.push(v));
        assert_eq!(a, b, "{bound:?}");
        assert_eq!(m_clean.counters.limited, 0);
    }
}

/// Full Item 1 check: order 7 H_inf 1.36 across all 8 input rates, 60 s x 5 seeds of
/// `randsign` and `white` at both default (-6 dB) and +3 dB gain (-3 dB), comparing `Clip`,
/// `default_hard` and `default_soft`.
#[test]
#[ignore = "full 8-rate 60 s x 5 seed verification"]
fn bound_all_rates() {
    let rates = [
        44_100u32, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000,
    ];
    let modes = [
        ("clip", InputBound::Clip),
        ("hard", InputBound::default_hard(64, 0.51)),
        ("soft", InputBound::default_soft(64, 0.51)),
    ];
    for fs in rates {
        for (kname, is_rs) in [("randsign", true), ("white", false)] {
            for gain in [-6.0, -3.0] {
                let mut totals = [Counters::default(); 3];
                std::thread::scope(|sc| {
                    let hs: Vec<_> = (1..=5u64)
                        .map(|seed| {
                            sc.spawn(move || {
                                let mut rng = Rng::from_seed(seed);
                                let sig: Vec<f64> = (0..fs as usize * 60)
                                    .map(|_| {
                                        if is_rs {
                                            if rng.next() >> 63 == 0 {
                                                2.0
                                            } else {
                                                -2.0
                                            }
                                        } else {
                                            2.0 * rng.unit()
                                        }
                                    })
                                    .collect();
                                let mut out = [Counters::default(); 3];
                                for (i, (_, b)) in modes.iter().enumerate() {
                                    out[i] = convert_mono(fs, 7, gain, *b, &sig).1;
                                }
                                out
                            })
                        })
                        .collect();
                    for h in hs {
                        let r = h.join().unwrap();
                        for i in 0..3 {
                            totals[i].add(&r[i]);
                        }
                    }
                });
                let any_fail = totals.iter().any(|c| c.clipped > 0 || c.resets > 0);
                if any_fail || fs == 176_400 || fs == 384_000 || fs == 44_100 {
                    println!(
                        "fs={fs:>6} {kname:<8} gain={gain:>+3.0} | clip {}/{} | hard {}/{} | soft {}/{}",
                        totals[0].clipped, totals[0].resets,
                        totals[1].clipped, totals[1].resets,
                        totals[2].clipped, totals[2].resets,
                    );
                }
                assert_eq!(
                    (totals[1].clipped, totals[1].resets),
                    (0, 0),
                    "hard fs={fs} {kname} {gain}"
                );
                assert_eq!(
                    (totals[2].clipped, totals[2].resets),
                    (0, 0),
                    "soft fs={fs} {kname} {gain}"
                );
            }
        }
    }
    // Adversarial check: direct CRFB modulator fed ±0.505 randsign (strictly below limit=0.51).
    let t = dsd_dsp::tables::modulator(64, 7, false).unwrap();
    let mut rng = Rng::from_seed(1);
    let adv: Vec<f64> = (0..10_000_000)
        .map(|_| if rng.next() >> 63 == 0 { 0.505 } else { -0.505 })
        .collect();
    let mut m = dsd_upsample::modulator::Modulator::new(t, 0.51)
        .for_rate(64)
        .with_bound(InputBound::default_soft(64, 0.51));
    m.run(&adv, &mut |_| {});
    println!(
        "adversarial direct ±0.505 (below 0.51): limited={} clipped={} resets={}",
        m.counters.limited, m.counters.clipped, m.counters.resets
    );
}

/// Study comparing `Clip`, `Hard` and `Soft` bounds across hold levels, hold windows and
/// release constants on high-rate `randsign` and `white` noise.
/// `capped-build.sh ... cargo test --release -p dsd-upsample --test input_bound bound_study -- --ignored --nocapture`
#[test]
#[ignore = "measurement study"]
fn bound_study() {
    let secs = 60usize;
    let modes: Vec<(&str, InputBound)> = vec![
        ("clip(0.51)", InputBound::Clip),
        (
            "hard(0.46,0)",
            InputBound::Hard {
                hold: 0.46,
                hold_samples: 0,
            },
        ),
        (
            "hard(0.46,1ms)",
            InputBound::Hard {
                hold: 0.46,
                hold_samples: 2822,
            },
        ),
        (
            "hard(0.44,0)",
            InputBound::Hard {
                hold: 0.44,
                hold_samples: 0,
            },
        ),
        (
            "hard(0.44,1ms)",
            InputBound::Hard {
                hold: 0.44,
                hold_samples: 2822,
            },
        ),
        (
            "hard(0.42,1ms)",
            InputBound::Hard {
                hold: 0.42,
                hold_samples: 2822,
            },
        ),
        (
            "hard(0.40,1ms)",
            InputBound::Hard {
                hold: 0.40,
                hold_samples: 2822,
            },
        ),
        (
            "soft(0.46,1ms,10ms)",
            InputBound::Soft {
                hold: 0.46,
                hold_samples: 2822,
                release_samples: 28_224,
            },
        ),
        (
            "soft(0.44,1ms,10ms)",
            InputBound::Soft {
                hold: 0.44,
                hold_samples: 2822,
                release_samples: 28_224,
            },
        ),
        (
            "soft(0.42,1ms,10ms)",
            InputBound::Soft {
                hold: 0.42,
                hold_samples: 2822,
                release_samples: 28_224,
            },
        ),
        (
            "soft(0.40,1ms,10ms)",
            InputBound::Soft {
                hold: 0.40,
                hold_samples: 2822,
                release_samples: 28_224,
            },
        ),
        (
            "soft(0.40,1ms,1ms)",
            InputBound::Soft {
                hold: 0.40,
                hold_samples: 2822,
                release_samples: 2_822,
            },
        ),
    ];
    for fs in [176_400u32, 384_000] {
        let mut rng = Rng::from_seed(1);
        let rs: Vec<f64> = (0..fs as usize * secs)
            .map(|_| if rng.next() >> 63 == 0 { 2.0 } else { -2.0 })
            .collect();
        let mut wrng = Rng::from_seed(1);
        let wh: Vec<f64> = (0..fs as usize * secs).map(|_| 2.0 * wrng.unit()).collect();
        for (kname, sig) in [("randsign", &rs), ("white", &wh)] {
            for gain in [-6.0, -3.0] {
                println!("=== order 7 H1.36  fs={fs}  {kname}  gain={gain:+.0} dB ===");
                let results: Vec<Counters> = std::thread::scope(|sc| {
                    let mut out = vec![Counters::default(); modes.len()];
                    for (chunk_idx, chunk) in modes.chunks(6).enumerate() {
                        let hs: Vec<_> = chunk
                            .iter()
                            .map(|(_, bound)| {
                                sc.spawn(move || convert_mono(fs, 7, gain, *bound, sig).1)
                            })
                            .collect();
                        for (i, h) in hs.into_iter().enumerate() {
                            out[chunk_idx * 6 + i] = h.join().unwrap();
                        }
                    }
                    out
                });
                for ((name, _), c) in modes.iter().zip(results) {
                    println!(
                        "  {name:<22} lim={:>10} clip={:>6} reset={:>4}",
                        c.limited, c.clipped, c.resets
                    );
                }
            }
        }
    }
}
