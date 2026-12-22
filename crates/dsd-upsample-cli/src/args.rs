// SPDX-License-Identifier: MIT OR Apache-2.0
//! Argument parsing: splitting the command line and reading the conversion options. No
//! files are touched here, so the fuzz target `cli_args` can include this file and feed
//! it arbitrary argument vectors.

use dsd_upsample::dsd2pcm::decimator::{Cutoff, PcmRate};
use dsd_upsample::{FilterPreset, Options, Output};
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
pub(crate) const CONVERT_VALUES: [&str; 14] = [
    "rate",
    "order",
    "gain",
    "cutoff",
    "limit",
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
pub(crate) const CONVERT_FLAGS: [&str; 6] = [
    "dither",
    "single-thread",
    "no-overwrite",
    "json",
    "salvage",
    "salvage-note",
];
/// Options of `gen`, all with a value.
pub(crate) const GEN_VALUES: [&str; 7] =
    ["rate", "fs", "freq", "level", "seconds", "channels", "bits"];

/// The arguments before `--` (where `--help` and `--version` are looked for).
pub(crate) fn before_end(args: &[OsString]) -> impl Iterator<Item = &OsString> {
    args.iter().take_while(|a| *a != "--")
}

/// Splits the arguments of a conversion or (`gen`) of the test signal generator. Arguments
/// are [`OsString`]s: positional arguments (paths) and the values of [`OS_OPTIONS`] need
/// not be valid UTF-8; option names and other values must be. An argument starting with
/// `--` is an option; after a bare `--`, every argument is positional. Options of the other
/// mode and unknown options are usage errors.
pub(crate) fn split(args: &[OsString], gen: bool) -> Result<Args, Fail> {
    let (values, flags): (&[&str], &[&str]) = if gen {
        (&GEN_VALUES, &[])
    } else {
        (&CONVERT_VALUES, &CONVERT_FLAGS)
    };
    let mut a = Args {
        pos: Vec::new(),
        kv: Vec::new(),
        os_kv: Vec::new(),
        tags: Vec::new(),
        flags: Vec::new(),
    };
    let utf8 = |what: &str, v: &OsString| -> Result<String, Fail> {
        v.to_str().map(str::to_string).ok_or_else(|| {
            usage(format!(
                "{what}: {} is not valid UTF-8",
                shown(Path::new(v))
            ))
        })
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if arg == "--" {
            a.pos.extend(it.by_ref().map(PathBuf::from));
            break;
        }
        if !arg.as_encoded_bytes().starts_with(b"--") {
            a.pos.push(PathBuf::from(arg));
            continue;
        }
        let s = utf8("option", arg)?;
        let k = &s[2..];
        if flags.contains(&k) {
            a.flags.push(s);
        } else if values.contains(&k) {
            let v = it
                .next()
                .ok_or_else(|| usage(format!("{s} needs a value")))?;
            if k == "tag" {
                let v = utf8("--tag", v)?;
                let (key, val) = v
                    .split_once('=')
                    .ok_or_else(|| usage(format!("--tag {v}: expected KEY=VALUE")))?;
                a.tags.push((key.to_string(), val.to_string()));
            } else if OS_OPTIONS.contains(&k) {
                a.os_kv.push((k.to_string(), v.clone()));
            } else {
                a.kv.push((k.to_string(), utf8(&s, v)?));
            }
        } else if gen && (CONVERT_VALUES.contains(&k) || CONVERT_FLAGS.contains(&k)) {
            return Err(usage(format!(
                "{s} is a conversion option; it does not apply to gen"
            )));
        } else if !gen && GEN_VALUES.contains(&k) {
            return Err(usage(format!(
                "{s} is a gen option (test signals); it does not apply to a conversion"
            )));
        } else {
            return Err(usage(format!("unknown option {s}")));
        }
    }
    Ok(a)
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

/// A path for the terminal: control and formatting characters escaped (names may come
/// from anywhere).
pub(crate) fn shown(p: &Path) -> String {
    p.to_string_lossy()
        .chars()
        .flat_map(|c| {
            if c.is_control() || is_format(c) {
                c.escape_default().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect()
}
