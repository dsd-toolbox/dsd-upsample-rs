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

/// One value for each of the four resonators, in two pairs.
type Four = [Pair; 2];

fn four(f: impl Fn(usize) -> f64) -> Four {
    [Pair([f(0), f(1)]), Pair([f(2), f(3)])]
}

/// The states of one path, in the order the update works on them: the first and the second state
/// of the four resonators, and the state before each resonator. That is the first integrator, and
/// again the second state of the first three: kept twice, so that a read never spans two writes.
#[derive(Clone, Copy, Debug, Default)]
struct States {
    before: Four,
    p: Four,
    q: Four,
}

/// The coefficients in the order of [`States`]. The feed-in `b` is the feedback `a`, and 1 into
/// the quantiser, so a state gets `a * (u - v)` from the input `u` and the bit `v`.
#[derive(Clone, Copy, Debug)]
struct Coeffs {
    /// Of the first integrator, and 0 for the three copies beside it.
    before: Four,
    ap: Four,
    aq: Four,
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
        SearchModulator {
            c: Coeffs {
                before: [Pair([a[0], 0.0]), Pair::default()],
                ap: four(|r| a[2 * r + 1]),
                aq: four(|r| a[2 * r + 2]),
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
        let mut s = self.paths;
        for &u in u {
            let now = s.now & 1;
            let y = std::array::from_fn(|k| c.last * s.x[now][k].q[1].0[1] + u);
            let (keys, best) = choose(&y, &s.cost);

            // The bit that goes out, and the costs. Nothing here waits for the update below.
            let chosen = |key: u64| (s.hist[from(key)] << 1) | (key & 1);
            let out = (chosen(best) >> DECISION_DELAY) & 1;
            let low = cost(best);
            let hist = keys.map(chosen);
            for k in 0..K {
                // All ones for a path that chose another bit. Before the first bit goes out all
                // choices of that time are 0 and agree.
                let other = (((hist[k] >> DECISION_DELAY) & 1) ^ out).wrapping_neg();
                let q = (cost(keys[k]) - low).to_bits();
                s.cost[k] = f64::from_bits((q & !other) | (DEAD.to_bits() & other));
            }
            s.hist = hist;
            if self.wait == 0 {
                emit(out == 1);
            } else {
                self.wait -= 1;
            }

            // The new states for either bit differ only by what the input and the bit add.
            let add = [drive(&c, u + 1.0), drive(&c, u - 1.0)];
            let mut peak = Pair::default();
            for (k, &key) in keys.iter().enumerate() {
                let n = step(&s.x[now][from(key)], &add[(key & 1) as usize], &c);
                for x in [n.before[0], n.p[0], n.p[1], n.q[0], n.q[1]] {
                    peak = peak.max(x.abs());
                }
                s.x[now ^ 1][k] = n;
            }
            s.now = now ^ 1;

            let clipped = higher(peak.0[0], peak.0[1]) > STATE_CLIP
                && clip(&mut s, keys.iter().position(|&k| k == best).unwrap_or(0));
            if clipped {
                self.counters.clipped += 1;
                self.run += 1;
                if self.run >= self.reset_run {
                    let best = keys.iter().position(|&k| k == best).unwrap_or(0);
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

/// The path a candidate of [`choose`] comes from; its new bit is bit 0 of the key.
#[inline(always)]
fn from(key: u64) -> usize {
    ((key & TAG) >> 1) as usize
}

/// The cost of a candidate.
#[inline(always)]
fn cost(key: u64) -> f64 {
    f64::from_bits(key & !TAG)
}

/// The 4 cheapest of the 8 extensions of the paths, and the cheapest of all. `y` are the paths'
/// quantiser inputs.
///
/// A candidate is one number: its cost, with its number in place of the lowest bits. That orders
/// by cost and then by number, because costs are never negative.
#[inline(always)]
fn choose(y: &[f64; K], costs: &[f64; K]) -> ([u64; K], u64) {
    let tagged = |k: usize| {
        let e = Pair::both(y[k]) + Pair([1.0, -1.0]);
        let q = Pair::both(costs[k]) + e * e;
        Pair([
            f64::from_bits((q.0[0].to_bits() & !TAG) | (2 * k) as u64),
            f64::from_bits((q.0[1].to_bits() & !TAG) | (2 * k + 1) as u64),
        ])
    };
    // the bit -1 and the bit +1, each list sorted, both at once
    let v = sort4([tagged(0), tagged(1), tagged(2), tagged(3)]);
    // the smaller half of the two lists: each against the other one turned round
    let keys = std::array::from_fn(|k| lower(v[k].0[0], v[K - 1 - k].0[1]).to_bits());
    (keys, lower(v[0].0[0], v[0].0[1]).to_bits())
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

/// What the difference `d` of the input and the bit adds to the states.
#[inline(always)]
fn drive(c: &Coeffs, d: f64) -> States {
    let d = Pair::both(d);
    let of = |a: &Four| [a[0] * d, a[1] * d];
    States {
        before: of(&c.before),
        p: of(&c.ap),
        q: of(&c.aq),
    }
}

/// The CRFB update of [`crate::modulator`] for one path, all resonators at once: each reads the
/// old state of the one before it.
#[inline(always)]
fn step(x: &States, add: &States, c: &Coeffs) -> States {
    let p = |h: usize| ((x.p[h] + c.cp[h] * x.before[h]) - c.g[h] * x.q[h]) + add.p[h];
    let p = [p(0), p(1)];
    let q = |h: usize| (x.q[h] + add.q[h]) + c.cq[h] * p[h];
    let q = [q(0), q(1)];
    let first = x.before[0].0[0] + add.before[0].0[0];
    States {
        before: [Pair([first, q[0].0[0]]), Pair([q[0].0[1], q[1].0[0]])],
        p,
        q,
    }
}

/// Clips the states and makes the paths dear in which that changed something; whether path
/// `best` is one of them.
#[cold]
#[inline(never)]
fn clip(s: &mut Paths, best: usize) -> bool {
    let mut hit = [false; K];
    for (k, x) in s.x[s.now & 1].iter_mut().enumerate() {
        let all = x.before.iter_mut().chain(&mut x.p).chain(&mut x.q);
        for x in all.flat_map(|x| &mut x.0) {
            hit[k] |= x.abs() > STATE_CLIP;
            *x = x.clamp(-STATE_CLIP, STATE_CLIP);
        }
        if hit[k] {
            s.cost[k] += CLIP_PENALTY;
        }
    }
    hit[best]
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
                    x[0] = p.x[0] + a[0] * (u - v);
                    for (r, &g) in g.iter().enumerate() {
                        let (i, j) = (2 * r + 1, 2 * r + 2);
                        x[i] = ((p.x[i] + c[i - 1] * p.x[i - 1]) - g * p.x[j]) + a[i] * (u - v);
                        x[j] = (p.x[j] + a[j] * (u - v)) + c[i] * x[i];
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
        let n = if cfg!(miri) { 300 } else { 500_000 };
        let mut peak = [0.0f64; N];
        for amp in [0.0, 0.25, 0.5] {
            let mut m = SearchModulator::new(&MOD_DSD64_N9, 0.51);
            for u in sine(amp, 1000.0, n).chunks(16) {
                m.run(u, &mut |_| {});
                let best = m.paths.cost.iter().position(|&q| q == 0.0).unwrap();
                let x = m.paths.x[m.paths.now][best];
                let resonators = x.p.iter().chain(&x.q).flat_map(|x| x.0);
                for (p, x) in peak
                    .iter_mut()
                    .zip(std::iter::once(x.before[0].0[0]).chain(resonators))
                {
                    *p = p.max(x.abs());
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
        let mut m = SearchModulator::new(&MOD_DSD64_N9, 2.0);
        bits(&mut m, &vec![1.5; n]);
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
            let x: [f64; K] = std::array::from_fn(|_| next() as f64 / 1e9 - 1.0);
            let costs: [f64; K] = std::array::from_fn(|_| next() as f64 / 1e9);
            let (keys, best) = choose(&x, &costs);
            let mut all: Vec<f64> = (0..2 * K)
                .map(|i| {
                    let e = x[i / 2] - if i % 2 == 1 { 1.0 } else { -1.0 };
                    f64::from_bits((costs[i / 2] + e * e).to_bits() & !TAG)
                })
                .collect();
            for key in keys {
                assert_eq!(all[2 * from(key) + (key & 1) as usize], cost(key));
            }
            let mut got = keys.map(cost);
            got.sort_by(f64::total_cmp);
            all.sort_by(f64::total_cmp);
            assert_eq!(got[..], all[..K]);
            assert_eq!(cost(best), all[0]);
        }
    }
}
