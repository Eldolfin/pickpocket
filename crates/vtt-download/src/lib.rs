//! Step 1: download a YouTube video with the `yt-dlp` program.
//!
//! YouTube breaks pure-Rust downloaders every few months while yt-dlp is fixed within
//! days, so it stays a process boundary. The binary is looked up in this order:
//! `$VTT_YTDLP`, `yt-dlp` on the PATH, a copy in the cache directory, and as a last
//! resort the official standalone release is fetched into the cache directory (with
//! `curl`). YouTube's JavaScript challenges need a JS runtime (deno) for yt-dlp.
//!
//! Re-running is cheap and offline: an `info.json` next to the video is reused (YouTube
//! rate-limits repeated requests).
//!
//! The channel (name, URL, avatar) is recorded too, for the library. The avatar isn't
//! part of a video's metadata: it comes from a second, metadata-only yt-dlp call on the
//! channel page, best effort (an empty string when it fails).
//!
//! So are the video's YouTube numbers and texts (views, likes, description, chapters...,
//! see [`YouTube`]) and its top comments (`comments.json`). The comments come from a
//! second yt-dlp call run in the background next to the download, capped in time: it
//! never fails or holds up a job. A cached video gets them again (in the background too)
//! when they are missing or over a day old.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// How many top comments are kept.
pub const MAX_COMMENTS: usize = 20;
/// Longest a background metadata/comments request may run.
const FETCH_TIMEOUT: Duration = Duration::from_secs(60);
/// Age after which a cached video's YouTube data is read again on a re-run.
const REFRESH_AFTER: u64 = 24 * 3600;

/// A video's YouTube data, from its yt-dlp metadata (kept in `info.json`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct YouTube {
    pub views: Option<u64>,
    pub likes: Option<u64>,
    /// Number of comments on the video.
    pub comments: Option<u64>,
    /// Channel subscribers.
    pub followers: Option<u64>,
    /// Upload date, `YYYY-MM-DD` ("" if unknown).
    pub uploaded: String,
    pub description: String,
    pub chapters: Vec<Chapter>,
    /// When this was read (Unix seconds).
    pub fetched: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chapter {
    /// Start, in seconds.
    pub start: f64,
    pub title: String,
}

/// A top-level comment (`comments.json` is a list of them, top first).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Comment {
    pub author: String,
    pub text: String,
    pub likes: u64,
    /// When it was posted (Unix seconds), if known.
    pub time: Option<i64>,
    /// Pinned by the uploader.
    pub pinned: bool,
    /// Hearted by the uploader.
    pub hearted: bool,
}

/// The YouTube data in a yt-dlp info dict.
pub fn youtube_of(info: &serde_json::Value) -> YouTube {
    let n = |k: &str| info[k].as_u64();
    let uploaded = info["upload_date"]
        .as_str()
        .filter(|d| d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()))
        .map(|d| format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..]))
        .unwrap_or_default();
    let chapters = info["chapters"]
        .as_array()
        .map(|cs| {
            cs.iter()
                .map(|c| Chapter {
                    start: c["start_time"].as_f64().unwrap_or(0.0),
                    title: c["title"].as_str().unwrap_or_default().to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    YouTube {
        views: n("view_count"),
        likes: n("like_count"),
        comments: n("comment_count"),
        followers: n("channel_follower_count"),
        uploaded,
        description: info["description"].as_str().unwrap_or_default().to_string(),
        chapters,
        fetched: unix_now(),
    }
}

/// The top-level comments of a yt-dlp info dict (fetched with `--write-comments`), in
/// its order (top first), at most [`MAX_COMMENTS`].
pub fn comments_of(info: &serde_json::Value) -> Vec<Comment> {
    info["comments"]
        .as_array()
        .map(|cs| {
            cs.iter()
                .filter(|c| c["parent"].as_str().is_none_or(|p| p == "root"))
                .map(|c| Comment {
                    author: c["author"].as_str().unwrap_or_default().to_string(),
                    text: c["text"].as_str().unwrap_or_default().to_string(),
                    likes: c["like_count"].as_u64().unwrap_or(0),
                    time: c["timestamp"].as_i64(),
                    pinned: c["is_pinned"].as_bool().unwrap_or(false),
                    hearted: c["is_favorited"].as_bool().unwrap_or(false),
                })
                .filter(|c| !c.text.trim().is_empty())
                .take(MAX_COMMENTS)
                .collect()
        })
        .unwrap_or_default()
}

/// The YouTube data of a song folder (from its `info.json`), if recorded.
pub fn read_youtube(dir: &Path) -> Option<YouTube> {
    let mut info: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("info.json")).ok()?).ok()?;
    serde_json::from_value(info.get_mut("youtube")?.take()).ok()
}

/// The top comments of a song folder (`comments.json`, empty when missing).
pub fn read_comments(dir: &Path) -> Vec<Comment> {
    std::fs::read_to_string(dir.join("comments.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Write a file through a temporary one, so readers never see half of it, giving it
/// modification time `mtime` if set.
fn write_atomic(
    path: &Path,
    text: &str,
    mtime: Option<std::time::SystemTime>,
) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    if let Some(t) = mtime {
        std::fs::File::options()
            .write(true)
            .open(&tmp)?
            .set_modified(t)?;
    }
    std::fs::rename(&tmp, path)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DownloadedVideo {
    pub id: String,
    pub title: String,
    pub uploader: String,
    /// Channel name (usually the same as `uploader`).
    pub channel: String,
    pub channel_url: String,
    /// URL of the channel's avatar image ("" if unknown).
    pub avatar: String,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub path: PathBuf,
}

/// `info.json`: the video's metadata, cached next to it.
#[derive(Debug, Serialize, Deserialize)]
struct CachedInfo {
    id: String,
    title: String,
    uploader: String,
    #[serde(default)]
    channel: String,
    #[serde(default)]
    channel_url: String,
    #[serde(default)]
    avatar: String,
    duration: f64,
    width: u32,
    height: u32,
    file: String,
    /// Missing in videos cached before it was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    youtube: Option<YouTube>,
}

impl CachedInfo {
    fn of(video: &DownloadedVideo, youtube: Option<YouTube>) -> Self {
        Self {
            id: video.id.clone(),
            title: video.title.clone(),
            uploader: video.uploader.clone(),
            channel: video.channel.clone(),
            channel_url: video.channel_url.clone(),
            avatar: video.avatar.clone(),
            duration: video.duration,
            width: video.width,
            height: video.height,
            file: video
                .path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default(),
            youtube,
        }
    }

    /// Write `info.json`, keeping its date if it exists: it stands for when the song
    /// was first added.
    fn write(&self, dir: &Path) -> std::io::Result<()> {
        let path = dir.join("info.json");
        let mtime = path.metadata().and_then(|m| m.modified()).ok();
        write_atomic(
            &path,
            &serde_json::to_string_pretty(self).expect("json"),
            mtime,
        )
    }
}

fn read_info(dir: &Path) -> Option<CachedInfo> {
    serde_json::from_str(&std::fs::read_to_string(dir.join("info.json")).ok()?).ok()
}

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("yt-dlp not found and could not be fetched: {0}")]
    NoYtDlp(String),
    #[error("yt-dlp failed: {0}")]
    Failed(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// The 11-character YouTube id in a URL (or the id itself).
pub fn video_id(url: &str) -> Option<String> {
    static ID: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?:v=|youtu\.be/|shorts/|embed/)([\w-]{11})").expect("regex")
    });
    static BARE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^[\w-]{11}$").expect("regex"));
    if let Some(c) = ID.captures(url) {
        return Some(c[1].to_string());
    }
    BARE.is_match(url).then(|| url.to_string())
}

/// The playlist id (`list=` parameter) of a URL, if any.
pub fn playlist_id(url: &str) -> Option<String> {
    static LIST: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"[?&]list=([\w-]+)").expect("regex"));
    LIST.captures(url).map(|c| c[1].to_string())
}

/// A video of a playlist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaylistEntry {
    pub id: String,
    pub title: String,
}

/// The videos of a playlist URL, in order (one quick yt-dlp request, nothing
/// downloaded). Private and deleted videos are left out.
pub fn playlist(url: &str) -> Result<Vec<PlaylistEntry>, DownloadError> {
    static BARE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^[\w-]{11}$").expect("regex"));
    let out = yt_dlp()?
        .args(["--flat-playlist", "--yes-playlist", "--ignore-errors"])
        .args(["--print", "%(id)s\t%(title)s"])
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| DownloadError::NoYtDlp(e.to_string()))?;
    let entries: Vec<PlaylistEntry> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let (id, title) = line.split_once('\t').unwrap_or((line, ""));
            let id = id.trim();
            let title = if title == "NA" { "" } else { title.trim() };
            (BARE.is_match(id) && !matches!(title, "[Private video]" | "[Deleted video]")).then(
                || PlaylistEntry {
                    id: id.to_string(),
                    title: title.to_string(),
                },
            )
        })
        .collect();
    if entries.is_empty() && !out.status.success() {
        return Err(DownloadError::Failed(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    Ok(entries)
}

fn cached(work: &Path) -> Option<(DownloadedVideo, Option<YouTube>)> {
    let info = read_info(work)?;
    let video = DownloadedVideo {
        id: info.id,
        title: info.title,
        uploader: info.uploader,
        channel: info.channel,
        channel_url: info.channel_url,
        avatar: info.avatar,
        duration: info.duration,
        width: info.width,
        height: info.height,
        path: work.join(&info.file),
    };
    video.path.exists().then_some((video, info.youtube))
}

/// Download the video (no audio needed) at up to `max_height`p into
/// `out_dir/<id>/video.<ext>`. Higher resolution matters: tab digits are small.
pub fn download(
    url: &str,
    out_dir: &Path,
    max_height: u32,
    on_progress: &mut dyn FnMut(f64),
) -> Result<DownloadedVideo, DownloadError> {
    std::fs::create_dir_all(out_dir)?;
    if let Some((mut v, youtube)) = video_id(url).and_then(|id| cached(&out_dir.join(id))) {
        if v.channel_url.is_empty() {
            // cached before channels were recorded: look them up once
            backfill_channel(url, &mut v);
        }
        if youtube.is_none_or(|y| unix_now().saturating_sub(y.fetched) > REFRESH_AFTER)
            && let Some(dir) = v.path.parent()
        {
            refresh_youtube(url, dir);
        }
        return Ok(v);
    }
    if let Some(id) = video_id(url) {
        let dir = out_dir.join(id);
        std::fs::create_dir_all(&dir)?;
        fetch_comments(url, &dir);
    }
    let format = format!(
        "bestvideo[height<={max_height}][ext=mp4]/bestvideo[height<={max_height}]/best[height<={max_height}]/best"
    );
    let template = out_dir.join("%(id)s").join("video.%(ext)s");
    let mut child = yt_dlp()?
        .args(["-f", &format, "--no-playlist", "-j", "--no-simulate", "--newline", "--progress"])
        .args(["--progress-template", "download:VTT-PROGRESS %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s"])
        .arg("-o")
        .arg(&template)
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| DownloadError::NoYtDlp(e.to_string()))?;
    let mut info: Option<serde_json::Value> = None;
    for line in BufReader::new(child.stdout.take().expect("stdout")).lines() {
        let line = line?;
        if let Some(p) = line.strip_prefix("VTT-PROGRESS ") {
            let v: Vec<Option<f64>> = p.split(' ').map(|x| x.parse().ok()).collect();
            if let (Some(Some(done)), Some(total)) = (
                v.first(),
                v.get(1).copied().flatten().or(v.get(2).copied().flatten()),
            ) && total > 0.0
            {
                on_progress(done / total);
            }
        } else if line.starts_with('{') {
            info = serde_json::from_str(&line).ok();
        }
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(DownloadError::Failed(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    let info = info.ok_or_else(|| DownloadError::Failed("no video info printed".into()))?;
    let s = |k: &str| info[k].as_str().unwrap_or_default().to_string();
    let file = info["_filename"]
        .as_str()
        .or(info["filename"].as_str())
        .map(PathBuf::from)
        .ok_or_else(|| DownloadError::Failed("no file name in video info".into()))?;
    let (channel, channel_url) = channel_of(&info);
    let avatar = channel_avatar(&channel_url);
    let video = DownloadedVideo {
        id: s("id"),
        title: s("title"),
        uploader: s("uploader"),
        channel,
        channel_url,
        avatar,
        duration: info["duration"].as_f64().unwrap_or(0.0),
        width: info["width"].as_u64().unwrap_or(0) as u32,
        height: info["height"].as_u64().unwrap_or(0) as u32,
        path: file.clone(),
    };
    if let Some(dir) = file.parent() {
        CachedInfo::of(&video, Some(youtube_of(&info))).write(dir)?;
    }
    Ok(video)
}

/// Download the audio track alone into `dir/audio.<ext>` (the smallest format: it's
/// only used to find note onsets, then deleted). Returns the file.
pub fn download_audio(url: &str, dir: &Path) -> Result<PathBuf, DownloadError> {
    std::fs::create_dir_all(dir)?;
    let out = yt_dlp()?
        .args(["-f", "worstaudio/worst", "--no-playlist", "--no-progress"])
        .args(["--no-simulate", "--print", "after_move:filepath"])
        .arg("-o")
        .arg(dir.join("audio.%(ext)s"))
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| DownloadError::NoYtDlp(e.to_string()))?;
    if !out.status.success() {
        return Err(DownloadError::Failed(
            String::from_utf8_lossy(&out.stderr).trim().to_string(),
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout
        .lines()
        .rev()
        .map(|l| PathBuf::from(l.trim()))
        .find(|p| p.is_file())
        .ok_or_else(|| DownloadError::Failed("no audio file written".into()))
}

/// Channel name and URL from a video's yt-dlp metadata.
fn channel_of(info: &serde_json::Value) -> (String, String) {
    let first = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| info[*k].as_str().filter(|v| !v.is_empty()))
            .unwrap_or_default()
            .to_string()
    };
    (
        first(&["channel", "uploader"]),
        first(&["channel_url", "uploader_url"]),
    )
}

/// The avatar of a YouTube channel, from its page's metadata (no video is listed);
/// "" when unavailable.
pub fn channel_avatar(channel_url: &str) -> String {
    if channel_url.is_empty() {
        return String::new();
    }
    let out = yt_dlp().ok().and_then(|mut c| {
        c.args(["-J", "--flat-playlist", "--playlist-items", "0"])
            .args(["--socket-timeout", "15", "--no-warnings"])
            .arg(channel_url)
            .stderr(Stdio::null())
            .output()
            .ok()
    });
    let Some(out) = out.filter(|o| o.status.success()) else {
        tracing::warn!("could not read the channel page {channel_url}");
        return String::new();
    };
    serde_json::from_slice::<serde_json::Value>(&out.stdout)
        .ok()
        .and_then(|info| avatar_of(&info))
        .unwrap_or_default()
}

/// The avatar among a channel's yt-dlp `thumbnails`, resized for display.
fn avatar_of(info: &serde_json::Value) -> Option<String> {
    let url = info["thumbnails"]
        .as_array()?
        .iter()
        .find(|t| t["id"].as_str() == Some("avatar_uncropped"))?["url"]
        .as_str()?;
    // the uncropped avatar is full size (`=s0`): ask for a small square instead
    Some(match url.strip_suffix("=s0") {
        Some(base) => format!("{base}=s176-c-k-c0x00ffffff-no-rj"),
        None => url.to_string(),
    })
}

/// Fill in the channel of a video cached without one (metadata only, best effort) and
/// update its `info.json`.
fn backfill_channel(url: &str, video: &mut DownloadedVideo) {
    let out = yt_dlp().ok().and_then(|mut c| {
        c.args(["-j", "--skip-download", "--no-playlist", "--no-warnings"])
            .args(["--socket-timeout", "15"])
            .arg(url)
            .stderr(Stdio::null())
            .output()
            .ok()
    });
    let Some(info) = out
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
    else {
        tracing::warn!("could not look up the channel of {url}");
        return;
    };
    let (channel, channel_url) = channel_of(&info);
    if channel_url.is_empty() {
        return;
    }
    video.avatar = channel_avatar(&channel_url);
    video.channel = channel;
    video.channel_url = channel_url;
    if let Some(dir) = video.path.parent() {
        let youtube = read_info(dir).and_then(|i| i.youtube);
        if let Err(e) = CachedInfo::of(video, youtube).write(dir) {
            tracing::warn!("could not update info.json: {e}");
        }
    }
}

/// The yt-dlp info dict of a video, metadata only (with its top comments if
/// `comments`), or `None` when that fails or takes longer than [`FETCH_TIMEOUT`].
fn fetch_info(url: &str, comments: bool) -> Option<serde_json::Value> {
    use std::io::Read;
    let mut cmd = yt_dlp().ok()?;
    cmd.args(["-j", "--skip-download", "--no-playlist", "--no-warnings"])
        .args(["--socket-timeout", "15"]);
    if comments {
        // top-level comments only, sorted by top; a failure there still prints the rest
        let args =
            format!("youtube:max_comments={MAX_COMMENTS},{MAX_COMMENTS},0,0;comment_sort=top");
        cmd.args([
            "--write-comments",
            "--ignore-errors",
            "--extractor-args",
            &args,
        ]);
    }
    let mut child = cmd
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.read_to_end(&mut out);
        out
    });
    let deadline = Instant::now() + FETCH_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(250)),
            _ => {
                // the reader may stay blocked if a grandchild holds the pipe: leave it
                let _ = child.kill();
                let _ = child.wait();
                tracing::warn!("gave up reading the YouTube data of {url}");
                return None;
            }
        }
    }
    let out = reader.join().ok()?;
    serde_json::from_slice(&out).ok()
}

fn write_comments(dir: &Path, comments: &[Comment]) {
    let text = serde_json::to_string_pretty(comments).expect("json");
    if let Err(e) = write_atomic(&dir.join("comments.json"), &text, None) {
        tracing::warn!("could not write comments.json: {e}");
    }
}

/// Fetch the top comments of a video into `dir/comments.json`, in the background (best
/// effort: nothing is written when it fails).
fn fetch_comments(url: &str, dir: &Path) {
    let (url, dir) = (url.to_string(), dir.to_path_buf());
    std::thread::spawn(move || {
        if let Some(info) = fetch_info(&url, true) {
            write_comments(&dir, &comments_of(&info));
        }
    });
}

/// Read a cached video's YouTube data and top comments again, in the background, into
/// its `info.json` and `comments.json` (best effort).
fn refresh_youtube(url: &str, dir: &Path) {
    let (url, dir) = (url.to_string(), dir.to_path_buf());
    std::thread::spawn(move || {
        let Some(info) = fetch_info(&url, true) else {
            return;
        };
        if let Some(mut cached) = read_info(&dir) {
            cached.youtube = Some(youtube_of(&info));
            if let Err(e) = cached.write(&dir) {
                tracing::warn!("could not update info.json: {e}");
            }
        }
        if info["comments"].is_array() {
            write_comments(&dir, &comments_of(&info));
        }
    });
}

/// Cache directory for helper binaries (`~/.cache/pickpocket`, or the platform's).
pub fn cache_dir() -> PathBuf {
    let base = match std::env::var_os("XDG_CACHE_HOME") {
        Some(d) => PathBuf::from(d),
        None => {
            let home = std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .unwrap_or_default();
            PathBuf::from(home).join(".cache")
        }
    };
    migrated(&base)
}

/// `base/pickpocket`, after moving there the cache of the project's former name. The old
/// directory is used as it is if it can't be moved.
fn migrated(base: &Path) -> PathBuf {
    let (dir, old) = (base.join("pickpocket"), base.join("video-to-tab"));
    if !dir.exists()
        && old.is_dir()
        && let Err(e) = std::fs::rename(&old, &dir)
        && !dir.exists()
    {
        tracing::warn!("could not move {} to {}: {e}", old.display(), dir.display());
        return old;
    }
    dir
}

/// A program on the PATH.
pub fn on_path(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(&exe))
        .find(|p| p.is_file())
}

/// The yt-dlp binary that would be used, if there is one already (nothing is fetched):
/// `$VTT_YTDLP`, `yt-dlp` on the PATH, or a copy in the cache directory.
pub fn find_yt_dlp() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VTT_YTDLP") {
        return Some(PathBuf::from(p));
    }
    on_path("yt-dlp").or_else(|| {
        let cached = cache_dir().join(release_asset());
        cached.exists().then_some(cached)
    })
}

/// The name of yt-dlp's standalone release binary for this platform.
fn release_asset() -> &'static str {
    if cfg!(target_os = "macos") {
        "yt-dlp_macos"
    } else if cfg!(windows) {
        "yt-dlp.exe"
    } else if cfg!(target_arch = "aarch64") {
        "yt-dlp_linux_aarch64"
    } else {
        "yt-dlp_linux"
    }
}

/// A `Command` running yt-dlp (fetching it on first use if needed).
fn yt_dlp() -> Result<Command, DownloadError> {
    if let Some(p) = find_yt_dlp() {
        return Ok(Command::new(p));
    }
    let asset = release_asset();
    let dest = cache_dir().join(asset);
    if !dest.exists() {
        std::fs::create_dir_all(cache_dir())?;
        let url = format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{asset}");
        tracing::info!("fetching {url}");
        let tmp = dest.with_extension("part");
        let ok = Command::new("curl")
            .args(["-fsSL", "-o"])
            .arg(&tmp)
            .arg(&url)
            .status()
            .map_err(|e| DownloadError::NoYtDlp(format!("curl: {e}")))?
            .success();
        if !ok {
            return Err(DownloadError::NoYtDlp(format!("could not download {url}")));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&tmp, &dest)?;
    }
    Ok(Command::new(dest))
}

#[cfg(test)]
mod tests {
    use super::{avatar_of, channel_of, comments_of, playlist_id, video_id, youtube_of};
    use serde_json::json;

    #[test]
    fn youtube_data() {
        let info = json!({
            "view_count": 1234, "like_count": 56, "comment_count": 7,
            "channel_follower_count": 89000, "upload_date": "20240131",
            "description": "Tab: https://x\n1:23 solo",
            "chapters": [{"start_time": 0.0, "end_time": 83.0, "title": "Intro"},
                         {"start_time": 83.0, "end_time": 120.0, "title": "Solo"}]
        });
        let y = youtube_of(&info);
        assert_eq!(
            (y.views, y.likes, y.comments),
            (Some(1234), Some(56), Some(7))
        );
        assert_eq!(y.followers, Some(89000));
        assert_eq!(y.uploaded, "2024-01-31");
        assert_eq!(y.chapters.len(), 2);
        assert_eq!(y.chapters[1].title, "Solo");
        assert_eq!(y.chapters[1].start, 83.0);
        let y = youtube_of(&json!({"upload_date": "NA"}));
        assert_eq!((y.views, y.uploaded.as_str()), (None, ""));
        assert!(y.chapters.is_empty());
    }

    #[test]
    fn comments() {
        let info = json!({"comments": [
            {"author": "@a", "text": "great", "like_count": 10, "timestamp": 1700000000,
             "is_pinned": true, "parent": "root"},
            {"author": "@b", "text": "reply", "like_count": 3, "parent": "abc"},
            {"author": "@c", "text": "  ", "parent": "root"},
            {"author": "@d", "text": "thanks", "is_favorited": true, "parent": "root"}
        ]});
        let c = comments_of(&info);
        assert_eq!(c.len(), 2);
        assert_eq!(
            (c[0].author.as_str(), c[0].likes, c[0].pinned),
            ("@a", 10, true)
        );
        assert_eq!(c[0].time, Some(1700000000));
        assert!(c[1].hearted && c[1].time.is_none());
        assert!(comments_of(&json!({})).is_empty());
    }

    #[test]
    fn channel() {
        let info = json!({"uploader": "Me", "channel": "", "uploader_url": "https://y/@me"});
        assert_eq!(
            channel_of(&info),
            ("Me".to_string(), "https://y/@me".to_string())
        );
        let info = json!({"thumbnails": [
            {"id": "banner_uncropped", "url": "https://b=s0"},
            {"id": "avatar_uncropped", "url": "https://a=s0"}
        ]});
        assert_eq!(
            avatar_of(&info).as_deref(),
            Some("https://a=s176-c-k-c0x00ffffff-no-rj")
        );
        assert_eq!(avatar_of(&json!({})), None);
    }

    #[test]
    fn ids() {
        assert_eq!(
            video_id("https://www.youtube.com/watch?v=K643ZIiG-18&t=3").as_deref(),
            Some("K643ZIiG-18")
        );
        assert_eq!(
            video_id("https://youtu.be/K643ZIiG-18").as_deref(),
            Some("K643ZIiG-18")
        );
        assert_eq!(video_id("K643ZIiG-18").as_deref(), Some("K643ZIiG-18"));
        assert_eq!(video_id("https://example.com"), None);
    }

    #[test]
    fn playlist_ids() {
        assert_eq!(
            playlist_id("https://www.youtube.com/playlist?list=PLx0sYbCqOb8TBPRdmBHs5Iftvv9TPboYG")
                .as_deref(),
            Some("PLx0sYbCqOb8TBPRdmBHs5Iftvv9TPboYG")
        );
        assert_eq!(
            playlist_id("https://www.youtube.com/watch?v=K643ZIiG-18&list=PLabc_-1").as_deref(),
            Some("PLabc_-1")
        );
        assert_eq!(playlist_id("https://youtu.be/K643ZIiG-18"), None);
        assert_eq!(
            video_id("https://www.youtube.com/playlist?list=PLabc"),
            None
        );
    }

    #[test]
    fn moves_the_old_cache() {
        let base = std::env::temp_dir().join(format!("vtt-cache-{}", std::process::id()));
        std::fs::create_dir_all(base.join("video-to-tab")).unwrap();
        std::fs::write(base.join("video-to-tab/yt-dlp"), "x").unwrap();
        assert_eq!(super::migrated(&base), base.join("pickpocket"));
        assert!(base.join("pickpocket/yt-dlp").is_file());
        assert!(!base.join("video-to-tab").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
