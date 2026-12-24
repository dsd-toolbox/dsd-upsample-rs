// SPDX-License-Identifier: MIT OR Apache-2.0
//! FLAC resynchronisation for salvage mode.
//!
//! A FLAC file has sync points: every frame starts with a sync code and a header checked by
//! a CRC-8, and ends with a CRC-16 of the whole frame. When the decoder meets a frame that
//! fails its checks, this module scans forward for the next frame that passes them, drops
//! the bytes in between, and fills the lost stretch with silence of exactly the lost length
//! (known from the frame numbers in the headers), so everything after the damage is kept
//! and the timing stays right.
//!
//! How: [`plan`] walks the file and lists the good frames (a frame is good when its header
//! checks, its CRC-16 holds and the next frame header, the end of the file or an ID3v1 tag
//! follows). [`build`] presents those frames, spliced together behind the original header
//! with the sample count patched, to the ordinary FLAC reader, checks once that all of it
//! decodes (frames after the first one that does not are given up), and wraps the reader so
//! that it delivers silence at each gap.
//!
//! Bounds: a candidate frame is examined over at most the largest size its header allows,
//! and the whole walk (bytes scanned, checksummed and read from the file) over a work
//! budget proportional to the file length, so damaged or crafted input cannot make it quadratic or unbounded. Memory is one window of at most
//! a few mebibytes (about twice the largest frame) plus 32 bytes per good frame.

use super::{read_at, Gap, GapReason, Patched};
use crate::io::{Input, PcmInfo, PcmRead};
use crate::{Error, Result};
use dsd2pcm::flac::FlacReader;
use std::io::{Read, Seek, SeekFrom};

/// Bytes read from the file at a time while looking for a sync code.
const SCAN: usize = 64 * 1024;
/// Smallest window read in one go.
const WIN: usize = 256 * 1024;
/// Work budget: bytes examined, as a multiple of the file length, plus a constant.
const BUDGET_FACTOR: u64 = 32;
const BUDGET_BASE: u64 = 16 << 20;

const fn crc16_table() -> [u16; 256] {
    let mut t = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u16) << 8;
        let mut k = 0;
        while k < 8 {
            c = if c & 0x8000 != 0 {
                (c << 1) ^ 0x8005
            } else {
                c << 1
            };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}

static CRC16: [u16; 256] = crc16_table();

fn crc16_update(crc: u16, b: u8) -> u16 {
    (crc << 8) ^ CRC16[usize::from((crc >> 8) as u8 ^ b)]
}

fn crc8(data: &[u8]) -> u8 {
    let mut c = 0u8;
    for &b in data {
        c ^= b;
        for _ in 0..8 {
            c = if c & 0x80 != 0 {
                (c << 1) ^ 0x07
            } else {
                c << 1
            };
        }
    }
    c
}

/// The fields of STREAMINFO this module needs.
#[derive(Clone, Copy)]
struct Si {
    /// The STREAMINFO body.
    raw: [u8; 34],
    /// Block size of every frame but the last, in a fixed-block-size stream.
    fixed_bs: u64,
    channels: u32,
    bits: u32,
}

fn parse_si(b: &[u8; 34]) -> Si {
    Si {
        raw: *b,
        fixed_bs: u64::from(u16::from_be_bytes([b[0], b[1]])),
        channels: u32::from((b[12] >> 1) & 7) + 1,
        bits: ((u32::from(b[12] & 1) << 4) | u32::from(b[13] >> 4)) + 1,
    }
}

/// A frame header that passed its checks.
struct Header {
    len: usize,
    bs: u64,
    num: u64,
    variable: bool,
}

fn parse_header(b: &[u8], si: &Si) -> Option<Header> {
    if b.len() < 6 || b[0] != 0xFF || (b[1] & 0xFE) != 0xF8 {
        return None;
    }
    let variable = b[1] & 1 == 1;
    let (bsc, rc) = (b[2] >> 4, b[2] & 15);
    if bsc == 0 || rc == 15 || b[3] & 1 != 0 {
        return None;
    }
    let ch = match b[3] >> 4 {
        c @ 0..=7 => u32::from(c) + 1,
        8..=10 => 2,
        _ => return None,
    };
    let bits = match (b[3] >> 1) & 7 {
        0 => si.bits,
        1 => 8,
        2 => 12,
        4 => 16,
        5 => 20,
        6 => 24,
        _ => return None,
    };
    if ch != si.channels || bits != si.bits {
        return None;
    }
    let first = b[4];
    let extra = match first {
        0x00..=0x7F => 0usize,
        0xC0..=0xDF => 1,
        0xE0..=0xEF => 2,
        0xF0..=0xF7 => 3,
        0xF8..=0xFB => 4,
        0xFC..=0xFD => 5,
        0xFE => 6,
        _ => return None,
    };
    let mut pos = 5 + extra;
    if b.len() <= pos {
        return None;
    }
    let mut num = if extra == 0 {
        u64::from(first)
    } else {
        u64::from(first & (0x7F >> (extra + 1)))
    };
    for &c in &b[5..pos] {
        if c & 0xC0 != 0x80 {
            return None;
        }
        num = (num << 6) | u64::from(c & 0x3F);
    }
    let bs = match bsc {
        1 => 192,
        2..=5 => 576u64 << (bsc - 2),
        6 => {
            let v = u64::from(*b.get(pos)?) + 1;
            pos += 1;
            v
        }
        7 => {
            let v = u64::from(u16::from_be_bytes([*b.get(pos)?, *b.get(pos + 1)?])) + 1;
            pos += 2;
            v
        }
        _ => 256u64 << (bsc - 8),
    };
    match rc {
        12 => pos += 1,
        13 | 14 => pos += 2,
        _ => {}
    }
    if b.len() <= pos || crc8(&b[..pos]) != b[pos] {
        return None;
    }
    Some(Header {
        len: pos + 1,
        bs,
        num,
        variable,
    })
}

/// Whether `frame` (one whole frame of `bs` samples) decodes.
fn decodes(si: &Si, frame: &[u8], bs: u64) -> bool {
    let mut body = si.raw;
    body[13] = (body[13] & 0xF0) | ((bs >> 32) & 0xF) as u8;
    body[14..18].copy_from_slice(&((bs & 0xFFFF_FFFF) as u32).to_be_bytes());
    let mut v = b"fLaC".to_vec();
    v.extend_from_slice(&[0x80, 0, 0, 34]);
    v.extend_from_slice(&body);
    v.extend_from_slice(frame);
    let Ok(mut r) = FlacReader::new(std::io::Cursor::new(v)) else {
        return false;
    };
    let mut bufs = vec![Vec::<f64>::new(); si.channels as usize];
    let mut got = 0u64;
    while let Ok(n) = r.read_frames(4096, &mut bufs) {
        if n == 0 {
            break;
        }
        got += n as u64;
        bufs.iter_mut().for_each(Vec::clear);
    }
    got == bs
}

/// A frame that passed all its checks.
#[derive(Clone, Copy)]
struct Good {
    start: u64,
    end: u64,
    /// First sample (per channel) of the frame.
    sample: u64,
    len: u64,
}

/// A window on the file.
struct Win<R> {
    r: R,
    base: u64,
    buf: Vec<u8>,
    file_len: u64,
    work: u64,
    budget: u64,
}

impl<R: Read + Seek> Win<R> {
    /// Up to `n` bytes at `at` (fewer at the end of the file, and none when a refill is
    /// needed with the work budget spent). A refill keeps the part of the window that is
    /// still wanted and reads only the missing tail; every byte read is charged to `work`.
    fn get(&mut self, at: u64, n: usize) -> &[u8] {
        if at >= self.file_len {
            return &[];
        }
        let end = (at + n as u64).min(self.file_len);
        let have_end = self.base + self.buf.len() as u64;
        if at < self.base || end > have_end {
            if self.out_of_budget() {
                return &[];
            }
            // read ahead past `end`, so that a run of nearby candidates refills rarely
            let to = (end + n.max(WIN) as u64).min(self.file_len);
            if at >= self.base && at <= have_end {
                self.buf.drain(..(at - self.base) as usize);
            } else {
                self.buf.clear();
            }
            self.base = at;
            let from = at + self.buf.len() as u64;
            let old = self.buf.len();
            let mut got = 0usize;
            if to > from {
                self.buf.resize(old + (to - from) as usize, 0);
                if self.r.seek(SeekFrom::Start(from)).is_ok() {
                    while old + got < self.buf.len() {
                        match self.r.read(&mut self.buf[old + got..]) {
                            Ok(0) | Err(_) => break,
                            Ok(k) => got += k,
                        }
                    }
                }
                self.buf.truncate(old + got);
            }
            self.work += got as u64;
        }
        let off = (at - self.base) as usize;
        let e = ((end - self.base) as usize).min(self.buf.len());
        &self.buf[off.min(e)..e]
    }

    fn out_of_budget(&self) -> bool {
        self.work > self.budget
    }

    /// The frame that starts exactly at `q`, if there is one.
    fn frame_at(&mut self, q: u64, si: &Si) -> Option<Good> {
        let hdr = parse_header(self.get(q, 32), si)?;
        let ch = u64::from(si.channels);
        let maxlen = 32 + ch * (hdr.bs * (u64::from(si.bits / 8) + 1) + 16);
        let maxlen = usize::try_from(maxlen).ok()?;
        let file_len = self.file_len;
        let s = self.get(q, maxlen + 24);
        let mut crc = 0u16;
        let mut found = None;
        // a frame whose checksum holds but that no frame header follows: kept only when it
        // decodes (a damaged frame passes a 16-bit check by chance now and then)
        let mut fallback = None;
        let mut used = 0;
        for (i, &b) in s.iter().enumerate().take(maxlen) {
            crc = crc16_update(crc, b);
            used = i + 1;
            let end = i + 1;
            if end < hdr.len + 3 || crc != 0 {
                continue;
            }
            let at_end = q + end as u64 == file_len;
            let id3v1 = q + end as u64 + 128 == file_len
                && s.get(end..end + 3).is_some_and(|t| t == b"TAG");
            if at_end || id3v1 || parse_header(&s[end..], si).is_some() {
                found = Some(end);
                break;
            }
            fallback.get_or_insert(end);
        }
        if found.is_none() {
            found = fallback.filter(|&end| decodes(si, &s[..end], hdr.bs));
        }
        self.work += used as u64;
        let end = found?;
        let sample = if hdr.variable {
            hdr.num
        } else {
            hdr.num.checked_mul(si.fixed_bs)?
        };
        Some(Good {
            start: q,
            end: q + end as u64,
            sample,
            len: hdr.bs,
        })
    }

    /// The first frame that starts at or after `from`.
    fn find(&mut self, from: u64, si: &Si) -> Option<Good> {
        let mut p = from;
        loop {
            if self.out_of_budget() {
                return None;
            }
            let s = self.get(p, SCAN);
            if s.len() < 6 {
                return None;
            }
            let hit = (0..s.len() - 1).find(|&i| s[i] == 0xFF && (s[i + 1] & 0xFE) == 0xF8);
            let scanned = hit.unwrap_or(s.len() - 1);
            let slen = s.len();
            self.work += scanned as u64;
            let Some(i) = hit else {
                p += (slen - 1) as u64;
                continue;
            };
            let q = p + i as u64;
            if let Some(g) = self.frame_at(q, si) {
                return Some(g);
            }
            p = q + 1;
        }
    }
}

/// Where the audio frames start, where the STREAMINFO body is, and its bytes.
fn container<R: Read + Seek>(r: &mut R, len: u64) -> Option<(u64, u64, [u8; 34])> {
    let mut pos = 0u64;
    let mut tags = 0;
    loop {
        let m = read_at(r, pos, 4)?;
        if m == b"fLaC" {
            pos += 4;
            break;
        }
        if &m[..3] != b"ID3" || tags == 16 {
            return None;
        }
        let h = read_at(r, pos + 6, 4)?;
        if h.iter().any(|&b| b & 0x80 != 0) {
            return None;
        }
        let size = h.iter().fold(0u64, |a, &b| (a << 7) | u64::from(b));
        let flags = read_at(r, pos + 5, 1)?[0];
        pos += 10 + size + if flags & 0x10 != 0 { 10 } else { 0 };
        tags += 1;
    }
    let mut si = None;
    for n in 0..4096 {
        let h = read_at(r, pos, 4)?;
        let last = h[0] & 0x80 != 0;
        let blen = u64::from(u32::from_be_bytes([0, h[1], h[2], h[3]]));
        if pos + 4 + blen > len {
            return None;
        }
        if n == 0 {
            if h[0] & 0x7F != 0 || blen != 34 {
                return None;
            }
            let b: [u8; 34] = read_at(r, pos + 4, 34)?.try_into().ok()?;
            si = Some((pos + 4, b));
        }
        pos += 4 + blen;
        if last {
            let (off, b) = si?;
            return Some((pos, off, b));
        }
    }
    None
}

/// The good frames of a FLAC file and where its header is.
pub(super) struct Plan {
    frames_at: u64,
    si_off: u64,
    si_body: [u8; 34],
    frames: Vec<Good>,
}

/// Lists the good frames of the FLAC file in `r`, whose STREAMINFO declares `declared`
/// samples per channel. `None` when `r` is not a FLAC file this module understands or no
/// good frame is found.
pub(super) fn plan<R: Read + Seek>(mut r: R, declared: u64) -> Option<Plan> {
    let len = r.seek(SeekFrom::End(0)).ok()?;
    let (frames_at, si_off, si_body) = container(&mut r, len)?;
    let si = parse_si(&si_body);
    let mut w = Win {
        r,
        base: 0,
        buf: Vec::new(),
        file_len: len,
        work: 0,
        budget: len
            .saturating_mul(BUDGET_FACTOR)
            .saturating_add(BUDGET_BASE),
    };
    let mut frames: Vec<Good> = Vec::new();
    let mut expected = 0u64;
    let mut p = frames_at;
    while let Some(g) = w.find(p, &si) {
        let stop = g.sample.checked_add(g.len);
        match stop {
            Some(stop) if g.sample >= expected && stop <= declared => {
                expected = stop;
                p = g.end;
                frames.push(g);
            }
            // a header that passes its checks by chance, or a repeated frame
            _ => p = g.start + 1,
        }
    }
    if frames.is_empty() {
        return None;
    }
    Some(Plan {
        frames_at,
        si_off,
        si_body,
        frames,
    })
}

/// The gaps of a plan: stretches between good frames (corrupt) and what is missing at the
/// end (truncated).
fn gaps_of(frames: &[Good], declared: u64) -> Vec<Gap> {
    let mut gaps = Vec::new();
    let mut pos = 0u64;
    for f in frames {
        if f.sample > pos {
            gaps.push(Gap {
                position: pos,
                length: f.sample - pos,
                reason: GapReason::Corrupt,
            });
        }
        pos = f.sample + f.len;
    }
    if pos < declared {
        gaps.push(Gap {
            position: pos,
            length: declared - pos,
            reason: GapReason::Truncated,
        });
    }
    gaps
}

/// The bytes of the original file that make up the clean stream, in order.
struct Spliced<R> {
    inner: R,
    /// (virtual start, source offset, length), in order, none empty.
    segs: Vec<(u64, u64, u64)>,
    total: u64,
    pos: u64,
    inner_pos: Option<u64>,
}

impl<R> Spliced<R> {
    fn new(inner: R, plan: &Plan) -> Self {
        let mut ranges: Vec<(u64, u64)> = vec![(0, plan.frames_at)];
        for f in &plan.frames {
            if ranges.last().is_some_and(|l| l.1 == f.start) {
                if let Some(l) = ranges.last_mut() {
                    l.1 = f.end;
                }
            } else {
                ranges.push((f.start, f.end));
            }
        }
        let mut segs = Vec::with_capacity(ranges.len());
        let mut v = 0u64;
        for (a, b) in ranges {
            segs.push((v, a, b - a));
            v += b - a;
        }
        Spliced {
            inner,
            segs,
            total: v,
            pos: 0,
            inner_pos: None,
        }
    }
}

impl<R: Read + Seek> Read for Spliced<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.total || buf.is_empty() {
            return Ok(0);
        }
        let i = self.segs.partition_point(|s| s.0 + s.2 <= self.pos);
        let (vs, so, l) = self.segs[i];
        let off = self.pos - vs;
        let n = (buf.len() as u64).min(l - off) as usize;
        let want = so + off;
        if self.inner_pos != Some(want) {
            self.inner_pos = None;
            self.inner.seek(SeekFrom::Start(want))?;
        }
        self.inner_pos = None;
        let got = self.inner.read(&mut buf[..n])?;
        self.inner_pos = Some(want + got as u64);
        self.pos += got as u64;
        Ok(got)
    }
}

impl<R: Read + Seek> Seek for Spliced<R> {
    fn seek(&mut self, from: SeekFrom) -> std::io::Result<u64> {
        let np = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(d) => self.total.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        let Some(np) = np else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "seek before the start",
            ));
        };
        self.pos = np;
        Ok(np)
    }
}

type Clean<R> = FlacReader<Patched<Spliced<R>>>;

fn open_clean<R: Read + Seek + Send + 'static>(
    open: &mut dyn FnMut() -> Result<R>,
    plan: &Plan,
) -> Result<Clean<R>> {
    let good: u64 = plan.frames.iter().map(|f| f.len).sum();
    // total samples: the low 4 bits of byte 13 and bytes 14..18 of STREAMINFO
    let mut patch = vec![(plan.si_body[13] & 0xF0) | ((good >> 32) & 0xF) as u8];
    patch.extend_from_slice(&((good & 0xFFFF_FFFF) as u32).to_be_bytes());
    let src = Patched {
        inner: Spliced::new(open()?, plan),
        patches: vec![(plan.si_off + 13, patch)],
        pos: 0,
    };
    Ok(FlacReader::new(src)?)
}

/// Delivers the clean stream with silence at each filled gap.
struct Fill {
    inner: Box<dyn PcmRead + Send>,
    info: PcmInfo,
    /// (position, length) in output frames, in order.
    fills: Vec<(u64, u64)>,
    next: usize,
    pos: u64,
}

impl PcmRead for Fill {
    fn info(&self) -> PcmInfo {
        self.info
    }

    fn read_frames(&mut self, max_frames: usize, out: &mut [Vec<f64>]) -> dsd2pcm::Result<usize> {
        if self.pos >= self.info.frames {
            return Ok(0);
        }
        let max = max_frames.max(1) as u64;
        match self.fills.get(self.next).copied() {
            Some((gs, gl)) if self.pos >= gs => {
                let n = max.min(gs + gl - self.pos) as usize;
                for o in out.iter_mut() {
                    o.resize(o.len() + n, 0.0);
                }
                self.pos += n as u64;
                if self.pos >= gs + gl {
                    self.next += 1;
                }
                Ok(n)
            }
            next => {
                let lim = next.map_or(self.info.frames, |g| g.0);
                let n = max.min(lim - self.pos) as usize;
                let got = self.inner.read_frames(n, out)?;
                if got == 0 {
                    return Err(dsd2pcm::Error::format(
                        dsd2pcm::FormatErrorKind::Truncated,
                        "salvage: FLAC stream ended early",
                    ));
                }
                self.pos += got as u64;
                Ok(got)
            }
        }
    }
}

/// Opens the clean stream of `plan` with silence in the gaps between good frames. Returns
/// the input (it ends at the last good frame) and all gaps, the missing end included.
pub(super) fn build<R: Read + Seek + Send + 'static>(
    open: &mut dyn FnMut() -> Result<R>,
    mut plan: Plan,
    declared: u64,
) -> Result<(Input, Vec<Gap>)> {
    // every kept frame must decode: give up the frames from the first one that does not
    loop {
        let good: u64 = plan.frames.iter().map(|f| f.len).sum();
        if good == 0 {
            return Err(Error::Format(
                "salvage: no audio could be read from the input (it ends before its first data)"
                    .into(),
            ));
        }
        let mut rd = open_clean(open, &plan)?;
        let ch = usize::from(rd.info().channels);
        let mut bufs = vec![Vec::<f64>::new(); ch];
        let mut got = 0u64;
        while let Ok(n) = rd.read_frames(4096, &mut bufs) {
            if n == 0 {
                break;
            }
            got += n as u64;
            bufs.iter_mut().for_each(Vec::clear);
        }
        if got >= good {
            break;
        }
        let mut acc = 0u64;
        let mut keep = 0;
        for f in &plan.frames {
            if acc + f.len > got {
                break;
            }
            acc += f.len;
            keep += 1;
        }
        plan.frames.truncate(keep);
    }
    let rd = open_clean(open, &plan)?;
    let mut info = rd.info();
    let end = plan.frames.last().map_or(0, |f| f.sample + f.len);
    let mut fills = Vec::new();
    let mut pos = 0u64;
    for f in &plan.frames {
        if f.sample > pos {
            fills.push((pos, f.sample - pos));
        }
        pos = f.sample + f.len;
    }
    info.frames = end;
    let gaps = gaps_of(&plan.frames, declared);
    Ok((
        Input::Pcm(Box::new(Fill {
            inner: Box::new(rd),
            info,
            fills,
            next: 0,
            pos: 0,
        })),
        gaps,
    ))
}
