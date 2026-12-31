// SPDX-License-Identifier: MIT OR Apache-2.0
//! One-bit modulator that searches: the 4 cheapest paths through a CRFB loop of order 9.
//!
//! The loop is that of [`crate::modulator`], with a noise filter too steep for a plain sign
//! decision (H_inf 1.70, one zero pair above the audio band). Every sample each path is extended
//! by both bits; the cost of a path is the sum of its squared quantiser errors; the 4 cheapest
//! extensions are kept. The bit that goes out is the one the cheapest path chose
//! [`DECISION_DELAY`] samples ago, and paths that chose the other one are dropped. This is the
//! M-algorithm; the design and its figures are in docs/research/quality-directions.md
//! (experiment 5), the sources in PROVENANCE.md.
//!
//! Overload handling is that of the plain loop: input bound, state clip, and a reset after
//! sustained clipping, counted on the cheapest path.

use crate::filters::{f64s, ModTable};
use crate::modulator::{reset_run, BoundState, Counters, InputBound, RESET_RUN, STATE_CLIP};

/// Samples between a choice of a path and the bit that goes out.
pub const DECISION_DELAY: u32 = 60;

/// Order of the loop.
const N: usize = 9;
/// Paths kept.
const K: usize = 4;
/// Cost of a path that chose another bit than the one that went out: it never wins.
const DEAD: f64 = 1e30;
/// Added to the cost of a path whose states were clipped, so that a path that left the linear
/// loop wins only when every path did.
const CLIP_PENALTY: f64 = 1e3;
/// Low bits of a cost that hold its candidate's number while the candidates are sorted.
const TAG: u64 = 7;
/// Samples per call of the input bound.
const BLOCK: usize = 64;

/// CRFB order 9 for DSD64: seven zeros over 0 to 20000 Hz and a pair at 85000 Hz, H_inf 1.70.
///
/// Generated offline by `tools/modulator/design.py`:
/// `d = design(64, 9, 1.7, freqs=legendre_zero_freqs(7, 20000) + [85000])` and
/// `scaled(d, [-20, -15, -11, -8, -5, -2, 0, 1, 2])`; `pole_err = 2.9326e-10`.
#[doc(hidden)]
#[allow(clippy::unreadable_literal)]
#[rustfmt::skip]
pub static MOD_DSD64_N9: ModTable = ModTable {
    order: 9,
    umax: 0x0000000000000000,
    a: &[
        0x3fc67b33a1a402f9, 0x3fc4e08f5a01eaab, 0x3fc460c27445853e, 0x3fca044367f1ad06,
        0x3fc6f490e9182bfb, 0x3fc0b2bad67ad698, 0x3fbf019e7a9385f5, 0x3fc841b495589d56,
        0x3fc524395454728f,
    ],
    g: &[
        0x3f7565ddb1b2c000, 0x3f81db888c498000, 0x3f7d40bed1e76800, 0x3fb2473a23c9aa40,
    ],
    b: &[
        0x3fc67b33a1a402f9, 0x3fc4e08f5a01eaab, 0x3fc460c27445853e, 0x3fca044367f1ad06,
        0x3fc6f490e9182bfb, 0x3fc0b2bad67ad698, 0x3fbf019e7a9385f5, 0x3fc841b495589d56,
        0x3fc524395454728f, 0x3ff0000000000000,
    ],
    c: &[
        0x3fa0000000000000, 0x3fb0000000000000, 0x3fc0000000000000, 0x3fc0000000000000,
        0x3fc0000000000000, 0x3fd0000000000000, 0x3fe0000000000000, 0x3fe0000000000000,
        0x4010000000000000,
    ],
};

/// One value of each path.
type Lanes = [f64; K];

/// The state of the search: the paths, by state variable and then by path.
#[derive(Clone, Copy, Debug)]
struct Paths {
    x: [Lanes; N],
    cost: Lanes,
    /// The bits each path chose, the newest in bit 0.
    hist: [u64; K],
}

impl Paths {
    /// One path at rest with the choices `hist`; the others can never win.
    fn start(hist: u64) -> Paths {
        Paths {
            x: [[0.0; K]; N],
            cost: [0.0, DEAD, DEAD, DEAD],
            hist: [hist; K],
        }
    }
}

/// The searching modulator.
///
/// Its output lags its input by [`DECISION_DELAY`] samples: the first ones give no bit.
///
/// Not part of the supported API: hidden from the documentation and free to change in any
/// release.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct SearchModulator {
    a: [f64; N],
    g: [f64; N / 2],
    b: [f64; N + 1],
    c: [f64; N],
    paths: Paths,
    /// Samples still to come before the first bit goes out.
    wait: u32,
    limit: f64,
    bound: BoundState,
    run: u32,
    reset_run: u32,
    /// Counts so far.
    pub counters: Counters,
}

impl SearchModulator {
    /// A modulator from a coefficient table of order 9, hard-limiting its input to `limit`.
    pub fn new(t: &ModTable, limit: f64) -> SearchModulator {
        let mut m = SearchModulator {
            a: [0.0; N],
            g: [0.0; N / 2],
            b: [0.0; N + 1],
            c: [0.0; N],
            paths: Paths::start(0),
            wait: DECISION_DELAY,
            limit,
            bound: BoundState::new(InputBound::Clip),
            run: 0,
            reset_run: RESET_RUN,
            counters: Counters::default(),
        };
        m.a.copy_from_slice(&f64s(t.a));
        m.g.copy_from_slice(&f64s(t.g));
        m.b.copy_from_slice(&f64s(t.b));
        m.c.copy_from_slice(&f64s(t.c));
        m
    }

    /// Sets the clipped-state run that triggers a reset for DSD at `44.1 kHz x mult`.
    #[must_use]
    pub fn for_rate(mut self, mult: u32) -> SearchModulator {
        self.reset_run = reset_run(mult);
        self
    }

    /// Sets the input bound applied before the loop.
    #[must_use]
    pub fn with_bound(mut self, bound: InputBound) -> SearchModulator {
        self.bound = BoundState::new(bound);
        self
    }

    /// Modulates `u` and gives the bits (`true` = +1) to `emit`, [`DECISION_DELAY`] samples late.
    pub fn run(&mut self, u: &[f64], emit: &mut impl FnMut(bool)) {
        let mut held = [0.0; BLOCK];
        for part in u.chunks(BLOCK) {
            let held = &mut held[..part.len()];
            self.bound
                .block(part, held, self.limit, &mut self.counters.limited);
            self.search(held, emit);
        }
    }

    fn search(&mut self, u: &[f64], emit: &mut impl FnMut(bool)) {
        let (a, g, b, c) = (self.a, self.g, self.b, self.c);
        let mut s = self.paths;
        for &u in u {
            let (from, v, cost) = choose(&s, c[N - 1], b[N] * u);
            let mut hist = [0u64; K];
            for k in 0..K {
                hist[k] = (s.hist[from[k]] << 1) | u64::from(v[k] > 0.0);
            }
            s.hist = hist;
            s.cost = cost;
            s.x = step(&s.x, &from, &v, u, &a, &g, &b, &c);

            let mut peak = [0.0f64; K];
            for x in &s.x {
                for k in 0..K {
                    let m = x[k].abs();
                    peak[k] = if m > peak[k] { m } else { peak[k] };
                }
            }
            let hit = peak.map(|p| p > STATE_CLIP);
            let any = hit[0] | hit[1] | hit[2] | hit[3];
            if any {
                clip(&mut s, &hit);
            }

            let best = cheapest(&s.cost);
            let low = s.cost[best];
            let bit = (s.hist[best] >> DECISION_DELAY) & 1;
            if self.wait == 0 {
                emit(bit == 1);
                for k in 0..K {
                    let agrees = (s.hist[k] >> DECISION_DELAY) & 1 == bit;
                    s.cost[k] = if agrees { s.cost[k] - low } else { DEAD };
                }
            } else {
                self.wait -= 1;
                for q in &mut s.cost {
                    *q -= low;
                }
            }

            if any && hit[best] {
                self.counters.clipped += 1;
                self.run += 1;
                if self.run >= self.reset_run {
                    s = Paths::start(s.hist[best]);
                    self.run = 0;
                    self.counters.resets += 1;
                }
            } else {
                self.run = 0;
            }
        }
        self.paths = s;
    }
}

/// The 4 cheapest of the 8 extensions: the path each comes from, its new bit as +1 or -1, and
/// its cost. `last * x[N - 1] + direct` is a path's quantiser input.
///
/// The number of a candidate takes the place of the lowest bits of its cost, so that one integer
/// orders by cost and then by number; costs are never negative, and there their bit patterns
/// have the order of their values.
#[inline(always)]
fn choose(s: &Paths, last: f64, direct: f64) -> ([usize; K], Lanes, Lanes) {
    let mut plus = [0u64; K];
    let mut minus = [0u64; K];
    for k in 0..K {
        let y = last * s.x[N - 1][k] + direct;
        let (p, m) = (y - 1.0, y + 1.0);
        plus[k] = ((s.cost[k] + p * p).to_bits() & !TAG) | (2 * k + 1) as u64;
        minus[k] = ((s.cost[k] + m * m).to_bits() & !TAG) | (2 * k) as u64;
    }
    let (p, m) = (sort4(plus), sort4(minus));
    let mut from = [0usize; K];
    let mut v = [0.0; K];
    let mut cost = [0.0; K];
    for k in 0..K {
        // the smaller half of two sorted lists: each against the other one turned round
        let key = p[k].min(m[K - 1 - k]);
        from[k] = ((key & TAG) >> 1) as usize;
        v[k] = if key & 1 == 1 { 1.0 } else { -1.0 };
        cost[k] = f64::from_bits(key & !TAG);
    }
    (from, v, cost)
}

/// Sorts four numbers without a branch.
#[inline(always)]
fn sort4(v: [u64; 4]) -> [u64; 4] {
    let (a, b) = (v[0].min(v[1]), v[0].max(v[1]));
    let (c, d) = (v[2].min(v[3]), v[2].max(v[3]));
    let (lo, x) = (a.min(c), a.max(c));
    let (y, hi) = (b.min(d), b.max(d));
    [lo, x.min(y), x.max(y), hi]
}

/// The path with the lowest cost, the first of equals.
#[inline(always)]
fn cheapest(cost: &Lanes) -> usize {
    let two = |i: usize, j: usize| if cost[j] < cost[i] { j } else { i };
    two(two(0, 1), two(2, 3))
}

/// The CRFB update of [`crate::modulator`] for all paths: path `k` goes on from path `from[k]`
/// with the bit `v[k]`.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn step(
    old: &[Lanes; N],
    from: &[usize; K],
    v: &Lanes,
    u: f64,
    a: &[f64; N],
    g: &[f64; N / 2],
    b: &[f64; N + 1],
    c: &[f64; N],
) -> [Lanes; N] {
    let mut x = [[0.0; K]; N];
    for (x, old) in x.iter_mut().zip(old) {
        for k in 0..K {
            x[k] = old[from[k] & (K - 1)];
        }
    }
    let mut n = [[0.0; K]; N];
    for k in 0..K {
        n[0][k] = x[0][k] + (b[0] * u - a[0] * v[k]);
    }
    for (r, &g) in g.iter().enumerate() {
        let (p, q) = (2 * r + 1, 2 * r + 2);
        let (up, uq) = (b[p] * u, b[q] * u);
        for k in 0..K {
            let t = ((x[p][k] + c[p - 1] * x[p - 1][k]) - g * x[q][k]) + (up - a[p] * v[k]);
            n[p][k] = t;
            n[q][k] = (x[q][k] + (uq - a[q] * v[k])) + c[p] * t;
        }
    }
    n
}

/// Clips the states of the paths of `hit` and makes these paths dear.
#[cold]
#[inline(never)]
fn clip(s: &mut Paths, hit: &[bool; K]) {
    for x in &mut s.x {
        for x in x.iter_mut() {
            *x = x.clamp(-STATE_CLIP, STATE_CLIP);
        }
    }
    for (q, &hit) in s.cost.iter_mut().zip(hit) {
        if hit {
            *q += CLIP_PENALTY;
        }
    }
}

impl crate::registry::BitModulator for SearchModulator {
    fn process(&mut self, u: &[f64], bits: &mut Vec<bool>) {
        self.run(u, &mut |b| bits.push(b));
    }

    fn counters(&self) -> Counters {
        self.counters
    }

    fn reset(&mut self) {
        self.paths = Paths::start(0);
        self.wait = DECISION_DELAY;
        self.run = 0;
        self.bound.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(amp: f64, freq: f64, n: usize) -> Vec<f64> {
        let w = 2.0 * std::f64::consts::PI * freq / 2_822_400.0;
        (0..n).map(|i| amp * (w * i as f64).sin()).collect()
    }

    fn bits(m: &mut SearchModulator, u: &[f64]) -> Vec<bool> {
        let mut out = Vec::new();
        m.run(u, &mut |b| out.push(b));
        out
    }

    /// The search as its definition reads, one path after the other, with a full sort.
    fn by_definition(t: &ModTable, u: &[f64]) -> Vec<bool> {
        #[derive(Clone)]
        struct Path {
            x: [f64; N],
            cost: f64,
            tag: usize,
            chosen: Vec<bool>,
        }
        let (a, g, b, c) = (f64s(t.a), f64s(t.g), f64s(t.b), f64s(t.c));
        let delay = DECISION_DELAY as usize;
        let mut paths = vec![Path {
            x: [0.0; N],
            cost: 0.0,
            tag: 0,
            chosen: Vec::new(),
        }];
        let mut out = Vec::new();
        for (t, &u) in u.iter().enumerate() {
            let mut next = Vec::new();
            for p in &paths {
                for bit in [false, true] {
                    let v = if bit { 1.0 } else { -1.0 };
                    let e = (c[N - 1] * p.x[N - 1] + b[N] * u) - v;
                    let mut x = p.x;
                    x[0] = p.x[0] + (b[0] * u - a[0] * v);
                    for r in 0..N / 2 {
                        let (i, j) = (2 * r + 1, 2 * r + 2);
                        x[i] = ((p.x[i] + c[i - 1] * p.x[i - 1]) - g[r] * p.x[j])
                            + (b[i] * u - a[i] * v);
                        x[j] = (p.x[j] + (b[j] * u - a[j] * v)) + c[i] * x[i];
                    }
                    assert!(x.iter().all(|x| x.abs() <= STATE_CLIP), "clipped at {t}");
                    let cost = p.cost + e * e;
                    let mut chosen = p.chosen.clone();
                    chosen.push(bit);
                    next.push(Path {
                        x,
                        cost: f64::from_bits(cost.to_bits() & !TAG),
                        tag: next.len(),
                        chosen,
                    });
                }
            }
            next.sort_by(|p, q| p.cost.total_cmp(&q.cost).then(p.tag.cmp(&q.tag)));
            next.truncate(K);
            let low = next[0].cost;
            if t >= delay {
                let bit = next[0].chosen[0];
                out.push(bit);
                next.retain(|p| p.chosen[0] == bit);
                for p in &mut next {
                    p.chosen.remove(0);
                }
            }
            for p in &mut next {
                p.cost -= low;
            }
            paths = next;
        }
        out
    }

    #[test]
    fn gives_the_bits_of_the_definition() {
        let n = if cfg!(miri) { 400 } else { 60_000 };
        for (amp, freq) in [(0.0, 0.0), (0.5, 1000.0), (0.3, 9100.0)] {
            // the offset keeps two paths from being mirror images with one cost
            let u: Vec<f64> = sine(amp, freq, n).iter().map(|x| x + 0.001).collect();
            let got = bits(&mut SearchModulator::new(&MOD_DSD64_N9, 0.51), &u);
            assert_eq!(got.len(), n - DECISION_DELAY as usize);
            let want = by_definition(&MOD_DSD64_N9, &u);
            let first = got.iter().zip(&want).position(|(g, w)| g != w);
            assert_eq!(first, None, "{amp} at {freq} Hz: first difference");
        }
    }

    #[test]
    fn output_does_not_depend_on_the_cut_and_reset_starts_over() {
        let n = if cfg!(miri) { 300 } else { 20_000 };
        let u = sine(0.5, 3000.0, n);
        let new = || {
            SearchModulator::new(&MOD_DSD64_N9, 0.51)
                .for_rate(64)
                .with_bound(InputBound::default_soft(64, 0.4))
        };
        let mut m = new();
        let whole = bits(&mut m, &u);
        assert!(m.counters.limited > 0 || cfg!(miri));
        for cut in [1, 7, 64, 65] {
            let mut m = new();
            let parts: Vec<bool> = u.chunks(cut).flat_map(|c| bits(&mut m, c)).collect();
            assert!(parts == whole, "cut {cut}");
        }
        crate::registry::BitModulator::reset(&mut m);
        assert!(bits(&mut m, &u) == whole, "after a reset");
    }

    #[test]
    fn legal_signals_leave_the_states_at_half_the_clip() {
        let n = if cfg!(miri) { 300 } else { 500_000 };
        let mut peak = [0.0f64; N];
        for amp in [0.0, 0.25, 0.5] {
            let mut m = SearchModulator::new(&MOD_DSD64_N9, 0.51);
            for u in sine(amp, 1000.0, n).chunks(16) {
                m.run(u, &mut |_| {});
                let best = cheapest(&m.paths.cost);
                for (p, x) in peak.iter_mut().zip(&m.paths.x) {
                    *p = p.max(x[best].abs());
                }
            }
            assert_eq!((m.counters.clipped, m.counters.resets), (0, 0), "{amp}");
        }
        assert!(peak.iter().all(|&p| p <= 0.5 * STATE_CLIP), "{peak:?}");
    }

    /// An input far over the limit clips the states and resets them, and the loop recovers.
    #[test]
    fn recovers_from_an_overload() {
        let n = if cfg!(miri) { 400 } else { 50_000 };
        let mut m = SearchModulator::new(&MOD_DSD64_N9, 1.0);
        bits(&mut m, &vec![1.0; n]);
        assert!(m.counters.clipped > 0 && m.counters.resets > 0);
        let before = m.counters;
        bits(&mut m, &vec![0.0; 200]);
        let after = m.counters;
        bits(&mut m, &vec![0.0; n]);
        assert_eq!(m.counters, after, "still clipping (before {before:?})");
        assert!(bits(&mut m, &[f64::NAN, f64::INFINITY, -f64::INFINITY]).len() == 3);
    }

    #[test]
    fn sort_and_choice_agree_with_a_full_sort() {
        let mut r = 1u64;
        let mut next = || {
            r = r.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            r >> 33
        };
        for _ in 0..if cfg!(miri) { 20 } else { 2000 } {
            let mut s = Paths::start(0);
            for k in 0..K {
                s.x[N - 1][k] = next() as f64 / 1e9 - 1.0;
                s.cost[k] = next() as f64 / 1e9;
            }
            let (from, v, cost) = choose(&s, 1.0, 0.1);
            let mut got = cost;
            got.sort_by(f64::total_cmp);
            let mut all: Vec<f64> = (0..2 * K)
                .map(|i| {
                    let e = s.x[N - 1][i / 2] + 0.1 - if i % 2 == 1 { 1.0 } else { -1.0 };
                    f64::from_bits((s.cost[i / 2] + e * e).to_bits() & !TAG)
                })
                .collect();
            for k in 0..K {
                let i = 2 * from[k] + usize::from(v[k] > 0.0);
                assert_eq!(all[i], cost[k]);
            }
            all.sort_by(f64::total_cmp);
            assert_eq!(got[..], all[..K]);
        }
    }
}
