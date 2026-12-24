// SPDX-License-Identifier: MIT OR Apache-2.0
//! Soak test: many conversions in one process. After every conversion, including
//! cancelled and failed ones, the thread count returns to its baseline (no worker outlives a
//! conversion), the live heap stays where it was and resident memory plateaus. Linux only
//! (reads /proc/self).
//!
//! `SOAK_N` sets the number of conversions (default 64, threads only; the release gate ran
//! 1,200; at least 8, one of each kind). The memory checks run from 1,200 conversions
//! (the controls below need more than 1,024 to come out above the limits):
//! - The live heap (bytes allocated and not freed, counted by a global allocator) may rise by at most
//!   64 KiB from the second quarter's highest value to the last quarter's: 110 bytes per conversion at 1,200.
//! - The mean resident memory of the last quarter may exceed the second quarter's by at most 4 MiB. With glibc it
//!   is read after `malloc_trim(0)`: glibc keeps freed memory in per-thread arenas, and on a host with
//!   transparent huge pages on for every program that looked like growth (v0.4.0-rc1) with a flat live heap.
//!
//! What they are for:
//! - The live heap finds every leak of allocated memory, from 110 bytes per conversion at 1,200, without chance.
//! - Resident memory is there for what the allocator does not see, such as a mapping. It is no measure for a leak on
//!   the heap: with large pages for every program, only 4,300 of 9,600 kB really leaked there showed, because
//!   leaked blocks fill gaps that are resident already. The library has no C code; thread stacks are the one
//!   thing it takes past the allocator, and the thread count covers those.
//!
//! Controls run after it and must fail the same checks: 128 bytes per conversion added to the live heap, 8 KiB
//! added to a flat series of resident memory and 16 KiB to the measured one. Then real leaks: a block on the
//! heap must show in the live heap, and 8 KiB per conversion in mappings must show in resident memory.
#![cfg(target_os = "linux")]

use dsd_upsample::dsd2pcm::dsf::{DsfReader, DsfWriter};
use dsd_upsample::dsd2pcm::wav::{WavFormat, WavReader};
use dsd_upsample::dsd2pcm::PcmRate;
use dsd_upsample::io::{DsdInfo, DsdRead, DsdWrite};
use dsd_upsample::testsignal::{self, Sine};
use dsd_upsample::Input;
use dsd_upsample::{
    convert, convert_file_with, convert_with, is_cancelled, InputFormat, Options, Output, Stream,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

mod common;
use common::Probe;

/// The system allocator, counting the bytes allocated and not yet freed.
struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call is passed to the system allocator unchanged; only a counter is kept.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = System.alloc(l);
        if !p.is_null() {
            LIVE.fetch_add(l.size(), Relaxed);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = System.alloc_zeroed(l);
        if !p.is_null() {
            LIVE.fetch_add(l.size(), Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size(), Relaxed);
        System.dealloc(p, l);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = System.realloc(p, l, new);
        if !q.is_null() {
            LIVE.fetch_add(new, Relaxed);
            LIVE.fetch_sub(l.size(), Relaxed);
        }
        q
    }
}

#[global_allocator]
static A: Counting = Counting;

/// Gives freed memory back to the system, so that the resident memory is what the process holds.
fn trim() {
    #[cfg(target_env = "gnu")]
    {
        extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: glibc's function, callable at any time from any thread.
        unsafe { malloc_trim(0) };
    }
}

/// Takes 8 KiB from the system past the allocator, writes to it and never gives it back.
fn leak_mapping() {
    use std::ffi::c_void;
    extern "C" {
        fn mmap(
            at: *mut c_void,
            len: usize,
            prot: i32,
            flags: i32,
            fd: i32,
            off: isize,
        ) -> *mut c_void;
    }
    // PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS
    // SAFETY: a new private mapping, nobody else's memory; it is checked before the write of its own length.
    unsafe {
        let p = mmap(std::ptr::null_mut(), 8192, 3, 0x22, -1, 0);
        assert!(p as isize != -1, "mmap failed");
        std::ptr::write_bytes(p.cast::<u8>(), 1, 8192);
    }
}

/// What is wrong with the memory after the conversions, if anything: the two checks of the module's text.
fn growth(live: &[usize], rss: &[u64]) -> Option<String> {
    let (n, q) = (rss.len(), rss.len() / 4);
    let high = |v: &[usize]| v.iter().copied().max().unwrap();
    let mean = |v: &[u64]| v.iter().sum::<u64>() / v.len() as u64;
    let (l2, l4) = (high(&live[q..2 * q]), high(&live[n - q..]));
    let (r2, r4) = (mean(&rss[q..2 * q]), mean(&rss[n - q..]));
    eprintln!("soak: live heap, highest of the second quarter {l2} and of the last {l4} bytes; RSS after the trim, mean {r2} and {r4} kB");
    if l4 > l2 + 65_536 {
        return Some(format!("the live heap grew: {l2} to {l4} bytes"));
    }
    (r4 > r2 + 4096)
        .then(|| format!("RSS grew: second-quarter mean {r2} kB, last-quarter mean {r4} kB"))
}

fn threads() -> usize {
    std::fs::read_dir("/proc/self/task").unwrap().count()
}

fn rss_kb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap();
    s.lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap()
}

fn sine(ch: u16, seconds: f64, level_db: f64) -> Sine {
    Sine {
        freq: 997,
        level_db,
        seconds,
        channels: ch,
    }
}

fn dsf_bytes(mult: u32, s: &Sine) -> Vec<u8> {
    let mut w = DsfWriter::new(Cursor::new(Vec::new()), s.channels, 44_100 * mult, None).unwrap();
    testsignal::write_dsd_to(&mut w, mult, s).unwrap();
    w.into_inner().into_inner()
}

fn wav_bytes(fs: u32, s: &Sine) -> Vec<u8> {
    testsignal::write_wav_to(Cursor::new(Vec::new()), fs, WavFormat::I24, s)
        .unwrap()
        .into_inner()
}

/// A sink that fails after `left` writes.
struct FailingSink {
    left: usize,
}

impl DsdWrite for FailingSink {
    fn write_bytes(&mut self, _: &[Vec<u8>]) -> dsd_upsample::dsd2pcm::Result<()> {
        if self.left == 0 {
            return Err(dsd_upsample::dsd2pcm::Error::Io(std::io::Error::other(
                "disk full (test)",
            )));
        }
        self.left -= 1;
        Ok(())
    }
    fn finish(&mut self, _: u64) -> dsd_upsample::dsd2pcm::Result<()> {
        Ok(())
    }
}

/// A source that ends long before its declared length.
struct Short(u32);

impl DsdRead for Short {
    fn info(&self) -> DsdInfo {
        DsdInfo::new(2, 2_822_400, 1 << 30)
    }
    fn read_bytes(
        &mut self,
        max: usize,
        out: &mut [Vec<u8>],
    ) -> dsd_upsample::dsd2pcm::Result<usize> {
        if self.0 == 0 {
            return Ok(0);
        }
        self.0 -= 1;
        let n = max.min(4096);
        for o in out.iter_mut() {
            o.extend(std::iter::repeat_n(0x69, n));
        }
        Ok(n)
    }
}

#[test]
fn soak_threads_return_and_memory_plateaus() {
    let n: usize = std::env::var("SOAK_N")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(64);
    assert!(
        n >= 8,
        "SOAK_N={n}: needs at least 8 conversions (one of each kind)"
    );
    let _guard = tempfile::tempdir().unwrap();
    let dir = _guard.path().to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();
    let dsf64 = dsf_bytes(64, &sine(2, 0.4, -6.0));
    let dsf128 = dsf_bytes(128, &sine(2, 0.2, -6.0));
    // 44.1 kHz-family input and 48 kHz-family input (through the resampler), in turn
    let wavs = [
        wav_bytes(88_200, &sine(2, 0.4, -6.0)),
        wav_bytes(96_000, &sine(2, 0.4, -6.0)),
        wav_bytes(48_000, &sine(2, 0.4, -6.0)),
    ];
    let six = dsf_bytes(64, &sine(6, 0.2, -6.0));
    let dsf_path = dir.join("in.dsf");
    std::fs::write(&dsf_path, &dsf64).unwrap();

    let baseline = threads();
    let (mut rss, mut live) = (Vec::with_capacity(n), Vec::with_capacity(n));
    let mut untrimmed = 0;
    let mut kinds = [0usize; 8];
    let mut settle_ms = 0;
    for i in 0..n {
        let kind = i % 8;
        let mult = [64, 128, 256][i % 3];
        let out_mult = if mult == 64 { 128 } else { mult };
        let mut o = Options::new(Output::Dsd { mult: out_mult });
        // every order the output rate accepts, in turn
        let orders = dsd_upsample::accepted_orders(o.band, out_mult);
        let order = orders[(i / 3) % orders.len()];
        o.order = order;
        o.threads = i % 2 == 0;
        o.dither = i % 5 == 0;
        let dsd =
            |b: &Vec<u8>| Input::Dsd(Box::new(DsfReader::new(Cursor::new(b.clone())).unwrap()));
        let sink = || DsfWriter::new(Cursor::new(Vec::new()), 2, 44_100 * 256, None).unwrap();
        match kind {
            // whole conversions: DSD64, DSD128 and WAV input (88.2, 96 and 48 kHz in turn),
            // 2 and 6 channels
            0 => {
                convert(dsd(&dsf64), &mut sink(), &o).unwrap();
            }
            1 => {
                convert(dsd(&dsf128), &mut sink(), &o).unwrap();
            }
            2 => {
                let mut o = o;
                o.output = Output::Dsd { mult };
                let wav = &wavs[(i / 8) % wavs.len()];
                let r = WavReader::new(Cursor::new(wav.clone())).unwrap();
                convert(Input::Pcm(Box::new(r)), &mut sink(), &o).unwrap();
            }
            3 => {
                let mut w = DsfWriter::new(Cursor::new(Vec::new()), 6, 44_100 * 128, None).unwrap();
                convert(dsd(&six), &mut w, &o).unwrap();
            }
            // cancelled part-way through
            4 => {
                let mut probe = Probe::cancelling(1);
                let flag = probe.flag();
                let r = convert_with(dsd(&dsf64), &mut sink(), &o, &mut probe, &flag);
                assert!(r.as_ref().is_err_and(is_cancelled), "{r:?}");
            }
            // the sink fails part-way through, then a source that ends early
            5 => {
                let r = convert(dsd(&dsf64), &mut FailingSink { left: 1 }, &o);
                assert!(r.is_err());
                let r = convert(Input::Dsd(Box::new(Short(3))), &mut sink(), &o);
                assert!(r.is_err());
            }
            // streaming API, odd push sizes; every fourth one abandoned without finish
            6 => {
                let mut s = Stream::new(InputFormat::Dsd { rate: 2_822_400 }, 2, &o).unwrap();
                let mut r = DsfReader::new(Cursor::new(dsf64.clone())).unwrap();
                let mut chans = vec![Vec::new(); 2];
                while r.read_bytes(1 << 20, &mut chans).unwrap() > 0 {}
                let mut emit = |_: &[Vec<u8>]| Ok(());
                let step = 1 + (i * 7919) % 6000;
                for k in (0..chans[0].len()).step_by(step) {
                    let e = (k + step).min(chans[0].len());
                    s.push_dsd(&[&chans[0][k..e], &chans[1][k..e]], &mut emit)
                        .unwrap();
                }
                if i % 4 != 2 {
                    s.finish(&mut emit).unwrap();
                }
            }
            // file conversion to PCM, cancelled every other time
            _ => {
                let mut po = Options::new(Output::Pcm(PcmRate::Hz176400));
                po.threads = i % 2 == 0;
                let mut probe = Probe::hooked(move |n, _| i % 16 == 7 && n >= 2);
                let flag = probe.flag();
                let r = convert_file_with(&dsf_path, &dir.join("out.wav"), &po, &mut probe, &flag);
                assert!(r.is_ok() || r.as_ref().is_err_and(is_cancelled), "{r:?}");
            }
        }
        kinds[kind] += 1;
        // Workers are joined before a conversion returns, but the kernel can list a joined
        // thread in /proc for a moment while it is reaped: wait up to 2 s for the count to
        // settle. A leaked worker never leaves.
        let mut t = threads();
        let mut waited = 0;
        while t != baseline && waited < 200 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            waited += 1;
            t = threads();
        }
        settle_ms = settle_ms.max(waited * 10);
        assert_eq!(
            t, baseline,
            "iteration {i} (kind {kind}): {t} threads, baseline {baseline}"
        );
        live.push(LIVE.load(Relaxed));
        untrimmed = untrimmed.max(rss_kb());
        trim();
        rss.push(rss_kb());
    }
    let marks: Vec<String> = (1..=10)
        .map(|k| format!("{}", rss[(k * n / 10).max(1) - 1]))
        .collect();
    eprintln!("soak: RSS kB at each 10 %: {}", marks.join(" "));
    eprintln!(
        "soak: {n} conversions {kinds:?}, threads {baseline} -> {} every time (longest settle {settle_ms} ms), RSS kB first {} max {}, max before the trim {untrimmed}",
        threads(),
        rss[0],
        rss.iter().max().unwrap()
    );
    if n < 1_200 {
        eprintln!("soak: memory checks skipped below 1,200 conversions");
        return;
    }
    let bad = growth(&live, &rss);
    assert!(bad.is_none(), "{}", bad.unwrap());
    // The controls: the same series with a leak on top must fail, each in its own check.
    let leak = |bytes: usize| {
        live.iter()
            .enumerate()
            .map(|(i, l)| l + i * bytes)
            .collect::<Vec<_>>()
    };
    assert!(growth(&leak(128), &rss).is_some_and(|e| e.contains("live heap")));
    // Resident memory: 8 KiB per conversion on a flat series, where chance plays no part, and 16 KiB on the
    // measured one. The two quarters lie 600 conversions apart at 1,200, so 16 KiB adds 9,600 kB: 5,504 above
    // the limit, 2.5 times the largest fall seen (2,173 kB, large pages for every program). 8 KiB adds 4,800,
    // only 704 above it, and was lost in two of three such runs.
    let (flat, still) = (vec![rss[n - 1]; n], vec![live[n - 1]; n]);
    let leaky = |v: &[u64], kb: u64| (0u64..).zip(v).map(|(i, r)| r + kb * i).collect::<Vec<_>>();
    assert!(growth(&still, &flat).is_none());
    for more in [leaky(&flat, 8), leaky(&rss, 16)] {
        assert!(growth(&live, &more).is_some_and(|e| e.contains("RSS")));
    }
    // And real ones, each for the check that has to find it. A block that is never freed: the live heap, exactly.
    let l = LIVE.load(Relaxed);
    std::mem::forget(std::hint::black_box(vec![1u8; 128 * n]));
    // not "equal": the test harness has a thread of its own
    let (low, got) = (l + 128 * n, LIVE.load(Relaxed));
    assert!((low..low + 4096).contains(&got), "{l} to {got} bytes");
    // Mappings taken past the allocator and never given back: the live heap cannot see them, resident memory must
    // show at least half of 8 KiB per conversion.
    let (l, r) = (LIVE.load(Relaxed), rss_kb());
    (0..n).for_each(|_| leak_mapping());
    let (l2, r2) = (LIVE.load(Relaxed), rss_kb());
    eprintln!(
        "soak: {n} mappings of 8 KiB leaked: live heap {l} to {l2} bytes, RSS {r} to {r2} kB"
    );
    assert!(r2 >= r + 4 * n as u64, "RSS {r} to {r2} kB");
}
