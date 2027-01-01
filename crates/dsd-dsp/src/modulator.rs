// SPDX-License-Identifier: MIT OR Apache-2.0
//! One-bit sigma-delta modulator: cascade of resonators with distributed feedback (CRFB).
//!
//! Structure and coefficient naming follow Schreier & Temes, "Understanding Delta-Sigma
//! Data Converters" (2005), and the CRFB form of the Delta-Sigma Toolbox (`stuffABCD`):
//! integrators in pairs, the second of each pair a delaying integrator fed from the first's
//! new value, a resonator feedback `-g` from the second to the first, feed-in `b`, feedback
//! `a` from the quantiser output and inter-stage gains `c`. The coefficients are designed
//! and scaled offline (tools/gen_tables.py); `tools/gen_tables.py` also checks this exact
//! operation order against the toolbox's own simulator.
//!
//! Overload handling: the input is bounded before the loop by [`InputBound`] (default:
//! hard-clipped to `limit`), every state is clipped to `STATE_CLIP`,
//! and if clipping persists for `reset_run(mult)` consecutive samples the states are reset
//! to 0. Each event is counted. The run is a time rule: 64 samples (5.67 microseconds) at
//! DSD256 and below, and the same time above it (128 at DSD512, 256 at DSD1024).

use crate::filters::{f64s, ModTable};

/// Integrator state bound. The scaled states stay within +-1 for stable inputs.
pub const STATE_CLIP: f64 = 1.5;
/// Consecutive samples with clipped states that trigger a reset at DSD256 and below
/// (5.67 microseconds at DSD256; the run at DSD64 and DSD128 is the same count, as before).
pub const RESET_RUN: u32 = 64;

/// The reset run for DSD at `44.1 kHz x mult`: [`RESET_RUN`] up to DSD256, then the same
/// time (so it doubles for each doubling of the rate).
pub const fn reset_run(mult: u32) -> u32 {
    if mult > 256 {
        RESET_RUN * (mult / 256)
    } else {
        RESET_RUN
    }
}

/// Overload counters of one channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Counters {
    /// Input samples bounded before the loop (with [`InputBound::Hard`] and during the hold
    /// window of [`InputBound::Soft`], samples between `hold` and `limit` are counted too).
    pub limited: u64,
    /// Samples in which at least one integrator state was clipped.
    pub clipped: u64,
    /// Modulator resets after sustained clipping.
    pub resets: u64,
}

impl Counters {
    /// Adds another channel's counts.
    pub fn add(&mut self, o: &Counters) {
        self.limited += o.limited;
        self.clipped += o.clipped;
        self.resets += o.resets;
    }
}

/// How modulator input exceeding `limit` is held before the loop.
///
/// Every variant passes finite input within `±limit` unchanged when inactive, so a channel
/// whose input stays within `±limit` produces the exact same bytes as [`InputBound::Clip`].
/// After an excursion above `limit`, in-range samples are also reduced during hold (and
/// release for [`InputBound::Soft`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub enum InputBound {
    /// Hard clip to `±limit` (the default of every earlier release).
    #[default]
    Clip,
    /// Hard pullback: once `|u| > limit`, hold the ceiling at `hold` (`<= limit`) for
    /// `hold_samples`, then return to exact passthrough.
    Hard {
        /// Ceiling held while active, as a fraction of 100 % modulation.
        hold: f64,
        /// Samples to stay held at `hold` after an excursion.
        hold_samples: u32,
    },
    /// Soft envelope limiter: once `|u| > limit`, drop a per-channel gain so peaks sit at
    /// `hold` (`<= limit`), hold for `hold_samples`, then release exponentially back to
    /// exact `1.0` with time constant `release_samples` (no `libm`; exact `1.0` is reached
    /// after about `20.7 * release_samples`, ~207 ms at the default). During release, legal
    /// input within `±limit` is never re-armed or counted as `limited`.
    Soft {
        /// Ceiling held while active, as a fraction of 100 % modulation.
        hold: f64,
        /// Samples to hold the reduced gain after an excursion.
        hold_samples: u32,
        /// Exponential release time constant in samples (`0` releases immediately; above
        /// about `10^7` samples, `f64` rounding stops before the `1 - 1e-9` snap to `1.0`).
        release_samples: u32,
    },
}

impl InputBound {
    /// Default hold ceiling ratio relative to `limit` for [`InputBound::Hard`] and
    /// [`InputBound::Soft`].
    pub const DEFAULT_HOLD_RATIO: f64 = 0.80;

    /// Default hold window at DSD64 (1 ms at 2.8224 MHz), scaled with the output rate.
    pub const fn hold_samples(mult: u32) -> u32 {
        44_100u32.saturating_mul(mult) / 1000
    }

    /// Default release time constant at DSD64 (10 ms at 2.8224 MHz), scaled with the
    /// output rate.
    pub const fn release_samples(mult: u32) -> u32 {
        44_100u32.saturating_mul(mult) / 100
    }

    /// The default hard pullback bound for DSD at `44.1 kHz x mult` with input `limit`.
    pub fn default_hard(mult: u32, limit: f64) -> InputBound {
        InputBound::Hard {
            hold: limit * Self::DEFAULT_HOLD_RATIO,
            hold_samples: Self::hold_samples(mult),
        }
    }

    /// The default soft envelope bound for DSD at `44.1 kHz x mult` with input `limit`.
    pub fn default_soft(mult: u32, limit: f64) -> InputBound {
        InputBound::Soft {
            hold: limit * Self::DEFAULT_HOLD_RATIO,
            hold_samples: Self::hold_samples(mult),
            release_samples: Self::release_samples(mult),
        }
    }
}

/// Factor per sample of the release of [`InputBound::Soft`]; 0 releases at once.
fn release_coeff(release_samples: u32) -> f64 {
    if release_samples == 0 {
        0.0
    } else {
        1.0 - 1.0 / f64::from(release_samples)
    }
}

/// Per-channel state of [`InputBound`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct BoundState {
    mode: InputBound,
    env_gain: f64,
    hold_left: u32,
}

impl BoundState {
    pub(crate) fn new(mode: InputBound) -> Self {
        Self {
            mode,
            env_gain: 1.0,
            hold_left: 0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.env_gain = 1.0;
        self.hold_left = 0;
    }

    /// Bounds the samples of `u` into `out` (of the same length).
    pub(crate) fn block(&mut self, u: &[f64], out: &mut [f64], lim: f64, limited: &mut u64) {
        let pairs = out.iter_mut().zip(u);
        match self.mode {
            InputBound::Clip => {
                for (o, &u) in pairs {
                    *o = Self::clip_sample(u, lim, limited);
                }
            }
            InputBound::Hard { hold, hold_samples } => {
                let h = hold.min(lim).max(0.0);
                for (o, &u) in pairs {
                    *o = self.hard_sample(u, lim, h, hold_samples, limited);
                }
            }
            InputBound::Soft {
                hold,
                hold_samples,
                release_samples,
            } => {
                let h = hold.min(lim).max(0.0);
                let rel = release_coeff(release_samples);
                for (o, &u) in pairs {
                    *o = self.soft_sample(u, lim, h, hold_samples, rel, limited);
                }
            }
        }
    }

    #[inline(always)]
    fn clip_sample(u0: f64, lim: f64, limited: &mut u64) -> f64 {
        if u0.abs() <= lim {
            u0
        } else {
            *limited += 1;
            if u0 > 0.0 {
                lim
            } else if u0 < 0.0 {
                -lim
            } else {
                0.0
            }
        }
    }

    #[inline(always)]
    fn hard_sample(
        &mut self,
        u0: f64,
        lim: f64,
        hold: f64,
        hold_len: u32,
        limited: &mut u64,
    ) -> f64 {
        let mag = u0.abs();
        if self.hold_left == 0 && mag <= lim {
            return u0;
        }
        if !u0.is_finite() {
            *limited += 1;
            self.hold_left = hold_len;
            return if u0 > 0.0 {
                hold
            } else if u0 < 0.0 {
                -hold
            } else {
                0.0
            };
        }
        if mag > lim {
            *limited += 1;
            self.hold_left = hold_len;
            hold.copysign(u0)
        } else {
            self.hold_left -= 1;
            if mag > hold {
                *limited += 1;
                hold.copysign(u0)
            } else {
                u0
            }
        }
    }

    #[inline(always)]
    fn soft_sample(
        &mut self,
        u0: f64,
        lim: f64,
        hold: f64,
        hold_len: u32,
        rel_coeff: f64,
        limited: &mut u64,
    ) -> f64 {
        let mag = u0.abs();
        if self.env_gain == 1.0 && mag <= lim {
            return u0;
        }
        if !u0.is_finite() {
            *limited += 1;
            self.hold_left = hold_len;
            let inf_gain = if lim > 0.0 { hold / lim } else { 0.0 };
            return if u0 > 0.0 {
                self.env_gain = inf_gain;
                hold
            } else if u0 < 0.0 {
                self.env_gain = inf_gain;
                -hold
            } else {
                0.0
            };
        }
        if mag > lim {
            let target = hold / mag;
            if target < self.env_gain {
                self.env_gain = target;
            }
            self.hold_left = hold_len;
            *limited += 1;
            return u0 * self.env_gain;
        }
        if self.hold_left > 0 {
            self.hold_left -= 1;
            if mag * self.env_gain > hold {
                self.env_gain = hold / mag;
                *limited += 1;
            }
            return u0 * self.env_gain;
        }
        if rel_coeff <= 0.0 {
            self.env_gain = 1.0;
            return u0;
        }
        self.env_gain = 1.0 - (1.0 - self.env_gain) * rel_coeff;
        if self.env_gain >= 1.0 - 1e-9 {
            self.env_gain = 1.0;
            return u0;
        }
        u0 * self.env_gain
    }
}

/// CRFB modulator, orders 5 to 8.
///
/// Not part of the supported API: hidden from the documentation and free to change in any
/// release.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct Modulator {
    order: usize,
    a: [f64; 8],
    g: [f64; 4],
    b: [f64; 9],
    c: [f64; 8],
    x: [f64; 8],
    limit: f64,
    bound: BoundState,
    run: u32,
    reset_run: u32,
    /// Counts so far.
    pub counters: Counters,
}

impl Modulator {
    /// A modulator from a coefficient table, hard-limiting its input to `limit`.
    #[doc(hidden)]
    pub fn new(t: &ModTable, limit: f64) -> Modulator {
        let mut m = Modulator {
            order: t.order,
            a: [0.0; 8],
            g: [0.0; 4],
            b: [0.0; 9],
            c: [0.0; 8],
            x: [0.0; 8],
            limit,
            bound: BoundState::new(InputBound::Clip),
            run: 0,
            reset_run: RESET_RUN,
            counters: Counters::default(),
        };
        m.a[..t.order].copy_from_slice(&f64s(t.a));
        m.g[..t.order / 2].copy_from_slice(&f64s(t.g));
        m.b[..=t.order].copy_from_slice(&f64s(t.b));
        m.c[..t.order].copy_from_slice(&f64s(t.c));
        m
    }

    /// Sets the clipped-state run that triggers a reset for DSD at `44.1 kHz x mult`.
    #[must_use]
    pub fn for_rate(mut self, mult: u32) -> Modulator {
        self.reset_run = reset_run(mult);
        self
    }

    /// Sets the input bound applied before the loop.
    #[must_use]
    pub fn with_bound(mut self, bound: InputBound) -> Modulator {
        self.bound = BoundState::new(bound);
        self
    }

    /// Modulates `u` and appends one bit per sample (`true` = +1) through `emit`.
    pub fn run(&mut self, u: &[f64], emit: &mut impl FnMut(bool)) {
        match self.order {
            5 => self.run_n::<5>(u, emit),
            6 => self.run_n::<6>(u, emit),
            7 => self.run_n::<7>(u, emit),
            _ => self.run_n::<8>(u, emit),
        }
    }

    #[inline(always)]
    fn run_n<const N: usize>(&mut self, u: &[f64], emit: &mut impl FnMut(bool)) {
        match self.bound.mode {
            InputBound::Clip => self.run_loop::<N, 0>(u, 0.0, 0, 0.0, emit),
            InputBound::Hard { hold, hold_samples } => {
                let h = hold.min(self.limit).max(0.0);
                self.run_loop::<N, 1>(u, h, hold_samples, 0.0, emit);
            }
            InputBound::Soft {
                hold,
                hold_samples,
                release_samples,
            } => {
                let h = hold.min(self.limit).max(0.0);
                let rel = release_coeff(release_samples);
                self.run_loop::<N, 2>(u, h, hold_samples, rel, emit);
            }
        }
    }

    #[inline(always)]
    fn run_loop<const N: usize, const MODE: u8>(
        &mut self,
        u: &[f64],
        hold: f64,
        hold_len: u32,
        rel_coeff: f64,
        emit: &mut impl FnMut(bool),
    ) {
        let (a, g, b, c) = (self.a, self.g, self.b, self.c);
        let mut x = self.x;
        let lim = self.limit;
        for &u0 in u {
            let u = match MODE {
                0 => BoundState::clip_sample(u0, lim, &mut self.counters.limited),
                1 => self
                    .bound
                    .hard_sample(u0, lim, hold, hold_len, &mut self.counters.limited),
                _ => self.bound.soft_sample(
                    u0,
                    lim,
                    hold,
                    hold_len,
                    rel_coeff,
                    &mut self.counters.limited,
                ),
            };
            let y = c[N - 1] * x[N - 1] + b[N] * u;
            let bit = y >= 0.0;
            // Both possible next states are computed before the comparison is known, then
            // one is selected without a branch: the same operations as a direct update, but
            // off the loop's critical path.
            let xp = step::<N>(&x, u, 1.0, &a, &g, &b, &c);
            let xm = step::<N>(&x, u, -1.0, &a, &g, &b, &c);
            let mask = 0u64.wrapping_sub(u64::from(bit));
            for i in 0..N {
                x[i] = f64::from_bits((xp[i].to_bits() & mask) | (xm[i].to_bits() & !mask));
            }
            let mut clipped = false;
            for s in x.iter_mut().take(N) {
                if s.abs() > STATE_CLIP {
                    *s = STATE_CLIP.copysign(*s);
                    clipped = true;
                }
            }
            if clipped {
                self.counters.clipped += 1;
                self.run += 1;
                if self.run >= self.reset_run {
                    x = [0.0; 8];
                    self.run = 0;
                    self.counters.resets += 1;
                }
            } else {
                self.run = 0;
            }
            emit(bit);
        }
        self.x = x;
    }
}

impl crate::registry::BitModulator for Modulator {
    fn process(&mut self, u: &[f64], bits: &mut Vec<bool>) {
        self.run(u, &mut |b| bits.push(b));
    }

    fn counters(&self) -> Counters {
        self.counters
    }

    fn reset(&mut self) {
        self.x = [0.0; 8];
        self.run = 0;
        self.bound.reset();
    }
}

/// Second-order modulator: two integrators and a one-bit quantiser, noise transfer function
/// (1 - z^-1)^2 (Candy, "A use of double integration in sigma delta modulation", IEEE
/// Trans. Commun., 1985). The states are scaled by 1/4 and 1/8 (powers of two, so the sign
/// of the quantiser input and every bit are those of the unscaled loop) to fit
/// [`STATE_CLIP`]. Its in-band noise is far above the CRFB modulator's; it is stable at a
/// higher input level than any CRFB table. Overload handling is that of [`Modulator`].
#[derive(Clone, Debug)]
pub struct SecondOrder {
    x1: f64,
    x2: f64,
    limit: f64,
    run: u32,
    reset_run: u32,
    /// Counts so far.
    pub counters: Counters,
}

impl SecondOrder {
    /// A second-order modulator, hard-limiting its input to `limit`.
    pub fn new(limit: f64) -> SecondOrder {
        SecondOrder {
            x1: 0.0,
            x2: 0.0,
            limit,
            run: 0,
            reset_run: RESET_RUN,
            counters: Counters::default(),
        }
    }

    /// Sets the clipped-state run that triggers a reset for DSD at `44.1 kHz x mult`.
    #[must_use]
    pub fn for_rate(mut self, mult: u32) -> SecondOrder {
        self.reset_run = reset_run(mult);
        self
    }

    /// Modulates `u` and appends one bit per sample (`true` = +1) through `emit`.
    pub fn run(&mut self, u: &[f64], emit: &mut impl FnMut(bool)) {
        let lim = self.limit;
        for &u0 in u {
            let u = if u0.abs() <= lim {
                u0
            } else {
                self.counters.limited += 1;
                if u0 > 0.0 {
                    lim
                } else if u0 < 0.0 {
                    -lim
                } else {
                    0.0
                }
            };
            let bit = self.x2 >= 0.0;
            let v = if bit { 1.0 } else { -1.0 };
            // x1 += u - v, x2 += x1 - v, with x1 scaled by 1/4 and x2 by 1/8
            self.x1 += 0.25 * (u - v);
            self.x2 += 0.5 * self.x1 - 0.125 * v;
            let mut clipped = false;
            for s in [&mut self.x1, &mut self.x2] {
                if s.abs() > STATE_CLIP {
                    *s = STATE_CLIP.copysign(*s);
                    clipped = true;
                }
            }
            if clipped {
                self.counters.clipped += 1;
                self.run += 1;
                if self.run >= self.reset_run {
                    self.x1 = 0.0;
                    self.x2 = 0.0;
                    self.run = 0;
                    self.counters.resets += 1;
                }
            } else {
                self.run = 0;
            }
            emit(bit);
        }
    }
}

impl crate::registry::BitModulator for SecondOrder {
    fn process(&mut self, u: &[f64], bits: &mut Vec<bool>) {
        self.run(u, &mut |b| bits.push(b));
    }

    fn counters(&self) -> Counters {
        self.counters
    }

    fn reset(&mut self) {
        self.x1 = 0.0;
        self.x2 = 0.0;
        self.run = 0;
    }
}

/// One CRFB state update for quantiser output `v` (+-1), in the operation order of
/// tools/gen_tables.py's reference.
#[inline(always)]
#[allow(clippy::assign_op_pattern, clippy::too_many_arguments)]
fn step<const N: usize>(
    x: &[f64; 8],
    u: f64,
    v: f64,
    a: &[f64; 8],
    g: &[f64; 4],
    b: &[f64; 9],
    c: &[f64; 8],
) -> [f64; 8] {
    let odd = N % 2;
    let mut n = *x;
    // resonator pairs, last first, so that each reads its predecessor's old state
    let mut k = (N - odd) / 2;
    while k > 0 {
        k -= 1;
        let p = odd + 2 * k;
        let q = p + 1;
        // grouped so that the loop-carried dependency chain is short
        let mut t = if p > 0 {
            (x[p] + c[p - 1] * x[p - 1]) + (b[p] * u - g[k] * x[q])
        } else {
            x[p] + (b[p] * u - g[k] * x[q])
        };
        t = t - a[p] * v;
        let s = (x[q] + (b[q] * u - a[q] * v)) + c[p] * t;
        n[p] = t;
        n[q] = s;
    }
    if odd == 1 {
        n[0] = (x[0] + b[0] * u) - a[0] * v;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    mod reference {
        include!("../tests/data/crfb_ref.rs");
    }
    mod audio_reference {
        include!("../tests/data/crfb_audio_ref.rs");
    }

    fn pack(m: &mut Modulator, u: &[f64]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let (mut acc, mut n) = (0u8, 0);
        m.run(u, &mut |b| {
            acc = (acc << 1) | u8::from(b);
            n += 1;
            if n == 8 {
                bytes.push(acc);
                acc = 0;
                n = 0;
            }
        });
        bytes
    }

    /// Direct `BoundState` test: after an excursion, `Hard` holds at `hold` for exactly
    /// `hold_samples` and then returns to bit-identical passthrough.
    #[test]
    fn hard_recovers_to_exact_passthrough_after_hold() {
        let lim = 0.51;
        let hold = 0.408;
        let hold_len = 16u32;
        let mut bs = BoundState::new(InputBound::Hard {
            hold,
            hold_samples: hold_len,
        });
        let mut limited = 0u64;
        assert_eq!(bs.hard_sample(0.6, lim, hold, hold_len, &mut limited), hold);
        assert_eq!(limited, 1);
        for _ in 0..hold_len {
            assert_eq!(
                bs.hard_sample(0.45, lim, hold, hold_len, &mut limited),
                hold
            );
        }
        assert_eq!(limited, 1 + u64::from(hold_len));
        // Immediately after hold_samples, legal input within +-limit passes bit-identically.
        let legal = 0.45f64;
        let out = bs.hard_sample(legal, lim, hold, hold_len, &mut limited);
        assert_eq!(out.to_bits(), legal.to_bits());
        assert_eq!(limited, 1 + u64::from(hold_len));
    }

    /// Direct `BoundState` test: after one excursion, `Soft` releases back to exact `1.0`
    /// even while fed a legal sine peaking at `0.50` (between `hold = 0.408` and `limit = 0.51`),
    /// without re-arming the hold or counting legal samples as `limited`.
    #[test]
    fn soft_releases_under_legal_sine_above_hold() {
        let lim = 0.51;
        let hold = lim * InputBound::DEFAULT_HOLD_RATIO;
        let hold_len = 100u32;
        let rel_len = 1000u32;
        let rel_coeff = 1.0 - 1.0 / f64::from(rel_len);
        let mut bs = BoundState::new(InputBound::Soft {
            hold,
            hold_samples: hold_len,
            release_samples: rel_len,
        });
        let mut limited = 0u64;
        let y0 = bs.soft_sample(0.6, lim, hold, hold_len, rel_coeff, &mut limited);
        assert!((y0 - hold).abs() < 1e-12);
        assert_eq!(limited, 1);
        for _ in 0..hold_len {
            let y = bs.soft_sample(0.2, lim, hold, hold_len, rel_coeff, &mut limited);
            assert!(y < 0.2);
        }
        assert_eq!(limited, 1);
        // Feed a legal sine peaking at 0.50 (> hold = 0.408, < limit = 0.51) for 22 time constants.
        let n = (rel_len as usize) * 22;
        let mut saw_reduced = false;
        for i in 0..n {
            let u = 0.50 * (2.0 * std::f64::consts::PI * 0.01 * i as f64).sin();
            let y = bs.soft_sample(u, lim, hold, hold_len, rel_coeff, &mut limited);
            if i == 0 && u.abs() > 0.0 {
                saw_reduced = y.abs() < u.abs();
            } else if i < 10 && y.abs() < u.abs() {
                saw_reduced = true;
            }
        }
        assert!(
            saw_reduced,
            "expected gain to still be reduced right after hold"
        );
        assert_eq!(
            limited, 1,
            "legal sine samples during release must not be counted"
        );
        assert_eq!(
            bs.env_gain, 1.0,
            "expected exact 1.0 gain after 22 time constants"
        );
        let legal = 0.50f64;
        let out = bs.soft_sample(legal, lim, hold, hold_len, rel_coeff, &mut limited);
        assert_eq!(out.to_bits(), legal.to_bits());
        assert_eq!(limited, 1);
    }

    /// Direct `BoundState` test: `+Inf` sets gain to `hold / lim` rather than muting to `0.0`.
    #[test]
    fn soft_inf_does_not_mute_channel() {
        let lim = 0.51;
        let hold = lim * InputBound::DEFAULT_HOLD_RATIO;
        let mut bs = BoundState::new(InputBound::Soft {
            hold,
            hold_samples: 8,
            release_samples: 64,
        });
        let mut limited = 0u64;
        let rel = 1.0 - 1.0 / 64.0;
        let y_inf = bs.soft_sample(f64::INFINITY, lim, hold, 8, rel, &mut limited);
        assert_eq!(y_inf, hold);
        let y_next = bs.soft_sample(0.2, lim, hold, 8, rel, &mut limited);
        assert!((y_next - 0.2 * (hold / lim)).abs() < 1e-12);
        assert_eq!(limited, 1);
    }

    /// The reset run is the same time at DSD256 and above, and unchanged below.
    #[test]
    fn reset_run_is_a_time_rule() {
        let t = |m: u32| f64::from(reset_run(m)) / (44_100.0 * f64::from(m));
        for m in [64, 128, 256] {
            assert_eq!(reset_run(m), 64);
        }
        assert_eq!(reset_run(512), 128);
        assert_eq!(reset_run(1024), 256);
        assert_eq!(t(512), t(256));
        assert_eq!(t(1024), t(256));
    }

    /// `for_rate` puts the time rule into the modulator: under sustained overload each reset
    /// follows at least `reset_run(mult)` clipped samples, and the default stays 64.
    #[test]
    fn for_rate_sets_the_reset_run_used_by_the_loop() {
        let t = crate::tables::modulator(256, 6, false).unwrap();
        assert_eq!(Modulator::new(t, 0.6).reset_run, RESET_RUN);
        for mult in [256u32, 512, 1024] {
            let t = crate::tables::modulator(mult, 6, false).unwrap();
            let mut m = Modulator::new(t, 0.6).for_rate(mult);
            assert_eq!(m.reset_run, reset_run(mult));
            let (n, half) = if cfg!(miri) {
                (4_000, 2_000)
            } else {
                (400_000, 20_000)
            };
            let u: Vec<f64> = (0..n)
                .map(|i| if (i / half) % 2 == 0 { 2.0 } else { -2.0 })
                .collect();
            m.run(&u, &mut |_| {});
            let c = m.counters;
            if c.resets > 0 {
                assert!(
                    c.clipped >= c.resets * u64::from(reset_run(mult)),
                    "DSD{mult}: {} clipped, {} resets",
                    c.clipped,
                    c.resets
                );
            }
        }
    }

    /// The audio-band tables (tools/modulator/design.py, states scaled by powers of two)
    /// match the generator's reference too.
    #[test]
    fn audio_table_matches_python_reference() {
        use audio_reference::*;
        let t = crate::tables::modulator(CRFB_AUDIO_REF_RATE, CRFB_AUDIO_REF_ORDER, false).unwrap();
        let mut m = Modulator::new(t, 1.0);
        let u: Vec<f64> = (0..8192)
            .map(|i| ((i % 97) as f64 - 48.0) / 128.0)
            .collect();
        assert_eq!(pack(&mut m, &u), CRFB_AUDIO_REF_BITS.to_vec());
        assert_eq!(m.counters, Counters::default());
    }

    /// The recurrence matches the generator's Python reference bit for bit (which in turn
    /// matches the toolbox simulator); see tools/gen_tables.py.
    #[test]
    fn matches_python_reference() {
        use reference::*;
        let t = crate::tables::modulator(CRFB_REF_RATE, CRFB_REF_ORDER, true).unwrap();
        let mut m = Modulator::new(t, 1.0);
        let u: Vec<f64> = (0..8192)
            .map(|i| ((i % 97) as f64 - 48.0) / 128.0)
            .collect();
        let mut bytes = Vec::new();
        let (mut acc, mut n) = (0u8, 0);
        m.run(&u, &mut |b| {
            acc = (acc << 1) | u8::from(b);
            n += 1;
            if n == 8 {
                bytes.push(acc);
                acc = 0;
                n = 0;
            }
        });
        assert_eq!(bytes, CRFB_REF_BITS.to_vec());
        assert_eq!(m.counters, Counters::default());
    }

    /// Driving every design far past full scale stays bounded and is counted.
    #[test]
    fn overload_is_limited_and_counted() {
        let (n, half) = if cfg!(miri) {
            (1_200, 500)
        } else {
            (200_000, 5_000)
        };
        for (mult, order, wide) in (5..=8).flat_map(|o| {
            [64, 128, 256, 512, 1024].into_iter().flat_map(move |m| {
                [(m, o, false), (m, o, true)]
                    .into_iter()
                    .filter(|c| c.0 <= 256 || !c.2)
            })
        }) {
            {
                let t = crate::tables::modulator(mult, order, wide).unwrap();
                let mut m = Modulator::new(t, 0.6);
                let u: Vec<f64> = (0..n)
                    .map(|i| if (i / half) % 2 == 0 { 2.0 } else { -2.0 })
                    .collect();
                let mut ones = 0u64;
                m.run(&u, &mut |b| ones += u64::from(b));
                assert!(m.counters.limited > 0);
                assert!(m.x.iter().all(|v| v.is_finite() && v.abs() <= STATE_CLIP));
                assert!(ones > 0 && ones < n);
            }
        }
    }
}

/// Study of look-ahead (trellis) modulation at DSD512 (F8 of docs/research/dsd512-dsd1024-spike.md at tag v0.3.0).
/// Not part of the library: `cargo test --release --lib trellis_study -- --ignored --nocapture`.
#[cfg(test)]
mod trellis_study {
    use super::*;
    use std::time::Instant;

    /// Look-ahead of depth `d` (`d == 0`: the plain loop). All 2^d bit paths are stepped with
    /// the input held; the path whose quantiser inputs `y` over the horizon have the least
    /// energy wins and its first bit is emitted.
    fn run_look<const N: usize>(m: &mut Modulator, u: &[f64], d: usize) -> Vec<bool> {
        let (a, g, b, c) = (m.a, m.g, m.b, m.c);
        let mut x = m.x;
        let mut out = Vec::with_capacity(u.len());
        for &u0 in u {
            let u = u0.clamp(-m.limit, m.limit);
            let bit = if d == 0 {
                c[N - 1] * x[N - 1] + b[N] * u >= 0.0
            } else {
                let mut best = (f64::INFINITY, false);
                for path in 0..(1u32 << d) {
                    let mut s = x;
                    let mut cost = 0.0;
                    let mut first = false;
                    for k in 0..d {
                        let bk = (path >> k) & 1 == 1;
                        if k == 0 {
                            first = bk;
                        }
                        s = step::<N>(&s, u, if bk { 1.0 } else { -1.0 }, &a, &g, &b, &c);
                        for v in s.iter_mut().take(N) {
                            *v = v.clamp(-STATE_CLIP, STATE_CLIP);
                        }
                        let y = c[N - 1] * s[N - 1] + b[N] * u;
                        cost += y * y;
                    }
                    if cost < best.0 {
                        best = (cost, first);
                    }
                }
                best.1
            };
            x = step::<N>(&x, u, if bit { 1.0 } else { -1.0 }, &a, &g, &b, &c);
            let mut clipped = false;
            for v in x.iter_mut().take(N) {
                if v.abs() > STATE_CLIP {
                    *v = STATE_CLIP.copysign(*v);
                    clipped = true;
                }
            }
            if clipped {
                m.counters.clipped += 1;
                m.run += 1;
                if m.run >= RESET_RUN {
                    x = [0.0; 8];
                    m.run = 0;
                    m.counters.resets += 1;
                }
            } else {
                m.run = 0;
            }
            out.push(bit);
        }
        m.x = x;
        out
    }

    /// In-band proxy: sinc^4 decimation by 128 of the +-1 stream, then the residual after a
    /// least-squares fit of the test tone (dB re the tone's amplitude), over bins up to ~22 kHz
    /// is approximated by the whole decimated band (176.4 kHz rate; wide, so a pessimistic proxy).
    fn residual_db(bits: &[bool], f_hz: f64, rate: f64, amp: f64) -> f64 {
        let r = 128usize;
        let v: Vec<f64> = bits.iter().map(|&b| if b { 1.0 } else { -1.0 }).collect();
        let mut s = v;
        for _ in 0..4 {
            let mut acc = vec![0.0; s.len() + 1];
            for i in 0..s.len() {
                acc[i + 1] = acc[i] + s[i];
            }
            s = (0..s.len())
                .map(|i| acc[i + 1] - acc[i.saturating_sub(r - 1)])
                .collect();
        }
        let norm = (r as f64).powi(4);
        let y: Vec<f64> = s.iter().skip(4 * r).step_by(r).map(|v| v / norm).collect();
        let fs = rate / r as f64;
        let (mut sc, mut ss, mut sy2) = (0.0, 0.0, 0.0);
        let n = y.len() as f64;
        for (i, &yy) in y.iter().enumerate() {
            let w = 2.0 * std::f64::consts::PI * f_hz * (i as f64 + 4.0) / fs;
            sc += yy * w.cos();
            ss += yy * w.sin();
            sy2 += yy * yy;
        }
        let (ac, as_) = (2.0 * sc / n, 2.0 * ss / n);
        let fit = (ac * ac + as_ * as_) / 2.0;
        let mean_sq = sy2 / n;
        10.0 * ((mean_sq - fit).max(1e-30) / (amp * amp / 2.0)).log10()
    }

    #[test]
    #[ignore]
    fn study() {
        let rate = 22_579_200.0;
        let secs = 0.1;
        let n = (rate * secs) as usize;
        for order in [5usize, 6, 7, 8] {
            let t = crate::tables::modulator(512, order, false).unwrap();
            println!("== DSD512 order {order}");
            let mut plain_time = 0.0;
            for d in [0usize, 1, 2, 3, 4] {
                let go = |u: &[f64]| {
                    let mut m = Modulator::new(t, 0.55);
                    let bits = match order {
                        5 => run_look::<5>(&mut m, u, d),
                        6 => run_look::<6>(&mut m, u, d),
                        7 => run_look::<7>(&mut m, u, d),
                        _ => run_look::<8>(&mut m, u, d),
                    };
                    (bits, m.counters)
                };
                let f = 1000.0;
                let tone: Vec<f64> = (0..n)
                    .map(|i| 0.5 * (2.0 * std::f64::consts::PI * f * i as f64 / rate).sin())
                    .collect();
                let t0 = Instant::now();
                let (bits, c1) = go(&tone);
                let el = t0.elapsed().as_secs_f64();
                if d == 0 {
                    plain_time = el;
                }
                let res = residual_db(&bits, f, rate, 0.5);
                // hot: square wave at the limit, 100 Hz, and rail-to-rail steps beyond it
                let hot: Vec<f64> = (0..n / 4)
                    .map(|i| if (i / 20_000) % 2 == 0 { 0.55 } else { -0.55 })
                    .collect();
                let (_, c2) = go(&hot);
                let over: Vec<f64> = (0..n / 4)
                    .map(|i| if (i / 5000) % 2 == 0 { 2.0 } else { -2.0 })
                    .collect();
                let (_, c3) = go(&over);
                // idle: silence and a tiny DC offset; count the ones ratio and the longest run
                let idle = |dc: f64| {
                    let (b, _) = go(&vec![dc; n / 4]);
                    let (mut run, mut longest) = (0usize, 0usize);
                    for w in b.windows(2) {
                        run = if w[0] == w[1] { run + 1 } else { 0 };
                        longest = longest.max(run);
                    }
                    let ones = b.iter().filter(|&&v| v).count() as f64 / b.len() as f64;
                    (ones, longest)
                };
                let (o0, l0) = idle(0.0);
                let (o1, l1) = idle(1.0 / 4096.0);
                println!(
                    "depth {d}: cost x{:.2}  tone1k resid {res:.1} dB  hot clip/reset {}/{}  over lim/clip/reset {}/{}/{}  idle0 ones {o0:.4} run {l0}  idleDC ones {o1:.4} run {l1}  (tone cnt {}/{})",
                    el / plain_time, c2.clipped, c2.resets, c3.limited, c3.clipped, c3.resets,
                    c1.clipped, c1.resets
                );
            }
        }
    }
}

#[cfg(test)]
mod segment_study {
    //! Parallel-in-time study for DSD512 and DSD1024 (issue 185): the stream is cut at fixed
    //! points, every segment starts from zero state after a warm-up of the preceding input,
    //! and the audio-band noise of the joined output is compared with the sequential run.
    //! Ignored by default; run with
    //! `cargo test --release -p dsd-upsample segment_study -- --ignored --nocapture`.
    use super::*;

    const N: usize = 1 << 17; // analysed output samples at 352.8 kHz
    const K: usize = 372; // tone cycles in the record (coherent)
    const ORDER: usize = 8; // CIC order

    fn bits(mult: u32, u: &[f64], start: usize, end: usize, warm: usize) -> Vec<i8> {
        let t = crate::tables::modulator(mult, 6, false).unwrap();
        let mut m = Modulator::new(t, 0.51).for_rate(mult);
        let from = start.saturating_sub(warm);
        let mut out = Vec::with_capacity(end - from);
        m.run(&u[from..end], &mut |b| out.push(if b { 1i8 } else { -1 }));
        out.split_off(start - from)
    }

    /// CIC lowpass and decimation by `r` of +-1 bits to 352.8 kHz.
    fn cic(b: &[i8], r: usize) -> Vec<f64> {
        let mut st = [0i64; ORDER];
        let mut y = Vec::with_capacity(b.len() / r);
        for (i, &v) in b.iter().enumerate() {
            let mut s = i64::from(v);
            for a in st.iter_mut() {
                *a = a.wrapping_add(s);
                s = *a;
            }
            if (i + 1) % r == 0 {
                y.push(s);
            }
        }
        for _ in 0..ORDER {
            let mut prev = 0i64;
            for v in y.iter_mut() {
                let d = v.wrapping_sub(prev);
                prev = *v;
                *v = d;
            }
        }
        let g = (r as f64).powi(ORDER as i32);
        y.iter().map(|&v| v as f64 / g).collect()
    }

    fn fft(re: &mut [f64], im: &mut [f64]) {
        let n = re.len();
        let mut j = 0;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j |= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let ang = -2.0 * std::f64::consts::PI / len as f64;
            for s in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (wr, wi) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                    let (a, b) = (s + k, s + k + len / 2);
                    let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                    re[b] = re[a] - xr;
                    im[b] = im[a] - xi;
                    re[a] += xr;
                    im[a] += xi;
                }
            }
            len <<= 1;
        }
    }

    /// Power 20 Hz to 20 kHz without the tone bins, dB re a full-scale sine, and the tone level.
    fn band(y: &[f64]) -> (f64, f64) {
        let y = &y[y.len() - N..];
        let w: Vec<f64> = (0..N)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / N as f64).cos())
            .collect();
        let mut re: Vec<f64> = y.iter().zip(&w).map(|(a, b)| a * b).collect();
        let mut im = vec![0.0; N];
        fft(&mut re, &mut im);
        let wsq: f64 = w.iter().map(|v| v * v).sum();
        let p = |k: usize| (re[k] * re[k] + im[k] * im[k]) * 2.0 / (wsq * N as f64) / 0.5;
        let hz = 352_800.0 / N as f64;
        let (lo, hi) = ((20.0 / hz).ceil() as usize, (20_000.0 / hz) as usize);
        let tone: f64 = (K - 3..=K + 3).map(p).sum();
        let all: f64 = (lo..=hi).map(p).sum();
        let noise = (all - tone).max(1e-30);
        (10.0 * noise.log10(), 10.0 * tone.log10())
    }

    fn study(mult: u32, amp: f64) {
        let r = (mult / 8) as usize;
        let m = (N + 8) * r;
        let u: Vec<f64> = (0..m)
            .map(|i| amp * (2.0 * std::f64::consts::PI * (K * i) as f64 / (N * r) as f64).sin())
            .collect();
        let (seq, tone) = band(&cic(&bits(mult, &u, 0, m, 0), r));
        println!("DSD{mult}, amplitude {amp}: sequential in-band noise {seq:.2} dBFS, tone {tone:.2} dBFS");
        let seg = 1usize << 20;
        for warm in [0usize, 1 << 8, 1 << 10, 1 << 12, 1 << 14, 1 << 16] {
            let mut all = Vec::new();
            let mut s = 0;
            while s < m {
                let e = (s + seg).min(m);
                all.extend(bits(mult, &u, s, e, warm));
                s = e;
            }
            let (n, t) = band(&cic(&all, r));
            println!(
                "  segments of 2^20, warm-up {warm:>6}: noise {n:.2} dBFS ({:+.2} dB), tone {t:.2}",
                n - seq
            );
        }
    }

    #[test]
    #[ignore = "study; prints a table"]
    fn segment_seams() {
        for mult in [512, 1024] {
            for amp in [0.4, 0.0] {
                study(mult, amp);
            }
        }
    }
}
