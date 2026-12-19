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
//! entry (hot and ultrasonic input) is the job of the measurement gate in CI.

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
        Ok(())
    }
}

const FILTERS: [Entry; 4] = [
    Entry {
        kind: Kind::Filter,
        name: "linear",
        description: "linear phase; the filter set of every earlier release (default)",
        source: "Kaiser window design from band edges (PROVENANCE.md)",
        figures: "docs/measurements.md",
    },
    Entry {
        kind: Kind::Filter,
        name: "minimum",
        description: "the default's magnitude response with minimum phase",
        source: "Kaiser window design, minimum-phase conversion (PROVENANCE.md)",
        figures: "docs/quality/filter-presets.md",
    },
    Entry {
        kind: Kind::Filter,
        name: "apodizing",
        description: "linear phase, gentle edge flat to 0.4 x the source rate",
        source: "Kaiser window design from band edges (PROVENANCE.md)",
        figures: "docs/quality/filter-presets.md",
    },
    Entry {
        kind: Kind::Filter,
        name: "long",
        description: "linear phase, very steep edge, about eight times the taps",
        source: "Kaiser window design from band edges (PROVENANCE.md)",
        figures: "docs/quality/filter-presets.md",
    },
];

const MODULATORS: [Entry; 1] = [Entry {
    kind: Kind::Modulator,
    name: "crfb",
    description: "cascade of resonators with distributed feedback, order 5 to 8 (default)",
    source: "Schreier and Temes, Understanding Delta-Sigma Data Converters, 2005 (PROVENANCE.md)",
    figures: "docs/measurements-dsd.md",
}];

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
        for e in filters().iter().chain(modulators()) {
            assert!(root.join(e.figures).exists(), "{}: {}", e.name, e.figures);
        }
    }

    #[test]
    fn filters_match_the_presets() {
        let names: Vec<&str> = filters().iter().map(|e| e.name).collect();
        let presets: Vec<&str> = crate::FilterPreset::ALL.iter().map(|f| f.name()).collect();
        assert_eq!(names, presets);
        assert_eq!(modulators()[0].name, "crfb");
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
