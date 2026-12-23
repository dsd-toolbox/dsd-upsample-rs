// SPDX-License-Identifier: MIT OR Apache-2.0
//! The crate's own stream traits and input type.
//!
//! [`DsdRead`] (a DSD source), [`PcmRead`] (a PCM source) and [`DsdWrite`] (a DSD sink) are
//! this crate's, with this crate's [`Error`]: a program or a test implements them directly.
//! The container readers and writers of `dsd2pcm` (DSF, DFF, WAV, FLAC) implement them too, so
//! they can be passed wherever a trait object of these is taken.
//!
//! DSD data moves as one byte vector per channel, **MSB-first**: the earliest sample of each
//! byte is bit 7, and a 1 bit means +1.

use crate::{Error, Result};
use std::path::Path;
use std::sync::{Arc, Mutex};

pub use dsd2pcm::io::{DsdInfo, PcmInfo, MAX_CHUNK};

/// A source of DSD data.
pub trait DsdRead {
    /// Stream description.
    fn info(&self) -> DsdInfo;
    /// Appends up to about `max_bytes` bytes per channel (MSB-first) to `out[ch]`.
    /// Returns the number of bytes appended per channel; 0 means end of stream.
    /// Every channel receives the same count. The final byte may hold padding bits
    /// beyond [`DsdInfo::samples`].
    fn read_bytes(&mut self, max_bytes: usize, out: &mut [Vec<u8>]) -> Result<usize>;
    /// Raw metadata block (an ID3v2 tag in DSF) to carry over to the output, if any.
    fn metadata(&self) -> Option<&[u8]> {
        None
    }
    /// DSF channel-type code, if the source declared one.
    fn channel_type(&self) -> Option<u32> {
        None
    }
    /// The speakers of the channels as a `WAVE_FORMAT_EXTENSIBLE` channel mask, if the source
    /// declares a layout that maps to one. By default, the mask of
    /// [`DsdRead::channel_type`].
    fn channel_mask(&self) -> Option<u32> {
        self.channel_type()
            .and_then(|t| dsd2pcm::dsf::channel_mask_for_type(t, self.info().channels))
    }
}

/// A sink for DSD data.
pub trait DsdWrite {
    /// Writes the same number of MSB-first bytes for every channel.
    fn write_bytes(&mut self, data: &[Vec<u8>]) -> Result<()>;
    /// Writes trailing structures and fixes up header sizes. `samples` is the exact
    /// number of samples per channel (at most 8 times the bytes written).
    fn finish(&mut self, samples: u64) -> Result<()>;
}

/// A source of PCM data, normalised so that digital full scale is +-1.0.
pub trait PcmRead {
    /// Stream description.
    fn info(&self) -> PcmInfo;
    /// Appends up to `max_frames` frames to `out[ch]`. Returns frames appended; 0 = end.
    fn read_frames(&mut self, max_frames: usize, out: &mut [Vec<f64>]) -> Result<usize>;
    /// The channel mask the file declares, as it is; `None` if it declares none.
    fn channel_mask(&self) -> Option<u32> {
        None
    }
}

// The dsd2pcm readers and writers are sources and sinks of these traits.
impl<R: dsd2pcm::io::DsdRead> DsdRead for R {
    fn info(&self) -> DsdInfo {
        dsd2pcm::io::DsdRead::info(self)
    }
    fn read_bytes(&mut self, max_bytes: usize, out: &mut [Vec<u8>]) -> Result<usize> {
        Ok(dsd2pcm::io::DsdRead::read_bytes(self, max_bytes, out)?)
    }
    fn metadata(&self) -> Option<&[u8]> {
        dsd2pcm::io::DsdRead::metadata(self)
    }
    fn channel_type(&self) -> Option<u32> {
        dsd2pcm::io::DsdRead::channel_type(self)
    }
    fn channel_mask(&self) -> Option<u32> {
        dsd2pcm::io::DsdRead::channel_mask(self)
    }
}

impl<W: dsd2pcm::io::DsdWrite> DsdWrite for W {
    fn write_bytes(&mut self, data: &[Vec<u8>]) -> Result<()> {
        Ok(dsd2pcm::io::DsdWrite::write_bytes(self, data)?)
    }
    fn finish(&mut self, samples: u64) -> Result<()> {
        Ok(dsd2pcm::io::DsdWrite::finish(self, samples)?)
    }
}

impl<R: dsd2pcm::io::PcmRead> PcmRead for R {
    fn info(&self) -> PcmInfo {
        dsd2pcm::io::PcmRead::info(self)
    }
    fn read_frames(&mut self, max_frames: usize, out: &mut [Vec<f64>]) -> Result<usize> {
        Ok(dsd2pcm::io::PcmRead::read_frames(self, max_frames, out)?)
    }
    fn channel_mask(&self) -> Option<u32> {
        dsd2pcm::io::PcmRead::channel_mask(self)
    }
}

/// An opened input file.
pub enum Input {
    /// DSD input (DSF or DFF).
    Dsd(Box<dyn DsdRead + Send>),
    /// PCM input (WAV or FLAC).
    Pcm(Box<dyn PcmRead + Send>),
}

impl std::fmt::Debug for Input {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Input::Dsd(r) => write!(f, "Input::Dsd({:?})", r.info()),
            Input::Pcm(r) => write!(f, "Input::Pcm({:?})", r.info()),
        }
    }
}

/// Opens a DSF, DFF, WAV or FLAC file, recognised by its first four bytes (FLAC also
/// after a leading ID3v2 tag). A file that ends before the audio its header declares is
/// refused; [`crate::salvage`] converts what is there.
pub fn open_input(path: &Path) -> Result<Input> {
    Ok(match dsd2pcm::open_input(path)? {
        dsd2pcm::Input::Dsd(r) => Input::Dsd(Box::new(BoxedDsd(r))),
        dsd2pcm::Input::Pcm(r) => {
            // dsd2pcm refuses a short DSF, DFF and FLAC itself, but takes a short WAV as a shorter one
            let have = r.info().frames;
            match crate::salvage::declared_wav_frames(&mut std::fs::File::open(path)?)? {
                Some(declared) if declared > have => {
                    return Err(Error::Format(format!(
                        "the WAV file is truncated: its header declares {declared} samples, it holds {have} \
                         (salvage converts what is there)"
                    )))
                }
                _ => {}
            }
            Input::Pcm(Box::new(BoxedPcm(r)))
        }
    })
}

/// A boxed `dsd2pcm` DSD reader.
struct BoxedDsd(Box<dyn dsd2pcm::io::DsdRead + Send>);

impl dsd2pcm::io::DsdRead for BoxedDsd {
    fn info(&self) -> DsdInfo {
        self.0.info()
    }
    fn read_bytes(&mut self, max_bytes: usize, out: &mut [Vec<u8>]) -> dsd2pcm::Result<usize> {
        self.0.read_bytes(max_bytes, out)
    }
    fn metadata(&self) -> Option<&[u8]> {
        self.0.metadata()
    }
    fn channel_type(&self) -> Option<u32> {
        self.0.channel_type()
    }
    fn channel_mask(&self) -> Option<u32> {
        self.0.channel_mask()
    }
}

/// A boxed `dsd2pcm` PCM reader.
struct BoxedPcm(Box<dyn dsd2pcm::io::PcmRead + Send>);

impl PcmRead for BoxedPcm {
    fn info(&self) -> PcmInfo {
        self.0.info()
    }
    fn read_frames(&mut self, max_frames: usize, out: &mut [Vec<f64>]) -> Result<usize> {
        Ok(self.0.read_frames(max_frames, out)?)
    }
    fn channel_mask(&self) -> Option<u32> {
        self.0.channel_mask()
    }
}

/// Lends a [`DsdRead`] to `dsd2pcm` code. An error of the source is kept as it is and
/// comes back from [`with_d2p_source`].
struct ToD2p {
    inner: Box<dyn DsdRead + Send>,
    err: Arc<Mutex<Option<Error>>>,
}

impl dsd2pcm::io::DsdRead for ToD2p {
    fn info(&self) -> DsdInfo {
        self.inner.info()
    }
    fn read_bytes(&mut self, max_bytes: usize, out: &mut [Vec<u8>]) -> dsd2pcm::Result<usize> {
        self.inner.read_bytes(max_bytes, out).map_err(|e| {
            if let Ok(mut slot) = self.err.lock() {
                *slot = Some(e);
            }
            dsd2pcm::Error::Io(std::io::Error::other("the DSD source failed"))
        })
    }
    fn metadata(&self) -> Option<&[u8]> {
        self.inner.metadata()
    }
    fn channel_type(&self) -> Option<u32> {
        self.inner.channel_type()
    }
    fn channel_mask(&self) -> Option<u32> {
        self.inner.channel_mask()
    }
}

/// Runs `f` on `r` as a `dsd2pcm` source; a failure of `r` itself is returned as it was.
pub(crate) fn with_d2p_source<T>(
    r: Box<dyn DsdRead + Send>,
    f: impl FnOnce(Box<dyn dsd2pcm::io::DsdRead + Send>) -> dsd2pcm::Result<T>,
) -> Result<T> {
    let err = Arc::new(Mutex::new(None));
    let src = ToD2p {
        inner: r,
        err: Arc::clone(&err),
    };
    match f(Box::new(src)) {
        Ok(v) => Ok(v),
        Err(e) => {
            let own = err.lock().ok().and_then(|mut s| s.take());
            Err(own.unwrap_or_else(|| e.into()))
        }
    }
}
