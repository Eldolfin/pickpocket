//! Version history of a song's `tab.txt`, kept in `history/` next to it: one file per
//! version, `<unix ms>-<kind>.txt`, so no index can get out of sync.
//!
//! Every write of `tab.txt` is recorded: the OCR output of each run ([`Kind::Ocr`]),
//! saved edits ([`Kind::Edit`]) and restored versions ([`Kind::Restore`]). Before
//! anything overwrites the tab (a re-run, an edit, a restore), the current text is
//! recorded too ([`Kind::Backup`]) in case it isn't already (e.g. edited by hand on
//! disk), so no manual edit is lost.
//!
//! A version identical to the latest one is not recorded again. The editor saves after
//! each pause in typing, so edits made within [`EDIT_WINDOW_MS`] of the latest edit
//! version update it instead of adding one. At most [`MAX_VERSIONS`] are kept, dropping
//! the oldest ones except OCR outputs.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Subdirectory of the song directory holding the versions.
pub const DIR: &str = "history";
/// Edits saved within this long after the latest edit version replace it.
pub const EDIT_WINDOW_MS: u64 = 60_000;
/// Maximum number of versions kept (OCR outputs are never dropped).
pub const MAX_VERSIONS: usize = 200;

/// Where a version comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Output of the pipeline's OCR.
    Ocr,
    /// Saved from the editor.
    Edit,
    /// An older version brought back.
    Restore,
    /// The tab as it was before being overwritten, when not already recorded.
    Backup,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Ocr => "ocr",
            Kind::Edit => "edit",
            Kind::Restore => "restore",
            Kind::Backup => "backup",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "ocr" => Kind::Ocr,
            "edit" => Kind::Edit,
            "restore" => Kind::Restore,
            "backup" => Kind::Backup,
            _ => return None,
        })
    }
}

/// One saved version of the tab text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Version {
    /// `<time>-<kind>`, the file name without `.txt`.
    pub id: String,
    /// When it was saved, in milliseconds since the Unix epoch.
    pub time: u64,
    pub kind: Kind,
}

impl Version {
    fn new(time: u64, kind: Kind) -> Self {
        Self {
            id: format!("{time}-{}", kind.as_str()),
            time,
            kind,
        }
    }

    /// Parse a version id, refusing anything that isn't one (ids come from URLs).
    pub fn parse(id: &str) -> Option<Self> {
        let (time, kind) = id.split_once('-')?;
        if time.is_empty() || !time.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let v = Self::new(time.parse().ok()?, Kind::parse(kind)?);
        (v.id == id).then_some(v)
    }
}

fn dir(work: &Path) -> PathBuf {
    work.join(DIR)
}

fn path(work: &Path, v: &Version) -> PathBuf {
    dir(work).join(format!("{}.txt", v.id))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

/// All versions of a song, newest first.
pub fn list(work: &Path) -> Vec<Version> {
    let mut versions: Vec<Version> = std::fs::read_dir(dir(work))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            Version::parse(name.strip_suffix(".txt")?)
        })
        .collect();
    versions.sort_by_key(|v| std::cmp::Reverse(v.time));
    versions
}

/// The text of a version (`None` for an invalid or unknown id).
pub fn read(work: &Path, id: &str) -> Option<String> {
    let v = Version::parse(id)?;
    std::fs::read_to_string(path(work, &v)).ok()
}

/// Record `text` as a new version, unless it's empty or the same as the latest one.
/// Returns the version written (possibly the latest edit, updated), if any.
pub fn record(work: &Path, text: &str, kind: Kind) -> std::io::Result<Option<Version>> {
    record_at(work, text, kind, now_ms())
}

fn record_at(work: &Path, text: &str, kind: Kind, now: u64) -> std::io::Result<Option<Version>> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let versions = list(work);
    let mut time = now;
    if let Some(last) = versions.first() {
        if std::fs::read_to_string(path(work, last)).ok().as_deref() == Some(text) {
            return Ok(None);
        }
        if kind == Kind::Edit
            && last.kind == Kind::Edit
            && now >= last.time
            && now - last.time < EDIT_WINDOW_MS
        {
            std::fs::write(path(work, last), text)?;
            return Ok(Some(last.clone()));
        }
        // keep versions strictly ordered even within the same millisecond
        time = time.max(last.time + 1);
    }
    std::fs::create_dir_all(dir(work))?;
    let v = Version::new(time, kind);
    std::fs::write(path(work, &v), text)?;

    let mut excess = (versions.len() + 1).saturating_sub(MAX_VERSIONS);
    for old in versions.iter().rev() {
        if excess == 0 {
            break;
        }
        if old.kind != Kind::Ocr {
            std::fs::remove_file(path(work, old))?;
            excess -= 1;
        }
    }
    Ok(Some(v))
}

/// Record the current `tab.txt` (if any) before it gets overwritten.
pub fn backup(work: &Path) -> std::io::Result<Option<Version>> {
    match std::fs::read_to_string(work.join("tab.txt")) {
        Ok(text) => record(work, &text, Kind::Backup),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tmp(name: &str) -> Tmp {
        let d = std::env::temp_dir().join(format!("vtt-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }

    #[test]
    fn ids_round_trip_and_reject_junk() {
        let v = Version::parse("1700000000000-edit").unwrap();
        assert_eq!((v.time, v.kind), (1_700_000_000_000, Kind::Edit));
        for bad in [
            "",
            "-edit",
            "12-nope",
            "12-edit.txt",
            "../12-edit",
            "+12-edit",
            "012-edit",
            "12",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn records_dedupes_and_coalesces_edits() {
        let t = tmp("record");
        let w = &t.0;
        let ocr = record_at(w, "bar 1: 0/1\n", Kind::Ocr, 1_000)
            .unwrap()
            .unwrap();
        assert_eq!(
            record_at(w, "bar 1: 0/1\n", Kind::Backup, 2_000).unwrap(),
            None
        );
        assert_eq!(record_at(w, "  \n", Kind::Edit, 2_000).unwrap(), None);
        let e1 = record_at(w, "bar 1: 1/1\n", Kind::Edit, 3_000)
            .unwrap()
            .unwrap();
        let e2 = record_at(w, "bar 1: 2/1\n", Kind::Edit, 3_000 + EDIT_WINDOW_MS - 1)
            .unwrap()
            .unwrap();
        assert_eq!(e1, e2);
        assert_eq!(read(w, &e1.id).unwrap(), "bar 1: 2/1\n");
        let e3 = record_at(w, "bar 1: 3/1\n", Kind::Edit, 3_000 + EDIT_WINDOW_MS)
            .unwrap()
            .unwrap();
        assert_ne!(e3, e1);
        // a clock going backwards still gives a newer version
        let r = record_at(w, "bar 1: 0/1\n", Kind::Restore, 500)
            .unwrap()
            .unwrap();
        assert!(r.time > e3.time);
        let ids: Vec<_> = list(w).into_iter().map(|v| v.id).collect();
        assert_eq!(ids, [r.id, e3.id, e1.id, ocr.id]);
        assert_eq!(read(w, "../tab"), None);
    }

    #[test]
    fn keeps_ocr_outputs_when_pruning() {
        let t = tmp("prune");
        let w = &t.0;
        record_at(w, "ocr\n", Kind::Ocr, 0).unwrap();
        for i in 0..MAX_VERSIONS as u64 + 5 {
            record_at(w, &format!("v{i}\n"), Kind::Backup, 1 + i).unwrap();
        }
        let versions = list(w);
        assert_eq!(versions.len(), MAX_VERSIONS);
        assert_eq!(versions.last().unwrap().kind, Kind::Ocr);
        assert_eq!(
            read(w, &versions[0].id).unwrap(),
            format!("v{}\n", MAX_VERSIONS + 4)
        );
    }

    #[test]
    fn backup_of_missing_tab_is_a_no_op() {
        let t = tmp("backup");
        assert_eq!(backup(&t.0).unwrap(), None);
        std::fs::write(t.0.join("tab.txt"), "bar 1: 5/2\n").unwrap();
        let v = backup(&t.0).unwrap().unwrap();
        assert_eq!(v.kind, Kind::Backup);
        assert_eq!(backup(&t.0).unwrap(), None);
    }
}
