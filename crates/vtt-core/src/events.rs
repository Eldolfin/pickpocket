//! Progress events emitted by the pipeline; the CLI (and a future UI) subscribe to the
//! same stream. Serialised like the Python version's event dicts:
//! `{"stage": "pages", "progress": 0.3, "page": {...}}`.

use crate::model::Page;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub music: String,
    #[serde(default)]
    pub arranged: String,
    #[serde(default)]
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<Option<String>>,
}

/// What happened, besides progress.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Detail {
    /// Plain progress.
    None {},
    /// Download done.
    Meta { meta: Box<SongMeta> },
    /// A tab page was found (`image`: strip path relative to the song directory).
    Page { page: Page, image: String },
    /// Page detection done.
    Pages { count: usize, warnings: Vec<String> },
    /// OCR done.
    Bars { bars: usize },
    /// PDF done (or failed).
    Pdf { error: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub stage: Stage,
    pub progress: f64,
    #[serde(flatten)]
    pub detail: Detail,
}

impl Event {
    pub fn progress(stage: Stage, progress: f64) -> Self {
        Self {
            stage,
            progress,
            detail: Detail::None {},
        }
    }

    pub fn done(stage: Stage, detail: Detail) -> Self {
        Self {
            stage,
            progress: 1.0,
            detail,
        }
    }
}
