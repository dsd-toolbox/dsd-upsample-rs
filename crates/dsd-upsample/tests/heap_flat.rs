// SPDX-License-Identifier: MIT OR Apache-2.0
//! Live heap per conversion, counted exactly: a host that converts many times in one
//! process gets every byte back after each conversion, on every way a conversion can end,
//! and no worker thread outlives it. Linux only (reads /proc/self).
//!
//! The referee is a counting global allocator: the live byte count is updated inside each
//! allocator call, so nothing is sampled and no event can be lost. After one warm-up pass
//! (one conversion of each kind: the one-time allocations), the live count after every
//! conversion, workers joined, must EQUAL the baseline, byte for byte, and the thread count
//! must be back to its baseline. No margin: the smallest leak it detects is 1 byte.
//!
//! Kinds: whole conversions of each input class (DSD256 and DSD64 stereo, 6-channel DSD64,
//! PCM at 88.2 kHz and 48 kHz, DSD to PCM, the serial path); the failure paths (cancelled,
//! the sink failing, a source ending early); hostile files (truncated, a header declaring
//! no samples over real data, a header declaring far more samples than the file holds, and
//! bytes that are no DSF at all).
//!
//! Positive controls run first and must FAIL the same check (rules: a gate never seen to
//! fail proves nothing): 4,096 bytes leaked per conversion; 16 bytes leaked on the
//! sink-error path only; a thread left running past its conversion. If a control passes,
//! the test fails.
//!
//! Peak live heap: with threads the peak of one conversion depends on how many blocks are
//! in the bounded queues at once (thread timing), so it is held under a fixed cap and
//! checked only for a lasting climb. Without threads the peak is the same number every
//! time, so there it must be EQUAL from run to run, byte for byte: the serial-path kind in
//! every round, and each whole-conversion kind run again without threads after the rounds.
//! The peak rules have their own controls (series that must and must not be caught).
//!
//! This test has its own `main` (`harness = false`), so no test-harness thread allocates
//! while it measures. `HEAP_FLAT_N` sets the rounds of the gate run (default 3; each round
//! converts every kind once). `HEAP_FLAT_INPUT` names a DSF file to use for the whole
//! conversions of DSF input instead of the generated DSD256 one. `HEAP_FLAT_TSV` names a
//! file to write the gate run's per-conversion series to.

#[cfg(not(target_os = "linux"))]
fn main() {
    println!("heap_flat: Linux only (reads /proc/self); nothing to do");
}

#[cfg(target_os = "linux")]
fn main() {
    linux::main();
}

#[cfg(target_os = "linux")]
mod linux {
    use dsd_upsample::dsd2pcm::dsf::{DsfReader, DsfWriter};
    use dsd_upsample::dsd2pcm::wav::WavFormat;
    use dsd_upsample::dsd2pcm::PcmRate;
    use dsd_upsample::io::{DsdInfo, DsdRead, DsdWrite};
    use dsd_upsample::testsignal::{self, Sine};
    use dsd_upsample::Input;
    use dsd_upsample::{convert, convert_file, convert_file_with, is_cancelled, Options, Output};
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::io::Cursor;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
    use std::time::{Duration, Instant};

    static LIVE: AtomicUsize = AtomicUsize::new(0);
    static PEAK: AtomicUsize = AtomicUsize::new(0);
    /// Ends the thread of `Fault::StrayThreadOn`: set once the row that must show it is written, so
    /// that the control does not depend on how long the wait for the threads takes on a busy host.
    static STRAY_STOP: AtomicBool = AtomicBool::new(false);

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
                // The caller owns the block across this call, so the two updates cannot be
                // interleaved with another thread's use of the same block.
                LIVE.fetch_sub(l.size(), Relaxed);
                add(new);
            }
            q
        }
    }

    #[global_allocator]
    static A: Counting = Counting;

    fn threads() -> usize {
        std::fs::read_dir("/proc/self/task").unwrap().count()
    }

    /// Waits up to 2 s for the thread count to reach `baseline` (a joined thread can stay
    /// listed in /proc for a moment while the kernel reaps it); returns the ms waited.
    fn settle(baseline: usize) -> usize {
        let mut waited = 0;
        while threads() != baseline && waited < 200 {
            std::thread::sleep(Duration::from_millis(10));
            waited += 1;
        }
        waited * 10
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
            DsdInfo::new(2, 11_289_600, 1 << 32)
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
            let n = max.min(32_768);
            for o in out.iter_mut() {
                o.extend(std::iter::repeat_n(0x69, n));
            }
            Ok(n)
        }
    }

    /// What a conversion must end with.
    #[derive(Clone, Copy, PartialEq)]
    enum End {
        Ok,
        Cancelled,
        Err,
        /// Hostile input: refused or converted, both acceptable; never a panic.
        Either,
    }

    struct Kind {
        name: &'static str,
        end: End,
    }

    const fn k(name: &'static str, end: End) -> Kind {
        Kind { name, end }
    }

    /// Fixed upper bound for the peak live heap of any one conversion. The peak is bounded by
    /// the block queue of `run_pipelined` (convert.rs): per channel at most 64 queued blocks
    /// plus the ones in the two workers' hands, each 1024 samples at 352.8 kHz interpolated
    /// to the output rate (256 KiB of `f64` at DSD256, 128 KiB at DSD128), so about 17 MiB a
    /// channel at DSD256 and 8.4 MiB at DSD128, plus a few MiB of stage buffers. The largest
    /// kind is dsd64-6ch (6 channels to DSD128, about 50 MiB of blocks): 55.6 MiB was the
    /// largest peak of 400 rounds (four runs with `HEAP_FLAT_N=100`); dsd64-stereo (to DSD256)
    /// stays at 38 MiB. A deeper queue, a larger block or a larger kind needs a new cap.
    const PEAK_CAP: usize = 64 << 20;

    const KINDS: [Kind; 14] = [
        k("dsd256-stereo", End::Ok),
        k("dsd64-stereo", End::Ok),
        k("dsd64-6ch", End::Ok),
        k("pcm88k2", End::Ok),
        k("pcm48k-resampled", End::Ok),
        k("dsd-to-pcm", End::Ok),
        k("serial-path", End::Ok),
        k("cancelled", End::Cancelled),
        k("sink-error", End::Err),
        k("short-source", End::Err),
        k("truncated-file", End::Either),
        k("zero-declared", End::Err),
        k("over-declared", End::Either),
        k("not-dsf", End::Err),
    ];

    /// A deliberate fault, for the positive controls.
    #[derive(Clone, Copy, Debug)]
    enum Fault {
        None,
        /// Leak this many bytes after every conversion.
        LeakEvery(usize),
        /// Leak this many bytes after every conversion of this kind.
        LeakOn(&'static str, usize),
        /// Leave a thread running after every conversion of this kind, until its row is written.
        StrayThreadOn(&'static str),
    }

    struct Inputs {
        dir: PathBuf,
        dsd256: PathBuf,
        dsd64: PathBuf,
        six: PathBuf,
        wav88: PathBuf,
        wav48: PathBuf,
        truncated: PathBuf,
        zero_declared: PathBuf,
        over_declared: PathBuf,
        not_dsf: PathBuf,
    }

    fn sine(channels: u16, seconds: f64) -> Sine {
        Sine {
            freq: 997,
            level_db: -6.0,
            seconds,
            channels,
        }
    }

    fn inputs() -> Inputs {
        let dir = std::env::temp_dir().join(format!("dsdup-heapflat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = |n: &str| dir.join(n);
        // DSD256 stereo is the class whose decimator history grows twice.
        let dsd256 = match std::env::var_os("HEAP_FLAT_INPUT") {
            Some(f) => PathBuf::from(f),
            None => {
                testsignal::write_dsd(&p("in256.dsf"), 256, &sine(2, 0.5)).unwrap();
                p("in256.dsf")
            }
        };
        testsignal::write_dsd(&p("in64.dsf"), 64, &sine(2, 0.5)).unwrap();
        testsignal::write_dsd(&p("six.dsf"), 64, &sine(6, 0.25)).unwrap();
        testsignal::write_wav(&p("in88.wav"), 88_200, WavFormat::I24, &sine(2, 0.5)).unwrap();
        testsignal::write_wav(&p("in48.wav"), 48_000, WavFormat::I24, &sine(2, 0.5)).unwrap();
        let good = std::fs::read(p("in64.dsf")).unwrap();
        // Cut in the middle of the data chunk.
        std::fs::write(p("truncated.dsf"), &good[..good.len() * 3 / 5]).unwrap();
        // The fmt chunk's sample count (bytes 64..72 of a DSF file) set to 0 over real data,
        // and to 2^40 over the same data.
        let mut zero = good.clone();
        zero[64..72].copy_from_slice(&0u64.to_le_bytes());
        std::fs::write(p("zero.dsf"), &zero).unwrap();
        let mut over = good.clone();
        over[64..72].copy_from_slice(&(1u64 << 40).to_le_bytes());
        std::fs::write(p("over.dsf"), &over).unwrap();
        let junk: Vec<u8> = (0..65_536u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        std::fs::write(p("junk.dsf"), &junk).unwrap();
        Inputs {
            dsd256,
            dsd64: p("in64.dsf"),
            six: p("six.dsf"),
            wav88: p("in88.wav"),
            wav48: p("in48.wav"),
            truncated: p("truncated.dsf"),
            zero_declared: p("zero.dsf"),
            over_declared: p("over.dsf"),
            not_dsf: p("junk.dsf"),
            dir,
        }
    }

    /// One conversion of `kind`; returns how it ended. `serial` turns the threads off for
    /// the whole conversions of files (the other kinds ignore it).
    fn one(kind: usize, ins: &Inputs, serial: bool) -> End {
        let out_dsf = ins.dir.join("out.dsf");
        let d128 = Options::new(Output::Dsd { mult: 128 });
        assert!(d128.threads, "the pipelined path is the default");
        let opt = |output: Output| {
            let mut o = Options::new(output);
            o.threads = !serial;
            o
        };
        let class = |r: dsd_upsample::Result<dsd_upsample::Report>| match r {
            Ok(_) => End::Ok,
            Err(e) if is_cancelled(&e) => End::Cancelled,
            Err(_) => End::Err,
        };
        let file = |inp: &Path, out: &Path, o: &Options| class(convert_file(inp, out, o));
        match KINDS[kind].name {
            "dsd256-stereo" => file(&ins.dsd256, &out_dsf, &opt(Output::Dsd { mult: 128 })),
            "dsd64-stereo" => file(&ins.dsd64, &out_dsf, &opt(Output::Dsd { mult: 256 })),
            "dsd64-6ch" => file(&ins.six, &out_dsf, &opt(Output::Dsd { mult: 128 })),
            "pcm88k2" => file(&ins.wav88, &out_dsf, &opt(Output::Dsd { mult: 128 })),
            "pcm48k-resampled" => file(&ins.wav48, &out_dsf, &opt(Output::Dsd { mult: 64 })),
            "dsd-to-pcm" => file(
                &ins.dsd64,
                &ins.dir.join("out.wav"),
                &opt(Output::Pcm(PcmRate::Hz176400)),
            ),
            "serial-path" => {
                let mut o = d128;
                o.threads = false;
                file(&ins.dsd64, &out_dsf, &o)
            }
            "cancelled" => {
                // FnProgress allocates its shared counter once, when it is made.
                let calls = std::sync::atomic::AtomicUsize::new(0);
                let cancel = std::sync::atomic::AtomicBool::new(false);
                let mut progress =
                    dsd_upsample::dsd2pcm::progress::FnProgress::new(&cancel, |_, _| {
                        calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1 < 3
                    });
                class(convert_file_with(
                    &ins.dsd256,
                    &out_dsf,
                    &d128,
                    &mut progress,
                    &cancel,
                ))
            }
            "sink-error" => {
                let f = std::fs::File::open(&ins.dsd256).unwrap();
                let r = DsfReader::new(std::io::BufReader::new(f)).unwrap();
                class(convert(
                    Input::Dsd(Box::new(r)),
                    &mut FailingSink { left: 2 },
                    &d128,
                ))
            }
            "short-source" => {
                let mut w = DsfWriter::new(Cursor::new(Vec::new()), 2, 44_100 * 128, None).unwrap();
                class(convert(Input::Dsd(Box::new(Short(5))), &mut w, &d128))
            }
            "truncated-file" => file(&ins.truncated, &out_dsf, &d128),
            "zero-declared" => file(&ins.zero_declared, &out_dsf, &d128),
            "over-declared" => file(&ins.over_declared, &out_dsf, &d128),
            "not-dsf" => file(&ins.not_dsf, &out_dsf, &d128),
            k => unreachable!("{k}"),
        }
    }

    struct Row {
        kind: usize,
        end: End,
        live_ret: isize,
        live: isize,
        peak: usize,
        thr_ret: usize,
        thr: usize,
        settle_ms: usize,
    }

    /// Warm-up (if `warm`), then `rounds` rounds of every kind with `fault` injected. Returns
    /// the rows and the failures of the heap-flat and thread checks (empty: flat).
    fn run(ins: &Inputs, rounds: usize, fault: Fault, warm: bool) -> (Vec<Row>, Vec<String>) {
        let inject = |kind: usize| match fault {
            Fault::None => {}
            Fault::LeakEvery(n) => std::mem::forget(std::hint::black_box(vec![0u8; n])),
            Fault::LeakOn(k, n) => {
                if KINDS[kind].name == k {
                    std::mem::forget(std::hint::black_box(vec![0u8; n]));
                }
            }
            Fault::StrayThreadOn(k) => {
                if KINDS[kind].name == k {
                    STRAY_STOP.store(false, Relaxed);
                    drop(std::thread::spawn(|| {
                        while !STRAY_STOP.load(Relaxed) {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                    }));
                }
            }
        };
        let threads0 = threads();
        let mut failures = Vec::new();
        // Warm-up: the one-time allocations (lazily built tables, this thread's state).
        for (kind, k) in KINDS.iter().enumerate().filter(|_| warm) {
            let end = one(kind, ins, false);
            if k.end != End::Either && end != k.end {
                failures.push(format!("warm-up {}: ended {}", k.name, name(end)));
            }
            settle(threads0);
        }
        let n = rounds * KINDS.len();
        let mut rows: Vec<Row> = Vec::with_capacity(n);
        let base = LIVE.load(Relaxed);
        for i in 0..n {
            let kind = i % KINDS.len();
            PEAK.store(LIVE.load(Relaxed), Relaxed);
            let end = one(kind, ins, false);
            inject(kind);
            let (live_ret, thr_ret) = (LIVE.load(Relaxed), threads());
            let settle_ms = settle(threads0);
            let k = &KINDS[kind];
            if k.end != End::Either && end != k.end {
                failures.push(format!(
                    "conversion {} ({}): ended {}",
                    i + 1,
                    k.name,
                    name(end)
                ));
            }
            rows.push(Row {
                kind,
                end,
                live_ret: live_ret as isize - base as isize,
                live: LIVE.load(Relaxed) as isize - base as isize,
                peak: PEAK.load(Relaxed).saturating_sub(base),
                thr_ret,
                thr: threads(),
                settle_ms,
            });
            STRAY_STOP.store(true, Relaxed);
        }
        for (i, r) in rows.iter().enumerate() {
            if r.live != 0 || r.thr != threads0 {
                failures.push(format!(
                    "conversion {} ({}): live heap {:+} B and {} threads after it, baseline {} threads",
                    i + 1,
                    KINDS[r.kind].name,
                    r.live,
                    r.thr,
                    threads0
                ));
            }
        }
        for (kind, k) in KINDS.iter().enumerate() {
            let p: Vec<usize> = rows
                .iter()
                .filter(|r| r.kind == kind)
                .map(|r| r.peak)
                .collect();
            failures.extend(peak_findings(k.name, &p));
            if k.name == SERIAL_KIND {
                failures.extend(same_peak_findings(k.name, &p));
            }
        }
        (rows, failures)
    }

    /// The kind that runs without threads in every round.
    const SERIAL_KIND: &str = "serial-path";

    /// Rounds in each of the two windows of the climb check, at least.
    const CLIMB_WINDOW: usize = 5;

    /// The peak rules for a kind that runs with threads; `p` is its peak in each round.
    ///
    /// The queues are bounded, so the peak varies with the blocks in flight (thread
    /// timing): on one machine a kind can peak near either of two levels (queues nearly
    /// empty, queues full) from one round to the next, with nothing growing. So the peak
    /// must stay under a fixed cap, and must not climb for good: the smallest peak of the
    /// last window of rounds is compared with the largest of the first window. A window is
    /// a quarter of the rounds and at least `CLIMB_WINDOW` rounds; with fewer than two
    /// windows of rounds there is no climb check. (With 10 rounds the windows were 2 rounds
    /// each at first, and two quiet rounds followed by two busy ones failed the check
    /// without any growth.) A slow climb inside the timing spread cannot be told from
    /// timing here; the equal-peak rule of the runs without threads catches it
    /// (`same_peak_findings`).
    fn peak_findings(kind: &str, p: &[usize]) -> Vec<String> {
        let mut findings = Vec::new();
        let w = CLIMB_WINDOW.max(p.len() / 4);
        if p.len() >= 2 * w {
            let first = p[..w].iter().copied().max().unwrap_or(0);
            let last = p[p.len() - w..].iter().copied().min().unwrap_or(0);
            if last > first + first / 4 + (2 << 20) {
                findings.push(format!(
                    "{kind}: peak live heap climbs: largest of first {w} rounds {first} B, smallest of last {w} rounds {last} B"
                ));
            }
        }
        let all = p.iter().copied().max().unwrap_or(0);
        if all > PEAK_CAP {
            findings.push(format!(
                "{kind}: peak live heap {all} B over the cap of {PEAK_CAP} B"
            ));
        }
        findings
    }

    /// The peak rule for conversions without threads: one thread makes the same
    /// allocations in the same order every time, so the peak must be the same number in
    /// every run. No margin: the smallest growth it detects is 1 byte.
    fn same_peak_findings(kind: &str, p: &[usize]) -> Vec<String> {
        match p.iter().position(|&x| x != p[0]) {
            Some(i) => vec![format!(
                "{kind}: peak live heap without threads differs between runs: {} B in run 1, {} B in run {}",
                p[0],
                p[i],
                i + 1
            )],
            None => Vec::new(),
        }
    }

    /// Runs of each kind in `serial_peaks`.
    const SERIAL_RUNS: usize = 3;

    /// Every whole-conversion kind `SERIAL_RUNS` times without threads: the peak of each
    /// must be the same every time (`same_peak_findings`), and the live heap back at the
    /// baseline. Returns the peak of each kind and the failures.
    fn serial_peaks(ins: &Inputs) -> (Vec<(&'static str, usize)>, Vec<String>) {
        let mut peaks = Vec::new();
        let mut failures = Vec::new();
        for (kind, k) in KINDS.iter().enumerate().filter(|(_, k)| k.end == End::Ok) {
            // One run first: what the first conversion without threads allocates for good.
            one(kind, ins, true);
            let mut p = [0usize; SERIAL_RUNS];
            let base = LIVE.load(Relaxed);
            for x in p.iter_mut() {
                PEAK.store(base, Relaxed);
                let end = one(kind, ins, true);
                *x = PEAK.load(Relaxed).saturating_sub(base);
                let live = LIVE.load(Relaxed) as isize - base as isize;
                if end != End::Ok || live != 0 {
                    failures.push(format!(
                        "{} without threads: ended {}, live heap {live:+} B after it",
                        k.name,
                        name(end)
                    ));
                }
            }
            failures.extend(same_peak_findings(k.name, &p));
            peaks.push((k.name, p[0]));
        }
        (peaks, failures)
    }

    /// Controls of the peak rules on made-up series: what must be caught is, and timing
    /// spread is not. Returns what went wrong (empty: the rules behave).
    fn peak_rule_controls() -> Vec<String> {
        const MB: usize = 1 << 20;
        let (lo, hi) = (10 * MB, 18 * MB);
        let mut wrong = Vec::new();
        let mut expect = |what: &str, findings: Vec<String>, caught: bool| {
            if findings.is_empty() == caught {
                wrong.push(format!(
                    "peak rule control \"{what}\": {}",
                    if caught {
                        "NOT caught"
                    } else {
                        "caught, but nothing grows"
                    }
                ));
            }
        };
        // A step up that stays (10 rounds, and 100 rounds with the step at one half).
        let step = |n: usize| {
            (0..n)
                .map(|i| if i < n / 2 { lo } else { hi })
                .collect::<Vec<_>>()
        };
        expect(
            "lasting step, 10 rounds",
            peak_findings("x", &step(10)),
            true,
        );
        expect(
            "lasting step, 100 rounds",
            peak_findings("x", &step(100)),
            true,
        );
        // A steady climb of 1/4 MiB per round over 100 rounds (it stays under the cap).
        let ramp: Vec<usize> = (0..100).map(|i| lo + i * MB / 4).collect();
        expect("steady climb, 100 rounds", peak_findings("x", &ramp), true);
        // One round over the cap.
        expect(
            "over the cap",
            peak_findings("x", &[lo, PEAK_CAP + 1, lo]),
            true,
        );
        // Timing spread: two quiet rounds first, two busy rounds last, both levels between
        // (the series that failed the 2-round windows), and the two levels in turn.
        let spread = [lo, lo, hi, lo, hi, lo, lo, hi, hi, hi];
        expect(
            "two levels, quiet start and busy end",
            peak_findings("x", &spread),
            false,
        );
        let turn: Vec<usize> = (0..100).map(|i| if i % 2 == 0 { lo } else { hi }).collect();
        expect("two levels in turn", peak_findings("x", &turn), false);
        expect("flat", peak_findings("x", &[lo; 10]), false);
        // Without threads: one byte more in one run is caught; equal runs are not.
        expect(
            "1 B more without threads",
            same_peak_findings("x", &[lo, lo, lo + 1]),
            true,
        );
        expect(
            "equal without threads",
            same_peak_findings("x", &[lo, lo, lo]),
            false,
        );
        wrong
    }

    fn name(e: End) -> &'static str {
        match e {
            End::Ok => "ok",
            End::Cancelled => "cancelled",
            End::Err => "error",
            End::Either => "either",
        }
    }

    fn tsv(rows: &[Row]) -> String {
        let mut s = String::from(
            "n\tkind\tended\tlive_at_return\tlive_settled\tpeak\tthreads_at_return\tthreads_settled\tsettle_ms\n",
        );
        for (i, r) in rows.iter().enumerate() {
            s += &format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                i + 1,
                KINDS[r.kind].name,
                name(r.end),
                r.live_ret,
                r.live,
                r.peak,
                r.thr_ret,
                r.thr,
                r.settle_ms
            );
        }
        s
    }

    pub fn main() {
        let t0 = Instant::now();
        let rounds: usize = std::env::var("HEAP_FLAT_N")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(3);
        assert!(rounds >= 1, "HEAP_FLAT_N must be at least 1");
        let ins = inputs();
        let mut bad = Vec::new();
        let mut checks = 0;

        // Positive controls: each must be caught by the same checks as the gate, where the
        // fault is: every row for the per-conversion leak, exactly 16 B from the first
        // sink-error conversion on (and 0 before it), the thread count after a cancelled one.
        type Expect = fn(&[Row], usize) -> bool;
        let controls: [(&str, Fault, Expect); 3] = [
            (
                "leak 4096 B per conversion",
                Fault::LeakEvery(4096),
                |rows, _| {
                    rows.iter()
                        .enumerate()
                        .all(|(i, r)| r.live == 4096 * (i as isize + 1))
                },
            ),
            (
                "leak 16 B on the sink-error path only",
                Fault::LeakOn("sink-error", 16),
                |rows, _| {
                    let k = KINDS.iter().position(|k| k.name == "sink-error").unwrap();
                    rows.iter()
                        .all(|r| r.live == if r.kind < k { 0 } else { 16 })
                },
            ),
            (
                "thread left running after a cancelled conversion",
                Fault::StrayThreadOn("cancelled"),
                |rows, t0| {
                    let k = KINDS.iter().position(|k| k.name == "cancelled").unwrap();
                    rows.iter().any(|r| r.kind == k && r.thr > t0)
                },
            ),
        ];
        let mut failed = 0;
        for (i, (what, fault, expect)) in controls.into_iter().enumerate() {
            checks += 1;
            let t = threads();
            let (rows, failures) = run(&ins, 1, fault, i == 0);
            let located = expect(&rows, t);
            match (failures.first(), located) {
                (Some(f), true) => println!(
                    "heap_flat: positive control \"{what}\": caught as expected, where injected ({} findings; first: {f})",
                    failures.len()
                ),
                (Some(_), false) => {
                    failed += 1;
                    bad.push(format!("positive control \"{what}\": failed, but not where the fault was injected:\n{}", tsv(&rows)));
                }
                (None, _) => {
                    failed += 1;
                    bad.push(format!("positive control \"{what}\" was NOT caught"));
                }
            }
            // The stray thread was told to end; wait for it before the next run's baseline.
            settle(t);
        }

        // The peak rules, on made-up series.
        checks += 1;
        let wrong = peak_rule_controls();
        if wrong.is_empty() {
            println!("heap_flat: peak rule controls: caught as expected, and timing spread is not");
        } else {
            failed += 1;
            bad.extend(wrong);
        }

        // The gate.
        checks += 1;
        let (rows, mut failures) = run(&ins, rounds, Fault::None, true);
        let (serial, serial_failures) = serial_peaks(&ins);
        failures.extend(serial_failures);
        let table = tsv(&rows);
        eprint!("heap_flat: gate run, {rounds} rounds of {} kinds; bytes relative to the baseline\n{table}", KINDS.len());
        if let Some(p) = std::env::var_os("HEAP_FLAT_TSV") {
            std::fs::write(p, &table).unwrap();
        }
        let max_peak = rows.iter().map(|r| r.peak).max().unwrap_or(0);
        let max_settle = rows.iter().map(|r| r.settle_ms).max().unwrap_or(0);
        for (kind, peak) in &serial {
            eprintln!(
                "heap_flat: {kind} without threads: peak {peak} B in each of {SERIAL_RUNS} runs"
            );
        }
        if failures.is_empty() {
            println!(
                "heap_flat: gate PASS: {} conversions, live heap = baseline after every one ({} of {}), threads back every time (longest settle {max_settle} ms), largest peak {max_peak} B; without threads the peak of each of {} kinds is the same in {SERIAL_RUNS} runs",
                rows.len(),
                rows.iter().filter(|r| r.live == 0).count(),
                rows.len(),
                serial.len()
            );
        } else {
            failed += 1;
            bad.extend(failures.iter().map(|f| format!("gate: {f}")));
        }
        std::fs::remove_dir_all(&ins.dir).unwrap();

        let secs = t0.elapsed().as_secs_f64();
        if bad.is_empty() {
            // The line test counters read (as libtest prints it): the three controls, the peak
            // rule controls and the gate.
            println!("test result: ok. {checks} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in {secs:.2}s");
        } else {
            for b in &bad {
                println!("heap_flat: FAIL: {b}");
            }
            println!("test result: FAILED. {} passed; {failed} failed; 0 ignored; 0 measured; 0 filtered out; finished in {secs:.2}s", checks - failed);
            std::process::exit(1);
        }
    }
}
