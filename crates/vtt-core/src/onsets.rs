//! Note onsets in the video's audio (`onsets.json`), to time each note of the tab on the
//! music (see [`crate::timing::refine`]).
//!
//! The audio is decoded by ffmpeg to mono PCM; the onset strength is the spectral flux
//! (increase of the log-magnitude spectrum from one short frame to the next, summed
//! over the frequencies), and onsets are its local peaks above a running mean. Only the
//! onsets are kept (a few KB): the audio track itself is not stored.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::{Command, Stdio};

/// Sample rate the audio is decoded at (plenty for guitar attacks).
pub const RATE: u32 = 11025;
/// Analysis frame and hop, in samples (46 ms and 11.6 ms at [`RATE`]).
const FRAME: usize = 512;
const HOP: usize = 128;
/// A peak is the largest value within this many hops on each side (~35 ms).
const PEAK_RADIUS: usize = 3;
/// The running mean the peaks must rise above spans this many hops before / after.
const MEAN_BEFORE: usize = 13;
const MEAN_AFTER: usize = 4;
/// ... by this much (the envelope is normalized to its 98th percentile).
const DELTA: f32 = 0.1;

/// `onsets.json`: `[time (s), strength (0..1)]` of each onset, in time order.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Onsets {
    pub onsets: Vec<[f64; 2]>,
}

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("could not run ffmpeg: {0}")]
    Spawn(std::io::Error),
    #[error("ffmpeg: {0}")]
    Decode(String),
    #[error("no audio")]
    Empty,
}

/// The audio track of a media file as mono samples at [`RATE`].
pub fn decode(path: &Path) -> Result<Vec<f32>, AudioError> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
        .args([
            "-vn",
            "-ac",
            "1",
            "-ar",
            &RATE.to_string(),
            "-f",
            "f32le",
            "-",
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(AudioError::Spawn)?;
    if !out.status.success() {
        return Err(AudioError::Decode(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    let samples: Vec<f32> = out
        .stdout
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    if samples.is_empty() {
        return Err(AudioError::Empty);
    }
    Ok(samples)
}

/// Onsets of a media file's audio track.
pub fn from_file(path: &Path) -> Result<Onsets, AudioError> {
    Ok(detect(&decode(path)?, RATE))
}

/// `onsets.json` of a song directory, if any.
pub fn load(work: &Path) -> Option<Onsets> {
    serde_json::from_str(&std::fs::read_to_string(work.join("onsets.json")).ok()?).ok()
}

pub fn save(work: &Path, onsets: &Onsets) -> std::io::Result<()> {
    std::fs::write(
        work.join("onsets.json"),
        serde_json::to_string(onsets).expect("json"),
    )
}

/// Onsets of mono `samples` at `rate` Hz.
pub fn detect(samples: &[f32], rate: u32) -> Onsets {
    let env = flux(samples);
    let hop = HOP as f64 / rate as f64;
    // the flux of frame k measures the change between frames k-1 and k: it peaks when
    // the attack is a little past the middle of frame k (measured on synthetic plucks)
    let lag = (FRAME / 2 + HOP * 3 / 4) as f64 / rate as f64;
    Onsets {
        onsets: peaks(&env)
            .into_iter()
            .map(|(k, s)| [round3(k as f64 * hop + lag), round2(s as f64)])
            .collect(),
    }
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Spectral flux per hop, normalized to its 98th percentile (0 for the first frame).
fn flux(samples: &[f32]) -> Vec<f32> {
    if samples.len() < FRAME {
        return vec![];
    }
    let window: Vec<f32> = (0..FRAME)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FRAME as f32).cos())
        .collect();
    let bins = FRAME / 2;
    let mut prev = vec![0f32; bins];
    let mut re = vec![0f32; FRAME];
    let mut im = vec![0f32; FRAME];
    let frames = (samples.len() - FRAME) / HOP + 1;
    let mut env = Vec::with_capacity(frames);
    for k in 0..frames {
        let s = &samples[k * HOP..k * HOP + FRAME];
        for i in 0..FRAME {
            re[i] = s[i] * window[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im);
        let mut sum = 0f32;
        for b in 1..bins {
            let mag = (re[b] * re[b] + im[b] * im[b]).sqrt();
            let v = (1.0 + 100.0 * mag).ln();
            if k > 0 {
                sum += (v - prev[b]).max(0.0);
            }
            prev[b] = v;
        }
        env.push(sum);
    }
    let mut sorted = env.clone();
    sorted.sort_by(f32::total_cmp);
    let top = sorted[(sorted.len() as f32 * 0.98) as usize % sorted.len()];
    if top > 0.0 {
        for v in &mut env {
            *v = (*v / top).min(1.5);
        }
    }
    env
}

/// (hop index, strength) of the local maxima of `env` above its running mean.
fn peaks(env: &[f32]) -> Vec<(usize, f32)> {
    let n = env.len();
    // prefix sums for the running mean
    let mut acc = vec![0f64; n + 1];
    for (i, v) in env.iter().enumerate() {
        acc[i + 1] = acc[i] + *v as f64;
    }
    let mut out = vec![];
    for k in 0..n {
        let v = env[k];
        let (a, b) = (k.saturating_sub(PEAK_RADIUS), (k + PEAK_RADIUS + 1).min(n));
        // strictly above what's before, at least what's after: one peak per plateau
        if env[a..k].iter().any(|&u| u >= v) || env[k + 1..b].iter().any(|&u| u > v) {
            continue;
        }
        let (a, b) = (k.saturating_sub(MEAN_BEFORE), (k + MEAN_AFTER + 1).min(n));
        let mean = ((acc[b] - acc[a]) / (b - a) as f64) as f32;
        if v >= mean + DELTA {
            out.push((k, (v - mean).clamp(0.0, 1.0)));
        }
    }
    out
}

/// In-place radix-2 FFT (length a power of two).
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -std::f32::consts::TAU / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1f32, 0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                (cr, ci) = (cr * wr - ci * wi, cr * wi + ci * wr);
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plucked-string-like notes (decaying harmonics) at `times`, over a little noise.
    fn plucks(times: &[f64], freqs: &[f32], seconds: f64) -> Vec<f32> {
        let n = (seconds * RATE as f64) as usize;
        let mut seed = 12345u32;
        let mut out: Vec<f32> = (0..n)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                ((seed >> 8) as f32 / (1 << 24) as f32 - 0.5) * 0.01
            })
            .collect();
        for (i, &t) in times.iter().enumerate() {
            let f = freqs[i % freqs.len()];
            let s0 = (t * RATE as f64) as usize;
            for (k, v) in out.iter_mut().enumerate().skip(s0) {
                let dt = (k - s0) as f32 / RATE as f32;
                let env = (-dt * 6.0).exp();
                let mut x = 0.0;
                for h in 1..5 {
                    x += (std::f32::consts::TAU * f * h as f32 * dt).sin() / h as f32;
                }
                *v += 0.3 * env * x;
            }
        }
        out
    }

    #[test]
    fn fft_of_a_sine() {
        let n = 64;
        let mut re: Vec<f32> = (0..n)
            .map(|i| (std::f32::consts::TAU * 5.0 * i as f32 / n as f32).cos())
            .collect();
        let mut im = vec![0f32; n];
        fft(&mut re, &mut im);
        let mag: Vec<f32> = (0..n).map(|i| re[i].hypot(im[i])).collect();
        assert!((mag[5] - 32.0).abs() < 1e-3 && (mag[59] - 32.0).abs() < 1e-3);
        assert!(
            mag.iter()
                .enumerate()
                .all(|(i, &m)| i == 5 || i == 59 || m < 1e-3)
        );
    }

    #[test]
    fn finds_the_plucks() {
        let times = [0.5, 0.8, 1.1, 1.25, 1.4, 2.0, 2.6, 2.75, 3.3];
        let audio = plucks(&times, &[196.0, 247.0, 330.0, 147.0], 4.0);
        let found = detect(&audio, RATE).onsets;
        assert_eq!(found.len(), times.len(), "{found:?}");
        for (f, t) in found.iter().zip(times) {
            assert!((f[0] - t).abs() < 0.025, "{found:?}");
            assert!(f[1] > 0.0 && f[1] <= 1.0);
        }
    }

    #[test]
    fn silence_has_no_onsets() {
        assert!(
            detect(&vec![0.0; RATE as usize * 2], RATE)
                .onsets
                .is_empty()
        );
        assert!(detect(&[0.0; 100], RATE).onsets.is_empty());
    }
}
