// SPDX-License-Identifier: MIT OR Apache-2.0
//! The real-time profile of `Stream`: caller-owned output, channel identity, reset.

use dsd_upsample::{InputFormat, Options, Output, Stream};

fn signal(ch: usize, n: usize) -> Vec<Vec<f64>> {
    (0..ch)
        .map(|c| {
            (0..n)
                .map(|i| 0.4 * (i as f64 * (0.05 + 0.03 * c as f64)).sin())
                .collect()
        })
        .collect()
}

fn run(s: &mut Stream, x: &[Vec<f64>], step: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new(); x.len()];
    let n = x[0].len();
    let mut at = 0;
    while at < n {
        let end = (at + step).min(n);
        let chans: Vec<&[f64]> = x.iter().map(|c| &c[at..end]).collect();
        s.push_pcm(&chans, &mut |b| {
            for (a, o) in all.iter_mut().zip(b) {
                a.extend_from_slice(o);
            }
            Ok(())
        })
        .unwrap();
        at = end;
    }
    s.finish(&mut |b| {
        for (a, o) in all.iter_mut().zip(b) {
            a.extend_from_slice(o);
        }
        Ok(())
    })
    .unwrap();
    all
}

fn opts(dither: bool) -> Options {
    let mut o = Options::new(Output::Dsd { mult: 128 });
    o.dither = dither;
    o
}

const FMT: InputFormat = InputFormat::Pcm { rate: 44_100 };

#[test]
fn push_into_gives_the_bytes_of_push() {
    let x = signal(2, 20_000);
    let o = opts(true);
    let want = run(&mut Stream::new(FMT, 2, &o).unwrap(), &x, 441);
    let mut s = Stream::new(FMT, 2, &o).unwrap();
    let mut got = vec![Vec::new(); 2];
    for at in (0..20_000).step_by(441) {
        let end = (at + 441).min(20_000);
        s.push_pcm_into(&[&x[0][at..end], &x[1][at..end]], &mut got)
            .unwrap();
    }
    s.finish(&mut |b| {
        for (a, o) in got.iter_mut().zip(b) {
            a.extend_from_slice(o);
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(got, want);
    assert!(s
        .push_pcm_into(&[&x[0][..1], &x[1][..1]], &mut got)
        .is_err());
}

#[test]
fn push_into_needs_one_buffer_per_channel() {
    let x = signal(2, 100);
    let mut s = Stream::new(FMT, 2, &opts(false)).unwrap();
    let mut one = vec![Vec::new(); 1];
    assert!(s.push_pcm_into(&[&x[0], &x[1]], &mut one).is_err());
}

#[test]
fn mono_streams_match_one_stereo_stream_with_dither() {
    let x = signal(2, 30_000);
    for dither in [false, true] {
        let o = opts(dither);
        let want = run(&mut Stream::new(FMT, 2, &o).unwrap(), &x, 4410);
        for c in 0..2u16 {
            let mut s = Stream::new_channel(FMT, c, 2, &o).unwrap();
            assert_eq!(s.channels(), 1);
            let got = run(&mut s, &x[usize::from(c)..=usize::from(c)], 977);
            assert_eq!(got[0], want[usize::from(c)], "channel {c} dither {dither}");
        }
    }
    // without the index the second channel differs under dither (what the index fixes)
    let o = opts(true);
    let want = run(&mut Stream::new(FMT, 2, &o).unwrap(), &x, 4410);
    let alone = run(&mut Stream::new(FMT, 1, &o).unwrap(), &x[1..], 4410);
    assert_ne!(alone[0], want[1]);
}

#[test]
fn new_channel_refuses_a_channel_outside_the_signal() {
    assert!(Stream::new_channel(FMT, 2, 2, &opts(false)).is_err());
    assert!(Stream::new_channel(FMT, 0, 0, &opts(false)).is_err());
}

#[test]
fn reset_starts_over_like_a_new_stream() {
    let x = signal(2, 20_000);
    let y = signal(2, 9_000);
    for dither in [false, true] {
        let o = opts(dither);
        let want = run(&mut Stream::new(FMT, 2, &o).unwrap(), &y, 1000);
        let mut s = Stream::new(FMT, 2, &o).unwrap();
        // a seek in the middle of x, then y from the start
        let half: Vec<&[f64]> = x.iter().map(|c| &c[..7_000]).collect();
        s.push_pcm(&half, &mut |_| Ok(())).unwrap();
        s.reset().unwrap();
        assert_eq!(run(&mut s, &y, 1000), want);
        // a finished stream is reopened
        s.reset().unwrap();
        assert_eq!(run(&mut s, &y, 1000), want);
    }
}

#[test]
fn reset_keeps_the_channel_identity() {
    let x = signal(2, 12_000);
    let o = opts(true);
    let want = run(&mut Stream::new(FMT, 2, &o).unwrap(), &x, 2000);
    let mut s = Stream::new_channel(FMT, 1, 2, &o).unwrap();
    s.push_pcm(&[&x[1][..3000]], &mut |_| Ok(())).unwrap();
    s.reset().unwrap();
    assert_eq!(run(&mut s, &x[1..], 2000)[0], want[1]);
}

#[test]
fn push_times_are_reported() {
    let x = signal(1, 4410);
    let mut s = Stream::new(FMT, 1, &opts(false)).unwrap();
    assert_eq!(s.worst_push_time(), std::time::Duration::ZERO);
    s.push_pcm(&[&x[0]], &mut |_| Ok(())).unwrap();
    assert!(s.worst_push_time() > std::time::Duration::ZERO);
    s.reset_push_stats();
    assert_eq!(s.worst_push_time(), std::time::Duration::ZERO);
}
