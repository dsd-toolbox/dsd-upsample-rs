// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright Yohaku Craft (laminar-hull-sdm, https://github.com/yohakucraft/laminar-hull-sdm,
// tag v0.1.0, Apache-2.0 OR MIT). Ported for the ablation study in docs/ablation-laminar.md;
// changes: `crate::` paths, test modules removed. See NOTICE.
//! The loop that turns both channels into bits.
//!
//! The next bit depends on the last error, so the loop has to take one sample at a time. Both
//! channels advance together, because they are independent and can overlap.

use super::{
    Hull,
    dither::{Dither, SEEDS},
    shaper::State,
};

/// How far inside its bound the filters start to pull the loop back, more than any rounding.
const MARGIN: f64 = 1e-9;

#[derive(Debug, Clone)]
pub(crate) struct Modulator {
    hull: Hull,
    dither: [Dither; 2],
    /// The errors as far back as the longest delay, followed by those of the current tile.
    past: [Vec<f64>; 2],
    layers: Vec<State>,
    /// The feedback of every layer for the next sample.
    feedback: Vec<[f64; 2]>,
    /// The share of the filters after they had to pull the loop back. It fades out.
    pull: [f64; 2],
    fading: f64,
    /// How often the filters pulled.
    pub pulls: [u64; 2],
    /// The largest error so far.
    pub largest: [f64; 2],
    /// Ablation switch: never pull the bounded filters in (ours, not laminar-hull's).
    pub no_pull: bool,
}

impl Modulator {
    /// The pull fades by a factor of e in `fading` samples.
    pub fn new(hull: &Hull, fading: f64) -> Self {
        // `exp(-x)` for a small `x`, written out to be the same on every system.
        let x = 1.0 / fading;
        let factor = 1.0 - x * (1.0 - x / 2.0 * (1.0 - x / 3.0 * (1.0 - x / 4.0)));
        Self {
            dither: SEEDS.map(|seed| Dither::new(seed, hull.dither())),
            past: [(); 2].map(|()| vec![0.0; hull.longest()]),
            layers: vec![State::default(); hull.layers().len()],
            feedback: vec![[0.0; 2]; hull.layers().len()],
            hull: hull.clone(),
            pull: [0.0; 2],
            fading: factor,
            pulls: [0; 2],
            largest: [0.0; 2],
            no_pull: false,
        }
    }

    pub fn restart(&mut self) {
        self.dither = SEEDS.map(|seed| Dither::new(seed, self.hull.dither()));
        self.past.iter_mut().for_each(|past| past.fill(0.0));
        self.layers.fill(State::default());
        self.feedback.fill([0.0; 2]);
        self.pull = [0.0; 2];
        self.pulls = [0; 2];
        self.largest = [0.0; 2];
    }

    /// `levels` are at least as large as the magnitudes of `input` and at most 1.
    pub fn process(&mut self, input: [&[f64]; 2], levels: [&[f64]; 2], bits: &mut [Packer; 2]) {
        let start = self.past[0].len();
        let count = input[0].len();
        for past in &mut self.past {
            past.resize(start + count, 0.0);
        }
        for i in 0..count {
            let (u, level) = (input.map(|v| v[i]), levels.map(|v| v[i]));
            if self.layers.is_empty() {
                for ch in 0..2 {
                    let v = u[ch] + self.filters(ch, level[ch], start + i);
                    self.quantize(ch, v, start + i, bits);
                }
            } else {
                self.step(u, level, start + i, bits);
            }
        }
        for past in &mut self.past {
            past.drain(..count);
        }
    }

    /// The feedback of the filters for the sample at `at`.
    #[inline(always)]
    fn filters(&self, ch: usize, level: f64, at: usize) -> f64 {
        self.hull.sum(level, &self.past[ch][..at])
    }

    /// Writes one bit. Returns the output and its error.
    #[inline(always)]
    fn quantize(&mut self, ch: usize, v: f64, at: usize, bits: &mut [Packer; 2]) -> (f64, f64) {
        let one = v + self.dither[ch].next() >= 0.0;
        let output = if one { 1.0 } else { -1.0 };
        let error = v - output;
        self.past[ch][at] = error;
        self.largest[ch] = self.largest[ch].max(error.abs());
        bits[ch].push(one);
        (output, error)
    }

    /// One sample with layers. The filters are only added up when they are needed.
    #[inline(always)]
    fn step(&mut self, u: [f64; 2], level: [f64; 2], at: usize, bits: &mut [Packer; 2]) {
        let bound = 2.0 + self.hull.dither() - MARGIN;
        let mut errors = [0.0; 2];
        // What drives the first layer.
        let mut first = [0.0; 2];
        for ch in 0..2 {
            self.pull[ch] *= self.fading;
            if self.pull[ch] < 1e-12 {
                self.pull[ch] = 0.0;
            }
            let (mix, share) = self.hull.mix(level[ch], &self.feedback, ch);
            let mut v = u[ch] + mix;
            let alone = share == 0.0 && self.pull[ch] == 0.0 && v.abs() <= bound;
            if !alone {
                let filters = self.filters(ch, level[ch], at);
                v = if self.no_pull {
                    u[ch] + mix + share * filters
                } else {
                    self.hold(ch, u[ch], mix + share * filters, filters, bound)
                };
            }
            let (output, error) = self.quantize(ch, v, at, bits);
            errors[ch] = error;
            // Both are the same but for the rounding.
            first[ch] = if alone && self.hull.is_first(level[ch]) {
                u[ch] - output
            } else {
                error - self.feedback[0][ch]
            };
        }
        let layers = self.hull.layers().iter().zip(&mut self.layers);
        for (i, (y, (layer, x))) in self.feedback.iter_mut().zip(layers).enumerate() {
            let drive = if i == 0 {
                first
            } else {
                [errors[0] - y[0], errors[1] - y[1]]
            };
            *y = layer.shaper.advance(x, drive);
        }
    }

    /// The sum in front of the quantizer, moved towards that of the filters as far as it
    /// takes to stay within `bound`.
    fn hold(&mut self, ch: usize, u: f64, mix: f64, filters: f64, bound: f64) -> f64 {
        let at = |share: f64| u + ((1.0 - share) * mix + share * filters);
        let v = at(self.pull[ch]);
        if v.abs() <= bound {
            return v;
        }
        self.pulls[ch] += 1;
        let side = 1.0_f64.copysign(v);
        let (outside, inside) = (side * (u + mix), side * (u + filters));
        let distance = outside - inside;
        let share = if inside >= bound || distance <= 1e-15 {
            1.0
        } else {
            (outside - bound) / distance
        };
        self.pull[ch] = share.max(self.pull[ch]).min(1.0);
        at(self.pull[ch])
    }
}

/// Collects bits into bytes, the earliest bit on top.
#[derive(Debug, Clone, Default)]
pub(crate) struct Packer {
    pub bytes: Vec<u8>,
    byte: u8,
    pub filled: u32,
}

impl Packer {
    #[inline(always)]
    fn push(&mut self, one: bool) {
        self.byte = self.byte << 1 | u8::from(one);
        self.filled += 1;
        if self.filled == 8 {
            self.bytes.push(self.byte);
            self.filled = 0;
        }
    }
}

