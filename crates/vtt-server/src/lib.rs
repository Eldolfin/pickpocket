//! Web UI back-end: a small JSON API + server-sent events for job progress, serving the
//! built front-end (`ui/` -> `crates/vtt-server/web/`, embedded in the binary). Songs are
//! the folders of the work directory.
//!
//! API (used by `ui/src/lib/api.ts`):
//! - `GET /api/songs`, `GET|DELETE /api/songs/{id}` (the song with its pages, tab text,
//!   previews and `timings`: when each bar and each of its notes is played, see
//!   `vtt_timing`),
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

mod backup;

static WEB: Dir = include_dir!("$CARGO_MANIFEST_DIR/web");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Queued,
    Running,
    Done,
    Error,
    Cancelled,
}

/// A pipeline run requested from the UI. Its events are kept so that late subscribers
/// (page reloads, other tabs) get the whole story.
struct Job {
    id: String,
    url: String,
    song_id: String,
    /// From the playlist, then from the video's metadata once downloaded.
    title: Mutex<String>,
    /// An automatic update to the running pipeline version (see [`next_update`]).
    update: bool,
    status: Mutex<Status>,
    error: Mutex<Option<String>>,
    events: Mutex<Vec<Value>>,
    changed: watch::Sender<()>,
}

impl Job {
    fn new(url: String, song_id: String, title: String, update: bool) -> Arc<Self> {
        Arc::new(Job {
            id: new_job_id(),
            url,
            song_id,
            title: Mutex::new(title),
            update,
            status: Mutex::new(Status::Queued),
            error: Mutex::default(),
            events: Mutex::default(),
            changed: watch::Sender::new(()),
        })
    }

    fn emit(&self, event: Value) {
        if let Some(title) = event["meta"]["title"].as_str() {
            *self.title.lock().unwrap() = title.to_string();
        }
        self.events.lock().unwrap().push(event);
        self.changed.send_replace(());
    }

    fn status(&self) -> Status {
        *self.status.lock().unwrap()
    }

    /// Queued or running.
    fn active(&self) -> bool {
        matches!(self.status(), Status::Queued | Status::Running)
    }

    /// Queued -> running; false if it was cancelled meanwhile.
    fn begin(&self) -> bool {
        let mut status = self.status.lock().unwrap();
        if *status != Status::Queued {
            return false;
        }
        *status = Status::Running;
        drop(status);
        self.changed.send_replace(());
        true
    }

    /// Queued -> cancelled; false if it already started.
    fn cancel(&self) -> bool {
        let mut status = self.status.lock().unwrap();
        if *status != Status::Queued {
            return false;
        }
        // the event goes in before the status changes: subscribers see it
        self.events
            .lock()
            .unwrap()
            .push(json!({ "stage": "cancelled" }));
        *status = Status::Cancelled;
        drop(status);
        self.changed.send_replace(());
        true
    }

    /// Call after the last event was emitted.
    fn finish(&self, status: Status) {
        *self.status.lock().unwrap() = status;
        self.changed.send_replace(());
    }

    fn summary(&self) -> Value {
        json!({
            "job": self.id,
            "song": self.song_id,
            "url": self.url,
            "title": self.title.lock().unwrap().clone(),
            "status": self.status(),
            "error": self.error.lock().unwrap().clone(),
            "update": self.update,
        })
    }
}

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

// ---------------------------------------------------------------- songs

impl AppState {
    /// The directory of a song, refusing anything outside the work dir.
    fn song_dir(&self, id: &str) -> ApiResult<PathBuf> {
        let d = self
            .work
            .join(id)
            .canonicalize()
            .map_err(|_| ApiError::not_found("no such song"))?;
        if d.parent() != Some(self.work.as_path()) || !d.is_dir() {
            return Err(ApiError::not_found("no such song"));
        }
        Ok(d)
    }

    fn song_status(&self, song_id: &str, status: Status) -> bool {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .any(|j| j.song_id == song_id && j.status() == status)
    }

    fn job(&self, id: &str) -> ApiResult<Arc<Job>> {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .find(|j| j.id == id)
            .cloned()
            .ok_or_else(|| ApiError::not_found("Not Found"))
    }

    fn summary(&self, d: &Path) -> Value {
        let id = name(d);
        let mut meta = pipeline::load_meta(d);
        fill_channel(d, &mut meta);
        if meta.added == 0 {
            meta.added = added_fallback(d);
        }
        if let Some(id) = &meta.newer_reading
            && history::read(d, id).is_none_or(|t| t == read_text(&d.join("tab.txt")))
        {
            meta.newer_reading = None;
        }
        let mut v = serde_json::to_value(meta).unwrap_or_else(|_| json!({}));
        let extra = json!({
            "id": id,
            "pages": read_pages(d).len(),
            "thumbnail": format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
            "has_pdf": d.join("song.pdf").exists(),
            "running": self.song_status(&id, Status::Running),
            "queued": self.song_status(&id, Status::Queued),
        });
        merge(&mut v, extra);
        v
    }
}

/// Channel fields missing from `meta.json` (songs made before they were recorded), from
/// `info.json` when it has them, the uploader's name otherwise.
fn fill_channel(d: &Path, meta: &mut vtt_events::SongMeta) {
    if meta.channel.is_empty() || meta.avatar.is_empty() {
        let info: Value = std::fs::read_to_string(d.join("info.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let field = |k: &str| info[k].as_str().unwrap_or_default().to_string();
        for (have, k) in [
            (&mut meta.channel, "channel"),
            (&mut meta.channel_url, "channel_url"),
            (&mut meta.avatar, "avatar"),
        ] {
            if have.is_empty() {
                *have = field(k);
            }
        }
    }
    if meta.channel.is_empty() {
        meta.channel = meta.uploader.clone();
    }
}

/// "Date added" of songs made before it was recorded in `meta.json`: when the video's
/// metadata was first written (`info.json` is never rewritten), else `meta.json`.
fn added_fallback(d: &Path) -> u64 {
    ["info.json", "meta.json"]
        .iter()
        .find_map(|f| d.join(f).metadata().ok()?.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|t| t.as_secs())
        .unwrap_or_default()
}

fn name(d: &Path) -> String {
    d.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn merge(into: &mut Value, from: Value) {
    if let (Value::Object(a), Value::Object(b)) = (into, from) {
        a.extend(b);
    }
}

fn read_pages(d: &Path) -> Vec<Value> {
    std::fs::read_to_string(d.join("pages.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Bar numbers shown on each page (`ocr/bars.json`), by page index. Empty for songs
/// processed before it existed.
fn read_page_bars(d: &Path) -> HashMap<u64, Value> {
    let list: Vec<Value> = std::fs::read_to_string(d.join("ocr").join("bars.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    list.into_iter()
        .filter_map(|mut e| {
            let index = e.get("index")?.as_u64()?;
            Some((index, e.get_mut("bars")?.take()))
        })
        .collect()
}

/// When each bar is played (`timings.json`, empty when missing).
fn read_timings(d: &Path) -> timing::Timings {
    std::fs::read_to_string(d.join("timings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// A JSON file, `null` when missing or invalid.
fn read_json(path: &Path) -> Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null)
}

/// SVG previews (relative to the song dir), in page order.
fn preview(d: &Path) -> Vec<String> {
    let mut pages: Vec<(u32, String)> = std::fs::read_dir(d.join("preview"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let num = n
                .strip_prefix("page-")?
                .strip_suffix(".svg")?
                .parse()
                .ok()?;
            Some((num, format!("preview/{n}")))
        })
        .collect();
    pages.sort();
    pages.into_iter().map(|(_, p)| p).collect()
}

async fn songs(State(s): State<Shared>) -> ApiResult<Json<Vec<Value>>> {
    let mut songs: Vec<Value> = std::fs::read_dir(&s.work)
        .map_err(ApiError::internal)?
        .flatten()
        .map(|e| e.path())
        .filter(|d| d.is_dir() && d.join("meta.json").is_file())
        .map(|d| s.summary(&d))
        .collect();
    // most recently added first (the UI can re-sort)
    songs.sort_by_key(|v| std::cmp::Reverse(v["added"].as_u64().unwrap_or(0)));
    Ok(Json(songs))
}

async fn song(State(s): State<Shared>, UrlPath(id): UrlPath<String>) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    let mut pages = read_pages(&d);
    let bars = read_page_bars(&d);
    for p in &mut pages {
        if let Value::Object(o) = p {
            o.remove("playhead"); // raw track, only used for the timings
        }
        let strip = p["strip"].as_str().map(PathBuf::from).unwrap_or_default();
        let index = p["index"].as_u64().unwrap_or(0);
        merge(
            p,
            json!({
                "image": format!("frames/{}", name(&strip)),
                "ocr": format!("ocr/page_{index:03}.png"),
            }),
        );
        if let Some(b) = bars.get(&index) {
            merge(p, json!({ "bars": b }));
        }
    }
    let mut v = s.summary(&d);
    merge(
        &mut v,
        json!({
            "page_list": pages,
            "tab": read_text(&d.join("tab.txt")),
            "confidence": read_json(&d.join("confidence.json")),
            "typst": read_text(&d.join("song.typ")),
            "preview": preview(&d),
            "timings": read_timings(&d).bars,
        }),
    );
    Ok(Json(v))
}

#[derive(Deserialize)]
struct TabIn {
    text: String,
}

/// Rebuild a song from tab text, off the async threads (Typst takes a moment).
async fn build(d: PathBuf, text: String) -> ApiResult<Option<String>> {
    tokio::task::spawn_blocking(move || pipeline::build(&d, &text))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)
}

async fn save_tab(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<TabIn>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    history::backup(&d).map_err(ApiError::internal)?;
    history::record(&d, &body.text, history::Kind::Edit).map_err(ApiError::internal)?;
    let learned = learn_from(&s.work, &d, &body.text).await;
    let error = build(d.clone(), body.text).await?;
    Ok(Json(
        json!({ "error": error, "preview": preview(&d), "learned": learned }),
    ))
}

/// Learn the corrections a tab text makes to the OCR output (a failure only skips it).
async fn learn_from(work: &Path, d: &Path, text: &str) -> learn::Learned {
    let (work, d, text) = (work.to_path_buf(), d.to_path_buf(), text.to_string());
    let learned = tokio::task::spawn_blocking(move || learn::learn(&work, &d, &text))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r.map_err(|e| e.to_string()));
    learned.unwrap_or_else(|e| {
        tracing::warn!("could not learn from the edit: {e}");
        learn::Learned::default()
    })
}

/// The versions of a song's tab, newest first; `current` marks those identical to
/// `tab.txt`.
async fn versions(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Json<Vec<Value>>> {
    let d = s.song_dir(&id)?;
    let current = read_text(&d.join("tab.txt"));
    Ok(Json(
        history::list(&d)
            .into_iter()
            .map(|v| {
                let text = history::read(&d, &v.id).unwrap_or_default();
                let bars = text.lines().filter(|l| l.starts_with("bar")).count();
                let mut out = serde_json::to_value(&v).unwrap_or_else(|_| json!({}));
                merge(
                    &mut out,
                    json!({ "bars": bars, "current": text == current }),
                );
                out
            })
            .collect(),
    ))
}

async fn get_version(
    State(s): State<Shared>,
    UrlPath((id, version)): UrlPath<(String, String)>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    let v =
        history::Version::parse(&version).ok_or_else(|| ApiError::not_found("no such version"))?;
    let text = history::read(&d, &v.id).ok_or_else(|| ApiError::not_found("no such version"))?;
    let mut out = serde_json::to_value(&v).map_err(ApiError::internal)?;
    merge(&mut out, json!({ "text": text }));
    Ok(Json(out))
}

/// Make an old version the current tab (the current one is kept in the history).
async fn restore_version(
    State(s): State<Shared>,
    UrlPath((id, version)): UrlPath<(String, String)>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    if s.song_status(&id, Status::Running) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "The video is being processed, try again when it's done".into(),
        ));
    }
    let text = history::read(&d, &version).ok_or_else(|| ApiError::not_found("no such version"))?;
    history::backup(&d).map_err(ApiError::internal)?;
    history::record(&d, &text, history::Kind::Restore).map_err(ApiError::internal)?;
    // the newer reading was looked at
    clear_newer_reading(&d)?;
    learn_from(&s.work, &d, &text).await;
    let error = build(d.clone(), text.clone()).await?;
    Ok(Json(
        json!({ "error": error, "preview": preview(&d), "tab": text }),
    ))
}

#[derive(Deserialize)]
struct MetaIn {
    title: String,
    #[serde(default)]
    music: String,
    #[serde(default)]
    arranged: String,
    #[serde(default)]
    tempo: Option<u32>,
    #[serde(default)]
    time: String,
    #[serde(default)]
    tuning: String,
    #[serde(default)]
    capo: u32,
}

async fn save_meta(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<MetaIn>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    let mut meta = pipeline::load_meta(&d);
    meta.title = body.title;
    meta.music = body.music;
    meta.arranged = body.arranged;
    meta.tempo = body.tempo.filter(|&t| t > 0);
    meta.time = body.time.trim().to_string();
    meta.tuning = body.tuning.trim().to_string();
    meta.capo = body.capo;
    if meta.added == 0 {
        meta.added = added_fallback(&d);
    }
    pipeline::write_meta(&d, &meta).map_err(ApiError::internal)?;
    let text = read_text(&d.join("tab.txt"));
    let error = build(d, text).await?;
    Ok(Json(json!({ "error": error })))
}

#[derive(Deserialize)]
struct LibraryIn {
    #[serde(default)]
    favorite: bool,
    #[serde(default)]
    tags: Vec<String>,
}

/// Tags as stored: trimmed, inner whitespace collapsed, no empty ones, no duplicates
/// (case-insensitive, first spelling kept), in the given order.
fn clean_tags(tags: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if !t.is_empty() && !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
            out.push(t);
        }
    }
    out
}

/// Favorite and tags: library-only, the sheet isn't rebuilt.
async fn save_library(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<LibraryIn>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    let mut meta = pipeline::load_meta(&d);
    meta.favorite = body.favorite;
    meta.tags = clean_tags(body.tags);
    if meta.added == 0 {
        meta.added = added_fallback(&d);
    }
    pipeline::write_meta(&d, &meta).map_err(ApiError::internal)?;
    Ok(Json(
        json!({ "favorite": meta.favorite, "tags": meta.tags }),
    ))
}

#[derive(Deserialize)]
struct CheckedIn {
    bar: i64,
    event: usize,
    note: usize,
    fret: u32,
    string: u8,
    #[serde(default)]
    dead: bool,
    #[serde(default = "yes")]
    checked: bool,
}

fn yes() -> bool {
    true
}

/// Mark a note of `confidence.json` as checked (or not) by the user. The note must
/// still be the one read (`fret`/`string`), else 404.
async fn save_checked(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<CheckedIn>,
) -> ApiResult<Json<Value>> {
    let path = s.song_dir(&id)?.join("confidence.json");
    let mut conf: Confidence = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| ApiError::not_found("no confidence data"))?;
    let note = conf
        .notes
        .iter_mut()
        .find(|n| {
            (n.bar, n.event, n.note, n.fret, n.string, n.dead)
                == (
                    body.bar,
                    body.event,
                    body.note,
                    body.fret,
                    body.string,
                    body.dead,
                )
        })
        .ok_or_else(|| ApiError::not_found("no such note"))?;
    note.checked = body.checked;
    let text = serde_json::to_string(&conf).map_err(ApiError::internal)?;
    std::fs::write(&path, text).map_err(ApiError::internal)?;
    Ok(Json(json!({ "checked": body.checked })))
}

fn clear_newer_reading(d: &Path) -> ApiResult<()> {
    let mut meta = pipeline::load_meta(d);
    if meta.newer_reading.take().is_some() {
        pipeline::write_meta(d, &meta).map_err(ApiError::internal)?;
    }
    Ok(())
}

/// Dismiss the notice of a newer reading of the video (the tab stays as it is).
async fn dismiss_reading(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Json<Value>> {
    clear_newer_reading(&s.song_dir(&id)?)?;
    Ok(Json(json!({})))
}

async fn delete_song(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    std::fs::remove_dir_all(d).map_err(ApiError::internal)?;
    Ok(Json(json!({})))
}

fn file_response(path: &Path, extra: &[(header::HeaderName, String)]) -> ApiResult<Response> {
    let bytes = std::fs::read(path).map_err(|_| ApiError::not_found("Not Found"))?;
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let mut res = ([(header::CONTENT_TYPE, mime.to_string())], bytes).into_response();
    for (k, v) in extra {
        if let Ok(v) = v.parse() {
            res.headers_mut().insert(k, v);
        }
    }
    Ok(res)
}

async fn download_pdf(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Response> {
    let d = s.song_dir(&id)?;
    let pdf = d.join("song.pdf");
    if !pdf.exists() {
        return Err(ApiError::not_found("no PDF yet"));
    }
    let filename = pipeline::pdf_name(&pipeline::load_meta(&d));
    file_response(
        &pdf,
        &[(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename.replace('"', "")),
        )],
    )
}

async fn files(
    State(s): State<Shared>,
    UrlPath((id, path)): UrlPath<(String, String)>,
) -> ApiResult<Response> {
    let d = s.song_dir(&id)?;
    let f = d
        .join(&path)
        .canonicalize()
        .map_err(|_| ApiError::not_found("Not Found"))?;
    if !f.starts_with(&d) || f == d || !f.is_file() {
        return Err(ApiError::not_found("Not Found"));
    }
    file_response(&f, &[(header::CACHE_CONTROL, "no-cache".into())])
}

// ---------------------------------------------------------------- backup

/// Largest archive accepted by `/api/import`.
const IMPORT_LIMIT: usize = 1 << 30;

async fn zip_response(dirs: Vec<PathBuf>, filename: &str) -> ApiResult<Response> {
    let bytes = tokio::task::spawn_blocking(move || backup::export(&dirs))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", filename.replace('"', "")),
            ),
        ],
        bytes,
    )
        .into_response())
}

async fn export_song(State(s): State<Shared>, UrlPath(id): UrlPath<String>) -> ApiResult<Response> {
    let d = s.song_dir(&id)?;
    zip_response(vec![d], &format!("{id}.zip")).await
}

async fn export_library(State(s): State<Shared>) -> ApiResult<Response> {
    let dirs = backup::library(&s.work).map_err(ApiError::internal)?;
    zip_response(dirs, "video-to-tab-library.zip").await
}

#[derive(Deserialize)]
struct ImportQuery {
    #[serde(default)]
    replace: bool,
}

async fn import(
    State(s): State<Shared>,
    Query(q): Query<ImportQuery>,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    let done = tokio::task::spawn_blocking(move || {
        backup::import(&s.work, &body, q.replace, |id| {
            s.song_status(id, Status::Running) || s.song_status(id, Status::Queued)
        })
    })
    .await
    .map_err(ApiError::internal)??;
    Ok(Json(
        json!({ "imported": done.imported, "skipped": done.skipped }),
    ))
}

// ---------------------------------------------------------------- jobs

#[derive(Deserialize)]
struct JobIn {
    #[serde(default)]
    url: String,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    force: bool,
    /// For a video URL that is also in a playlist (`watch?v=...&list=...`): queue the
    /// whole playlist rather than the video. Playlist-only URLs are always expanded.
    #[serde(default)]
    playlist: bool,
}

fn new_job_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default(),
    );
    format!("{:08x}", h.finish() as u32)
}

/// A video to queue: `(url, id, title)`.
type Wanted = (String, String, String);

/// The videos behind the submitted URLs, playlists expanded (blocking: asks yt-dlp).
fn resolve(inputs: &[String], expand: bool) -> ApiResult<Vec<Wanted>> {
    let bad = |u: &str| {
        ApiError(
            StatusCode::BAD_REQUEST,
            format!("That doesn't look like a YouTube video or playlist URL: {u}"),
        )
    };
    // check them all before the slow part
    for u in inputs {
        if download::video_id(u).is_none() && download::playlist_id(u).is_none() {
            return Err(bad(u.as_str()));
        }
    }
    let mut out = Vec::new();
    for u in inputs {
        let id = download::video_id(u);
        if download::playlist_id(u).is_some() && (expand || id.is_none()) {
            let entries = download::playlist(u).map_err(|e| {
                ApiError(
                    StatusCode::BAD_GATEWAY,
                    format!("Could not read the playlist: {e}"),
                )
            })?;
            if entries.is_empty() {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    format!("No videos in that playlist: {u}"),
                ));
            }
            out.extend(entries.into_iter().map(|e| {
                let url = format!("https://www.youtube.com/watch?v={}", e.id);
                (url, e.id, e.title)
            }));
        } else if let Some(id) = id {
            out.push((u.clone(), id, String::new()));
        } else {
            return Err(bad(u.as_str()));
        }
    }
    Ok(out)
}

async fn start(State(s): State<Shared>, Json(body): Json<JobIn>) -> ApiResult<Json<Value>> {
    let (force, expand) = (body.force, body.playlist);
    let inputs: Vec<String> = std::iter::once(body.url)
        .chain(body.urls)
        .flat_map(|u| u.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .collect();
    if inputs.is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "No URL given".into()));
    }
    let wanted = tokio::task::spawn_blocking(move || resolve(&inputs, expand))
        .await
        .map_err(ApiError::internal)??;

    let mut jobs = s.jobs.lock().unwrap();
    let mut out = Vec::new();
    for (url, song_id, title) in wanted {
        if let Some(j) = jobs.iter().find(|j| j.song_id == song_id && j.active()) {
            out.push(json!({ "job": j.id, "song": song_id }));
            continue;
        }
        if !force && s.work.join(&song_id).join("song.pdf").exists() {
            out.push(json!({ "job": null, "song": song_id }));
            continue;
        }
        let job = Job::new(url, song_id.clone(), title, false);
        jobs.push(job.clone());
        s.queue
            .send(Work::Job(job.clone()))
            .map_err(ApiError::internal)?;
        out.push(json!({ "job": job.id, "song": song_id }));
    }
    Ok(Json(json!({ "jobs": out })))
}

/// Runs the queued jobs, one at a time, in order; when none waits, updates a song made
/// by an older pipeline version, if any (see [`next_update`]).
fn worker(rx: mpsc::Receiver<Work>, state: Weak<AppState>, engine: &str) {
    let mut queued = VecDeque::new();
    // songs whose update was tried in this session
    let mut tried = HashSet::new();
    loop {
        while let Ok(w) = rx.try_recv() {
            if let Work::Job(j) = w {
                queued.push_back(j);
            }
        }
        let next = queued.pop_front().or_else(|| {
            let state = state.upgrade()?;
            next_update(&state, &mut tried)
        });
        let Some(job) = next else {
            // nothing to do: wait (no reference to the state is held, so dropping the
            // router ends this)
            match rx.recv() {
                Ok(Work::Job(j)) => queued.push_back(j),
                Ok(Work::Wake) => {}
                Err(_) => return,
            }
            continue;
        };
        let Some(work) = state.upgrade().map(|s| s.work.clone()) else {
            return;
        };
        run_job(&job, &work, engine);
        if job.update && job.status() == Status::Done {
            // done in the background: nothing to look at in the queue
            if let Some(s) = state.upgrade() {
                s.jobs.lock().unwrap().retain(|j| j.id != job.id);
            }
        }
    }
}

fn run_job(job: &Arc<Job>, work: &Path, engine: &str) {
    if !job.begin() {
        return; // cancelled
    }
    let recorder = Mutex::new(joblog::Recorder::new(&job.url));
    let run = || -> Result<PathBuf, String> {
        let ocr = ocr::engine(engine).map_err(|e| e.to_string())?;
        let mut emit = |e: vtt_events::Event| {
            recorder.lock().unwrap().observe(&e);
            job.emit(serde_json::to_value(e).unwrap_or(Value::Null))
        };
        let opts = pipeline::Options { update: job.update };
        pipeline::run_with(&job.url, work, ocr.as_ref(), opts, &mut emit).map_err(|e| e.to_string())
    };
    // a panic must not stop the queue
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
        .unwrap_or_else(|_| Err("internal error (panic), see the server log".into()));
    let recorder = recorder.into_inner().unwrap_or_else(|p| p.into_inner());
    let error = result.as_ref().err().map(|e| errors::explain(e).message);
    if let Err(e) = joblog::append(work, &recorder.finish(error)) {
        tracing::warn!("could not record the job: {e}");
    }
    match result {
        Ok(_) => {
            job.emit(json!({ "stage": "done" }));
            job.finish(Status::Done);
        }
        Err(e) => {
            tracing::error!("job for {}: {e}", job.url);
            let explained = errors::explain(&e);
            *job.error.lock().unwrap() = Some(explained.message.clone());
            job.emit(json!({
                "stage": "error",
                "error": explained.message,
                "hint": explained.hint,
                "details": explained.details,
            }));
            job.finish(Status::Error);
        }
    }
}

// ---------------------------------------------------------------- automatic updates

/// `<work>/settings.json`: server settings changed from the UI.
#[derive(Serialize, Deserialize)]
struct Settings {
    /// Update songs made by an older pipeline version.
    #[serde(default = "yes")]
    auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { auto_update: true }
    }
}

const SETTINGS: &str = "settings.json";

fn load_settings(work: &Path) -> Settings {
    std::fs::read_to_string(work.join(SETTINGS))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Songs made by another pipeline version that can be updated (their video is kept;
/// those without one would have to be downloaded again, they're left alone), not
/// already failed with this version: `(id, url, title)`, favorites first, then the most
/// recently added.
fn outdated(work: &Path) -> Vec<(String, String, String)> {
    let mut songs: Vec<_> = std::fs::read_dir(work)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|d| d.join("meta.json").is_file() && d.join("info.json").is_file())
        .filter(|d| {
            std::fs::read_dir(d)
                .into_iter()
                .flatten()
                .flatten()
                .any(|f| {
                    f.file_name()
                        .to_str()
                        .is_some_and(|n| n.starts_with("video."))
                })
        })
        .filter_map(|d| {
            let meta = pipeline::load_meta(&d);
            let current = vtt_pipeline::PIPELINE_VERSION;
            (meta.pipeline != current && meta.update_failed != current).then_some((name(&d), meta))
        })
        .collect();
    songs.sort_by_key(|(_, m)| (std::cmp::Reverse(m.favorite), std::cmp::Reverse(m.added)));
    songs
        .into_iter()
        .map(|(id, m)| {
            let url = format!("https://www.youtube.com/watch?v={id}");
            (id, url, m.title)
        })
        .collect()
}

/// The next song to update as a running job (added to the queue list), if updates are
/// on and one is left that wasn't tried yet and has no job of its own.
fn next_update(s: &AppState, tried: &mut HashSet<String>) -> Option<Arc<Job>> {
    if !*s.updates.lock().unwrap() {
        return None;
    }
    let (url, id, title) = outdated(&s.work).into_iter().find_map(|(id, url, title)| {
        let busy = s.song_status(&id, Status::Queued) || s.song_status(&id, Status::Running);
        (!busy && !tried.contains(&id)).then_some((url, id, title))
    })?;
    tried.insert(id.clone());
    tracing::info!(
        "updating {id} to pipeline version {}",
        vtt_pipeline::PIPELINE_VERSION
    );
    let job = Job::new(url, id, title, true);
    s.jobs.lock().unwrap().push(job.clone());
    Some(job)
}

fn updates_report(s: &AppState) -> Value {
    let work = s.work.clone();
    let pending = outdated(&work)
        .iter()
        .filter(|(id, ..)| !s.song_status(id, Status::Running))
        .count();
    json!({
        "enabled": *s.updates.lock().unwrap(),
        "locked": s.updates_locked,
        "version": vtt_pipeline::PIPELINE_VERSION,
        "pending": pending,
    })
}

async fn get_updates(State(s): State<Shared>) -> ApiResult<Json<Value>> {
    tokio::task::spawn_blocking(move || Json(updates_report(&s)))
        .await
        .map_err(ApiError::internal)
}

#[derive(Deserialize)]
struct UpdatesIn {
    enabled: bool,
}

async fn set_updates(
    State(s): State<Shared>,
    Json(body): Json<UpdatesIn>,
) -> ApiResult<Json<Value>> {
    if body.enabled && s.updates_locked {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Automatic updates are turned off on the server (VTT_AUTO_UPDATE)".into(),
        ));
    }
    let settings = Settings {
        auto_update: body.enabled,
    };
    let text = serde_json::to_string_pretty(&settings).map_err(ApiError::internal)?;
    std::fs::write(s.work.join(SETTINGS), text).map_err(ApiError::internal)?;
    *s.updates.lock().unwrap() = body.enabled;
    if body.enabled {
        let _ = s.queue.send(Work::Wake);
    }
    get_updates(State(s)).await
}

async fn list_jobs(State(s): State<Shared>) -> Json<Vec<Value>> {
    Json(s.jobs.lock().unwrap().iter().map(|j| j.summary()).collect())
}

/// Cancel a queued job, or forget a finished one.
async fn remove_job(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Json<Value>> {
    let job = s.job(&id)?;
    if job.cancel() {
        return Ok(Json(json!({})));
    }
    if job.status() == Status::Running {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "That job is running; it can't be stopped".into(),
        ));
    }
    s.jobs.lock().unwrap().retain(|j| j.id != id);
    Ok(Json(json!({})))
}

/// Forget the finished jobs.
async fn clear_jobs(State(s): State<Shared>) -> Json<Value> {
    s.jobs.lock().unwrap().retain(|j| j.active());
    Json(json!({}))
}

async fn events(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Sse<impl Stream<Item = Result<SseEvent, Infallible>>>> {
    let job = s.job(&id)?;
    // subscribed before reading the events: no wake-up can be missed
    let rx = job.changed.subscribe();
    let stream = stream::unfold((job, rx, 0usize), |(job, mut rx, sent)| async move {
        loop {
            let next = job.events.lock().unwrap().get(sent).cloned();
            if let Some(e) = next {
                let event = SseEvent::default().data(e.to_string());
                return Some((Ok(event), (job, rx, sent + 1)));
            }
            if !job.active() {
                // events are pushed before `done` is set: re-check once
                if job.events.lock().unwrap().len() <= sent {
                    return None;
                }
                continue;
            }
            if rx.changed().await.is_err() {
                return None;
            }
        }
    });
    Ok(Sse::new(stream))
}

// ---------------------------------------------------------------- health

/// Recent pipeline runs shown with the health report.
const RECENT_JOBS: usize = 20;

#[derive(Serialize)]
struct HealthReport {
    #[serde(flatten)]
    health: health::Health,
    recent_jobs: Vec<joblog::JobRecord>,
}

/// Always 200: the overall state is in `status` ("ok" / "degraded").
async fn health_check(State(s): State<Shared>) -> ApiResult<Json<HealthReport>> {
    let (ocr, work) = (s.ocr.clone(), s.work.clone());
    let report = tokio::task::spawn_blocking(move || HealthReport {
        health: health::check(&ocr),
        recent_jobs: joblog::recent(&work, RECENT_JOBS),
    })
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(report))
}

// ---------------------------------------------------------------- version

/// A commit: full sha, subject line, committer date (ISO 8601).
#[derive(Serialize, serde::Deserialize, Clone)]
struct Commit {
    sha: String,
    subject: String,
    date: String,
}

/// What `GET /api/version` returns: the commit this server was built from and, when
/// it runs as the local always-on instance, the deploy watcher's view of `master`
/// (written by `deploy/local/deploy.sh` into the file `VTT_DEPLOY_STATUS` names).
#[derive(Serialize)]
struct VersionReport {
    commit: Option<Commit>,
    /// Built from a checkout with uncommitted changes.
    dirty: bool,
    deploy: Option<serde_json::Value>,
}

fn build_commit() -> Option<Commit> {
    let sha = env!("VTT_BUILD_COMMIT");
    (!sha.is_empty()).then(|| Commit {
        sha: sha.to_string(),
        subject: env!("VTT_BUILD_SUBJECT").to_string(),
        date: env!("VTT_BUILD_DATE").to_string(),
    })
}

async fn version() -> Json<VersionReport> {
    let deploy = std::env::var_os("VTT_DEPLOY_STATUS")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok());
    Json(VersionReport {
        commit: build_commit(),
        dirty: env!("VTT_BUILD_DIRTY") == "true",
        deploy,
    })
}

// ---------------------------------------------------------------- front-end

async fn static_file(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match WEB.get_file(path) {
        Some(f) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            ([(header::CONTENT_TYPE, mime.to_string())], f.contents()).into_response()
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
