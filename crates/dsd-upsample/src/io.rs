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
pub use dsd2pcm::{open_input, Input};

/// The error for a kind of [`Input`] this version does not know (the enum can grow).
pub(crate) fn unknown_input() -> crate::Error {
    crate::Error::Unsupported("this kind of input".into())
}
