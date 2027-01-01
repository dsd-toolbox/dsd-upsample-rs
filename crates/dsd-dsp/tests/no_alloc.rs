// SPDX-License-Identifier: MIT OR Apache-2.0
//! Real-time safety: after setup, a process call of each stage allocates zero times.
//!
//! A counting global allocator counts the allocations of the calling thread while a
//! measurement is on (other test threads do not disturb it). Each stage is built, warmed up
//! with the same call it is then measured with (its history and the caller's output buffer
//! reach their working size), and the next call must not allocate, reallocate or free.
//! A `Vec::push` or `resize` that grows on a process path fails this test.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use dsd_dsp::convolve::ConvolverPlan;
use dsd_dsp::dither::TpdfDither;
use dsd_dsp::filters::{Decimator, Interpolator, Resampler};
use dsd_dsp::modulator::{Modulator, SecondOrder};
use dsd_dsp::registry::{BitModulator, RateFilter};
use dsd_dsp::resample_table::RESAMPLE_147;
use dsd_dsp::search::SearchModulator;
use dsd_dsp::{tables, FilterPreset};

struct Counting;

thread_local! {
    static EVENTS: Cell<usize> = const { Cell::new(0) };
    static ON: Cell<bool> = const { Cell::new(false) };
}

fn note() {
    // `try_with`: the flag may be gone while a thread exits.
    if ON.try_with(Cell::get).unwrap_or(false) {
        let _ = EVENTS.try_with(|e| e.set(e.get() + 1));
    }
}

// SAFETY: forwards every call to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        note();
        System.alloc(l)
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        note();
        System.alloc_zeroed(l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        note();
        System.realloc(p, l, n)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l);
    }
}

#[global_allocator]
static A: Counting = Counting;

/// Allocator events (alloc, zeroed alloc, realloc) of `f` on this thread.
fn events(f: impl FnOnce()) -> usize {
    EVENTS.with(|e| e.set(0));
    ON.with(|o| o.set(true));
    f();
    ON.with(|o| o.set(false));
    EVENTS.with(Cell::get)
}

/// Checks that the counter itself works, so a zero below means something.
#[test]
fn counter_sees_a_push() {
    let mut v: Vec<f64> = Vec::new();
    assert!(events(|| v.push(1.0)) > 0);
}

fn signal(n: usize) -> Vec<f64> {
    (0..n).map(|i| 0.3 * (i as f64 * 0.05).sin()).collect()
}

/// Warms `step` up twice, then measures a third call.
fn check(name: &str, mut step: impl FnMut()) {
    step();
    step();
    let n = events(&mut step);
    assert_eq!(n, 0, "{name}: a process call allocated {n} time(s)");
}

#[test]
fn interpolator_does_not_allocate() {
    let t = FilterPreset::Linear.steep(88_200);
    let mut s = Interpolator::new(t);
    let x = signal(4096);
    let mut out = Vec::with_capacity(4 * x.len());
    check("interpolator", || {
        out.clear();
        RateFilter::process(&mut s, &x, &mut out);
    });
}

#[test]
fn decimator_does_not_allocate() {
    let mut s = Decimator::new(FilterPreset::Linear.decimator(64));
    let x: Vec<u8> = (0..8192u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 24) as u8)
        .collect();
    let mut out = Vec::with_capacity(x.len());
    check("decimator", || {
        out.clear();
        s.push(&x, &mut out);
    });
}

#[test]
fn resampler_does_not_allocate() {
    let mut s = Resampler::new(&RESAMPLE_147, 160);
    let x = signal(4096);
    let mut out = Vec::with_capacity(x.len());
    check("resampler", || {
        out.clear();
        s.process(&x, &mut out);
    });
}

#[test]
fn convolver_does_not_allocate() {
    let plan = ConvolverPlan::new();
    let taps = signal(3000);
    let mut s = plan.convolver(&taps);
    let x = signal(50_000);
    let mut out = Vec::with_capacity(2 * x.len());
    check("convolver", || {
        out.clear();
        s.process(&x, &mut out);
    });
}

#[test]
fn modulators_do_not_allocate() {
    let t = tables::modulator(64, 5, true).expect("table");
    let mut m = Modulator::new(t, 0.9).for_rate(64);
    let x = signal(4096);
    let mut bits = Vec::with_capacity(x.len());
    check("crfb", || {
        bits.clear();
        BitModulator::process(&mut m, &x, &mut bits);
    });
    let mut m = SecondOrder::new(0.9).for_rate(64);
    check("second-order", || {
        bits.clear();
        BitModulator::process(&mut m, &x, &mut bits);
    });
    let mut m = Modulator::new(t, 0.51)
        .for_rate(64)
        .with_bound(dsd_dsp::modulator::InputBound::default_hard(64, 0.51));
    check("crfb-hard", || {
        bits.clear();
        BitModulator::process(&mut m, &x, &mut bits);
    });
    let mut m = Modulator::new(t, 0.51)
        .for_rate(64)
        .with_bound(dsd_dsp::modulator::InputBound::default_soft(64, 0.51));
    check("crfb-soft", || {
        bits.clear();
        BitModulator::process(&mut m, &x, &mut bits);
    });
    let mut m = SearchModulator::new(&dsd_dsp::search::MOD_DSD64_N9, 0.51)
        .for_rate(64)
        .with_bound(dsd_dsp::modulator::InputBound::default_soft(64, 0.51));
    check("search4", || {
        bits.clear();
        BitModulator::process(&mut m, &x, &mut bits);
    });
}

#[test]
fn dither_does_not_allocate() {
    let mut d = TpdfDither::new(1);
    let mut x = signal(4096);
    check("dither", || d.add_to(&mut x));
}
