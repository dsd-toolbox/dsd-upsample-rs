// SPDX-License-Identifier: MIT OR Apache-2.0
//! `dsd-upsample IN OUT --rate 64|128|256|512|1024|pcm88|pcm176|pcm352 [options]`
//! `dsd-upsample IN... --out-dir DIR --rate ... [--format dsf|dff|wav] [--jobs N] [options]`
//! `dsd-upsample gen OUT [--rate 64|128|256 | --fs HZ] [--freq HZ] [--level DB] [--seconds S]`

mod args;

use args::{
    before_end, builtin_preset, for_input, options_with, parse_preset, printable, shown, split,
    usage, Args, Fail, Preset, BUILTIN_PRESETS, PRESET_MAX_BYTES,
};
use dsd_upsample::dsd2pcm::progress::FnProgress;
use dsd_upsample::dsd2pcm::wav::WavFormat;
use dsd_upsample::modulator::InputBound;
use dsd_upsample::testsignal::{self, Sine};
use dsd_upsample::{convert_file_to, Container, FileOutput, Options, Output, Room};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

const USAGE: &str = "usage:
  dsd-upsample IN OUT --rate 64|128|256|512|1024 [--order 5..8] [--gain DB] [--cutoff 30|40|wide]
                      [--filter linear|minimum|apodizing|long] [--preset NAME|FILE]
                      [--modulator crfb|second-order|crfb-dsd64-h144|crfb-dsd128-h144|
                                  crfb-dsd256-h140|crfb-dsd64-o8|search4-n9]
                      [--dither] [--limit FRACTION] [--bound clip|hard|soft] [--single-thread]
                      [--format dsf|dff] [--tag KEY=VALUE]... [--overwrite] [--salvage]
                      [--salvage-note] [--room FILE]...
  dsd-upsample IN OUT.wav --rate pcm88|pcm176|pcm352 [--cutoff 30|40|wide] [--gain DB]
  dsd-upsample IN... --out-dir DIR --rate ... [--format dsf|dff|wav] [--jobs N] [options]
  dsd-upsample gen OUT.dsf|OUT.dff [--rate 64|128|256] [--freq HZ] [--level DB] [--seconds S] [--channels N]
  dsd-upsample gen OUT.wav [--fs HZ] [--freq HZ] [--level DB] [--seconds S] [--channels N] [--bits 16|24|32|f32|f64]

IN is DSF, DFF (DSD64..DSD256), WAV or FLAC (44.1, 88.2, 176.4, 352.8 kHz, or 48, 96, 192, 384 kHz, which are
resampled by 147/160 first); --rate 64 needs PCM input. --rate 512 and 1024 (DSD512, DSD1024) write 339 and 677 MB per stereo minute; few players and DACs accept them; at 512 use order 6 (default) or higher, order 5 misses one of our quality limits there (noise from 50 to 100 kHz). DSD output format follows the OUT extension (.dsf or .dff). Defaults: --order 6, --limit 0.51, --gain -6 (0 for PCM output). --rate 128 accepts --order 5 to 7. Without --order and --limit the default is --modulator crfb-dsd64-h144 at --rate 64, crfb-dsd128-h144 at --rate 128 and crfb-dsd256-h140 at --rate 256.
The default gain leaves 6 dB of headroom: PCM true peaks up to +6 dBTP and DSD up to 100 % modulation are not limited. A higher --gain is louder; samples above the limit are then limited and counted.
The modulator's noise-shaping zeros lie over 0-20 kHz (1 kHz SINAD at -3 dB SACD, 64-bit float input, order 6: 118.2, 157.1 and
195.8 dB at DSD64, DSD128 and DSD256; 188.0 dB at DSD256 from a 32-bit source).
--modulator picks the modulator (default crfb, at --rate 64 crfb-dsd64-h144, at --rate 128 crfb-dsd128-h144, at --rate 256 crfb-dsd256-h140; all but crfb ignore --order; crfb-dsd64-h144 is DSD64 only, crfb-dsd128-h144 DSD128 only, crfb-dsd256-h140 DSD256 only; crfb-dsd64-o8, DSD64 only, has less noise in the audio band and more from 20 to 50 kHz; search4-n9, DSD64 and DSD128 only, has less noise up to 100 kHz and is slower; DSD output only; --list-modulators). --bound selects how input above --limit is held before every modulator but second-order (clip, the default, except search4-n9, crfb-dsd64-o8, crfb-dsd128-h144, crfb-dsd256-h140 and, from input above 48 kHz, crfb-dsd64-h144, where it is soft; hard, a short pullback ceiling; soft, a smooth gain-reduction limiter; a channel that stays within ±limit is byte-identical in all three, while after an excursion in-range samples are also reduced during hold and release). --filter picks the audio-band filter (default linear: minimum phase, an apodizing filter, or a very long sinc; DSD output only, see https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/user-guide.md#filter-presets). --preset reads a small settings file (lines key = value: rate, filter, order, gain, limit; # starts a comment) or a built-in one (compact, reference, minimum-phase, apodizing, long-sinc); options on the command line override it, and --rate is then optional.
DSD64 input is decimated with a 140 dB Kaiser filter; --cutoff selects dsd2pcm's
filters instead (the PCM-output filters; PCM output default 40). gen levels are dB re 0 dB SACD for DSD (at most +3.1, the Super Audio CD peak level; above 0 a second-order modulator makes the tone, with more noise in the audio band) and
dBFS for WAV. With --out-dir, every IN is converted to DIR/<name>.<format> (default dsf,
wav for PCM rates), --jobs files at a time (default: CPU threads / 4); --suffix TEXT goes
between the name and the extension; --json prints one JSON object per line on stdout: a
progress event (input, percent) every 5 % and a done event per file (input, output, ok,
error; for a converted file also samples, limited, clipped, resets, clamped and warning).
--room FILE applies a room-correction filter before the modulator (DSD output): an impulse
response as REW, Acourate or rePhase export it (WAV or FLAC, up to 131072 taps), mono for every
channel or one channel per channel of the music; or repeat --room, one mono file per channel in
channel order. Its sample rate must be 44.1, 88.2, 176.4 or 352.8 kHz and at or above the
input's (48 kHz family: after the resampling to 44.1 kHz family); a rate that fits is applied
there, any other is refused. Its delay (the position of the largest value; of several channels,
the smallest) is removed. --format sets the
container regardless of OUT's name. --tag (repeatable) writes an ID3v2 tag into DSF output,
replacing the source's: title, artist, album, albumartist, track, disc, date, genre,
composer, comment, or any other key (stored as a user text frame). An OUT that exists
is never replaced unless --overwrite is given: the command is refused with exit status 2 before
anything is written (--no-overwrite says the same and is accepted). The input is never
replaced, with or without --overwrite (same file, hard link or symlink); that holds for --room
and --preset files too. With --out-dir the same holds for every DIR/<name>.<format>.
`dsd-upsample --rate 256 *.dsf` with two files names the second as OUT: use --out-dir DIR. gen
follows the same rule. -- ends the options: every later argument is a file
name, even one starting with -. --salvage converts as much audio as can be read from a damaged
input instead of refusing it: an input that ends before the length its header declares is
converted up to its last good data (FLAC: up to the first frame that fails its checks; DSF in
whole blocks, others to within a few hundred samples). Every gap is reported on stderr (position,
length, reason) and, with --json, in the done event (damaged, gaps); exit status 3 says the
file was converted with damage. Formats without checksums (DSF, DFF, WAV) show no damage in the
middle of the data. --salvage-note (DSF output) also writes a `salvage` note into the tag of a
damaged file: gap count, missing samples and the first gap; a tag carried over from a DSF input is kept
as it is, without the note. --help (-h) prints this text, --version (-V) the version, --list-filters and
--list-modulators the registered filters and modulators (name, description).

Exit status: 0 success, 1 a conversion or I/O error (in batch mode: any file failed),
2 a usage error (the command line is invalid; nothing was converted), 3 converted with
--salvage, but the input was damaged and has gaps (in batch mode: no file failed, at least one has
gaps), 130 interrupted
(Ctrl-C before every conversion finished; unfinished outputs are removed).";

/// A conversion error, with the input's name as in batch mode: [`Fail::Interrupted`] if Ctrl-C
/// cancelled it.
fn run_error(inp: &Path, e: dsd_upsample::Error) -> Fail {
    if dsd_upsample::is_cancelled(&e) {
        Fail::Interrupted
    } else {
        let hint = if inp.to_string_lossy().contains(['*', '?']) && inp.symlink_metadata().is_err()
        {
            " (this shell did not expand the wildcard: name the files, or on Windows use PowerShell's Get-ChildItem)"
        } else {
            ""
        };
        Fail::Run(format!("{}: {e}{hint}", shown(inp)))
    }
}

/// Writes `text` to stdout. A reader that has closed the pipe (`dsd-upsample --help | head -1`) has
/// what it wanted, so that is a success; any other failure, such as a full disk, is an I/O error.
fn print_text(text: &str) -> ExitCode {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
            eprintln!("dsd-upsample: standard output: {e}");
            ExitCode::from(1)
        }
        _ => ExitCode::SUCCESS,
    }
}

/// Set by Ctrl-C (or SIGTERM/SIGHUP): conversions stop through their progress callbacks,
/// which removes their temporary files.
static CANCEL: AtomicBool = AtomicBool::new(false);

/// Set when every conversion has ended: a Ctrl-C after that changes nothing.
static FINISHED: AtomicBool = AtomicBool::new(false);

fn cancelled() -> bool {
    CANCEL.load(Ordering::Relaxed)
}

/// The first Ctrl-C cancels cleanly; a second one quits at once with status 130 (a temporary
/// `.dsd-upsample-XXXXXX.part` file may then stay behind). Also SIGTERM and, on Unix, SIGHUP.
fn install_cancel_handler() {
    use signal_hook::consts::{SIGINT, SIGTERM};
    static SIGNALS: AtomicUsize = AtomicUsize::new(0);
    #[cfg(unix)]
    let signals = [SIGINT, SIGTERM, signal_hook::consts::SIGHUP];
    #[cfg(not(unix))]
    let signals = [SIGINT, SIGTERM];
    for sig in signals {
        // Without a handler (registration can fail), the signal keeps its default effect.
        //
        // SAFETY: the handler only does atomic operations and `low_level::exit`, which are
        // async-signal-safe.
        let _ = unsafe {
            signal_hook::low_level::register(sig, || {
                if FINISHED.load(Ordering::SeqCst) {
                    return;
                }
                if SIGNALS.fetch_add(1, Ordering::SeqCst) > 0 {
                    signal_hook::low_level::exit(130);
                }
                CANCEL.store(true, Ordering::SeqCst);
            })
        };
    }
}

/// The report of one conversion, as printed lines.
fn report(rep: &dsd_upsample::Report, secs: f64, bound: InputBound) -> String {
    let mut s = format!(
        "{} Hz -> {} Hz: {:.2} s of audio in {:.2} s, {:.2}x real time",
        rep.in_rate,
        rep.out_rate,
        rep.seconds,
        secs,
        rep.seconds / secs.max(1e-9)
    );
    for (c, k) in rep.counters.iter().enumerate() {
        s += &format!(
            "\n  channel {c}: limited {} clipped {} resets {}",
            k.limited, k.clipped, k.resets
        );
    }
    if let Some(l) = limited_line(limited_total(rep), limited_of(rep), bound) {
        s += &format!("\n  {l}");
    }
    if !rep.pcm_clipped.is_empty() {
        s += &format!(
            "\n  samples clamped to 24 bits per channel: {:?}",
            rep.pcm_clipped
        );
    }
    s
}

/// Salvage mode: one line per gap, naming the position, length and reason (input samples and
/// seconds). Empty if the input was whole.
fn gap_lines(rep: &dsd_upsample::Report) -> Vec<String> {
    let rate = f64::from(rep.in_rate.max(1));
    rep.gaps
        .iter()
        .map(|g| {
            format!(
                "gap at sample {} ({:.3} s), {} samples ({:.3} s) missing: {}",
                g.position,
                g.position as f64 / rate,
                g.length,
                g.length as f64 / rate,
                g.reason.as_str()
            )
        })
        .collect()
}

/// Samples limited before the modulator, all channels together.
fn limited_total(rep: &dsd_upsample::Report) -> u64 {
    rep.counters.iter().map(|k| k.limited).sum()
}

/// Samples that went through the limiter, all channels together.
fn limited_of(rep: &dsd_upsample::Report) -> u64 {
    rep.out_samples * rep.counters.len() as u64
}

/// The summary line for limited samples: their count and share. `None` when nothing was
/// limited, so that every limited sample shows in the normal output, however few.
fn limited_line(limited: u64, of: u64, bound: InputBound) -> Option<String> {
    if limited == 0 {
        return None;
    }
    let pct = 100.0 * limited as f64 / of.max(1) as f64;
    // small shares keep two significant digits
    let pct = if pct >= 0.01 {
        format!("{pct:.2}")
    } else {
        format!("{pct:.1e}")
    };
    let what = if bound == InputBound::Clip {
        "were above the input limit"
    } else {
        "were limited (above the input limit or held after an excursion)"
    };
    Some(format!(
        "limited: {limited} of {of} samples ({pct} %) {what}; a lower --gain avoids it"
    ))
}

/// Share of a channel's samples limited before the modulator at or above which the report
/// warns.
const LIMITED_WARN_SHARE: f64 = 0.01;
/// Input mean (fraction of full scale) at or above which the warning names a DC offset as
/// the likely cause.
const DC_WARN: f64 = 0.1;

/// A warning when a large share of the samples was limited, with the likely cause.
fn limit_warning(rep: &dsd_upsample::Report) -> Option<String> {
    let n = rep.out_samples.max(1) as f64;
    let shares: Vec<f64> = rep.counters.iter().map(|c| c.limited as f64 / n).collect();
    let worst = shares.iter().copied().fold(0.0, f64::max);
    if worst < LIMITED_WARN_SHARE {
        return None;
    }
    let per: Vec<String> = shares
        .iter()
        .enumerate()
        .map(|(c, v)| format!("channel {c} {:.1} %", 100.0 * v))
        .collect();
    let mut w = format!(
        "{:.1} % of the samples were limited before the modulator ({})",
        100.0 * worst,
        per.join(", ")
    );
    let dc = rep
        .input_mean
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .filter(|(_, m)| m.abs() >= DC_WARN);
    match dc {
        Some((c, m)) => {
            w += &format!(
                "; the source has a DC offset (mean {m:+.2} of full scale on channel {c}), \
                 which uses up the modulator's headroom; check the source, or lower --gain"
            )
        }
        None => w += "; the source is loud for the modulator's input limit; lower --gain",
    }
    Some(w)
}

/// Size of the audio data above which some players and file systems cannot take the file.
const LARGE_FILE_BYTES: u64 = 1 << 32;

/// A warning when the DSD audio of an output is larger than 4 GiB (`samples` per channel,
/// one bit each): DSF and DFF hold it, but readers with 32-bit offsets and FAT32 media do not.
fn size_warning(samples: u64, channels: usize) -> Option<String> {
    let bytes = (u128::from(samples) / 8) * channels as u128;
    (bytes > u128::from(LARGE_FILE_BYTES)).then(|| {
        format!(
            "the output holds {:.1} GiB of audio; some players and file systems (FAT32) \
             cannot read a file over 4 GiB",
            bytes as f64 / f64::from(1u32 << 30)
        )
    })
}

/// [`size_warning`] for a finished conversion (DSD output only).
fn report_size_warning(rep: &dsd_upsample::Report, output: Output) -> Option<String> {
    match output {
        Output::Dsd { .. } => size_warning(rep.out_samples, rep.counters.len()),
        Output::Pcm(_) => None,
        _ => None,
    }
}

/// The fields a done event adds for a converted file.
fn done_fields(rep: &dsd_upsample::Report) -> Vec<(&'static str, J<'static>)> {
    let mut total = dsd_upsample::modulator::Counters::default();
    for c in &rep.counters {
        total.add(c);
    }
    vec![
        ("samples", J::N(rep.out_samples)),
        ("limited", J::N(total.limited)),
        ("clipped", J::N(total.clipped)),
        ("resets", J::N(total.resets)),
        ("clamped", J::N(rep.pcm_clipped.iter().sum())),
    ]
}

/// Reads the `--room` filter files into the options and says what was read, on stderr.
fn load_room(a: &Args, o: &mut Options) -> Result<(), Fail> {
    let files = a.rooms();
    if files.is_empty() {
        return Ok(());
    }
    let room = match files[..] {
        [one] => Room::from_file(one),
        _ => Room::from_files(&files),
    }
    .map_err(|e| Fail::Run(format!("--room: {e}")))?;
    eprintln!(
        "room filter: {} taps at {} Hz, {} channel(s), delay {} samples removed, peak gain {:+.1} dB \
         (a gain above 0 dB can be limited: lower --gain by that much to avoid it)",
        room.len(),
        room.rate(),
        room.channels(),
        room.delay(),
        room.peak_gain_db()
    );
    o.room = Some(std::sync::Arc::new(room));
    Ok(())
}

/// The preset named by `--preset`: a built-in name, else a file (at most
/// [`PRESET_MAX_BYTES`], a regular file).
fn load_preset(a: &Args) -> Result<Option<Preset>, Fail> {
    use std::io::Read;
    let Some(v) = a.get_os("preset") else {
        return Ok(None);
    };
    if let Some(p) = v.to_str().and_then(builtin_preset) {
        return Ok(Some(p));
    }
    let path = Path::new(v);
    let shown_path = shown(path);
    let bad = |m: String| usage(format!("--preset {shown_path}: {m}"));
    let file = std::fs::File::open(path).map_err(|e| {
        let names: Vec<&str> = BUILTIN_PRESETS.iter().map(|b| b.0).collect();
        bad(format!(
            "{e} (not a file; built-in presets: {})",
            names.join(", ")
        ))
    })?;
    let meta = file.metadata().map_err(|e| bad(e.to_string()))?;
    if !meta.is_file() {
        return Err(bad("not a regular file".into()));
    }
    let mut text = String::new();
    file.take(PRESET_MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| bad(e.to_string()))?;
    if text.len() as u64 > PRESET_MAX_BYTES {
        return Err(bad(format!("larger than {PRESET_MAX_BYTES} bytes")));
    }
    parse_preset(&text).map(Some).map_err(bad)
}

/// The settings for the input `inp` ([`for_input`]). An input that cannot be opened here is
/// refused, or salvaged, by the conversion itself.
fn options_for(a: &Args, o: &Options, inp: &Path) -> Options {
    let rate = match dsd_upsample::io::open_input(inp) {
        Ok(dsd_upsample::io::Input::Pcm(r)) => Some(r.info().sample_rate),
        _ => None,
    };
    for_input(a, o, rate)
}

fn run_convert(a: &Args) -> Result<(), Fail> {
    let preset = load_preset(a)?;
    let mut o = options_with(a, preset.as_ref())?;
    load_room(a, &mut o)?;
    let format = match a.get("format") {
        None => None,
        Some("dsf") => Some(Container::Dsf),
        Some("dff") => Some(Container::Dff),
        Some("wav") => Some(Container::Wav),
        Some(f) => return Err(usage(format!("--format {f}: dsf, dff or wav"))),
    };
    if a.get_os("out-dir").is_some() {
        return run_batch(a, &o);
    }
    if a.get("jobs").is_some() || a.get_os("suffix").is_some() || a.flag("--json") {
        return Err(usage("--jobs, --suffix and --json need --out-dir"));
    }
    let [inp, out] = &a.pos[..] else {
        return Err(usage("need IN and OUT"));
    };
    let container = match format {
        Some(c) => c,
        None => Container::from_path(out).map_err(|e| usage(e.to_string()))?,
    };
    match (container, o.output) {
        (Container::Wav, Output::Dsd { .. }) => {
            return Err(usage("DSD output needs a .dsf or .dff file (or --format)"))
        }
        (Container::Dsf | Container::Dff, Output::Pcm(_)) => {
            return Err(usage("PCM output needs a .wav file (or --format wav)"))
        }
        _ => {}
    }
    if !a.tags.is_empty() && container != Container::Dsf {
        return Err(usage("--tag is for DSF output only"));
    }
    if same_file(inp, out) {
        return Err(usage(format!("output {} is the input file", shown(out))));
    }
    refuse_support_file(a, out)?;
    let overwrite = overwrite_asked(a)?;
    if !overwrite {
        refuse_existing(out, Where::Single)?;
    }
    let mut file = FileOutput::default();
    file.container = format;
    file.tags = a.tags.clone();
    file.no_overwrite = !overwrite;
    file.salvage_note = a.flag("--salvage-note");
    let t = Instant::now();
    let o = options_for(a, &o, inp);
    let rep = convert_file_to(
        inp,
        out,
        &o,
        &file,
        &mut dsd_upsample::dsd2pcm::prodash::progress::Discard,
        &CANCEL,
    )
    .map_err(|e| run_error(inp, e))?;
    eprintln!("{}", report(&rep, t.elapsed().as_secs_f64(), o.input_bound));
    if let Some(w) = limit_warning(&rep) {
        eprintln!("dsd-upsample: warning: {w}");
    }
    if let Some(w) = report_size_warning(&rep, o.output) {
        eprintln!("dsd-upsample: warning: {w}");
    }
    if rep.damaged() {
        eprintln!("dsd-upsample: warning: the input is damaged; converted with gaps:");
        for l in gap_lines(&rep) {
            eprintln!("  {l}");
        }
        return Err(Fail::Damaged);
    }
    Ok(())
}

/// A JSON value for [`emit_json`].
enum J<'a> {
    S(&'a str),
    T(&'a str),
    /// The gaps of a damaged input.
    G(&'a [dsd_upsample::Gap]),
    P(&'a Path),
    N(u64),
    B(bool),
}

impl serde::Serialize for J<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        match self {
            J::S(v) | J::T(v) => s.serialize_str(v),
            // Paths that aren't valid UTF-8 are shown lossily.
            J::P(p) => s.serialize_str(&p.to_string_lossy()),
            J::N(n) => s.serialize_u64(*n),
            J::B(b) => s.serialize_bool(*b),
            J::G(gaps) => {
                let mut seq = s.serialize_seq(Some(gaps.len()))?;
                for g in *gaps {
                    seq.serialize_element(&GapJson(g))?;
                }
                seq.end()
            }
        }
    }
}

/// One gap as `{"position":..,"length":..,"reason":".."}`.
struct GapJson<'a>(&'a dsd_upsample::Gap);

impl serde::Serialize for GapJson<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(3))?;
        m.serialize_entry("position", &self.0.position)?;
        m.serialize_entry("length", &self.0.length)?;
        m.serialize_entry("reason", self.0.reason.as_str())?;
        m.end()
    }
}

/// The fields of one line, in the order given.
struct Line<'a>(&'a [(&'a str, J<'a>)]);

impl serde::Serialize for Line<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

/// Prints one JSON object as a line on stdout (one write, so lines from several workers
/// don't interleave).
fn emit_json(fields: &[(&str, J<'_>)]) {
    use std::io::Write;
    let mut line = serde_json::to_string(&Line(fields)).unwrap_or_default();
    line.push('\n');
    let _ = std::io::stdout().lock().write_all(line.as_bytes());
}

/// Whether the command line asks for existing outputs to be replaced. `--no-overwrite` is
/// the default and stays accepted; both together contradict each other.
fn overwrite_asked(a: &Args) -> Result<bool, Fail> {
    if a.flag("--overwrite") && a.flag("--no-overwrite") {
        return Err(usage(
            "--overwrite and --no-overwrite contradict each other",
        ));
    }
    Ok(a.flag("--overwrite"))
}

/// Where an output that exists was named, for the message.
#[derive(Clone, Copy)]
enum Where {
    Single,
    Dir,
    Gen,
}

/// Refuses an output that exists (a file, a directory, a symlink even if dangling), before
/// anything is opened for writing; a usage error (exit status 2).
fn refuse_existing(out: &Path, w: Where) -> Result<(), Fail> {
    if out.symlink_metadata().is_err() {
        return Ok(());
    }
    let o = shown(out);
    Err(usage(match w {
        Where::Single => format!(
            "{o} exists and would be replaced; nothing was changed. If a wildcard such as *.dsf \
             matched several files, the last one was taken as OUT: to convert several files use \
             'dsd-upsample IN... --out-dir DIR --rate ...'. To replace {o} on purpose, add --overwrite"
        ),
        Where::Dir => format!(
            "{o} exists and would be replaced; nothing was converted. Use another --out-dir or \
             --suffix, or add --overwrite to replace the files that exist"
        ),
        Where::Gen => format!(
            "{o} exists and would be replaced; nothing was changed. To replace it on purpose, add \
             --overwrite"
        ),
    }))
}

/// Refuses an output that is a `--room` or `--preset` file, with or without `--overwrite`.
fn refuse_support_file(a: &Args, out: &Path) -> Result<(), Fail> {
    let mut files: Vec<&Path> = a.rooms();
    if let Some(p) = a.get_os("preset") {
        files.push(Path::new(p));
    }
    match files.iter().find(|f| same_file(f, out)) {
        Some(f) => Err(usage(format!(
            "output {} is the file {}; it is never replaced",
            shown(out),
            shown(f)
        ))),
        None => Ok(()),
    }
}

/// Whether `a` and `b` name the same existing file: the same path, a symlink or a hard
/// link (device and inode on Unix, volume serial number and file index on Windows).
fn same_file(a: &Path, b: &Path) -> bool {
    same_file::is_same_file(a, b).unwrap_or(false)
}

/// Converts every input into `--out-dir`, `--jobs` files at a time.
fn run_batch(a: &Args, o: &Options) -> Result<(), Fail> {
    if !a.tags.is_empty() {
        return Err(usage("--tag is for single files, not --out-dir"));
    }
    let dir = PathBuf::from(a.get_os("out-dir").unwrap_or_default());
    if !dir.is_dir() {
        return Err(usage(format!("--out-dir {}: not a directory", shown(&dir))));
    }
    if a.pos.is_empty() {
        return Err(usage("need at least one IN"));
    }
    let ext = match (a.get("format"), o.output) {
        (None, Output::Dsd { .. }) => "dsf",
        (None, Output::Pcm(_)) => "wav",
        (Some(f @ ("dsf" | "dff")), Output::Dsd { .. }) => f,
        (Some("wav"), Output::Pcm(_)) => "wav",
        (Some(f), _) => return Err(usage(format!("--format {f} does not fit --rate"))),
        (None, _) => return Err(usage("unsupported output kind")),
    };
    let mut jobs: Vec<(PathBuf, PathBuf)> = Vec::new();
    for inp in &a.pos {
        let stem = inp
            .file_stem()
            .ok_or_else(|| usage(format!("{}: no file name", shown(inp))))?;
        let suffix = a.get_os("suffix").unwrap_or_default();
        if suffix.to_string_lossy().contains(['/', '\\']) {
            return Err(usage("--suffix may not contain a path separator"));
        }
        let mut name = stem.to_os_string();
        name.push(suffix);
        name.push(".");
        name.push(ext);
        let out = dir.join(name);
        // Case-insensitive: on macOS and Windows, A.dsf and a.dsf are one file.
        let key = out.to_string_lossy().to_lowercase();
        if jobs
            .iter()
            .any(|(_, o)| o.to_string_lossy().to_lowercase() == key)
        {
            return Err(usage(format!(
                "two inputs would both write {}; convert them separately",
                shown(&out)
            )));
        }
        jobs.push((inp.clone(), out));
    }
    // No job may write a file that is any job's input.
    for (_, out) in &jobs {
        if let Some(inp) = a.pos.iter().find(|i| same_file(i, out)) {
            return Err(usage(format!(
                "{} would overwrite the input {}",
                shown(out),
                shown(inp)
            )));
        }
    }
    let overwrite = overwrite_asked(a)?;
    for (_, out) in &jobs {
        refuse_support_file(a, out)?;
    }
    if !overwrite {
        for (_, out) in &jobs {
            refuse_existing(out, Where::Dir)?;
        }
    }
    let json = a.flag("--json");
    let opts_salvage = o.salvage;
    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get());
    let workers = a.num("jobs", (cpus / 4).max(1))?.clamp(1, jobs.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failed = std::sync::atomic::AtomicUsize::new(0);
    let stopped = std::sync::atomic::AtomicUsize::new(0);
    let converted = std::sync::atomic::AtomicUsize::new(0);
    let damaged = std::sync::atomic::AtomicUsize::new(0);
    // limited samples, samples, files with limited samples, and the bound the total line names:
    // the inputs' own, or the first other than `clip` among those with limited samples
    let limited = std::sync::Mutex::new((0u64, 0u64, 0usize, o.input_bound));
    let audio = std::sync::Mutex::new(0.0f64);
    let t = Instant::now();
    std::thread::scope(|s| {
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            handles.push(s.spawn(|| loop {
                if cancelled() {
                    break;
                }
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((inp, out)) = jobs.get(i) else { break };
                let t = Instant::now();
                let mut file = FileOutput::default();
                file.no_overwrite = !overwrite;
                file.salvage_note = a.flag("--salvage-note");
                let last = std::sync::atomic::AtomicU64::new(0);
                let mut tick = FnProgress::new(&CANCEL, |done: u64, total: u64| {
                    let pct = (done * 100).checked_div(total).unwrap_or(100);
                    let seen = last.load(Ordering::Relaxed);
                    if json && pct >= seen + 5 {
                        let now = pct - pct % 5;
                        last.store(now, Ordering::Relaxed);
                        emit_json(&[
                            ("event", J::S("progress")),
                            ("input", J::P(inp)),
                            ("percent", J::N(now)),
                        ]);
                    }
                    true
                });
                let o = &options_for(a, o, inp);
                match convert_file_to(inp, out, o, &file, &mut tick, &CANCEL) {
                    Ok(rep) => {
                        converted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        *audio.lock().expect("lock") += rep.seconds;
                        {
                            let mut l = limited.lock().expect("lock");
                            l.0 += limited_total(&rep);
                            l.1 += limited_of(&rep);
                            if limited_total(&rep) > 0 {
                                l.2 += 1;
                                if l.3 == InputBound::Clip {
                                    l.3 = o.input_bound;
                                }
                            }
                        }
                        let warning = limit_warning(&rep);
                        if rep.damaged() {
                            damaged.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                        if json {
                            let mut f = vec![
                                ("event", J::S("done")),
                                ("input", J::P(inp)),
                                ("output", J::P(out)),
                                ("ok", J::B(true)),
                            ];
                            f.extend(done_fields(&rep));
                            if opts_salvage {
                                f.push(("damaged", J::B(rep.damaged())));
                                f.push(("gaps", J::G(&rep.gaps)));
                            }
                            if let Some(w) = &warning {
                                f.push(("warning", J::T(w)));
                            }
                            emit_json(&f);
                        }
                        eprintln!(
                            "{} -> {}: {}",
                            shown(inp),
                            shown(out),
                            report(&rep, t.elapsed().as_secs_f64(), o.input_bound)
                        );
                        if let Some(w) = &warning {
                            eprintln!("{}: warning: {w}", shown(inp));
                        }
                        if let Some(w) = report_size_warning(&rep, o.output) {
                            eprintln!("{}: warning: {w}", shown(out));
                        }
                        for l in gap_lines(&rep) {
                            eprintln!("{}: warning: damaged input, {l}", shown(inp));
                        }
                    }
                    Err(e) => {
                        if dsd_upsample::is_cancelled(&e) {
                            stopped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        } else {
                            failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                        if json {
                            emit_json(&[
                                ("event", J::S("done")),
                                ("input", J::P(inp)),
                                ("output", J::P(out)),
                                ("ok", J::B(false)),
                                ("error", J::T(&e.to_string())),
                            ]);
                        }
                        eprintln!("{}: {}", shown(inp), printable(&e.to_string()));
                    }
                }
            }));
        }
        // The scope waits for each worker's closure; joining also waits for the threads
        // themselves, so none is still exiting when the summary is printed.
        for h in handles {
            h.join().expect("batch worker panicked");
        }
    });
    let secs = t.elapsed().as_secs_f64();
    let audio = *audio.lock().expect("lock");
    let failed = failed.into_inner();
    let converted = converted.into_inner();
    let damaged = damaged.into_inner();
    let stopped = stopped.into_inner();
    eprintln!(
        "{} of {} files converted, {:.1} s of audio in {:.2} s, {:.2}x real time ({workers} at a time)",
        converted,
        jobs.len(),
        audio,
        secs,
        audio / secs.max(1e-9)
    );
    let (lim, of, files, bound) = *limited.lock().expect("lock");
    if let Some(l) = limited_line(lim, of, bound) {
        eprintln!("{l} ({files} of {converted} converted files)");
    }
    // Interrupted only if Ctrl-C stopped a conversion or kept one from starting; a Ctrl-C
    // after every file ended changes nothing.
    if stopped > 0 || converted + failed < jobs.len() {
        return Err(Fail::Interrupted);
    }
    if failed > 0 {
        return Err(Fail::Run(format!("{failed} file(s) failed")));
    }
    if damaged > 0 {
        eprintln!("{damaged} of {converted} converted files were damaged and have gaps");
        return Err(Fail::Damaged);
    }
    Ok(())
}

fn run_gen(a: &Args) -> Result<(), Fail> {
    let [out] = &a.pos[..] else {
        return Err(usage("gen needs OUT"));
    };
    let overwrite = overwrite_asked(a)?;
    if !overwrite {
        refuse_existing(out, Where::Gen)?;
    }
    let s = Sine {
        freq: a.num("freq", 1000u32)?,
        level_db: a.num("level", -6.0f64)?,
        seconds: a.num("seconds", 5.0f64)?,
        channels: a.num("channels", 2u16)?,
    };
    let is_wav = Path::new(out)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
    let r = if is_wav {
        if a.get("rate").is_some() {
            return Err(usage(
                "--rate is for DSF and DFF test tones; use --fs for WAV",
            ));
        }
        let fmt = match a.get("bits").unwrap_or("24") {
            "16" => WavFormat::I16,
            "24" => WavFormat::I24,
            "32" => WavFormat::I32,
            "f32" => WavFormat::F32,
            "f64" => WavFormat::F64,
            v => return Err(usage(format!("bits {v}: 16, 24, 32, f32 or f64"))),
        };
        testsignal::write_wav_file(out, a.num("fs", 44_100u32)?, fmt, &s, !overwrite)
    } else {
        if a.get("fs").is_some() || a.get("bits").is_some() {
            return Err(usage("--fs and --bits are for WAV test tones (OUT.wav)"));
        }
        testsignal::write_dsd_file(out, a.num("rate", 64u32)?, &s, !overwrite)
    };
    r.map_err(|e| Fail::Run(e.to_string()))
}

/// Runs the command line (without the program name); `--help` and `--version` are handled
/// by the caller.
fn run(args: &[OsString]) -> Result<(), Fail> {
    if args.first().is_some_and(|a| a == "gen") {
        split(&args[1..], true).and_then(|a| run_gen(&a))
    } else {
        split(args, false).and_then(|a| run_convert(&a))
    }
}

fn main() -> ExitCode {
    // OsString: a path that isn't valid UTF-8 is a valid path.
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // --version and --help win over everything else before `--`, as packagers' checks
    // expect.
    if before_end(&args).any(|a| a == "--version" || a == "-V") {
        return print_text(&format!("dsd-upsample {}\n", env!("CARGO_PKG_VERSION")));
    }
    for (flag, list) in [
        ("--list-filters", dsd_upsample::registry::filters()),
        ("--list-modulators", dsd_upsample::registry::modulators()),
    ] {
        if before_end(&args).any(|a| a == flag) {
            let lines = list
                .iter()
                .map(|e| format!("{}\t{}\n", e.name, e.description));
            return print_text(&lines.collect::<String>());
        }
    }
    if before_end(&args).any(|a| a == "--help" || a == "-h") {
        return print_text(&format!("{USAGE}\n"));
    }
    if args.first().is_none_or(|a| a != "gen") {
        install_cancel_handler();
    }
    let res = run(&args);
    FINISHED.store(true, Ordering::SeqCst);
    finish(res)
}

/// Reports the outcome on stderr and gives the exit status. Ctrl-C counts only when it
/// stopped a conversion ([`Fail::Interrupted`]), not when it came after the work ended.
fn finish(res: Result<(), Fail>) -> ExitCode {
    let Err(f) = res else {
        return ExitCode::SUCCESS;
    };
    match &f {
        // already reported with the gaps
        Fail::Damaged => {}
        Fail::Usage(e) => {
            eprintln!(
                "dsd-upsample: {}\nTry 'dsd-upsample --help' for the options.",
                printable(e)
            )
        }
        Fail::Run(e) => eprintln!("dsd-upsample: {}", printable(e)),
        Fail::Interrupted => {
            eprintln!("dsd-upsample: interrupted; unfinished outputs were removed")
        }
    }
    ExitCode::from(f.code())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    /// Ctrl-C decides the exit status only when it stopped a conversion. One test, because
    /// it sets the process-wide cancel flag.
    #[test]
    fn ctrl_c_counts_only_while_converting() {
        let _guard = tempfile::tempdir().unwrap();
        let d = _guard.path().to_path_buf();
        std::fs::create_dir_all(&d).unwrap();
        let inp = d.join("in.dsf");
        let s = Sine {
            freq: 1000,
            level_db: -6.0,
            seconds: 0.05,
            channels: 1,
        };
        testsignal::write_dsd(&inp, 64, &s).unwrap();
        let (i, o) = (inp.to_str().unwrap(), d.join("out.dsf"));
        let o = o.to_str().unwrap();
        let outdir = d.join("batch");
        std::fs::create_dir(&outdir).unwrap();
        let single = os(&[i, o, "--rate", "128", "--overwrite"]);
        let batch = os(&[
            i,
            "--out-dir",
            outdir.to_str().unwrap(),
            "--rate",
            "128",
            "--overwrite",
        ]);
        for args in [&single, &batch] {
            // every conversion ended before the Ctrl-C: success
            CANCEL.store(false, Ordering::SeqCst);
            let res = run(args);
            CANCEL.store(true, Ordering::SeqCst);
            assert!(res.is_ok(), "{args:?}: {res:?}");
            assert_eq!(finish(res), ExitCode::SUCCESS);
            // a Ctrl-C before or during the conversion: interrupted (130)
            let res = run(args);
            assert!(matches!(res, Err(Fail::Interrupted)), "{args:?}: {res:?}");
            assert_eq!(finish(res), ExitCode::from(130));
        }
        CANCEL.store(false, Ordering::SeqCst);
    }

    /// The large-file warning starts above 4 GiB of DSD audio: 6.3 minutes of stereo DSD1024.
    #[test]
    fn size_warning_above_4_gib() {
        let per_second = 44_100u64 * 1024;
        assert_eq!(size_warning(per_second * 60 * 6, 2), None);
        assert_eq!(size_warning(8 * (1u64 << 31), 2), None); // exactly 4 GiB
        let w = size_warning(per_second * 60 * 7, 2).expect("over 4 GiB");
        assert!(w.starts_with("the output holds 4.4 GiB"), "{w}");
        assert!(size_warning(u64::MAX, 6).is_some());
        // DSD256 stereo reaches it after 25.3 minutes
        assert_eq!(size_warning(44_100 * 256 * 60 * 25, 2), None);
        assert!(size_warning(44_100 * 256 * 60 * 26, 2).is_some());
    }

    /// Exit statuses of the failure kinds.
    #[test]
    fn exit_codes() {
        assert_eq!(Fail::Usage(String::new()).code(), 2);
        assert_eq!(Fail::Run(String::new()).code(), 1);
        assert_eq!(Fail::Interrupted.code(), 130);
        assert_eq!(Fail::Damaged.code(), 3);
    }
}
