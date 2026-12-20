// SPDX-License-Identifier: MIT OR Apache-2.0
//! Deterministic dither: the SplitMix64 generator and TPDF dither of one 24-bit step.
//!
//! The same seed gives the same sequence on every platform and build profile.
//!
//! ```
//! use dsd_dsp::dither::TpdfDither;
//!
//! let mut d = TpdfDither::new(1);
//! let mut block = [0.0_f64; 4];
//! d.add_to(&mut block);
//! assert!(block.iter().all(|v| v.abs() < 2.0 / 8_388_608.0));
//! ```

/// SplitMix64 (Steele, Lea & Flood 2014): a small deterministic generator.
///
/// ```
/// use dsd_dsp::dither::SplitMix;
///
/// let mut a = SplitMix::new(7);
/// let mut b = SplitMix::new(7);
/// assert_eq!(a.next_u64(), b.next_u64());
/// let u = a.unit();
/// assert!((0.0..1.0).contains(&u));
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct SplitMix(u64);

impl SplitMix {
    /// A generator that starts from `seed`.
    pub fn new(seed: u64) -> Self {
        SplitMix(seed)
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1), exact.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0)
    }
}

/// TPDF dither amplitude: one 24-bit LSB of full scale.
pub const DITHER_LSB: f64 = 1.0 / 8_388_608.0;

/// Triangular-PDF dither of +-1 LSB at 24 bits (the difference of two uniform values).
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct TpdfDither {
    rng: SplitMix,
}

impl TpdfDither {
    /// A dither source that starts from `seed`.
    pub fn new(seed: u64) -> Self {
        TpdfDither {
            rng: SplitMix::new(seed),
        }
    }

    /// The next dither value, in (-`DITHER_LSB`, `DITHER_LSB`).
    pub fn next_value(&mut self) -> f64 {
        (self.rng.unit() - self.rng.unit()) * DITHER_LSB
    }

    /// Adds one dither value to each sample.
    pub fn add_to(&mut self, samples: &mut [f64]) {
        for v in samples {
            *v += self.next_value();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_for_a_fixed_seed() {
        let mut a = TpdfDither::new(0x5EED);
        let mut b = TpdfDither::new(0x5EED);
        let mut c = TpdfDither::new(0x5EEE);
        let (mut x, mut y, mut z) = ([0.0; 64], [0.0; 64], [0.0; 64]);
        a.add_to(&mut x);
        b.add_to(&mut y);
        c.add_to(&mut z);
        assert_eq!(x, y);
        assert_ne!(x, z);
    }

    #[test]
    fn splitmix_known_values() {
        // Reference outputs of SplitMix64 for seed 0.
        let mut r = SplitMix::new(0);
        assert_eq!(r.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(r.next_u64(), 0x6E78_9E6A_A1B9_65F4);
    }

    #[test]
    fn bounded_and_chunk_independent() {
        let mut a = TpdfDither::new(3);
        let mut whole = vec![0.0; 100];
        a.add_to(&mut whole);
        assert!(whole.iter().all(|v| v.abs() < DITHER_LSB));
        let mut b = TpdfDither::new(3);
        let mut parts = vec![0.0; 100];
        let (l, r) = parts.split_at_mut(37);
        b.add_to(l);
        b.add_to(r);
        assert_eq!(whole, parts);
    }
}
