// SPDX-License-Identifier: MIT OR Apache-2.0
//! Precomputed CRFB order 8 modulator table for DSD64, audio band (0 to 20 kHz Legendre
//! zeros), H_inf 1.42.
//!
//! Generated offline by `tools/modulator/design.py` (`d = design(64, 8, 1.42, 20000)` and
//! `scaled(d, [-20, -15, -11, -7, -4, -2, 0, 1])`; `pole_err = 4.2297e-10`) and committed
//! as IEEE-754 f64 bit patterns so output is deterministic across platforms and build
//! profiles with no runtime libm.
//!
//! Design method and source are listed in PROVENANCE.md.

#![allow(clippy::unreadable_literal)]

use crate::filters::ModTable;

/// CRFB order 8 for DSD64, audio band: zeros over 0 to 20000 Hz, H_inf 1.42.
///
/// Resonator zeros: ~3668.7, 10510.6, 15933.3, 19205.8 Hz.
/// State-scaling powers of two: `[-20, -15, -11, -7, -4, -2, 0, 1]`.
pub static MOD_DSD64_A8_H142: ModTable = ModTable {
    order: 8,
    umax: 0x0000000000000000,
    a: &[
        0x3fb6818a76b3ffc8, 0x3fbb401da30290c2, 0x3fbf17a45c962e4b, 0x3fb7cbe86662ee23,
        0x3fba7ddf6cb8b13b, 0x3fc40e4f2cd9dded, 0x3fc8cb5cb30f4382, 0x3fd028d3060be4c4,
    ],
    g: &[
        0x3f617c564f9b8000, 0x3f81f086d9bf3000, 0x3f749c8ccc35b400, 0x3f6df23730fd8000,
    ],
    b: &[
        0x3fb6818a76b3ffc8, 0x3fbb401da30290c2, 0x3fbf17a45c962e4b, 0x3fb7cbe86662ee23,
        0x3fba7ddf6cb8b13b, 0x3fc40e4f2cd9dded, 0x3fc8cb5cb30f4382, 0x3fd028d3060be4c4,
        0x3ff0000000000000,
    ],
    c: &[
        0x3fa0000000000000, 0x3fb0000000000000, 0x3fb0000000000000, 0x3fc0000000000000,
        0x3fd0000000000000, 0x3fd0000000000000, 0x3fe0000000000000, 0x4000000000000000,
    ],
};

#[cfg(test)]
mod tests {
    use super::MOD_DSD64_A8_H142;
    use crate::modulator::{Modulator, STATE_CLIP};

    #[test]
    fn table_has_expected_lengths_and_power_of_two_scaling() {
        let t = &MOD_DSD64_A8_H142;
        assert_eq!(t.order, 8);
        assert_eq!(t.a.len(), 8);
        assert_eq!(t.g.len(), 4);
        assert_eq!(t.b.len(), 9);
        assert_eq!(t.c.len(), 8);
        assert_eq!(f64::from_bits(t.b[8]), 1.0);
        for &bits in t.c {
            let v = f64::from_bits(bits);
            assert!(v.is_finite() && v > 0.0);
            assert_eq!(bits & ((1u64 << 52) - 1), 0, "c={v} is not a power of two");
        }
    }

    #[test]
    fn states_stay_within_half_clip_on_legal_signals() {
        let t = &MOD_DSD64_A8_H142;
        let a: Vec<f64> = t.a.iter().copied().map(f64::from_bits).collect();
        let g: Vec<f64> = t.g.iter().copied().map(f64::from_bits).collect();
        let b: Vec<f64> = t.b.iter().copied().map(f64::from_bits).collect();
        let c: Vec<f64> = t.c.iter().copied().map(f64::from_bits).collect();
        let n = if cfg!(miri) { 20_000 } else { 500_000 };
        let fs = 2_822_400.0;
        let mut peaks = [0.0f64; 8];
        for amp in [0.0f64, 0.25, 0.50] {
            let mut x = [0.0f64; 8];
            let mut m = Modulator::new(t, 0.51).for_rate(64);
            let mut u = Vec::with_capacity(n);
            for i in 0..n {
                let s = amp * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / fs).sin();
                u.push(s);
                let y = c[7] * x[7] + b[8] * s;
                let v = if y >= 0.0 { 1.0 } else { -1.0 };
                let mut nx = x;
                for (k, &gk) in g.iter().enumerate() {
                    let p = 2 * k;
                    let q = p + 1;
                    let from = if p == 0 { 0.0 } else { c[p - 1] * x[p - 1] };
                    let mut tt = (x[p] + from) + (b[p] * s - gk * x[q]);
                    tt -= a[p] * v;
                    let ss = (x[q] + (b[q] * s - a[q] * v)) + c[p] * tt;
                    nx[p] = tt;
                    nx[q] = ss;
                }
                x = nx;
                for (peak, &val) in peaks.iter_mut().zip(&x) {
                    *peak = peak.max(val.abs());
                }
            }
            m.run(&u, &mut |_| {});
            assert_eq!((m.counters.clipped, m.counters.resets), (0, 0), "amp={amp}");
        }
        let xmax = peaks.iter().copied().fold(0.0f64, f64::max);
        assert!(
            xmax <= 0.5 * STATE_CLIP,
            "state peak {xmax} > 0.5 * STATE_CLIP ({peaks:?})"
        );
    }
}
