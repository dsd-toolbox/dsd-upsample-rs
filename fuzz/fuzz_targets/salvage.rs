// SPDX-License-Identifier: MIT OR Apache-2.0
// Salvage mode on arbitrary file bytes: never panics, and the input it returns delivers
// exactly the length it declares (so the conversion that follows is bounded by the bytes
// given, never by a declared length).
#![no_main]
use dsd_upsample::Input;
use dsd_upsample::salvage::salvage_with;
use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    let bytes = data.to_vec();
    let Ok((inp, gaps)) = salvage_with(&mut || Ok(Cursor::new(bytes.clone()))) else {
        return;
    };
    for g in &gaps {
        assert!(g.length > 0);
    }
    match inp {
        Input::Dsd(mut r) => {
            let info = r.info();
            let mut bufs = vec![Vec::new(); usize::from(info.channels)];
            let mut got = 0u64;
            while let Ok(n) = r.read_bytes(32_768, &mut bufs) {
                if n == 0 {
                    break;
                }
                got += n as u64;
                bufs.iter_mut().for_each(Vec::clear);
            }
            assert_eq!(got, info.samples.div_ceil(8));
        }
        Input::Pcm(mut r) => {
            let info = r.info();
            let mut bufs = vec![Vec::new(); usize::from(info.channels)];
            let mut got = 0u64;
            while let Ok(n) = r.read_frames(4096, &mut bufs) {
                if n == 0 {
                    break;
                }
                got += n as u64;
                bufs.iter_mut().for_each(Vec::clear);
            }
            assert_eq!(got, info.frames);
        }
        _ => unreachable!(),
    }
});
