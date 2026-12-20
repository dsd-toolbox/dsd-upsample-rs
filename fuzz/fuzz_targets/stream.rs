// SPDX-License-Identifier: MIT OR Apache-2.0
// Stream with arbitrary settings, channel counts and push sizes: never panics. When the first
// byte is odd the target instead checks the promise of `Stream`: the same input gives the same
// bytes however it is split into pushes.
#![no_main]
use libfuzzer_sys::fuzz_target;
mod common;
use common::Bytes;
use dsd_upsample::{InputFormat, Stream};

/// Converts `raw` (DSD: bytes per channel; PCM: 16-bit values per channel) with pushes of
/// `sizes` (cycled), and returns the output of every channel, or `None` when anything is
/// refused.
fn run(fmt: InputFormat, ch: u16, o: &dsd_upsample::Options, raw: &[u8], sizes: &[usize]) -> Option<Vec<Vec<u8>>> {
    let mut s = Stream::new(fmt, ch, o).ok()?;
    let mut acc: Vec<Vec<u8>> = vec![Vec::new(); usize::from(ch)];
    let mut emit = |out: &[Vec<u8>]| {
        for (a, x) in acc.iter_mut().zip(out) {
            a.extend_from_slice(x);
        }
        Ok(())
    };
    // Each channel gets its own signal, made from the same bytes.
    let dsd: Vec<Vec<u8>> = (0..ch)
        .map(|c| raw.iter().map(|x| x ^ (c as u8).wrapping_mul(0x5A)).collect())
        .collect();
    let pcm: Vec<Vec<f64>> = dsd
        .iter()
        .map(|d| {
            d.chunks_exact(2)
                .map(|p| (f64::from(u16::from(p[0]) | u16::from(p[1]) << 8) - 32768.0) / 16384.0)
                .collect()
        })
        .collect();
    let total = if matches!(fmt, InputFormat::Dsd { .. }) { raw.len() } else { raw.len() / 2 };
    let (mut pos, mut i) = (0, 0);
    while pos < total {
        let n = sizes[i % sizes.len()].min(total - pos);
        match fmt {
            InputFormat::Dsd { .. } => {
                let c: Vec<&[u8]> = dsd.iter().map(|d| &d[pos..pos + n]).collect();
                s.push_dsd(&c, &mut emit).ok()?;
            }
            InputFormat::Pcm { .. } => {
                let c: Vec<&[f64]> = pcm.iter().map(|d| &d[pos..pos + n]).collect();
                s.push_pcm(&c, &mut emit).ok()?;
            }
        }
        pos += n;
        i += 1;
    }
    s.finish(&mut emit).ok()?;
    Some(acc)
}

/// The same input in fuzzed pushes and in one push: the same bytes.
fn split_invariance(b: &mut Bytes<'_>) {
    let o = common::options(b);
    let fmt = common::format(b);
    let ch = u16::from(b.u8() % 3) + 1;
    let sizes: Vec<usize> = (0..=b.u8() % 8).map(|_| usize::from(b.u16() % 1024) + 1).collect();
    let raw = b.take(4096).to_vec();
    if raw.is_empty() {
        return;
    }
    let total = raw.len();
    let (Some(split), Some(whole)) = (run(fmt, ch, &o, &raw, &sizes), run(fmt, ch, &o, &raw, &[total]))
    else {
        return;
    };
    assert!(split == whole, "the output depends on how the input is split");
}

fuzz_target!(|data: &[u8]| {
    let mut b = Bytes(data);
    if b.u8() % 2 == 1 {
        split_invariance(&mut b);
        return;
    }
    let o = common::options(&mut b);
    let fmt = common::format(&mut b);
    let ch = u16::from(b.u8() % 8);
    let Ok(mut s) = Stream::new(fmt, ch, &o) else { return };
    let mut emit = |out: &[Vec<u8>]| {
        assert!(out.windows(2).all(|w| w[0].len() == w[1].len()));
        Ok(())
    };
    let mut pushes = 0;
    while !b.0.is_empty() && pushes < 64 {
        pushes += 1;
        let n = usize::from(b.u16() % 2048);
        // Sometimes the wrong channel count or unequal lengths.
        let nch = if b.u8() % 16 == 0 { usize::from(ch) + 1 } else { usize::from(ch) };
        let skew = usize::from(b.u8() % 32 == 0);
        let raw = b.take(n).to_vec();
        match fmt {
            InputFormat::Dsd { .. } => {
                let chans: Vec<Vec<u8>> =
                    (0..nch).map(|c| raw[..raw.len().saturating_sub(skew * c)].to_vec()).collect();
                let refs: Vec<&[u8]> = chans.iter().map(|c| &c[..]).collect();
                let _ = s.push_dsd(&refs, &mut emit);
            }
            InputFormat::Pcm { .. } => {
                let x: Vec<f64> = raw
                    .chunks(2)
                    .map(|p| match p {
                        [0xFF, 0xFF] => f64::NAN,
                        [0xFF, 0xFE] => f64::INFINITY,
                        [a, c] => (f64::from(u16::from(*a) | u16::from(*c) << 8) - 32768.0) / 16384.0,
                        _ => 0.0,
                    })
                    .collect();
                let chans: Vec<&[f64]> =
                    (0..nch).map(|c| &x[..x.len().saturating_sub(skew * c)]).collect();
                let _ = s.push_pcm(&chans, &mut emit);
            }
        }
    }
    // End with finish() or finish_exact() and a fuzzed count, sometimes above what was
    // pushed (a host may derive it from upstream offsets).
    let _ = s.delay();
    if b.u8() % 2 == 0 {
        let _ = s.finish(&mut emit);
    } else {
        let n = u64::from(b.u16()) * [1, 8, 1000, 1 << 40][usize::from(b.u8() % 4)];
        let _ = s.finish_exact(n, &mut emit);
    }
    let _ = s.finish(&mut emit);
    let _ = s.finish_exact(0, &mut emit);
});
