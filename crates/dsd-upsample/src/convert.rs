// SPDX-License-Identifier: MIT OR Apache-2.0
//! The conversion pipeline: DSD or PCM in, DSD64 (from PCM), DSD128, DSD256 or 24-bit PCM
//! out.
//!
//! DSD to DSD, per channel:
//! 1. to PCM at 352.8 kHz: DSD64 through a byte-LUT Kaiser FIR (or, on request, the
//!    `dsd2pcm` decimator with a chosen
//!    [`Cutoff`]), DSD128/DSD256 through a byte-LUT Kaiser FIR; PCM input through x2
//!    interpolators up to 352.8 kHz, 48 kHz-family PCM first through a 147/160 polyphase
//!    resampler to the 44.1 kHz-family rate below it;
//! 2. gain (default -6 dB, see [`DEFAULT_GAIN_DB`]);
//! 3. x2 half-band interpolators up to the output rate;
//! 4. optional TPDF dither, input limit, CRFB modulator.
//!
//! DSD64 to PCM: the ported decimator, rounded to 24 bits, as WAV.
//!
//! With threads, every channel runs as a pipeline of two threads, front end and modulator,
//! joined by bounded queues. Every channel's output depends only on its input, and every
//! stage sees its samples in order, so the result does not depend on thread timing.

use crate::filters::{Decimator as OwnDecimator, Interpolator, Resampler, IDLE};
use crate::io::{open_input, unknown_input, DsdInfo, DsdWrite, Input};
use crate::modulator::{Counters, InputBound, Modulator, SecondOrder};
use crate::preset::FilterPreset;
use crate::registry::{BitModulator, ModulatorKind, RateFilter};
use crate::resample_table;
use crate::room::Room;
use crate::tables;
use crate::{Error, Result};
use dsd2pcm::decimator::{self as sbpcm, Cutoff, PcmRate};
use dsd2pcm::dff::DffWriter;
use dsd2pcm::dsf::DsfWriter;
use dsd2pcm::prodash;
use dsd2pcm::wav::{WavFormat, WavOptions, WavWriter};
use dsd2pcm::PcmOptions;
use dsd_dsp::convolve::Convolver;
use dsd_dsp::dither::TpdfDither;
use dsd_dsp::search::{SearchModulator, DECISION_DELAY};
use prodash::Progress;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const BASE: u32 = 44_100;
const PCM_RATE: u32 = 8 * BASE;
/// The 48 kHz family's rate change to the 44.1 kHz family: 44100/48000 = 147/160.
const RESAMPLE_UP: u32 = 147;
const RESAMPLE_DOWN: u32 = 160;

/// What to produce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Output {
    /// DSD at `44.1 kHz x mult`; `mult` is 64 (PCM input only), 128, 256, 512 or 1024.
    Dsd {
        /// 64, 128, 256, 512 or 1024.
        mult: u32,
    },
    /// 24-bit PCM at the given rate (DSD64 input only).
    Pcm(PcmRate),
}

/// Where the modulator puts its noise-shaping zeros. This release has one band; the type
/// is non-exhaustive so that a later release can add one (docs/quality.md, Decisions).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Band {
    /// Zeros over 0 to 20 kHz (the default).
    #[default]
    Audio,
}

/// Conversion settings.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Options {
    /// Output kind and rate.
    pub output: Output,
    /// Modulator order: one of [`accepted_orders`] for the band and output rate (5 to 8;
    /// 5 to 7 for DSD128).
    pub order: usize,
    /// Noise-shaping band of the modulator.
    pub band: Band,
    /// Gain in dB (-120 to +24). DSD output: applied before the modulator; the default,
    /// [`DEFAULT_GAIN_DB`], leaves 6 dB of headroom so that legal input is not limited. A
    /// higher gain is louder and may be limited: [`crate::modulator::Counters`] reports it.
    pub gain_db: f64,
    /// DSD64 decimator. `None` (the default for DSD output): this crate's 140 dB Kaiser
    /// filter (flat to 30 kHz, stop from 70 kHz). `Some(cutoff)`: dsd2pcm's filter, the one
    /// used for PCM output (105 dB stopband; it raises the in-band floor to about -125 dB
    /// SACD, see docs/quality.md). PCM output always uses dsd2pcm's filter
    /// (`Standard` when `None`).
    pub cutoff: Option<Cutoff>,
    /// The filter of the audio band ([`FilterPreset`]); the default is linear phase and
    /// leaves the output byte-identical to releases before filter presets. A preset other
    /// than linear needs DSD output and cannot be combined with `cutoff`.
    pub filter: FilterPreset,
    /// The modulator ([`ModulatorKind`]); the default is the CRFB modulator and leaves the
    /// output byte-identical to releases before this field. DSD output only. The
    /// other modulators ignore [`Options::order`]; `crfb-dsd64-h144` and `crfb-dsd64-o8`
    /// support DSD64 output only, `crfb-dsd128-h144` DSD128 output only,
    /// `crfb-dsd256-h140` DSD256 output only and `search4-n9` DSD64 and DSD128 output only.
    /// `search4-n9` is made for [`InputBound::Soft`] ([`InputBound::default_soft`]).
    pub modulator: ModulatorKind,
    /// Add TPDF dither (+-1 LSB at 24 bits) before the modulator.
    pub dither: bool,
    /// Modulator input limit, as a fraction of 100 % modulation; `None` = the default.
    pub input_limit: Option<f64>,
    /// How input exceeding the limit is held before the CRFB loop (default: [`InputBound::Clip`],
    /// hard clip to `±limit`). Legal input within `±limit` produces identical bytes under every
    /// mode.
    pub input_bound: InputBound,
    /// Process channels on separate threads.
    pub threads: bool,
    /// Salvage mode (file conversions only, [`convert_file_to`] and its siblings): an input
    /// that ends before its declared length is converted up to its last good data instead
    /// of being refused, and [`Report::gaps`] lists what is missing. See [`crate::salvage`].
    /// [`convert`], [`convert_with`] and [`Stream`](crate::Stream) refuse it.
    pub salvage: bool,
    /// Room-correction filter, applied to the PCM signal before the modulator (DSD output
    /// only; `None` = none, and then the output is the same bytes as without this field).
    /// It is applied at its own rate, which must be one at which the conversion has the PCM
    /// signal (see [`crate::room::ROOM_RATES`]); its delay is removed. The gain it adds is
    /// limited like any other ([`crate::modulator::Counters`]).
    pub room: Option<Arc<Room>>,
}

impl Options {
    /// Defaults for an output: order 6 (see [`default_order`]; the command line tool has another
    /// default at DSD64, see docs/library.md) in the audio band, -6 dB
    /// ([`DEFAULT_GAIN_DB`]) for DSD and 0 dB for PCM, the default input limit and
    /// decimator.
    pub fn new(output: Output) -> Options {
        let gain_db = match output {
            Output::Dsd { .. } => DEFAULT_GAIN_DB,
            Output::Pcm(_) => 0.0,
        };
        Options {
            output,
            order: default_order(output),
            band: Band::Audio,
            gain_db,
            cutoff: None,
            filter: FilterPreset::Linear,
            modulator: ModulatorKind::Crfb,
            dither: false,
            input_limit: None,
            input_bound: InputBound::Clip,
            threads: true,
            salvage: false,
            room: None,
        }
    }

    /// Checks the settings without converting: the same [`Error::InvalidArgument`] a
    /// conversion would return for them (gain, order, input limit, PCM options). Whether
    /// an input fits (for example DSD64 output needs PCM input) is checked by the
    /// conversion.
    pub fn validate(&self) -> Result<()> {
        match self.output {
            Output::Pcm(rate) => {
                if self.room.is_some() {
                    return Err(Error::InvalidArgument(
                        "a room filter applies to DSD output only".into(),
                    ));
                }
                check_filter(self)?;
                dsd2pcm::convert::check_options(&pcm_options(self, rate)).map_err(Error::from)
            }
            Output::Dsd { .. } => check_dsd(self).map(drop),
        }
    }
}

/// Default modulator order for an output: 6 at every rate (the order is unused for PCM
/// output). With the default band ([`Band::Audio`]) this is the highest order whose loop
/// stayed stable in every hold test of docs/modulator-design.md at tag v0.3.0, including bounded
/// ultrasonic square waves and random steps at the input limit; orders 7 and 8 have lower
/// in-band noise and less of that margin.
pub fn default_order(_output: Output) -> usize {
    6
}

/// The modulator orders accepted for a noise-shaping band and a DSD output rate (`mult`:
/// 64, 128, 256, 512 or 1024); empty for any other rate. A combination is accepted only if, at the
/// default input limit, it clipped no modulator state and never reset on any legal signal
/// of the 60 s stability study (docs/modulator-design.md at tag v0.3.0); `tests/stability.rs` runs the
/// same signals on every accepted combination. Anything else is refused with
/// [`Error::InvalidArgument`]. Order 8 at DSD128 is not accepted: it clips its states on a
/// full-scale square at a quarter of the sample rate from 384 kHz PCM. The 60 s runs at
/// DSD512 and DSD1024 are in docs/quality.md.
pub fn accepted_orders(band: Band, mult: u32) -> &'static [usize] {
    match (band, mult) {
        (Band::Audio, 64 | 256 | 512 | 1024) => &[5, 6, 7, 8],
        (Band::Audio, 128) => &[5, 6, 7],
        _ => &[],
    }
}

/// Default modulator input limit (fraction of 100 % modulation): 0.51, that is 0.17 dB
/// above 0 dB SACD. A 1 kHz tone at exactly 0 dB SACD still has 53, 106 and 212 samples
/// limited in 60 s at DSD64, DSD128 and DSD256 (interpolator ripple; below about 0.507 it is
/// itself limited), a 20 kHz tone none (docs/modulator-design.md at tag v0.3.0). Louder input is
/// hard-limited before the modulator; [`crate::modulator::Counters`] reports it, and
/// `clipped` and `resets` report a modulator overload (none was measured at the defaults,
/// see docs/modulator-design.md at tag v0.3.0).
pub const DEFAULT_INPUT_LIMIT: f64 = 0.51;

/// Default gain for DSD output, in dB: -6, for every input. With [`DEFAULT_INPUT_LIMIT`]
/// it leaves 6.17 dB of headroom above the nominal level, so that legal input is not
/// limited: PCM within full scale whose true peak (the peak of the interpolated waveform)
/// is at most +6 dBTP, and DSD whose waveform after the input filter stays within 100 %
/// modulation, which a tone held at the Super Audio CD peak level of +3.1 dB SACD does
/// with its ultrasonic noise (docs/quality.md, Decisions; `tests/stability.rs` asserts it).
/// PCM full scale then sits at -6 dB SACD (25 % modulation). A higher gain is the louder
/// setting: it raises the signal against the modulator's noise by as much, and input
/// above the limit is limited and counted.
pub const DEFAULT_GAIN_DB: f64 = -6.0;

/// Result of one conversion.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct Report {
    /// Input sample rate (Hz).
    pub in_rate: u32,
    /// Output sample rate (Hz).
    pub out_rate: u32,
    /// Input duration in seconds.
    pub seconds: f64,
    /// Output samples per channel.
    pub out_samples: u64,
    /// DSD output: modulator counters per channel.
    pub counters: Vec<Counters>,
    /// PCM output: samples clamped to 24 bits, per channel.
    pub pcm_clipped: Vec<u64>,
    /// DSD output: the mean of the input per channel, as a fraction of full scale (PCM:
    /// +-1.0; DSD: full modulation, so +-1.0 is a constant bit stream). A large value is a
    /// DC offset in the source, which uses up the modulator's headroom and shows up as
    /// limited samples. Measured on the input before the gain; the output does not depend on
    /// it.
    pub input_mean: Vec<f64>,
    /// Salvage mode: the stretches of the input that were not converted (empty for a whole
    /// input and without salvage).
    pub gaps: Vec<crate::salvage::Gap>,
}

impl Report {
    /// Whether the input was damaged: some of it was not converted ([`Report::gaps`]).
    pub fn damaged(&self) -> bool {
        !self.gaps.is_empty()
    }
}

/// Output container, by file extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Container {
    /// DSF.
    Dsf,
    /// DSDIFF.
    Dff,
    /// WAV.
    Wav,
}

impl Container {
    /// From a path's extension (case-insensitive).
    pub fn from_path(p: &Path) -> Result<Container> {
        match p
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("dsf") => Ok(Container::Dsf),
            Some("dff") => Ok(Container::Dff),
            Some("wav") => Ok(Container::Wav),
            _ => Err(Error::InvalidArgument(
                "output must end in .dsf, .dff or .wav".into(),
            )),
        }
    }
}

fn pcm_options(opts: &Options, rate: PcmRate) -> PcmOptions {
    PcmOptions::new(rate)
        .with_cutoff(opts.cutoff.unwrap_or_default())
        .with_gain_db(opts.gain_db)
        .with_threads(if opts.threads {
            dsd2pcm::Threads::All
        } else {
            dsd2pcm::Threads::Single
        })
        // The filter of dsd2pcm 0.1's default: its output bytes are this crate's.
        .with_filter(dsd2pcm::Filter::Fast)
}

/// Converts `input` to `output` (format by extension).
///
/// An existing `output` is replaced (by a complete file), as in every release of this library; only an
/// output that is the input file (same path, hard link or symlink) is refused. A program that takes
/// its output names from a user or a wildcard should use [`convert_file_to`] with
/// [`FileOutput::no_overwrite`] set. The command line does that unless `--overwrite` is given.
pub fn convert_file(input: &Path, output: &Path, opts: &Options) -> Result<Report> {
    convert_file_with(
        input,
        output,
        opts,
        &mut prodash::progress::Discard,
        &AtomicBool::new(false),
    )
}

/// Output file settings beyond [`Options`].
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct FileOutput {
    /// The container; `None`: by the output's extension.
    pub container: Option<Container>,
    /// Tags for DSF output (ID3v2.4, see [`dsd2pcm::id3::write_v24_utf8`]), replacing any tag
    /// carried over from a DSF input. Not supported for DFF or WAV output.
    pub tags: Vec<(String, String)>,
    /// Refuse to replace an existing output file (default `false`: the library replaces it, and
    /// the command line, since 0.4.2, sets this unless `--overwrite` is given): the conversion fails with an
    /// [`std::io::ErrorKind::AlreadyExists`] error if the output exists when it starts, and
    /// the finished file is moved to the output's name only if that name is still free
    /// (see [`convert_file_to`]).
    pub no_overwrite: bool,
    /// Salvage mode, DSF output: when the input had gaps, write a `salvage` note (a user text
    /// frame: gap count, missing samples, first gap) into the tag. It is added to `tags`,
    /// written alone when the input carries no tag, and left out when a tag is carried over
    /// from a DSF input (that tag is kept as it is). Off by default.
    pub salvage_note: bool,
}

/// [`convert_file_with`] with explicit [`FileOutput`] settings.
///
/// Every file conversion writes to a new temporary file next to the output, named
/// `.dsd-upsample-XXXXXX.part` (a unique name made by the `tempfile` crate), flushes it to
/// disk and renames it to the output's name only when the conversion succeeds. After an error, a
/// cancel or a panic the temporary file is removed: no partial output is ever left under
/// the output's name, and an existing output is replaced only by a complete one. A process
/// that is killed outright can leave the temporary file behind.
///
/// With [`FileOutput::no_overwrite`], the finished file is put in place without replacing a
/// file that appeared during the conversion: an atomic no-replace rename (`renameat2` with
/// `RENAME_NOREPLACE` on Linux, `renameatx_np` with `RENAME_EXCL` on macOS) or a hard link on
/// Unix, and a hard link or a move without the replace flag on Windows. On a file system that
/// supports none of those, the name is claimed with an exclusive create, the empty file's
/// identity is checked right before the rename (refusing if it was changed or replaced), and
/// then it is renamed over; a tiny window remains between the check and the rename.
///
/// `progress` is initialised with the output samples per channel and set to the samples
/// written after every chunk (DSD output) or block (PCM output); once `cancel` is set the
/// conversion stops at the next chunk or block and returns [`cancelled`] (see
/// [`is_cancelled`]), removing its temporary file.
pub fn convert_file_to(
    input: &Path,
    output: &Path,
    opts: &Options,
    file: &FileOutput,
    progress: &mut impl Progress,
    cancel: &AtomicBool,
) -> Result<Report> {
    convert_file_impl(input, output, opts, file, progress, cancel)
}

/// [`convert_file`] with progress and cancellation (see [`convert_file_to`]).
pub fn convert_file_with(
    input: &Path,
    output: &Path,
    opts: &Options,
    progress: &mut impl Progress,
    cancel: &AtomicBool,
) -> Result<Report> {
    convert_file_impl(
        input,
        output,
        opts,
        &FileOutput::default(),
        progress,
        cancel,
    )
}

fn convert_file_impl(
    input: &Path,
    output: &Path,
    opts: &Options,
    file: &FileOutput,
    progress: &mut impl Progress,
    cancel: &AtomicBool,
) -> Result<Report> {
    let container = match file.container {
        Some(c) => c,
        None => Container::from_path(output)?,
    };
    if !file.tags.is_empty() && container != Container::Dsf {
        return Err(Error::Unsupported(
            "tags are written to DSF output only".into(),
        ));
    }
    match (container, opts.output) {
        (Container::Wav, Output::Dsd { .. }) => {
            return Err(Error::InvalidArgument(
                "DSD output needs a .dsf or .dff file".into(),
            ))
        }
        (Container::Dsf | Container::Dff, Output::Pcm(_)) => {
            return Err(Error::InvalidArgument(
                "PCM output needs a .wav file".into(),
            ))
        }
        _ => {}
    }
    opts.validate()?;
    // Refuse an output that is the input (same path, symlink or hard link), before
    // anything is written.
    if same_file(input, output) {
        return Err(Error::InvalidArgument(format!(
            "output {} is the input file",
            output.display()
        )));
    }
    let (inp, gaps) = if opts.salvage {
        // a header that declares no samples is refused in salvage mode too
        if let Ok(probe) = open_input(input) {
            check_declared_length(input, &probe)?;
        }
        crate::salvage::salvage(input)?
    } else {
        let inp = open_input(input)?;
        check_declared_length(input, &inp)?;
        (inp, Vec::new())
    };
    // Salvage mode, DSF output, damage found: a `salvage` note in the tag (a user text frame).
    // Added to the tags given with --tag; written alone when the input has no tag of its own;
    // a tag carried over from a DSF input is kept as it is, without the note.
    let note = (file.salvage_note && container == Container::Dsf && !gaps.is_empty())
        .then(|| salvage_note(&gaps));
    let mut tags = file.tags.clone();
    let mut note_only = None;
    if let Some(n) = note {
        let n = ("salvage".to_string(), n);
        if tags.is_empty() {
            note_only = Some(dsd2pcm::id3::write_v24_utf8(&[n])?);
        } else {
            tags.push(n);
        }
    }
    let new_tag = if tags.is_empty() {
        None
    } else {
        Some(dsd2pcm::id3::write_v24_utf8(&tags)?)
    };
    let conv = Options {
        salvage: false,
        ..opts.clone()
    };
    let opts = &conv;
    if file.no_overwrite {
        refuse_existing(output)?;
    }
    if output.file_name().is_none() {
        return Err(Error::InvalidArgument(format!(
            "output {} is not a file name",
            output.display()
        )));
    }
    let (file_out, temp) = temp_in(output)?.into_parts();
    let sync = file_out.try_clone()?;
    let out = BufWriter::with_capacity(1 << 20, file_out);
    // Every writer is finished and dropped (flushed) before the file is synced.
    let mut report = write_output(
        input,
        inp,
        out,
        opts,
        container,
        (new_tag, note_only),
        progress,
        cancel,
    )
    .map_err(|e| name_if_full(output, e))?;
    report.gaps = gaps;
    sync.sync_all().map_err(|e| cannot_write(output, &e))?;
    drop(sync);
    commit(temp, output, file.no_overwrite)?;
    Ok(report)
}

/// The text of the `salvage` tag note: the number of gaps, the samples they miss per channel
/// and the first gap (position, length and reason, in input samples).
fn salvage_note(gaps: &[crate::salvage::Gap]) -> String {
    let missing: u64 = gaps.iter().map(|g| g.length).sum();
    let g = &gaps[0];
    format!(
        "damaged input converted in salvage mode: {} gap(s), {} samples per channel missing; \
         first gap at sample {}, {} samples, {}",
        gaps.len(),
        missing,
        g.position,
        g.length,
        g.reason.as_str()
    )
}

/// Refuses a DSF file whose header declares no samples while its data chunk holds audio
/// (more than one block per channel, the most a writer pads an empty file to). The reader
/// trusts the header, so such a file would convert to an empty output; the header is
/// damaged, and the data's real length is unknown.
fn check_declared_length(path: &Path, inp: &Input) -> Result<()> {
    let Input::Dsd(r) = inp else {
        return Ok(());
    };
    if r.info().samples > 0 {
        return Ok(());
    }
    let Some((data, block)) = dsf_data_len(path)? else {
        return Ok(());
    };
    let channels = u64::from(r.info().channels);
    if data > block * channels {
        return Err(Error::Format(format!(
            "the DSF header declares 0 samples per channel, but its data chunk holds {data} bytes \
             ({channels} channels); the header is damaged, so nothing was converted"
        )));
    }
    Ok(())
}

/// A DSF file's data chunk length (without its 12-byte header) and block size per channel,
/// read from the file's headers; `None` if it is not a DSF file.
fn dsf_data_len(path: &Path) -> Result<Option<(u64, u64)>> {
    use std::io::{Read, Seek, SeekFrom};
    let le64 = |b: &[u8]| u64::from_le_bytes(b.try_into().expect("8 bytes"));
    let mut f = File::open(path)?;
    let mut h = [0u8; 92];
    if f.read_exact(&mut h).is_err() || &h[..4] != b"DSD " || &h[28..32] != b"fmt " {
        return Ok(None);
    }
    let fmt_size = le64(&h[32..40]);
    let block = u64::from(u32::from_le_bytes(h[72..76].try_into().expect("4 bytes")));
    // The reader bounded fmt_size on its own open, but the file may have changed since:
    // a data chunk offset past u64 or past the end of the file is a damaged header, not a
    // wrap, a panic or the I/O error a seek gives for an offset the OS does not take.
    let len = f.metadata()?.len();
    let Some(data_at) = 28u64.checked_add(fmt_size).filter(|&at| at <= len) else {
        return Err(Error::Format(format!(
            "the DSF fmt chunk size {fmt_size} is out of range; the header is damaged, \
             so nothing was converted"
        )));
    };
    let mut d = [0u8; 12];
    f.seek(SeekFrom::Start(data_at))?;
    if f.read_exact(&mut d).is_err() || &d[..4] != b"data" {
        return Ok(None);
    }
    Ok(Some((le64(&d[4..12]).saturating_sub(12), block)))
}

/// DSF channel type for `channels` channels with the `WAVE_FORMAT_EXTENSIBLE` channel
/// `mask` (Sony's DSF specification 1.01, types 1 to 7). `None` for a mask the types do
/// not describe; the writer then picks the type from the count.
fn dsf_type_for_mask(channels: u16, mask: u32) -> Option<u32> {
    const FL: u32 = 0x1;
    const FR: u32 = 0x2;
    const FC: u32 = 0x4;
    const LFE: u32 = 0x8;
    const BL: u32 = 0x10;
    const BR: u32 = 0x20;
    const SL: u32 = 0x200;
    const SR: u32 = 0x400;
    let front = FL | FR;
    let rear = |m: u32| m == BL | BR || m == SL | SR;
    let rest = mask & !front;
    match channels {
        1 | 2 => None,
        3 if mask == front | FC => Some(3),
        4 if mask == front | FC | LFE => Some(5),
        4 if mask & front == front && rear(rest) => Some(4),
        5 if mask & (front | FC) == front | FC && rear(rest & !FC) => Some(6),
        6 if mask & (front | FC | LFE) == front | FC | LFE && rear(rest & !(FC | LFE)) => Some(7),
        _ => None,
    }
}

/// The `WAVE_FORMAT_EXTENSIBLE` channel mask of DSF channel type `ctype` for `channels`
/// channels, when it differs from the mask dsd2pcm writes for that count (only 3.1, type 5:
/// the count's mask for 4 channels is quad). Needs an extensible header (more than 2 channels).
fn wav_mask_for_dsf_type(ctype: u32, channels: u16) -> Option<u32> {
    (ctype == 5 && channels == 4).then_some(0x0F)
}

/// The DSDIFF channel IDs for a DSF channel type that `DffWriter` does not pick by count:
/// 3.1 (type 5) is MLFT, MRGT, C, LFE.
fn dff_ids_for_type(ctype: Option<u32>, channels: u16) -> Option<[[u8; 4]; 4]> {
    (ctype == Some(5) && channels == 4).then_some([*b"MLFT", *b"MRGT", *b"C   ", *b"LFE "])
}

/// Replaces the channel IDs in the `CHNL` chunk of a finished DFF file (dsd2pcm's
/// `DffWriter` takes the channel count only). The chunk is found by name, so a change of the
/// header layout leaves the file as written.
fn patch_dff_ids(mut out: BufWriter<File>, ctype: Option<u32>, channels: u16) -> Result<()> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let Some(ids) = dff_ids_for_type(ctype, channels) else {
        return Ok(());
    };
    out.flush()?;
    let f = out.get_mut();
    let mut head = [0u8; 256];
    f.seek(SeekFrom::Start(0))?;
    let n = f.read(&mut head)?;
    // chunk id (4), size (8), channel count (2), then the IDs
    let Some(at) = head[..n].windows(4).position(|w| w == b"CHNL") else {
        return Ok(());
    };
    let first = at + 14;
    if first + 16 > n || head[at + 12..at + 14] != channels.to_be_bytes() {
        return Ok(());
    }
    f.seek(SeekFrom::Start(first as u64))?;
    for id in ids {
        f.write_all(&id)?;
    }
    f.flush()?;
    Ok(())
}

/// The channel mask of a WAV file's `WAVE_FORMAT_EXTENSIBLE` `fmt ` chunk, if it has one.
fn wav_channel_mask(path: &Path) -> Option<u32> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = File::open(path).ok()?;
    let mut h = [0u8; 12];
    f.read_exact(&mut h).ok()?;
    if &h[..4] != b"RIFF" || &h[8..] != b"WAVE" {
        return None;
    }
    for _ in 0..64 {
        let mut c = [0u8; 8];
        f.read_exact(&mut c).ok()?;
        let size = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
        match &c[..4] {
            b"fmt " => {
                if !(40..=1024).contains(&size) {
                    return None;
                }
                let mut b = vec![0u8; size as usize];
                f.read_exact(&mut b).ok()?;
                if u16::from_le_bytes([b[0], b[1]]) != 0xFFFE {
                    return None;
                }
                return Some(u32::from_le_bytes([b[20], b[21], b[22], b[23]]));
            }
            b"data" => return None,
            _ => {
                f.seek(SeekFrom::Current(i64::from(size) + i64::from(size & 1)))
                    .ok()?;
            }
        }
    }
    None
}

/// The channel mask a FLAC file carries in its `WAVEFORMATEXTENSIBLE_CHANNEL_MASK` Vorbis
/// comment (the convention of the reference encoder), if it has one.
fn flac_channel_mask(path: &Path) -> Option<u32> {
    use std::io::Read;
    let mut f = File::open(path).ok()?;
    let mut h = [0u8; 4];
    f.read_exact(&mut h).ok()?;
    if &h != b"fLaC" {
        return None;
    }
    for _ in 0..1024 {
        let mut b = [0u8; 4];
        f.read_exact(&mut b).ok()?;
        let last = b[0] & 0x80 != 0;
        let len = u32::from_be_bytes([0, b[1], b[2], b[3]]) as usize;
        if b[0] & 0x7F == 4 {
            if len > 1 << 20 {
                return None;
            }
            let mut v = vec![0u8; len];
            f.read_exact(&mut v).ok()?;
            return vorbis_mask(&v);
        }
        if last {
            return None;
        }
        std::io::copy(&mut f.by_ref().take(len as u64), &mut std::io::sink()).ok()?;
    }
    None
}

/// The channel mask comment in a Vorbis comment block body.
fn vorbis_mask(v: &[u8]) -> Option<u32> {
    let le32 = |at: usize| -> Option<usize> {
        let b = v.get(at..at + 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let mut at = 4usize.checked_add(le32(0)?)?;
    let n = le32(at)?;
    at += 4;
    for _ in 0..n {
        let len = le32(at)?;
        let c = v.get(at + 4..at.checked_add(4)?.checked_add(len)?)?;
        at += 4 + len;
        let text = std::str::from_utf8(c).ok()?;
        let (k, val) = text.split_once('=')?;
        if k.eq_ignore_ascii_case("WAVEFORMATEXTENSIBLE_CHANNEL_MASK") {
            let hex = val
                .trim()
                .strip_prefix("0x")
                .or_else(|| val.trim().strip_prefix("0X"))?;
            return u32::from_str_radix(hex, 16).ok();
        }
    }
    None
}

/// The DSF channel type a PCM input file's channel mask asks for, if any.
fn mask_type(path: &Path, channels: u16) -> Option<u32> {
    let mask = wav_channel_mask(path).or_else(|| flac_channel_mask(path))?;
    dsf_type_for_mask(channels, mask)
}

/// How PCM output is written: the channel mask of the input's layout, and RF64 when the file
/// passes 4 GiB (six channels at 352.8 kHz do after 11 minutes). RF64 is asked for only then:
/// it reserves a chunk in the header, and a smaller file keeps the bytes it always had.
fn pcm_wav_options(info: &DsdInfo, rate: u32, layout: Option<u32>) -> WavOptions {
    let frames = u128::from(info.samples) * u128::from(rate) / u128::from(info.sample_rate.max(1));
    let bytes = frames * u128::from(info.channels) * 3;
    let mut o = WavOptions::new().with_rf64(bytes + (1 << 16) > u128::from(u32::MAX));
    o.mask = layout;
    o
}

#[allow(clippy::too_many_arguments)]
fn write_output(
    input_path: &Path,
    inp: Input,
    out: BufWriter<File>,
    opts: &Options,
    container: Container,
    // (tag built from the input's tags, tag holding only the salvage note)
    tags: (Option<Vec<u8>>, Option<Vec<u8>>),
    progress: &mut impl Progress,
    cancel: &AtomicBool,
) -> Result<Report> {
    let (new_tag, note_only) = tags;
    match opts.output {
        Output::Pcm(rate) => {
            opts.validate()?;
            let Input::Dsd(r) = inp else {
                return Err(Error::Unsupported("PCM output needs DSD input".into()));
            };
            let info = r.info();
            let layout = r
                .channel_type()
                .and_then(|t| wav_mask_for_dsf_type(t, info.channels));
            let wav_opts = pcm_wav_options(&info, rate.hz(), layout);
            let mut w =
                WavWriter::with_options(out, WavFormat::I24, info.channels, rate.hz(), &wav_opts)?;
            let pcm_opts = pcm_options(opts, rate);
            let rep = dsd2pcm::convert::dsd_to_pcm_with(r, &mut w, &pcm_opts, progress, cancel)?;
            w.finish()?;
            Ok(Report {
                in_rate: rep.in_rate,
                out_rate: rep.out_rate,
                seconds: rep.seconds,
                out_samples: rep.out_samples,
                counters: Vec::new(),
                pcm_clipped: rep.clipped,
                input_mean: Vec::new(),
                gaps: Vec::new(),
            })
        }
        Output::Dsd { mult } => {
            let (channels, ctype, meta) = match &inp {
                Input::Dsd(r) => (
                    r.info().channels,
                    r.channel_type(),
                    new_tag.or_else(|| r.metadata().map(<[u8]>::to_vec).or(note_only)),
                ),
                Input::Pcm(r) => (
                    r.info().channels,
                    mask_type(input_path, r.info().channels),
                    new_tag.or(note_only),
                ),
                _ => return Err(unknown_input()),
            };
            let rate = BASE * mult;
            let mut sink: Box<dyn DsdWrite> = match container {
                Container::Dsf => {
                    let mut w = DsfWriter::new(out, channels, rate, ctype)?;
                    w.set_metadata(meta);
                    Box::new(w)
                }
                _ if dff_ids_for_type(ctype, channels).is_some() => {
                    let mut w = DffWriter::new(out, channels, rate)?;
                    let rep = convert_with(inp, &mut w, opts, progress, cancel)?;
                    patch_dff_ids(w.into_inner(), ctype, channels)?;
                    return Ok(rep);
                }
                _ => Box::new(DffWriter::new(out, channels, rate)?),
            };
            convert_with(inp, sink.as_mut(), opts, progress, cancel)
        }
    }
}

/// An [`std::io::ErrorKind::AlreadyExists`] error if `output` exists (a dangling symlink too).
pub(crate) fn refuse_existing(output: &Path) -> Result<()> {
    if output.symlink_metadata().is_err() {
        return Ok(());
    }
    Err(Error::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        format!("{} exists", output.display()),
    )))
}

/// A new temporary file next to `output` (`.dsd-upsample-XXXXXX.part`): the `tempfile` crate
/// chooses the name and removes the file on drop. It is created like any new file (exclusively,
/// with the default mode), so nothing has to be reset when it becomes the output.
pub(crate) fn temp_in(output: &Path) -> Result<tempfile::NamedTempFile> {
    if output.file_name().is_none() {
        return Err(Error::InvalidArgument(format!(
            "output {} is not a file name",
            output.display()
        )));
    }
    let dir = match output.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    Ok(tempfile::Builder::new()
        .prefix(".dsd-upsample-")
        .suffix(".part")
        .make_in(dir, |p| File::create_new(p))
        .map_err(|e| cannot_write(output, &e))?)
}

/// The error `e` with the output's name, of the same kind.
fn cannot_write(output: &Path, e: &std::io::Error) -> std::io::Error {
    std::io::Error::new(e.kind(), format!("cannot write {}: {e}", output.display()))
}

/// A full disk can only be the output's: the error gets its name. Other errors of a conversion may
/// be the input's and stay as they are.
fn name_if_full(output: &Path, e: Error) -> Error {
    match e {
        Error::Io(e) if e.kind() == std::io::ErrorKind::StorageFull => {
            cannot_write(output, &e).into()
        }
        e => e,
    }
}

/// Moves the finished file to `output`: a rename that replaces any existing file, or, with
/// `no_overwrite`, a no-replace move or hard link that fails if `output` exists. On an error
/// the temporary file is removed.
///
/// Overwriting uses `std::fs::rename` and not `TempPath::persist`, which on Windows fails on
/// paths of 260 characters or more (tempfile issue 444).
pub(crate) fn commit(
    mut temp: tempfile::TempPath,
    output: &Path,
    no_overwrite: bool,
) -> Result<()> {
    if no_overwrite {
        commit_no_overwrite(temp, output)?;
    } else {
        std::fs::rename(&temp, output).map_err(|e| cannot_write(output, &e))?;
        temp.disable_cleanup(true);
    }
    sync_dir(output);
    Ok(())
}

/// Moves `temp` to `output` without replacing an existing file.
///
/// On Unix, tries `persist_noclobber` first (`renameat2` with `RENAME_NOREPLACE` on Linux,
/// `renameatx_np` with `RENAME_EXCL` on macOS, falling back to a hard link), then a direct
/// `hard_link` (in case a file system returns `EOPNOTSUPP` to the rename). On Windows, tries
/// `hard_link` first because `tempfile`'s `persist_noclobber` fails on paths of 260 characters
/// or more (tempfile issue 444), then `persist_noclobber` (`MoveFileExW` without
/// `MOVEFILE_REPLACE_EXISTING`). Where neither succeeds, falls back to [`claim_then_rename`].
fn commit_no_overwrite(temp: tempfile::TempPath, output: &Path) -> Result<()> {
    #[cfg(unix)]
    let temp = match persist_no_replace(temp, output) {
        Ok(()) => return Ok(()),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(cannot_write(output, &e.error).into());
        }
        Err(e) => e.path,
    };
    let mut temp = match std::fs::hard_link(&temp, output) {
        // The temporary name is removed on drop.
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(cannot_write(output, &e).into());
        }
        Err(_) => temp,
    };
    #[cfg(not(unix))]
    let mut temp = match persist_no_replace(temp, output) {
        Ok(()) => return Ok(()),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(cannot_write(output, &e.error).into());
        }
        Err(e) => e.path,
    };
    claim_then_rename(&temp, output).map_err(|e| cannot_write(output, &e))?;
    temp.disable_cleanup(true);
    Ok(())
}

/// Moves `temp` to `output` with an atomic rename that refuses an existing name (Linux
/// `renameat2(RENAME_NOREPLACE)`, macOS `renameatx_np(RENAME_EXCL)`, Windows `MoveFileExW`
/// without replace), through `tempfile`.
fn persist_no_replace(
    temp: tempfile::TempPath,
    output: &Path,
) -> std::result::Result<(), tempfile::PathPersistError> {
    temp.persist_noclobber(output)
}

/// Moves `tmp` to `output` only if `output` does not exist, without hard links or a
/// no-replace rename: claims the name with an exclusive create (which fails if it exists),
/// verifies right before the rename that the path still names that same empty file, and
/// renames over it. A tiny window remains between the identity check and the rename.
fn claim_then_rename(tmp: &Path, output: &Path) -> std::io::Result<()> {
    claim_then_rename_with(tmp, output, || {})
}

fn claim_then_rename_with(
    tmp: &Path,
    output: &Path,
    between: impl FnOnce(),
) -> std::io::Result<()> {
    let claim = File::create_new(output)?;
    let ours = same_file::Handle::from_file(claim)?;
    between();
    if !is_same_empty_file(&ours, output) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "output changed before rename",
        ));
    }
    // On Windows, drop our open handle before renaming over it; on Unix, keeping it open
    // prevents the inode from being reused until after the rename.
    #[cfg(not(unix))]
    drop(ours);
    if let Err(e) = std::fs::rename(tmp, output) {
        // Remove the claim, unless someone changed or replaced it meanwhile.
        #[cfg(unix)]
        let remove = is_same_empty_file(&ours, output);
        #[cfg(not(unix))]
        let remove = output
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == 0);
        if remove {
            let _ = std::fs::remove_file(output);
        }
        return Err(e);
    }
    Ok(())
}

/// True only if `output` is a regular (non-symlink), empty file with the same identity as `ours`.
fn is_same_empty_file(ours: &same_file::Handle, output: &Path) -> bool {
    let Ok(meta) = output.symlink_metadata() else {
        return false;
    };
    if !meta.is_file() || meta.len() != 0 {
        return false;
    }
    same_file::Handle::from_path(output).is_ok_and(|current| &current == ours)
}

/// Makes a rename in `file`'s directory durable where the platform allows (best effort).
fn sync_dir(file: &Path) {
    #[cfg(unix)]
    {
        let dir = match file.parent() {
            Some(d) if !d.as_os_str().is_empty() => d,
            _ => Path::new("."),
        };
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = file;
}

/// Whether `a` and `b` name the same existing file: the same path, a symlink to it or a
/// hard link to it (device and inode on Unix, volume serial number and file index on
/// Windows, through the `same-file` crate). `false` if either does not exist.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    same_file::is_same_file(a, b).unwrap_or(false)
}

fn check_common(opts: &Options) -> Result<f64> {
    if !opts.gain_db.is_finite() || !(-120.0..=24.0).contains(&opts.gain_db) {
        return Err(Error::InvalidArgument(format!(
            "gain {} dB is outside -120 to +24 dB",
            opts.gain_db
        )));
    }
    check_filter(opts)?;
    Ok(sbpcm::db_to_linear(opts.gain_db))
}

/// A filter preset other than linear phase needs DSD output and the crate's own decimator.
fn check_filter(opts: &Options) -> Result<()> {
    if opts.modulator != ModulatorKind::Crfb && matches!(opts.output, Output::Pcm(_)) {
        return Err(Error::InvalidArgument(format!(
            "modulator {}: modulators apply to DSD output",
            opts.modulator
        )));
    }
    if opts.input_bound != InputBound::Clip && matches!(opts.output, Output::Pcm(_)) {
        return Err(Error::InvalidArgument(
            "input bound applies to DSD output only".into(),
        ));
    }
    if opts.input_bound != InputBound::Clip && opts.modulator == ModulatorKind::SecondOrder {
        return Err(Error::InvalidArgument(
            "input bound applies to the crfb modulators only, not to second-order".into(),
        ));
    }
    if opts.filter == FilterPreset::Linear {
        return Ok(());
    }
    if matches!(opts.output, Output::Pcm(_)) {
        return Err(Error::InvalidArgument(format!(
            "filter {}: filter presets apply to DSD output",
            opts.filter
        )));
    }
    if opts.cutoff.is_some() {
        return Err(Error::InvalidArgument(format!(
            "filter {} cannot be combined with a decimator cutoff",
            opts.filter
        )));
    }
    Ok(())
}

/// Validates DSD-output options: returns the gain factor, modulator table and input limit.
fn check_dsd(opts: &Options) -> Result<(f64, u32, &'static crate::filters::ModTable, f64)> {
    let gain = check_common(opts)?;
    let Output::Dsd { mult } = opts.output else {
        return Err(Error::InvalidArgument("not a DSD output".into()));
    };
    if !matches!(mult, 64 | 128 | 256 | 512 | 1024) {
        return Err(Error::InvalidArgument(format!(
            "DSD output rate DSD{mult}: 64 (from PCM), 128, 256, 512 or 1024 are supported"
        )));
    }
    let accepted = accepted_orders(opts.band, mult);
    if opts.modulator == ModulatorKind::Crfb && !accepted.contains(&opts.order) {
        let list: Vec<String> = accepted.iter().map(|o| o.to_string()).collect();
        return Err(Error::InvalidArgument(format!(
            "modulator order {}: DSD{mult} output accepts {}",
            opts.order,
            list.join(", ")
        )));
    }
    let limit = opts.input_limit.unwrap_or(DEFAULT_INPUT_LIMIT);
    if !(limit > 0.0 && limit <= 1.0) {
        return Err(Error::InvalidArgument(
            "input limit must be in (0, 1]".into(),
        ));
    }
    let only = opts.modulator.only_rates();
    if let Some(only) = only.filter(|only| !only.contains(&mult)) {
        let list: Vec<String> = only.iter().map(|m| format!("DSD{m}")).collect();
        return Err(Error::InvalidArgument(format!(
            "modulator {} supports {} output only",
            opts.modulator,
            list.join(" and ")
        )));
    }
    match opts.input_bound {
        InputBound::Hard { hold, .. } | InputBound::Soft { hold, .. }
            if !hold.is_finite() || !(hold > 0.0 && hold <= limit) =>
        {
            return Err(Error::InvalidArgument(
                "input bound hold level must be in (0, limit]".into(),
            ));
        }
        _ => {}
    }
    // The earlier wide-band tables stay in tables.rs for the reference-vector test only.
    // The order applies to crfb only.
    let table = match opts.modulator {
        ModulatorKind::CrfbDsd64H144 => &dsd_dsp::dsd64_h144_table::MOD_DSD64_A7_H144,
        ModulatorKind::CrfbDsd128H144 => &dsd_dsp::dsd128_h144_table::MOD_DSD128_A7_H144,
        ModulatorKind::CrfbDsd256H140 => &dsd_dsp::dsd256_h140_table::MOD_DSD256_A8_H140,
        ModulatorKind::CrfbDsd64O8 => &dsd_dsp::dsd64_o8_table::MOD_DSD64_A8_H142,
        ModulatorKind::Search4N9 if mult == 128 => &dsd_dsp::search::MOD_DSD128_N9,
        ModulatorKind::Search4N9 => &dsd_dsp::search::MOD_DSD64_N9,
        m => {
            let order = if m == ModulatorKind::Crfb {
                opts.order
            } else {
                default_order(opts.output)
            };
            tables::modulator(mult, order, false)
                .ok_or_else(|| Error::InvalidArgument("no modulator table".into()))?
        }
    };
    Ok((gain, mult, table, limit))
}

/// Builds one channel's front end and the scale applied to its output.
type FrontMaker = Box<dyn Fn() -> Result<(Front, f64)>>;

enum Front {
    Sb(Box<sbpcm::Decimator>),
    Own(OwnDecimator),
    Pcm,
    Resample(Box<Resampler>),
}

/// Packs bits MSB-first after dropping `skip` bits, up to `left` bits.
pub(crate) struct Packer {
    pub(crate) skip: u64,
    pub(crate) left: u64,
    /// Bits taken after the skip.
    pub(crate) taken: u64,
    pub(crate) acc: u8,
    pub(crate) nacc: u8,
    pub(crate) out: Vec<u8>,
}

impl Packer {
    #[inline(always)]
    fn put(&mut self, bit: bool) {
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        if self.left == 0 {
            return;
        }
        self.left -= 1;
        self.taken += 1;
        self.acc = (self.acc << 1) | u8::from(bit);
        self.nacc += 1;
        if self.nacc == 8 {
            self.out.push(self.acc);
            self.acc = 0;
            self.nacc = 0;
        }
    }
    pub(crate) fn done(&self) -> bool {
        self.skip == 0 && self.left == 0
    }
    fn flush_partial(&mut self) {
        if self.nacc > 0 {
            // The bits past the last sample are padding. Fill them with the idle pattern
            // (0x69's bits), not zeros: DFF carries no bit count, so a reader plays them,
            // and a run of zeros is a full-scale negative step.
            self.out
                .push((self.acc << (8 - self.nacc)) | (0x69 & (0xFF >> self.nacc)));
            self.acc = 0;
            self.nacc = 0;
        }
    }
}

/// One channel's front end, gain, interpolators and dither.
pub(crate) struct FrontStage {
    front: Front,
    scale: f64,
    interps: Vec<Box<dyn RateFilter>>,
    dither: Option<TpdfDither>,
    /// Room filter: applied before the interpolator with this index.
    room: Option<(usize, Convolver)>,
    front_out: Vec<f64>,
    a: Vec<f64>,
    b: Vec<f64>,
}

/// One channel's modulator and bit packer.
pub(crate) struct ModStage {
    pub(crate) modulator: Shaper,
    pub(crate) packer: Packer,
    pub(crate) flushed: bool,
}

/// An input chunk of one channel.
pub(crate) enum Chunk {
    Dsd(Vec<u8>),
    Pcm(Vec<f64>),
}

/// A borrowed input chunk of one channel.
#[derive(Clone, Copy)]
pub(crate) enum ChunkRef<'a> {
    Dsd(&'a [u8]),
    Pcm(&'a [f64]),
}

impl Chunk {
    fn as_ref(&self) -> ChunkRef<'_> {
        match self {
            Chunk::Dsd(x) => ChunkRef::Dsd(x),
            Chunk::Pcm(x) => ChunkRef::Pcm(x),
        }
    }
}

impl FrontStage {
    /// Runs the chunk through the front end and passes the modulator input to `sink` in
    /// blocks of at most `BLOCK` front-end samples, so that every stage's buffer stays in
    /// cache; each stage is a stream, so the blocking does not change the output.
    pub(crate) fn process(&mut self, input: &Chunk, sink: &mut impl FnMut(&[f64])) {
        self.process_ref(input.as_ref(), sink);
    }

    /// [`FrontStage::process`] for a borrowed chunk.
    pub(crate) fn process_ref(&mut self, input: ChunkRef<'_>, sink: &mut impl FnMut(&[f64])) {
        self.front_out.clear();
        match (&mut self.front, input) {
            (Front::Sb(d), ChunkRef::Dsd(x)) => d.push(x, &mut self.front_out),
            (Front::Own(d), ChunkRef::Dsd(x)) => d.push(x, &mut self.front_out),
            (Front::Pcm, ChunkRef::Pcm(x)) => self.front_out.extend_from_slice(x),
            (Front::Resample(r), ChunkRef::Pcm(x)) => r.process(x, &mut self.front_out),
            _ => {}
        }
        let s = self.scale;
        for blk in self.front_out.chunks(BLOCK) {
            self.a.clear();
            self.a.extend(blk.iter().map(|v| v * s));
            for (i, it) in self.interps.iter_mut().enumerate() {
                if let Some((at, conv)) = self.room.as_mut() {
                    if *at == i {
                        self.b.clear();
                        conv.process(&self.a, &mut self.b);
                        std::mem::swap(&mut self.a, &mut self.b);
                    }
                }
                self.b.clear();
                it.process(&self.a, &mut self.b);
                std::mem::swap(&mut self.a, &mut self.b);
            }
            if self.a.is_empty() {
                continue;
            }
            if let Some(rng) = &mut self.dither {
                rng.add_to(&mut self.a);
            }
            sink(&self.a);
        }
    }
}

/// The modulator of a channel. An enum and not a `Box<dyn BitModulator>`: the bits go straight
/// into the packer inside the modulator's loop. Through the trait they were first collected in a
/// vector, which cost 9 to 18 % of the speed (versions between 0.2.0 and 0.3.0).
// One value per channel: its size does not matter.
#[allow(clippy::large_enum_variant)]
pub(crate) enum Shaper {
    Crfb(Modulator),
    Search(SearchModulator),
    SecondOrder(SecondOrder),
}

impl Shaper {
    pub(crate) fn counters(&self) -> Counters {
        match self {
            Shaper::Crfb(m) => m.counters,
            Shaper::Search(m) => m.counters,
            Shaper::SecondOrder(m) => m.counters(),
        }
    }
}

impl ModStage {
    /// Output samples by which this channel lags its input: the filters' delay, which the packer
    /// takes off, and the modulator's own, by which its bits come late.
    pub(crate) fn delay(&self) -> u64 {
        self.packer.skip
            + match self.modulator {
                Shaper::Search(_) => u64::from(DECISION_DELAY),
                Shaper::Crfb(_) | Shaper::SecondOrder(_) => 0,
            }
    }

    pub(crate) fn process(&mut self, u: &[f64]) {
        let p = &mut self.packer;
        match &mut self.modulator {
            Shaper::Crfb(m) => m.run(u, &mut |bit| p.put(bit)),
            Shaper::Search(m) => m.run(u, &mut |bit| p.put(bit)),
            Shaper::SecondOrder(m) => m.run(u, &mut |bit| p.put(bit)),
        }
    }

    /// Ends a chunk: flushes the last partial byte once the output is complete, and
    /// returns the chunk's bytes and whether the output is complete.
    pub(crate) fn end_chunk(&mut self) -> (Vec<u8>, bool) {
        let done = self.packer.done();
        if done && !self.flushed {
            self.packer.flush_partial();
            self.flushed = true;
        }
        (std::mem::take(&mut self.packer.out), done)
    }

    /// [`ModStage::end_chunk`] that appends the bytes to `out` and keeps the packer's
    /// buffer, so that a warmed-up stage does not allocate.
    pub(crate) fn end_chunk_into(&mut self, out: &mut Vec<u8>) -> bool {
        let done = self.packer.done();
        if done && !self.flushed {
            self.packer.flush_partial();
            self.flushed = true;
        }
        out.extend_from_slice(&self.packer.out);
        self.packer.out.clear();
        done
    }
}

/// Front-end samples per block through the interpolators and the modulator.
const BLOCK: usize = 1024;

fn interp_table(out_rate: u32) -> Option<&'static crate::filters::InterpTable> {
    Some(match out_rate {
        176_400 => &tables::HB_176400,
        352_800 => &tables::HB_352800,
        705_600 => &tables::HB_705600,
        1_411_200 => &tables::HB_1411200,
        2_822_400 => &tables::HB_2822400,
        5_644_800 => &tables::HB_5644800,
        11_289_600 => &tables::HB_11289600,
        22_579_200 => &tables::HB_22579200,
        45_158_400 => &tables::HB_45158400,
        _ => return None,
    })
}

/// The format of an input stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InputFormat {
    /// DSD, MSB-first bytes per channel, at `rate` Hz (DSD64, DSD128 or DSD256).
    Dsd {
        /// Sample rate in Hz.
        rate: u32,
    },
    /// PCM, `f64` samples with full scale at +-1.0, at `rate` Hz: 44.1, 88.2, 176.4 or
    /// 352.8 kHz, or 48, 96, 192 or 384 kHz (resampled by 147/160 to the 44.1 kHz family
    /// first).
    Pcm {
        /// Sample rate in Hz.
        rate: u32,
    },
}

impl InputFormat {
    /// The sample rate in Hz.
    pub fn rate(self) -> u32 {
        match self {
            InputFormat::Dsd { rate } | InputFormat::Pcm { rate } => rate,
        }
    }
}

/// The per-channel stages of one conversion, before the output length is known.
pub(crate) struct Built {
    pub fronts: Vec<FrontStage>,
    pub mods: Vec<ModStage>,
    pub fout: u32,
    /// PCM frames per input chunk (and per idle chunk at the end).
    pub pcm_chunk: usize,
}

/// Validates the settings and builds the stages for `channels` channels of `fmt`.
pub(crate) fn build(fmt: InputFormat, channels: u16, opts: &Options) -> Result<Built> {
    build_range(fmt, channels, 0, channels, opts)
}

/// Like [`build`], for the `count` channels from index `first` of a stream of `channels`
/// channels: each channel's dither sequence and room taps come from its index in the whole.
pub(crate) fn build_range(
    fmt: InputFormat,
    channels: u16,
    first: u16,
    count: u16,
    opts: &Options,
) -> Result<Built> {
    let (gain, mult, table, limit) = check_dsd(opts)?;
    let fout = BASE * mult;
    if mult == 64 && matches!(fmt, InputFormat::Dsd { .. }) {
        return Err(Error::Unsupported(
            "DSD64 output is for PCM input (DSD input is already DSD64 or higher)".into(),
        ));
    }
    if !(1..=MAX_CHANNELS).contains(&channels) {
        return Err(Error::Unsupported(format!(
            "{channels} channels (1 to {MAX_CHANNELS} are supported)"
        )));
    }
    // front end, first PCM rates, and the front end's delay in samples at its output rate
    let (mk_front, first_rates, front_delay): (FrontMaker, &[u32], (u64, u32)) = match fmt {
        InputFormat::Dsd { rate } => {
            let cut = opts.cutoff;
            let filter = opts.filter;
            let mk: FrontMaker = match rate {
                r if r == 64 * BASE => match cut {
                    Some(cut) => Box::new(move || {
                        Ok((
                            Front::Sb(Box::new(sbpcm::Decimator::new(PcmRate::Hz352800, cut)?)),
                            sbpcm::GRID_TO_UNIT * gain,
                        ))
                    }),
                    None => Box::new(move || {
                        Ok((Front::Own(OwnDecimator::new(filter.decimator(64))), gain))
                    }),
                },
                r if r == 128 * BASE => Box::new(move || {
                    Ok((Front::Own(OwnDecimator::new(filter.decimator(128))), gain))
                }),
                r if r == 256 * BASE => Box::new(move || {
                    Ok((Front::Own(OwnDecimator::new(filter.decimator(256))), gain))
                }),
                _ => {
                    return Err(Error::Unsupported(format!(
                        "DSD input at {rate} Hz (DSD64, DSD128 and DSD256 of 44.1 kHz so far)"
                    )))
                }
            };
            (mk, &[], (0, PCM_RATE))
        }
        InputFormat::Pcm { rate } => {
            // the 48 kHz family is resampled to the 44.1 kHz-family rate below it
            let (base, resample) = match rate {
                48_000 | 96_000 | 192_000 | 384_000 => (rate / RESAMPLE_DOWN * RESAMPLE_UP, true),
                _ => (rate, false),
            };
            let steep: &[u32] = match base {
                44_100 => &[88_200, 176_400, 352_800],
                88_200 => &[176_400, 352_800],
                176_400 => &[352_800],
                352_800 => &[],
                other => {
                    return Err(Error::Unsupported(format!(
                        "PCM input at {other} Hz (44.1, 88.2, 176.4, 352.8, 48, 96, 192 or 384 \
                         kHz are supported)"
                    )))
                }
            };
            if resample {
                let t = &resample_table::RESAMPLE_147;
                let d = Resampler::delay(t, RESAMPLE_DOWN as usize) as u64;
                let mk: FrontMaker = Box::new(move || {
                    Ok((
                        Front::Resample(Box::new(Resampler::new(t, RESAMPLE_DOWN as usize))),
                        0.5 * gain,
                    ))
                });
                (mk, steep, (d, base))
            } else {
                (
                    Box::new(move || Ok((Front::Pcm, 0.5 * gain))),
                    steep,
                    (0, base),
                )
            }
        }
    };
    // interpolator plan: PCM-input stages (first one steep), then half-bands to fout
    let mut plan: Vec<&'static crate::filters::InterpTable> = Vec::new();
    for (k, &r) in first_rates.iter().enumerate() {
        plan.push(if k == 0 {
            opts.filter.steep(r)
        } else {
            interp_table(r).ok_or_else(|| Error::InvalidArgument("rate plan".into()))?
        });
    }
    let mut r = PCM_RATE * 2;
    while r <= fout {
        plan.push(interp_table(r).ok_or_else(|| Error::InvalidArgument("rate plan".into()))?);
        r *= 2;
    }
    // room filter: where in the chain it works, and the plan of its transforms
    let room = match &opts.room {
        None => None,
        Some(r) => {
            let mut rates = vec![front_delay.1];
            rates.extend_from_slice(first_rates);
            let at = rates.iter().position(|&x| x == r.rate()).ok_or_else(|| {
                let list: Vec<String> = rates.iter().map(|x| x.to_string()).collect();
                Error::InvalidArgument(format!(
                    "room filter at {} Hz does not fit this conversion, which has the PCM \
                     signal at {} Hz (make the filter for one of these rates)",
                    r.rate(),
                    list.join(", ")
                ))
            })?;
            if r.channels() != 1 && r.channels() != usize::from(channels) {
                return Err(Error::InvalidArgument(format!(
                    "room filter with {} channels for {channels} channels of audio (it needs 1 \
                     or {channels})",
                    r.channels()
                )));
            }
            Some((
                at,
                r.rate(),
                dsd_dsp::convolve::ConvolverPlan::new(),
                Arc::clone(r),
            ))
        }
    };
    let room_delay = room.as_ref().map_or(0, |(_, rate, _, r)| {
        r.delay() as u64 * u64::from(fout / rate)
    });
    let delay: u64 = plan
        .iter()
        .map(|t| t.delay as u64 * u64::from(fout / t.out_rate))
        .sum::<u64>()
        + front_delay.0 * u64::from(fout / front_delay.1)
        + room_delay;
    if count == 0 || u32::from(first) + u32::from(count) > u32::from(channels) {
        return Err(Error::InvalidArgument(format!(
            "{count} channels from channel {first} do not fit a stream of {channels} channels"
        )));
    }
    let ch = usize::from(count);
    let mut fronts = Vec::with_capacity(ch);
    let mut mods = Vec::with_capacity(ch);
    for c in usize::from(first)..usize::from(first) + ch {
        let (front, scale) = mk_front()?;
        fronts.push(FrontStage {
            front,
            scale,
            interps: plan
                .iter()
                .map(|t| Box::new(Interpolator::new(t)) as Box<dyn RateFilter>)
                .collect(),
            dither: opts
                .dither
                .then(|| TpdfDither::new(0x5EED_0000_0000_0000 ^ c as u64)),
            room: room
                .as_ref()
                .map(|(at, _, rp, r)| (*at, rp.convolver(r.taps(c)))),
            front_out: Vec::new(),
            a: Vec::new(),
            b: Vec::new(),
        });
        mods.push(ModStage {
            modulator: match opts.modulator {
                ModulatorKind::Crfb
                | ModulatorKind::CrfbDsd64H144
                | ModulatorKind::CrfbDsd128H144
                | ModulatorKind::CrfbDsd256H140
                | ModulatorKind::CrfbDsd64O8 => Shaper::Crfb(
                    Modulator::new(table, limit)
                        .for_rate(mult)
                        .with_bound(opts.input_bound),
                ),
                ModulatorKind::Search4N9 => Shaper::Search(
                    SearchModulator::new(table, limit)
                        .for_rate(mult)
                        .with_bound(opts.input_bound),
                ),
                ModulatorKind::SecondOrder => {
                    Shaper::SecondOrder(SecondOrder::new(limit).for_rate(mult))
                }
                // `ModulatorKind` is `#[non_exhaustive]` in `dsd-dsp`: a kind added there
                // needs an arm here, so an unknown one falls back to the default.
                _ => Shaper::Crfb(
                    Modulator::new(table, limit)
                        .for_rate(mult)
                        .with_bound(opts.input_bound),
                ),
            },
            packer: Packer {
                skip: delay,
                left: u64::MAX,
                taken: 0,
                acc: 0,
                nacc: 0,
                out: Vec::new(),
            },
            flushed: false,
        });
    }
    Ok(Built {
        fronts,
        mods,
        fout,
        pcm_chunk: (fmt.rate() / 16).max(1024) as usize,
    })
}

/// Output samples for `n_in` input samples at `in_rate`.
pub(crate) fn output_len(n_in: u64, in_rate: u32, fout: u32) -> Result<u64> {
    u64::try_from(u128::from(n_in) * u128::from(fout) / u128::from(in_rate))
        .map_err(|_| Error::Unsupported("input too long".into()))
}

/// The error a cancelled conversion returns (see [`is_cancelled`]).
pub fn cancelled() -> Error {
    Error::Cancelled
}

/// Whether `e` is the error of a cancelled conversion.
pub fn is_cancelled(e: &Error) -> bool {
    matches!(e, Error::Cancelled)
}

/// Converts any supported input to DSD64 (from PCM), DSD128 or DSD256 into `sink` (which
/// is finished).
///
/// A source that ends before the length it declares is an error, at its end: the output
/// never extends past what the source delivered.
pub fn convert(input: Input, sink: &mut dyn DsdWrite, opts: &Options) -> Result<Report> {
    convert_with(
        input,
        sink,
        opts,
        &mut prodash::progress::Discard,
        &AtomicBool::new(false),
    )
}

/// [`convert`] with progress and cancellation: `progress` is initialised with the output
/// samples per channel and set to the samples written after every chunk; once `cancel` is
/// set the conversion stops at the next chunk with [`cancelled`].
pub fn convert_with(
    input: Input,
    sink: &mut dyn DsdWrite,
    opts: &Options,
    progress: &mut impl Progress,
    cancel: &AtomicBool,
) -> Result<Report> {
    if opts.salvage {
        return Err(Error::InvalidArgument(
            "salvage applies to file conversions (convert_file_to), not to convert()".into(),
        ));
    }
    let (fmt, channels, n_in) = match &input {
        Input::Dsd(r) => {
            let i = r.info();
            (
                InputFormat::Dsd {
                    rate: i.sample_rate,
                },
                i.channels,
                i.samples,
            )
        }
        Input::Pcm(r) => {
            let i = r.info();
            (
                InputFormat::Pcm {
                    rate: i.sample_rate,
                },
                i.channels,
                i.frames,
            )
        }
        _ => return Err(unknown_input()),
    };
    let Built {
        fronts,
        mut mods,
        fout,
        pcm_chunk,
    } = build(fmt, channels, opts)?;
    let in_rate = fmt.rate();
    let n_out = output_len(n_in, in_rate, fout)?;
    for m in &mut mods {
        m.packer.left = n_out;
    }
    let idle = match fmt {
        InputFormat::Dsd { .. } => 8 * IDLE_BYTES,
        InputFormat::Pcm { .. } => pcm_chunk,
    };
    let delay = mods.first().map_or(0, ModStage::delay);
    let mut reader = ChunkReader {
        input,
        ch: usize::from(channels),
        eof: false,
        pcm_chunk,
        flushes: 0,
        max_flushes: max_flushes(delay, idle, in_rate, fout),
        declared: n_in,
        mean: Mean::new(usize::from(channels)),
    };
    progress.init(Some(usize::try_from(n_out).unwrap_or(usize::MAX)), None);
    let mut tick = Tick {
        progress: &*progress,
        cancel,
        done: 0,
        total: n_out,
    };
    let counters = if opts.threads {
        run_pipelined(&mut reader, fronts, mods, sink, &mut tick)?
    } else {
        run_serial(&mut reader, fronts, mods, sink, &mut tick)?
    };
    sink.finish(n_out)?;
    Ok(Report {
        in_rate,
        out_rate: fout,
        seconds: n_in as f64 / f64::from(in_rate),
        out_samples: n_out,
        counters,
        pcm_clipped: Vec::new(),
        input_mean: reader.mean.get(),
        gaps: Vec::new(),
    })
}

/// Progress reporting after each written chunk.
struct Tick<'a> {
    progress: &'a dyn prodash::Count,
    cancel: &'a AtomicBool,
    done: u64,
    total: u64,
}

impl Tick<'_> {
    /// Records `bytes` written per channel; an error if the caller cancels.
    fn written(&mut self, bytes: usize) -> Result<()> {
        self.done = (self.done + 8 * bytes as u64).min(self.total);
        self.progress
            .set(usize::try_from(self.done).unwrap_or(usize::MAX));
        if self.cancel.load(Ordering::Relaxed) {
            return Err(cancelled());
        }
        Ok(())
    }
}

/// Most channels per stream (Super Audio CD and DSF allow 6).
const MAX_CHANNELS: u16 = 6;

/// Idle chunks fed after the end of the input beyond those that cover the filters' delay
/// before giving up ([`max_flushes`]).
const FLUSH_MARGIN: u64 = 64;

/// Most idle chunks to feed after the end of the input: enough for `delay` output samples (the
/// filters' delay, which a room filter can stretch to 131071 samples at its own rate) plus
/// [`FLUSH_MARGIN`]. `chunk` is the length of an idle chunk in input samples.
pub(crate) fn max_flushes(delay: u64, chunk: usize, in_rate: u32, fout: u32) -> u64 {
    let out = u128::from(delay) * u128::from(in_rate);
    let per_chunk = chunk.max(1) as u128 * u128::from(fout);
    out.div_ceil(per_chunk) as u64 + FLUSH_MARGIN
}

/// Bytes per channel of an idle DSD chunk after the end of the input.
pub(crate) const IDLE_BYTES: usize = 8192;

/// The mean of the input per channel ([`Report::input_mean`]), over the input only (not the
/// idle chunks after its end).
struct Mean {
    /// PCM: the sum of the samples. DSD: ones minus zeros.
    sum: Vec<f64>,
    /// Samples per channel.
    n: u64,
}

impl Mean {
    fn new(ch: usize) -> Mean {
        Mean {
            sum: vec![0.0; ch],
            n: 0,
        }
    }

    /// DSD bytes: each bit is +1 or -1, so a byte adds 2 x its ones minus 8.
    fn dsd(&mut self, bufs: &[Vec<u8>], got: usize) {
        for (s, b) in self.sum.iter_mut().zip(bufs) {
            let ones: u64 = b[..got].iter().map(|x| u64::from(x.count_ones())).sum();
            *s += 2.0 * ones as f64 - 8.0 * got as f64;
        }
        self.n += 8 * got as u64;
    }

    fn pcm(&mut self, bufs: &[Vec<f64>], got: usize) {
        for (s, b) in self.sum.iter_mut().zip(bufs) {
            *s += b[..got].iter().sum::<f64>();
        }
        self.n += got as u64;
    }

    fn get(&self) -> Vec<f64> {
        let n = self.n.max(1) as f64;
        self.sum.iter().map(|s| s / n).collect()
    }
}

/// Refuses a read that did not append exactly `got` samples to every channel (a custom
/// source breaking the reader contract): the stages and the sink need equal lengths.
fn same_lengths(lens: impl Iterator<Item = usize>, got: usize) -> Result<()> {
    for (c, n) in lens.enumerate() {
        if n != got {
            return Err(Error::Format(format!(
                "the source returned {got} samples per channel but gave channel {c} {n}"
            )));
        }
    }
    Ok(())
}

/// Reads input chunks, then idle chunks after the end of the input.
struct ChunkReader {
    input: Input,
    ch: usize,
    eof: bool,
    pcm_chunk: usize,
    flushes: u64,
    /// Idle chunks allowed ([`max_flushes`]).
    max_flushes: u64,
    /// Samples per channel the source declared (DSD: bits; PCM: frames).
    declared: u64,
    mean: Mean,
}

impl ChunkReader {
    /// Refuses a source that ends before the length it declared, at its end and before any
    /// idle chunk: the output is bounded by the samples the source delivered, never by the
    /// length it claims (a few bytes declaring hours of audio would otherwise be converted
    /// as silence, up to [`max_flushes`] idle chunks of it).
    fn check_end(&self) -> Result<()> {
        if self.mean.n < self.declared {
            return Err(Error::Format(format!(
                "input ended after {} of {} samples per channel it declared",
                self.mean.n, self.declared
            )));
        }
        Ok(())
    }

    /// The next chunk of every channel.
    fn next(&mut self) -> Result<Vec<Chunk>> {
        if self.eof {
            self.flushes += 1;
            // `max_flushes` idle chunks cover every filter's delay. A source that delivered less
            // than it declared is refused before the first one (`check_end`); this limit is
            // a backstop, so the output can never grow with silence.
            if self.flushes > self.max_flushes {
                return Err(Error::Format(
                    "input ended before its declared length".into(),
                ));
            }
        }
        match &mut self.input {
            Input::Dsd(rd) => {
                let mut bufs = vec![Vec::<u8>::new(); self.ch];
                let got = if self.eof {
                    0
                } else {
                    rd.read_bytes(32_768, &mut bufs)?
                };
                same_lengths(bufs.iter().map(Vec::len), got)?;
                if got == 0 {
                    if !self.eof {
                        self.check_end()?;
                    }
                    self.eof = true;
                    for b in &mut bufs {
                        b.resize(IDLE_BYTES, IDLE);
                    }
                } else {
                    self.mean.dsd(&bufs, got);
                }
                Ok(bufs.into_iter().map(Chunk::Dsd).collect())
            }
            Input::Pcm(rd) => {
                let mut bufs = vec![Vec::<f64>::new(); self.ch];
                let got = if self.eof {
                    0
                } else {
                    rd.read_frames(self.pcm_chunk, &mut bufs)?
                };
                same_lengths(bufs.iter().map(Vec::len), got)?;
                if got == 0 {
                    if !self.eof {
                        self.check_end()?;
                    }
                    self.eof = true;
                    for b in &mut bufs {
                        b.resize(self.pcm_chunk, 0.0);
                    }
                } else {
                    self.mean.pcm(&bufs, got);
                }
                Ok(bufs.into_iter().map(Chunk::Pcm).collect())
            }
            _ => Err(unknown_input()),
        }
    }
}

/// Everything on the calling thread.
fn run_serial(
    reader: &mut ChunkReader,
    mut fronts: Vec<FrontStage>,
    mut mods: Vec<ModStage>,
    sink: &mut dyn DsdWrite,
    tick: &mut Tick<'_>,
) -> Result<Vec<Counters>> {
    loop {
        let chunks = reader.next()?;
        let mut out = Vec::with_capacity(chunks.len());
        let mut done = false;
        for ((f, m), x) in fronts.iter_mut().zip(mods.iter_mut()).zip(&chunks) {
            f.process(x, &mut |u| m.process(u));
            let (bytes, d) = m.end_chunk();
            out.push(bytes);
            done = d;
        }
        if !out[0].is_empty() {
            sink.write_bytes(&out)?;
            tick.written(out[0].len())?;
        }
        if done {
            return Ok(mods.iter().map(|m| m.modulator.counters()).collect());
        }
    }
}

/// Chunks in flight between reading and writing.
const LAG: usize = 3;

/// Front-end to modulator messages.
enum Block {
    Samples(Vec<f64>),
    EndChunk,
}

/// Two threads per channel: front end (decimator, interpolators, dither) and modulator,
/// joined by bounded queues; the calling thread reads and writes, `LAG` chunks behind.
/// Each stage sees the same samples in the same order as in [`run_serial`], so the output
/// is the same.
fn run_pipelined(
    reader: &mut ChunkReader,
    fronts: Vec<FrontStage>,
    mods: Vec<ModStage>,
    sink: &mut dyn DsdWrite,
    tick: &mut Tick<'_>,
) -> Result<Vec<Counters>> {
    use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
    std::thread::scope(|s| {
        let mut to_front: Vec<SyncSender<Chunk>> = Vec::new();
        let mut from_mod: Vec<Receiver<(Vec<u8>, bool)>> = Vec::new();
        let mut handles = Vec::new();
        let mut front_handles = Vec::new();
        for (mut f, mut m) in fronts.into_iter().zip(mods) {
            let (tx_in, rx_in) = sync_channel::<Chunk>(LAG + 1);
            let (tx_blk, rx_blk) = sync_channel::<Block>(64);
            let (tx_free, rx_free) = sync_channel::<Vec<f64>>(64);
            let (tx_out, rx_out) = sync_channel::<(Vec<u8>, bool)>(LAG + 1);
            front_handles.push(s.spawn(move || {
                for x in rx_in {
                    let mut ok = true;
                    f.process(&x, &mut |u| {
                        let mut v = rx_free.try_recv().unwrap_or_default();
                        v.clear();
                        v.extend_from_slice(u);
                        ok &= tx_blk.send(Block::Samples(v)).is_ok();
                    });
                    if !ok || tx_blk.send(Block::EndChunk).is_err() {
                        break;
                    }
                }
            }));
            handles.push(s.spawn(move || {
                for b in rx_blk {
                    match b {
                        Block::Samples(v) => {
                            m.process(&v);
                            let _ = tx_free.try_send(v);
                        }
                        Block::EndChunk => {
                            if tx_out.send(m.end_chunk()).is_err() {
                                break;
                            }
                        }
                    }
                }
                m.modulator.counters()
            }));
            to_front.push(tx_in);
            from_mod.push(rx_out);
        }
        let result = (|| -> Result<()> {
            let mut in_flight = 0usize;
            loop {
                if in_flight <= LAG {
                    for (tx, x) in to_front.iter().zip(reader.next()?) {
                        tx.send(x)
                            .map_err(|_| Error::InvalidArgument("worker stopped".into()))?;
                    }
                    in_flight += 1;
                    continue;
                }
                let mut out = Vec::with_capacity(from_mod.len());
                let mut done = false;
                for rx in &from_mod {
                    let (bytes, d) = rx
                        .recv()
                        .map_err(|_| Error::InvalidArgument("worker stopped".into()))?;
                    out.push(bytes);
                    done = d;
                }
                in_flight -= 1;
                if !out[0].is_empty() {
                    sink.write_bytes(&out)?;
                    tick.written(out[0].len())?;
                }
                if done {
                    return Ok(());
                }
            }
        })();
        // Closing the queues ends the workers.
        drop(to_front);
        drop(from_mod);
        let counters: Vec<Counters> = handles
            .into_iter()
            .map(|h| h.join().expect("modulator thread panicked"))
            .collect();
        // The scope already waits for every worker's closure (and so for its buffers); the
        // joins also wait for the front-end threads themselves, so that none is still
        // exiting when the conversion returns.
        for h in front_handles {
            h.join().expect("front-end thread panicked");
        }
        result.map(|()| counters)
    })
}

#[cfg(test)]
mod file_tests {
    #[test]
    fn partial_last_byte_is_padded_with_idle_bits() {
        let mut p = Packer {
            skip: 0,
            left: 3,
            taken: 0,
            acc: 0,
            nacc: 0,
            out: Vec::new(),
        };
        for b in [true, false, true] {
            p.put(b);
        }
        p.flush_partial();
        // three sample bits 101, then the low five bits of 0x69 (0b0110_1001 -> 0_1001)
        assert_eq!(p.out, vec![0b1010_1001]);
    }

    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::Builder::new()
            .prefix(&format!("dsdup-{name}-"))
            .tempdir()
            .unwrap();
        let d = t.path().to_path_buf();
        (t, d)
    }

    /// The temporary file is hidden, next to the output and gone when dropped.
    #[test]
    fn temp_file_is_next_to_the_output_and_removed_on_drop() {
        let (_guard, d) = scratch("temp");
        let out = d.join("song.dsf");
        let t = temp_in(&out).unwrap();
        let name = t.path().file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(t.path().parent().unwrap(), d);
        assert!(
            name.starts_with(".dsd-upsample-") && name.ends_with(".part"),
            "{name}"
        );
        let p = t.path().to_path_buf();
        drop(t);
        assert!(!p.exists());
    }

    /// Same path, symlink and hard link are the same file; a copy and a missing path are
    /// not. (On Windows the `same-file` crate compares volume and file index; checked on
    /// the Windows VM, not here.)
    #[cfg(unix)]
    #[test]
    fn same_file_sees_links() {
        let (_guard, d) = scratch("same");
        let a = d.join("a.dsf");
        std::fs::write(&a, b"x").unwrap();
        let hard = d.join("hard.dsf");
        std::fs::hard_link(&a, &hard).unwrap();
        let soft = d.join("soft.dsf");
        std::os::unix::fs::symlink(&a, &soft).unwrap();
        let copy = d.join("copy.dsf");
        std::fs::write(&copy, b"x").unwrap();
        assert!(same_file(&a, &a));
        assert!(same_file(&a, &hard));
        assert!(same_file(&soft, &a));
        assert!(!same_file(&a, &copy));
        assert!(!same_file(&a, &d.join("missing.dsf")));
    }

    /// A DSF header whose fmt chunk size puts the data chunk's offset past u64 or past the
    /// end of the file is refused as damaged (Format), not wrapped (release), panicked on
    /// (overflow checks) or passed on as a seek's I/O error.
    #[test]
    fn dsf_data_len_refuses_overflowing_fmt_size() {
        let (_guard, d) = scratch("fmtsize");
        let f = d.join("bad.dsf");
        let mut h = vec![0u8; 92];
        h[..4].copy_from_slice(b"DSD ");
        h[28..32].copy_from_slice(b"fmt ");
        h[32..40].copy_from_slice(&(u64::MAX - 10).to_le_bytes());
        h[72..76].copy_from_slice(&4096u32.to_le_bytes());
        std::fs::write(&f, &h).unwrap();
        let e = dsf_data_len(&f).unwrap_err();
        assert!(matches!(e, Error::Format(_)), "{e:?}");
        // Offsets past the end of the file, up to u64::MAX, are damaged headers too, not I/O
        // errors (a seek past 2^63, or past the file system's largest file, fails with one).
        for size in [1 << 40, (1u64 << 63) - 28, 1 << 63, u64::MAX - 28] {
            h[32..40].copy_from_slice(&size.to_le_bytes());
            std::fs::write(&f, &h).unwrap();
            let e = dsf_data_len(&f).unwrap_err();
            assert!(matches!(e, Error::Format(_)), "fmt size {size}: {e:?}");
        }
        // An offset at the end of the file is read as usual: no data chunk there.
        h[32..40].copy_from_slice(&(92u64 - 28).to_le_bytes());
        std::fs::write(&f, &h).unwrap();
        assert!(matches!(dsf_data_len(&f), Ok(None)));
    }

    /// The no-hard-link fallback of no_overwrite: moves into a free name, refuses an
    /// existing one and leaves both files as they were.
    #[test]
    fn claim_then_rename_never_replaces() {
        let (_guard, d) = scratch("claim");
        let (tmp, out) = (d.join("t.part"), d.join("t.dsf"));
        std::fs::write(&tmp, b"new").unwrap();
        std::fs::write(&out, b"old").unwrap();
        let e = claim_then_rename(&tmp, &out).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&out).unwrap(), b"old");
        assert_eq!(std::fs::read(&tmp).unwrap(), b"new");
        std::fs::remove_file(&out).unwrap();
        claim_then_rename(&tmp, &out).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"new");
        assert!(!tmp.exists());
    }

    /// The claim fallback refuses to rename if the empty claim file is replaced, written to,
    /// swapped for a symlink, or removed before the rename.
    #[test]
    fn claim_then_rename_refuses_changed_claim() {
        let (_guard, d) = scratch("claim-race");
        let (tmp, out) = (d.join("t.part"), d.join("t.dsf"));
        std::fs::write(&tmp, b"new").unwrap();

        // Replaced with a different empty file.
        let other = d.join("other");
        std::fs::write(&other, b"").unwrap();
        let other_id = same_file::Handle::from_path(&other).unwrap();
        let e = claim_then_rename_with(&tmp, &out, || {
            std::fs::rename(&other, &out).unwrap();
        })
        .unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(same_file::Handle::from_path(&out).unwrap(), other_id);
        assert_eq!(std::fs::read(&out).unwrap(), b"");
        assert_eq!(std::fs::read(&tmp).unwrap(), b"new");
        std::fs::remove_file(&out).unwrap();

        // Replaced with a non-empty file.
        let e = claim_then_rename_with(&tmp, &out, || {
            std::fs::write(&other, b"theirs").unwrap();
            std::fs::rename(&other, &out).unwrap();
        })
        .unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&out).unwrap(), b"theirs");
        assert_eq!(std::fs::read(&tmp).unwrap(), b"new");
        std::fs::remove_file(&out).unwrap();

        // Same file written to between claim and rename.
        let e = claim_then_rename_with(&tmp, &out, || {
            std::fs::write(&out, b"appended").unwrap();
        })
        .unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&out).unwrap(), b"appended");
        std::fs::remove_file(&out).unwrap();

        // Removed before rename.
        let e = claim_then_rename_with(&tmp, &out, || {
            std::fs::remove_file(&out).unwrap();
        })
        .unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(!out.exists());
        assert_eq!(std::fs::read(&tmp).unwrap(), b"new");

        // Replaced with a dangling symlink on Unix.
        #[cfg(unix)]
        {
            let e = claim_then_rename_with(&tmp, &out, || {
                std::fs::remove_file(&out).unwrap();
                std::os::unix::fs::symlink(d.join("missing"), &out).unwrap();
            })
            .unwrap_err();
            assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
            assert!(out.symlink_metadata().unwrap().file_type().is_symlink());
            assert_eq!(std::fs::read(&tmp).unwrap(), b"new");
        }
    }

    /// The atomic no-replace rename refuses an existing file or dangling symlink, keeps it
    /// untouched, cleans up the temporary file on drop, and moves into a free name.
    #[test]
    #[cfg_attr(
        miri,
        ignore = "miri unsupported operation: `renameat2` (tempfile's persist_noclobber makes the raw system call through rustix)"
    )]
    fn persist_no_replace_never_replaces() {
        let (_guard, d) = scratch("noreplace");
        let out = d.join("t.dsf");
        let finished = |bytes: &[u8]| {
            let (f, t) = temp_in(&out).unwrap().into_parts();
            drop(f);
            std::fs::write(&t, bytes).unwrap();
            t
        };

        std::fs::write(&out, b"old").unwrap();
        let e = persist_no_replace(finished(b"new"), &out).unwrap_err();
        assert_eq!(e.error.kind(), std::io::ErrorKind::AlreadyExists);
        drop(e.path);
        assert_eq!(std::fs::read(&out).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_file(&out).unwrap();

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.join("missing"), &out).unwrap();
            let e = persist_no_replace(finished(b"new"), &out).unwrap_err();
            assert_eq!(e.error.kind(), std::io::ErrorKind::AlreadyExists);
            drop(e.path);
            assert!(out.symlink_metadata().unwrap().file_type().is_symlink());
            assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
            std::fs::remove_file(&out).unwrap();
        }

        persist_no_replace(finished(b"new"), &out).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
    }

    /// A full disk names the output and keeps its kind; an error that may be the input's stays as it is.
    #[test]
    fn a_full_disk_names_the_output() {
        let named = |kind: std::io::ErrorKind| {
            name_if_full(
                Path::new("d/out.dsf"),
                Error::Io(std::io::Error::from(kind)),
            )
        };
        let full = named(std::io::ErrorKind::StorageFull);
        assert!(matches!(&full, Error::Io(e) if e.kind() == std::io::ErrorKind::StorageFull));
        assert!(full.to_string().contains("cannot write d/out.dsf"));
        let other = named(std::io::ErrorKind::PermissionDenied);
        assert!(!other.to_string().contains("out.dsf"));
    }

    /// A finished file is moved into place, also under a path longer than Windows' old limit
    /// of 260 characters; with no_overwrite an existing output stays and the temporary file
    /// goes.
    #[test]
    #[cfg_attr(
        miri,
        ignore = "miri unsupported operation: `fsync` is only supported on file-backed file descriptors (sync_dir calls sync_all on a directory fd)"
    )]
    fn commit_moves_the_file_and_leaves_nothing_behind() {
        let (_guard, d) = scratch("commit");
        let deep = (0..6).fold(d, |p, i| p.join(format!("{i}{}", "x".repeat(59))));
        std::fs::create_dir_all(&deep).unwrap();
        let out = deep.join("t.dsf");
        assert!(out.as_os_str().len() > 300);
        let finished = |bytes: &[u8]| {
            let (f, t) = temp_in(&out).unwrap().into_parts();
            drop(f);
            std::fs::write(&t, bytes).unwrap();
            t
        };
        let files = || std::fs::read_dir(&deep).unwrap().count();
        commit(finished(b"one"), &out, true).unwrap();
        assert_eq!(
            (std::fs::read(&out).unwrap(), files()),
            (b"one".to_vec(), 1)
        );
        let e = commit(finished(b"two"), &out, true).unwrap_err();
        assert!(matches!(&e, Error::Io(e) if e.kind() == std::io::ErrorKind::AlreadyExists));
        assert!(e.to_string().contains("t.dsf"), "{e}");
        assert_eq!(
            (std::fs::read(&out).unwrap(), files()),
            (b"one".to_vec(), 1)
        );
        commit(finished(b"three"), &out, false).unwrap();
        assert_eq!(
            (std::fs::read(&out).unwrap(), files()),
            (b"three".to_vec(), 1)
        );
    }
}

#[cfg(test)]
mod gate {
    //! The acceptance gate: `validate` accepts exactly the combinations of
    //! [`accepted_orders`], and each of them has a modulator table.
    use super::*;

    #[test]
    fn validate_accepts_exactly_the_accepted_orders() {
        for mult in [32, 64, 128, 256, 512, 1024, 2048] {
            let accepted = accepted_orders(Band::Audio, mult);
            assert_eq!(
                accepted.is_empty(),
                !matches!(mult, 64 | 128 | 256 | 512 | 1024)
            );
            for order in 0..=12 {
                let mut o = Options::new(Output::Dsd { mult });
                o.order = order;
                let ok = accepted.contains(&order);
                assert_eq!(o.validate().is_ok(), ok, "DSD{mult} order {order}");
                if ok {
                    assert!(tables::modulator(mult, order, false).is_some());
                }
            }
            if !accepted.is_empty() {
                let d = Options::new(Output::Dsd { mult });
                assert!(accepted.contains(&d.order));
                assert_eq!(d.band, Band::Audio);
            }
        }
        assert_eq!(accepted_orders(Band::Audio, 64), [5, 6, 7, 8]);
        assert_eq!(accepted_orders(Band::Audio, 128), [5, 6, 7]);
        assert_eq!(accepted_orders(Band::Audio, 256), [5, 6, 7, 8]);
        let mut o = Options::new(Output::Dsd { mult: 128 });
        o.order = 8;
        let e = o.validate().unwrap_err().to_string();
        assert!(
            e.contains("order 8") && e.contains("DSD128 output accepts 5, 6, 7"),
            "{e}"
        );
    }

    #[test]
    fn second_order_ignores_the_order_and_needs_dsd_output() {
        let mut o = Options::new(Output::Dsd { mult: 128 });
        o.modulator = ModulatorKind::SecondOrder;
        o.order = 8;
        assert!(o.validate().is_ok());
        let mut p = Options::new(Output::Pcm(PcmRate::Hz352800));
        p.modulator = ModulatorKind::SecondOrder;
        assert!(p.validate().is_err());
        assert_eq!(
            Options::new(Output::Dsd { mult: 64 }).modulator,
            ModulatorKind::Crfb
        );
    }

    #[test]
    fn crfb_dsd128_h144_is_dsd128_only_and_differs_from_every_order() {
        for mult in [64, 128, 256, 512, 1024] {
            let mut o = Options::new(Output::Dsd { mult });
            o.modulator = ModulatorKind::CrfbDsd128H144;
            o.order = 8; // refused at DSD128 for crfb, ignored here
            o.input_bound = InputBound::default_soft(mult, DEFAULT_INPUT_LIMIT);
            let got = o.validate().map_err(|e| e.to_string());
            if mult == 128 {
                assert_eq!(got, Ok(()));
            } else {
                assert!(
                    got.unwrap_err()
                        .contains("crfb-dsd128-h144 supports DSD128 output only"),
                    "DSD{mult}"
                );
            }
        }
        let x: Vec<f64> = (0..220)
            .map(|i| 0.2 * f64::from(i % 44 - 22) / 22.0)
            .collect();
        let run = |m: ModulatorKind, order: usize| {
            let mut o = Options::new(Output::Dsd { mult: 128 });
            o.modulator = m;
            o.order = order;
            let mut s = crate::Stream::new(InputFormat::Pcm { rate: 44_100 }, 1, &o).unwrap();
            let mut out = Vec::new();
            s.push_pcm(&[&x], &mut |c: &[Vec<u8>]| {
                out.extend_from_slice(&c[0]);
                Ok(())
            })
            .unwrap();
            out
        };
        let new = run(ModulatorKind::CrfbDsd128H144, 5);
        assert!(!new.is_empty());
        assert_eq!(new, run(ModulatorKind::CrfbDsd128H144, 7));
        for order in 5..=7 {
            assert_ne!(new, run(ModulatorKind::Crfb, order), "order {order}");
        }
    }

    #[test]
    fn crfb_dsd256_h140_is_dsd256_only_and_differs_from_every_order() {
        for mult in [64, 128, 256, 512, 1024] {
            let mut o = Options::new(Output::Dsd { mult });
            o.modulator = ModulatorKind::CrfbDsd256H140;
            o.order = 9; // refused for crfb, ignored here
            o.input_bound = InputBound::default_soft(mult, DEFAULT_INPUT_LIMIT);
            let got = o.validate().map_err(|e| e.to_string());
            if mult == 256 {
                assert_eq!(got, Ok(()));
            } else {
                assert!(
                    got.unwrap_err()
                        .contains("crfb-dsd256-h140 supports DSD256 output only"),
                    "DSD{mult}"
                );
            }
        }
        let x: Vec<f64> = (0..220)
            .map(|i| 0.2 * f64::from(i % 44 - 22) / 22.0)
            .collect();
        let run = |m: ModulatorKind, order: usize| {
            let mut o = Options::new(Output::Dsd { mult: 256 });
            o.modulator = m;
            o.order = order;
            let mut s = crate::Stream::new(InputFormat::Pcm { rate: 44_100 }, 1, &o).unwrap();
            let mut out = Vec::new();
            s.push_pcm(&[&x], &mut |c: &[Vec<u8>]| {
                out.extend_from_slice(&c[0]);
                Ok(())
            })
            .unwrap();
            out
        };
        let new = run(ModulatorKind::CrfbDsd256H140, 5);
        assert!(!new.is_empty());
        assert_eq!(new, run(ModulatorKind::CrfbDsd256H140, 7));
        for order in 5..=8 {
            assert_ne!(new, run(ModulatorKind::Crfb, order), "order {order}");
        }
    }

    #[test]
    fn search4_n9_is_for_dsd64_and_dsd128() {
        for mult in [64, 128, 256, 512, 1024] {
            let mut o = Options::new(Output::Dsd { mult });
            o.modulator = ModulatorKind::Search4N9;
            let got = o.validate().map_err(|e| e.to_string());
            if mult <= 128 {
                assert_eq!(got, Ok(()));
            } else {
                assert!(
                    got.unwrap_err()
                        .contains("search4-n9 supports DSD64 and DSD128 output only"),
                    "DSD{mult}"
                );
            }
        }
    }

    #[test]
    fn dsd64_modulators_are_dsd64_only_and_ignore_order() {
        for mult in [64, 128, 256, 512, 1024] {
            let mut o = Options::new(Output::Dsd { mult });
            o.order = 8;
            for m in [ModulatorKind::CrfbDsd64H144, ModulatorKind::CrfbDsd64O8] {
                o.modulator = m;
                if mult == 64 {
                    assert!(o.validate().is_ok(), "DSD64 must accept {m}");
                } else {
                    let err = o.validate().unwrap_err().to_string();
                    assert!(
                        err.contains(m.name()) && err.contains("DSD64"),
                        "DSD{mult}: {err}"
                    );
                }
            }
        }
        let mut p = Options::new(Output::Pcm(PcmRate::Hz352800));
        p.modulator = ModulatorKind::CrfbDsd64H144;
        assert!(p.validate().is_err());

        // Same output regardless of order, and distinct from the default crfb order 6.
        // Under Miri a short push without `finish`, which feeds a whole chunk of silence.
        let n = if cfg!(miri) { 220 } else { 4410 };
        let x: Vec<f64> = (0..n)
            .map(|i| 0.25 * (2.0 * std::f64::consts::PI * 1000.0 * i as f64 / 44_100.0).sin())
            .collect();
        let run_one = |m: ModulatorKind, order: usize| {
            let mut o = Options::new(Output::Dsd { mult: 64 });
            o.modulator = m;
            o.order = order;
            let mut s = crate::Stream::new(InputFormat::Pcm { rate: 44_100 }, 1, &o).unwrap();
            let mut out = Vec::new();
            let mut sink = |c: &[Vec<u8>]| {
                out.extend_from_slice(&c[0]);
                Ok(())
            };
            s.push_pcm(&[&x], &mut sink).unwrap();
            if !cfg!(miri) {
                s.finish(&mut sink).unwrap();
            }
            out
        };
        let a = run_one(ModulatorKind::CrfbDsd64H144, 5);
        let b = run_one(ModulatorKind::CrfbDsd64H144, 8);
        let d = run_one(ModulatorKind::Crfb, 6);
        assert!(!a.is_empty());
        assert_eq!(a, b);
        assert_ne!(a, d);
        let o8 = run_one(ModulatorKind::CrfbDsd64O8, 5);
        assert_eq!(o8, run_one(ModulatorKind::CrfbDsd64O8, 6));
        assert_ne!(o8, a);
        assert_ne!(o8, run_one(ModulatorKind::Crfb, 8));
    }

    #[test]
    fn crfb_dsd64_h144_accepts_bounds_and_applies_soft_on_hot_176k() {
        for bound in [
            InputBound::default_soft(64, DEFAULT_INPUT_LIMIT),
            InputBound::default_hard(64, DEFAULT_INPUT_LIMIT),
        ] {
            let mut o = Options::new(Output::Dsd { mult: 64 });
            o.modulator = ModulatorKind::CrfbDsd64H144;
            o.input_bound = bound;
            assert!(
                o.validate().is_ok(),
                "{bound:?} must validate on crfb-dsd64-h144"
            );

            let mut s = Options::new(Output::Dsd { mult: 64 });
            s.modulator = ModulatorKind::SecondOrder;
            s.input_bound = bound;
            let err = s.validate().unwrap_err().to_string();
            assert!(
                err.contains("not to second-order"),
                "second-order with {bound:?}: {err}"
            );
        }

        // Peak 2.0 random ±signs at 176.4 kHz (SplitMix64): overloads with clip, stays at
        // 0 clipped states and 0 resets with soft.
        let fs = 176_400;
        // 1.0 s; 2.5 ms under Miri, without `finish`, which feeds a whole chunk of silence.
        let n = if cfg!(miri) { fs / 400 } else { fs };
        let mut state: u64 = 0xD5D6_4144_0000_0001;
        let x: Vec<f64> = (0..n)
            .map(|_| {
                state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut z = state;
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                z ^= z >> 31;
                if (z >> 63) == 0 {
                    2.0
                } else {
                    -2.0
                }
            })
            .collect();
        let run_bound = |bound: InputBound| {
            let mut o = Options::new(Output::Dsd { mult: 64 });
            o.modulator = ModulatorKind::CrfbDsd64H144;
            o.input_bound = bound;
            let mut s = crate::Stream::new(InputFormat::Pcm { rate: fs as u32 }, 1, &o).unwrap();
            let mut sink = |_: &[Vec<u8>]| Ok(());
            s.push_pcm(&[&x], &mut sink).unwrap();
            if !cfg!(miri) {
                s.finish(&mut sink).unwrap();
            }
            s.counters()[0]
        };
        let with_clip = run_bound(InputBound::Clip);
        assert!(
            with_clip.clipped > 0 || with_clip.resets > 0,
            "expected overload with clip on peak 2.0 176.4 kHz random signs, got {with_clip:?}"
        );
        let with_soft = run_bound(InputBound::default_soft(64, DEFAULT_INPUT_LIMIT));
        assert!(
            with_soft.limited > 0,
            "expected soft bound to limit peak 2.0 input"
        );
        assert_eq!(
            (with_soft.clipped, with_soft.resets),
            (0, 0),
            "expected no overload with soft bound, got {with_soft:?}"
        );
    }
}

#[cfg(test)]
mod cutoff_gain {
    //! The DSD64 decimators' gain at 1 kHz: docs/options.md quotes the difference between
    //! the default (140 dB Kaiser) filter and dsd2pcm's `--cutoff` filters.
    use super::*;
    use crate::testsignal::{sin_turns, write_dsd_to, Sine};

    struct Capture(Vec<u8>);
    impl crate::io::DsdWrite for Capture {
        fn write_bytes(&mut self, data: &[Vec<u8>]) -> dsd2pcm::Result<()> {
            self.0.extend_from_slice(&data[0]);
            Ok(())
        }
        fn finish(&mut self, _: u64) -> dsd2pcm::Result<()> {
            Ok(())
        }
    }

    /// One hundredth of the signal under Miri, which is too slow for a whole second.
    const DIV: usize = if cfg!(miri) { 100 } else { 1 };

    /// Amplitude of the 1 kHz component of the decimator's 352.8 kHz output, over 500
    /// whole periods after the first 0.1 s (5 periods after 0.001 s under Miri).
    fn level_1k(dsd: &[u8], cutoff: Option<Cutoff>) -> f64 {
        let mut o = Options::new(Output::Dsd { mult: 128 });
        o.gain_db = 0.0;
        o.cutoff = cutoff;
        let mut b = build(InputFormat::Dsd { rate: 64 * BASE }, 1, &o).unwrap();
        let f = &mut b.fronts[0];
        f.interps.clear(); // only the decimator is measured; the stages after it are most of the time
        f.process(&Chunk::Dsd(dsd.to_vec()), &mut |_| {});
        let x: Vec<f64> = f.front_out.iter().map(|v| v * f.scale).collect();
        let (start, n) = (35_280 / DIV, 176_400 / DIV);
        assert!(x.len() >= start + n);
        let (mut s, mut c) = (0.0, 0.0);
        for (i, v) in x[start..start + n].iter().enumerate() {
            let j = (start + i) as u64 * 1000;
            s += v * sin_turns(j, 352_800);
            c += v * sin_turns(j + 352_800 / 4, 352_800);
        }
        2.0 * (s * s + c * c).sqrt() / n as f64
    }

    #[test]
    fn cutoff_filters_gain_at_1khz() {
        let mut cap = Capture(Vec::new());
        let tone = Sine {
            freq: 1000,
            level_db: -6.0,
            seconds: 1.0 / DIV as f64,
            channels: 1,
        };
        write_dsd_to(&mut cap, 64, &tone).unwrap();
        let default = level_1k(&cap.0, None);
        // -6 dB SACD is 0.2506 of full scale
        assert!((default - 0.2506).abs() < 1e-3, "level {default}");
        for (name, cut) in [
            ("30", Cutoff::Low),
            ("40", Cutoff::Standard),
            ("wide", Cutoff::Wide),
        ]
        .into_iter()
        // Under Miri the default decimator alone; each filter takes minutes.
        .take(if cfg!(miri) { 0 } else { 3 })
        {
            let db = 20.0 * (level_1k(&cap.0, Some(cut)) / default).log10();
            eprintln!("--cutoff {name}: {db:+.4} dB at 1 kHz re the default decimator");
            // docs/options.md quotes +0.0034 (30), -0.0026 (40) and -0.0009 dB (wide)
            assert!(db.abs() < 0.005, "--cutoff {name}: {db} dB");
        }
    }
}

#[cfg(test)]
mod alignment {
    //! The delay accounting: after the packer's skip, the modulator input of a PCM sine is
    //! the same sine at the output rate, sample for sample, for every PCM input rate. One
    //! output sample of misalignment would be an error of about 5e-4 at DSD128 (2.8e-4 at
    //! DSD256).
    use super::*;
    use crate::testsignal::sin_turns;

    fn max_error(rate: u32, mult: u32) -> f64 {
        // the input length and the compared span, as divisors of one second
        let (len, from, to) = if cfg!(miri) {
            (80, 250, 200)
        } else {
            (5, 50, 10)
        };
        let mut o = Options::new(Output::Dsd { mult });
        o.gain_db = 0.0;
        let b = build(InputFormat::Pcm { rate }, 1, &o).unwrap();
        let skip = b.mods[0].packer.skip as usize;
        let mut f = b.fronts.into_iter().next().unwrap();
        let n = rate as usize / len;
        let x: Vec<f64> = (0..n as u64)
            .map(|i| 0.5 * sin_turns(i * 1000, u64::from(rate)))
            .collect();
        let mut u = Vec::new();
        f.process(&Chunk::Pcm(x), &mut |blk| u.extend_from_slice(blk));
        let fout = BASE * mult;
        // compare the middle (away from the start-up and the missing tail)
        let (a, z) = (fout as usize / from, fout as usize / to);
        assert!(u.len() >= skip + z);
        (a..z)
            .map(|m| (u[skip + m] - 0.25 * sin_turns(m as u64 * 1000, u64::from(fout))).abs())
            .fold(0.0, f64::max)
    }

    /// The half-band chain from 352.8 kHz to the DSD512 and DSD1024 rates (step 2 of the
    /// design note; the modulator tables are a later step): a 1 kHz tone comes out at the
    /// right level and place, and block size does not change a bit.
    #[test]
    fn interpolation_reaches_dsd512_and_dsd1024() {
        let chain = |fout: u32| {
            let mut v = Vec::new();
            let mut r = PCM_RATE * 2;
            while r <= fout {
                v.push(interp_table(r).expect("table"));
                r *= 2;
            }
            v
        };
        let (short, mults): (usize, &[u32]) = if cfg!(miri) {
            (20, &[512])
        } else {
            (1, &[512, 1024])
        };
        for &mult in mults {
            let fout = BASE * mult;
            let plan = chain(fout);
            assert_eq!(plan.last().unwrap().out_rate, fout);
            let delay: u64 = plan
                .iter()
                .map(|t| t.delay as u64 * u64::from(fout / t.out_rate))
                .sum();
            let n = PCM_RATE as usize / (100 * short);
            let x: Vec<f64> = (0..n as u64)
                .map(|i| 0.5 * sin_turns(i * 1000, u64::from(PCM_RATE)))
                .collect();
            let run = |block: usize| {
                let mut its: Vec<Interpolator> =
                    plan.iter().map(|t| Interpolator::new(t)).collect();
                let mut out = Vec::new();
                for blk in x.chunks(block) {
                    let mut a = blk.to_vec();
                    for it in &mut its {
                        let mut b = Vec::new();
                        it.process(&a, &mut b);
                        a = b;
                    }
                    out.extend_from_slice(&a);
                }
                out
            };
            let u = run(1024);
            assert_eq!(u.len() as u64, n as u64 * u64::from(fout / PCM_RATE));
            let (a, z) = (fout as usize / (500 * short), fout as usize / (150 * short));
            let e = (a..z)
                .map(|m| {
                    (u[delay as usize + m] - 0.5 * sin_turns(m as u64 * 1000, u64::from(fout)))
                        .abs()
                })
                .fold(0.0, f64::max);
            assert!(e < 1e-6, "DSD{mult}: max error {e:e}");
            // Must be smaller than `n` (176 under Miri), or both runs feed one whole block.
            let small = if cfg!(miri) { 77 } else { 333 };
            assert!(small < n, "the second run does not split the input");
            let v = run(small);
            assert_eq!(u.len(), v.len());
            assert!(
                u.iter().zip(&v).all(|(p, q)| p.to_bits() == q.to_bits()),
                "DSD{mult}: output depends on the block size"
            );
        }
    }

    #[test]
    fn pcm_inputs_align_with_the_output() {
        // Under Miri: 48 kHz to DSD64, the path that runs every kind of stage.
        let (rates, mults): (&[u32], &[u32]) = if cfg!(miri) {
            (&[48_000], &[64])
        } else {
            let rates = &[
                44_100, 88_200, 176_400, 352_800, 48_000, 96_000, 192_000, 384_000,
            ];
            (rates, &[64, 128, 256])
        };
        for &rate in rates {
            for &mult in mults {
                let e = max_error(rate, mult);
                assert!(e < 1e-6, "{rate} Hz to DSD{mult}: max error {e:e}");
            }
        }
    }
}

#[cfg(test)]
mod channel_mask {
    use super::dsf_type_for_mask as t;

    /// RF64 is asked for only when the PCM file passes 4 GiB, and the layout's mask goes with it.
    #[test]
    fn rf64_only_past_4_gib() {
        let info = |channels, seconds: u64| {
            crate::io::DsdInfo::new(channels, 2_822_400, seconds * 2_822_400)
        };
        for (ch, rate, last_small, first_big) in [
            (6, 352_800, 675, 677),   // 11.3 minutes
            (2, 176_400, 4056, 4059), // 67.6 minutes
            (2, 88_200, 8113, 8117),
        ] {
            assert!(!super::pcm_wav_options(&info(ch, last_small), rate, None).rf64);
            assert!(super::pcm_wav_options(&info(ch, first_big), rate, None).rf64);
        }
        let o = super::pcm_wav_options(&info(4, 1), 88_200, Some(0x0F));
        assert_eq!((o.mask, o.rf64), (Some(0x0F), false));
    }

    #[test]
    fn masks_map_to_dsf_types() {
        assert_eq!(t(4, 0x0F), Some(5)); // FL FR FC LFE: 3.1
        assert_eq!(t(4, 0x33), Some(4)); // quad, rear
        assert_eq!(t(4, 0x603), Some(4)); // quad, side
        assert_eq!(t(3, 0x07), Some(3));
        assert_eq!(t(5, 0x37), Some(6));
        assert_eq!(t(6, 0x3F), Some(7));
        assert_eq!(t(6, 0x60F), Some(7));
        assert_eq!(t(6, 0), None);
        assert_eq!(t(4, 0x0B), None);
        assert_eq!(t(2, 0x3), None);
    }

    #[test]
    fn dff_ids_only_for_31() {
        let ids = super::dff_ids_for_type(Some(5), 4).expect("3.1");
        assert_eq!(ids, [*b"MLFT", *b"MRGT", *b"C   ", *b"LFE "]);
        assert_eq!(super::dff_ids_for_type(Some(5), 2), None);
        assert_eq!(super::dff_ids_for_type(Some(5), 6), None);
        assert_eq!(super::dff_ids_for_type(Some(3), 4), None);
        assert_eq!(super::dff_ids_for_type(None, 4), None);
    }

    /// `patch_dff_ids` rewrites the IDs only when the `CHNL` chunk is found and its channel count
    /// matches; any other header is left as written.
    #[test]
    fn patch_dff_ids_leaves_other_headers_alone() {
        use std::io::{BufWriter, Write};
        fn header(count: u16, with_chnl: bool) -> Vec<u8> {
            let mut v = vec![b'x'; 8];
            v.extend_from_slice(if with_chnl { b"CHNL" } else { b"CHXX" });
            v.extend_from_slice(&18u64.to_be_bytes());
            v.extend_from_slice(&count.to_be_bytes());
            for id in [b"SLFT", b"SRGT", b"MLFT", b"MRGT"] {
                v.extend_from_slice(id);
            }
            v.extend_from_slice(&[0u8; 64]);
            v
        }
        let _guard = tempfile::tempdir().unwrap();
        let dir = _guard.path().to_path_buf();
        std::fs::create_dir_all(&dir).unwrap();
        let run = |name: &str, bytes: &[u8], ctype: Option<u32>| -> Vec<u8> {
            let path = dir.join(name);
            let mut f = std::fs::File::create(&path).unwrap();
            f.write_all(bytes).unwrap();
            drop(f);
            let f = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)
                .unwrap();
            super::patch_dff_ids(BufWriter::new(f), ctype, 4).unwrap();
            std::fs::read(&path).unwrap()
        };
        let good = header(4, true);
        let patched = run("good", &good, Some(5));
        assert_eq!(&patched[22..38], b"MLFTMRGTC   LFE ");
        assert_eq!(patched[..22], good[..22]);
        assert_eq!(patched[38..], good[38..]);
        for (name, bytes, ctype) in [
            ("count", header(2, true), Some(5)),
            ("nochnl", header(4, false), Some(5)),
            ("type", header(4, true), Some(3)),
        ] {
            assert_eq!(run(name, &bytes, ctype), bytes, "{name}");
        }
    }

    fn comment_block(comments: &[&str]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&3u32.to_le_bytes());
        v.extend_from_slice(b"abc");
        v.extend_from_slice(&(comments.len() as u32).to_le_bytes());
        for c in comments {
            v.extend_from_slice(&(c.len() as u32).to_le_bytes());
            v.extend_from_slice(c.as_bytes());
        }
        v
    }

    #[test]
    fn flac_comment_mask() {
        let v = comment_block(&["TITLE=x", "WAVEFORMATEXTENSIBLE_CHANNEL_MASK=0x000F"]);
        assert_eq!(super::vorbis_mask(&v), Some(0xF));
        assert_eq!(super::vorbis_mask(&comment_block(&["TITLE=x"])), None);
        assert_eq!(
            super::vorbis_mask(&comment_block(&["WAVEFORMATEXTENSIBLE_CHANNEL_MASK=zz"])),
            None
        );
        assert_eq!(super::vorbis_mask(&v[..v.len() - 3]), None);
        assert_eq!(super::vorbis_mask(&[]), None);
    }
}

#[cfg(test)]
mod stage_times {
    //! Per-stage cost of one channel at DSD512 and DSD1024 (issue 185): decimator, each
    //! interpolator and the modulator, timed one after the other on the same data.
    //! Ignored by default (timing is meaningless on a shared debug build); run with
    //! `cargo test --release -p dsd-upsample stage_times -- --ignored --nocapture`.
    use super::*;
    use crate::testsignal::{write_dsd_to, Sine};
    use std::time::Instant;

    struct Capture(Vec<u8>);
    impl crate::io::DsdWrite for Capture {
        fn write_bytes(&mut self, data: &[Vec<u8>]) -> dsd2pcm::Result<()> {
            self.0.extend_from_slice(&data[0]);
            Ok(())
        }
        fn finish(&mut self, _: u64) -> dsd2pcm::Result<()> {
            Ok(())
        }
    }

    fn run(mult: u32, seconds: f64) {
        let mut cap = Capture(Vec::new());
        let tone = Sine {
            freq: 1000,
            level_db: -6.0,
            seconds,
            channels: 1,
        };
        write_dsd_to(&mut cap, 64, &tone).unwrap();
        let o = Options::new(Output::Dsd { mult });
        let mut b = build(InputFormat::Dsd { rate: 64 * BASE }, 1, &o).unwrap();
        let (f, m) = (&mut b.fronts[0], &mut b.mods[0]);
        let t = Instant::now();
        match &mut f.front {
            Front::Own(d) => d.push(&cap.0, &mut f.front_out),
            _ => panic!("expected the built-in DSD64 decimator"),
        }
        let mut rows = vec![("decimator".to_string(), t.elapsed(), f.front_out.len())];
        let mut a: Vec<f64> = f.front_out.iter().map(|v| v * f.scale).collect();
        for (i, it) in f.interps.iter_mut().enumerate() {
            let mut out = Vec::new();
            let t = Instant::now();
            for blk in a.chunks(BLOCK << i) {
                it.process(blk, &mut out);
            }
            rows.push((format!("interpolator {}", i + 1), t.elapsed(), out.len()));
            a = out;
        }
        let t = Instant::now();
        for blk in a.chunks(BLOCK * (b.fout / 352_800) as usize) {
            m.process(blk);
        }
        rows.push(("modulator".to_string(), t.elapsed(), a.len()));
        let total: f64 = rows.iter().map(|r| r.1.as_secs_f64()).sum();
        println!("DSD{mult}, 1 channel, {seconds} s of audio, one thread:");
        for (name, d, n) in &rows {
            println!(
                "  {name:<16} {:>8.1} ms  {:>7.2} ns/output sample  {:>5.1} %",
                d.as_secs_f64() * 1e3,
                d.as_secs_f64() * 1e9 / *n as f64,
                100.0 * d.as_secs_f64() / total
            );
        }
        println!(
            "  total            {:>8.1} ms  {:.2} x real time",
            total * 1e3,
            seconds / total
        );
    }

    #[test]
    #[ignore = "timing; run by the perf-baseline workflow"]
    fn per_stage_times() {
        run(512, 10.0);
        run(1024, 10.0);
    }
}
