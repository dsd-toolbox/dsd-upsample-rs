// SPDX-License-Identifier: MIT OR Apache-2.0
//! Peak live heap against track length (issue 242): memory must not grow with the length of
//! the signal. Each case converts the same kind of signal twice, once short and once ten
//! times as long (eight times at DSD1024), through the pipelined path, and the peak live heap
//! of the long one must stay within 10 % (plus 1 MiB) of the short one's. The peak is read
//! from a counting global allocator, as in `heap_flat`; with threads it depends a little on
//! timing, so each conversion runs three times and the larger peak counts; the serial path (no threads) has an exact peak and gets the tight 10 % rule. When the
//! threaded rule is missed, the short conversion is repeated until it has seen as much signal as the
//! long one (see `short_ref`). A positive control
//! (series that must and must not be caught) checks the rule itself.
//!
//! The table of peaks is printed, and written to the file named by `MEM_LENGTH_TSV`.
//! `MEM_LENGTH_SCALE` multiplies both lengths (default 1; the gate may use more).
//! `MEM_LENGTH_CASES` (comma-separated case names) runs only those cases, so CI can spread them over jobs (tools/test-shard.py);
//! an unknown name is an error, and unset runs every case.
//!
//! DSD2048 is not an output of this release; the design rule (peak depends on the block
//! size and the rate, not the length) is checked up to DSD1024, the highest output.
//!
//! Own `main` (`harness = false`): no test-harness thread allocates while it measures.

use dsd_upsample::dsd2pcm::wav::WavFormat;
use dsd_upsample::testsignal::{self, Sine};
use dsd_upsample::{convert_file, Options, Output};
use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn add(n: usize) {
    let live = LIVE.fetch_add(n, Relaxed) + n;
    PEAK.fetch_max(live, Relaxed);
}

// SAFETY: every call is passed to the system allocator unchanged; only counters are kept.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = System.alloc(l);
        if !p.is_null() {
            add(l.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = System.alloc_zeroed(l);
        if !p.is_null() {
            add(l.size());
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
            LIVE.fetch_sub(l.size(), Relaxed);
            add(new);
        }
        q
    }
}

#[global_allocator]
static A: Counting = Counting;

#[derive(Clone, Copy)]
enum Src {
    Pcm { fs: u32, channels: u16 },
    Dsd { mult: u32 },
}

struct Case {
    name: &'static str,
    src: Src,
    out_mult: u32,
    /// Seconds of the short signal; the long one is `factor` times as long.
    short: f64,
    factor: f64,
}

const CASES: [Case; 7] = [
    Case {
        name: "pcm44k-stereo-to-dsd256",
        src: Src::Pcm {
            fs: 44_100,
            channels: 2,
        },
        out_mult: 256,
        short: 2.0,
        factor: 10.0,
    },
    Case {
        name: "pcm48k-stereo-to-dsd256",
        src: Src::Pcm {
            fs: 48_000,
            channels: 2,
        },
        out_mult: 256,
        short: 2.0,
        factor: 10.0,
    },
    Case {
        name: "pcm192k-stereo-to-dsd256",
        src: Src::Pcm {
            fs: 192_000,
            channels: 2,
        },
        out_mult: 256,
        short: 2.0,
        factor: 10.0,
    },
    Case {
        name: "dsd64-stereo-to-dsd256",
        src: Src::Dsd { mult: 64 },
        out_mult: 256,
        short: 2.0,
        factor: 10.0,
    },
    Case {
        name: "pcm44k-5.1-to-dsd128",
        src: Src::Pcm {
            fs: 44_100,
            channels: 6,
        },
        out_mult: 128,
        short: 2.0,
        factor: 10.0,
    },
    Case {
        name: "pcm44k-stereo-to-dsd512",
        src: Src::Pcm {
            fs: 44_100,
            channels: 2,
        },
        out_mult: 512,
        short: 1.0,
        factor: 10.0,
    },
    Case {
        name: "pcm44k-stereo-to-dsd1024",
        src: Src::Pcm {
            fs: 44_100,
            channels: 2,
        },
        out_mult: 1024,
        short: 1.0,
        factor: 8.0,
    },
];

fn write_input(path: &Path, src: Src, seconds: f64) {
    match src {
        Src::Pcm { fs, channels } => {
            let s = Sine {
                freq: 997,
                level_db: -6.0,
                seconds,
                channels,
            };
            testsignal::write_wav(path, fs, WavFormat::I24, &s).unwrap();
        }
        Src::Dsd { mult } => {
            let s = Sine {
                freq: 997,
                level_db: -6.0,
                seconds,
                channels: 2,
            };
            testsignal::write_dsd(path, mult, &s).unwrap();
        }
    }
}

/// Peak live heap above the level at the start, of one conversion of `input`.
fn peak_of(input: &Path, out: &Path, mult: u32, threads: bool) -> usize {
    let mut o = Options::new(Output::Dsd { mult });
    o.threads = threads;
    let base = LIVE.load(Relaxed);
    PEAK.store(base, Relaxed);
    convert_file(input, out, &o).unwrap();
    let peak = PEAK.load(Relaxed).saturating_sub(base);
    std::fs::remove_file(out).ok();
    peak
}

/// The larger peak of three conversions.
fn peak3(input: &Path, out: &Path, mult: u32, threads: bool) -> usize {
    (0..3)
        .map(|_| peak_of(input, out, mult, threads))
        .max()
        .unwrap()
}

/// The rule without threads (the peak is the same number every time): the long peak is
/// within 10 % and 1 MiB of the short one.
fn bounded(short: usize, long: usize) -> bool {
    long <= short + short / 10 + (1 << 20)
}

/// The rule with threads: how many blocks sit in the bounded queues at once depends on
/// thread timing (a run of the same file measured 90 and 168 MiB at DSD1024), and a short
/// signal may not fill the queues (DSD1024: 89 MiB short, 209 MiB long, no growth), so only
/// growth proportional to length is caught: the long peak must stay under three times the
/// short one (plus 1 MiB). A tenfold (eightfold at DSD1024) length is that much more memory
/// if anything grows with it.
fn bounded_threads(short: usize, long: usize) -> bool {
    long <= 3 * short + (1 << 20)
}

/// The short peak the threaded rule compares with. On a busy machine three short conversions
/// may never fill the bounded queues that the long ones fill (192 kHz to DSD256: 16 MiB short,
/// 52 MiB long, serial peaks equal to the byte). So while the rule is missed, the short
/// conversion runs again, at most `tries` times, and the largest peak counts. This cannot hide
/// growth: the peak of a short signal does not rise with the number of conversions.
fn short_ref(short: usize, long: usize, tries: usize, mut again: impl FnMut() -> usize) -> usize {
    let mut best = short;
    for _ in 0..tries {
        if bounded_threads(best, long) {
            break;
        }
        best = best.max(again());
    }
    best
}

fn mib(n: usize) -> f64 {
    n as f64 / (1 << 20) as f64
}

fn main() {
    // The control first: a series that grows with length must be caught by the rule.
    assert!(
        !bounded(40 << 20, 52 << 20),
        "control: growing series must fail the bound"
    );
    assert!(
        !bounded(10 << 20, 100 << 20),
        "control: tenfold growth must fail the bound"
    );
    assert!(
        !bounded_threads(40 << 20, 320 << 20),
        "control: eightfold growth must fail the threaded bound"
    );
    assert!(
        bounded_threads(89 << 20, 209 << 20),
        "control: queue fill (89 to 209 MiB) must pass the threaded bound"
    );
    assert!(
        bounded(40 << 20, 42 << 20),
        "control: a 5 % wobble must pass the bound"
    );
    let mut runs = 0;
    let late_fill = short_ref(16 << 20, 52 << 20, 27, || {
        runs += 1;
        if runs < 5 {
            16 << 20
        } else {
            50 << 20
        }
    });
    assert!(
        bounded_threads(late_fill, 52 << 20) && runs == 5,
        "control: queues that fill in a later short run must pass, and end the repeats"
    );
    let mut runs = 0;
    let growing = short_ref(16 << 20, 160 << 20, 27, || {
        runs += 1;
        (16 + runs % 3) << 20
    });
    assert!(
        !bounded_threads(growing, 160 << 20) && runs == 27,
        "control: tenfold growth must fail the threaded bound after every repeat"
    );

    let scale: f64 = std::env::var("MEM_LENGTH_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1.0);
    let only: Option<Vec<String>> = std::env::var("MEM_LENGTH_CASES")
        .ok()
        .map(|v| v.split(',').map(str::to_owned).collect());
    if let Some(only) = &only {
        for n in only {
            assert!(
                CASES.iter().any(|c| c.name == n),
                "MEM_LENGTH_CASES names an unknown case: {n}"
            );
        }
    }
    let dir = std::env::temp_dir().join(format!("dsdup-memlen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("out.dsf");
    let mut table = String::from("case\tshort_s\tlong_s\tshort_peak_bytes\tlong_peak_bytes\tshort_serial_bytes\tlong_serial_bytes\n");
    let mut failed = Vec::new();
    for c in &CASES {
        if only
            .as_ref()
            .is_some_and(|o| !o.iter().any(|n| n == c.name))
        {
            continue;
        }
        let started = std::time::Instant::now();
        let ext = match c.src {
            Src::Pcm { .. } => "wav",
            Src::Dsd { .. } => "dsf",
        };
        let path = dir.join(format!("in.{ext}"));
        let (s_short, s_long) = (c.short * scale, c.short * scale * c.factor);
        write_input(&path, c.src, s_short);
        let first_short = peak3(&path, &out, c.out_mult, true);
        // Serial runs only up to DSD256 (above that they take minutes); 0 = not run.
        let serial = c.out_mult <= 256;
        let short_serial = if serial {
            peak3(&path, &out, c.out_mult, false)
        } else {
            0
        };
        write_input(&path, c.src, s_long);
        let long = peak3(&path, &out, c.out_mult, true);
        let long_serial = if serial {
            peak3(&path, &out, c.out_mult, false)
        } else {
            0
        };
        // As much signal as the three long conversions had, counting the three short ones done.
        let tries = 3 * (c.factor as usize - 1);
        let mut repeats = 0;
        let short = short_ref(first_short, long, tries, || {
            if repeats == 0 {
                write_input(&path, c.src, s_short);
            }
            repeats += 1;
            peak_of(&path, &out, c.out_mult, true)
        });
        if repeats > 0 {
            println!(
                "{}: short peak {:.2} MiB in three runs, {:.2} MiB after {repeats} more",
                c.name,
                mib(first_short),
                mib(short)
            );
        }
        std::fs::remove_file(&path).ok();
        let ok = bounded_threads(short, long) && (!serial || bounded(short_serial, long_serial));
        println!(
            "{:<28} {:>6.1} s {:>8.2} MiB {:>8.2} serial   {:>7.1} s {:>8.2} MiB {:>8.2} serial   {}",
            c.name,
            s_short,
            mib(short),
            mib(short_serial),
            s_long,
            mib(long),
            mib(long_serial),
            if ok { "ok" } else { "GROWS" }
        );
        println!("  ({:.1} s)", started.elapsed().as_secs_f64());
        table.push_str(&format!(
            "{}\t{s_short}\t{s_long}\t{short}\t{long}\t{short_serial}\t{long_serial}\n",
            c.name
        ));
        if !ok {
            failed.push(c.name);
        }
    }
    std::fs::remove_dir_all(&dir).ok();
    if let Some(f) = std::env::var_os("MEM_LENGTH_TSV") {
        std::fs::write(f, table).unwrap();
    }
    if !failed.is_empty() {
        eprintln!("peak heap grows with track length: {failed:?}");
        std::process::exit(1);
    }
}
