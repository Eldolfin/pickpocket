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
    duration: f64,
    width: u32,
    height: u32,
    file: String,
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
    if let Some(v) = video_id(url).and_then(|id| cached(&out_dir.join(id))) {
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
    let video = DownloadedVideo {
        id: s("id"),
        title: s("title"),
        uploader: s("uploader"),
        duration: info["duration"].as_f64().unwrap_or(0.0),
        width: info["width"].as_u64().unwrap_or(0) as u32,
        height: info["height"].as_u64().unwrap_or(0) as u32,
        path: file.clone(),
    };
    let cache = CachedInfo {
        id: video.id.clone(),
        title: video.title.clone(),
        uploader: video.uploader.clone(),
        duration: video.duration,
        width: video.width,
        height: video.height,
        file: file
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    if let Some(dir) = file.parent() {
        std::fs::write(
            dir.join("info.json"),
            serde_json::to_string_pretty(&cache).expect("json"),
        )?;
    }
    Ok(video)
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

fn on_path(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join(&exe))
        .find(|p| p.is_file())
}

/// A `Command` running yt-dlp (fetching it on first use if needed).
fn yt_dlp() -> Result<Command, DownloadError> {
    if let Some(p) = std::env::var_os("VTT_YTDLP") {
        return Ok(Command::new(p));
    }
    if let Some(p) = on_path("yt-dlp") {
        return Ok(Command::new(p));
    }
    let asset = if cfg!(target_os = "macos") {
        "yt-dlp_macos"
    } else if cfg!(windows) {
        "yt-dlp.exe"
    } else if cfg!(target_arch = "aarch64") {
        "yt-dlp_linux_aarch64"
    } else {
        "yt-dlp_linux"
    };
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
    use super::{playlist_id, video_id};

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
