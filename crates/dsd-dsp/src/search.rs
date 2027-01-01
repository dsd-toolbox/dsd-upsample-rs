// SPDX-License-Identifier: MIT OR Apache-2.0
//! One-bit modulator that searches: the 4 cheapest paths through a CRFB loop of order 9.
//!
//! The loop is that of [`crate::modulator`], with a noise filter too steep for a plain sign
//! decision (H_inf 1.70 at DSD64 and 1.55 at DSD128, one zero pair above the audio band). Every
//! sample each path is extended by both bits; the cost of a path is the sum of its squared
//! quantiser errors; the 4 cheapest extensions are kept. The bit that goes out is the one the
//! cheapest path chose [`DECISION_DELAY`] samples ago, and paths that chose the other one are
//! dropped. This is the M-algorithm; the design and its figures are in
//! docs/research/quality-directions.md (experiments 5 and 6), the sources in PROVENANCE.md.
//!
//! Overload handling is that of the plain loop: input bound, state clip, and a reset after
//! sustained clipping. The cheapest path is watched and counted; when its states pass the clip,
//! those of all paths are clipped.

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
/// Added to the cost of a path whose states were clipped.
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

/// CRFB order 9 for DSD128: the same zeros, H_inf 1.55.
///
/// Generated offline by `tools/modulator/design.py`:
/// `d = design(128, 9, 1.55, freqs=legendre_zero_freqs(7, 20000) + [85000])` and
/// `scaled(d, [-22, -17, -13, -9, -6, -3, -1, 1, 2])`; `pole_err = 5.4451e-09`.
#[doc(hidden)]
#[allow(clippy::unreadable_literal)]
#[rustfmt::skip]
pub static MOD_DSD128_N9: ModTable = ModTable {
    order: 9,
    umax: 0x0000000000000000,
    a: &[
        0x3fbfbf8244bc3d57, 0x3fc29b22e3b206e7, 0x3fc5e41cb35f17e8, 0x3fc15413823f9321,
        0x3fc28f14ba1c0221, 0x3fc05a23b4214bd0, 0x3fc29ddfb3320c4e, 0x3fc237c84ad2fbea,
        0x3fc2becf63b4e9ec,
    ],
    g: &[
        0x3f5565fa4fedc000, 0x3f61dbd8482ad000, 0x3f5d4194cd084000, 0x3f9251b6e2321100,
    ],
    b: &[
        0x3fbfbf8244bc3d57, 0x3fc29b22e3b206e7, 0x3fc5e41cb35f17e8, 0x3fc15413823f9321,
        0x3fc28f14ba1c0221, 0x3fc05a23b4214bd0, 0x3fc29ddfb3320c4e, 0x3fc237c84ad2fbea,
        0x3fc2becf63b4e9ec, 0x3ff0000000000000,
    ],
    c: &[
        0x3fa0000000000000, 0x3fb0000000000000, 0x3fb0000000000000, 0x3fc0000000000000,
        0x3fc0000000000000, 0x3fd0000000000000, 0x3fd0000000000000, 0x3fe0000000000000,
        0x4010000000000000,
    ],
};

/// Two values worked on together. Every CPU we build for has instructions for a pair of `f64`;
/// a type of its own makes the compiler use them in the same way for the whole update.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(align(16))]
struct Pair([f64; 2]);

impl Pair {
    #[inline(always)]
    fn both(x: f64) -> Pair {
        Pair([x, x])
    }

    #[inline(always)]
    fn min(self, o: Pair) -> Pair {
        Pair([lower(self.0[0], o.0[0]), lower(self.0[1], o.0[1])])
    }

    #[inline(always)]
    fn max(self, o: Pair) -> Pair {
        Pair([higher(self.0[0], o.0[0]), higher(self.0[1], o.0[1])])
    }

    #[inline(always)]
    fn abs(self) -> Pair {
        Pair([self.0[0].abs(), self.0[1].abs()])
    }
}

impl std::ops::Add for Pair {
    type Output = Pair;
    #[inline(always)]
    fn add(self, o: Pair) -> Pair {
        Pair([self.0[0] + o.0[0], self.0[1] + o.0[1]])
    }
}

impl std::ops::Sub for Pair {
    type Output = Pair;
    #[inline(always)]
    fn sub(self, o: Pair) -> Pair {
        Pair([self.0[0] - o.0[0], self.0[1] - o.0[1]])
    }
}

impl std::ops::Mul for Pair {
    type Output = Pair;
    #[inline(always)]
    fn mul(self, o: Pair) -> Pair {
        Pair([self.0[0] * o.0[0], self.0[1] * o.0[1]])
    }
}

/// The lower of two numbers, one instruction (`f64::min` also handles NaN).
#[inline(always)]
fn lower(a: f64, b: f64) -> f64 {
    if a < b {
        a
    } else {
        b
    }
}

/// The higher of two numbers, one instruction.
#[inline(always)]
fn higher(a: f64, b: f64) -> f64 {
    if a > b {
        a
    } else {
        b
    }
}

/// One value for each of the four resonators: the first and the third, the second and the fourth.
/// The state that goes into the second and the fourth resonator is then a pair as it was written.
type Four = [Pair; 2];

fn four(f: impl Fn(usize) -> f64) -> Four {
    [Pair([f(0), f(2)]), Pair([f(1), f(3)])]
}

/// The states of one path, in the order the update works on them: the first integrator (and a 0),
/// then the first and the second state of the four resonators.
#[derive(Clone, Copy, Debug, Default)]
struct States {
    first: Pair,
    p: Four,
    q: Four,
}

impl States {
    /// The largest magnitude of a state.
    #[inline(always)]
    fn peak(&self) -> f64 {
        let p = self.p[0].abs().max(self.p[1].abs());
        let q = self.q[0].abs().max(self.q[1].abs());
        let m = p.max(q).max(self.first.abs());
        higher(m.0[0], m.0[1])
    }
}

/// The coefficients in the order of [`States`]. The feed-in `b` is the feedback `a`, and 1 into
/// the quantiser, so a state gets `a * u - a * v` from the input `u` and the bit `v`.
#[derive(Clone, Copy, Debug)]
struct Coeffs {
    a: States,
    /// `-a * v` for the bits -1 and +1: read, never written, so no read waits for a write.
    bit: [States; 2],
    g: Four,
    /// Gain into the first and into the second state of each resonator.
    cp: Four,
    cq: Four,
    /// Last state to the quantiser.
    last: f64,
}

/// The state of the search.
#[derive(Clone, Copy, Debug)]
struct Paths {
    /// The states of the paths now (`x[now]`) and room for the next ones.
    x: [[States; K]; 2],
    now: usize,
    cost: [f64; K],
    /// The bits each path chose, the newest in bit 0.
    hist: [u64; K],
}

impl Paths {
    /// One path at rest with the choices `hist`; the others can never win.
    fn start(hist: u64) -> Paths {
        Paths {
            x: [[States::default(); K]; 2],
            now: 0,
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
    c: Coeffs,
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
        let (a, g, b, c) = (f64s(t.a), f64s(t.g), f64s(t.b), f64s(t.c));
        assert_eq!((t.order, a.len(), g.len()), (N, N, N / 2));
        assert!(
            b[..N] == a[..] && b[N] == 1.0,
            "a table with another feed-in"
        );
        let times = |v: f64| States {
            first: Pair([a[0] * v, 0.0]),
            p: four(|r| a[2 * r + 1] * v),
            q: four(|r| a[2 * r + 2] * v),
        };
        SearchModulator {
            c: Coeffs {
                a: times(1.0),
                bit: [times(1.0), times(-1.0)],
                g: four(|r| g[r]),
                cp: four(|r| c[2 * r]),
                cq: four(|r| c[2 * r + 1]),
                last: c[N - 1],
            },
            paths: Paths::start(0),
            wait: DECISION_DELAY,
            limit,
            bound: BoundState::new(InputBound::Clip),
            run: 0,
            reset_run: RESET_RUN,
            counters: Counters::default(),
        }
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
        let c = self.c;
        // Each a variable of its own: what is never indexed at run time then stays in registers.
        let Paths {
            mut x,
            mut now,
            mut cost,
            mut hist,
        } = self.paths;
        let (mut wait, mut run) = (self.wait, self.run);
        for &u in u {
            now &= 1;
            let last = |k: usize| Pair([x[now][k].q[1].0[1], x[now][k + 1].q[1].0[1]]);
            let y = [last(0), last(2)].map(|x| Pair::both(c.last) * x + Pair::both(u));
            let keys = choose(y, [Pair([cost[0], cost[1]]), Pair([cost[2], cost[3]])]);

            // The bit that goes out, and the costs. Nothing here waits for the update below.
            hist = keys.map(|key| (hist[from(key)] << 1) | (key & 1));
            let out = (hist[0] >> DECISION_DELAY) & 1;
            let low = cost_of(keys[0]);
            cost = std::array::from_fn(|k| {
                // All ones for a path that chose another bit. Before the first bit goes out all
                // choices of that time are 0 and agree.
                let other = (((hist[k] >> DECISION_DELAY) & 1) ^ out).wrapping_neg();
                let q = (cost_of(keys[k]) - low).to_bits();
                f64::from_bits((q & !other) | (DEAD.to_bits() & other))
            });
            if wait == 0 {
                emit(out == 1);
            } else {
                wait -= 1;
            }

            // The new states for either bit differ only by what the bit adds.
            let input = drive(&c.a, u);
            for (k, &key) in keys.iter().enumerate() {
                let bit = &c.bit[(key & 1) as usize];
                x[now ^ 1][k] = step(&x[now][from(key)], &input, bit, &c);
            }
            now ^= 1;

            // Only the cheapest path can go out, so that one, the first, is watched.
            if x[now][0].peak() > STATE_CLIP {
                clip(&mut x[now], &mut cost);
                self.counters.clipped += 1;
                run += 1;
                if run >= self.reset_run {
                    Paths { x, now, cost, hist } = Paths::start(hist[0]);
                    run = 0;
                    self.counters.resets += 1;
                }
            } else {
                run = 0;
            }
        }
        self.paths = Paths { x, now, cost, hist };
        (self.wait, self.run) = (wait, run);
    }
}

/// The path a candidate of [`choose`] comes from; its new bit is bit 0 of the key.
#[inline(always)]
fn from(key: u64) -> usize {
    ((key & TAG) >> 1) as usize
}

/// The cost of a candidate.
#[inline(always)]
fn cost_of(key: u64) -> f64 {
    f64::from_bits(key & !TAG)
}

/// The 4 cheapest of the 8 extensions of the paths, the cheapest of all first. `y` are the paths'
/// quantiser inputs.
///
/// A candidate is one number: its cost, with its number in place of the lowest bits. That orders
/// by cost and then by number, because costs are never negative.
#[inline(always)]
fn choose(y: [Pair; K / 2], costs: [Pair; K / 2]) -> [u64; K] {
    // paths `k` and `k + 1` with one bit
    let tagged = |k: usize, bit: usize| {
        let e = y[k / 2] - Pair::both(if bit == 1 { 1.0 } else { -1.0 });
        let q = costs[k / 2] + e * e;
        Pair([
            f64::from_bits((q.0[0].to_bits() & !TAG) | (2 * k + bit) as u64),
            f64::from_bits((q.0[1].to_bits() & !TAG) | (2 * k + 2 + bit) as u64),
        ])
    };
    // the candidates of paths 0 and 2 and those of paths 1 and 3, each list sorted, both at once
    let v = sort4([tagged(0, 0), tagged(2, 0), tagged(0, 1), tagged(2, 1)]);
    // the smaller half of the two lists: each against the other one turned round
    let m: [f64; K] = std::array::from_fn(|k| lower(v[k].0[0], v[K - 1 - k].0[1]));
    // the first is the cheapest of one list, the last that of the other
    [lower(m[0], m[3]), m[1], m[2], higher(m[0], m[3])].map(f64::to_bits)
}

/// Sorts four numbers, twice, without a branch.
#[inline(always)]
fn sort4(v: [Pair; 4]) -> [Pair; 4] {
    let (a, b) = (v[0].min(v[1]), v[0].max(v[1]));
    let (c, d) = (v[2].min(v[3]), v[2].max(v[3]));
    let (lo, x) = (a.min(c), a.max(c));
    let (y, hi) = (b.min(d), b.max(d));
    [lo, x.min(y), x.max(y), hi]
}

/// What the input `u` adds to the states.
#[inline(always)]
fn drive(a: &States, u: f64) -> States {
    let u = Pair::both(u);
    States {
        first: a.first * u,
        p: [a.p[0] * u, a.p[1] * u],
        q: [a.q[0] * u, a.q[1] * u],
    }
}

/// The CRFB update of [`crate::modulator`] for one path, all resonators at once: each reads the
/// old state of the one before it.
#[inline(always)]
fn step(x: &States, input: &States, bit: &States, c: &Coeffs) -> States {
    let before = [Pair([x.first.0[0], x.q[1].0[0]]), x.q[0]];
    let p = |h: usize| ((x.p[h] + c.cp[h] * before[h]) - c.g[h] * x.q[h]) + (input.p[h] + bit.p[h]);
    let p = [p(0), p(1)];
    let q = |h: usize| (x.q[h] + (input.q[h] + bit.q[h])) + c.cq[h] * p[h];
    States {
        first: x.first + (input.first + bit.first),
        p,
        q: [q(0), q(1)],
    }
}

/// Clips the states of all paths, and makes the paths dear in which that changed something, so
/// that a path that left the linear loop goes on only when every path did.
#[cold]
#[inline(never)]
fn clip(x: &mut [States; K], cost: &mut [f64; K]) {
    for (x, cost) in x.iter_mut().zip(cost) {
        if x.peak() > STATE_CLIP {
            *cost += CLIP_PENALTY;
            for x in [&mut x.first].into_iter().chain(&mut x.p).chain(&mut x.q) {
                x.0 = x.0.map(|x| x.clamp(-STATE_CLIP, STATE_CLIP));
            }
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
        let (a, g, c) = (f64s(t.a), f64s(t.g), f64s(t.c));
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
                    let e = (c[N - 1] * p.x[N - 1] + u) - v;
                    let mut x = p.x;
                    x[0] = p.x[0] + (a[0] * u - a[0] * v);
                    for (r, &g) in g.iter().enumerate() {
                        let (i, j) = (2 * r + 1, 2 * r + 2);
                        x[i] =
                            ((p.x[i] + c[i - 1] * p.x[i - 1]) - g * p.x[j]) + (a[i] * u - a[i] * v);
                        x[j] = (p.x[j] + (a[j] * u - a[j] * v)) + c[i] * x[i];
                    }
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
            assert!(
                next.iter()
                    .all(|p| p.x.iter().all(|x| x.abs() <= STATE_CLIP)),
                "clipped at {t}"
            );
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

    const TABLES: [&ModTable; 2] = [&MOD_DSD64_N9, &MOD_DSD128_N9];

    #[test]
    fn gives_the_bits_of_the_definition() {
        let n = if cfg!(miri) { 120 } else { 60_000 };
        let signals = [(0.0, 0.0), (0.5, 1000.0), (0.3, 9100.0)];
        for (t, (amp, freq)) in TABLES.iter().flat_map(|t| signals.map(|s| (*t, s))) {
            // the offset keeps two paths from being mirror images with one cost
            let u: Vec<f64> = sine(amp, freq, n).iter().map(|x| x + 0.001).collect();
            let got = bits(&mut SearchModulator::new(t, 0.51), &u);
            assert_eq!(got.len(), n - DECISION_DELAY as usize);
            let want = by_definition(t, &u);
            let first = got.iter().zip(&want).position(|(g, w)| g != w);
            assert_eq!(first, None, "{amp} at {freq} Hz: first difference");
        }
    }

    #[test]
    fn output_does_not_depend_on_the_cut_and_reset_starts_over() {
        let n = if cfg!(miri) { 300 } else { 20_000 };
        let u = sine(0.5, 3000.0, n);
        let new = || {
            SearchModulator::new(&MOD_DSD64_N9, 0.4)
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
        let n = if cfg!(miri) { 150 } else { 500_000 };
        let mut peak = 0.0f64;
        for (t, amp) in TABLES
            .iter()
            .flat_map(|t| [0.0, 0.25, 0.5].map(|a| (*t, a)))
        {
            let mut m = SearchModulator::new(t, 0.51);
            for u in sine(amp, 1000.0, n).chunks(16) {
                m.run(u, &mut |_| {});
                let x = m.paths.x[m.paths.now][0];
                peak = peak.max(x.peak());
            }
            assert_eq!((m.counters.clipped, m.counters.resets), (0, 0), "{amp}");
        }
        assert!(peak <= 0.5 * STATE_CLIP, "{peak}");
    }

    /// An input far over the limit clips the states and resets them, and the loop recovers.
    #[test]
    fn recovers_from_an_overload() {
        let n = if cfg!(miri) { 400 } else { 50_000 };
        for t in TABLES {
            let mut m = SearchModulator::new(t, 2.0);
            bits(&mut m, &vec![1.5; n]);
            assert!(m.counters.clipped > 0 && m.counters.resets > 0);
            let before = m.counters;
            bits(&mut m, &vec![0.0; 200]);
            let after = m.counters;
            bits(&mut m, &vec![0.0; n]);
            assert_eq!(m.counters, after, "still clipping (before {before:?})");
            assert!(bits(&mut m, &[f64::NAN, f64::INFINITY, -f64::INFINITY]).len() == 3);
        }
    }

    #[test]
    fn sort_and_choice_agree_with_a_full_sort() {
        let mut r = 1u64;
        let mut next = || {
            r = r.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            r >> 33
        };
        for _ in 0..if cfg!(miri) { 20 } else { 2000 } {
            let x: [f64; K] = std::array::from_fn(|_| next() as f64 / 1e9 - 1.0);
            let costs: [f64; K] = std::array::from_fn(|_| next() as f64 / 1e9);
            let two = |v: &[f64; K]| [Pair([v[0], v[1]]), Pair([v[2], v[3]])];
            let keys = choose(two(&x), two(&costs));
            let mut all: Vec<f64> = (0..2 * K)
                .map(|i| {
                    let e = x[i / 2] - if i % 2 == 1 { 1.0 } else { -1.0 };
                    f64::from_bits((costs[i / 2] + e * e).to_bits() & !TAG)
                })
                .collect();
            for key in keys {
                assert_eq!(all[2 * from(key) + (key & 1) as usize], cost_of(key));
            }
            let mut got = keys.map(cost_of);
            got.sort_by(f64::total_cmp);
            all.sort_by(f64::total_cmp);
            assert_eq!(got[..], all[..K]);
            assert_eq!(cost_of(keys[0]), all[0]);
        }
    }
}
