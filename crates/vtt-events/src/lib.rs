//! Progress events emitted by the pipeline; the CLI and the web UI subscribe to the
//! same stream. Serialised as JSON for the UI (server-sent events):
//! `{"stage": "pages", "progress": 0.3, "eta": 4.2, "page": {...}}`.

pub mod errors;
pub mod eta;
pub mod joblog;

use serde::Serialize;
use vtt_model::Page;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Download,
    Pages,
    Ocr,
    Pdf,
}

/// Song metadata (`meta.json`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, serde::Deserialize)]
pub struct SongMeta {
    pub id: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub video_title: String,
    #[serde(default)]
    pub uploader: String,
    /// YouTube channel name, URL and avatar image URL.
    #[serde(default)]
    pub channel: String,
    #[serde(default)]
    pub channel_url: String,
    #[serde(default)]
    pub avatar: String,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub music: String,
    #[serde(default)]
    pub arranged: String,
    /// Sheet header: tempo (quarter notes per minute).
    #[serde(default)]
    pub tempo: Option<u32>,
    /// Sheet header: time signature (`"3/4"`, empty: 4/4).
    #[serde(default)]
    pub time: String,
    /// Sheet header: tuning (a `typst::TUNINGS` key, empty: standard).
    #[serde(default)]
    pub tuning: String,
    /// Sheet header: capo fret (0: none).
    #[serde(default)]
    pub capo: u32,
    #[serde(default)]
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<Option<String>>,
    /// When the song was first processed (Unix seconds; 0 = unknown).
    #[serde(default)]
    pub added: u64,
    /// Library: starred by the user.
    #[serde(default)]
    pub favorite: bool,
    /// Library: user tags (e.g. "learning", "mastered").
    #[serde(default)]
    pub tags: Vec<String>,
    /// The `vtt_pipeline::PIPELINE_VERSION` that made the song's outputs (empty: older than
    /// when it was recorded).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pipeline: String,
    /// A pipeline version whose automatic update of the song failed (not retried).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub update_failed: String,
    /// A reading of the video (a `history/` version id) newer than the tab, which was
    /// edited by hand and so stayed current, until the user looks at it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newer_reading: Option<String>,
}

/// What happened, besides progress.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Detail {
    /// Plain progress.
    None {},
    /// Download done.
    Meta { meta: Box<SongMeta> },
    /// A tab page was found.
    Page { page: PageFound },
    /// Page detection done.
    Pages { count: usize, warnings: Vec<String> },
    /// OCR done.
    Bars { bars: usize },
    /// PDF done (or failed).
    Pdf { error: Option<String> },
}

/// A page as sent to the UI: its fields plus `image`, the strip path relative to the
/// song directory.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageFound {
    #[serde(flatten)]
    pub page: Page,
    pub image: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub stage: Stage,
    pub progress: f64,
    /// Estimated seconds left in this stage, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eta: Option<f64>,
    #[serde(flatten)]
    pub detail: Detail,
}

impl Event {
    pub fn progress(stage: Stage, progress: f64) -> Self {
        Self {
            stage,
            progress,
            eta: None,
            detail: Detail::None {},
        }
    }

    pub fn done(stage: Stage, detail: Detail) -> Self {
        Self {
            stage,
            progress: 1.0,
            eta: None,
            detail,
        }
    }

    /// The same event with a remaining-time estimate.
    pub fn with_eta(mut self, eta: Option<f64>) -> Self {
        self.eta = eta;
        self
    }
}

/// `meta.json` of a song directory (defaults when missing).
pub fn load_meta(work: &std::path::Path) -> SongMeta {
    std::fs::read_to_string(work.join("meta.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| {
            let name = work
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            SongMeta {
                id: name.clone(),
                title: name,
                ..Default::default()
            }
        })
}
