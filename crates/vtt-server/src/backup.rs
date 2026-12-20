//! Library backup: songs to and from zip archives of their folders (`<id>/...`), without
//! the downloaded video (it can be fetched again), to move songs between machines or
//! work directories.

use crate::{ApiError, ApiResult};
use axum::http::StatusCode;
use std::io::{Cursor, Seek, Write};
use std::path::{Component, Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// The song folders of a work directory (those with a `meta.json`), by id.
pub(crate) fn library(work: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(work)?
        .flatten()
        .map(|e| e.path())
        .filter(|d| d.is_dir() && d.join("meta.json").is_file())
        .filter(|d| valid_id(&crate::name(d)))
        .collect();
    dirs.sort();
    Ok(dirs)
}

/// A song folder name we accept: no dots in front (hidden or `..`), no separators.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Left out of archives: the video (`video.<ext>`, also yt-dlp's partial downloads).
fn is_video(rel: &Path) -> bool {
    rel.parent() == Some(Path::new(""))
        && rel
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("video."))
}

/// A zip of song folders, each under its id.
pub(crate) fn export(songs: &[PathBuf]) -> std::io::Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for d in songs {
        add_dir(&mut zip, d, Path::new(""), &crate::name(d))?;
    }
    Ok(zip.finish()?.into_inner())
}

fn add_dir<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    song: &Path,
    rel: &Path,
    id: &str,
) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(song.join(rel))?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let rel = rel.join(e.file_name());
        let kind = e.file_type()?;
        if kind.is_dir() {
            add_dir(zip, song, &rel, id)?;
        } else if kind.is_file() && !is_video(&rel) {
            let mut name = id.to_string();
            for c in rel.components() {
                name.push('/');
                name.push_str(&c.as_os_str().to_string_lossy());
            }
            zip.start_file(name, options(&rel))?;
            std::io::copy(&mut std::fs::File::open(e.path())?, zip)?;
        }
    }
    Ok(())
}

/// Images and PDFs are compressed already: stored as is.
fn options(path: &Path) -> SimpleFileOptions {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    let method = match ext.as_deref() {
        Some("png" | "jpg" | "jpeg" | "webp" | "pdf" | "zip") => CompressionMethod::Stored,
        _ => CompressionMethod::Deflated,
    };
    SimpleFileOptions::default()
        .compression_method(method)
        .unix_permissions(0o644)
}

#[derive(Debug, Default)]
pub(crate) struct Imported {
    /// Song ids added to (or replaced in) the library.
    pub imported: Vec<String>,
    /// Song ids left alone: already in the library (without `replace`) or being processed.
    pub skipped: Vec<String>,
}

/// A temporary folder inside the work dir (same filesystem, so songs can be moved out of
/// it with a rename), removed on drop. Hidden, so never listed as a song.
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn bad_request(detail: impl std::fmt::Display) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, detail.to_string())
}

/// Unpack an archive of song folders (`<id>/meta.json`, ...) into the work dir. Songs
/// already there are replaced only if `replace`; `busy(id)`: a job is running on it.
pub(crate) fn import(
    work: &Path,
    data: &[u8],
    replace: bool,
    busy: impl Fn(&str) -> bool,
) -> ApiResult<Imported> {
    let mut archive = ZipArchive::new(Cursor::new(data))
        .map_err(|e| bad_request(format!("not a zip archive: {e}")))?;
    let staging = Staging(work.join(format!(".import-{}", crate::new_job_id())));
    std::fs::create_dir_all(&staging.0).map_err(ApiError::internal)?;

    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(bad_request)?;
        if !file.is_file() {
            continue; // directories are made as needed, symlinks are refused
        }
        let Some(path) = file.enclosed_name() else {
            continue;
        };
        let mut parts = Vec::new();
        for c in path.components() {
            match c {
                Component::Normal(p) => parts.push(p),
                Component::CurDir => {}
                _ => {
                    parts.clear();
                    break;
                }
            }
        }
        let [id, rest @ ..] = parts.as_slice() else {
            continue;
        };
        let rel: PathBuf = rest.iter().collect();
        if rest.is_empty() || !id.to_str().is_some_and(valid_id) || is_video(&rel) {
            continue;
        }
        let dest = staging.0.join(id).join(&rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(ApiError::internal)?;
        }
        let mut out = std::fs::File::create(&dest).map_err(ApiError::internal)?;
        std::io::copy(&mut file, &mut out).map_err(bad_request)?;
    }

    let mut result = Imported::default();
    for d in library(&staging.0).map_err(ApiError::internal)? {
        let id = crate::name(&d);
        let target = work.join(&id);
        if busy(&id) || (target.exists() && !replace) {
            result.skipped.push(id);
            continue;
        }
        if target.exists() {
            std::fs::remove_dir_all(&target).map_err(ApiError::internal)?;
        }
        std::fs::rename(&d, &target).map_err(ApiError::internal)?;
        result.imported.push(id);
    }
    if result.imported.is_empty() && result.skipped.is_empty() {
        return Err(bad_request(
            "no songs in this archive (expected <id>/meta.json, as exported)",
        ));
    }
    Ok(result)
}
