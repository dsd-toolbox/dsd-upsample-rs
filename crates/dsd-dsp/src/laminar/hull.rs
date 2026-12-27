// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright Yohaku Craft (laminar-hull-sdm, https://github.com/yohakucraft/laminar-hull-sdm,
// tag v0.1.0, Apache-2.0 OR MIT). Ported for the ablation study in docs/ablation-laminar.md;
// changes: `crate::` paths, test modules removed. See NOTICE.
//! A set of feedback filters, any mix of which keeps the loop bounded.
//!
//! Suppose that every earlier error is at most `1 + dither`. For an input of up to `p`, the
//! sum in front of the quantizer is then at most `p + sum(|h|) (1 + dither)`. While that is no
//! more than `2 + dither`, the next error is at most `1 + dither` again, so this holds for
//! ever. The condition is linear in both `p` and `|h|`. A mix of two filters therefore takes
//! the input that lies between theirs in the same proportion.

use super::{Error, Feedback, Shaper};

/// Feedback filters in ascending order of the input they can take.
#[derive(Debug, Clone, PartialEq)]
pub struct Hull {
    dither: f64,
    levels: Vec<(f64, Feedback)>,
    layers: Vec<Layer>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Layer {
    pub shaper: Shaper,
    /// The input up to which the layer keeps its full share.
    until: f64,
    /// One over the distance to where the next layer has taken over.
    slope: f64,
}

impl Hull {
    /// Uses your own filters, each with the largest input it is meant for, in ascending order.
    ///
    /// `dither` is the peak of the triangular dither in front of the quantizer. An amplitude
    /// above [`Feedback::amplitude`] is refused, with a tolerance of `1e-12` for rounding. A
    /// filter that returns just the last error, which can take the full input of 1, is always
    /// added at the end.
    pub fn new(dither: f64, levels: Vec<(f64, Feedback)>) -> Result<Self, Error> {
        // The design meets its budget exactly, so leave room for the rounding of the check.
        let holds = |(amplitude, filter): &(f64, Feedback)| {
            (0.0..1.0).contains(amplitude) && *amplitude <= filter.amplitude(dither) + 1e-12
        };
        let ascending = levels.windows(2).all(|l| l[0].0 < l[1].0);
        if !(0.0..=1.0).contains(&dither) || !ascending || !levels.iter().all(holds) {
            return Err(Error::Hull);
        }
        let mut levels = levels;
        levels.push((1.0, Feedback::new(&[(1, 1.0)])?));
        Ok(Self {
            dither,
            levels,
            layers: Vec::new(),
        })
    }

    /// Designs one filter for each of the `amplitudes`, see [`Feedback::design`].
    pub fn design(
        band: f64,
        amplitudes: &[f64],
        dither: f64,
        longest: usize,
    ) -> Result<Self, Error> {
        let levels = (amplitudes.iter())
            .map(|&a| Ok((a, Feedback::design(band, a, dither, longest)?)))
            .collect::<Result<_, Error>>()?;
        Self::new(dither, levels)
    }

    /// Adds IIR noise shapers for small inputs. They leave less noise, but could overload.
    ///
    /// Each layer comes with the input up to which it works alone. From there to the next
    /// amplitude the loop moves over to the next layer, and from the last one to `end` to the
    /// feedback filters. All layers follow the same error, so none has to be started or
    /// reset. Whenever a layer would take the loop out of bounds, the filters pull it back.
    pub fn with_layers(mut self, layers: Vec<(f64, Shaper)>, end: f64) -> Result<Self, Error> {
        let ends: Vec<f64> = layers.iter().map(|l| l.0).chain([end]).collect();
        let ascending = ends.windows(2).all(|e| e[0] < e[1]);
        if !ascending || !ends.iter().all(|e| (0.0..=1.0).contains(e)) {
            return Err(Error::Hull);
        }
        self.layers = (layers.into_iter().zip(&ends[1..]))
            .map(|((until, shaper), next)| Layer {
                shaper,
                until,
                slope: 1.0 / (next - until),
            })
            .collect();
        Ok(self)
    }

    /// The peak of the dither.
    pub fn dither(&self) -> f64 {
        self.dither
    }

    /// The filters and the largest input for each, including the last one that was added.
    pub fn levels(&self) -> &[(f64, Feedback)] {
        &self.levels
    }

    pub(crate) fn longest(&self) -> usize {
        self.levels
            .iter()
            .map(|l| l.1.longest())
            .fold(1, usize::max)
    }

    /// The feedback for an input of up to `level`. `past` ends with the latest error.
    #[inline(always)]
    pub(crate) fn sum(&self, level: f64, past: &[f64]) -> f64 {
        let above = self.levels.iter().position(|l| level <= l.0);
        let above = above.unwrap_or(self.levels.len() - 1);
        let (high, strong) = &self.levels[above];
        let part = strong.sum(past);
        if above == 0 || level >= *high {
            return part;
        }
        let (low, weak) = &self.levels[above - 1];
        let share = (level - low) / (high - low);
        (1.0 - share) * weak.sum(past) + share * part
    }

    pub(crate) fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// Whether the first layer works alone for an input of up to `level`.
    #[inline(always)]
    pub(crate) fn is_first(&self, level: f64) -> bool {
        self.layers.first().is_some_and(|l| level <= l.until)
    }

    /// The mix for an input of up to `level`: the part that comes from the `feedback` of the
    /// layers, and the share of the filters.
    #[inline(always)]
    pub(crate) fn mix(&self, level: f64, feedback: &[[f64; 2]], ch: usize) -> (f64, f64) {
        let Some(next) = self.layers.iter().position(|l| level <= l.until) else {
            // From the last layer to the filters.
            let last = self.layers.len() - 1;
            let layer = &self.layers[last];
            let share = ((level - layer.until) * layer.slope).min(1.0);
            return ((1.0 - share) * feedback[last][ch], share);
        };
        if next == 0 {
            return (feedback[0][ch], 0.0);
        }
        let layer = &self.layers[next - 1];
        let share = (level - layer.until) * layer.slope;
        let mix = (1.0 - share) * feedback[next - 1][ch] + share * feedback[next][ch];
        (mix, 0.0)
    }
}

