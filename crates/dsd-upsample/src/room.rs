// SPDX-License-Identifier: MIT OR Apache-2.0
//! Room correction: a user's filter (an impulse response, as REW, Acourate and rePhase
//! export it) applied to the PCM signal before the modulator.
//!
//! The convolution is this crate's own uniform-partitioned overlap-save with a radix-2 FFT
//! in `f64`. Nothing in it depends on the platform: the twiddle factors come from a Taylor
//! series evaluated with plain additions and multiplications (not from the platform's
//! `sin` and `cos`), every sum runs in a fixed order, and Rust does not fuse multiplications
//! and additions, so the output bytes are the same on every platform and build profile.

use crate::io::{open_input, Input};
use crate::{Error, Result};
use std::f64::consts::TAU;
use std::path::Path;
use std::sync::Arc;

/// The longest filter accepted, in taps (3 s at 44.1 kHz). The conversion's idle chunks at
/// the end of the input must cover the filter's delay.
pub const MAX_TAPS: usize = 131_072;

/// The filter rates this crate can apply: the rates at which a PCM signal exists in the
/// conversion chain (before the modulator's half-band stages). A filter is applied at its
/// own rate, which must be at or above the rate the input has after the 48 kHz family's
/// resampling.
pub const ROOM_RATES: [u32; 4] = [44_100, 88_200, 176_400, 352_800];

/// A room-correction filter: one impulse response per channel (or one for all channels),
/// made for the sample rate [`Room::rate`].
///
/// The filter's delay is removed, so that the output stays in time with the input: the
/// delay of a channel's response is the position of its largest absolute value (the first
/// one if several are equal), and for several channels the smallest of these is removed
/// from all, which keeps the time alignment between the channels that the filters set.
#[derive(Clone, Debug)]
pub struct Room {
    rate: u32,
    taps: Vec<Vec<f64>>,
    delay: usize,
}

impl Room {
    /// A filter from impulse responses, one per channel (equal lengths; a single one is
    /// applied to every channel), made for `rate` Hz (one of [`ROOM_RATES`]).
    ///
    /// Refused: another rate, no channel or more than 6, an empty or longer than
    /// [`MAX_TAPS`] response, unequal lengths, a value that is not finite, and a response
    /// that is all zeros.
    pub fn new(rate: u32, taps: Vec<Vec<f64>>) -> Result<Room> {
        if !ROOM_RATES.contains(&rate) {
            return Err(Error::InvalidArgument(format!(
                "room filter at {rate} Hz: 44100, 88200, 176400 or 352800 Hz are supported"
            )));
        }
        if taps.is_empty() || taps.len() > 6 {
            return Err(Error::InvalidArgument(format!(
                "room filter with {} channels (1 to 6 are supported)",
                taps.len()
            )));
        }
        let len = taps[0].len();
        if len == 0 || len > MAX_TAPS {
            return Err(Error::InvalidArgument(format!(
                "room filter of {len} taps (1 to {MAX_TAPS} are supported)"
            )));
        }
        if taps.iter().any(|t| t.len() != len) {
            return Err(Error::InvalidArgument(
                "room filter channels of different lengths".into(),
            ));
        }
        if taps.iter().flatten().any(|v| !v.is_finite()) {
            return Err(Error::InvalidArgument(
                "room filter with a value that is not finite".into(),
            ));
        }
        let mut delay = usize::MAX;
        for t in &taps {
            let mut best = 0.0f64;
            let mut at = 0usize;
            for (i, v) in t.iter().enumerate() {
                if v.abs() > best {
                    best = v.abs();
                    at = i;
                }
            }
            if best == 0.0 {
                return Err(Error::InvalidArgument(
                    "room filter that is all zeros".into(),
                ));
            }
            delay = delay.min(at);
        }
        Ok(Room { rate, taps, delay })
    }

    /// Reads a filter from one impulse-response file (WAV or FLAC; mono, or one channel per
    /// channel of the music). The file's sample rate is the filter's rate.
    pub fn from_file(path: &Path) -> Result<Room> {
        let (rate, taps) = read_ir(path)?;
        Room::new(rate, taps)
    }

    /// Reads a filter from one mono file per channel, in channel order; all at the same
    /// rate (a shorter response is padded with zeros to the longest).
    pub fn from_files(paths: &[&Path]) -> Result<Room> {
        let mut rate = 0;
        let mut taps: Vec<Vec<f64>> = Vec::new();
        for p in paths {
            let (r, mut t) = read_ir(p)?;
            if t.len() != 1 {
                return Err(Error::InvalidArgument(format!(
                    "{}: one file per channel must be mono, it has {} channels",
                    p.display(),
                    t.len()
                )));
            }
            if rate != 0 && r != rate {
                return Err(Error::InvalidArgument(format!(
                    "room filter files at different rates ({rate} and {r} Hz)"
                )));
            }
            rate = r;
            taps.push(t.remove(0));
        }
        let longest = taps.iter().map(Vec::len).max().unwrap_or(0);
        for t in &mut taps {
            t.resize(longest, 0.0);
        }
        Room::new(rate, taps)
    }

    /// The sample rate the filter is made for, in Hz.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Number of impulse responses: 1 (applied to every channel) or one per channel.
    pub fn channels(&self) -> usize {
        self.taps.len()
    }

    /// Taps per response.
    pub fn len(&self) -> usize {
        self.taps[0].len()
    }

    /// Always `false`: a filter has at least one tap.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// The delay that is removed, in samples at [`Room::rate`].
    pub fn delay(&self) -> usize {
        self.delay
    }

    /// The impulse response of a channel.
    pub fn taps(&self, channel: usize) -> &[f64] {
        &self.taps[channel.min(self.taps.len() - 1)]
    }

    /// The largest gain of any channel's response in dB (the peak of its magnitude
    /// response, sampled on a grid 4 times finer than the response is long). A filter that
    /// adds gain is limited where the music plus this gain exceeds the modulator's input
    /// limit; lower `Options::gain_db` by about this much to avoid it.
    pub fn peak_gain_db(&self) -> f64 {
        let n = (self.len() * 4).next_power_of_two().max(1024);
        let fft = Fft::new(n);
        let mut peak = 0.0f64;
        for t in &self.taps {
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
        10.0 * peak.log10()
    }
}

/// Largest impulse-response file read, in frames: the filter limit, so that a file cannot
/// make the reader allocate more than a filter may hold.
fn read_ir(path: &Path) -> Result<(u32, Vec<Vec<f64>>)> {
    let Input::Pcm(mut rd) = open_input(path)? else {
        return Err(Error::InvalidArgument(format!(
            "{}: a room filter is a PCM impulse response (WAV or FLAC), not DSD",
            path.display()
        )));
    };
    let info = rd.info();
    if info.frames == 0 || info.frames > MAX_TAPS as u64 {
        return Err(Error::InvalidArgument(format!(
            "{}: {} taps (1 to {MAX_TAPS} are supported)",
            path.display(),
            info.frames
        )));
    }
    let mut bufs = vec![Vec::<f64>::new(); usize::from(info.channels)];
    let mut total = 0u64;
    loop {
        let got = rd.read_frames(65_536, &mut bufs)?;
        if got == 0 {
            break;
        }
        total += got as u64;
        if total > MAX_TAPS as u64 {
            return Err(Error::InvalidArgument(format!(
                "{}: more than {MAX_TAPS} taps",
                path.display()
            )));
        }
    }
    Ok((info.sample_rate, bufs))
}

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
const BLK: usize = 1024;
/// Spectrum bins kept per block (the input is real).
const BINS: usize = BLK + 1;

/// One channel's streaming convolution: the output sample `m` is `sum h[k] x[m - k]`, as
/// whole blocks of [`BLK`] samples (it holds back the last partial block until the next
/// samples arrive; the conversion's idle chunks at the end of the input release it).
pub(crate) struct Convolver {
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
pub(crate) struct RoomPlan {
    fft: Arc<Fft>,
}

impl RoomPlan {
    pub(crate) fn new() -> RoomPlan {
        RoomPlan {
            fft: Arc::new(Fft::new(2 * BLK)),
        }
    }

    /// The convolver for a response.
    pub(crate) fn convolver(&self, taps: &[f64]) -> Convolver {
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
    pub(crate) fn process(&mut self, x: &[f64], out: &mut Vec<f64>) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn direct(h: &[f64], x: &[f64]) -> Vec<f64> {
        (0..x.len())
            .map(|m| {
                let mut s = 0.0;
                for (k, hk) in h.iter().enumerate().take(m + 1) {
                    s += hk * x[m - k];
                }
                s
            })
            .collect()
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
        let mut c = RoomPlan::new().convolver(&h);
        let mut y = Vec::new();
        for part in x.chunks(chunk) {
            c.process(part, &mut y);
        }
        assert_eq!(y.len(), len / BLK * BLK);
        let want = direct(&h, &x);
        for (m, v) in y.iter().enumerate() {
            assert!((v - want[m]).abs() < 1e-12, "taps {taps} at {m}");
        }
    }

    #[test]
    fn convolution_matches_the_direct_sum() {
        check(1, 5000, 1000);
        check(700, 6000, 333);
        check(BLK, 6000, 4096);
        check(3 * BLK + 5, 9000, 1);
    }

    #[test]
    fn chunking_does_not_change_the_bits() {
        let h = noise(2500, 3);
        let x = noise(10_000, 4);
        let run = |chunk: usize| {
            let mut c = RoomPlan::new().convolver(&h);
            let mut y = Vec::new();
            for part in x.chunks(chunk) {
                c.process(part, &mut y);
            }
            y.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        };
        assert_eq!(run(10_000), run(77));
        assert_eq!(run(1024), run(5000));
    }

    #[test]
    fn delay_and_validation() {
        let mut h = vec![0.0; 100];
        h[40] = -0.5;
        h[41] = 0.5;
        let r = Room::new(44_100, vec![h.clone()]).unwrap();
        assert_eq!(r.delay(), 40);
        let mut g = vec![0.0; 100];
        g[10] = 1.0;
        let r = Room::new(88_200, vec![h.clone(), g]).unwrap();
        assert_eq!(r.delay(), 10);
        assert!(Room::new(48_000, vec![h.clone()]).is_err());
        assert!(Room::new(44_100, vec![vec![0.0; 10]]).is_err());
        assert!(Room::new(44_100, vec![]).is_err());
        assert!(Room::new(44_100, vec![vec![]]).is_err());
        assert!(Room::new(44_100, vec![vec![f64::NAN, 1.0]]).is_err());
        assert!(Room::new(44_100, vec![vec![1.0; MAX_TAPS + 1]]).is_err());
        assert!(Room::new(44_100, vec![h.clone(), vec![1.0; 3]]).is_err());
    }

    #[test]
    fn peak_gain() {
        let r = Room::new(44_100, vec![vec![0.0, 2.0, 0.0]]).unwrap();
        assert!((r.peak_gain_db() - 6.0206).abs() < 1e-3);
    }
}
