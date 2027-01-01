// SPDX-License-Identifier: MIT OR Apache-2.0
//! Streaming conversion: push input as it arrives, receive DSD output as it is produced.
//!
//! Gives the same bytes as [`crate::convert()`] for the same input and settings, however the
//! input is split into pushes. Runs on the calling thread.

use crate::convert::{
    build_range, max_flushes, output_len, Built, Chunk, ChunkRef, FrontStage, InputFormat,
    ModStage, IDLE_BYTES,
};
use crate::filters::IDLE;
use crate::modulator::Counters;
use crate::{Error, Options, Result};
use std::time::{Duration, Instant};

/// Receives output: one byte vector per channel (MSB-first, equal lengths).
///
/// If it returns an error, that output is not delivered and cannot be recovered: the stream
/// is poisoned, and every later `push_*` or `finish*` call returns an error. Discard the
/// stream (the output so far is incomplete).
pub type Emit<'a> = &'a mut dyn FnMut(&[Vec<u8>]) -> Result<()>;

/// A streaming converter to DSD64 (from PCM), DSD128, DSD256, DSD512 or DSD1024.
pub struct Stream {
    fronts: Vec<FrontStage>,
    mods: Vec<ModStage>,
    fmt: InputFormat,
    fout: u32,
    pcm_chunk: usize,
    /// Input samples per channel so far.
    n_in: u64,
    /// Filter delay in output samples.
    delay: u64,
    finished: bool,
    /// What `reset` rebuilds from.
    opts: Options,
    channels_total: u16,
    first: u16,
    /// Duration of the last push and of the slowest push since the last reset of the figures.
    last_push: Duration,
    worst_push: Duration,
    /// An `emit` call failed: its output was dropped, so the stream cannot go on.
    failed: bool,
}

impl Stream {
    /// A converter for `channels` channels of `fmt` (`opts.threads` is ignored).
    pub fn new(fmt: InputFormat, channels: u16, opts: &Options) -> Result<Stream> {
        Stream::with_channels(fmt, channels, 0, channels, opts)
    }

    /// A one-channel converter for channel `channel` (counting from 0) of a signal of `of`
    /// channels, for a caller that runs each channel on its own thread. It gives the same
    /// bytes as that channel of `Stream::new(fmt, of, opts)`, with dither and room
    /// correction too, which come from the channel's index in the whole signal. Push it
    /// that channel only (a one-element slice).
    pub fn new_channel(fmt: InputFormat, channel: u16, of: u16, opts: &Options) -> Result<Stream> {
        Stream::with_channels(fmt, of, channel, 1, opts)
    }

    fn with_channels(
        fmt: InputFormat,
        total: u16,
        first: u16,
        count: u16,
        opts: &Options,
    ) -> Result<Stream> {
        if opts.salvage {
            return Err(crate::Error::InvalidArgument(
                "salvage applies to file conversions, not to a Stream".into(),
            ));
        }
        let Built {
            fronts,
            mods,
            fout,
            pcm_chunk,
        } = build_range(fmt, total, first, count, opts)?;
        let delay = mods.first().map_or(0, ModStage::delay);
        Ok(Stream {
            fronts,
            mods,
            fmt,
            fout,
            pcm_chunk,
            n_in: 0,
            delay,
            finished: false,
            opts: opts.clone(),
            channels_total: total,
            first,
            last_push: Duration::ZERO,
            worst_push: Duration::ZERO,
            failed: false,
        })
    }

    /// Starts over, as after a seek: drops all filter and modulator state and any held-back
    /// output, and counts input from zero again. The stream then gives the bytes of a new
    /// `Stream` with the same settings. It allocates (the stages are rebuilt, in well under
    /// a millisecond), so call it from the control thread, not from a push path. Also
    /// reopens a finished stream. The figures of [`Stream::worst_push_time`] are kept.
    pub fn reset(&mut self) -> Result<()> {
        let Built {
            fronts,
            mods,
            pcm_chunk,
            ..
        } = build_range(
            self.fmt,
            self.channels_total,
            self.first,
            self.fronts.len() as u16,
            &self.opts,
        )?;
        self.fronts = fronts;
        self.mods = mods;
        self.pcm_chunk = pcm_chunk;
        self.n_in = 0;
        self.finished = false;
        self.failed = false;
        Ok(())
    }

    /// How long the last push took (including the callback of the push that emits).
    pub fn last_push_time(&self) -> Duration {
        self.last_push
    }

    /// The longest push since the stream was built or [`Stream::reset_push_stats`] was
    /// called, for a host that sizes its buffer from the worst case.
    ///
    /// There is no fixed bound in time: the work of a push is proportional to its length
    /// (the stages run in blocks of 1024 front-end samples and keep no backlog between
    /// pushes), so the bound is the push length times the per-sample cost on the host.
    /// The caller chooses the length; shorter pushes bound the time of one push.
    pub fn worst_push_time(&self) -> Duration {
        self.worst_push
    }

    /// Clears the figure of [`Stream::worst_push_time`].
    pub fn reset_push_stats(&mut self) {
        self.worst_push = Duration::ZERO;
    }

    /// Output sample rate in Hz.
    pub fn out_rate(&self) -> u32 {
        self.fout
    }

    /// Number of channels.
    pub fn channels(&self) -> usize {
        self.fronts.len()
    }

    /// Modulator counters per channel so far.
    pub fn counters(&self) -> Vec<Counters> {
        self.mods.iter().map(|m| m.modulator.counters()).collect()
    }

    fn check_failed(&self) -> Result<()> {
        if self.failed {
            return Err(Error::InvalidArgument(
                "the stream failed earlier (an emit call returned an error); output is incomplete"
                    .into(),
            ));
        }
        Ok(())
    }

    fn check(&self, n: usize, mut lens: impl Iterator<Item = usize>) -> Result<usize> {
        self.check_failed()?;
        if self.finished {
            return Err(Error::InvalidArgument("the stream is finished".into()));
        }
        if n != self.channels() {
            return Err(Error::InvalidArgument(format!(
                "{n} channels pushed, the stream has {}",
                self.channels()
            )));
        }
        let first = lens.next().unwrap_or(0);
        if lens.any(|l| l != first) {
            return Err(Error::InvalidArgument(
                "channels of different lengths".into(),
            ));
        }
        Ok(first)
    }

    /// Hands a push's output to `emit`; an error poisons the stream, because the output is lost.
    fn emit_out(&mut self, out: &[Vec<u8>], emit: Emit<'_>) -> Result<()> {
        if out.first().is_some_and(|o| !o.is_empty()) {
            if let Err(e) = emit(out) {
                self.failed = true;
                return Err(e);
            }
        }
        Ok(())
    }

    /// Pushes DSD bytes (MSB-first), one slice per channel, of equal lengths.
    pub fn push_dsd(&mut self, chans: &[&[u8]], emit: Emit<'_>) -> Result<()> {
        let mut out = vec![Vec::new(); self.channels()];
        self.push_dsd_into(chans, &mut out)?;
        self.emit_out(&out, emit)
    }

    /// Pushes PCM frames (full scale +-1.0), one slice per channel, of equal lengths.
    pub fn push_pcm(&mut self, chans: &[&[f64]], emit: Emit<'_>) -> Result<()> {
        let mut out = vec![Vec::new(); self.channels()];
        self.push_pcm_into(chans, &mut out)?;
        self.emit_out(&out, emit)
    }

    /// [`Stream::push_dsd`] for a real-time thread: borrows the input and appends the output
    /// bytes to `out`, one vector per channel, which the caller owns and empties. After the
    /// first pushes have grown the stream's buffers and `out` to the size of a push, a push
    /// does not allocate. Errors if `out` has not one vector per channel.
    pub fn push_dsd_into(&mut self, chans: &[&[u8]], out: &mut [Vec<u8>]) -> Result<()> {
        let n = self.check(chans.len(), chans.iter().map(|c| c.len()))?;
        if !matches!(self.fmt, InputFormat::Dsd { .. }) {
            return Err(Error::InvalidArgument("the stream takes PCM".into()));
        }
        self.check_out(out)?;
        let t = Instant::now();
        self.n_in += 8 * n as u64;
        self.run_into(|c| ChunkRef::Dsd(chans[c]), out);
        self.timed(t);
        Ok(())
    }

    /// [`Stream::push_pcm`] with caller-owned output; see [`Stream::push_dsd_into`].
    pub fn push_pcm_into(&mut self, chans: &[&[f64]], out: &mut [Vec<u8>]) -> Result<()> {
        let n = self.check(chans.len(), chans.iter().map(|c| c.len()))?;
        if !matches!(self.fmt, InputFormat::Pcm { .. }) {
            return Err(Error::InvalidArgument("the stream takes DSD".into()));
        }
        self.check_out(out)?;
        let t = Instant::now();
        self.n_in += n as u64;
        self.run_into(|c| ChunkRef::Pcm(chans[c]), out);
        self.timed(t);
        Ok(())
    }

    fn check_out(&self, out: &[Vec<u8>]) -> Result<()> {
        if out.len() != self.channels() {
            return Err(Error::InvalidArgument(format!(
                "{} output buffers, the stream has {} channels",
                out.len(),
                self.channels()
            )));
        }
        Ok(())
    }

    fn timed(&mut self, t: Instant) {
        self.last_push = t.elapsed();
        self.worst_push = self.worst_push.max(self.last_push);
    }

    fn run_into<'a>(&mut self, get: impl Fn(usize) -> ChunkRef<'a>, out: &mut [Vec<u8>]) {
        for (c, ((f, m), o)) in self
            .fronts
            .iter_mut()
            .zip(&mut self.mods)
            .zip(out.iter_mut())
            .enumerate()
        {
            f.process_ref(get(c), &mut |u| m.process(u));
            m.end_chunk_into(o);
        }
    }

    /// How far the output lags the input, in output samples: the filters' delay, and that of a
    /// modulator that searches. The stream compensates it: the output starts with the input's
    /// first sample, that many samples late (plus up to 7 bits that wait
    /// for a whole byte). For a host's latency report.
    pub fn delay(&self) -> u64 {
        self.delay
    }

    /// Ends the input: emits the rest of the output, which then has exactly
    /// `input samples x output rate / input rate` samples per channel, and returns that
    /// number.
    pub fn finish(&mut self, emit: Emit<'_>) -> Result<u64> {
        let n = self.n_in;
        self.finish_exact(n, emit)
    }

    /// [`Stream::finish`] for an input of exactly `samples` samples per channel: for DSD
    /// input whose last byte is partly padding (DSF and DFF store whole bytes), so that the
    /// output length matches the real input.
    ///
    /// Only the padding of the last byte can be declared away: for DSD input, `samples`
    /// must be at most the samples pushed (8 per byte) and more than the samples pushed
    /// minus 8 (less than one byte shorter); for PCM input, it must equal the frames
    /// pushed. Anything else is an [`Error::InvalidArgument`] and leaves the stream
    /// unfinished: output for the pushed input may already have been emitted, so a shorter
    /// declared length could not be honoured.
    pub fn finish_exact(&mut self, samples: u64, emit: Emit<'_>) -> Result<u64> {
        self.check_failed()?;
        if self.finished {
            return Err(Error::InvalidArgument("the stream is finished".into()));
        }
        if samples > self.n_in {
            return Err(Error::InvalidArgument(format!(
                "{samples} samples declared, {} pushed",
                self.n_in
            )));
        }
        let slack = match self.fmt {
            InputFormat::Dsd { .. } => 7,
            InputFormat::Pcm { .. } => 0,
        };
        if samples < self.n_in.saturating_sub(slack) {
            return Err(Error::InvalidArgument(format!(
                "{samples} samples declared, less than the {} already pushed minus the \
                 padding of one byte",
                self.n_in
            )));
        }
        let n_out = output_len(samples, self.fmt.rate(), self.fout)?;
        self.finished = true;
        for m in &mut self.mods {
            m.packer.left = n_out.saturating_sub(m.packer.taken);
        }
        let (idle, idle_len) = match self.fmt {
            InputFormat::Dsd { .. } => (Chunk::Dsd(vec![IDLE; IDLE_BYTES]), 8 * IDLE_BYTES),
            InputFormat::Pcm { .. } => (Chunk::Pcm(vec![0.0; self.pcm_chunk]), self.pcm_chunk),
        };
        for _ in 0..=max_flushes(self.delay, idle_len, self.fmt.rate(), self.fout) {
            // The first pass emits what the packers hold back from earlier pushes.
            let mut out = Vec::with_capacity(self.channels());
            let mut done = false;
            for (f, m) in self.fronts.iter_mut().zip(&mut self.mods) {
                if !m.packer.done() {
                    f.process(&idle, &mut |u| m.process(u));
                }
                let (bytes, d) = m.end_chunk();
                out.push(bytes);
                done = d;
            }
            if !out[0].is_empty() {
                if let Err(e) = emit(&out) {
                    self.failed = true;
                    return Err(e);
                }
            }
            if done {
                return Ok(n_out);
            }
        }
        Err(Error::InvalidArgument("flush did not complete".into()))
    }
}
