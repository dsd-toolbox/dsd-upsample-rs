// SPDX-License-Identifier: MIT OR Apache-2.0
//! Stream traits and input type: `dsd2pcm`'s.
//!
//! [`DsdRead`] (a DSD source), [`PcmRead`] (a PCM source) and [`DsdWrite`] (a DSD sink) are
//! the traits of `dsd2pcm` 0.3, which the container readers and writers (DSF, DFF, WAV,
//! FLAC) implement and which a program or a test can implement itself. Their errors are
//! `dsd2pcm`'s; this crate's [`Error`](crate::Error) converts from them.
//!
//! DSD data moves as one byte vector per channel, **MSB-first**: the earliest sample of each
//! byte is bit 7, and a 1 bit means +1.

pub use dsd2pcm::io::{DsdInfo, DsdRead, DsdWrite, PcmInfo, PcmRead, MAX_CHUNK};
pub use dsd2pcm::Input;

use crate::{Error, Result};
use std::path::Path;

/// Opens a DSF, DFF, WAV or FLAC file, recognised by its first four bytes (FLAC also
/// after a leading ID3v2 tag). A file that ends before the audio its header declares is
/// refused; [`crate::salvage`] converts what is there.
pub fn open_input(path: &Path) -> Result<Input> {
    let input = dsd2pcm::open_input(path)?;
    // dsd2pcm refuses a short DSF, DFF and FLAC itself, but takes a short WAV as a shorter one
    if let Input::Pcm(r) = &input {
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
    }
    Ok(input)
}

/// The error for a kind of [`Input`] this version does not know (the enum can grow).
pub(crate) fn unknown_input() -> Error {
    Error::Unsupported("this kind of input".into())
}
