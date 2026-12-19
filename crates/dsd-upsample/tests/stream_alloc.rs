// SPDX-License-Identifier: MIT OR Apache-2.0
//! A warmed-up `push_*_into` does not allocate (one test, so that the counter is the
//! test thread's own).

use dsd_upsample::{InputFormat, Options, Output, Stream};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

thread_local! {
    static COUNT: Cell<u64> = const { Cell::new(0) };
}

// SAFETY: forwards to the system allocator; the counter is a const-initialised thread-local
// `Cell`, which does not allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let _ = COUNT.try_with(|c| c.set(c.get() + 1));
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let _ = COUNT.try_with(|c| c.set(c.get() + 1));
        System.realloc(p, l, n)
    }
}

#[global_allocator]
static A: Counting = Counting;

fn count() -> u64 {
    COUNT.with(|c| c.get())
}

#[test]
fn push_into_does_not_allocate_after_warm_up() {
    for (mult, dither) in [(128, false), (512, false), (512, true), (1024, false)] {
        let mut o = Options::new(Output::Dsd { mult });
        o.dither = dither;
        let mut s = Stream::new(InputFormat::Pcm { rate: 44_100 }, 2, &o).unwrap();
        let block: Vec<f64> = (0..441)
            .map(|i| 0.5 * (f64::from(i) * 0.0891).sin())
            .collect();
        let mut out = (0..2)
            .map(|_| Vec::with_capacity(1 << 20))
            .collect::<Vec<_>>();
        for _ in 0..8 {
            s.push_pcm_into(&[&block, &block], &mut out).unwrap();
            out.iter_mut().for_each(Vec::clear);
        }
        let before = count();
        for _ in 0..4 {
            s.push_pcm_into(&[&block, &block], &mut out).unwrap();
            out.iter_mut().for_each(Vec::clear);
        }
        let n = count() - before;
        assert_eq!(
            n, 0,
            "DSD{mult} dither={dither}: {n} allocations in 4 pushes"
        );
        assert!(s.worst_push_time() >= s.last_push_time());
    }
}
