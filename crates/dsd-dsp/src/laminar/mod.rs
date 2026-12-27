// SPDX-License-Identifier: MIT OR Apache-2.0
//! Ablation study (branch `agent/ablation-laminar`, not for merge as it stands): the parts of
//! laminar-hull-sdm (Yohaku Craft, Apache-2.0 OR MIT, tag v0.1.0) that can be switched on one at
//! a time inside this engine. The files in this directory are ported from that crate (see
//! NOTICE); `ablation.rs` is ours. Experimental: the result is in `docs/ablation-laminar.md`.
#![allow(
    dead_code,
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    missing_docs,
    unused_imports
)]

mod ablation;
mod design;
mod dither;
mod envelope;
mod feedback;
mod follow;
mod guard;
mod hull;
mod modulator;
mod shaper;

pub use ablation::Laminar;
pub(crate) use feedback::Feedback;
pub(crate) use follow::Pace;
pub(crate) use hull::Hull;
pub(crate) use shaper::Shaper;

/// Why a part could not be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Feedback,
    Shaper,
    Hull,
    Settings,
}
