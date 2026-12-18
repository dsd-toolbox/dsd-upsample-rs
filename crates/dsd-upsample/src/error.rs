// SPDX-License-Identifier: MIT OR Apache-2.0
//! This crate's error type.
//!
//! [`Error`] is the crate's own: a program that implements [`crate::io::DsdRead`],
//! [`crate::io::DsdWrite`] or [`crate::io::PcmRead`] builds its variants directly. Errors of the
//! `dsd2pcm` readers and writers are mapped into it, keeping their messages.

use std::fmt;

/// Errors returned by conversions, readers and writers. No operation panics on bad input.
///
/// New variants may be added in minor versions: match with a wildcard arm.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// Underlying I/O failure.
    Io(std::io::Error),
    /// The input is not a valid file of the expected container format.
    Format(String),
    /// The input is valid but uses a feature this version does not support
    /// (for example DST-compressed DFF or an unsupported rate).
    Unsupported(String),
    /// A caller-supplied option is out of range.
    InvalidArgument(String),
    /// The caller's progress hook asked to stop the conversion.
    Cancelled,
}

/// Result alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "I/O error: {e}"),
            Error::Format(m) => write!(f, "invalid file: {m}"),
            Error::Unsupported(m) => write!(f, "unsupported: {m}"),
            Error::InvalidArgument(m) => write!(f, "invalid argument: {m}"),
            Error::Cancelled => write!(f, "conversion cancelled"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            Error::Format("file is truncated".into())
        } else {
            Error::Io(e)
        }
    }
}

impl From<dsd2pcm::Error> for Error {
    fn from(e: dsd2pcm::Error) -> Self {
        match e {
            dsd2pcm::Error::Io(e) => Error::Io(e),
            dsd2pcm::Error::Format(d) => Error::Format(d.message().to_owned()),
            dsd2pcm::Error::Unsupported(d) => Error::Unsupported(d.message().to_owned()),
            dsd2pcm::Error::InvalidArgument(d) => Error::InvalidArgument(d.message().to_owned()),
            dsd2pcm::Error::Cancelled => Error::Cancelled,
            // `dsd2pcm::Error` may grow variants: keep their text.
            other => Error::Format(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_match_dsd2pcm_wording() {
        assert_eq!(Error::Format("bad".into()).to_string(), "invalid file: bad");
        assert_eq!(Error::Cancelled.to_string(), "conversion cancelled");
        let e: Error = std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into();
        assert!(matches!(e, Error::Format(m) if m == "file is truncated"));
    }

    #[test]
    fn maps_dsd2pcm_errors() {
        let e = dsd2pcm::open_input(std::path::Path::new("/nonexistent/x.dsf")).unwrap_err();
        assert!(matches!(Error::from(e), Error::Io(_)));
        let d = tempfile_less_bad_input();
        assert!(matches!(d, Error::Format(m) if m.contains("not a DSF")));
    }

    fn tempfile_less_bad_input() -> Error {
        let p = std::env::temp_dir().join(format!("dsdup-err-{}.bin", std::process::id()));
        std::fs::write(&p, b"xxxxxxxx").unwrap();
        let e = dsd2pcm::open_input(&p).unwrap_err();
        let _ = std::fs::remove_file(&p);
        e.into()
    }
}
