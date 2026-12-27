// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright Yohaku Craft (laminar-hull-sdm, https://github.com/yohakucraft/laminar-hull-sdm,
// tag v0.1.0, Apache-2.0 OR MIT). Ported for the ablation study in docs/ablation-laminar.md;
// changes: `crate::` paths, test modules removed. See NOTICE.
//! The amplitude that the loop has to be ready for, seen a little ahead.

use super::follow::{Follower, Pace, curve};

#[derive(Debug, Clone)]
pub(crate) struct Envelope {
    curve: Vec<f64>,
    followers: [Follower; 2],
    /// Samples not released yet. The last, incomplete tile starts at `current`.
    samples: [Vec<f64>; 2],
    current: usize,
    peaks: [f64; 2],
    levels: [Vec<f64>; 2],
}

impl Envelope {
    pub fn new(pace: &Pace, tile: usize) -> Self {
        let mut envelope = Self {
            curve: curve(tile),
            followers: [Follower::new(pace), Follower::new(pace)],
            samples: [Vec::new(), Vec::new()],
            current: 0,
            peaks: [0.0; 2],
            levels: [vec![0.0; tile], vec![0.0; tile]],
        };
        envelope.restart();
        envelope
    }

    pub fn restart(&mut self) {
        for follower in &mut self.followers {
            follower.restart();
            follower.push(0.0);
        }
        self.samples.iter_mut().for_each(Vec::clear);
        self.current = 0;
        self.peaks = [0.0; 2];
    }

    /// Hands every tile whose level has become certain to `sink`: the samples of both
    /// channels, and a level for each sample that is no smaller than its magnitude.
    pub fn process(
        &mut self,
        mut input: [&[f64]; 2],
        mut sink: impl FnMut([&[f64]; 2], [&[f64]; 2]),
    ) {
        let tile = self.curve.len();
        while !input[0].is_empty() {
            let missing = self.current + tile - self.samples[0].len();
            let count = missing.min(input[0].len());
            for (ch, input) in input.iter_mut().enumerate() {
                let (part, rest) = input.split_at(count);
                self.samples[ch].extend_from_slice(part);
                self.peaks[ch] = self.peaks[ch].max(largest(part));
                *input = rest;
            }
            if count < missing {
                return;
            }
            self.current += tile;
            let ends = [0, 1].map(|ch| self.followers[ch].push(self.peaks[ch]));
            self.peaks = [0.0; 2];
            let [Some(left), Some(right)] = ends else {
                continue;
            };
            for (ch, [start, end]) in [left, right].into_iter().enumerate() {
                let samples = self.samples[ch].iter().zip(&self.curve);
                for (level, (v, c)) in self.levels[ch].iter_mut().zip(samples) {
                    *level = (start + (end - start) * c).max(v.abs());
                }
            }
            let [left, right] = &self.samples;
            sink(
                [&left[..tile], &right[..tile]],
                [&self.levels[0], &self.levels[1]],
            );
            for samples in &mut self.samples {
                samples.drain(..tile);
            }
            self.current -= tile;
        }
    }
}

/// The largest magnitude, found in eight lanes at once.
fn largest(samples: &[f64]) -> f64 {
    let mut lanes = [0.0_f64; 8];
    for samples in samples.chunks(8) {
        for (lane, v) in lanes.iter_mut().zip(samples) {
            let v = v.abs();
            *lane = if v > *lane { v } else { *lane };
        }
    }
    lanes.into_iter().fold(0.0, f64::max)
}

