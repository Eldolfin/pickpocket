//! Dependency check: which external programs and data the pipeline needs are there, and
//! their versions (for `GET /api/health` and the UI's about page).
//!
//! Nothing is downloaded or installed here: a missing yt-dlp is reported (it is fetched
//! on first use by [`vtt_download`]).

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use vtt_download as download;

/// One external dependency.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Dependency {
    /// e.g. "ffmpeg", "tesseract eng data".
    pub name: String,
    /// What it is used for.
    pub purpose: String,
    /// Found and working.
    pub ok: bool,
    /// Videos can't be processed without it (otherwise it's optional or fetched on
    /// demand).
    pub required: bool,
    pub version: Option<String>,
    /// Where it was found (program or data directory).
    pub path: Option<String>,
    /// What went wrong, or a note.
    pub detail: Option<String>,
    /// How to fix it, when not ok.
    pub hint: Option<String>,
}

/// The state of all dependencies.
#[derive(Debug, Clone, Serialize)]
pub struct Health {
    /// "ok" when every required dependency is ok, else "degraded".
    pub status: String,
    /// video-to-tab's version.
    pub version: String,
    /// OCR engine used for jobs.
    pub ocr: String,
    pub dependencies: Vec<Dependency>,
}

/// Check everything (runs `--version` of each program, in parallel; well under a second
/// normally). `ocr`: the OCR engine name jobs use ("" = default), which decides whether
/// tesseract is required.
pub fn check(ocr: &str) -> Health {
    let uses_tesseract = cfg!(feature = "tesseract") && (ocr.is_empty() || ocr == "tesseract");
    let dependencies = std::thread::scope(|s| {
        let checks = [
            s.spawn(|| ffmpeg("ffmpeg", "decodes the video")),
            s.spawn(|| ffmpeg("ffprobe", "reads the video's size and length")),
            s.spawn(yt_dlp),
            s.spawn(deno),
        ];
        let tess = s.spawn(move || tesseract(uses_tesseract));
        let mut deps: Vec<Dependency> = checks
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| panicked()))
            .collect();
        deps.extend(tess.join().unwrap_or_else(|_| vec![panicked()]));
        deps
    });
    let ok = dependencies.iter().all(|d| d.ok || !d.required);
    Health {
        status: if ok { "ok" } else { "degraded" }.into(),
        version: env!("CARGO_PKG_VERSION").into(),
        ocr: if ocr.is_empty() {
            default_ocr().into()
        } else {
            ocr.into()
        },
        dependencies,
    }
}

fn default_ocr() -> &'static str {
    if cfg!(feature = "tesseract") {
        "tesseract"
    } else {
        "ocrs"
    }
}

fn panicked() -> Dependency {
    Dependency {
        name: "check".into(),
        detail: Some("the check panicked".into()),
        ..Default::default()
    }
}

/// First line of `<program> <arg>`'s output.
fn version_line(program: &Path, arg: &str) -> Result<String, String> {
    let out = Command::new(program)
        .arg(arg)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not run `{} {arg}`: {e}", program.display()))?;
    let first = |b: &[u8]| {
        String::from_utf8_lossy(b)
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or_default()
            .to_string()
    };
    if !out.status.success() {
        return Err(format!(
            "`{} {arg}` failed ({}): {}",
            program.display(),
            out.status,
            first(&out.stderr)
        ));
    }
    Ok(first(&out.stdout))
}

/// A program found on the PATH (or at `path`), with its version: the `nth` word of the
/// first line of `<program> <arg>`.
fn program(
    mut dep: Dependency,
    path: Option<PathBuf>,
    arg: &str,
    nth: usize,
    hint: &str,
) -> Dependency {
    let Some(path) = path else {
        dep.detail = Some(format!("{} not found on the PATH", dep.name));
        dep.hint = Some(hint.into());
        return dep;
    };
    dep.path = Some(path.display().to_string());
    match version_line(&path, arg) {
        Ok(line) => {
            dep.ok = true;
            let word = line.split_whitespace().nth(nth).map(str::to_string);
            dep.version = word.or_else(|| (!line.is_empty()).then_some(line));
        }
        Err(e) => {
            dep.detail = Some(e);
            dep.hint = Some(hint.into());
        }
    }
    dep
}

fn ffmpeg(name: &str, purpose: &str) -> Dependency {
    let dep = Dependency {
        name: name.into(),
        purpose: purpose.into(),
        required: true,
        ..Default::default()
    };
    // "ffmpeg version 7.1.1 Copyright (c) ..."
    program(
        dep,
        download::on_path(name),
        "-version",
        2,
        "Install ffmpeg (it provides ffmpeg and ffprobe): `brew install ffmpeg` or `apt install ffmpeg`.",
    )
}

fn yt_dlp() -> Dependency {
    let dep = Dependency {
        name: "yt-dlp".into(),
        purpose: "downloads the video from YouTube".into(),
        // fetched on first use when missing
        required: false,
        ..Default::default()
    };
    let path = download::find_yt_dlp();
    let missing = path.is_none();
    let mut dep = program(
        dep,
        path,
        "--version",
        0,
        "Install yt-dlp (`brew install yt-dlp` or `pipx install yt-dlp`), or set VTT_YTDLP to its path.",
    );
    if missing {
        dep.detail = Some(format!(
            "not installed: the standalone release will be downloaded into {} on first use (needs curl and network access)",
            download::cache_dir().display()
        ));
    }
    dep
}

fn deno() -> Dependency {
    let dep = Dependency {
        name: "deno".into(),
        purpose: "JavaScript runtime yt-dlp needs for YouTube's challenges".into(),
        required: false,
        ..Default::default()
    };
    // "deno 2.1.4 (stable, release, aarch64-apple-darwin)"
    program(
        dep,
        download::on_path("deno"),
        "--version",
        1,
        "Install deno (`brew install deno` or see https://docs.deno.com/runtime/getting_started/installation/): without it YouTube downloads may fail.",
    )
}

const TESSERACT_HINT: &str = "Install tesseract with its English data: `brew install tesseract` or `apt install tesseract-ocr tesseract-ocr-eng`, or set TESSDATA_PREFIX to a directory containing eng.traineddata.";

/// The tesseract library and its English data.
#[cfg(feature = "tesseract")]
fn tesseract(required: bool) -> Vec<Dependency> {
    use vtt_ocr::tesseract;
    let lib = Dependency {
        name: "tesseract".into(),
        purpose: "OCR library (linked in)".into(),
        ok: true,
        required,
        version: Some(tesseract::version()),
        ..Default::default()
    };
    let mut data = Dependency {
        name: "tesseract eng data".into(),
        purpose: "tesseract's English model".into(),
        required,
        ..Default::default()
    };
    match tesseract::eng_data() {
        Ok(dir) => {
            data.ok = true;
            data.path = Some(dir);
        }
        Err(e) => {
            data.detail = Some(e.to_string());
            data.hint = Some(TESSERACT_HINT.into());
        }
    }
    vec![lib, data]
}

#[cfg(not(feature = "tesseract"))]
fn tesseract(_required: bool) -> Vec<Dependency> {
    vec![Dependency {
        name: "tesseract".into(),
        purpose: "OCR library".into(),
        detail: Some("not in this build (built without the `tesseract` feature)".into()),
        hint: Some(format!(
            "Rebuild with the `tesseract` feature (default) to use it. {TESSERACT_HINT}"
        )),
        ..Default::default()
    }]
}
