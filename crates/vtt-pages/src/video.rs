//! Video decoding through `ffmpeg`/`ffprobe` subprocesses.
//!
//! ffmpeg decodes, picks frames (`select` filter) and crops; raw BGR frames stream over
//! a pipe. No libav linking, and no random seeks: frames are selected by index while
//! decoding sequentially. ffmpeg's default YUV -> BGR conversion is bit-identical to
//! OpenCV's `VideoCapture` (both use swscale with the same defaults).

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use vtt_cv::image::Bgr;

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

/// Crop filter for rows `[y0, y1)`, applied *before* the YUV -> BGR conversion (much
/// less to convert). The crop is widened to even rows so 4:2:0 chroma stays aligned
/// (then the conversion is bit-identical to converting the full frame); returns the
/// filter and how many extra rows (top, bottom) to drop afterwards.
fn crop_filter(info: &VideoInfo, (y0, y1): (usize, usize)) -> (String, usize, usize) {
    let y0e = y0 - y0 % 2;
    let mut y1e = y1;
    if (y1e - y0e) % 2 == 1 && y1e < info.height {
        y1e += 1;
    }
    let f = format!("crop={}:{}:0:{y0e},format=bgr24", info.width, y1e - y0e);
    (f, y0 - y0e, y1e - y1)
}

/// Run ffmpeg with `seek` args before the input and a video filter chain ending in BGR,
/// reading frames of `w` x `h + extra` and handing them (minus the extra rows) to `f`
/// until it returns false.
fn run_ffmpeg(
    path: &Path,
    seek: &[String],
    filters: &str,
    (w, h): (usize, usize),
    (skip_top, skip_bottom): (usize, usize),
    max_frames: Option<usize>,
    mut f: impl FnMut(usize, Bgr) -> bool,
) -> Result<(), VideoError> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin"])
        .args(seek)
        .arg("-i")
        .arg(path);
    cmd.args(["-an", "-vf", filters]);
    if let Some(n) = max_frames {
        cmd.args(["-frames:v", &n.to_string()]);
    }
    cmd.args([
        "-fps_mode",
        "passthrough",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "bgr24",
        "-",
    ]);
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| VideoError::Spawn("ffmpeg", e))?;
    let mut stdout = child.stdout.take().expect("stdout");
    let full_h = h + skip_top + skip_bottom;
    let size = w * full_h * 3;
    let mut k = 0usize;
    let mut stopped = false;
    loop {
        let mut buf = vec![0u8; size];
        match stdout.read_exact(&mut buf) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(VideoError::Decode(e.to_string())),
        }
        if skip_top + skip_bottom > 0 {
            buf.truncate((full_h - skip_bottom) * w * 3);
            buf.drain(..skip_top * w * 3);
        }
        if !f(k, Bgr::from_vec(w, h, 3, buf)) {
            stopped = true;
            break;
        }
        k += 1;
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

/// Decode the selected frames sequentially, cropped to rows `[y0, y1)`, calling
/// `f(frame_index, frame)` for each in order. `f` returns `false` to stop early.
pub fn decode(
    path: &Path,
    info: &VideoInfo,
    select: &Select,
    rows: (usize, usize),
    mut f: impl FnMut(usize, Bgr) -> bool,
) -> Result<(), VideoError> {
    let (crop, top, bottom) = crop_filter(info, rows);
    let expr = match select {
        Select::Every(n) => format!("not(mod(n\\,{n}))"),
        Select::Indices(idx) if idx.is_empty() => return Ok(()),
        Select::Indices(idx) => any_of(idx),
    };
    let filters = format!("select='{expr}',{crop}");
    run_ffmpeg(
        path,
        &[],
        &filters,
        (info.width, rows.1 - rows.0),
        (top, bottom),
        None,
        |k, frame| {
            let idx = match select {
                Select::Every(n) => k * n,
                Select::Indices(idx) => match idx.get(k) {
                    Some(&i) => i,
                    None => return false,
                },
            };
            f(idx, frame)
        },
    )
}

/// One frame by index, cropped to rows `[y0, y1)`, using an accurate seek (ffmpeg
/// decodes from the previous keyframe and drops frames before the target time). Exact
/// for constant frame rate videos.
pub fn frame_at(
    path: &Path,
    info: &VideoInfo,
    idx: usize,
    rows: (usize, usize),
) -> Result<Bgr, VideoError> {
    let (crop, top, bottom) = crop_filter(info, rows);
    // halfway between the previous frame and this one: robust to timestamp rounding
    let t = ((idx as f64 - 0.5) / info.fps).max(0.0);
    let seek = ["-ss".to_string(), format!("{t:.6}")];
    let mut out = None;
    run_ffmpeg(
        path,
        &seek,
        &crop,
        (info.width, rows.1 - rows.0),
        (top, bottom),
        Some(1),
        |_, f| {
            out = Some(f);
            false
        },
    )?;
    out.ok_or_else(|| VideoError::Decode(format!("no frame {idx}")))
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

/// Number of keyframes (from the packet flags: no decoding).
pub fn keyframe_count(path: &Path) -> Result<usize, VideoError> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "packet=flags",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .map_err(|e| VideoError::Spawn("ffprobe", e))?;
    if !out.status.success() {
        return Err(VideoError::Probe(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.starts_with('K'))
        .count())
}

/// The keyframes with the given ordinals (0 = first keyframe; sorted), full height,
/// cheaply: the decoder skips all other frames.
pub fn keyframes<T>(
    path: &Path,
    info: &VideoInfo,
    wanted: &[usize],
    map: impl Fn(Bgr) -> T,
) -> Result<Vec<T>, VideoError> {
    let (crop, top, bottom) = crop_filter(info, (0, info.height));
    let mut out = vec![];
    let skip = ["-skip_frame".to_string(), "nokey".to_string()];
    let last = wanted.last().copied().unwrap_or(0);
    run_ffmpeg(
        path,
        &skip,
        &crop,
        (info.width, info.height),
        (top, bottom),
        None,
        |k, f| {
            if wanted.binary_search(&k).is_ok() {
                out.push(map(f));
            }
            k < last
        },
    )?;
    Ok(out)
}

/// A few full frames by index, decoded in parallel with seeks.
pub fn frames_at(
    path: &Path,
    info: &VideoInfo,
    indices: &[usize],
) -> Result<Vec<(usize, Bgr)>, VideoError> {
    use rayon::prelude::*;
    let mut idx = indices.to_vec();
    idx.sort_unstable();
    idx.dedup();
    idx.par_iter()
        .map(|&i| frame_at(path, info, i, (0, info.height)).map(|f| (i, f)))
        .collect()
}
