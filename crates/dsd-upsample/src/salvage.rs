// SPDX-License-Identifier: MIT OR Apache-2.0
//! Salvage mode: convert the audio that can be read from a damaged input.
//!
//! Without salvage, a damaged input is refused. With [`crate::Options::salvage`], an input
//! that ends before the length its header declares (a truncated or interrupted copy) is
//! converted up to its last good data, and the shortfall is reported as a [`Gap`].
//!
//! How it works: [`salvage`] opens the input twice. The first pass reads it to the end in
//! small steps ([`STEP_BYTES`] bytes per channel for DSD, [`STEP_FRAMES`] frames for PCM)
//! and notes how much was delivered before the first error. The second input is a view of
//! the same file that stops at that point, so the conversion itself never meets the error
//! and its output is the one a clean file holding the same samples would give.
//!
//! What is detected: a file that ends early, in any format. Formats that carry no
//! checksum (DSF, DFF, WAV) give no sign of a damaged stretch in the middle of the data;
//! such a file converts as it is. A FLAC frame that fails its checks is skipped: the reader
//! resynchronises at the next frame that passes its checks and the lost stretch becomes
//! silence of the same length, reported as a `corrupt` gap (see `flac_resync`). What cannot
//! be resynchronised at the end is reported as a truncation.
//!
//! Granularity: a DSF file is read in whole blocks (4096 bytes per channel), so its good
//! length is a whole number of blocks. DFF, WAV and FLAC lose less than one step at the
//! end; the good length of a DFF is a whole number of bytes per channel (the last step may
//! be partial), not necessarily a multiple of the step. A repaired DSF counts whole block
//! groups within its declared data length, so its length is then a whole number of blocks.

mod flac_resync;

use crate::io::{DsdInfo, DsdRead, Input, PcmInfo, PcmRead};
use crate::{Error, Result};
use dsd2pcm::dff::DffReader;
use dsd2pcm::dsf::DsfReader;
use dsd2pcm::flac::FlacReader;
use dsd2pcm::wav::WavReader;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// DSD bytes per channel per read in the scan.
pub const STEP_BYTES: usize = 256;
/// PCM frames per read in the scan.
pub const STEP_FRAMES: usize = 64;

/// Why a stretch of the input was not converted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum GapReason {
    /// The input ends (or becomes unreadable) before the length it declares; everything
    /// after the last good data is missing.
    Truncated,
    /// A stretch in the middle of the input failed its checks (FLAC: header or frame
    /// checksum); the input resumes after it and the stretch is silence of the same length.
    Corrupt,
}

impl GapReason {
    /// A short stable name: `truncated`.
    pub fn as_str(self) -> &'static str {
        match self {
            GapReason::Truncated => "truncated",
            GapReason::Corrupt => "corrupt",
        }
    }
}

/// A stretch of the input that salvage mode could not convert.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Gap {
    /// First missing sample, per channel, in input samples (DSD: bits; PCM: frames).
    pub position: u64,
    /// Number of missing samples, per channel, in the same unit.
    pub length: u64,
    /// Why.
    pub reason: GapReason,
}

impl Gap {
    /// A gap of `length` samples per channel at `position`.
    pub const fn new(position: u64, length: u64, reason: GapReason) -> Gap {
        Gap {
            position,
            length,
            reason,
        }
    }
}

struct CapDsd {
    inner: Box<dyn DsdRead + Send>,
    info: DsdInfo,
    left: u64,
}

impl DsdRead for CapDsd {
    fn info(&self) -> DsdInfo {
        self.info
    }
    fn read_bytes(&mut self, max_bytes: usize, out: &mut [Vec<u8>]) -> dsd2pcm::Result<usize> {
        if self.left == 0 {
            return Ok(0);
        }
        let m = usize::try_from(self.left)
            .unwrap_or(usize::MAX)
            .min(max_bytes);
        let got = self.inner.read_bytes(m, out)?;
        self.left = self.left.saturating_sub(got as u64);
        Ok(got)
    }
    fn metadata(&self) -> Option<&[u8]> {
        self.inner.metadata()
    }
    fn channel_type(&self) -> Option<u32> {
        self.inner.channel_type()
    }
}

struct CapPcm {
    inner: Box<dyn PcmRead + Send>,
    info: PcmInfo,
    left: u64,
}

impl PcmRead for CapPcm {
    fn info(&self) -> PcmInfo {
        self.info
    }
    fn read_frames(&mut self, max_frames: usize, out: &mut [Vec<f64>]) -> dsd2pcm::Result<usize> {
        if self.left == 0 {
            return Ok(0);
        }
        let m = usize::try_from(self.left)
            .unwrap_or(usize::MAX)
            .min(max_frames);
        let got = self.inner.read_frames(m, out)?;
        self.left = self.left.saturating_sub(got as u64);
        Ok(got)
    }
}

/// Reads `input` to the end in small steps; returns the samples per channel delivered
/// before the first error or early end (DSD: bytes).
fn scan(input: &mut Input) -> u64 {
    let mut total = 0u64;
    match input {
        Input::Dsd(r) => {
            let mut bufs = vec![Vec::<u8>::new(); usize::from(r.info().channels)];
            while let Ok(n) = r.read_bytes(STEP_BYTES, &mut bufs) {
                if n == 0 {
                    break;
                }
                total += n as u64;
                bufs.iter_mut().for_each(Vec::clear);
            }
        }
        Input::Pcm(r) => {
            let mut bufs = vec![Vec::<f64>::new(); usize::from(r.info().channels)];
            while let Ok(n) = r.read_frames(STEP_FRAMES, &mut bufs) {
                if n == 0 {
                    break;
                }
                total += n as u64;
                bufs.iter_mut().for_each(Vec::clear);
            }
        }
        _ => {}
    }
    total
}

/// Bytes to overlay on a source: `(offset, bytes)`.
type Patch = (u64, Vec<u8>);

/// A source with some bytes replaced: how a header that declares more data than the file
/// holds is made to describe the data that is there.
struct Patched<R> {
    inner: R,
    patches: Vec<Patch>,
    pos: u64,
}

impl<R: Read> Read for Patched<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        let (start, end) = (self.pos, self.pos + n as u64);
        for (off, bytes) in &self.patches {
            let lo = start.max(*off);
            let hi = end.min(off + bytes.len() as u64);
            if lo < hi {
                buf[(lo - start) as usize..(hi - start) as usize]
                    .copy_from_slice(&bytes[(lo - off) as usize..(hi - off) as usize]);
            }
        }
        self.pos = end;
        Ok(n)
    }
}

impl<R: Seek> Seek for Patched<R> {
    fn seek(&mut self, from: SeekFrom) -> std::io::Result<u64> {
        self.pos = self.inner.seek(from)?;
        Ok(self.pos)
    }
}

/// The length a header declared, before it was repaired.
enum Declared {
    /// DSD samples per channel.
    Bits(u64),
    /// DSDIFF: bytes of the audio chunk, all channels (the channel count comes from the
    /// reader).
    Bytes(u64),
}

struct Repair {
    patches: Vec<Patch>,
    declared: Declared,
    /// The header is damaged beyond what salvage may guess: refuse with this message.
    refuse: Option<String>,
}

fn le64(b: &[u8]) -> u64 {
    u64::from_le_bytes(b[..8].try_into().expect("8 bytes"))
}

fn be64(b: &[u8]) -> u64 {
    u64::from_be_bytes(b[..8].try_into().expect("8 bytes"))
}

fn read_at<R: Read + Seek>(r: &mut R, at: u64, n: usize) -> Option<Vec<u8>> {
    r.seek(SeekFrom::Start(at)).ok()?;
    let mut v = vec![0u8; n];
    r.read_exact(&mut v).ok()?;
    Some(v)
}

/// A DSF file whose data chunk (or sample count) runs past the end of the file: patches
/// that cut it to the whole blocks that are there.
fn repair_dsf<R: Read + Seek>(r: &mut R, len: u64) -> Option<Repair> {
    let h = read_at(r, 0, 40)?;
    if &h[..4] != b"DSD " || &h[28..32] != b"fmt " {
        return None;
    }
    let fmt_size = le64(&h[32..40]);
    if !(52..=4096).contains(&fmt_size) {
        return None;
    }
    let data_at = 28 + fmt_size;
    let hdr = read_at(r, 40, 40)?;
    let d = read_at(r, data_at, 12)?;
    if &d[..4] != b"data" {
        return None;
    }
    let ch = u64::from(u32::from_le_bytes(hdr[12..16].try_into().ok()?));
    let samples = le64(&hdr[24..32]);
    let block = u64::from(u32::from_le_bytes(hdr[32..36].try_into().ok()?));
    if !(1..=6).contains(&ch) || block == 0 || block > 1 << 20 {
        return None;
    }
    let avail = len.checked_sub(data_at + 12)?;
    // never past what the data chunk declared: what follows it is not audio
    let declared_len = le64(&d[4..12]).saturating_sub(12);
    let within = avail.min(declared_len);
    let groups = within / (block * ch);
    let usable = groups * block * ch;
    // a header that declares no samples while the data region holds audio is damaged
    let refuse = (samples == 0 && avail > block * ch).then(|| {
        format!(
            "the DSF header declares 0 samples per channel, but its data chunk holds {avail} bytes \
             ({ch} channels); the header is damaged, so nothing was converted"
        )
    });
    let samples_new = samples.min(groups * block * 8);
    Some(Repair {
        patches: vec![
            (20, 0u64.to_le_bytes().to_vec()),
            (64, samples_new.to_le_bytes().to_vec()),
            (data_at + 4, (12 + usable).to_le_bytes().to_vec()),
        ],
        declared: Declared::Bits(samples),
        refuse,
    })
}

/// A DSDIFF file whose audio chunk runs past the end of the file, or whose sizes were never
/// patched (a writer interrupted before it finished): patches that cut it at the end of the
/// file.
fn repair_dff<R: Read + Seek>(r: &mut R, len: u64) -> Option<Repair> {
    let h = read_at(r, 0, 16)?;
    if &h[..4] != b"FRM8" || &h[12..16] != b"DSD " {
        return None;
    }
    let mut pos = 16u64;
    for _ in 0..64 {
        let ck = read_at(r, pos, 12)?;
        let size = be64(&ck[4..12]);
        let body = pos.checked_add(12)?;
        if &ck[..4] == b"DSD " {
            // never past the declared size: a chunk after the audio is not audio
            // a size of 0 is the placeholder a writer leaves when it was interrupted before it
            // patched the sizes: the audio runs to the end of the file
            let rest = len.checked_sub(body)?;
            let size = if size == 0 { rest } else { size };
            let avail = rest.min(size);
            return Some(Repair {
                patches: vec![
                    (4, len.saturating_sub(12).to_be_bytes().to_vec()),
                    (pos + 4, avail.to_be_bytes().to_vec()),
                ],
                declared: Declared::Bytes(size),
                refuse: None,
            });
        }
        pos = body.checked_add(size)?;
        pos = pos.checked_add(pos & 1)?;
        if pos.checked_add(12)? > len {
            return None;
        }
    }
    None
}

/// The frames a WAV file's data chunk declares, if it says (not a placeholder size).
fn wav_declared<R: Read + Seek>(r: &mut R, len: u64) -> Option<u64> {
    let mut pos = 12u64;
    let mut frame = 0u64;
    for _ in 0..4096 {
        if pos.checked_add(8)? > len {
            return None;
        }
        let ck = read_at(r, pos, 8)?;
        let size = u64::from(u32::from_le_bytes(ck[4..8].try_into().ok()?));
        let body = pos + 8;
        match &ck[..4] {
            b"fmt " if size >= 16 && body + 16 <= len => {
                let f = read_at(r, body, 16)?;
                frame = u64::from(u16::from_le_bytes([f[12], f[13]]));
            }
            b"data" => {
                // a writer that cannot seek leaves a placeholder: 0, the largest value, or, from SoX,
                // the last whole frame below 0x7FFFF000
                let sox = size <= 0x7FFF_F000 && size + frame > 0x7FFF_F000;
                if frame == 0 || size == 0 || size == 0xFFFF_FFFF || sox {
                    return None;
                }
                return Some(size / frame);
            }
            _ => {}
        }
        pos = body + size + (size & 1);
    }
    None
}

/// The frames a file's header declares when it is a WAV file that says so; `None` for any other
/// file and for the placeholder sizes of a streamed WAV.
pub(crate) fn declared_wav_frames<R: Read + Seek>(r: &mut R) -> Result<Option<u64>> {
    let len = r.seek(SeekFrom::End(0))?;
    Ok(if len >= 12 && read_magic(r)? == *b"RIFF" {
        wav_declared(r, len)
    } else {
        None
    })
}

fn read_magic<R: Read + Seek>(r: &mut R) -> Result<[u8; 4]> {
    r.seek(SeekFrom::Start(0))?;
    let mut m = [0u8; 4];
    r.read_exact(&mut m)?;
    r.seek(SeekFrom::Start(0))?;
    Ok(m)
}

/// Opens a source by its first bytes, as [`dsd2pcm::open_input`] does for a file.
fn open_plain<R: Read + Seek + Send + 'static>(mut r: R) -> Result<Input> {
    match &read_magic(&mut r)? {
        b"DSD " => Ok(Input::Dsd(Box::new(DsfReader::new(r)?))),
        b"FRM8" => Ok(Input::Dsd(Box::new(DffReader::new(r)?))),
        b"RIFF" => Ok(Input::Pcm(Box::new(WavReader::new(r)?))),
        b"fLaC" | [b'I', b'D', b'3', _] => Ok(Input::Pcm(Box::new(FlacReader::new(r)?))),
        _ => Err(Error::Format("not a DSF, DFF, WAV or FLAC file".into())),
    }
}

/// Opens the source; a DSF or DSDIFF file that declares more audio than it holds is opened
/// with its header repaired. Returns the input and the samples per channel its header
/// declared (DSD: bits; PCM: frames).
fn open_one<R: Read + Seek + Send + 'static>(
    open: &mut dyn FnMut() -> Result<R>,
) -> Result<(Input, u64)> {
    let plain = open_plain(open()?);
    let err = match plain {
        Ok(inp) => {
            let declared = match &inp {
                Input::Dsd(r) => r.info().samples,
                Input::Pcm(r) => {
                    let frames = r.info().frames;
                    let d = declared_wav_frames(&mut open()?)?;
                    d.unwrap_or(frames).max(frames)
                }
                _ => return Err(crate::io::unknown_input()),
            };
            return Ok((inp, declared));
        }
        Err(e) => e,
    };
    let mut src = open()?;
    let len = src.seek(SeekFrom::End(0))?;
    let magic = read_magic(&mut src).ok();
    let repair = match magic {
        Some(m) if &m == b"DSD " => repair_dsf(&mut src, len),
        Some(m) if &m == b"FRM8" => repair_dff(&mut src, len),
        _ => None,
    };
    let Some(Repair {
        patches,
        declared,
        refuse,
    }) = repair
    else {
        return Err(err);
    };
    if let Some(msg) = refuse {
        return Err(Error::Format(msg));
    }
    let patched = Patched {
        inner: open()?,
        patches,
        pos: 0,
    };
    let opened: Result<Box<dyn DsdRead + Send>> = if magic == Some(*b"DSD ") {
        DsfReader::new(patched)
            .map(|r| Box::new(r) as Box<dyn DsdRead + Send>)
            .map_err(Error::from)
    } else {
        DffReader::new(patched)
            .map(|r| Box::new(r) as Box<dyn DsdRead + Send>)
            .map_err(Error::from)
    };
    // the repair did not help: the original error is the better message
    let Ok(rd) = opened else {
        return Err(err);
    };
    let inp = Input::Dsd(rd);
    let Input::Dsd(r) = &inp else { unreachable!() };
    let bits = match declared {
        Declared::Bits(b) => b,
        Declared::Bytes(n) => (n / u64::from(r.info().channels.max(1))).saturating_mul(8),
    };
    Ok((inp, bits))
}

/// Opens `path`, salvaging what can be read: see the [module documentation](self).
pub fn salvage(path: &Path) -> Result<(Input, Vec<Gap>)> {
    salvage_with(&mut || {
        Ok(std::io::BufReader::with_capacity(
            1 << 20,
            std::fs::File::open(path)?,
        ))
    })
}

/// [`salvage`] over any seekable source: `open` is called each time a new reader of the
/// same data is needed.
pub fn salvage_with<R: Read + Seek + Send + 'static>(
    open: &mut dyn FnMut() -> Result<R>,
) -> Result<(Input, Vec<Gap>)> {
    let (mut first, declared) = open_one(open)?;
    let good = scan(&mut first);
    drop(first);
    let (second, _) = open_one(open)?;
    let none = || {
        Error::Format(
            "salvage: no audio could be read from the input (it ends before its first data)".into(),
        )
    };
    match second {
        Input::Dsd(r) => {
            let mut info = r.info();
            let good_bits = good.saturating_mul(8).min(info.samples);
            if good_bits == 0 && declared > 0 {
                return Err(none());
            }
            let gaps = gap(good_bits, declared);
            info.samples = good_bits;
            Ok((
                Input::Dsd(Box::new(CapDsd {
                    inner: r,
                    info,
                    left: good.min(good_bits.div_ceil(8)),
                })),
                gaps,
            ))
        }
        Input::Pcm(r) => {
            let mut info = r.info();
            let good = good.min(info.frames);
            if good < declared {
                if let Some(plan) = flac_resync::plan(open()?, declared) {
                    return flac_resync::build(open, plan, declared);
                }
            }
            if good == 0 && declared > 0 {
                return Err(none());
            }
            let gaps = gap(good, declared);
            info.frames = good;
            Ok((
                Input::Pcm(Box::new(CapPcm {
                    inner: r,
                    info,
                    left: good,
                })),
                gaps,
            ))
        }
        _ => Err(crate::io::unknown_input()),
    }
}

fn gap(good: u64, declared: u64) -> Vec<Gap> {
    if good < declared {
        vec![Gap {
            position: good,
            length: declared - good,
            reason: GapReason::Truncated,
        }]
    } else {
        Vec::new()
    }
}
