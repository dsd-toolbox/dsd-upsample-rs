// SPDX-License-Identifier: MIT OR Apache-2.0
//! Filter presets: the choice of the filter that shapes the audio band.
//!
//! Every preset is a fixed table designed offline (`tools/gen_filters.py`), so the output
//! bytes are the same on every platform. [`FilterPreset::Linear`], the default, is the
//! filter set this crate always used.

use crate::error::{Error, Result};
use crate::filters::{DecimTable, InterpTable};
use crate::{preset_tables as p, tables as t};
use std::fmt;
use std::str::FromStr;

/// The filter of the audio band, one fixed design per name.
///
/// A preset acts where the signal first meets a filter that is not far above the audio
/// band: for PCM input at 44.1, 88.2 or 176.4 kHz the first x2 stage (the input's own
/// reconstruction filter), for DSD input the decimator to 352.8 kHz. PCM input at 352.8 kHz
/// has no such stage, so the presets change nothing for it. The 48 kHz family's 147/160
/// resampler stays linear phase, so for those inputs the presets act on the x2 stage after
/// it. The half-band stages above stay the default's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FilterPreset {
    /// Linear phase: the filters this crate always used. The default.
    #[default]
    Linear,
    /// The default's magnitude response with minimum phase: no pre-ringing, the delay
    /// grows towards the top of the band.
    Minimum,
    /// Linear phase with a gentle edge (flat to 0.4 x the source rate, 17.6 kHz at
    /// 44.1 kHz): it removes the ringing of the source's own steep filter and gives up
    /// the top of the band. For DSD input: flat to 20 kHz, stop from 70 kHz.
    Apodizing,
    /// Linear phase with a very steep edge: a transition band about eight times narrower
    /// than the default's (21.8 to 22.05 kHz at 44.1 kHz), about eight times the taps.
    Long,
}

impl FilterPreset {
    /// Every preset, the default first.
    pub const ALL: [FilterPreset; 4] = [
        FilterPreset::Linear,
        FilterPreset::Minimum,
        FilterPreset::Apodizing,
        FilterPreset::Long,
    ];

    /// The preset's fixed name: `linear`, `minimum`, `apodizing` or `long`.
    pub fn name(self) -> &'static str {
        match self {
            FilterPreset::Linear => "linear",
            FilterPreset::Minimum => "minimum",
            FilterPreset::Apodizing => "apodizing",
            FilterPreset::Long => "long",
        }
    }

    /// The preset with this name (ASCII case ignored), or `None`.
    pub fn from_name(name: &str) -> Option<FilterPreset> {
        FilterPreset::ALL
            .into_iter()
            .find(|f| f.name().eq_ignore_ascii_case(name))
    }

    /// The x2 stage that takes a PCM input at `out_rate / 2` to `out_rate` (88.2, 176.4 or
    /// 352.8 kHz).
    #[doc(hidden)]
    pub fn steep(self, out_rate: u32) -> &'static InterpTable {
        match (self, out_rate) {
            (FilterPreset::Linear, 88_200) => &t::STEEP_44100,
            (FilterPreset::Linear, 176_400) => &t::STEEP_88200,
            (FilterPreset::Linear, _) => &t::STEEP_176400,
            (FilterPreset::Minimum, 88_200) => &p::STEEP_MIN_44100,
            (FilterPreset::Minimum, 176_400) => &p::STEEP_MIN_88200,
            (FilterPreset::Minimum, _) => &p::STEEP_MIN_176400,
            (FilterPreset::Apodizing, 88_200) => &p::STEEP_APO_44100,
            (FilterPreset::Apodizing, 176_400) => &p::STEEP_APO_88200,
            (FilterPreset::Apodizing, _) => &p::STEEP_APO_176400,
            (FilterPreset::Long, 88_200) => &p::STEEP_LONG_44100,
            (FilterPreset::Long, 176_400) => &p::STEEP_LONG_88200,
            (FilterPreset::Long, _) => &p::STEEP_LONG_176400,
        }
    }

    /// The decimator from DSD64, DSD128 or DSD256 (`mult` 64, 128 or 256) to 352.8 kHz.
    #[doc(hidden)]
    pub fn decimator(self, mult: u32) -> &'static DecimTable {
        match (self, mult) {
            (FilterPreset::Linear, 64) => &t::DECIM_DSD64,
            (FilterPreset::Linear, 128) => &t::DECIM_DSD128,
            (FilterPreset::Linear, _) => &t::DECIM_DSD256,
            (FilterPreset::Minimum, 64) => &p::DECIM_MIN_DSD64,
            (FilterPreset::Minimum, 128) => &p::DECIM_MIN_DSD128,
            (FilterPreset::Minimum, _) => &p::DECIM_MIN_DSD256,
            (FilterPreset::Apodizing, 64) => &p::DECIM_APO_DSD64,
            (FilterPreset::Apodizing, 128) => &p::DECIM_APO_DSD128,
            (FilterPreset::Apodizing, _) => &p::DECIM_APO_DSD256,
            (FilterPreset::Long, 64) => &p::DECIM_LONG_DSD64,
            (FilterPreset::Long, 128) => &p::DECIM_LONG_DSD128,
            (FilterPreset::Long, _) => &p::DECIM_LONG_DSD256,
        }
    }
}

impl fmt::Display for FilterPreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for FilterPreset {
    type Err = Error;

    fn from_str(s: &str) -> Result<FilterPreset> {
        FilterPreset::from_name(s).ok_or_else(|| {
            Error::InvalidArgument(format!("filter {s}: linear, minimum, apodizing or long"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for f in FilterPreset::ALL {
            assert_eq!(FilterPreset::from_name(f.name()), Some(f));
            assert_eq!(f.name().parse::<FilterPreset>().unwrap(), f);
        }
        assert_eq!(FilterPreset::default(), FilterPreset::Linear);
        assert!("sharp".parse::<FilterPreset>().is_err());
    }

    #[test]
    fn tables_match_their_rates() {
        for f in FilterPreset::ALL {
            for r in [88_200, 176_400, 352_800] {
                assert_eq!(f.steep(r).out_rate, r);
            }
            for m in [64u32, 128, 256] {
                let d = f.decimator(m);
                assert_eq!(d.in_rate, 44_100 * m);
                assert_eq!(d.center % 8, 0);
                assert_eq!(d.taps.len() % 8, 0);
            }
        }
    }

    /// A 1 kHz tone through each x2 stage comes out where the table's `delay` says, at
    /// unity gain: exact for the linear-phase tables, within the rounding of the delay to
    /// a whole sample (0.5 sample at the stage rate, 0.036 rad at 1 kHz and 88.2 kHz) for
    /// minimum phase. One test per preset, so that each is a small unit under Miri.
    fn steep_delay_and_gain(f: FilterPreset, tol: f64) {
        use crate::filters::Interpolator;
        let t = f.steep(88_200);
        // Under Miri only the first 48 outputs after the filter's window is full, and just the
        // input they need.
        let (n, from, to) = if cfg!(miri) {
            let span = t.phases.iter().map(|p| p.offset + p.taps.len()).max();
            let from = 2 * span.unwrap() - t.delay;
            (span.unwrap() + 24, from, from + 48)
        } else {
            (6000usize, 4000, 8000)
        };
        let x: Vec<f64> = (0..n)
            .map(|i| (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / 44_100.0).sin())
            .collect();
        let mut it = Interpolator::new(t);
        let mut y = Vec::new();
        it.process(&x, &mut y);
        let mut worst = 0.0f64;
        for m in from..to {
            let want = (2.0 * std::f64::consts::PI * 1000.0 * m as f64 / 88_200.0).sin();
            worst = worst.max((y[m + t.delay] - want).abs());
        }
        // 1 kHz is far inside every pass band, the apodizing one included
        assert!(worst < tol, "{f}: worst error {worst}");
    }

    #[test]
    fn steep_delay_and_gain_linear() {
        steep_delay_and_gain(FilterPreset::Linear, 1e-5);
    }

    #[test]
    fn steep_delay_and_gain_minimum() {
        steep_delay_and_gain(FilterPreset::Minimum, 0.04);
    }

    #[test]
    fn steep_delay_and_gain_apodizing() {
        steep_delay_and_gain(FilterPreset::Apodizing, 1e-5);
    }

    #[test]
    fn steep_delay_and_gain_long() {
        if cfg!(miri) {
            // A full window of this filter takes too long under Miri: the start of its impulse
            // response instead, which must be the first taps of the two phases.
            let t = FilterPreset::Long.steep(88_200);
            let mut x = [0.0; 12];
            x[0] = 1.0;
            let mut y = Vec::new();
            crate::filters::Interpolator::new(t).process(&x, &mut y);
            assert_eq!(y.len(), 2 * x.len());
            for (m, v) in y.iter().enumerate() {
                let p = &t.phases[m % 2];
                let want = (m / 2)
                    .checked_sub(p.offset)
                    .map_or(0.0, |j| f64::from_bits(p.taps[j]));
                assert_eq!(*v, want, "output {m}");
            }
            return;
        }
        steep_delay_and_gain(FilterPreset::Long, 1e-5);
    }

    /// The decimators of a preset pass DC at unity once their window is full. One test per
    /// preset, so that each is a small unit under Miri; there each runs at DSD64 only (the
    /// default at DSD128 too), because building the lookup tables is slow, and its input ends
    /// one output after the window is full.
    fn decimators_pass_dc(f: FilterPreset) {
        use crate::filters::Decimator;
        let rates: &[u32] = match (cfg!(miri), f) {
            (false, _) => &[64, 128, 256],
            (true, FilterPreset::Linear) => &[64, 128],
            (true, _) => &[64],
        };
        for &m in rates {
            let t = f.decimator(m);
            let len = if cfg!(miri) {
                t.taps.len() / 8 + t.ratio / 8
            } else {
                30_000 * (m as usize / 64)
            };
            let mut d = Decimator::new(t);
            let mut out = Vec::new();
            d.push(&vec![0xFFu8; len], &mut out);
            let last = *out.last().unwrap();
            assert!((last - 1.0).abs() < 1e-9, "{f} DSD{m}: {last}");
        }
    }

    #[test]
    fn decimators_pass_dc_linear() {
        decimators_pass_dc(FilterPreset::Linear);
    }

    #[test]
    fn decimators_pass_dc_minimum() {
        decimators_pass_dc(FilterPreset::Minimum);
    }

    #[test]
    fn decimators_pass_dc_apodizing() {
        decimators_pass_dc(FilterPreset::Apodizing);
    }

    #[test]
    fn decimators_pass_dc_long() {
        decimators_pass_dc(FilterPreset::Long);
    }
}
