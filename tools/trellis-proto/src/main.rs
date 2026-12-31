// SPDX-License-Identifier: MIT OR Apache-2.0
//! Research prototype for docs/research/trellis.md at tag v0.3.0 (issue 380): a CRFB one-bit modulator
//! whose bit decision is taken by an M-algorithm trellis (K survivor paths, decision delay D)
//! instead of the sign of the quantiser input. Not part of the product crates.
//!
//! The recurrence is that of `modulator.rs` (and `tools/modulator/dsm.c`). Each sample every
//! survivor is extended by both bits; the cost of a path is a decayed sum of the weighted
//! squared (scaled) states; the K cheapest extensions survive; the bit D samples back of the
//! cheapest path is output and survivors that disagree with it are dropped. K = 1 with D = 0
//! is not the plain loop (it still picks the cheaper of two bits): `--mode plain` is.
//!
//! `--cost qerr` (issue 25 on GitHub) adds up the squared quantiser error (y - v)^2 instead of the states,
//! and `--surv pattern` keeps one survivor per pattern of the last log2(K) bits instead of the K
//! cheapest. Both follow the description Yohaku Craft published in dsd-upsample-rs issue 24 on
//! GitHub (cost and survivor rule; the code here is our own). `--bound soft` is the soft input bound of
//! `modulator.rs`.
//!
//! ```text
//! trellis --coef FILE --mode plain|trellis [--k K] [--delay D] [--rho R] [--clip 1.5]
//!         [--cost state|qerr] [--surv best|pattern] [--bound clip|soft]
//!         [--limit 0.51] [--reset-run 64] [--bits OUT] --gen KIND --amp A [--fn F] [--fn2 F2]
//!         [--seed S] --n N
//! ```
//! `--pred a1,...,a8 --alpha W` adds W times the squared error of a linear prediction of the new bit from
//! the last eight: bit patterns the predictor expects are cheap whatever the input is.
//! `--mu M` weighs the quantiser error e by 1 + M z^-1 before it is squared: with M above 0 error at low
//! frequencies costs more than error near half the sampling rate, with M below 0 less.
//! `--fast` runs the same search (`qerr`, `pattern`, K = 4 or 8, order 5 to 9) or the plain loop in a
//! form made for speed; the plain one has no reset.
//!
//! KIND: dc, sine, burst (a sine for 2^16 samples, then exact zeros), square, rand (held +-amp for `fn` samples), twotone (fn, fn2 cycles per
//! sample), white (uniform noise held for `fn` samples). FILE has `n` then the arrays a, g, b,
//! c (one per line, whitespace separated), as written by `tools/modulator/trellis.py`.
//! Prints one JSON line: counts, ns per sample, the largest state values.

use std::io::Write;
use std::time::Instant;

const MAXN: usize = 9;
const MAXK: usize = 64;

#[derive(Clone)]
struct Coef {
    n: usize,
    a: [f64; MAXN],
    g: [f64; MAXN / 2],
    b: [f64; MAXN + 1],
    c: [f64; MAXN],
}

#[inline(always)]
fn step(s: &Coef, x: &[f64; MAXN], u: f64, v: f64) -> [f64; MAXN] {
    let n = s.n;
    let odd = n % 2;
    let mut o = *x;
    for k in (0..(n - odd) / 2).rev() {
        let p = odd + 2 * k;
        let q = p + 1;
        let mut t = if p > 0 {
            (x[p] + s.c[p - 1] * x[p - 1]) + (s.b[p] * u - s.g[k] * x[q])
        } else {
            x[p] + (s.b[p] * u - s.g[k] * x[q])
        };
        t -= s.a[p] * v;
        let w = (x[q] + (s.b[q] * u - s.a[q] * v)) + s.c[p] * t;
        o[p] = t;
        o[q] = w;
    }
    if odd == 1 {
        o[0] = (x[0] + s.b[0] * u) - s.a[0] * v;
    }
    o
}

#[derive(Clone, Copy)]
struct Path {
    x: [f64; MAXN],
    cost: f64,
    hist: u64,
    /// The quantiser error y - v of the newest bit.
    err: f64,
    clipped: bool,
}

/// Added to the cost of a path whose states were clipped (`--cost qerr`), so that a path that
/// left the linear loop wins only when every path did.
const CLIP_PENALTY: f64 = 1e3;

/// The prediction term of the cost for every pattern of the last nine bits (the newest in bit 0):
/// `alpha * (v[n] - sum a[i] v[n-1-i])^2`.
fn pred_table(a: &[f64; 8], alpha: f64) -> [f64; 512] {
    let mut t = [0.0; 512];
    for (h, e) in t.iter_mut().enumerate() {
        let v = |i: usize| if (h >> i) & 1 == 1 { 1.0 } else { -1.0 };
        let mut p = v(0);
        for (i, c) in a.iter().enumerate() {
            p -= c * v(i + 1);
        }
        *e = alpha * p * p;
    }
    t
}

/// The soft input bound of `modulator.rs` for finite input: hold 0.8 of the limit for 1 ms at
/// DSD64, then release with a time constant of 10 ms.
struct Soft {
    gain: f64,
    left: u32,
}

impl Soft {
    fn next(&mut self, u: f64, lim: f64, limited: &mut u64) -> f64 {
        let (hold, m) = (0.8 * lim, u.abs());
        if self.gain == 1.0 && m <= lim {
            return u;
        }
        if m > lim {
            self.gain = self.gain.min(hold / m);
            self.left = 2822;
            *limited += 1;
            return u * self.gain;
        }
        if self.left > 0 {
            self.left -= 1;
            if m * self.gain > hold {
                self.gain = hold / m;
                *limited += 1;
            }
            return u * self.gain;
        }
        self.gain = 1.0 - (1.0 - self.gain) * (1.0 - 1.0 / 28224.0);
        if self.gain >= 1.0 - 1e-9 {
            self.gain = 1.0;
        }
        u * self.gain
    }
}

/// What the loops report.
#[derive(Default)]
struct Stats {
    clipped: u64,
    resets: u64,
    xmax: [f64; MAXN],
}

/// `--cost qerr --surv pattern` for fixed order N and K survivors, for the speed figures: survivor
/// `s` ends in the bits of `s`, so there is no list and no sorting, and K states are updated per
/// sample instead of 2K. As long as no state clips the bits are those of the general loop.
#[allow(clippy::too_many_arguments)]
fn pattern_loop<const N: usize, const K: usize>(
    coef: &Coef,
    delay: u32,
    clip: f64,
    reset_run: u32,
    pred: &[f64; 512],
    mu: f64,
    input: &mut dyn FnMut() -> Option<f64>,
    emit: &mut dyn FnMut(bool),
) -> Stats {
    const DEAD: f64 = 1e30;
    let mut st = Stats::default();
    let (mut x, mut nx) = ([[0.0f64; MAXN]; K], [[0.0f64; MAXN]; K]);
    let (mut hist, mut cost, mut err) = ([0u64; K], [DEAD; K], [0.0f64; K]);
    cost[0] = 0.0;
    let (mut t, mut run, mut best) = (0u64, 0u32, 0usize);
    let c = Coef {
        n: N,
        ..coef.clone()
    };
    while let Some(u) = input() {
        let mut y = [0.0f64; K];
        for q in 0..K {
            y[q] = c.c[N - 1] * x[q][N - 1] + c.b[N] * u;
        }
        let (mut nhist, mut ncost, mut cl) = ([0u64; K], [DEAD; K], [false; K]);
        let mut nerr = [0.0f64; K];
        for s in 0..K {
            let v = if s & 1 == 1 { 1.0 } else { -1.0 };
            let (q0, q1) = (s >> 1, (s >> 1) | (K >> 1));
            let term = |q: usize| pred[((hist[q] << 1) | (s as u64 & 1)) as usize & 511];
            let part = |q: usize| {
                let z = (y[q] - v) + mu * err[q];
                cost[q] + z * z + term(q)
            };
            let (c0, c1) = (part(q0), part(q1));
            let (q, e) = if c1 < c0 { (q1, c1) } else { (q0, c0) };
            nx[s] = step(&c, &x[q], u, v);
            let mut hit = false;
            for z in nx[s].iter_mut().take(N) {
                if z.abs() > clip {
                    *z = clip.copysign(*z);
                    hit = true;
                }
            }
            cl[s] = hit;
            ncost[s] = if hit { e + CLIP_PENALTY } else { e };
            nerr[s] = y[q] - v;
            nhist[s] = (hist[q] << 1) | (s as u64 & 1);
        }
        std::mem::swap(&mut x, &mut nx);
        hist = nhist;
        err = nerr;
        best = 0;
        for s in 1..K {
            if ncost[s] < ncost[best] {
                best = s;
            }
        }
        let low = ncost[best];
        for s in 0..K {
            cost[s] = if ncost[s] < DEAD {
                ncost[s] - low
            } else {
                DEAD
            };
        }
        if t >= u64::from(delay) {
            let bit = (hist[best] >> delay) & 1;
            emit(bit == 1);
            for s in 0..K {
                if (hist[s] >> delay) & 1 != bit {
                    cost[s] = DEAD;
                }
            }
        }
        for i in 0..N {
            st.xmax[i] = st.xmax[i].max(x[best][i].abs());
        }
        if cl[best] {
            st.clipped += 1;
            run += 1;
            if run >= reset_run {
                st.resets += 1;
                run = 0;
                let h = hist[best];
                x = [[0.0; MAXN]; K];
                hist = [h; K];
                err = [0.0; K];
                cost = [DEAD; K];
                cost[0] = 0.0;
            }
        } else {
            run = 0;
        }
        t += 1;
    }
    for j in (0..t.min(u64::from(delay))).rev() {
        emit((hist[best] >> j) & 1 == 1);
    }
    st
}

/// The plain loop for fixed order N, the yardstick of [`pattern_loop`]'s time.
fn plain_loop<const N: usize>(
    coef: &Coef,
    clip: f64,
    input: &mut dyn FnMut() -> Option<f64>,
    emit: &mut dyn FnMut(bool),
) -> Stats {
    let mut st = Stats::default();
    let c = Coef {
        n: N,
        ..coef.clone()
    };
    let mut x = [0.0f64; MAXN];
    while let Some(u) = input() {
        let bit = c.c[N - 1] * x[N - 1] + c.b[N] * u >= 0.0;
        x = step(&c, &x, u, if bit { 1.0 } else { -1.0 });
        let mut hit = false;
        for (z, m) in x.iter_mut().zip(st.xmax.iter_mut()).take(N) {
            *m = m.max(z.abs());
            if z.abs() > clip {
                *z = clip.copysign(*z);
                hit = true;
            }
        }
        st.clipped += u64::from(hit);
        emit(bit);
    }
    st
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 * (1.0 / 4_503_599_627_370_496.0) - 1.0
    }
}

fn arg<'a>(args: &'a [String], k: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == k)
        .and_then(|i| args.get(i + 1))
        .map(|s| s.as_str())
}

fn num<T: std::str::FromStr>(args: &[String], k: &str, d: T) -> T {
    arg(args, k)
        .map(|v| v.parse().unwrap_or_else(|_| panic!("bad {k}")))
        .unwrap_or(d)
}

fn load(path: &str) -> Coef {
    let txt = std::fs::read_to_string(path).expect("coef file");
    let mut lines = txt.lines();
    let n: usize = lines.next().unwrap().trim().parse().unwrap();
    let mut c = Coef {
        n,
        a: [0.0; MAXN],
        g: [0.0; MAXN / 2],
        b: [0.0; MAXN + 1],
        c: [0.0; MAXN],
    };
    let mut rd = |dst: &mut [f64], cnt: usize| {
        let v: Vec<f64> = lines
            .next()
            .unwrap()
            .split_whitespace()
            .map(|t| t.parse().unwrap())
            .collect();
        assert_eq!(v.len(), cnt);
        dst[..cnt].copy_from_slice(&v);
    };
    rd(&mut c.a, n);
    rd(&mut c.g, n / 2);
    rd(&mut c.b, n + 1);
    rd(&mut c.c, n);
    c
}

/// Next input sample of the built-in generators.
struct Gen {
    kind: String,
    amp: f64,
    fnorm: f64,
    fn2: f64,
    phase: f64,
    ph2: f64,
    held: f64,
    left: i64,
    count: u64,
    rng: Rng,
}

impl Gen {
    fn next(&mut self) -> f64 {
        let tau = std::f64::consts::TAU;
        let u = match self.kind.as_str() {
            "dc" => self.amp,
            "sine" => self.amp * (tau * self.phase).sin(),
            "burst" => {
                self.count += 1;
                if self.count <= 1 << 16 {
                    self.amp * (tau * self.phase).sin()
                } else {
                    0.0
                }
            }
            "square" => {
                if self.phase < 0.5 {
                    self.amp
                } else {
                    -self.amp
                }
            }
            "twotone" => 0.5 * self.amp * ((tau * self.phase).sin() + (tau * self.ph2).sin()),
            "rand" => {
                if self.left <= 0 {
                    self.held = if self.rng.next() < 0.0 {
                        -self.amp
                    } else {
                        self.amp
                    };
                    self.left = self.fnorm as i64;
                }
                self.left -= 1;
                self.held
            }
            "white" => {
                if self.left <= 0 {
                    self.held = self.amp * self.rng.next();
                    self.left = self.fnorm as i64;
                }
                self.left -= 1;
                self.held
            }
            k => panic!("unknown generator {k}"),
        };
        if matches!(self.kind.as_str(), "sine" | "burst" | "square" | "twotone") {
            self.phase += self.fnorm;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            self.ph2 += self.fn2;
            if self.ph2 >= 1.0 {
                self.ph2 -= 1.0;
            }
        }
        u
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let coef = load(arg(&args, "--coef").expect("--coef"));
    let n = coef.n;
    let mode = arg(&args, "--mode").unwrap_or("trellis").to_string();
    let k: usize = num(&args, "--k", 4);
    let delay: u32 = num(&args, "--delay", 8);
    let rho: f64 = num(&args, "--rho", 1.0);
    let clip: f64 = num(&args, "--clip", 1.5);
    let limit: f64 = num(&args, "--limit", 0.51);
    let reset_run: u32 = num(&args, "--reset-run", 64);
    let total: usize = num(&args, "--n", 1 << 20);
    assert!(k >= 1 && k <= MAXK && delay <= 62 && n <= MAXN);
    let qerr = match arg(&args, "--cost").unwrap_or("state") {
        "state" => false,
        "qerr" => true,
        v => panic!("bad --cost {v}"),
    };
    let pattern = match arg(&args, "--surv").unwrap_or("best") {
        "best" => false,
        "pattern" => true,
        v => panic!("bad --surv {v}"),
    };
    let mut soft = match arg(&args, "--bound").unwrap_or("clip") {
        "clip" => None,
        "soft" => Some(Soft { gain: 1.0, left: 0 }),
        v => panic!("bad --bound {v}"),
    };
    assert!(!pattern || k.is_power_of_two());
    let mut w = [1.0f64; MAXN];
    if let Some(s) = arg(&args, "--w") {
        for (i, t) in s.split(',').enumerate() {
            w[i] = t.parse().unwrap();
        }
    }
    let mut pa = [0.0f64; 8];
    if let Some(s) = arg(&args, "--pred") {
        for (i, t) in s.split(',').enumerate() {
            pa[i] = t.parse().unwrap();
        }
    }
    let pred = pred_table(&pa, num(&args, "--alpha", 0.0));
    let mu: f64 = num(&args, "--mu", 0.0);
    let mut gen = Gen {
        kind: arg(&args, "--gen").unwrap_or("dc").to_string(),
        amp: num(&args, "--amp", 0.3),
        fnorm: num(&args, "--fn", 0.0),
        fn2: num(&args, "--fn2", 0.0),
        phase: 0.0,
        ph2: 0.0,
        held: 0.0,
        left: 0,
        count: 0,
        rng: Rng(num(&args, "--seed", 1u64)),
    };
    let want_bits = arg(&args, "--bits");
    let mut bits: Vec<u8> = if want_bits.is_some() {
        Vec::with_capacity(total)
    } else {
        Vec::new()
    };

    // Counters of the output path (the cheapest survivor).
    let (mut limited, mut clipped, mut resets) = (0u64, 0u64, 0u64);
    let mut run = 0u32;
    let mut xmax = [0.0f64; MAXN];
    let t0 = Instant::now();

    let zero = Path {
        x: [0.0; MAXN],
        cost: 0.0,
        hist: 0,
        err: 0.0,
        clipped: false,
    };
    let mut paths = vec![zero; 1];
    let mut cand: Vec<Path> = Vec::with_capacity(2 * MAXK);
    let mut plain_x = [0.0f64; MAXN];
    let mut emitted = 0usize;

    if args.iter().any(|a| a == "--fast") {
        assert!(mode == "plain" || (qerr && pattern));
        let mut left = total;
        let mut input = || {
            left = left.checked_sub(1)?;
            let u = gen.next();
            Some(if let Some(b) = soft.as_mut() {
                b.next(u, limit, &mut limited)
            } else if u.abs() <= limit {
                u
            } else {
                limited += 1;
                limit.copysign(u)
            })
        };
        let keep = want_bits.is_some();
        let mut ones = 0u64;
        let mut emit = |b: bool| {
            ones += u64::from(b);
            if keep {
                bits.push(u8::from(b));
            }
        };
        macro_rules! go {
            ($n:literal) => {
                match (mode.as_str(), k) {
                    ("plain", _) => plain_loop::<$n>(&coef, clip, &mut input, &mut emit),
                    (_, 4) => pattern_loop::<$n, 4>(
                        &coef, delay, clip, reset_run, &pred, mu, &mut input, &mut emit,
                    ),
                    (_, 8) => pattern_loop::<$n, 8>(
                        &coef, delay, clip, reset_run, &pred, mu, &mut input, &mut emit,
                    ),
                    _ => panic!("--fast has K = 4 and 8 only"),
                }
            };
        }
        let st = match n {
            5 => go!(5),
            6 => go!(6),
            7 => go!(7),
            8 => go!(8),
            _ => go!(9),
        };
        let ns = t0.elapsed().as_secs_f64() / total as f64 * 1e9;
        if let Some(p) = want_bits {
            std::fs::File::create(p).unwrap().write_all(&bits).unwrap();
        }
        let xm: Vec<String> = st.xmax[..n].iter().map(|v| format!("{v:e}")).collect();
        println!(
            "{{\"mode\":\"{mode}\",\"k\":{k},\"delay\":{delay},\"n\":{total},\"ones\":{ones},\"limited\":{limited},\"clipped\":{},\"resets\":{},\"ns_per_sample\":{ns:.2},\"xmax\":[{}]}}",
            st.clipped,
            st.resets,
            xm.join(",")
        );
        return;
    }

    for t in 0..total {
        let u0 = gen.next();
        let u = if let Some(b) = soft.as_mut() {
            b.next(u0, limit, &mut limited)
        } else if u0.abs() <= limit {
            u0
        } else {
            limited += 1;
            if u0 > 0.0 {
                limit
            } else {
                -limit
            }
        };
        if mode == "plain" {
            let y = coef.c[n - 1] * plain_x[n - 1] + coef.b[n] * u;
            let bit = y >= 0.0;
            let mut nx = step(&coef, &plain_x, u, if bit { 1.0 } else { -1.0 });
            let mut cl = false;
            for i in 0..n {
                xmax[i] = xmax[i].max(nx[i].abs());
                if nx[i].abs() > clip {
                    nx[i] = clip.copysign(nx[i]);
                    cl = true;
                }
            }
            if cl {
                clipped += 1;
                run += 1;
                if run >= reset_run {
                    nx = [0.0; MAXN];
                    run = 0;
                    resets += 1;
                }
            } else {
                run = 0;
            }
            plain_x = nx;
            if want_bits.is_some() {
                bits.push(bit as u8);
            }
            continue;
        }

        cand.clear();
        for p in paths.iter() {
            let y = coef.c[n - 1] * p.x[n - 1] + coef.b[n] * u;
            for bit in 0..2u64 {
                let v = if bit == 1 { 1.0 } else { -1.0 };
                let mut nx = step(&coef, &p.x, u, v);
                let mut cl = false;
                let mut e = 0.0;
                for i in 0..n {
                    if nx[i].abs() > clip {
                        nx[i] = clip.copysign(nx[i]);
                        cl = true;
                    }
                    e += w[i] * nx[i] * nx[i];
                }
                if qerr {
                    let z = (y - v) + mu * p.err;
                    e = z * z
                        + pred[((p.hist << 1) | bit) as usize & 511]
                        + if cl { CLIP_PENALTY } else { 0.0 };
                }
                cand.push(Path {
                    x: nx,
                    cost: rho * p.cost + e,
                    hist: (p.hist << 1) | bit,
                    err: y - v,
                    clipped: cl,
                });
            }
        }
        if pattern {
            // One survivor per pattern of the last log2(K) bits: the cheapest with that pattern.
            let mask = k as u64 - 1;
            let mut i = 0;
            while i < cand.len() {
                let (h, c) = (cand[i].hist & mask, cand[i].cost);
                let beaten = cand
                    .iter()
                    .enumerate()
                    .any(|(j, q)| q.hist & mask == h && (q.cost < c || (q.cost == c && j < i)));
                if beaten {
                    cand.swap_remove(i);
                } else {
                    i += 1;
                }
            }
        }
        // Keep the K cheapest (insertion selection; K is small).
        let keep = k.min(cand.len());
        for i in 0..keep {
            let mut m = i;
            for j in i + 1..cand.len() {
                if cand[j].cost < cand[m].cost {
                    m = j;
                }
            }
            cand.swap(i, m);
        }
        cand.truncate(keep);
        let best = cand[0];
        // Output: the bit `delay` samples back of the cheapest path; drop survivors that disagree.
        let have = t as u32 >= delay;
        let out_bit = ((best.hist >> delay) & 1) as u8;
        if have {
            cand.retain(|p| ((p.hist >> delay) & 1) as u8 == out_bit);
            if want_bits.is_some() {
                bits.push(out_bit);
            }
            emitted += 1;
        }
        // Statistics on the cheapest path.
        for i in 0..n {
            xmax[i] = xmax[i].max(best.x[i].abs());
        }
        if best.clipped {
            clipped += 1;
            run += 1;
        } else {
            run = 0;
        }
        if run >= reset_run {
            resets += 1;
            run = 0;
            cand.clear();
            cand.push(zero);
        }
        // Normalise the costs so that they do not grow without bound.
        let cmin = cand.iter().fold(f64::INFINITY, |a, p| a.min(p.cost));
        for p in cand.iter_mut() {
            p.cost -= cmin;
        }
        std::mem::swap(&mut paths, &mut cand);
    }
    if mode != "plain" {
        // Flush: the last `delay` bits of the cheapest path.
        let best = paths
            .iter()
            .min_by(|a, b| a.cost.partial_cmp(&b.cost).unwrap())
            .unwrap();
        if emitted < total && want_bits.is_some() {
            let left = total - emitted;
            for j in (0..left as u32).rev() {
                bits.push(((best.hist >> j) & 1) as u8);
            }
        }
    }
    let secs = t0.elapsed().as_secs_f64();
    if let Some(p) = want_bits {
        std::fs::File::create(p).unwrap().write_all(&bits).unwrap();
    }
    let xm: Vec<String> = xmax[..n].iter().map(|v| format!("{v:e}")).collect();
    println!(
        "{{\"mode\":\"{mode}\",\"k\":{k},\"delay\":{delay},\"rho\":{rho},\"n\":{total},\"limited\":{limited},\"clipped\":{clipped},\"resets\":{resets},\"ns_per_sample\":{:.2},\"xmax\":[{}]}}",
        secs / total as f64 * 1e9,
        xm.join(",")
    );
}
