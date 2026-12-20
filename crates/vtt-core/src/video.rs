//! Video decoding through `ffmpeg`/`ffprobe` subprocesses.
//!
//! ffmpeg decodes, picks frames (`select` filter) and crops; raw BGR frames stream over
//! a pipe. No libav linking, and no random seeks: frames are selected by index while
//! decoding sequentially. ffmpeg's default YUV -> BGR conversion is bit-identical to
//! OpenCV's `VideoCapture` (both use swscale with the same defaults).

use crate::image::Bgr;
use std::io::{BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, thiserror::Error)]
pub enum VideoError {
    #[error("could not run {0} (is ffmpeg installed and on the PATH?): {1}")]
    Spawn(&'static str, std::io::Error),
    #[error("ffprobe: {0}")]
    Probe(String),
    #[error("ffmpeg: {0}")]
    Decode(String),
}

/// Stream properties, like OpenCV's `CAP_PROP_*`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoInfo {
    pub width: usize,
    pub height: usize,
    pub fps: f64,
    /// Number of frames (from the container, else duration x fps).
    pub frames: usize,
}

fn rational(s: &str) -> Option<f64> {
    match s.split_once('/') {
        Some((a, b)) => {
            let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
            (b != 0.0).then_some(a / b)
        }
        None => s.parse().ok(),
    }
}

/// Probe the first video stream.
pub fn probe(path: &Path) -> Result<VideoInfo, VideoError> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-of",
            "json",
            "-show_entries",
        ])
        .arg("stream=width,height,avg_frame_rate,r_frame_rate,nb_frames,duration:format=duration")
        .arg(path)
        .output()
        .map_err(|e| VideoError::Spawn("ffprobe", e))?;
    if !out.status.success() {
        return Err(VideoError::Probe(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    let v: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| VideoError::Probe(e.to_string()))?;
    let s = &v["streams"][0];
    let get = |k: &str| s[k].as_str().map(str::to_string);
    let width = s["width"]
        .as_u64()
        .ok_or_else(|| VideoError::Probe("no video stream".into()))? as usize;
    let height = s["height"].as_u64().unwrap_or(0) as usize;
    let fps = get("avg_frame_rate")
        .and_then(|r| rational(&r))
        .filter(|&f| f > 0.0)
        .or_else(|| get("r_frame_rate").and_then(|r| rational(&r)))
        .unwrap_or(25.0);
    let duration = get("duration")
        .or_else(|| v["format"]["duration"].as_str().map(str::to_string))
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or(0.0);
    let frames = get("nb_frames")
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or_else(|| (duration * fps + 0.5).floor() as usize);
    Ok(VideoInfo {
        width,
        height,
        fps,
        frames,
    })
}

/// Which frames to decode.
#[derive(Debug, Clone)]
pub enum Select {
    /// Every `n`-th frame (frame indices 0, n, 2n, ...).
    Every(usize),
    /// These frame indices (sorted, unique).
    Indices(Vec<usize>),
}

/// Decode the selected frames, cropped to rows `[y0, y1)`, calling `f(frame_index,
/// frame)` for each in order. `f` returns `false` to stop early.
pub fn decode(
    path: &Path,
    info: &VideoInfo,
    select: &Select,
    rows: (usize, usize),
    mut f: impl FnMut(usize, Bgr) -> bool,
) -> Result<(), VideoError> {
    let (y0, y1) = rows;
    let (w, h) = (info.width, y1 - y0);
    let (expr, indices): (String, Vec<usize>) = match select {
        Select::Every(n) => (format!("not(mod(n\\,{n}))"), vec![]),
        Select::Indices(idx) => {
            if idx.is_empty() {
                return Ok(());
            }
            (any_of(idx), idx.clone())
        }
    };
    // convert before cropping: cropping YUV 4:2:0 at an odd row would shift the chroma
    let filters = format!("select='{expr}',format=bgr24,crop={w}:{h}:0:{y0}");
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
        .arg("-an")
        .arg("-vf")
        .arg(&filters)
        .args([
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgr24",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| VideoError::Spawn("ffmpeg", e))?;
    let mut stdout = BufReader::with_capacity(1 << 22, child.stdout.take().expect("stdout"));
    let size = w * h * 3;
    let mut k = 0usize;
    let mut stopped = false;
    loop {
        let mut buf = vec![0u8; size];
        match stdout.read_exact(&mut buf) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(VideoError::Decode(e.to_string())),
        }
        let idx = match select {
            Select::Every(n) => k * n,
            Select::Indices(_) => match indices.get(k) {
                Some(&i) => i,
                None => break,
            },
        };
        k += 1;
        if !f(idx, Bgr::from_vec(w, h, 3, buf)) {
            stopped = true;
            break;
        }
    }
    drop(stdout);
    if stopped {
        let _ = child.kill();
    }
    let out = child
        .wait_with_output()
        .map_err(|e| VideoError::Decode(e.to_string()))?;
    if !stopped && !out.status.success() {
        return Err(VideoError::Decode(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(())
}

/// `select` expression true for the given frame indices: a balanced tree of sums
/// (ffmpeg's expression parser limits the nesting depth, which a flat `a+b+c...` chain
/// of more than ~100 terms exceeds).
fn any_of(idx: &[usize]) -> String {
    match idx {
        [i] => format!("eq(n\\,{i})"),
        _ => {
            let (a, b) = idx.split_at(idx.len() / 2);
            format!("({}+{})", any_of(a), any_of(b))
        }
    }
}

/// Decode a few frames (full height) by index.
pub fn frames_at(
    path: &Path,
    info: &VideoInfo,
    indices: &[usize],
) -> Result<Vec<(usize, Bgr)>, VideoError> {
    let mut idx = indices.to_vec();
    idx.sort_unstable();
    idx.dedup();
    let mut out = vec![];
    decode(
        path,
        info,
        &Select::Indices(idx),
        (0, info.height),
        |i, f| {
            out.push((i, f));
            true
        },
    )?;
    Ok(out)
}
