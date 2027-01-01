// SPDX-License-Identifier: MIT OR Apache-2.0
//! The seam for selectable filters and modulators, and the registry that names them.
//!
//! [`RateFilter`] is a rate-change stage of the chain (the x2 interpolators today);
//! [`BitModulator`] is a one-bit modulator (the CRFB modulator today). Every filter and
//! modulator has an [`Entry`] in [`filters`] or [`modulators`]: a stable name, a one-line
//! description, the source of its design and where its measured figures are recorded. The
//! command line, the C interface and the app list from here, so an entry added here shows
//! in all of them without a change in a front end.
//!
//! An entry is accepted only if it passes [`Entry::check`] (non-empty fields, a stable name
//! spelled in lower-case ASCII, a recorded source and figures); the unit tests apply it to
//! every entry, so an incomplete entry does not build. The stability measurement of each
//! entry is the job of the measurement gate (`tests/registry_gate.rs`, run in CI by `cargo test`);
//! an entry may carry a reasoned [`Entry::gate_exception`], which the gate prints.
//!
//! [`Entry`], [`Kind`], [`RateFilter`] and [`BitModulator`] are not stable yet: see "What is
//! not stable yet" in the [crate documentation](crate).

use crate::modulator::Counters;

/// A rate-change stage: consumes input samples and appends its output samples.
pub trait RateFilter: Send {
    /// Processes `input` and appends the output to `out`. The stage keeps its history, so
    /// the output does not depend on how the input is cut into calls.
    fn process(&mut self, input: &[f64], out: &mut Vec<f64>);
}

/// A one-bit modulator.
pub trait BitModulator: Send {
    /// Modulates `u` and appends one bit per sample (`true` = +1) to `bits`.
    fn process(&mut self, u: &[f64], bits: &mut Vec<bool>);
    /// Overload counts so far.
    fn counters(&self) -> Counters;
    /// Returns the state to its start value (a segment start).
    fn reset(&mut self);
}

/// What kind of entry this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An audio-band filter.
    Filter,
    /// A modulator.
    Modulator,
}

/// One registered filter or modulator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Filter or modulator.
    pub kind: Kind,
    /// The stable name used on the command line and in the C interface.
    pub name: &'static str,
    /// One line, measurement terms only.
    pub description: &'static str,
    /// Where the design comes from: published, expired or freely licensed methods only.
    pub source: &'static str,
    /// Where the measured figures are recorded (a document in this repository).
    pub figures: &'static str,
    /// A reasoned exception to the measurement gate (`tests/registry_gate.rs`), or `None`.
    /// An entry that cannot meet a limit of the gate says here which limit and why; the
    /// gate prints the reason and skips that limit for the entry. Every entry has `None`
    /// today.
    pub gate_exception: Option<&'static str>,
}

impl Entry {
    /// Checks the entry's fields; the error names the first problem.
    pub fn check(&self) -> Result<(), &'static str> {
        let stable = !self.name.is_empty()
            && self
                .name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !stable {
            return Err("name: lower-case ASCII letters, digits and '-' only");
        }
        if self.description.is_empty() || self.description.contains('\n') {
            return Err("description: one non-empty line");
        }
        if self.source.is_empty() {
            return Err("source: not recorded");
        }
        if self.figures.is_empty() {
            return Err("figures: not recorded");
        }
        if let Some(why) = self.gate_exception {
            if why.is_empty() || why.contains('\n') {
                return Err("gate_exception: one non-empty line, or None");
            }
        }
        Ok(())
    }
}

const FILTERS: [Entry; 4] = [
    Entry {
        kind: Kind::Filter,
        name: "linear",
        description: "linear phase; the filter set of every earlier release (default)",
        source: "Kaiser window design from band edges (PROVENANCE.md)",
        figures: "docs/quality.md",
        gate_exception: None,
    },
    Entry {
        kind: Kind::Filter,
        name: "minimum",
        description: "the default's magnitude response with minimum phase",
        source: "Kaiser window design, minimum-phase conversion (PROVENANCE.md)",
        figures: "docs/quality.md",
        gate_exception: None,
    },
    Entry {
        kind: Kind::Filter,
        name: "apodizing",
        description: "linear phase, gentle edge flat to 0.4 x the source rate",
        source: "Kaiser window design from band edges (PROVENANCE.md)",
        figures: "docs/quality.md",
        gate_exception: None,
    },
    Entry {
        kind: Kind::Filter,
        name: "long",
        description: "linear phase, very steep edge, about eight times the taps",
        source: "Kaiser window design from band edges (PROVENANCE.md)",
        figures: "docs/quality.md",
        gate_exception: None,
    },
];

const MODULATORS: [Entry; 7] = [
    Entry {
        kind: Kind::Modulator,
        name: "crfb",
        description: "cascade of resonators with distributed feedback, order 5 to 8 (default)",
        source: "Schreier and Temes, Understanding Delta-Sigma Data Converters, 2005 (PROVENANCE.md)",
        figures: "docs/quality.md",
        gate_exception: None,
    },
    Entry {
        kind: Kind::Modulator,
        name: "second-order",
        description: "two integrators, noise transfer function (1 - z^-1)^2; stable at a higher input level, more in-band noise; the order option does not apply",
        source: "Candy, IEEE Trans. Commun. 33(3), 1985 (PROVENANCE.md)",
        figures: "docs/quality.md",
        gate_exception: None,
    },
    Entry {
        kind: Kind::Modulator,
        name: "crfb-dsd64-h144",
        description: "DSD64 only: CRFB order 7, audio-band zeros 0 to 20 kHz, H_inf 1.44; the order option does not apply; the command's default at DSD64",
        source: "Our own NumPy code (tools/modulator/design.py), after Schreier 1993 and Schreier & Temes 2005 (PROVENANCE.md)",
        figures: "docs/quality.md",
        gate_exception: None,
    },
    Entry {
        kind: Kind::Modulator,
        name: "crfb-dsd128-h144",
        description: "DSD128 only: CRFB order 7, audio-band zeros 0 to 20 kHz, H_inf 1.44; the order option does not apply; the command's default at DSD128, with the soft bound",
        source: "Our own NumPy code (tools/modulator/design.py), after Schreier 1993 and Schreier & Temes 2005 (PROVENANCE.md)",
        figures: "docs/quality.md",
        gate_exception: None,
    },
    Entry {
        kind: Kind::Modulator,
        name: "crfb-dsd64-o8",
        description: "DSD64 only: CRFB order 8, audio-band zeros 0 to 20 kHz, H_inf 1.42; less noise in the audio band than crfb-dsd64-h144, more from 20 to 50 kHz; the order option does not apply; the command uses the soft bound",
        source: "Our own NumPy code (tools/modulator/design.py), after Schreier 1993 and Schreier & Temes 2005 (PROVENANCE.md)",
        figures: "docs/quality.md",
        gate_exception: None,
    },
    Entry {
        kind: Kind::Modulator,
        name: "search4-n9",
        description: "DSD64 and DSD128 only: a search over 4 paths with a CRFB filter of order 9 made for it, H_inf 1.70 and 1.55; less noise up to 100 kHz, slower; the order option does not apply; made for the soft bound",
        source: "Our own NumPy code (tools/modulator/design.py), after Schreier 1993 and Schreier & Temes 2005; the M-algorithm (PROVENANCE.md)",
        figures: "docs/quality.md",
        gate_exception: None,
    },
    Entry {
        kind: Kind::Modulator,
        name: "crfb-dsd256-h140",
        description: "DSD256 only: CRFB order 8, zeros over 0 to 20 kHz and at 90 kHz, H_inf 1.40; the order option does not apply; the command's default at DSD256, with the soft bound",
        source: "Our own NumPy code (tools/modulator/design.py), after Schreier 1993 and Schreier & Temes 2005 (PROVENANCE.md)",
        figures: "docs/quality.md",
        gate_exception: None,
    },
];

/// A selectable modulator: one per entry of [`modulators`], in the same order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ModulatorKind {
    /// Cascade of resonators with distributed feedback (the default).
    #[default]
    Crfb,
    /// Second-order modulator.
    SecondOrder,
    /// DSD64-only CRFB order 7 with audio-band zeros (0 to 20 kHz) and H_inf 1.44.
    CrfbDsd64H144,
    /// DSD128-only CRFB order 7 with audio-band zeros (0 to 20 kHz) and H_inf 1.44.
    CrfbDsd128H144,
    /// DSD64-only CRFB order 8 with audio-band zeros (0 to 20 kHz) and H_inf 1.42.
    CrfbDsd64O8,
    /// Search over 4 paths with a CRFB filter of order 9, for DSD64 (H_inf 1.70) and DSD128 (1.55) only.
    Search4N9,
    /// DSD256-only CRFB order 8 with zeros over 0 to 20 kHz and at 90 kHz, and H_inf 1.40.
    CrfbDsd256H140,
}

impl ModulatorKind {
    /// Every kind, the default first; the same order as [`modulators`].
    pub const ALL: [ModulatorKind; 7] = [
        ModulatorKind::Crfb,
        ModulatorKind::SecondOrder,
        ModulatorKind::CrfbDsd64H144,
        ModulatorKind::CrfbDsd128H144,
        ModulatorKind::CrfbDsd64O8,
        ModulatorKind::Search4N9,
        ModulatorKind::CrfbDsd256H140,
    ];

    /// The registry name.
    pub fn name(self) -> &'static str {
        match self {
            ModulatorKind::Crfb => "crfb",
            ModulatorKind::SecondOrder => "second-order",
            ModulatorKind::CrfbDsd64H144 => "crfb-dsd64-h144",
            ModulatorKind::CrfbDsd128H144 => "crfb-dsd128-h144",
            ModulatorKind::CrfbDsd64O8 => "crfb-dsd64-o8",
            ModulatorKind::Search4N9 => "search4-n9",
            ModulatorKind::CrfbDsd256H140 => "crfb-dsd256-h140",
        }
    }

    /// The output rates of a modulator made for some only, as multiples of 44.1 kHz (64 for
    /// DSD64), the lowest first, or `None` for one that takes every rate.
    pub fn only_rates(self) -> Option<&'static [u32]> {
        match self {
            ModulatorKind::CrfbDsd64H144 | ModulatorKind::CrfbDsd64O8 => Some(&[64]),
            ModulatorKind::CrfbDsd128H144 => Some(&[128]),
            ModulatorKind::Search4N9 => Some(&[64, 128]),
            ModulatorKind::CrfbDsd256H140 => Some(&[256]),
            ModulatorKind::Crfb | ModulatorKind::SecondOrder => None,
        }
    }

    /// The kind with this name (ASCII case ignored), or `None`.
    pub fn from_name(name: &str) -> Option<ModulatorKind> {
        ModulatorKind::ALL
            .into_iter()
            .find(|k| k.name().eq_ignore_ascii_case(name))
    }
}

impl std::fmt::Display for ModulatorKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl std::str::FromStr for ModulatorKind {
    type Err = crate::Error;
    fn from_str(s: &str) -> Result<ModulatorKind, crate::Error> {
        ModulatorKind::from_name(s).ok_or_else(|| {
            crate::Error::InvalidArgument(format!(
                "modulator {s}: {}",
                modulators()
                    .iter()
                    .map(|e| e.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })
    }
}

/// The registered filters, the default first.
pub fn filters() -> &'static [Entry] {
    &FILTERS
}

/// The registered modulators, the default first.
pub fn modulators() -> &'static [Entry] {
    &MODULATORS
}

/// The filter with this name (ASCII case ignored).
pub fn find_filter(name: &str) -> Option<&'static Entry> {
    FILTERS.iter().find(|e| e.name.eq_ignore_ascii_case(name))
}

/// The modulator with this name (ASCII case ignored).
pub fn find_modulator(name: &str) -> Option<&'static Entry> {
    MODULATORS
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_is_complete_and_unique() {
        for list in [filters(), modulators()] {
            for (i, e) in list.iter().enumerate() {
                assert_eq!(e.check(), Ok(()), "{}", e.name);
                assert!(list[..i].iter().all(|o| o.name != e.name), "{}", e.name);
            }
        }
    }

    #[test]
    fn figures_exist_in_the_repository() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        // The published package has no docs folder; there is nothing to check outside the repository.
        if !root.join("crates/dsd-dsp").is_dir() {
            return;
        }
        for e in filters().iter().chain(modulators()) {
            assert!(root.join(e.figures).exists(), "{}: {}", e.name, e.figures);
        }
    }

    #[test]
    fn filters_match_the_presets() {
        let names: Vec<&str> = filters().iter().map(|e| e.name).collect();
        let presets: Vec<&str> = crate::FilterPreset::ALL.iter().map(|f| f.name()).collect();
        assert_eq!(names, presets);
        let kinds: Vec<&str> = modulators().iter().map(|e| e.name).collect();
        let named: Vec<&str> = ModulatorKind::ALL.iter().map(|k| k.name()).collect();
        assert_eq!(kinds, named);
        for k in ModulatorKind::ALL {
            assert_eq!(k.name().parse::<ModulatorKind>().unwrap(), k);
        }
        assert!("none".parse::<ModulatorKind>().is_err());
    }

    /// The second-order modulator is the unscaled loop of the test-signal generator, with
    /// states scaled by powers of two: the same bits.
    #[test]
    fn second_order_matches_the_unscaled_loop() {
        let u: Vec<f64> = (0..20_000)
            .map(|i| 0.45 * (f64::from(i) * 0.013).sin())
            .collect();
        let (mut x1, mut x2) = (0.0f64, 0.0f64);
        let mut want = Vec::new();
        for &s in &u {
            let bit = x2 >= 0.0;
            let v = if bit { 1.0 } else { -1.0 };
            x1 += s - v;
            x2 += x1 - v;
            want.push(bit);
        }
        let mut m = crate::modulator::SecondOrder::new(0.51);
        let mut got = Vec::new();
        BitModulator::process(&mut m, &u, &mut got);
        assert_eq!(got, want);
        assert_eq!(BitModulator::counters(&m), Counters::default());
    }

    /// Registration gate (in-repository part): the second-order modulator never clips a
    /// state or resets on hot, ultrasonic and stepped input at the default input limit, and
    /// reset returns it to its start.
    #[test]
    fn second_order_is_stable_on_hot_and_ultrasonic_input() {
        let n = if cfg!(miri) { 40_000 } else { 400_000 };
        let signals: Vec<Vec<f64>> = vec![
            (0..n)
                .map(|i| 0.51 * (f64::from(i) * 0.0009).sin())
                .collect(),
            (0..n)
                .map(|i| if (i / 32) % 2 == 0 { 0.51 } else { -0.51 })
                .collect(),
            (0..n)
                .map(|i| if (i / 4) % 2 == 0 { 0.51 } else { -0.51 })
                .collect(),
            (0..n)
                .map(|i| if (i / 20_000) % 2 == 0 { 0.51 } else { -0.51 })
                .collect(),
            (0..n).map(|_| 2.0).collect(),
        ];
        for (k, u) in signals.iter().enumerate() {
            let mut m = crate::modulator::SecondOrder::new(0.51);
            let mut bits = Vec::new();
            BitModulator::process(&mut m, u, &mut bits);
            let c = BitModulator::counters(&m);
            if k < 4 {
                assert_eq!((c.clipped, c.resets), (0, 0), "signal {k}: {c:?}");
            }
            assert_eq!(bits.len(), n as usize);
        }
        let mut m = crate::modulator::SecondOrder::new(0.51);
        let u = vec![0.3; 1000];
        let (mut a, mut b) = (Vec::new(), Vec::new());
        BitModulator::process(&mut m, &u, &mut a);
        BitModulator::reset(&mut m);
        BitModulator::process(&mut m, &u, &mut b);
        assert_eq!(a, b);
    }

    #[test]
    fn lookup_ignores_case() {
        assert_eq!(find_filter("LONG").map(|e| e.name), Some("long"));
        assert!(find_filter("sharp").is_none());
        assert_eq!(find_modulator("CRFB").map(|e| e.name), Some("crfb"));
    }

    #[test]
    fn an_incomplete_entry_is_refused() {
        let mut e = FILTERS[0];
        e.name = "Bad Name";
        assert!(e.check().is_err());
        let mut e = FILTERS[0];
        e.figures = "";
        assert!(e.check().is_err());
    }

    #[test]
    fn crfb_through_the_trait_matches_run() {
        let t = crate::tables::modulator(256, 7, true).unwrap();
        let u: Vec<f64> = (0..5000)
            .map(|i| 0.3 * ((i % 97) as f64 / 48.0 - 1.0))
            .collect();
        let mut a = crate::modulator::Modulator::new(t, 0.6);
        let mut direct = Vec::new();
        a.run(&u, &mut |b| direct.push(b));
        let mut b = crate::modulator::Modulator::new(t, 0.6);
        let mut via = Vec::new();
        BitModulator::process(&mut b, &u, &mut via);
        assert_eq!(direct, via);
        assert_eq!(BitModulator::counters(&a), BitModulator::counters(&b));
    }
}
