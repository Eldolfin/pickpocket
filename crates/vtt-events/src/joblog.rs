//! Record of recent pipeline runs (`<work>/jobs.jsonl`, one JSON object per line, oldest
//! first, the last [`KEEP`] kept): per-stage durations, pages and bars found, warnings,
//! error. Shown on the UI's system page.

use crate::events::{Detail, Event, Stage};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Runs kept in the file.
pub const KEEP: usize = 50;

/// One pipeline run.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct JobRecord {
    /// Song (video) id, when known.
    #[serde(default)]
    pub song: String,
    #[serde(default)]
    pub url: String,
    /// Video title, once downloaded.
    #[serde(default)]
    pub title: String,
    /// Unix seconds.
    #[serde(default)]
    pub started: u64,
    /// Total seconds.
    #[serde(default)]
    pub seconds: f64,
    /// "done" or "error".
    #[serde(default)]
    pub status: String,
    /// Seconds spent in each stage, in order.
    #[serde(default)]
    pub stages: Vec<StageTime>,
    #[serde(default)]
    pub pages: Option<usize>,
    #[serde(default)]
    pub bars: Option<usize>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageTime {
    pub stage: Stage,
    pub seconds: f64,
}

/// Builds a [`JobRecord`] from the pipeline's events.
pub struct Recorder {
    record: JobRecord,
    start: Instant,
    current: Option<(Stage, Instant)>,
}

impl Recorder {
    pub fn new(url: &str) -> Self {
        Self {
            record: JobRecord {
                song: crate::download::video_id(url).unwrap_or_default(),
                url: url.into(),
                started: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or_default(),
                ..Default::default()
            },
            start: Instant::now(),
            current: None,
        }
    }

    /// Take note of a pipeline event.
    pub fn observe(&mut self, e: &Event) {
        if self.current.map(|(s, _)| s) != Some(e.stage) {
            self.close_stage();
            self.current = Some((e.stage, Instant::now()));
        }
        let r = &mut self.record;
        match &e.detail {
            Detail::Meta { meta } => {
                if !meta.id.is_empty() {
                    r.song = meta.id.clone();
                }
                r.title = meta.video_title.clone();
            }
            Detail::Pages { count, warnings } => {
                r.pages = Some(*count);
                r.warnings.extend(warnings.iter().cloned());
            }
            Detail::Bars { bars } => r.bars = Some(*bars),
            Detail::Pdf { error: Some(err) } => r.warnings.push(format!("PDF failed: {err}")),
            _ => {}
        }
    }

    fn close_stage(&mut self) {
        if let Some((stage, since)) = self.current.take() {
            self.record.stages.push(StageTime {
                stage,
                seconds: round2(since.elapsed().as_secs_f64()),
            });
        }
    }

    /// The record of the finished run (`error`: why it failed).
    pub fn finish(mut self, error: Option<String>) -> JobRecord {
        self.close_stage();
        self.record.seconds = round2(self.start.elapsed().as_secs_f64());
        self.record.status = if error.is_some() { "error" } else { "done" }.into();
        self.record.error = error;
        self.record
    }
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn path(work: &Path) -> PathBuf {
    work.join("jobs.jsonl")
}

fn read(work: &Path) -> Vec<JobRecord> {
    std::fs::read_to_string(path(work))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Add a run to the record (keeping the last [`KEEP`]), and log it.
pub fn append(work: &Path, record: &JobRecord) -> std::io::Result<()> {
    let stages: Vec<String> = record
        .stages
        .iter()
        .map(|s| format!("{:?}={:.1}s", s.stage, s.seconds).to_lowercase())
        .collect();
    tracing::info!(
        song = record.song,
        status = record.status,
        seconds = record.seconds,
        pages = record.pages,
        bars = record.bars,
        warnings = record.warnings.len(),
        error = record.error,
        stages = stages.join(" "),
        "job finished"
    );
    let mut records = read(work);
    records.push(record.clone());
    let skip = records.len().saturating_sub(KEEP);
    let mut out = Vec::new();
    for r in &records[skip..] {
        serde_json::to_writer(&mut out, r)?;
        out.push(b'\n');
    }
    // written aside then renamed: never a half-written file
    let tmp = work.join(".jobs.jsonl.tmp");
    std::fs::File::create(&tmp)?.write_all(&out)?;
    std::fs::rename(tmp, path(work))
}

/// The last `n` runs, newest first.
pub fn recent(work: &Path, n: usize) -> Vec<JobRecord> {
    let mut records = read(work);
    records.reverse();
    records.truncate(n);
    records
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_keeps_the_last_runs() {
        let work = std::env::temp_dir().join(format!("vtt-joblog-{}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        let mut rec = Recorder::new("https://www.youtube.com/watch?v=K643ZIiG-18");
        rec.observe(&Event::progress(Stage::Download, 0.0));
        rec.observe(&Event::progress(Stage::Pages, 0.0));
        rec.observe(&Event::done(
            Stage::Pages,
            Detail::Pages {
                count: 3,
                warnings: vec!["w".into()],
            },
        ));
        rec.observe(&Event::done(Stage::Ocr, Detail::Bars { bars: 12 }));
        let r = rec.finish(None);
        assert_eq!(r.song, "K643ZIiG-18");
        assert_eq!(r.status, "done");
        assert_eq!((r.pages, r.bars), (Some(3), Some(12)));
        assert_eq!(r.warnings, ["w"]);
        let stages: Vec<Stage> = r.stages.iter().map(|s| s.stage).collect();
        assert_eq!(stages, [Stage::Download, Stage::Pages, Stage::Ocr]);

        for i in 0..KEEP + 3 {
            let mut r = r.clone();
            r.started = i as u64;
            append(&work, &r).unwrap();
        }
        let recent = recent(&work, 5);
        assert_eq!(recent.len(), 5);
        assert_eq!(recent[0].started, (KEEP + 2) as u64);
        assert_eq!(read(&work).len(), KEEP);
        std::fs::remove_dir_all(&work).unwrap();
    }
}
