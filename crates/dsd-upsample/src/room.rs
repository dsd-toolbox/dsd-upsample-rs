// SPDX-License-Identifier: MIT OR Apache-2.0
//! Room correction: a user's filter (an impulse response, as REW, Acourate and rePhase
//! export it) applied to the PCM signal before the modulator.
//!
//! The convolution itself (a uniform-partitioned overlap-save with a radix-2 FFT in `f64`)
//! lives in `dsd_dsp::convolve`; this module reads and validates the filter.

use crate::io::{open_input, Input};
use crate::{Error, Result};
use std::path::Path;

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
        self.taps
            .iter()
            .map(|t| dsd_dsp::convolve::peak_gain_db(t))
            .fold(f64::NEG_INFINITY, f64::max)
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

#[cfg(test)]
mod tests {
    use super::*;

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
