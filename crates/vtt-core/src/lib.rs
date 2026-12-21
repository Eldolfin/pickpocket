//! video-to-tab core: a YouTube guitar tutorial with an on-screen tab -> tab text ->
//! Typst/PDF.
//!
//! Every stage is a function over plain data:
//! `download -> extract_pages -> read_strips -> merge_bars -> format_tab -> to_typst -> compile`.

pub mod bars;
pub mod cv;
pub mod download;
pub mod draw;
pub mod errors;
pub mod eta;
pub mod events;
pub mod geometry;
pub mod glyphs;
pub mod health;
pub mod history;
pub mod image;
pub mod ink;
pub mod joblog;
pub mod learn;
pub mod model;
pub mod ocr;
pub mod onsets;
pub mod pages;
pub mod pipeline;
pub mod strip;
pub mod tabtext;
pub mod techniques;
pub mod timing;
pub mod typst;
pub mod video;

/// Version of the processing code (a hash of it, see `build.rs`): recorded in each
/// song's `meta.json`, songs made by another version are re-processed.
pub const PIPELINE_VERSION: &str = env!("VTT_PIPELINE_VERSION");
