// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright Yohaku Craft (laminar-hull-sdm, https://github.com/yohakucraft/laminar-hull-sdm,
// tag v0.1.0, Apache-2.0 OR MIT). Ported for the ablation study in docs/ablation-laminar.md;
// changes: `crate::` paths, test modules removed. See NOTICE.
//! Triangular dither from one `xorshift64*` generator per channel.

/// Where the generators of the left and the right channel start.
pub(crate) const SEEDS: [u64; 2] = [0x9E37_79B9_7F4A_7C15, 0xD1B5_4A32_D192_ED03];

#[derive(Debug, Clone)]
pub(crate) struct Dither {
    state: u64,
    peak: f64,
}

impl Dither {
    pub fn new(seed: u64, peak: f64) -> Self {
        Self { state: seed, peak }
    }

    /// The difference of two uniform 53-bit numbers, scaled to stay within `-peak..=peak`.
    #[inline(always)]
    pub fn next(&mut self) -> f64 {
        let first = self.uniform();
        self.peak * (first - self.uniform())
    }

    #[inline(always)]
    fn uniform(&mut self) -> f64 {
        self.state ^= self.state >> 12;
        self.state ^= self.state << 25;
        self.state ^= self.state >> 27;
        let word = self.state.wrapping_mul(0x2545_F491_4F6C_DD1D);
        // The number fits a signed type as well, which is quicker to convert.
        (word >> 11) as i64 as f64 * (1.0 / 9_007_199_254_740_992.0)
    }
}

