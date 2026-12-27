// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright Yohaku Craft (laminar-hull-sdm, https://github.com/yohakucraft/laminar-hull-sdm,
// tag v0.1.0, Apache-2.0 OR MIT). Ported for the ablation study in docs/ablation-laminar.md;
// changes: `crate::` paths, test modules removed. See NOTICE.
//! The rule behind both controls: follow a demand that is known a little ahead.
//!
//! Time is cut into tiles, and each tile has a demand `t[k]`. The level at the border
//! between two tiles has to meet both of them, `r[k] = max(t[k-1], t[k])`, and is
//!
//! ```text
//! level[k] = max(level[k-1] - fall, r[k], r[k+1] - rise, r[k+2] - 2 rise, ...)
//! ```
//!
//! From border to border the level moves along a smooth curve that stays between its two
//! ends. So it meets the demand everywhere, starts to rise before a demand arrives, and
//! never rises by more than `rise` or falls by more than `fall` per tile.

use std::collections::VecDeque;

/// How a control moves over time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    /// Length of a tile in seconds.
    pub tile: f64,
    /// The largest rise per tile, as a share of the full range. The control looks far enough
    /// ahead to cross the full range at this speed.
    pub rise: f64,
    /// The largest fall per tile, as a share of the full range.
    pub fall: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct Follower {
    rise: f64,
    fall: f64,
    /// Borders to look at after the next one.
    ahead: usize,
    /// Demands, from the tile before the next one to be released.
    demands: VecDeque<f64>,
    level: Option<f64>,
}

impl Follower {
    pub fn new(pace: &Pace) -> Self {
        Self {
            rise: pace.rise,
            fall: pace.fall,
            ahead: (1.0 / pace.rise).ceil() as usize - 1,
            demands: VecDeque::new(),
            level: None,
        }
    }

    pub fn restart(&mut self) {
        self.demands.clear();
        self.level = None;
    }

    /// Takes the demand of the next tile. The very first one stands for the time before the
    /// first tile.
    ///
    /// Returns the levels at both ends of the oldest tile that has not been released, as soon
    /// as they are certain.
    pub fn push(&mut self, demand: f64) -> Option<[f64; 2]> {
        self.demands.push_back(demand);
        if self.demands.len() < self.ahead + 3 {
            return None;
        }
        let border = |k: usize| {
            (0..=self.ahead)
                .map(|d| self.demands[k + d].max(self.demands[k + d + 1]) - d as f64 * self.rise)
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let start = self.level.unwrap_or_else(|| border(0));
        let end = border(1).max(start - self.fall);
        self.level = Some(end);
        self.demands.pop_front();
        Some([start, end])
    }
}

/// The curve from 0 to 1 across a tile, level at both ends.
pub(crate) fn curve(tile: usize) -> Vec<f64> {
    let step = 1.0 / tile as f64;
    (0..tile)
        .map(|i| {
            let t = i as f64 * step;
            t * t * (3.0 - 2.0 * t)
        })
        .collect()
}

