// SPDX-License-Identifier: MIT OR Apache-2.0
//! An existing file is never replaced unless `--overwrite` is given, and an input never, with real small files:
//! every original stays byte for byte as it was. The fault: `dsd-upsample --rate 256 *.dsf` with two files in the
//! folder took the second file as OUT and replaced it (exit status 0).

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

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn gen_tone(path: &Path, level: &str) {
    assert!(bin()
        .arg("gen")
        .arg(path)
        .args(["--rate", "64", "--level", level, "--seconds", "0.05"])
        .status()
        .unwrap()
        .success());
}

fn run(cmd: &mut Command) -> (Option<i32>, String) {
    let o = cmd.output().unwrap();
    (
        o.status.code(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// Two small DSF files `01.dsf` and `02.dsf` in a new folder, and their bytes.
fn two(name: &str) -> (tempfile::TempDir, PathBuf, Vec<u8>, Vec<u8>) {
    let (g, d) = scratch(name);
    gen_tone(&d.join("01.dsf"), "-20");
    gen_tone(&d.join("02.dsf"), "-6");
    let (a, b) = (
        std::fs::read(d.join("01.dsf")).unwrap(),
        std::fs::read(d.join("02.dsf")).unwrap(),
    );
    assert_ne!(a, b);
    (g, d, a, b)
}

/// The command of the report: a wildcard that matched two files. Refused, exit status 2, both files intact,
/// no temporary file left; the message names the cause and the right command.
#[test]
fn two_files_from_a_wildcard_are_refused() {
    for extra in [&[][..], &["--no-overwrite"]] {
        let (_g, d, a, b) = two("wild");
        let (code, err) = run(bin()
            .current_dir(&d)
            .args(["--rate", "256", "01.dsf", "02.dsf"])
            .args(extra));
        assert_eq!(code, Some(2), "{extra:?}: {err}");
        assert!(err.contains("02.dsf exists and would be replaced"), "{err}");
        assert!(
            err.contains("wildcard") && err.contains("--out-dir"),
            "{err}"
        );
        assert!(err.contains("--overwrite"), "{err}");
        assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a);
        assert_eq!(std::fs::read(d.join("02.dsf")).unwrap(), b);
        assert_eq!(names(&d), ["01.dsf", "02.dsf"]);
    }
}

/// After `--`, and with three or more files (a usage error), the same: nothing changes.
#[test]
fn double_dash_and_three_files_leave_every_file() {
    let (_g, d, a, b) = two("dash");
    let c = d.join("03.dsf");
    gen_tone(&c, "-12");
    let cb = std::fs::read(&c).unwrap();
    for args in [
        &["--rate", "256", "--", "01.dsf", "02.dsf"][..],
        &["--rate", "256", "01.dsf", "02.dsf", "03.dsf"],
        &["--rate", "256", "--", "01.dsf", "02.dsf", "03.dsf"],
    ] {
        let (code, err) = run(bin().current_dir(&d).args(args));
        assert_eq!(code, Some(2), "{args:?}: {err}");
        assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a);
        assert_eq!(std::fs::read(d.join("02.dsf")).unwrap(), b);
        assert_eq!(std::fs::read(&c).unwrap(), cb);
        assert_eq!(names(&d), ["01.dsf", "02.dsf", "03.dsf"]);
    }
}

/// With `--overwrite` an existing OUT is replaced, by a complete file; the input stays.
#[test]
fn overwrite_replaces_an_existing_output() {
    let (_g, d, a, b) = two("replace");
    let (code, err) =
        run(bin()
            .current_dir(&d)
            .args(["--rate", "256", "01.dsf", "02.dsf", "--overwrite"]));
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a);
    assert_ne!(std::fs::read(d.join("02.dsf")).unwrap(), b);
    assert_eq!(names(&d), ["01.dsf", "02.dsf"]);
    // both options together contradict each other
    let (code, err) = run(bin().current_dir(&d).args([
        "--rate",
        "256",
        "01.dsf",
        "03.dsf",
        "--overwrite",
        "--no-overwrite",
    ]));
    assert_eq!(code, Some(2), "{err}");
    assert!(err.contains("contradict"), "{err}");
    assert_eq!(names(&d), ["01.dsf", "02.dsf"]);
}

/// A new OUT needs no option.
#[test]
fn a_new_output_is_written() {
    let (_g, d, a, _b) = two("new");
    let (code, err) = run(bin()
        .current_dir(&d)
        .args(["--rate", "256", "01.dsf", "new.dsf"]));
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a);
    assert_eq!(names(&d), ["01.dsf", "02.dsf", "new.dsf"]);
}

/// The input is never replaced, not even with `--overwrite`: the same path, another path to it, a hard link, a
/// symlink.
#[test]
#[cfg(unix)]
fn an_input_is_never_replaced_even_with_overwrite() {
    let (_g, d, a, _b) = two("input");
    std::fs::hard_link(d.join("01.dsf"), d.join("hard.dsf")).unwrap();
    std::os::unix::fs::symlink("01.dsf", d.join("soft.dsf")).unwrap();
    for out in ["01.dsf", "./01.dsf", "hard.dsf", "soft.dsf"] {
        for extra in [&[][..], &["--overwrite"]] {
            let (code, err) = run(bin()
                .current_dir(&d)
                .args(["01.dsf", out, "--rate", "256"])
                .args(extra));
            assert_eq!(code, Some(2), "{out} {extra:?}: {err}");
            assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a, "{out}");
            assert_eq!(names(&d), ["01.dsf", "02.dsf", "hard.dsf", "soft.dsf"]);
        }
    }
}

/// A dangling symlink is an existing name: refused, its target is not created.
#[test]
#[cfg(unix)]
fn a_dangling_symlink_is_not_followed() {
    let (_g, d, a, _b) = two("dangling");
    std::os::unix::fs::symlink("nowhere.dsf", d.join("link.dsf")).unwrap();
    let (code, err) = run(bin()
        .current_dir(&d)
        .args(["--rate", "256", "01.dsf", "link.dsf"]));
    assert_eq!(code, Some(2), "{err}");
    assert!(!d.join("nowhere.dsf").exists());
    assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a);
}

/// A `--preset` file is never the output either, with `--overwrite`.
#[test]
fn a_preset_file_is_never_replaced() {
    let (_g, d, a, _b) = two("preset");
    std::fs::write(d.join("p.dsf"), "rate = 128\n").unwrap();
    let (code, err) =
        run(bin()
            .current_dir(&d)
            .args(["01.dsf", "p.dsf", "--preset", "p.dsf", "--overwrite"]));
    assert_eq!(code, Some(2), "{err}");
    assert!(err.contains("it is never replaced"), "{err}");
    assert_eq!(std::fs::read(d.join("p.dsf")).unwrap(), b"rate = 128\n");
    assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a);
}

/// Nor is a `--room` file.
#[test]
fn a_room_file_is_never_replaced() {
    let (_g, d, a, _b) = two("room");
    let (code, err) =
        run(bin()
            .current_dir(&d)
            .args(["gen", "r.wav", "--fs", "352800", "--seconds", "0.001"]));
    assert_eq!(code, Some(0), "{err}");
    let room = std::fs::read(d.join("r.wav")).unwrap();
    let (code, err) = run(bin().current_dir(&d).args([
        "01.dsf",
        "r.wav",
        "--rate",
        "128",
        "--room",
        "r.wav",
        "--format",
        "dsf",
        "--overwrite",
    ]));
    assert_eq!(code, Some(2), "{err}");
    assert!(err.contains("it is never replaced"), "{err}");
    assert_eq!(std::fs::read(d.join("r.wav")).unwrap(), room);
    assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a);
}

/// `--out-dir`: an existing output anywhere in the list refuses the whole command before a file is converted;
/// `--overwrite` replaces it. Inputs stay.
#[test]
fn batch_refuses_before_converting_anything() {
    let (_g, d, a, b) = two("batch");
    let out = d.join("out");
    std::fs::create_dir(&out).unwrap();
    std::fs::write(out.join("02.dsf"), b"mine").unwrap();
    let args = ["--rate", "128", "--out-dir", "out", "01.dsf", "02.dsf"];
    for extra in [&[][..], &["--no-overwrite"]] {
        let (code, err) = run(bin().current_dir(&d).args(args).args(extra));
        assert_eq!(code, Some(2), "{extra:?}: {err}");
        assert!(err.contains("exists and would be replaced"), "{err}");
        assert_eq!(names(&out), ["02.dsf"], "nothing converted");
        assert_eq!(std::fs::read(out.join("02.dsf")).unwrap(), b"mine");
    }
    let (code, err) = run(bin().current_dir(&d).args(args).arg("--overwrite"));
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(names(&out), ["01.dsf", "02.dsf"]);
    assert_ne!(std::fs::read(out.join("02.dsf")).unwrap(), b"mine");
    assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a);
    assert_eq!(std::fs::read(d.join("02.dsf")).unwrap(), b);
    // the output folder is the input's folder: the input is never replaced, with --overwrite either
    let (code, err) = run(bin().current_dir(&d).args([
        "--rate",
        "128",
        "--out-dir",
        ".",
        "01.dsf",
        "--overwrite",
    ]));
    assert_eq!(code, Some(2), "{err}");
    assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a);
}

/// `gen` follows the rule: it does not replace a file that exists unless `--overwrite`.
#[test]
fn gen_does_not_replace_an_existing_file() {
    let (_g, d, a, _b) = two("gen");
    let (code, err) = run(bin().current_dir(&d).args(["gen", "01.dsf"]));
    assert_eq!(code, Some(2), "{err}");
    assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a);
    let (code, err) = run(bin()
        .current_dir(&d)
        .args(["gen", "01.dsf", "--no-overwrite"]));
    assert_eq!(code, Some(2), "{err}");
    let (code, err) = run(bin().current_dir(&d).args(["gen", "01.dsf", "--overwrite"]));
    assert_eq!(code, Some(0), "{err}");
    assert_ne!(std::fs::read(d.join("01.dsf")).unwrap(), a);
}

/// A file that appears under OUT's name while `gen` writes is kept (exit status 1), and no temporary file is
/// left. The tone is long enough that `gen` is still writing when its temporary file is seen.
#[test]
fn gen_keeps_a_file_that_appears_while_it_runs() {
    use std::io::Write;
    for extra in [&[][..], &["--no-overwrite"]] {
        let (_g, d) = scratch("appears");
        let child = bin()
            .current_dir(&d)
            .args(["gen", "tone.dsf", "--seconds", "5"])
            .args(extra)
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let start = std::time::Instant::now();
        while names(&d).is_empty() {
            assert!(start.elapsed().as_secs() < 60, "no temporary file");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        // Fails if gen has already finished: then this test proves nothing.
        std::fs::File::create_new(d.join("tone.dsf"))
            .unwrap()
            .write_all(b"mine")
            .unwrap();
        let o = child.wait_with_output().unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(1), "{extra:?}: {err}");
        assert!(err.contains("tone.dsf"), "{err}");
        assert_eq!(std::fs::read(d.join("tone.dsf")).unwrap(), b"mine");
        assert_eq!(names(&d), ["tone.dsf"]);
    }
}

/// A wildcard the shell did not expand (Windows `cmd`) says so.
#[test]
fn an_unexpanded_wildcard_is_named() {
    let (_g, d, a, _b) = two("star");
    let (code, err) = run(bin()
        .current_dir(&d)
        .args(["--rate", "256", "*.dsf", "out.dsf"]));
    assert_eq!(code, Some(1), "{err}");
    assert!(err.contains("wildcard"), "{err}");
    assert_eq!(std::fs::read(d.join("01.dsf")).unwrap(), a);
}
