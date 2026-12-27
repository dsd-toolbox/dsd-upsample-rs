// SPDX-License-Identifier: MIT OR Apache-2.0
//! Test signals of the modulator acceptance gate (`tools/gate/modulator-gate.sh`): a mono
//! 32-bit float WAV file, deterministic (fixed seed, no platform maths beyond `sin`).
//!
//! ```sh
//! cargo run --release -p dsd-upsample --example gate_signals -- KIND FS SECONDS OUT.wav
//! ```
//!
//! Peak level is 2.0, 6 dB over full scale (the hot signals), except where said:
//!
//! | KIND | Signal |
//! |---|---|
//! | `sq1k`, `sqfs4`, `sqfs2` | square wave at 1 kHz, FS/4, FS/2 |
//! | `randsign` | random sign every sample |
//! | `white` | white noise, uniform within the peak |
//! | `clipsine` | 1 kHz sine of peak 4 clipped at 2 |
//! | `sine20k` | 20 kHz sine |
//! | `twotone` | 19 kHz + 20 kHz, 1.0 each |
//! | `impulse` | silence with one sample of 2.0 at 1 s |
//! | `dcramp` | slow ramp from -0.02 to +0.02 over the whole length (limit-cycle probe) |
//! | `dczero` | digital silence |

use std::f64::consts::PI;
use std::io::Write;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Uniform in [-1, 1).
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

fn sample(kind: &str, i: u64, n: u64, fs: f64, rng: &mut Rng) -> Result<f64, String> {
    const A: f64 = 2.0;
    let t = i as f64 / fs;
    let sq = |f: f64| if (t * f).fract() < 0.5 { A } else { -A };
    Ok(match kind {
        "sq1k" => sq(1000.0),
        "sqfs4" => {
            if (i / 2) % 2 == 0 {
                A
            } else {
                -A
            }
        }
        "sqfs2" => {
            if i % 2 == 0 {
                A
            } else {
                -A
            }
        }
        "randsign" => {
            if rng.next() >> 63 == 0 {
                A
            } else {
                -A
            }
        }
        "white" => A * rng.unit(),
        "clipsine" => (4.0 * (2.0 * PI * 1000.0 * t).sin()).clamp(-A, A),
        "sine20k" => A * (2.0 * PI * 20000.0 * t).sin(),
        "twotone" => (2.0 * PI * 19000.0 * t).sin() + (2.0 * PI * 20000.0 * t).sin(),
        "impulse" => {
            if i == fs as u64 {
                A
            } else {
                0.0
            }
        }
        "dcramp" => -0.02 + 0.04 * (i as f64 / n as f64),
        "dczero" => 0.0,
        _ => return Err(format!("unknown kind {kind}")),
    })
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 5 {
        return Err("usage: gate_signals KIND FS SECONDS OUT.wav".into());
    }
    let fs: u32 = a[2].parse().map_err(|e| format!("FS: {e}"))?;
    let secs: f64 = a[3].parse().map_err(|e| format!("SECONDS: {e}"))?;
    let n = (secs * f64::from(fs)).round() as u64;
    let bytes = n * 4;
    let mut w = std::io::BufWriter::new(std::fs::File::create(&a[4]).map_err(|e| e.to_string())?);
    let mut h = Vec::with_capacity(44);
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&((36 + bytes) as u32).to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    h.extend_from_slice(&1u16.to_le_bytes()); // mono
    h.extend_from_slice(&fs.to_le_bytes());
    h.extend_from_slice(&(fs * 4).to_le_bytes());
    h.extend_from_slice(&4u16.to_le_bytes());
    h.extend_from_slice(&32u16.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend_from_slice(&(bytes as u32).to_le_bytes());
    w.write_all(&h).map_err(|e| e.to_string())?;
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for i in 0..n {
        let v = sample(&a[1], i, n, f64::from(fs), &mut rng)? as f32;
        w.write_all(&v.to_le_bytes()).map_err(|e| e.to_string())?;
    }
    w.flush().map_err(|e| e.to_string())
}
