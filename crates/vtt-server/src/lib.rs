//! Web UI back-end: a small JSON API + server-sent events for job progress, serving the
//! built front-end (`ui/` -> `crates/vtt-server/web/`, embedded in the binary). Songs are
//! the folders of the work directory.
//!
//! API (used by `ui/src/lib/api.ts`):
//! - `GET /api/songs`, `GET|DELETE /api/songs/{id}` (the song with its pages, tab text,
//!   previews and `timings`: when each bar and each of its notes is played, see
//!   `vtt_timing`, its YouTube data `youtube` and top `comments`, see `vtt_download`;
//!   the library has the YouTube numbers only),
//!   `PUT /api/songs/{id}/tab` (`{text}` -> `{error, preview, learned: {added, removed}}`:
//!   notes corrected by hand become digit samples, see `vtt_learn`),
//!   `PUT /api/songs/{id}/meta`
//!   (`{title, music, arranged, tempo, time, tuning, capo}`), `GET /api/songs/{id}/download`,
//!   `PUT /api/songs/{id}/library` (`{favorite, tags}`, no rebuild),
//!   `PUT /api/songs/{id}/checked` (`{bar, event, note, fret, string, dead?, checked}`: a note
//!   of `confidence.json` checked in the review mode, no rebuild)
//! - backup (zip of `<id>/...` song folders, without the video): `GET /api/songs/{id}/export`,
//!   `GET /api/export` (whole library), `POST /api/import?replace=<bool>` (the zip as the
//!   body; `{imported, skipped}`: songs already there are skipped unless `replace`)
//! - `GET /api/songs/{id}/history` (versions of `tab.txt`, newest first),
//!   `GET /api/songs/{id}/history/{version}` (`{id, time, kind, text}`),
//!   `POST /api/songs/{id}/history/{version}/restore`
//! - `GET /files/{id}/{path}`: any file of a song (strips, OCR overlays, SVG previews)
//! - `POST /api/jobs` (`{url | urls, force, playlist}` -> `{jobs: [{job, song}]}`): queue
//!   videos (several URLs, separated by whitespace or as a list, and playlists); they
//!   run one after another. `job` is null for songs already done (unless `force`).
//! - `GET /api/jobs` (the queue: every job of this session with its status),
//!   `DELETE /api/jobs` (forget finished jobs), `DELETE /api/jobs/{job}` (cancel a queued
//!   job / forget a finished one), `GET /api/jobs/{job}/events` (SSE, replayed from the
//!   start): pipeline events (`{stage, progress, eta?, ...}`), then `{"stage": "done"}`,
//!   `{"stage": "error", "error", "hint", "details"}` (see `vtt_events::errors`) or
//!   `{"stage": "cancelled"}`
//! - automatic updates: songs made by an older pipeline version (`vtt_pipeline::PIPELINE_VERSION`,
//!   in their `meta.json`) are processed again, one at a time when no other job waits,
//!   reusing their video (jobs with `update: true`); a hand-edited tab stays current
//!   and the song's `newer_reading` names the new reading in its history.
//!   `GET /api/updates` (`{enabled, locked, version, pending}`), `PUT /api/updates`
//!   (`{enabled}`, saved in `<work>/settings.json`; `VTT_AUTO_UPDATE=0` turns them off
//!   for good: `locked`), `DELETE /api/songs/{id}/newer-reading` (dismiss it)
//! - `GET /api/version`: the commit the server was built from, and the deploy
//!   watcher's status (latest `master`, building / failed) when there is one
//! - `GET /api/health`: status and versions of the external dependencies (ffmpeg,
//!   ffprobe, yt-dlp, deno, tesseract + its English data), with install hints, and
//!   `recent_jobs`: the last pipeline runs (see `vtt_events::joblog`)
//!
//! Errors are `{"detail": "..."}` with an HTTP status.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, State};
use axum::http::{StatusCode, Uri, header};
use axum::response::sse::{Event as SseEvent, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use futures_util::stream::{self, Stream};
use include_dir::{Dir, include_dir};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak, mpsc};
use tokio::sync::watch;
use vtt_download as download;
use vtt_events::errors;
use vtt_events::joblog;
use vtt_history as history;
use vtt_learn as learn;
use vtt_model::Confidence;
use vtt_ocr as ocr;
use vtt_pipeline as pipeline;
use vtt_pipeline::health;
use vtt_timing as timing;

mod archive;
mod backup;
mod jobs;
mod songs;
mod system;
mod updates;
mod versions;

use archive::*;
use jobs::*;
use songs::*;
use system::*;
use updates::*;
use versions::*;

static WEB: Dir = include_dir!("$CARGO_MANIFEST_DIR/web");

struct AppState {
    work: PathBuf,
    /// OCR engine name for jobs ("" = default).
    ocr: String,
    /// Every job of this session, in submission order.
    jobs: Mutex<Vec<Arc<Job>>>,
    /// To the worker thread, which runs jobs one at a time (they're CPU heavy).
    queue: mpsc::Sender<Work>,
    /// Automatic updates of songs made by an older pipeline version are on.
    updates: Mutex<bool>,
    /// Turned off by `VTT_AUTO_UPDATE`, can't be turned on.
    updates_locked: bool,
}

/// A message to the worker thread.
enum Work {
    Job(Arc<Job>),
    /// Look for something to do (automatic updates were turned on).
    Wake,
}

type Shared = Arc<AppState>;

/// An HTTP error, sent as `{"detail": ...}`.
#[derive(Debug)]
pub struct ApiError(StatusCode, String);

impl ApiError {
    fn not_found(detail: &str) -> Self {
        Self(StatusCode::NOT_FOUND, detail.into())
    }
    fn internal(e: impl std::fmt::Display) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "detail": self.1 }))).into_response()
    }
}

type ApiResult<T> = Result<T, ApiError>;

/// The router, for a work directory (created if missing). `ocr`: engine name for jobs
/// ("" = default).
pub fn app(work: &Path, ocr: &str) -> std::io::Result<Router> {
    std::fs::create_dir_all(work)?;
    let work = work.canonicalize()?;
    let (queue, rx) = mpsc::channel();
    let updates_locked = std::env::var("VTT_AUTO_UPDATE")
        .is_ok_and(|v| ["0", "false", "off", "no"].contains(&v.trim().to_lowercase().as_str()));
    let state = Arc::new(AppState {
        updates: Mutex::new(!updates_locked && load_settings(&work).auto_update),
        updates_locked,
        work,
        ocr: ocr.to_string(),
        jobs: Mutex::default(),
        queue,
    });
    {
        let (weak, ocr) = (Arc::downgrade(&state), ocr.to_string());
        // ends when the router (and so the sender) is dropped
        std::thread::Builder::new()
            .name("vtt-jobs".into())
            .spawn(move || worker(rx, weak, &ocr))?;
    }
    Ok(Router::new()
        .route("/api/songs", get(songs))
        .route("/api/songs/{id}", get(song).delete(delete_song))
        .route("/api/songs/{id}/tab", put(save_tab))
        .route("/api/songs/{id}/meta", put(save_meta))
        .route("/api/songs/{id}/library", put(save_library))
        .route("/api/songs/{id}/checked", put(save_checked))
        .route("/api/songs/{id}/newer-reading", delete(dismiss_reading))
        .route("/api/songs/{id}/download", get(download_pdf))
        .route("/api/songs/{id}/export", get(export_song))
        .route("/api/export", get(export_library))
        .route(
            "/api/import",
            post(import).layer(DefaultBodyLimit::max(IMPORT_LIMIT)),
        )
        .route("/api/songs/{id}/history", get(versions))
        .route("/api/songs/{id}/history/{version}", get(get_version))
        .route(
            "/api/songs/{id}/history/{version}/restore",
            post(restore_version),
        )
        .route("/files/{id}/{*path}", get(files))
        .route("/api/jobs", get(list_jobs).post(start).delete(clear_jobs))
        .route("/api/jobs/{id}", delete(remove_job))
        .route("/api/jobs/{id}/events", get(events))
        .route("/api/updates", get(get_updates).put(set_updates))
        .route("/api/health", get(health_check))
        .route("/api/version", get(version))
        .fallback(static_file)
        .with_state(state))
}

/// Serve the UI on `host:port` (e.g. `127.0.0.1`, or `0.0.0.0` for all interfaces)
/// until interrupted, opening a browser if asked.
pub fn serve(
    work: &Path,
    host: &str,
    port: u16,
    ocr: &str,
    open_browser: bool,
) -> std::io::Result<()> {
    let router = app(work, ocr)?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(async {
        let listener = tokio::net::TcpListener::bind((host, port)).await?;
        let url = local_url(host, port);
        println!(
            "video-to-tab UI on {url}  (songs in {})",
            work.canonicalize()?.display()
        );
        if open_browser {
            open_url(&url);
        }
        axum::serve(listener, router).await
    })
}

/// The URL to reach a server bound to `host:port` from this machine.
fn local_url(host: &str, port: u16) -> String {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    match host {
        "" | "0.0.0.0" | "::" | "127.0.0.1" | "::1" | "localhost" => {
            format!("http://localhost:{port}")
        }
        h if h.contains(':') => format!("http://[{h}]:{port}"),
        h => format!("http://{h}:{port}"),
    }
}

fn open_url(url: &str) {
    let mut cmd = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    if let Err(e) = cmd.arg(url).spawn() {
        tracing::warn!("could not open a browser: {e}");
    }
}

// ---------------------------------------------------------------- front-end

/// `Cache-Control` of files whose URL changes whenever their content does.
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

async fn static_file(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match WEB.get_file(path) {
        Some(f) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            // Vite's hashed bundles never change under a name; the rest (index.html,
            // icons, manifest) must be revalidated so a deploy shows up at once
            let cache = if path.starts_with("assets/") {
                IMMUTABLE
            } else {
                "no-cache"
            };
            (
                [
                    (header::CONTENT_TYPE, mime.to_string()),
                    (header::CACHE_CONTROL, cache.to_string()),
                ],
                f.contents(),
            )
                .into_response()
        }
        None => ApiError::not_found("Not Found").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::{clean_tags, local_url};

    #[test]
    fn local_urls() {
        assert_eq!(local_url("127.0.0.1", 8737), "http://localhost:8737");
        assert_eq!(local_url("0.0.0.0", 80), "http://localhost:80");
        assert_eq!(local_url("::", 8737), "http://localhost:8737");
        assert_eq!(local_url("100.64.0.2", 8737), "http://100.64.0.2:8737");
        assert_eq!(local_url("fd7a::1", 8737), "http://[fd7a::1]:8737");
    }

    #[test]
    fn tags_are_cleaned() {
        let tags = [
            "  learning ",
            "",
            "Mastered",
            "mastered",
            "to   learn",
            "Learning",
        ];
        assert_eq!(
            clean_tags(tags.iter().map(|t| t.to_string()).collect()),
            ["learning", "Mastered", "to learn"]
        );
    }
}
