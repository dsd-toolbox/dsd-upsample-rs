// SPDX-License-Identifier: MIT OR Apache-2.0
//! The command line tool end to end: file names that are not UTF-8, Ctrl-C, and the options page
//! against the help text.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dsd-upsample"))
}

fn scratch(name: &str) -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::Builder::new()
        .prefix(&format!("dsdup-{name}-"))
        .tempdir()
        .unwrap();
    let d = t.path().to_path_buf();
    (t, d)
}

fn names(dir: &Path) -> Vec<Vec<u8>> {
    let mut v: Vec<Vec<u8>> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_encoded_bytes())
        .collect();
    v.sort();
    v
}

/// `--version` and `-V` print the version on stdout and succeed, whatever else is given.
#[test]
fn version() {
    let want = format!("dsd-upsample {}\n", env!("CARGO_PKG_VERSION"));
    for args in [
        &["--version"][..],
        &["-V"],
        &["in.dsf", "--rate", "--version"],
        &["gen", "-V"],
    ] {
        let o = bin().args(args).output().unwrap();
        assert!(o.status.success(), "{args:?}");
        assert_eq!(String::from_utf8(o.stdout).unwrap(), want, "{args:?}");
    }
}

/// A closed pipe behind `--help` is no error, and no panic; a full disk is one.
#[test]
#[cfg(target_os = "linux")]
fn stdout_that_fails() {
    for arg in ["--help", "--version", "--list-filters"] {
        let mut gone = Command::new("true")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let writer = gone.stdin.take().unwrap(); // `true` ends without reading, so the pipe has no reader
        gone.wait().unwrap();
        let o = bin().arg(arg).stdout(writer).output().unwrap();
        assert_eq!((o.status.code(), o.stderr.len()), (Some(0), 0), "{arg}");
        let full = std::fs::File::create("/dev/full").unwrap();
        let o = bin().arg(arg).stdout(full).output().unwrap();
        assert_eq!(o.status.code(), Some(1), "{arg}");
        assert!(String::from_utf8_lossy(&o.stderr).contains("standard output"));
    }
}

/// A file name with an escape sequence never reaches the terminal raw, also not through an error text of the
/// library: single file, batch mode and `gen`.
#[test]
#[cfg(unix)]
fn errors_escape_control_characters_in_names() {
    let (_guard, d) = scratch("escape");
    let name = "a\u{1b}[31mred\u{202e}.dsf";
    let inp = d.join(name);
    gen_tone(&inp, "-6", "0.05");
    let outdir = d.join("out");
    let batch = || {
        let mut c = bin();
        c.arg(&inp).arg("--out-dir").arg(&outdir);
        c.args(["--rate", "128", "--no-overwrite"]);
        c.output().unwrap()
    };
    std::fs::create_dir_all(&outdir).unwrap();
    assert!(batch().status.success());
    let missing = d.join("nodir").join(name);
    let errors = [
        ("batch, the output exists", batch(), 2),
        (
            "single file, no folder",
            bin()
                .arg(&inp)
                .arg(&missing)
                .args(["--rate", "128"])
                .output()
                .unwrap(),
            1,
        ),
        (
            "single file, the output exists",
            bin()
                .arg(&inp)
                .arg(outdir.join(name))
                .args(["--rate", "128", "--no-overwrite"])
                .output()
                .unwrap(),
            2,
        ),
        (
            "gen, no folder",
            bin().arg("gen").arg(&missing).output().unwrap(),
            1,
        ),
    ];
    for (what, o, code) in errors {
        assert_eq!(o.status.code(), Some(code), "{what}");
        let e = String::from_utf8(o.stderr).unwrap();
        assert!(!e.contains(['\u{1b}', '\u{202e}']), "{what}: {e:?}");
        assert!(e.contains("\\u{1b}[31mred"), "{what}: {e:?}");
    }
}

/// An I/O error names the file: the input that is not there, or the output that cannot be written.
#[test]
fn io_errors_name_the_file() {
    let (_guard, d) = scratch("io-names");
    let tone = d.join("tone.dsf");
    gen_tone(&tone, "-6", "0.05");
    let (none, bad) = (d.join("none.dsf"), d.join("nodir").join("out.dsf"));
    let folder = d.join("folder.dsf"); // fails at the end, when the finished file is moved there
    std::fs::create_dir(&folder).unwrap();
    for (inp, out, name) in [
        (&none, &d.join("x.dsf"), "none.dsf"),
        (&tone, &bad, "out.dsf"),
        (&tone, &folder, "folder.dsf"),
    ] {
        let o = bin()
            .args([inp, out])
            .args(["--rate", "128", "--overwrite"])
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(1));
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(e.contains(name), "{e}");
    }
}

/// Latin-1 file names (bytes that are not UTF-8) work in single and batch mode, as inputs,
/// outputs, output directory and suffix (Linux file systems take any bytes).
#[cfg(target_os = "linux")]
#[test]
fn latin1_file_names() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let (_guard, d) = scratch("latin1");
    let inp = d.join(OsStr::from_bytes(b"caf\xe9.dsf"));
    let st = bin()
        .arg("gen")
        .arg(&inp)
        .args(["--rate", "64", "--seconds", "0.05"])
        .status()
        .unwrap();
    assert!(st.success());
    let out = d.join(OsStr::from_bytes(b"caf\xe9 \xbb 128.dsf"));
    let o = bin()
        .arg(&inp)
        .arg(&out)
        .args(["--rate", "128"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(out.is_file());
    let dir = d.join(OsStr::from_bytes(b"sortie \xe0"));
    std::fs::create_dir(&dir).unwrap();
    let o = bin()
        .arg(&inp)
        .arg("--out-dir")
        .arg(&dir)
        .arg("--suffix")
        .arg(OsStr::from_bytes(b"-\xe9"))
        .args(["--rate", "256", "--json"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(names(&dir), [b"caf\xe9-\xe9.dsf".to_vec()]);
    // the report shows the name lossily, without failing
    assert!(String::from_utf8_lossy(&o.stderr).contains("caf\u{fffd}"));
    // an option value that must be text is an error, not a panic
    let o = bin()
        .arg(&inp)
        .arg(&out)
        .arg("--rate")
        .arg(OsStr::from_bytes(b"\xff"))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("not valid UTF-8"));
}

/// Ctrl-C (SIGINT) part-way: exit status 130, no output and no temporary file left, and an
/// existing output untouched. Deterministic: the signal is sent only after the first
/// `--json` progress event (5 % of an 8 s input converted to DSD256 on one thread), so the
/// conversion is under way and far from done; no timing or polling of the output file.
#[cfg(unix)]
#[test]
fn ctrl_c_removes_the_partial_output() {
    use std::io::BufRead;
    let (_guard, d) = scratch("sigint");
    let inp = d.join("in.dsf");
    let st = bin()
        .arg("gen")
        .arg(&inp)
        .args(["--rate", "64", "--seconds", "8"])
        .status()
        .unwrap();
    assert!(st.success());
    let od = d.join("out");
    std::fs::create_dir(&od).unwrap();
    let out = od.join("in.dsf");
    for existing in [false, true] {
        if existing {
            std::fs::write(&out, b"keep me").unwrap();
        }
        let mut child = bin()
            .arg(&inp)
            .arg("--out-dir")
            .arg(&od)
            .args([
                "--rate",
                "256",
                "--single-thread",
                "--jobs",
                "1",
                "--json",
                "--overwrite",
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // Block until the first progress event: the conversion has started and wrote 5 %.
        let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
        let first = lines.next().expect("no output before exit").unwrap();
        assert!(
            first.contains(r#""event":"progress""#),
            "first event: {first}"
        );
        // Not the `kill` program: minimal userlands (debian:12 without procps) lack it.
        extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        const SIGINT: i32 = 2;
        // SAFETY: plain syscall wrapper on the pid of our own live child.
        assert_eq!(unsafe { kill(child.id() as i32, SIGINT) }, 0);
        let rest: Vec<String> = lines.map(|l| l.unwrap()).collect();
        let o = child.wait_with_output().unwrap();
        assert_eq!(
            o.status.code(),
            Some(130),
            "events after the signal: {rest:?}; stderr: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        let want: Vec<Vec<u8>> = if existing {
            assert_eq!(std::fs::read(&out).unwrap(), b"keep me");
            vec![b"in.dsf".to_vec()]
        } else {
            vec![]
        };
        assert_eq!(names(&od), want);
        assert_eq!(names(&d), vec![b"in.dsf".to_vec(), b"out".to_vec()]);
    }
}

/// `--help` and `-h` print the usage (with the exit statuses) on stdout and succeed,
/// whatever else is given before `--`.
#[test]
fn help() {
    for args in [
        &["--help"][..],
        &["-h"],
        &["in.dsf", "--rate", "999", "--help"],
        &["gen", "-h"],
    ] {
        let o = bin().args(args).output().unwrap();
        assert_eq!(o.status.code(), Some(0), "{args:?}");
        let out = String::from_utf8(o.stdout).unwrap();
        assert!(out.starts_with("usage:"), "{args:?}: {out}");
        assert!(out.contains("Exit status: 0 success, 1"), "{args:?}");
        assert!(o.stderr.is_empty(), "{args:?}");
    }
}

/// Exit statuses: 2 for a usage error (nothing converted), 1 for a conversion or I/O error.
#[test]
fn exit_statuses() {
    let (_guard, d) = scratch("exit");
    let inp = d.join("in.dsf");
    assert!(bin()
        .arg("gen")
        .arg(&inp)
        .args(["--seconds", "0.05"])
        .status()
        .unwrap()
        .success());
    let out = d.join("out.dsf");
    let usage: &[&[&str]] = &[
        &["--rate", "999"],                     // bad rate
        &["--rate", "128", "--order", "9"],     // the library's range check
        &["--rate", "128", "--order", "8"],     // order 8 is not accepted at DSD128
        &["--rate", "128", "--gain", "99"],     // the library's range check
        &["--rate", "128", "--limit", "2"],     // the library's range check
        &["--rate", "128", "--bogus", "1"],     // unknown option
        &["--rate", "128", "--band", "wide"],   // not an option of this release
        &["--rate", "128", "--band", "audio"],  // not an option of this release
        &["--rate", "128", "--format", "flac"], // bad format
        &["--rate", "128", "--jobs", "2"],      // batch option without --out-dir
        &["--rate", "pcm88"],                   // PCM output to .dsf
    ];
    for extra in usage {
        let o = bin().arg(&inp).arg(&out).args(*extra).output().unwrap();
        assert_eq!(o.status.code(), Some(2), "{extra:?}");
        // the error and where the options are, not the whole help text
        let e = String::from_utf8_lossy(&o.stderr);
        assert_eq!(e.lines().count(), 2, "{extra:?}: {e}");
        assert!(e.contains("dsd-upsample --help"), "{extra:?}: {e}");
        assert!(!out.exists(), "{extra:?}");
    }
    // IN without OUT
    let o = bin().arg(&inp).args(["--rate", "128"]).output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("need IN and OUT"));
    // the output is the input
    let o = bin()
        .arg(&inp)
        .arg(&inp)
        .args(["--rate", "128"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    // conversion and I/O errors
    let missing = d.join("missing.dsf");
    let o = bin()
        .arg(&missing)
        .arg(&out)
        .args(["--rate", "128"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&o.stderr).contains("--help"));
    std::fs::write(d.join("junk.dsf"), b"not a DSF file").unwrap();
    let o = bin()
        .arg(d.join("junk.dsf"))
        .arg(&out)
        .args(["--rate", "128"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    // batch: any file failing is 1; the good one is still converted
    let dir = d.join("batch");
    std::fs::create_dir(&dir).unwrap();
    let o = bin()
        .arg(&inp)
        .arg(&missing)
        .arg("--out-dir")
        .arg(&dir)
        .args(["--rate", "128"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(names(&dir), [b"in.dsf".to_vec()]);
    // success
    let o = bin()
        .arg(&inp)
        .arg(&out)
        .args(["--rate", "128"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
}

/// `--` ends the options: file names starting with `-` (even `--`) work after it, and
/// `--help` or `--version` after it are file names.
#[test]
fn double_dash_ends_options() {
    let (_guard, d) = scratch("dashdash");
    let st = bin()
        .current_dir(&d)
        .args(["gen", "--seconds", "0.05", "--", "-in.dsf"])
        .status()
        .unwrap();
    assert!(st.success());
    assert!(d.join("-in.dsf").is_file());
    let o = bin()
        .current_dir(&d)
        .args(["--rate", "128", "--", "-in.dsf", "--out.dsf"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(d.join("--out.dsf").is_file());
    // without `--`, "-in.dsf" and "--out.dsf" are (unknown) options
    let o = bin()
        .current_dir(&d)
        .args(["-in.dsf", "--out.dsf", "--rate", "128"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    // clap reads "-in.dsf" as short flags, so it names the first unknown flag
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("unknown option"), "{err}");
    // --help after `--` is a file name, not a request for help
    let o = bin()
        .current_dir(&d)
        .args(["--rate", "128", "--", "-in.dsf", "--help"])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(o.stdout.is_empty());
    assert!(String::from_utf8_lossy(&o.stderr).contains(".dsf, .dff or .wav"));
}

/// An option's value may start with `-` or `--`: it is the value, not another option.
#[test]
fn option_values_may_start_with_a_dash() {
    let (_guard, d) = scratch("dashvalue");
    let inp = d.join("in.dsf");
    assert!(bin()
        .arg("gen")
        .arg(&inp)
        .args(["--seconds", "0.05"])
        .status()
        .unwrap()
        .success());
    for dir in ["-out", "--out"] {
        std::fs::create_dir(d.join(dir)).unwrap();
        let o = bin()
            .current_dir(&d)
            .arg(&inp)
            .args(["--rate", "128", "--out-dir", dir])
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{dir}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        assert_eq!(names(&d.join(dir)), [b"in.dsf".to_vec()], "{dir}");
    }
    std::fs::remove_dir_all(&d).unwrap();
}

/// Options of the other mode are refused with a message naming the mode, not ignored.
#[test]
fn options_of_the_other_mode_are_refused() {
    let (_guard, d) = scratch("modes");
    let inp = d.join("in.dsf");
    assert!(bin()
        .arg("gen")
        .arg(&inp)
        .args(["--seconds", "0.05"])
        .status()
        .unwrap()
        .success());
    let out = d.join("out.dsf");
    for (args, msg) in [
        (&["--freq", "440"][..], "--freq is a gen option"),
        (&["--seconds", "1"], "--seconds is a gen option"),
        (&["--fs", "44100"], "--fs is a gen option"),
        (&["--bits", "16"], "--bits is a gen option"),
    ] {
        let o = bin()
            .arg(&inp)
            .arg(&out)
            .args(["--rate", "128"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8_lossy(&o.stderr).contains(msg), "{args:?}");
        assert!(!out.exists());
    }
    let tone = d.join("t.dsf");
    let wav = d.join("t.wav");
    for (file, args, msg) in [
        (
            &tone,
            &["--order", "6"][..],
            "--order is a conversion option",
        ),
        (&tone, &["--dither"], "--dither is a conversion option"),
        (
            &tone,
            &["--out-dir", "x"],
            "--out-dir is a conversion option",
        ),
        (&tone, &["--tag", "title=x"], "--tag is a conversion option"),
        (&tone, &["--fs", "44100"], "--fs and --bits are for WAV"),
        (&tone, &["--bits", "16"], "--fs and --bits are for WAV"),
        (&wav, &["--rate", "128"], "--rate is for DSF and DFF"),
        (&tone, &["--nope", "1"], "unknown option --nope"),
    ] {
        let o = bin().arg("gen").arg(file).args(args).output().unwrap();
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8_lossy(&o.stderr).contains(msg), "{args:?}");
        assert!(!file.exists(), "{args:?}");
    }
}

/// A `gen` that fails on its arguments leaves an existing file as it was and no temporary
/// file; one that succeeds replaces it.
#[test]
fn gen_keeps_an_existing_file_when_it_fails() {
    let guard = tempfile::tempdir().unwrap();
    let d = guard.path();
    for (name, bad) in [
        (
            "t.dsf",
            &[
                &["--channels", "9"][..],
                &["--rate", "100"],
                &["--level", "9"],
            ][..],
        ),
        ("t.dff", &[&["--channels", "0"], &["--rate", "100"]]),
        ("t.wav", &[&["--channels", "0"], &["--fs", "0"]]),
        ("t.xyz", &[&["--rate", "64"]]),
    ] {
        let file = d.join(name);
        std::fs::write(&file, b"keep me").unwrap();
        for args in bad {
            let o = bin()
                .arg("gen")
                .arg(&file)
                .arg("--overwrite")
                .args(*args)
                .output()
                .unwrap();
            assert_eq!(o.status.code(), Some(1), "{name} {args:?}");
            assert_eq!(std::fs::read(&file).unwrap(), b"keep me", "{name} {args:?}");
        }
    }
    for name in ["t.dsf", "t.dff", "t.wav"] {
        let o = bin()
            .arg("gen")
            .arg(d.join(name))
            .args(["--seconds", "0.01", "--overwrite"])
            .output()
            .unwrap();
        assert!(o.status.success(), "{name}");
        assert!(std::fs::metadata(d.join(name)).unwrap().len() > 100);
    }
    assert_eq!(std::fs::read_dir(d).unwrap().count(), 4, "temporary files");
}

/// Generates a DSD64 test tone with `gen`.
fn gen_tone(path: &Path, level: &str, seconds: &str) {
    assert!(bin()
        .arg("gen")
        .arg(path)
        .args(["--rate", "64", "--level", level, "--seconds", seconds])
        .status()
        .unwrap()
        .success());
}

/// One JSON line's value for `key`, as written: a number, `true`/`false` or a quoted string.
fn json_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let at = line.find(&format!("\"{key}\":"))? + key.len() + 3;
    let rest = &line[at..];
    let end = match rest.strip_prefix('"') {
        Some(r) => r.find('"')? + 2,
        None => rest.find([',', '}'])?,
    };
    Some(&rest[..end])
}

/// A DSF whose header says 0 samples while its data chunk holds audio is refused with exit
/// status 1, a message with the header's count and the data size, and no output (it used to
/// convert to an empty file without a word).
#[test]
fn zero_sample_header_is_refused() {
    let (_guard, d) = scratch("zero");
    let inp = d.join("in.dsf");
    gen_tone(&inp, "-6", "0.1");
    let mut b = std::fs::read(&inp).unwrap();
    b[64..72].copy_from_slice(&0u64.to_le_bytes());
    let data = u64::from_le_bytes(b[84..92].try_into().unwrap()) - 12;
    std::fs::write(&inp, &b).unwrap();
    let out = d.join("out.dsf");
    let o = bin()
        .arg(&inp)
        .arg(&out)
        .args(["--rate", "128"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(1), "{err}");
    assert!(
        err.contains("declares 0 samples") && err.contains(&format!("holds {data} bytes")),
        "{err}"
    );
    assert_eq!(names(&d), [b"in.dsf".to_vec()]);
}

/// `--json` done events carry the output length and the limiter, clip, reset and clamp
/// totals, and a warning when a large share of the samples was limited.
#[test]
fn json_done_events_carry_the_counters() {
    let (_guard, d) = scratch("json");
    let (quiet, loud) = (d.join("quiet.dsf"), d.join("loud.dsf"));
    gen_tone(&quiet, "-20", "0.1");
    gen_tone(&loud, "0", "0.1");
    let dir = d.join("out");
    std::fs::create_dir(&dir).unwrap();
    // +6 dB: the 0 dB SACD tone reaches twice the 0.5 limit at its peaks, the -20 dB one
    // stays far below it.
    let o = bin()
        .arg(&quiet)
        .arg(&loud)
        .args([
            "--rate",
            "128",
            "--gain",
            "6",
            "--json",
            "--jobs",
            "1",
            "--out-dir",
        ])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let stdout = String::from_utf8(o.stdout).unwrap();
    let done: Vec<&str> = stdout
        .lines()
        .filter(|l| l.contains("\"event\":\"done\""))
        .collect();
    assert_eq!(done.len(), 2, "{stdout}");
    for l in &done {
        // 0.1 s of DSD64 to DSD128.
        assert_eq!(json_value(l, "samples"), Some("564480"), "{l}");
        for k in ["limited", "clipped", "resets", "clamped"] {
            let v = json_value(l, k).unwrap_or_else(|| panic!("no {k} in {l}"));
            assert!(v.parse::<u64>().is_ok(), "{l}");
        }
    }
    let q = done.iter().find(|l| l.contains("quiet")).unwrap();
    assert_eq!(json_value(q, "limited"), Some("0"), "{q}");
    assert_eq!(json_value(q, "warning"), None, "{q}");
    let l = done.iter().find(|l| l.contains("loud")).unwrap();
    let limited: u64 = json_value(l, "limited").unwrap().parse().unwrap();
    assert!(limited > 564480 / 10, "{l}");
    let w = json_value(l, "warning").unwrap_or_else(|| panic!("no warning in {l}"));
    assert!(
        w.contains("of the samples were limited") && w.contains("lower --gain"),
        "{w}"
    );
    assert!(!w.contains("DC offset"), "{w}");
}

/// A source with a large DC offset (the input mean) gets a warning naming it, on stderr in
/// single-file mode; the output is converted unchanged.
#[test]
fn dc_offset_warning() {
    let (_guard, d) = scratch("dc");
    // Channel 0: a first-order sigma-delta stream of -0.71 DC plus a 1 kHz tone.
    let n = 2_822_400 / 10 / 8 * 8;
    let mut ch = vec![vec![0u8; n / 8]; 2];
    let (mut acc, mut y) = (0.0f64, 1.0f64);
    for i in 0..n {
        let x = -0.71 + 0.2 * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / 2_822_400.0).sin();
        acc += x - y;
        y = if acc >= 0.0 { 1.0 } else { -1.0 };
        if y > 0.0 {
            ch[0][i / 8] |= 0x80 >> (i % 8);
        }
    }
    ch[1] = vec![0x69; n / 8];
    let inp = d.join("dc.dsf");
    {
        use dsd_upsample::io::DsdWrite;
        let f = std::io::BufWriter::new(std::fs::File::create(&inp).unwrap());
        let mut w = dsd_upsample::dsd2pcm::dsf::DsfWriter::new(f, 2, 2_822_400, None).unwrap();
        w.write_bytes(&ch).unwrap();
        w.finish(n as u64).unwrap();
    }
    let out = d.join("out.dsf");
    let o = bin()
        .arg(&inp)
        .arg(&out)
        // the louder setting: at the default gain (-6 dB) this offset is not limited
        .args(["--rate", "128", "--gain", "-3"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    assert!(out.is_file());
    assert!(
        err.contains("warning:")
            && err.contains("DC offset (mean -0.71 of full scale on channel 0)"),
        "{err}"
    );
}

/// [`wav_with_burst_at`] at 88.2 kHz.
fn wav_with_burst(path: &Path, burst: usize) {
    wav_with_burst_at(path, 88_200, burst);
}

/// A mono 64-bit float WAV at `fs` Hz: 0.2 s of a 1 kHz tone at -20 dBFS, with `burst`
/// samples at 3.0 (9.5 dB above full scale) in the middle if `burst` is not 0.
fn wav_with_burst_at(path: &Path, fs: usize, burst: usize) {
    use dsd_upsample::dsd2pcm::wav::{WavFormat, WavWriter};
    let n = fs / 5;
    let mut raw = Vec::with_capacity(8 * n);
    for i in 0..n {
        let mut v = 0.1 * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / fs as f64).sin();
        if (n / 2..n / 2 + burst).contains(&i) {
            v = 3.0;
        }
        raw.extend_from_slice(&v.to_le_bytes());
    }
    let f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut w = WavWriter::new(f, WavFormat::F64, 1, fs as u32).unwrap();
    w.write_raw(&raw).unwrap();
    w.finish().unwrap();
}

/// DSD64 without options is `crfb-dsd64-h144`, with the plain clip from 44.1 kHz input and the
/// soft bound from 88.2 kHz, one file or a batch; `--order 6` is the default of the releases
/// before it.
#[test]
fn dsd64_default_is_h144_with_the_bound_of_the_input_rate() {
    let (_guard, d) = scratch("dsd64-default");
    let run = |inp: &Path, args: &[&str]| {
        let out = d.join("one.dsf");
        let o = bin()
            .arg(inp)
            .arg(&out)
            .args(["--rate", "64", "--overwrite"])
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        std::fs::read(&out).unwrap()
    };
    let dir = d.join("batch");
    std::fs::create_dir(&dir).unwrap();
    let mut inputs = Vec::new();
    for (fs, bound) in [(44_100usize, "clip"), (88_200, "soft")] {
        let inp = d.join(format!("in{fs}.wav"));
        wav_with_burst_at(&inp, fs, 40);
        let default = run(&inp, &[]);
        let h144 = |b: &str| run(&inp, &["--modulator", "crfb-dsd64-h144", "--bound", b]);
        assert_eq!(default, h144(bound), "{fs} Hz");
        assert_ne!(
            h144("clip"),
            h144("soft"),
            "{fs} Hz: the burst must be limited"
        );
        let crfb = run(&inp, &["--modulator", "crfb", "--order", "6"]);
        assert_eq!(run(&inp, &["--order", "6"]), crfb);
        assert_ne!(default, crfb);
        inputs.push((inp, default));
    }
    let o = bin()
        .args(inputs.iter().map(|(i, _)| i))
        .args(["--rate", "64", "--jobs", "2", "--out-dir"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    for (inp, want) in &inputs {
        let out = dir.join(inp.file_stem().unwrap()).with_extension("dsf");
        assert_eq!(&std::fs::read(out).unwrap(), want, "{}", inp.display());
    }
}

/// DSD128 without options is `crfb-dsd128-h144` and DSD256 is `crfb-dsd256-h144`, both with the
/// soft bound; `--order 6` is the default of the releases before them.
#[test]
fn dsd128_and_dsd256_defaults_are_h144_with_the_soft_bound() {
    for (rate, name) in [("128", "crfb-dsd128-h144"), ("256", "crfb-dsd256-h144")] {
        let (_guard, d) = scratch(&format!("dsd{rate}-default"));
        let (inp, out) = (d.join("in.wav"), d.join("out.dsf"));
        wav_with_burst_at(&inp, 44_100, 40);
        let run = |args: &[&str]| {
            let mut c = bin();
            c.arg(&inp).arg(&out).args(["--rate", rate, "--overwrite"]);
            let (code, err) = outcome(c.args(args));
            assert_eq!(code, Some(0), "{err}");
            std::fs::read(&out).unwrap()
        };
        let default = run(&[]);
        let h144 = |b: &str| run(&["--modulator", name, "--bound", b]);
        assert_eq!(default, h144("soft"), "DSD{rate}");
        assert_ne!(default, h144("clip"), "the burst must be limited");
        let crfb = run(&["--modulator", "crfb", "--order", "6"]);
        assert_eq!(run(&["--order", "6"]), crfb, "DSD{rate}");
        assert_ne!(default, crfb, "DSD{rate}");
    }
}

/// Every limited sample shows in the normal output: a file with a few limited samples (far
/// below the 1 % of the warning) gets a summary line with their count and share, a file
/// with none gets no such line, and batch mode adds a total.
#[test]
fn limited_samples_are_reported_however_few() {
    let (_guard, d) = scratch("limited");
    let (clean, loud) = (d.join("clean.wav"), d.join("loud.wav"));
    wav_with_burst(&clean, 0);
    wav_with_burst(&loud, 40);
    let line = |err: &str| -> Option<(u64, u64)> {
        let l = err
            .lines()
            .find(|l| l.trim_start().starts_with("limited: "))?;
        let mut n = l.split_whitespace().filter_map(|w| w.parse::<u64>().ok());
        Some((n.next().unwrap(), n.next().unwrap()))
    };
    // single files
    for (inp, limited) in [(&clean, false), (&loud, true)] {
        let o = bin()
            .arg(inp)
            .arg(d.join("out.dsf"))
            .args(["--rate", "64", "--overwrite"])
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(o.status.success(), "{err}");
        match line(&err) {
            None => assert!(!limited, "{err}"),
            Some((n, of)) => {
                // 0.2 s of DSD64, one channel; the burst is far below 1 % of it
                assert!(limited, "{err}");
                assert_eq!(of, 564_480, "{err}");
                assert!(n > 0 && n < of / 100, "{err}");
                assert!(err.contains(&format!("channel 0: limited {n} ")), "{err}");
                // 88.2 kHz input to DSD64: the soft bound is the default
                assert!(
                    err.contains(" %) were limited (above the input limit or held"),
                    "{err}"
                );
            }
        }
        assert!(!err.contains("warning"), "{err}");
    }
    // batch: the same line per file, and a total over the files
    let dir = d.join("out");
    std::fs::create_dir(&dir).unwrap();
    let o = bin()
        .arg(&clean)
        .arg(&loud)
        .args(["--rate", "64", "--jobs", "1", "--out-dir"])
        .arg(&dir)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    let lines: Vec<&str> = err
        .lines()
        .filter(|l| l.trim_start().starts_with("limited: "))
        .collect();
    assert_eq!(lines.len(), 2, "{err}");
    assert!(lines[0].starts_with("  limited: "), "{err}");
    assert!(
        lines[1].starts_with("limited: ") && lines[1].ends_with("(1 of 2 converted files)"),
        "{err}"
    );
    assert!(lines[1].contains(" of 1128960 samples "), "{err}");
    assert!(
        lines[1].contains(" were limited (above the input limit or held"),
        "{err}"
    );
    // a clean batch has no such line
    let dir2 = d.join("out2");
    std::fs::create_dir(&dir2).unwrap();
    let o = bin()
        .arg(&clean)
        .args(["--rate", "64", "--out-dir"])
        .arg(&dir2)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success() && !err.contains("limited: "), "{err}");
}

/// `--salvage`: a truncated input is refused without it (exit 1) and converted with it, with
/// the gap on stderr and exit status 3; a whole input is converted as usual (exit 0).
#[test]
fn salvage_exit_status_and_report() {
    let (_guard, d) = scratch("salvage");
    let whole = d.join("whole.dsf");
    gen_tone(&whole, "-20", "0.3");
    let bytes = std::fs::read(&whole).unwrap();
    let cut = d.join("cut.dsf");
    // header (92 bytes) and 10 blocks of 4096 bytes per channel, stereo, and a few bytes more
    std::fs::write(&cut, &bytes[..92 + 10 * 8192 + 17]).unwrap();

    let out = d.join("out.dsf");
    let o = bin()
        .arg(&cut)
        .arg(&out)
        .args(["--rate", "128"])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(!out.exists());

    let o = bin()
        .arg(&cut)
        .arg(&out)
        .args(["--rate", "128", "--salvage"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(3), "{err}");
    assert!(out.exists());
    assert!(
        err.contains("damaged")
            && err.contains("gap at sample 327680 ")
            && err.contains("truncated"),
        "{err}"
    );

    let ok = d.join("ok.dsf");
    let o = bin()
        .arg(&whole)
        .arg(&ok)
        .args(["--rate", "128", "--salvage"])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(!String::from_utf8_lossy(&o.stderr).contains("damaged"));

    // batch: --json carries the gaps; exit status 3 when no file failed
    let dir = d.join("batch");
    std::fs::create_dir(&dir).unwrap();
    let o = bin()
        .arg(&cut)
        .arg(&whole)
        .args([
            "--rate",
            "128",
            "--salvage",
            "--json",
            "--jobs",
            "1",
            "--out-dir",
        ])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let stdout = String::from_utf8(o.stdout).unwrap();
    let done: Vec<&str> = stdout
        .lines()
        .filter(|l| l.contains("\"event\":\"done\""))
        .collect();
    assert_eq!(done.len(), 2, "{stdout}");
    let c = done.iter().find(|l| l.contains("cut.dsf")).unwrap();
    assert!(c.contains("\"damaged\":true"), "{c}");
    assert!(
        c.contains("\"gaps\":[{\"position\":327680,\"length\":"),
        "{c}"
    );
    assert!(c.contains("\"reason\":\"truncated\""), "{c}");
    let w = done.iter().find(|l| l.contains("whole.dsf")).unwrap();
    assert!(
        w.contains("\"damaged\":false") && w.contains("\"gaps\":[]"),
        "{w}"
    );
}

/// `--salvage-note`: refused (usage error, exit 2) without `--salvage`; with it, a damaged
/// input's DSF output carries the note in its tag, a whole input's output does not.
#[test]
fn salvage_note_needs_salvage_and_reaches_the_tag() {
    fn has(bytes: &[u8], needle: &[u8]) -> bool {
        bytes.windows(needle.len()).any(|w| w == needle)
    }
    const NOTE: &[u8] = b"damaged input converted in salvage mode";
    let (_guard, d) = scratch("salvage-note");
    let whole = d.join("whole.dsf");
    gen_tone(&whole, "-20", "0.3");
    let bytes = std::fs::read(&whole).unwrap();
    let cut = d.join("cut.dsf");
    std::fs::write(&cut, &bytes[..92 + 10 * 8192 + 17]).unwrap();

    let out = d.join("out.dsf");
    let o = bin()
        .arg(&cut)
        .arg(&out)
        .args(["--rate", "128", "--salvage-note"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(2), "{err}");
    assert!(err.contains("--salvage-note needs --salvage"), "{err}");
    assert!(!out.exists());

    let o = bin()
        .arg(&cut)
        .arg(&out)
        .args(["--rate", "128", "--salvage", "--salvage-note"])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(has(&std::fs::read(&out).unwrap(), NOTE));

    let ok = d.join("ok.dsf");
    let o = bin()
        .arg(&whole)
        .arg(&ok)
        .args(["--rate", "128", "--salvage", "--salvage-note"])
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(!has(&std::fs::read(&ok).unwrap(), NOTE));
}

/// Runs the tool and returns its exit status and its stderr.
fn outcome(cmd: &mut Command) -> (Option<i32>, String) {
    let o = cmd.output().unwrap();
    (
        o.status.code(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// Batch mode refuses, before it converts anything, a command line in which one file's
/// output would replace another file's input: by the same path, and by another name of the
/// same file (a hard link). Every file stays as it was.
#[test]
fn batch_never_writes_over_an_input() {
    let (_guard, d) = scratch("batch-input");
    let dir = d.join("out");
    std::fs::create_dir(&dir).unwrap();
    // `first` would become out/a-new.dsf, which is the second input
    let (first, second) = (d.join("a.dsf"), dir.join("a-new.dsf"));
    gen_tone(&first, "-20", "0.05");
    gen_tone(&second, "-6", "0.05");
    let before = std::fs::read(&second).unwrap();
    let linked = d.join("linked.dsf");
    std::fs::hard_link(&second, &linked).unwrap();
    for other in [&second, &linked] {
        let (code, err) = outcome(
            bin()
                .arg(&first)
                .arg(other)
                .args(["--rate", "128", "--suffix", "-new", "--out-dir"])
                .arg(&dir),
        );
        assert_eq!(code, Some(2), "{other:?}: {err}");
        assert!(err.contains("would overwrite the input"), "{err}");
        assert_eq!(names(&dir), [b"a-new.dsf".to_vec()], "{other:?}");
        assert!(std::fs::read(&second).unwrap() == before, "{other:?}");
    }
}

/// Batch mode refuses two inputs that would write one output file, also when the names
/// differ only in case (one file on macOS and Windows). Nothing is converted.
#[test]
fn batch_refuses_two_inputs_for_one_output() {
    let (_guard, d) = scratch("batch-same");
    let dir = d.join("out");
    std::fs::create_dir(&dir).unwrap();
    for (sub, name) in [("1", "track.dsf"), ("2", "track.dff"), ("3", "Track.dsf")] {
        std::fs::create_dir(d.join(sub)).unwrap();
        gen_tone(&d.join(sub).join(name), "-20", "0.05");
    }
    for other in ["2/track.dff", "3/Track.dsf"] {
        let (code, err) = outcome(
            bin()
                .arg(d.join("1/track.dsf"))
                .arg(d.join(other))
                .args(["--rate", "128", "--out-dir"])
                .arg(&dir),
        );
        assert_eq!(code, Some(2), "{other}: {err}");
        assert!(err.contains("two inputs would both write"), "{err}");
        assert!(names(&dir).is_empty(), "{other}");
    }
}

/// Batch mode's other usage errors: exit status 2 with the reason, nothing written.
#[test]
fn batch_usage_errors() {
    let (_guard, d) = scratch("batch-usage");
    let (inp, dir) = (d.join("in.dsf"), d.join("out"));
    gen_tone(&inp, "-20", "0.05");
    std::fs::create_dir(&dir).unwrap();
    let cases: &[(&[&str], &str)] = &[
        (&["--rate", "128", "--tag", "TITLE=x"], "--tag is for"),
        (&["--rate", "128", "--suffix", "/../x"], "path separator"),
        (&["--rate", "128", "--suffix", "\\x"], "path separator"),
        (&["--rate", "128", "--format", "wav"], "does not fit --rate"),
        (&["--rate", "pcm88", "--format", "dsf"], "does not fit"),
        (&["--rate", "128", "--jobs", "two"], "bad value for --jobs"),
    ];
    for &(extra, want) in cases {
        let (code, err) = outcome(bin().arg(&inp).args(extra).arg("--out-dir").arg(&dir));
        assert_eq!(code, Some(2), "{extra:?}: {err}");
        assert!(err.contains(want), "{extra:?}: {err}");
        assert!(names(&dir).is_empty(), "{extra:?}");
    }
    // no input at all
    let (code, err) = outcome(bin().args(["--rate", "128", "--out-dir"]).arg(&dir));
    assert_eq!(code, Some(2), "{err}");
    assert!(err.contains("need at least one IN"), "{err}");
    // the directory does not exist (it is not created), or is a file
    for bad in [d.join("missing"), inp.clone()] {
        let (code, err) = outcome(
            bin()
                .arg(&inp)
                .args(["--rate", "128", "--out-dir"])
                .arg(&bad),
        );
        assert_eq!(code, Some(2), "{err}");
        assert!(err.contains("not a directory"), "{err}");
    }
    assert_eq!(names(&d), [b"in.dsf".to_vec(), b"out".to_vec()]);
}

/// An existing output is kept in batch mode: the command is refused (exit status 2) before any file is
/// converted, with or without `--no-overwrite`. With `--overwrite` the output is replaced.
#[test]
fn batch_no_overwrite_keeps_existing_outputs() {
    let (_guard, d) = scratch("batch-keep");
    let (a, b, dir) = (d.join("a.dsf"), d.join("b.dsf"), d.join("out"));
    gen_tone(&a, "-20", "0.05");
    gen_tone(&b, "-20", "0.05");
    std::fs::create_dir(&dir).unwrap();
    let kept = dir.join("a.dsf");
    std::fs::write(&kept, b"mine").unwrap();
    let run = |extra: &[&str]| {
        outcome(
            bin()
                .args([&a, &b])
                .args(["--rate", "128", "--out-dir"])
                .arg(&dir)
                .args(extra),
        )
    };
    for extra in [&["--no-overwrite"][..], &[]] {
        let (code, err) = run(extra);
        assert_eq!(code, Some(2), "{err}");
        assert!(err.contains("exists and would be replaced"), "{err}");
        assert_eq!(std::fs::read(&kept).unwrap(), b"mine");
        assert_eq!(names(&dir), [b"a.dsf".to_vec()]);
    }
    let (code, err) = run(&["--overwrite"]);
    assert_eq!(code, Some(0), "{err}");
    assert!(std::fs::read(&kept).unwrap().len() > 1000);
}

/// `--preset FILE` converts as the same settings on the command line do, `--preset NAME` as
/// the built-in preset says. A file that cannot be used is a usage error (exit status 2)
/// and leaves no output.
#[test]
fn preset_files_and_names() {
    let (_guard, d) = scratch("preset");
    let (inp, out) = (d.join("in.dsf"), d.join("out.dsf"));
    gen_tone(&inp, "-20", "0.05");
    let convert = |args: &[&str]| -> Vec<u8> {
        let (code, err) = outcome(bin().current_dir(&d).arg(&inp).arg(&out).args(args));
        assert_eq!(code, Some(0), "{args:?}: {err}");
        let bytes = std::fs::read(&out).unwrap();
        std::fs::remove_file(&out).unwrap();
        bytes
    };
    std::fs::write(
        d.join("my.preset"),
        "# mine\nrate = 128\nfilter = minimum\ngain = -9\n",
    )
    .unwrap();
    let from_file = convert(&["--preset", "my.preset"]);
    let spelled = ["--rate", "128", "--filter", "minimum", "--gain", "-9"];
    assert!(from_file == convert(&spelled), "preset file");
    assert!(from_file != convert(&["--rate", "128"]), "preset ignored");
    // the built-in name wins over a file of that name; ./NAME reaches the file
    std::fs::write(d.join("compact"), "rate = 256\n").unwrap();
    let default_128 = convert(&["--rate", "128"]);
    assert!(convert(&["--preset", "compact"]) == default_128, "built-in");
    assert!(convert(&["--preset", "./compact"]) == convert(&["--rate", "256"]));

    // 4096 bytes are read, one more is refused
    let mut text = String::from("rate = 128\n#");
    text += &"x".repeat(4096 - text.len());
    std::fs::write(d.join("full"), &text).unwrap();
    assert!(convert(&["--preset", "full"]) == default_128, "4096 bytes");
    std::fs::write(d.join("large"), text + "x").unwrap();
    std::fs::write(d.join("wrong"), "rate = 128\nbogus = 1\n").unwrap();
    std::fs::write(d.join("binary"), b"rate = 128\n\xff").unwrap();
    std::fs::create_dir(d.join("folder")).unwrap();
    for (preset, want) in [
        ("large", "larger than 4096 bytes"),
        ("wrong", "line 2: unknown key bogus"),
        ("binary", "UTF-8"),
        ("folder", "--preset folder: "),
        ("missing", "built-in presets: compact, reference"),
    ] {
        let mut cmd = bin();
        cmd.current_dir(&d).arg(&inp).arg(&out);
        let (code, err) = outcome(cmd.args(["--preset", preset]));
        assert_eq!(code, Some(2), "{preset}: {err}");
        assert!(err.contains(want), "{preset}: {err}");
        assert!(!out.exists(), "{preset}");
    }
}

/// A mono 32-bit WAV of 8 samples at 352.8 kHz: `value` at position `at`, zeros elsewhere.
fn write_impulse(path: &Path, at: usize, value: i32) {
    const RATE: u32 = 352_800;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36u32 + 32).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&32u32.to_le_bytes());
    for i in 0..8 {
        b.extend_from_slice(&(if i == at { value } else { 0 }).to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// `--room FILE` applies the filter and says on stderr what was read; one file per channel
/// is taken in the order given. A file that is no filter ends with exit status 1 and no
/// output.
#[test]
fn room_files_are_read_reported_and_applied() {
    let (_guard, d) = scratch("room");
    let (inp, out) = (d.join("in.dsf"), d.join("out.dsf"));
    gen_tone(&inp, "-20", "0.05"); // stereo
    let (half, quarter) = (d.join("half.wav"), d.join("quarter.wav"));
    write_impulse(&half, 3, 1 << 30);
    write_impulse(&quarter, 5, 1 << 29);
    let run = |rooms: &[&Path]| {
        let mut cmd = bin();
        cmd.arg(&inp).arg(&out).args(["--rate", "128"]);
        for r in rooms {
            cmd.arg("--room").arg(r);
        }
        outcome(&mut cmd)
    };
    let convert = |rooms: &[&Path]| {
        let (code, err) = run(rooms);
        assert_eq!(code, Some(0), "{rooms:?}: {err}");
        let bytes = std::fs::read(&out).unwrap();
        std::fs::remove_file(&out).unwrap();
        (bytes, err)
    };
    let (plain, err) = convert(&[]);
    assert!(!err.contains("room filter"), "{err}");
    let (one, err) = convert(&[&half]);
    let want = "room filter: 8 taps at 352800 Hz, 1 channel(s), delay 3 samples removed, \
                peak gain -6.0 dB";
    assert!(err.contains(want), "{err}");
    assert!(one != plain, "the filter was not applied");
    let (left_right, err) = convert(&[&half, &quarter]);
    assert!(err.contains("2 channel(s), delay 3 samples"), "{err}");
    let (right_left, _) = convert(&[&quarter, &half]);
    assert!(left_right != right_left, "the order of the files is lost");
    assert!(left_right != one, "the second file was not applied");

    for (bad, want) in [
        (d.join("missing.wav"), "--room: "),
        (inp.clone(), "not DSD"),
    ] {
        let (code, err) = run(&[&bad]);
        assert_eq!(code, Some(1), "{err}");
        assert!(err.contains(want), "{err}");
        assert!(!out.exists(), "{bad:?}");
    }
}

/// The option names in a text: `--` and a lower-case letter, then letters, digits and dashes.
fn option_names(text: &str) -> std::collections::BTreeSet<String> {
    let b = text.as_bytes();
    let mut found = std::collections::BTreeSet::new();
    let mut i = 0;
    while i + 2 < b.len() {
        let starts = b[i] == b'-'
            && b[i + 1] == b'-'
            && b[i + 2].is_ascii_lowercase()
            && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'-'));
        if !starts {
            i += 1;
            continue;
        }
        let mut j = i + 2;
        while j < b.len() && (b[j].is_ascii_lowercase() || b[j].is_ascii_digit() || b[j] == b'-') {
            j += 1;
        }
        found.insert(text[i..j].trim_end_matches('-').to_string());
        i = j;
    }
    found
}

/// `docs/options.md` and the help text name the same options: every option of the help text has
/// a row of its own in a table of the page, and the page names no option that the help text does
/// not have.
#[test]
fn options_page_matches_the_help_text() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // The published package has no docs folder; there is nothing to compare outside the repository.
    if !root.join("crates/dsd-upsample-cli").is_dir() {
        return;
    }
    let page = std::fs::read_to_string(root.join("docs/options.md")).expect("docs/options.md");
    let o = bin().arg("--help").output().unwrap();
    assert!(o.status.success());
    let help = option_names(std::str::from_utf8(&o.stdout).unwrap());
    assert!(
        help.len() >= 30,
        "the help text names {} options",
        help.len()
    );

    // A row of an options table starts with the option in backticks: | `--rate 64\|128` | ...
    let rows: Vec<&str> = page.lines().filter(|l| l.starts_with("| `--")).collect();
    let mut in_rows = std::collections::BTreeSet::new();
    for row in &rows {
        let cell = row[2..].split(" | ").next().unwrap();
        in_rows.extend(option_names(cell));
    }
    let no_row: Vec<_> = help.difference(&in_rows).collect();
    assert!(
        no_row.is_empty(),
        "in the help text, without a row in docs/options.md: {no_row:?}"
    );
    let unknown: Vec<_> = option_names(&page).difference(&help).cloned().collect();
    assert!(
        unknown.is_empty(),
        "in docs/options.md, not in the help text: {unknown:?}"
    );
}
