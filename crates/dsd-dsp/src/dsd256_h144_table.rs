// SPDX-License-Identifier: MIT OR Apache-2.0
//! Precomputed CRFB order 7 modulator table for DSD256: Legendre zeros over 0 to 20 kHz and one
//! pair at 90 kHz, H_inf 1.44.
//!
//! Generated offline by `tools/modulator/design.py` (`d = design(256, 7, 1.44,
//! freqs=legendre_zero_freqs(5, 20000) + [90000])` and `scaled(d, [-16, -11, -8, -4, -2, 0, 1])`;
//! `pole_err = 1.1374e-11`) and committed as IEEE-754 f64 bit patterns so output is
//! deterministic across platforms and build profiles with no runtime libm.
//!
//! Design method and source are listed in PROVENANCE.md.

#![allow(clippy::unreadable_literal)]

use crate::filters::ModTable;

/// CRFB order 7 for DSD256: zeros over 0 to 20000 Hz and at 90000 Hz, H_inf 1.44.
///
/// Resonator zeros: ~10769.4, 18123.6, 90000.0 Hz (plus DC).
/// State-scaling powers of two: `[-16, -11, -8, -4, -2, 0, 1]`.
pub static MOD_DSD256_A7_H144: ModTable = ModTable {
    order: 7,
    umax: 0x0000000000000000,
    a: &[
        0x3fc16d77d01aacb8, 0x3fbe9f6e5eaefbfe, 0x3fca240c9249cb91, 0x3fbebf3becfeec90,
        0x3fc67f3af7a779cb, 0x3fcaadd58cc12366, 0x3fd0969b8c1b5d1d,
    ],
    g: &[
        0x3f32d59f19270000, 0x3f3aab97cbd64000, 0x3f748c7f27633400,
    ],
    b: &[
        0x3fc16d77d01aacb8, 0x3fbe9f6e5eaefbfe, 0x3fca240c9249cb91, 0x3fbebf3becfeec90,
        0x3fc67f3af7a779cb, 0x3fcaadd58cc12366, 0x3fd0969b8c1b5d1d, 0x3ff0000000000000,
    ],
    c: &[
        0x3fa0000000000000, 0x3fc0000000000000, 0x3fb0000000000000, 0x3fd0000000000000,
        0x3fd0000000000000, 0x3fe0000000000000, 0x4000000000000000,
    ],
};

#[cfg(test)]
mod tests {
    use super::MOD_DSD256_A7_H144;
    use crate::modulator::{Modulator, STATE_CLIP};

    #[test]
    fn table_has_expected_lengths_and_power_of_two_scaling() {
        let t = &MOD_DSD256_A7_H144;
        assert_eq!(t.order, 7);
        assert_eq!(t.a.len(), 7);
        assert_eq!(t.g.len(), 3);
        assert_eq!(t.b.len(), 8);
        assert_eq!(t.c.len(), 7);
        assert_eq!(f64::from_bits(t.b[7]), 1.0);
        for &bits in t.c {
            let v = f64::from_bits(bits);
            assert!(v.is_finite() && v > 0.0);
            assert_eq!(bits & ((1u64 << 52) - 1), 0, "c={v} is not a power of two");
        }
    }

    #[test]
    fn states_stay_within_half_clip_on_legal_signals() {
        let t = &MOD_DSD256_A7_H144;
        let a: Vec<f64> = t.a.iter().copied().map(f64::from_bits).collect();
        let g: Vec<f64> = t.g.iter().copied().map(f64::from_bits).collect();
        let b: Vec<f64> = t.b.iter().copied().map(f64::from_bits).collect();
        let c: Vec<f64> = t.c.iter().copied().map(f64::from_bits).collect();
        let n = if cfg!(miri) { 20_000 } else { 500_000 };
        let fs = 11_289_600.0;
        let mut peaks = [0.0f64; 7];
        for amp in [0.0f64, 0.25, 0.50] {
            let mut x = [0.0f64; 7];
            let mut m = Modulator::new(t, 0.51).for_rate(256);
            let mut u = Vec::with_capacity(n);
            for i in 0..n {
                let s = amp * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / fs).sin();
                u.push(s);
                let y = c[6] * x[6] + b[7] * s;
                let v = if y >= 0.0 { 1.0 } else { -1.0 };
                let mut nx = x;
                for k in (0..3).rev() {
                    let p = 1 + 2 * k;
                    let q = p + 1;
                    let mut tt = (x[p] + c[p - 1] * x[p - 1]) + (b[p] * s - g[k] * x[q]);
                    tt -= a[p] * v;
                    let ss = (x[q] + (b[q] * s - a[q] * v)) + c[p] * tt;
                    nx[p] = tt;
                    nx[q] = ss;
                }
                nx[0] = (x[0] + b[0] * s) - a[0] * v;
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
