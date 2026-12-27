// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright Yohaku Craft (laminar-hull-sdm, https://github.com/yohakucraft/laminar-hull-sdm,
// tag v0.1.0, Apache-2.0 OR MIT). Ported for the ablation study in docs/ablation-laminar.md;
// changes: `crate::` paths, test modules removed. See NOTICE.
//! One sparse error feedback filter and its design.
//!
//! The loop adds earlier errors to its input, `v[n] = u[n] + sum(h[k] e[n-k])`, takes the
//! sign of `v` as the output and has the new error `e = v - sign`. The error `e` then
//! reaches the output through `1 - H(z)`.

use super::{Error, design};
use std::f64::consts::TAU;

/// Weights from [`Feedback::design`] are whole multiples of `1 / GRID`.
const GRID: f64 = (1_u64 << 40) as f64;

/// The longest delay a filter may use.
pub(crate) const MAX_DELAY: usize = 1 << 16;

/// Weights for some of the earlier errors.
#[derive(Debug, Clone, PartialEq)]
pub struct Feedback {
    taps: Vec<(usize, f64)>,
}

impl Feedback {
    /// Uses your own pairs of a delay, counted from 1 and ascending, and a weight.
    ///
    /// Weights that add up to 1 remove the error at 0 Hz.
    pub fn new(taps: &[(usize, f64)]) -> Result<Self, Error> {
        let ascending = taps.windows(2).all(|t| t[0].0 < t[1].0);
        let in_range = (taps.iter()).all(|t| (1..=MAX_DELAY).contains(&t.0) && t.1.is_finite());
        if taps.is_empty() || !ascending || !in_range {
            return Err(Error::Feedback);
        }
        Ok(Self {
            taps: taps.to_vec(),
        })
    }

    /// Finds the weights with the least noise in the band that the budget allows.
    ///
    /// - `band` is the upper edge of the band to keep quiet, as a fraction of the output
    ///   rate. For 20 kHz at 5.6448 MHz it is `20_000.0 / 5_644_800.0`.
    /// - `amplitude` is the largest input, below 1, that the filter has to take, and `dither`
    ///   the peak of the dither. Together they set the budget, see [`Feedback::amplitude`].
    /// - `longest` is the longest delay to consider, up to 65,536. Large values are slow: at
    ///   2.8224 Mbit/s, 1024 takes some hundredths of a second and 4096 a second or more.
    ///   From there, every doubling takes about eight times as long, and the largest values
    ///   need gigabytes of memory.
    ///
    /// Most weights turn out to be zero. The others are rounded to multiples of 2^-40 so
    /// that they add up to exactly 1 and stay within the budget.
    pub fn design(band: f64, amplitude: f64, dither: f64, longest: usize) -> Result<Self, Error> {
        let usable = band > 0.0
            && band < 0.25
            && (0.0..1.0).contains(&amplitude)
            && (0.0..=1.0).contains(&dither)
            && (2..=MAX_DELAY).contains(&longest);
        if !usable {
            return Err(Error::Feedback);
        }
        // With a sum of 1, the budget is a limit for the sum of the negative weights.
        let limit = (1.0 - amplitude) / (2.0 * (1.0 + dither));
        let taps = design::solve(band, limit, longest);
        let needed: f64 = taps.iter().map(|t| (-t.1).max(0.0)).sum();
        let negative = (needed.min(limit) * GRID).floor();
        let mut taps = [(1.0, GRID + negative), (-1.0, negative)]
            .into_iter()
            .flat_map(|(sign, total)| {
                let part = taps.iter().filter(move |t| t.1 * sign > 0.0);
                let masses: Vec<f64> = part.clone().map(|t| t.1 * sign).collect();
                let rounded = design::share_out(&masses, total);
                part.zip(rounded).map(move |(t, m)| (t.0, sign * m / GRID))
            })
            .filter(|t| t.1 != 0.0)
            .collect::<Vec<_>>();
        taps.sort_by_key(|t| t.0);
        Self::new(&taps)
    }

    /// The delays and weights.
    pub fn taps(&self) -> &[(usize, f64)] {
        &self.taps
    }

    /// The largest input for which the loop is certain to stay bounded with this filter.
    ///
    /// With a dither of up to `dither` it is `2 + dither - (1 + dither) * sum(|h|)`.
    pub fn amplitude(&self, dither: f64) -> f64 {
        let norm: f64 = self.taps.iter().map(|t| t.1.abs()).sum();
        2.0 + dither - (1.0 + dither) * norm
    }

    /// The factor from the error to the output at `frequency`, a fraction of the output rate.
    pub fn noise_gain(&self, frequency: f64) -> f64 {
        // Written with `1 - z^-k`, whose terms are small in the band, instead of `1 - H`.
        let rest = 1.0 - self.taps.iter().map(|t| t.1).sum::<f64>();
        let (mut re, mut im) = (rest, 0.0);
        for &(delay, weight) in &self.taps {
            let half = TAU * (frequency * delay as f64).fract() / 2.0;
            re += weight * 2.0 * half.sin() * half.sin();
            im += weight * (2.0 * half).sin();
        }
        re.hypot(im)
    }

    pub(crate) fn longest(&self) -> usize {
        self.taps[self.taps.len() - 1].0
    }

    /// The feedback for the next sample. `past` ends with the latest error.
    #[inline(always)]
    pub(crate) fn sum(&self, past: &[f64]) -> f64 {
        let mut sum = 0.0;
        for &(delay, weight) in &self.taps {
            sum += weight * past[past.len() - delay];
        }
        sum
    }
}

