// SPDX-License-Identifier: MIT OR Apache-2.0
//! Adapter: runs the ported laminar-hull parts as a [`BitModulator`], one channel in slot 0 of
//! their two-channel loop (slot 1 carries silence), the parts chosen by the environment variable
//! `DSDUP_ABL`, a `;`-separated list of `key=value`:
//!
//! - `l1=ORDER:HINF:UNTIL`, `l2=...`, `l3=...`: IIR layers (Legendre zeros over 0 to 20 kHz,
//!   Butterworth poles), each up to the level UNTIL
//! - `end=X`: level where the last layer has handed over to the bounded filters (default 1.0)
//! - `hull=A/B/C`: amplitudes of the bounded FIR feedback filters; `taps=N` longest delay (256)
//! - `dither=P`: triangular dither of peak P
//! - `pull=0`: never pull the bounded filters in on overload
//! - `env=1`: level from the look-ahead envelope (otherwise level 0 always)
//! - `guard=C`: look-ahead gain riding to ceiling C (otherwise a hard clamp at the input limit)
//!
//! Not for production: the variable is read once, a wrong value panics.

use super::envelope::Envelope;
use super::guard::Guard;
use super::modulator::{Modulator, Packer};
use super::{Hull, Pace, Shaper};
use crate::modulator::Counters;
use crate::registry::BitModulator;

/// The ablation modulator.
pub struct Laminar {
    hull: Hull,
    fading: f64,
    modulator: Modulator,
    envelope: Option<Envelope>,
    guard: Option<Guard>,
    clamp: f64,
    bits: [Packer; 2],
    zeros: Vec<f64>,
    counters: Counters,
    pending: Vec<[f64; 2]>,
    guarded: Vec<[f64; 2]>,
    left: Vec<f64>,
    right: Vec<f64>,
    no_pull: bool,
    /// Bounded-filter pull-backs so far.
    pub pulls: u64,
}

fn parse(spec: &str, key: &str) -> Option<String> {
    spec.split(';')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim().to_string())
}

fn num(s: &str) -> f64 {
    s.parse().expect("DSDUP_ABL: number")
}

impl Laminar {
    /// Builds the modulator for DSD at `44.1 kHz x mult` from `DSDUP_ABL`; `limit` is the
    /// input limit of the engine.
    pub fn new(mult: u32, limit: f64) -> Laminar {
        let spec = std::env::var("DSDUP_ABL").unwrap_or_default();
        let rate = 44_100.0 * f64::from(mult);
        let band = 20_000.0 / rate;
        let dither = parse(&spec, "dither").map_or(0.0, |v| num(&v));
        let taps = parse(&spec, "taps").map_or(256, |v| num(&v) as usize);
        let mut hull = match parse(&spec, "hull") {
            Some(h) => {
                let a: Vec<f64> = h.split('/').map(num).collect();
                Hull::design(band, &a, dither, taps).expect("DSDUP_ABL: hull")
            }
            None => Hull::new(dither, vec![]).expect("DSDUP_ABL: hull"),
        };
        let mut layers = Vec::new();
        for key in ["l1", "l2", "l3"] {
            if let Some(v) = parse(&spec, key) {
                let p: Vec<f64> = v.split(':').map(num).collect();
                let shaper = Shaper::design(p[0] as usize, band, p[1]).expect("DSDUP_ABL: layer");
                layers.push((p[2], shaper));
            }
        }
        if !layers.is_empty() {
            let end = parse(&spec, "end").map_or(1.0, |v| num(&v));
            hull = hull.with_layers(layers, end).expect("DSDUP_ABL: layers");
        }
        let pace_env = Pace { tile: 0.25e-3, rise: 0.25, fall: 0.00125 };
        let pace_guard = Pace { tile: 0.5e-3, rise: 0.2, fall: 0.002 };
        let env_tile = (pace_env.tile * rate).round() as usize;
        let fading = 2.0 * pace_env.tile * rate;
        let envelope = (parse(&spec, "env").as_deref() == Some("1"))
            .then(|| Envelope::new(&pace_env, env_tile));
        let guard = parse(&spec, "guard").map(|c| {
            let tile = (pace_guard.tile * rate).round() as usize;
            Guard::new(num(&c).min(1.0 - 1e-12), false, &[[1.0, 0.0, 0.0, 0.0, 0.0]], &pace_guard, tile)
        });
        let clamp = if guard.is_some() { 1.0 } else { limit };
        let mut modulator = Modulator::new(&hull, fading);
        let no_pull = parse(&spec, "pull").as_deref() == Some("0");
        modulator.no_pull = no_pull;
        Laminar {
            hull,
            fading,
            modulator,
            envelope,
            guard,
            clamp,
            bits: [Packer::default(), Packer::default()],
            zeros: Vec::new(),
            counters: Counters::default(),
            pending: Vec::new(),
            guarded: Vec::new(),
            left: Vec::new(),
            right: Vec::new(),
            no_pull,
            pulls: 0,
        }
    }

    fn drain(&mut self, bits: &mut Vec<bool>) {
        self.pulls = self.modulator.pulls[0];
        for byte in self.bits[0].bytes.drain(..) {
            for i in (0..8).rev() {
                bits.push(byte >> i & 1 == 1);
            }
        }
        self.bits[1].bytes.clear();
    }
}

impl BitModulator for Laminar {
    fn process(&mut self, u: &[f64], bits: &mut Vec<bool>) {
        let mut drive: Vec<f64> = Vec::with_capacity(u.len());
        for &x in u {
            let c = if x.abs() <= self.clamp {
                x
            } else if x.is_nan() {
                0.0
            } else {
                self.counters.limited += 1;
                self.clamp.copysign(x)
            };
            drive.push(c);
        }
        if let Some(guard) = &mut self.guard {
            self.pending.clear();
            self.pending.extend(drive.iter().map(|&v| [v, 0.0]));
            self.guarded.clear();
            guard.process(&self.pending, &mut self.guarded);
            drive.clear();
            drive.extend(self.guarded.iter().map(|f| f[0]));
        }
        if self.zeros.len() < drive.len() {
            self.zeros.resize(drive.len(), 0.0);
        }
        let n = drive.len();
        if let Some(env) = &mut self.envelope {
            let (bits0, modulator, zeros) = (&mut self.bits, &mut self.modulator, &self.zeros[..n]);
            env.process([&drive, zeros], |s, l| modulator.process(s, l, bits0));
        } else {
            let zeros = &self.zeros[..n];
            self.modulator.process([&drive, zeros], [zeros, zeros], &mut self.bits);
        }
        self.drain(bits);
    }

    fn counters(&self) -> Counters {
        self.counters
    }

    fn reset(&mut self) {
        self.modulator.restart();
        self.modulator.no_pull = self.no_pull;
        if let Some(e) = &mut self.envelope {
            e.restart();
        }
        if let Some(g) = &mut self.guard {
            g.restart();
        }
    }
}
