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

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;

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
}

impl CachedInfo {
    fn of(video: &DownloadedVideo) -> Self {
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
        }
    }

    fn write(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::write(
            dir.join("info.json"),
            serde_json::to_string_pretty(self).expect("json"),
        )
    }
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

fn cached(work: &Path) -> Option<DownloadedVideo> {
    let info: CachedInfo =
        serde_json::from_str(&std::fs::read_to_string(work.join("info.json")).ok()?).ok()?;
    let path = work.join(&info.file);
    path.exists().then_some(DownloadedVideo {
        id: info.id,
        title: info.title,
        uploader: info.uploader,
        channel: info.channel,
        channel_url: info.channel_url,
        avatar: info.avatar,
        duration: info.duration,
        width: info.width,
        height: info.height,
        path,
    })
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
    if let Some(mut v) = video_id(url).and_then(|id| cached(&out_dir.join(id))) {
        if v.channel_url.is_empty() {
            // cached before channels were recorded: look them up once
            backfill_channel(url, &mut v);
        }
        return Ok(v);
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
        CachedInfo::of(&video).write(dir)?;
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
        // keep its date: it stands for when the song was first added
        let path = dir.join("info.json");
        let mtime = path.metadata().and_then(|m| m.modified()).ok();
        if let Err(e) = CachedInfo::of(video).write(dir) {
            tracing::warn!("could not update info.json: {e}");
        } else if let Some(t) = mtime
            && let Err(e) = std::fs::File::options()
                .write(true)
                .open(&path)
                .and_then(|f| f.set_modified(t))
        {
            tracing::warn!("could not keep the date of info.json: {e}");
        }
    }
}

/// Cache directory for helper binaries (`~/.cache/video-to-tab`, or the platform's).
pub fn cache_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("XDG_CACHE_HOME") {
        return PathBuf::from(d).join("video-to-tab");
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .unwrap_or_default();
    PathBuf::from(home).join(".cache").join("video-to-tab")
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
    use super::{avatar_of, channel_of, playlist_id, video_id};
    use serde_json::json;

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
}
