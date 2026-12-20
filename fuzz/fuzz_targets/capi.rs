// SPDX-License-Identifier: MIT OR Apache-2.0
// The C interface (the only unsafe code), driven through its `extern "C"` functions with
// fuzzed sizes, counts and settings and with valid buffers of exactly those sizes, under the
// sanitizers: never crashes, never writes outside a buffer, never reads outside one.
//
// The crate is built as a cdylib and a staticlib only, so the target includes its source
// as a module (the functions keep their C signatures and are called as a C host would).
#![no_main]
#![allow(clippy::missing_safety_doc)]
use libfuzzer_sys::fuzz_target;
mod common;
use common::Bytes;
use std::ffi::{c_char, c_void};

#[allow(dead_code)]
#[path = "../../crates/dsd-upsample-capi/src/lib.rs"]
mod capi;
use capi::*;

/// The output callback: reads every byte it is given (so the sanitizer checks the
/// pointers) and stops the stream when `*user` is 1.
unsafe extern "C" fn sink(user: *mut c_void, chans: *const *const u8, n: u32, len: usize) -> i32 {
    let mut sum = 0u8;
    for c in 0..n as usize {
        // SAFETY: the library passes `n` pointers, each readable for `len` bytes.
        let p = unsafe { *chans.add(c) };
        if len > 0 {
            // SAFETY: as above.
            sum ^= unsafe { std::slice::from_raw_parts(p, len) }.iter().fold(0, |a, x| a ^ x);
        }
    }
    std::hint::black_box(sum);
    // SAFETY: `user` is the address of a `u8` that outlives the stream.
    i32::from(unsafe { *user.cast::<u8>() } == 1)
}

fn registry(b: &mut Bytes<'_>) {
    let kind = u32::from(b.u8() % 3);
    let index = u32::from(b.u8() % 16);
    let cap = usize::from(b.u8()) * 2;
    let _ = dsdup_registry_count(kind);
    let mut buf = vec![0xAAu8; cap];
    let p = if b.u8() % 16 == 0 { std::ptr::null_mut() } else { buf.as_mut_ptr().cast::<c_char>() };
    // SAFETY: `p` is NULL or writable for `cap` bytes.
    let rc = unsafe { dsdup_registry_entry(kind, index, p, cap) };
    if rc == DSDUP_OK {
        assert!(buf.contains(&0), "the entry is not NUL-terminated within cap");
    }
    let _ = dsdup_last_error();
}

const OUTPUTS: [u32; 10] = [64, 128, 256, 512, 1024, 1, 2, 3, 0, 7];

/// A settings struct in a buffer of the caller's size, set up by the library and then
/// changed by the fuzzer.
fn settings(b: &mut Bytes<'_>) -> Vec<u8> {
    let full = std::mem::size_of::<DsdupSettings>();
    let n = if b.u8() % 4 == 0 { usize::from(b.u8()) % (full + 8) } else { full + usize::from(b.u8() % 16) };
    let mut buf = vec![0u8; n];
    let out = OUTPUTS[usize::from(b.u8()) % OUTPUTS.len()];
    // SAFETY: `buf` is writable for `n` bytes.
    let rc = unsafe { dsdup_settings_init_sized(buf.as_mut_ptr().cast(), n, out) };
    if rc != DSDUP_OK {
        return buf;
    }
    for i in 4..n {
        if b.u8() % 5 == 0 {
            buf[i] = b.u8();
        }
    }
    // struct_size: the real size (usually) or any size the buffer can hold.
    let sz = if b.u8() % 4 == 0 { usize::from(b.u16()) % (n + 1) } else { n };
    if n >= 4 {
        buf[..4].copy_from_slice(&(sz as u32).to_ne_bytes());
    }
    buf
}

fn room(b: &mut Bytes<'_>) -> *mut DsdupRoom {
    let rate = [44_100, 88_200, 176_400, 352_800, 48_000, 0][usize::from(b.u8() % 6)];
    let channels = u32::from(b.u8() % 9);
    let frames = usize::from(b.u8() % 48);
    let taps: Vec<f64> = (0..channels as usize * frames)
        .map(|_| match b.u8() {
            0xFF => f64::NAN,
            v => (f64::from(v) - 128.0) / 64.0,
        })
        .collect();
    let mut r: *mut DsdupRoom = std::ptr::null_mut();
    let p = if b.u8() % 32 == 0 { std::ptr::null() } else { taps.as_ptr() };
    // SAFETY: `p` is NULL or readable for `channels * frames` doubles; `r` is writable.
    let rc = unsafe { dsdup_room_from_taps(rate, channels, frames, p, &mut r) };
    if rc == DSDUP_OK {
        let mut g = 0.0f64;
        // SAFETY: `r` is a live handle; `g` is writable.
        let _ = unsafe { dsdup_room_peak_gain_db(r, &mut g) };
    } else {
        assert!(r.is_null());
    }
    r
}

fn stream(b: &mut Bytes<'_>) {
    let s = settings(b);
    let r = if b.u8() % 2 == 0 { room(b) } else { std::ptr::null_mut() };
    let kind = u32::from(b.u8() % 3);
    let rate = [2_822_400, 5_644_800, 11_289_600, 44_100, 48_000, 96_000, 0][usize::from(b.u8() % 7)];
    let channels = u32::from(b.u8() % 8);
    let mut stop = u8::from(b.u8() % 8 == 0);
    let mut h: *mut DsdupStream = std::ptr::null_mut();
    // a buffer too short to hold `struct_size` is not a valid settings pointer: NULL instead
    let sp = if b.u8() % 32 == 0 || s.len() < 4 { std::ptr::null() } else { s.as_ptr().cast::<DsdupSettings>() };
    // SAFETY: `sp` is NULL or points to `struct_size` readable bytes (the buffer is at
    // least that long); `r` is NULL or live; `stop` outlives the stream; `h` is writable.
    let rc = unsafe {
        dsdup_stream_new_room(sp, r, kind, rate, channels, Some(sink), (&mut stop as *mut u8).cast(), &mut h)
    };
    // SAFETY: NULL or from the calls above, not freed before (the stream keeps its own reference).
    unsafe { dsdup_room_free(r) };
    if rc != DSDUP_OK {
        assert!(h.is_null());
        // SAFETY: NULL is ignored.
        unsafe { dsdup_stream_free(h) };
        return;
    }
    let mut d = 0u64;
    // SAFETY: `h` is live; `d` is writable.
    let _ = unsafe { dsdup_stream_delay(h, &mut d) };
    for _ in 0..usize::from(b.u8() % 6) {
        let n = usize::from(b.u16() % 600);
        let nul = b.u8() % 32 == 0;
        if kind == DSDUP_IN_DSD {
            let bufs: Vec<Vec<u8>> = (0..channels).map(|c| vec![(c as u8) ^ b.u8(); n]).collect();
            let mut ptrs: Vec<*const u8> = bufs.iter().map(|v| v.as_ptr()).collect();
            if nul && !ptrs.is_empty() {
                ptrs[0] = std::ptr::null();
            }
            // SAFETY: `channels` pointers, each readable for `n` bytes (or NULL).
            let _ = unsafe { dsdup_stream_push_dsd(h, ptrs.as_ptr(), n) };
        } else {
            let bufs: Vec<Vec<f64>> =
                (0..channels).map(|_| vec![(f64::from(b.u8()) - 128.0) / 64.0; n]).collect();
            let mut ptrs: Vec<*const f64> = bufs.iter().map(|v| v.as_ptr()).collect();
            if nul && !ptrs.is_empty() {
                ptrs[0] = std::ptr::null();
            }
            // SAFETY: `channels` pointers, each readable for `n` frames (or NULL).
            let _ = unsafe { dsdup_stream_push_pcm(h, ptrs.as_ptr(), n) };
        }
    }
    let mut out = 0u64;
    // SAFETY: `h` is live; `out` is writable.
    unsafe {
        let _ = if b.u8() % 2 == 0 {
            dsdup_stream_finish(h, &mut out)
        } else {
            dsdup_stream_finish_exact(h, u64::from(b.u16()), &mut out)
        };
        dsdup_stream_free(h);
    }
}

fuzz_target!(|data: &[u8]| {
    let mut b = Bytes(data);
    match b.u8() % 4 {
        0 => registry(&mut b),
        1 => {
            // The settings reader alone, on a buffer of the size its own header claims.
            let s = settings(&mut b);
            // a buffer too short to hold `struct_size` is passed as NULL, never dangling
            let sp = if s.len() < 4 { std::ptr::null() } else { s.as_ptr().cast::<DsdupSettings>() };
            let mut h: *mut DsdupStream = std::ptr::null_mut();
            let mut stop = 0u8;
            // SAFETY: as in `stream`.
            let rc = unsafe {
                dsdup_stream_new(sp, 0, 2_822_400, 2, Some(sink), (&mut stop as *mut u8).cast(), &mut h)
            };
            if rc == DSDUP_OK {
                // SAFETY: live, freed once.
                unsafe { dsdup_stream_free(h) };
            }
        }
        _ => stream(&mut b),
    }
});
