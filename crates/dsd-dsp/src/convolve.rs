// SPDX-License-Identifier: MIT OR Apache-2.0
//! FIR convolution for a user filter (room correction): a uniform-partitioned
//! overlap-save convolution with a radix-2 FFT in `f64`. No I/O: the caller reads the
//! filter.
//!
//! Nothing in it depends on the platform: the twiddle factors come from a Taylor series
//! evaluated with plain additions and multiplications (not from the platform's `sin` and
//! `cos`), every sum runs in a fixed order, and Rust does not fuse multiplications and
//! additions, so the output bytes are the same on every platform and build profile.

use std::f64::consts::TAU;
use std::sync::Arc;

/// `(cos, sin)` of `2 pi k / n` for `0 <= k < n`, `n` a multiple of 8, from plain `f64`
/// arithmetic only (a Taylor series in the first octant, the other octants by symmetry), so
/// the result is the same on every platform.
fn sin_cos_turn(k: usize, n: usize) -> (f64, f64) {
    fn small(r: usize, n: usize) -> (f64, f64) {
        // angle in [0, pi/4]
        let a = TAU * (r as f64) / (n as f64);
        let a2 = a * a;
        let mut s = a;
        let mut ts = a;
        let mut c = 1.0;
        let mut tc = 1.0;
        for i in 1..=14u32 {
            let i = f64::from(i);
            tc = -tc * a2 / ((2.0 * i - 1.0) * (2.0 * i));
            c += tc;
            ts = -ts * a2 / ((2.0 * i) * (2.0 * i + 1.0));
            s += ts;
        }
        (c, s)
    }
    let q = 4 * k / n;
    let r = k - q * (n / 4);
    let (c, s) = if 8 * r <= n {
        small(r, n)
    } else {
        let (c, s) = small(n / 4 - r, n);
        (s, c)
    };
    match q {
        0 => (c, s),
        1 => (-s, c),
        2 => (-c, -s),
        _ => (s, -c),
    }
}

/// A radix-2 complex FFT of a fixed size (a power of two, at least 8).
struct Fft {
    n: usize,
    rev: Vec<u32>,
    cos: Vec<f64>,
    sin: Vec<f64>,
}

impl Fft {
    fn new(n: usize) -> Fft {
        assert!(n.is_power_of_two() && n >= 8);
        let bits = n.trailing_zeros();
        let rev = (0..n as u32)
            .map(|i| i.reverse_bits() >> (32 - bits))
            .collect();
        let (cos, sin) = (0..n / 2).map(|k| sin_cos_turn(k, n)).unzip();
        Fft { n, rev, cos, sin }
    }

    /// In-place transform; the inverse is scaled by `1/n`.
    fn run(&self, re: &mut [f64], im: &mut [f64], inverse: bool) {
        let n = self.n;
        for (i, &j) in self.rev.iter().enumerate() {
            let j = j as usize;
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            let step = n / len;
            let mut i = 0;
            while i < n {
                for k in 0..half {
                    let wr = self.cos[k * step];
                    let wi = if inverse {
                        self.sin[k * step]
                    } else {
                        -self.sin[k * step]
                    };
                    let a = i + k;
                    let b = a + half;
                    let tr = re[b] * wr - im[b] * wi;
                    let ti = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
                i += len;
            }
            len *= 2;
        }
        if inverse {
            let s = 1.0 / n as f64;
            for v in re.iter_mut() {
                *v *= s;
            }
            for v in im.iter_mut() {
                *v *= s;
            }
        }
    }
}

/// New samples per block of the partitioned convolution.
pub const BLK: usize = 1024;
/// Spectrum bins kept per block (the input is real).
const BINS: usize = BLK + 1;

/// One channel's streaming convolution: the output sample `m` is `sum h[k] x[m - k]`, as
/// whole blocks of [`BLK`] samples (it holds back the last partial block until the next
/// samples arrive; the conversion's idle chunks at the end of the input release it).
#[non_exhaustive]
pub struct Convolver {
    fft: Arc<Fft>,
    h_re: Vec<Vec<f64>>,
    h_im: Vec<Vec<f64>>,
    x_re: Vec<Vec<f64>>,
    x_im: Vec<Vec<f64>>,
    head: usize,
    buf: Vec<f64>,
    fill: usize,
    re: Vec<f64>,
    im: Vec<f64>,
    acc_re: Vec<f64>,
    acc_im: Vec<f64>,
}

/// The transform tables, built once per conversion and shared by the channels.
#[derive(Clone)]
#[non_exhaustive]
pub struct ConvolverPlan {
    fft: Arc<Fft>,
}

impl ConvolverPlan {
    /// The transform tables for blocks of [`BLK`] samples.
    #[must_use]
    pub fn new() -> ConvolverPlan {
        ConvolverPlan {
            fft: Arc::new(Fft::new(2 * BLK)),
        }
    }

    /// The convolver for a response.
    #[must_use]
    pub fn convolver(&self, taps: &[f64]) -> Convolver {
        let n = 2 * BLK;
        let parts = taps.len().div_ceil(BLK).max(1);
        let mut h_re = Vec::with_capacity(parts);
        let mut h_im = Vec::with_capacity(parts);
        let mut re = vec![0.0; n];
        let mut im = vec![0.0; n];
        for p in 0..parts {
            re.iter_mut().for_each(|v| *v = 0.0);
            im.iter_mut().for_each(|v| *v = 0.0);
            let from = p * BLK;
            let to = (from + BLK).min(taps.len());
            re[..to - from].copy_from_slice(&taps[from..to]);
            self.fft.run(&mut re, &mut im, false);
            h_re.push(re[..BINS].to_vec());
            h_im.push(im[..BINS].to_vec());
        }
        Convolver {
            fft: Arc::clone(&self.fft),
            x_re: vec![vec![0.0; BINS]; parts],
            x_im: vec![vec![0.0; BINS]; parts],
            h_re,
            h_im,
            head: 0,
            buf: vec![0.0; n],
            fill: 0,
            re,
            im,
            acc_re: vec![0.0; BINS],
            acc_im: vec![0.0; BINS],
        }
    }
}

impl Convolver {
    /// Appends the output that the samples `x` complete to `out`.
    pub fn process(&mut self, x: &[f64], out: &mut Vec<f64>) {
        let mut x = x;
        while !x.is_empty() {
            let n = (BLK - self.fill).min(x.len());
            let at = BLK + self.fill;
            self.buf[at..at + n].copy_from_slice(&x[..n]);
            self.fill += n;
            x = &x[n..];
            if self.fill == BLK {
                self.block(out);
            }
        }
    }

    fn block(&mut self, out: &mut Vec<f64>) {
        let n = 2 * BLK;
        let parts = self.h_re.len();
        self.re.copy_from_slice(&self.buf);
        self.im.iter_mut().for_each(|v| *v = 0.0);
        self.fft.run(&mut self.re, &mut self.im, false);
        self.x_re[self.head].copy_from_slice(&self.re[..BINS]);
        self.x_im[self.head].copy_from_slice(&self.im[..BINS]);
        self.acc_re.iter_mut().for_each(|v| *v = 0.0);
        self.acc_im.iter_mut().for_each(|v| *v = 0.0);
        for p in 0..parts {
            let slot = (self.head + parts - p) % parts;
            let (xr, xi) = (&self.x_re[slot], &self.x_im[slot]);
            let (hr, hi) = (&self.h_re[p], &self.h_im[p]);
            for k in 0..BINS {
                self.acc_re[k] += xr[k] * hr[k] - xi[k] * hi[k];
                self.acc_im[k] += xr[k] * hi[k] + xi[k] * hr[k];
            }
        }
        self.re[..BINS].copy_from_slice(&self.acc_re);
        self.im[..BINS].copy_from_slice(&self.acc_im);
        for k in 1..BLK {
            self.re[n - k] = self.acc_re[k];
            self.im[n - k] = -self.acc_im[k];
        }
        self.fft.run(&mut self.re, &mut self.im, true);
        out.extend_from_slice(&self.re[BLK..]);
        self.head = (self.head + 1) % parts;
        self.buf.copy_within(BLK.., 0);
        self.fill = 0;
    }
}

impl Default for ConvolverPlan {
    fn default() -> Self {
        Self::new()
    }
}

/// The largest gain of a response in dB: the peak of its magnitude response, sampled on a
/// grid 4 times finer than the response is long (at least 1024 points).
#[must_use]
pub fn peak_gain_db(taps: &[f64]) -> f64 {
    10.0 * peak_power(&[taps]).log10()
}

/// The largest squared magnitude over the responses (the same grid for all).
fn peak_power(responses: &[&[f64]]) -> f64 {
    let len = responses.iter().map(|t| t.len()).max().unwrap_or(0);
    let n = (len * 4).next_power_of_two().max(1024);
    let fft = Fft::new(n);
    let mut peak = 0.0f64;
    for t in responses {
        let mut re = vec![0.0; n];
        let mut im = vec![0.0; n];
        re[..t.len()].copy_from_slice(t);
        fft.run(&mut re, &mut im, false);
        for k in 0..=n / 2 {
            let m = re[k] * re[k] + im[k] * im[k];
            if m > peak {
                peak = m;
            }
        }
    }
    peak
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Output `m` of the plain convolution.
    fn direct(h: &[f64], x: &[f64], m: usize) -> f64 {
        let mut s = 0.0;
        for (k, hk) in h.iter().enumerate().take(m + 1) {
            s += hk * x[m - k];
        }
        s
    }

    fn noise(n: usize, seed: u64) -> Vec<f64> {
        let mut s = seed;
        (0..n)
            .map(|_| {
                s = s
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                ((s >> 11) as f64 / 9_007_199_254_740_992.0) - 0.5
            })
            .collect()
    }

    #[test]
    fn twiddles_are_accurate() {
        let n = 4096;
        for k in (0..n).step_by(37) {
            let (c, s) = sin_cos_turn(k, n);
            let a = TAU * k as f64 / n as f64;
            assert!((c - a.cos()).abs() < 1e-15, "cos {k}");
            assert!((s - a.sin()).abs() < 1e-15, "sin {k}");
        }
        assert_eq!(sin_cos_turn(0, 8), (1.0, 0.0));
        assert_eq!(sin_cos_turn(2, 8), (0.0, 1.0));
    }

    #[test]
    fn fft_round_trip() {
        let f = Fft::new(64);
        let x = noise(64, 1);
        let (mut re, mut im) = (x.clone(), vec![0.0; 64]);
        f.run(&mut re, &mut im, false);
        f.run(&mut re, &mut im, true);
        for (a, b) in re.iter().zip(&x) {
            assert!((a - b).abs() < 1e-14);
        }
    }

    fn check(taps: usize, len: usize, chunk: usize) {
        let h = noise(taps, 7);
        let x = noise(len, 9);
        let mut c = ConvolverPlan::new().convolver(&h);
        let mut y = Vec::new();
        for part in x.chunks(chunk) {
            c.process(part, &mut y);
        }
        assert_eq!(y.len(), len / BLK * BLK);
        // Under Miri only every 61st output is compared: the direct sum is the slow part, not the code under test.
        for (m, v) in y
            .iter()
            .enumerate()
            .step_by(if cfg!(miri) { 61 } else { 1 })
        {
            assert!((v - direct(&h, &x, m)).abs() < 1e-12, "taps {taps} at {m}");
        }
    }

    #[test]
    fn convolution_matches_the_direct_sum() {
        if cfg!(miri) {
            // The same cases, short: one tap, one partition, two partitions fed sample by sample.
            check(1, BLK + 100, 1000);
            check(BLK, 2 * BLK, 333);
            check(BLK + 5, 2 * BLK, 1);
            return;
        }
        check(1, 5000, 1000);
        check(700, 6000, 333);
        check(BLK, 6000, 4096);
        check(3 * BLK + 5, 9000, 1);
    }

    #[test]
    fn chunking_does_not_change_the_bits() {
        let (taps, len) = if cfg!(miri) {
            (BLK + 5, 2 * BLK + 10)
        } else {
            (2500, 10_000)
        };
        let h = noise(taps, 3);
        let x = noise(len, 4);
        let run = |chunk: usize| {
            let mut c = ConvolverPlan::new().convolver(&h);
            let mut y = Vec::new();
            for part in x.chunks(chunk) {
                c.process(part, &mut y);
            }
            y.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        };
        assert_eq!(run(len), run(77));
        if !cfg!(miri) {
            assert_eq!(run(1024), run(5000));
        }
    }

    #[test]
    fn peak_gain() {
        assert!((peak_gain_db(&[0.0, 2.0, 0.0]) - 6.0206).abs() < 1e-3);
    }
}
