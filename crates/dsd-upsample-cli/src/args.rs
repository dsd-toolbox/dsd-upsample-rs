// SPDX-License-Identifier: MIT OR Apache-2.0
//! Argument parsing: splitting the command line (clap) and reading the conversion options.
//! No files are touched here.

use clap::{value_parser, Arg, ArgAction, Command};
use dsd_upsample::dsd2pcm::decimator::{Cutoff, PcmRate};
use dsd_upsample::{FilterPreset, ModulatorKind, Options, Output};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// Why the tool stops early, with its exit status.
#[derive(Debug)]
pub(crate) enum Fail {
    /// The command line is invalid (exit status 2); nothing was converted.
    Usage(String),
    /// A conversion or I/O error (exit status 1).
    Run(String),
    /// Ctrl-C stopped a conversion before it finished (exit status 130).
    Interrupted,
    /// Salvage mode converted a damaged input, leaving gaps (exit status 3). The report has
    /// been printed already.
    Damaged,
}

impl Fail {
    pub(crate) fn code(&self) -> u8 {
        match self {
            Fail::Usage(_) => 2,
            Fail::Run(_) => 1,
            Fail::Interrupted => 130,
            Fail::Damaged => 3,
        }
    }
}

pub(crate) fn usage(msg: impl Into<String>) -> Fail {
    Fail::Usage(msg.into())
}

pub(crate) struct Args {
    pub(crate) pos: Vec<PathBuf>,
    pub(crate) kv: Vec<(String, String)>,
    /// Options whose values are paths or parts of file names, kept as given (they need
    /// not be UTF-8).
    pub(crate) os_kv: Vec<(String, OsString)>,
    pub(crate) tags: Vec<(String, String)>,
    pub(crate) flags: Vec<String>,
}

/// Options whose value is kept as an [`OsString`].
pub(crate) const OS_OPTIONS: [&str; 4] = ["out-dir", "suffix", "preset", "room"];

/// Options of a conversion that take a value (`--tag` among them).
pub(crate) const CONVERT_VALUES: [&str; 15] = [
    "rate",
    "order",
    "gain",
    "cutoff",
    "limit",
    "bound",
    "format",
    "tag",
    "out-dir",
    "jobs",
    "suffix",
    "filter",
    "preset",
    "room",
    "modulator",
];
/// Options of a conversion without a value.
pub(crate) const CONVERT_FLAGS: [&str; 7] = [
    "dither",
    "single-thread",
    "no-overwrite",
    "overwrite",
    "json",
    "salvage",
    "salvage-note",
];
/// Options of `gen` that take a value.
pub(crate) const GEN_VALUES: [&str; 7] =
    ["rate", "fs", "freq", "level", "seconds", "channels", "bits"];
/// Options of `gen` without a value.
pub(crate) const GEN_FLAGS: [&str; 2] = ["no-overwrite", "overwrite"];

/// The arguments before `--` (where `--help` and `--version` are looked for).
pub(crate) fn before_end(args: &[OsString]) -> impl Iterator<Item = &OsString> {
    args.iter().take_while(|a| *a != "--")
}

/// The clap command for a conversion or (`gen`) of the test signal generator. `--help`,
/// `--version` and the `--list-*` options are handled by `main` before this runs.
fn command(gen: bool) -> Command {
    let (values, flags): (&[&str], &[&str]) = if gen {
        (&GEN_VALUES, &GEN_FLAGS)
    } else {
        (&CONVERT_VALUES, &CONVERT_FLAGS)
    };
    let mut cmd = Command::new("dsd-upsample")
        .disable_help_flag(true)
        .disable_version_flag(true)
        .disable_help_subcommand(true)
        .arg(
            Arg::new("pos")
                .num_args(0..)
                .value_parser(value_parser!(OsString)),
        );
    for &k in values {
        cmd = cmd.arg(
            Arg::new(k)
                .long(k)
                .num_args(1)
                .allow_hyphen_values(true)
                .action(ArgAction::Append)
                .value_parser(value_parser!(OsString)),
        );
    }
    for &k in flags {
        cmd = cmd.arg(Arg::new(k).long(k).action(ArgAction::SetTrue));
    }
    cmd
}

/// Splits the arguments of a conversion or (`gen`) of the test signal generator with clap.
/// Arguments are [`OsString`]s: positional arguments (paths) and the values of
/// [`OS_OPTIONS`] need not be valid UTF-8; option names and other values must be. An
/// argument starting with `--` is an option; after a bare `--`, every argument is
/// positional. Options of the other mode and unknown options are usage errors.
pub(crate) fn split(args: &[OsString], gen: bool) -> Result<Args, Fail> {
    let m = command(gen)
        .try_get_matches_from(
            std::iter::once(OsString::from("dsd-upsample")).chain(args.iter().cloned()),
        )
        .map_err(|e| refusal(&e, gen))?;
    let utf8 = |what: &str, v: &OsString| -> Result<String, Fail> {
        v.to_str().map(str::to_string).ok_or_else(|| {
            usage(format!(
                "{what}: {} is not valid UTF-8",
                shown(Path::new(v))
            ))
        })
    };
    let mut a = Args {
        pos: m
            .get_many::<OsString>("pos")
            .into_iter()
            .flatten()
            .map(PathBuf::from)
            .collect(),
        kv: Vec::new(),
        os_kv: Vec::new(),
        tags: Vec::new(),
        flags: Vec::new(),
    };
    let (values, flags): (&[&str], &[&str]) = if gen {
        (&GEN_VALUES, &GEN_FLAGS)
    } else {
        (&CONVERT_VALUES, &CONVERT_FLAGS)
    };
    for &k in values {
        for v in m.get_many::<OsString>(k).into_iter().flatten() {
            if k == "tag" {
                let v = utf8("--tag", v)?;
                let (key, val) = v
                    .split_once('=')
                    .ok_or_else(|| usage(format!("--tag {v}: expected KEY=VALUE")))?;
                a.tags.push((key.to_string(), val.to_string()));
            } else if OS_OPTIONS.contains(&k) {
                a.os_kv.push((k.to_string(), v.clone()));
            } else {
                a.kv.push((k.to_string(), utf8(&format!("--{k}"), v)?));
            }
        }
    }
    for &k in flags {
        if m.get_flag(k) {
            a.flags.push(format!("--{k}"));
        }
    }
    Ok(a)
}

/// A refused command line as a usage error; options of the other mode are named as such.
fn refusal(e: &clap::Error, gen: bool) -> Fail {
    use clap::error::{ContextKind, ContextValue, ErrorKind};
    let arg = match e.get(ContextKind::InvalidArg) {
        Some(ContextValue::String(s)) => Some(s.clone()),
        _ => None,
    };
    if e.kind() == ErrorKind::UnknownArgument {
        if let Some(s) = arg {
            let k = s
                .split(['=', ' '])
                .next()
                .unwrap_or("")
                .trim_start_matches('-');
            if gen && (CONVERT_VALUES.contains(&k) || CONVERT_FLAGS.contains(&k)) {
                return usage(format!(
                    "--{k} is a conversion option; it does not apply to gen"
                ));
            }
            if !gen && GEN_VALUES.contains(&k) {
                return usage(format!(
                    "--{k} is a gen option (test signals); it does not apply to a conversion"
                ));
            }
            return usage(format!("unknown option {s}"));
        }
    }
    // clap's own text, without its trailing usage block and the "error: " prefix
    let text = e.render().to_string();
    let first = text.lines().next().unwrap_or("");
    usage(first.trim_start_matches("error: ").to_string())
}

impl Args {
    pub(crate) fn get(&self, k: &str) -> Option<&str> {
        self.kv
            .iter()
            .rev()
            .find(|(kk, _)| kk == k)
            .map(|(_, v)| v.as_str())
    }
    pub(crate) fn get_os(&self, k: &str) -> Option<&OsStr> {
        self.os_kv
            .iter()
            .rev()
            .find(|(kk, _)| kk == k)
            .map(|(_, v)| v.as_os_str())
    }
    /// The files of every `--room`, in the order given.
    pub(crate) fn rooms(&self) -> Vec<&Path> {
        self.os_kv
            .iter()
            .filter(|(k, _)| k == "room")
            .map(|(_, v)| Path::new(v))
            .collect()
    }
    pub(crate) fn num<T: std::str::FromStr>(&self, k: &str, default: T) -> Result<T, Fail> {
        match self.get(k) {
            None => Ok(default),
            Some(v) => v
                .parse()
                .map_err(|_| usage(format!("bad value for --{k}: {v}"))),
        }
    }
    pub(crate) fn flag(&self, f: &str) -> bool {
        self.flags.iter().any(|x| x == f)
    }
}

pub(crate) fn cutoff(a: &Args) -> Result<Option<Cutoff>, Fail> {
    Ok(match a.get("cutoff") {
        None => None,
        Some("30") => Some(Cutoff::Low),
        Some("40") => Some(Cutoff::Standard),
        Some("wide" | "80") => Some(Cutoff::Wide),
        Some(v) => return Err(usage(format!("cutoff {v}: 30, 40 or wide"))),
    })
}

/// Settings read from a preset (a built-in one or a file): every key is optional, and an
/// option on the command line wins over it.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Preset {
    pub(crate) rate: Option<String>,
    pub(crate) filter: Option<FilterPreset>,
    pub(crate) order: Option<usize>,
    pub(crate) gain: Option<f64>,
    pub(crate) limit: Option<f64>,
}

/// Largest preset file read, in bytes.
pub(crate) const PRESET_MAX_BYTES: u64 = 4096;

/// The built-in presets: name, one-line description, text (the preset file format).
pub(crate) const BUILTIN_PRESETS: [(&str, &str, &str); 5] = [
    (
        "compact",
        "DSD128, linear phase",
        "rate = 128\nfilter = linear\n",
    ),
    (
        "reference",
        "DSD256, linear phase",
        "rate = 256\nfilter = linear\n",
    ),
    (
        "minimum-phase",
        "DSD256, minimum phase",
        "rate = 256\nfilter = minimum\n",
    ),
    (
        "apodizing",
        "DSD256, apodizing filter",
        "rate = 256\nfilter = apodizing\n",
    ),
    (
        "long-sinc",
        "DSD256, very long sinc",
        "rate = 256\nfilter = long\n",
    ),
];

/// The built-in preset with this name.
pub(crate) fn builtin_preset(name: &str) -> Option<Preset> {
    BUILTIN_PRESETS
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, _, text)| parse_preset(text).expect("built-in preset"))
}

/// Parses a preset file: lines `key = value` with the keys `rate`, `filter`, `order`, `gain`
/// and `limit` (each at most once); empty lines and lines starting with `#` are ignored.
pub(crate) fn parse_preset(text: &str) -> Result<Preset, String> {
    let mut p = Preset::default();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = |m: String| format!("line {}: {m}", i + 1);
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| at("expected key = value".into()))?;
        let (k, v) = (k.trim(), v.trim());
        let dup = |seen: bool| {
            if seen {
                Err(at(format!("{k} is set twice")))
            } else {
                Ok(())
            }
        };
        match k {
            "rate" => {
                dup(p.rate.is_some())?;
                output_of(v).map_err(|_| at(format!("rate {v}: {RATES}")))?;
                p.rate = Some(v.to_string());
            }
            "filter" => {
                dup(p.filter.is_some())?;
                p.filter =
                    Some(v.parse().map_err(|_| {
                        at(format!("filter {v}: linear, minimum, apodizing or long"))
                    })?);
            }
            "order" => {
                dup(p.order.is_some())?;
                p.order = Some(v.parse().map_err(|_| at(format!("bad order {v}")))?);
            }
            "gain" => {
                dup(p.gain.is_some())?;
                p.gain = Some(
                    v.parse::<f64>()
                        .ok()
                        .filter(|g| g.is_finite())
                        .ok_or_else(|| at(format!("bad gain {v}")))?,
                );
            }
            "limit" => {
                dup(p.limit.is_some())?;
                p.limit = Some(
                    v.parse::<f64>()
                        .ok()
                        .filter(|g| g.is_finite())
                        .ok_or_else(|| at(format!("bad limit {v}")))?,
                );
            }
            other => return Err(at(format!("unknown key {other}"))),
        }
    }
    Ok(p)
}

const RATES: &str = "64, 128, 256, 512, 1024, pcm88, pcm176 or pcm352";

fn output_of(v: &str) -> Result<Output, Fail> {
    Ok(match v {
        "64" => Output::Dsd { mult: 64 },
        "128" => Output::Dsd { mult: 128 },
        "256" => Output::Dsd { mult: 256 },
        "512" => Output::Dsd { mult: 512 },
        "1024" => Output::Dsd { mult: 1024 },
        "pcm88" => Output::Pcm(PcmRate::Hz88200),
        "pcm176" => Output::Pcm(PcmRate::Hz176400),
        "pcm352" => Output::Pcm(PcmRate::Hz352800),
        v => return Err(usage(format!("rate {v}: {RATES}"))),
    })
}

/// Whether the command line or the preset sets the modulator's order or its input limit.
fn order_or_limit(a: &Args, preset: Option<&Preset>) -> bool {
    a.get("order").is_some()
        || a.get("limit").is_some()
        || preset.is_some_and(|p| p.order.is_some() || p.limit.is_some())
}

/// Highest input rate at which `crfb-dsd64-h144` with a plain clip overloaded on no test signal,
/// at any gain the command accepts (docs/quality.md, "The DSD64 modulator").
const CLIP_MAX_RATE: u32 = 48_000;

/// The settings for one input. Without `--bound`, `crfb-dsd128-h144`, `crfb-dsd256-h140`, `crfb-dsd64-o8`
/// and `search4-n9` get the soft bound, and so does `crfb-dsd64-h144`, except from PCM at 44.1 and 48 kHz. `in_rate` is `None` when the rate
/// could not be read: then the soft bound, which is stable at every rate.
pub(crate) fn for_input(a: &Args, o: &Options, in_rate: Option<u32>) -> Options {
    let mut o = o.clone();
    let soft = match o.modulator {
        ModulatorKind::CrfbDsd64H144 => in_rate.is_none_or(|r| r > CLIP_MAX_RATE),
        ModulatorKind::CrfbDsd128H144
        | ModulatorKind::CrfbDsd256H140
        | ModulatorKind::CrfbDsd64O8
        | ModulatorKind::Search4N9 => true,
        _ => false,
    };
    if let (true, None, Output::Dsd { mult }) = (soft, a.get("bound"), o.output) {
        let limit = o.input_limit.unwrap_or(dsd_upsample::DEFAULT_INPUT_LIMIT);
        o.input_bound = dsd_upsample::modulator::InputBound::default_soft(mult, limit);
    }
    o
}

/// The conversion settings from the command line over a preset's, checked as the library
/// would check them.
pub(crate) fn options_with(a: &Args, preset: Option<&Preset>) -> Result<Options, Fail> {
    let rate = a
        .get("rate")
        .or_else(|| preset.and_then(|p| p.rate.as_deref()))
        .ok_or_else(|| usage("--rate is required (or a preset that sets it)"))?;
    let mut o = Options::new(output_of(rate)?);
    o.order = a.num("order", preset.and_then(|p| p.order).unwrap_or(o.order))?;
    o.gain_db = a.num("gain", preset.and_then(|p| p.gain).unwrap_or(o.gain_db))?;
    o.cutoff = cutoff(a)?;
    o.filter = match a.get("filter") {
        Some(f) => f
            .parse()
            .map_err(|e: dsd_upsample::DspError| usage(e.to_string()))?,
        None => preset.and_then(|p| p.filter).unwrap_or_default(),
    };
    if let Some(m) = a.get("modulator") {
        o.modulator = m
            .parse()
            .map_err(|e: dsd_upsample::DspError| usage(e.to_string()))?;
    } else if !order_or_limit(a, preset) {
        // The defaults at DSD64, DSD128 and DSD256 (docs/quality.md, Decisions). An order or a limit
        // belongs to the modulator it was chosen for, so with either of them it stays `crfb`.
        o.modulator = match o.output {
            Output::Dsd { mult: 64 } => ModulatorKind::CrfbDsd64H144,
            Output::Dsd { mult: 128 } => ModulatorKind::CrfbDsd128H144,
            Output::Dsd { mult: 256 } => ModulatorKind::CrfbDsd256H140,
            _ => o.modulator,
        };
    }
    o.dither = a.flag("--dither");
    o.threads = !a.flag("--single-thread");
    o.salvage = a.flag("--salvage");
    if a.flag("--salvage-note") && !o.salvage {
        return Err(usage("--salvage-note needs --salvage"));
    }
    if let Some(l) = a.get("limit") {
        o.input_limit = Some(l.parse().map_err(|_| usage(format!("bad --limit {l}")))?);
    } else {
        o.input_limit = preset.and_then(|p| p.limit);
    }
    if let Some(b) = a.get("bound") {
        let Output::Dsd { mult } = o.output else {
            return Err(usage("--bound applies to DSD output only"));
        };
        let lim = o.input_limit.unwrap_or(dsd_upsample::DEFAULT_INPUT_LIMIT);
        o.input_bound = match b {
            "clip" => dsd_upsample::modulator::InputBound::Clip,
            "hard" => dsd_upsample::modulator::InputBound::default_hard(mult, lim),
            "soft" => dsd_upsample::modulator::InputBound::default_soft(mult, lim),
            _ => return Err(usage(format!("bad --bound {b}: clip, hard or soft"))),
        };
    }
    if !a.rooms().is_empty() && matches!(o.output, Output::Pcm(_)) {
        return Err(usage("--room applies to DSD output only"));
    }
    o.validate().map_err(|e| usage(e.to_string()))?;
    Ok(o)
}

/// Invisible formatting characters that can disguise text: bidirectional controls and
/// zero-width characters (Unicode category Cf, the ones in common use).
pub(crate) fn is_format(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// A path for the terminal, see [`printable`].
pub(crate) fn shown(p: &Path) -> String {
    printable(&p.to_string_lossy())
}

/// Text for the terminal: control and formatting characters escaped. File names may come from
/// anywhere, and the library's errors hold them as they are.
pub(crate) fn printable(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            if c.is_control() || is_format(c) {
                c.escape_default().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn msg(f: Fail) -> String {
        match f {
            Fail::Usage(m) => m,
            other => panic!("expected a usage error, got {other:?}"),
        }
    }

    #[test]
    fn every_builtin_preset_parses_and_sets_a_rate() {
        for (name, _, _) in BUILTIN_PRESETS {
            let p = builtin_preset(name).unwrap_or_else(|| panic!("{name}"));
            let rate = p
                .rate
                .as_deref()
                .unwrap_or_else(|| panic!("{name}: no rate"));
            assert!(output_of(rate).is_ok(), "{name}: {rate}");
            assert!(p.filter.is_some(), "{name}: no filter");
        }
        assert!(builtin_preset("nonesuch").is_none());
        assert_eq!(
            builtin_preset("minimum-phase").unwrap().filter,
            Some(FilterPreset::Minimum)
        );
    }

    #[test]
    fn preset_file_keys_comments_and_blank_lines() {
        let p = parse_preset(
            "# a comment\n\n rate = 512 \nfilter=long\norder = 3\ngain = -1.5\nlimit = 0.9\n",
        )
        .unwrap();
        assert_eq!(p.rate.as_deref(), Some("512"));
        assert_eq!(p.filter, Some(FilterPreset::Long));
        assert_eq!(p.order, Some(3));
        assert_eq!(p.gain, Some(-1.5));
        assert_eq!(p.limit, Some(0.9));
        assert_eq!(parse_preset("").unwrap(), Preset::default());
    }

    #[test]
    fn preset_file_errors_name_the_line() {
        for (text, want) in [
            ("rate = 128\nrate = 256\n", "line 2: rate is set twice"),
            ("\nbogus = 1\n", "line 2: unknown key bogus"),
            ("rate 128\n", "line 1: expected key = value"),
            ("rate = 100\n", "line 1: rate 100"),
            ("filter = steep\n", "line 1: filter steep"),
            ("order = x\n", "line 1: bad order x"),
            ("gain = NaN\n", "line 1: bad gain NaN"),
            ("gain = inf\n", "line 1: bad gain inf"),
            ("limit = nope\n", "line 1: bad limit nope"),
        ] {
            let e = parse_preset(text).unwrap_err();
            assert!(e.starts_with(want), "{text:?}: {e}");
        }
    }

    #[test]
    fn command_line_wins_over_the_preset() {
        let preset =
            parse_preset("rate = 256\nfilter = minimum\ngain = -2\nlimit = 0.5\n").unwrap();
        let a = split(&os(&["in.dsf", "out.dsf"]), false).unwrap();
        let o = options_with(&a, Some(&preset)).unwrap();
        assert!(matches!(o.output, Output::Dsd { mult: 256 }));
        assert_eq!(o.filter, FilterPreset::Minimum);
        assert_eq!(o.gain_db, -2.0);
        assert_eq!(o.input_limit, Some(0.5));

        let a = split(
            &os(&[
                "in.dsf", "--rate", "128", "--filter", "long", "--gain", "-3", "--limit", "0.8",
            ]),
            false,
        )
        .unwrap();
        let o = options_with(&a, Some(&preset)).unwrap();
        assert!(matches!(o.output, Output::Dsd { mult: 128 }));
        assert_eq!(o.filter, FilterPreset::Long);
        assert_eq!(o.gain_db, -3.0);
        assert_eq!(o.input_limit, Some(0.8));
    }

    #[test]
    fn rate_is_required_without_a_preset_that_sets_it() {
        let a = split(&os(&["in.dsf"]), false).unwrap();
        assert!(msg(options_with(&a, None).unwrap_err()).contains("--rate is required"));
        let empty = Preset::default();
        assert!(msg(options_with(&a, Some(&empty)).unwrap_err()).contains("--rate is required"));
    }

    #[test]
    fn room_is_refused_for_pcm_output_and_collected_in_order() {
        let a = split(
            &os(&["in.dsf", "--rate", "pcm88", "--room", "a.wav"]),
            false,
        )
        .unwrap();
        assert!(msg(options_with(&a, None).unwrap_err()).contains("DSD output only"));

        let a = split(
            &os(&[
                "in.dsf", "--rate", "128", "--room", "l.wav", "--room", "r.wav",
            ]),
            false,
        )
        .unwrap();
        assert_eq!(a.rooms(), [Path::new("l.wav"), Path::new("r.wav")]);
        assert!(options_with(&a, None).is_ok());
        let none = split(&os(&["in.dsf", "--rate", "128"]), false).unwrap();
        assert!(none.rooms().is_empty());
    }

    #[test]
    fn salvage_note_needs_salvage_and_bad_values_are_usage_errors() {
        let a = split(&os(&["x", "--rate", "128", "--salvage-note"]), false).unwrap();
        assert!(msg(options_with(&a, None).unwrap_err()).contains("--salvage-note needs --salvage"));
        let a = split(&os(&["x", "--rate", "128", "--limit", "abc"]), false).unwrap();
        assert!(msg(options_with(&a, None).unwrap_err()).contains("bad --limit abc"));
        let a = split(&os(&["x", "--rate", "128", "--filter", "steep"]), false).unwrap();
        assert!(options_with(&a, None).is_err());
    }

    #[test]
    fn default_modulator_and_bound() {
        use dsd_upsample::modulator::InputBound;
        let soft = InputBound::default_soft(64, dsd_upsample::DEFAULT_INPUT_LIMIT);
        let get = |args: &[&str], preset: Option<&str>, rate: Option<u32>| {
            let a = split(&os(args), false).unwrap();
            let p = preset.map(|t| parse_preset(t).unwrap());
            let o = options_with(&a, p.as_ref()).unwrap();
            let o = for_input(&a, &o, rate);
            o.validate().unwrap();
            (o.modulator, o.input_bound)
        };
        let (h144, crfb) = (ModulatorKind::CrfbDsd64H144, ModulatorKind::Crfb);
        for (rate, bound) in [
            (Some(44_100), InputBound::Clip),
            (Some(48_000), InputBound::Clip),
            (Some(88_200), soft),
            (Some(96_000), soft),
            (Some(176_400), soft),
            (Some(384_000), soft),
            (None, soft),
        ] {
            for args in [
                &["x", "--rate", "64"][..],
                &["x", "--rate", "64", "--modulator", "crfb-dsd64-h144"][..],
            ] {
                assert_eq!(get(args, None, rate), (h144, bound), "{args:?} {rate:?}");
            }
            assert_eq!(get(&["x"], Some("rate = 64\ngain = -3\n"), rate).0, h144);
            // --bound decides alone
            let clip = &["x", "--rate", "64", "--bound", "clip"][..];
            assert_eq!(get(clip, None, rate), (h144, InputBound::Clip));
            // an order, a limit or a modulator of the user's own: as before
            for args in [
                &["x", "--rate", "64", "--order", "6"][..],
                &["x", "--rate", "64", "--limit", "0.51"][..],
                &["x", "--rate", "64", "--modulator", "crfb"][..],
                &["x", "--rate", "128", "--order", "6"][..],
                &["x", "--rate", "128", "--limit", "0.51"][..],
                &["x", "--rate", "256", "--order", "6"][..],
                &["x", "--rate", "256", "--limit", "0.51"][..],
                &["x", "--rate", "512"][..],
                &["x", "--rate", "1024"][..],
            ] {
                assert_eq!(get(args, None, rate), (crfb, InputBound::Clip), "{args:?}");
            }
            for text in ["rate = 64\norder = 7\n", "rate = 64\nlimit = 0.4\n"] {
                assert_eq!(get(&["x"], Some(text), rate), (crfb, InputBound::Clip));
            }
        }
        // DSD128 and DSD256: the soft bound from every input
        for (mult, name, h144) in [
            ("128", "crfb-dsd128-h144", ModulatorKind::CrfbDsd128H144),
            ("256", "crfb-dsd256-h140", ModulatorKind::CrfbDsd256H140),
        ] {
            let soft =
                InputBound::default_soft(mult.parse().unwrap(), dsd_upsample::DEFAULT_INPUT_LIMIT);
            for rate in [
                Some(44_100),
                Some(48_000),
                Some(352_800),
                Some(2_822_400),
                None,
            ] {
                for args in [
                    &["x", "--rate", mult][..],
                    &["x", "--rate", mult, "--modulator", name][..],
                ] {
                    assert_eq!(get(args, None, rate), (h144, soft), "{args:?} {rate:?}");
                }
                let clip = &["x", "--rate", mult, "--bound", "clip"][..];
                assert_eq!(get(clip, None, rate), (h144, InputBound::Clip));
            }
        }
        // `crfb-dsd64-o8` is chosen by name only, with the soft bound from every input
        let soft = InputBound::default_soft(64, dsd_upsample::DEFAULT_INPUT_LIMIT);
        let o8 = &["x", "--rate", "64", "--modulator", "crfb-dsd64-o8"][..];
        for rate in [Some(44_100), Some(48_000), Some(352_800), None] {
            assert_eq!(get(o8, None, rate), (ModulatorKind::CrfbDsd64O8, soft));
            let clip = [o8, &["--bound", "clip"][..]].concat();
            assert_eq!(get(&clip, None, rate).1, InputBound::Clip);
        }
        // `search4-n9` likewise, at both of its rates
        for (mult, name) in [(64, "64"), (128, "128")] {
            let soft = InputBound::default_soft(mult, dsd_upsample::DEFAULT_INPUT_LIMIT);
            let n9 = &["x", "--rate", name, "--modulator", "search4-n9"][..];
            for rate in [Some(44_100), Some(48_000), Some(352_800), None] {
                let want = (ModulatorKind::Search4N9, soft);
                assert_eq!(get(n9, None, rate), want, "DSD{mult} {rate:?}");
                let clip = [n9, &["--bound", "clip"][..]].concat();
                assert_eq!(get(&clip, None, rate).1, InputBound::Clip);
            }
        }
        // the soft bound follows the limit
        let own = &["x", "--rate", "64", "--modulator", "crfb-dsd64-h144"][..];
        let lower = [own, &["--limit", "0.3"][..]].concat();
        assert_eq!(
            get(&lower, None, Some(96_000)).1,
            InputBound::default_soft(64, 0.3)
        );
    }

    #[test]
    fn bound_option_parses_and_validates() {
        let a = split(&os(&["x", "--rate", "64"]), false).unwrap();
        assert_eq!(
            options_with(&a, None).unwrap().input_bound,
            dsd_upsample::modulator::InputBound::Clip
        );
        let a = split(&os(&["x", "--rate", "64", "--bound", "hard"]), false).unwrap();
        assert_eq!(
            options_with(&a, None).unwrap().input_bound,
            dsd_upsample::modulator::InputBound::default_hard(
                64,
                dsd_upsample::DEFAULT_INPUT_LIMIT
            )
        );
        let a = split(&os(&["x", "--rate", "64", "--bound", "soft"]), false).unwrap();
        assert_eq!(
            options_with(&a, None).unwrap().input_bound,
            dsd_upsample::modulator::InputBound::default_soft(
                64,
                dsd_upsample::DEFAULT_INPUT_LIMIT
            )
        );
        let a = split(&os(&["x", "--rate", "64", "--bound", "nope"]), false).unwrap();
        assert!(msg(options_with(&a, None).unwrap_err()).contains("bad --bound nope"));
        let a = split(&os(&["x", "--rate", "pcm88", "--bound", "soft"]), false).unwrap();
        assert!(msg(options_with(&a, None).unwrap_err()).contains("DSD output only"));
        let a = split(
            &os(&[
                "x",
                "--rate",
                "64",
                "--modulator",
                "crfb-dsd64-h144",
                "--bound",
                "soft",
            ]),
            false,
        )
        .unwrap();
        assert_eq!(
            options_with(&a, None).unwrap().input_bound,
            dsd_upsample::modulator::InputBound::default_soft(
                64,
                dsd_upsample::DEFAULT_INPUT_LIMIT
            )
        );
        let a = split(
            &os(&[
                "x",
                "--rate",
                "64",
                "--modulator",
                "second-order",
                "--bound",
                "soft",
            ]),
            false,
        )
        .unwrap();
        assert!(msg(options_with(&a, None).unwrap_err()).contains("not to second-order"));
    }
}
