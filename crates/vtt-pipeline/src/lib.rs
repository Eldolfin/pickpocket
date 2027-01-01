//! The whole pipeline as one function emitting progress [`Event`]s, shared by the CLI
//! and the web UI. A song lives in `work/<video id>/`; `meta.json` describes it.
//!
//! Outputs:
//! `video.mp4`, `info.json`, `meta.json`, `frames/` + `pages.json` + `contact_sheet.jpg`
//! (page detection), `ocr/page_NNN.png` + `ocr_sheet.jpg` (what was read, drawn under
//! each strip), `ocr/bars.json` (bar numbers shown on each page), `tab.txt` +
//! `confidence.json` (per-note OCR confidence), `timings.json` (when each bar and note
//! is played, from `video_timings.json`: what the video's image shows, see [`retime`]), `onsets.json` (note attacks heard in the audio, which is not kept),
//! `song.typ`, `song.pdf`, `preview/page-N.svg`, `history/` (versions of
//! `tab.txt`, see [`vtt_history`]) and `ocr/digits.json` (the glyphs of each note,
//! to learn from corrections, see [`vtt_learn`]; the samples learned are kept in
//! the work directory).

pub mod health;

use std::path::{Path, PathBuf};
use vtt_bars::{self as bars, Merged};
use vtt_cv::draw;
use vtt_cv::image::{self, Bgr};
use vtt_download::{self as download, DownloadedVideo};
use vtt_events::errors;
use vtt_events::eta::{self, StageEta};
use vtt_events::{Detail, Event, PageFound, SongMeta, Stage};
use vtt_glyphs::UNCERTAIN_BELOW;
use vtt_history as history;
use vtt_learn::{self as learn, Sample};
use vtt_model::{Page, tabtext};
use vtt_ocr::Ocr;
use vtt_pages as pages;
use vtt_strip::StripTab;
use vtt_timing as timing;
use vtt_timing::onsets;
use vtt_typst as typst;

pub use vtt_events::load_meta;

/// Version of the processing code (a hash of it, see `build.rs`): recorded in each
/// song's `meta.json`, songs made by another version are re-processed.
pub const PIPELINE_VERSION: &str = env!("VTT_PIPELINE_VERSION");

/// Any pipeline failure, as a message.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct PipelineError(pub String);

macro_rules! from_err {
    ($($t:ty),*) => {$(
        impl From<$t> for PipelineError {
            fn from(e: $t) -> Self {
                PipelineError(e.to_string())
            }
        }
    )*};
}
from_err!(
    std::io::Error,
    download::DownloadError,
    pages::PagesError,
    bars::ReadError,
    image::ImageError,
    serde_json::Error
);

pub type Emit<'a> = &'a mut dyn FnMut(Event);

/// How a run treats a song that is already there.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// An automatic update of a library song to a newer [`crate::PIPELINE_VERSION`]
    /// (not asked by the user): the sheet header set by the user is kept, a tab edited
    /// by hand stays current (the new reading only goes into the history, see
    /// [`SongMeta::newer_reading`]), and a failure leaves the song as it was (marked
    /// with [`SongMeta::update_failed`]).
    pub update: bool,
}

/// Download + pages + OCR + PDF. Returns the song directory.
pub fn run(url: &str, out: &Path, ocr: &dyn Ocr, emit: Emit) -> Result<PathBuf, PipelineError> {
    run_with(url, out, ocr, Options::default(), emit)
}

/// [`run`] with [`Options`]. What is kept in the song directory is reused: the video
/// isn't downloaded again, nor the audio onsets found again.
pub fn run_with(
    url: &str,
    out: &Path,
    ocr: &dyn Ocr,
    opts: Options,
    emit: Emit,
) -> Result<PathBuf, PipelineError> {
    emit(Event::progress(Stage::Download, 0.0));
    let eta = StageEta::start(None);
    let video = download::download(url, out, 1080, &mut |f| {
        emit(Event::progress(Stage::Download, f).with_eta(eta.at(f)))
    })?;
    let work = video
        .path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| out.to_path_buf());
    audio_onsets(url, &video.path, &work);
    let (title, music, arranged) = typst::song_meta(&video.title, &video.uploader);
    // re-runs keep what the user set in the library
    let previous = if work.join("meta.json").exists() {
        load_meta(&work)
    } else {
        SongMeta::default()
    };
    let added = if previous.added > 0 {
        previous.added
    } else {
        unix_now()
    };
    let mut meta = SongMeta {
        id: video.id.clone(),
        url: format!("https://www.youtube.com/watch?v={}", video.id),
        video_title: video.title.clone(),
        uploader: video.uploader.clone(),
        channel: video.channel.clone(),
        channel_url: video.channel_url.clone(),
        avatar: video.avatar.clone(),
        duration: video.duration,
        title,
        music,
        arranged,
        status: "processing".into(),
        added,
        favorite: previous.favorite,
        tags: previous.tags.clone(),
        ..Default::default()
    };
    let previous_tab = std::fs::read_to_string(work.join("tab.txt")).ok();
    if opts.update {
        // what the user set stays
        meta.title = previous.title.clone();
        meta.music = previous.music.clone();
        meta.arranged = previous.arranged.clone();
        meta.tempo = previous.tempo;
        meta.time = previous.time.clone();
        meta.tuning = previous.tuning.clone();
        meta.capo = previous.capo;
    }
    write_meta(&work, &meta)?;
    emit(Event::done(
        Stage::Download,
        Detail::Meta {
            meta: Box::new(meta.clone()),
        },
    ));
    match process(&video, out, &work, &mut meta, ocr, opts, emit) {
        Ok(()) => Ok(work),
        Err(e) if opts.update => {
            // leave the song as it was, and don't try this version again
            if let Some(text) = previous_tab {
                std::fs::write(work.join("tab.txt"), text)?;
            }
            let previous = SongMeta {
                update_failed: crate::PIPELINE_VERSION.to_string(),
                ..previous
            };
            write_meta(&work, &previous)?;
            Err(e)
        }
        Err(e) => {
            meta.status = "error".into();
            meta.error = Some(Some(errors::explain(&e.to_string()).to_string()));
            write_meta(&work, &meta)?;
            Err(e)
        }
    }
}

/// Find the note onsets of the video's audio into `onsets.json`, once (best effort: the
/// notes are timed from the tab alone without it). The video is downloaded without
/// audio, so unless it has a track, the audio is downloaded on its own, read and
/// deleted.
fn audio_onsets(url: &str, video: &Path, work: &Path) {
    // (files from before the pitches were kept are made again)
    if onsets::load(work).is_some_and(|o| o.pitches.len() == o.onsets.len()) {
        return;
    }
    let t0 = std::time::Instant::now();
    let found = onsets::from_file(video)
        .map_err(|e| e.to_string())
        .or_else(|_| {
            let audio = download::download_audio(url, work).map_err(|e| e.to_string())?;
            let found = onsets::from_file(&audio).map_err(|e| e.to_string());
            let _ = std::fs::remove_file(&audio);
            found
        });
    match found {
        Ok(o) => {
            tracing::info!(
                "{} onsets in the audio, in {:.2}s",
                o.onsets.len(),
                t0.elapsed().as_secs_f64()
            );
            if let Err(e) = onsets::save(work, &o) {
                tracing::warn!("could not save the onsets: {e}");
            }
        }
        Err(e) => tracing::warn!("no audio onsets, notes timed from the tab only: {e}"),
    }
}

fn process(
    video: &DownloadedVideo,
    out: &Path,
    work: &Path,
    meta: &mut SongMeta,
    ocr: &dyn Ocr,
    opts: Options,
    emit: Emit,
) -> Result<(), PipelineError> {
    let pages_eta = StageEta::start(Some(video.duration * eta::PAGES_PER_VIDEO_SECOND));
    emit(Event::progress(Stage::Pages, 0.0).with_eta(pages_eta.at(0.0)));
    let pages = {
        let emit = std::cell::RefCell::new(&mut *emit);
        pages::extract_pages(
            &video.path,
            work,
            &pages::Options::default(),
            ocr,
            &mut |f| {
                (emit.borrow_mut())(Event::progress(Stage::Pages, f).with_eta(pages_eta.at(f)))
            },
            &mut |p| {
                let image = p
                    .strip
                    .strip_prefix(work)
                    .unwrap_or(&p.strip)
                    .display()
                    .to_string();
                (emit.borrow_mut())(Event {
                    stage: Stage::Pages,
                    progress: 0.0,
                    eta: None,
                    detail: Detail::Page {
                        page: PageFound {
                            page: p.clone(),
                            image,
                        },
                    },
                })
            },
        )?
    };
    let mut warnings = vec![];
    if !pages.is_empty()
        && pages.iter().map(|p| p.end - p.start).sum::<f64>() / (pages.len() as f64) < 2.5
    {
        warnings.push(errors::SCROLLING_TAB.to_string());
    }
    if pages.is_empty() {
        warnings.push(format!("{} {}", errors::NO_TAB, errors::NO_TAB_HINT));
    }
    // later stages' guesses, scaled by how fast this machine did page detection
    let speed = pages_eta.speed_factor().unwrap_or(1.0);
    emit(Event::done(
        Stage::Pages,
        Detail::Pages {
            count: pages.len(),
            warnings: warnings.clone(),
        },
    ));

    let ocr_prior = if pages.is_empty() {
        0.0
    } else {
        (eta::OCR_BASE + eta::OCR_PER_PAGE * pages.len() as f64) * speed
    };
    emit(Event::progress(Stage::Ocr, 0.0).with_eta(Some(ocr_prior)));
    // a re-run overwrites tab.txt: keep the current one (and its manual edits) first,
    // and learn from them
    if let Ok(current) = std::fs::read_to_string(work.join("tab.txt")) {
        match learn::learn(out, work, &current) {
            Ok(l) if l.added + l.removed > 0 => tracing::info!("learned from edits: {l:?}"),
            Ok(_) => {}
            Err(e) => tracing::warn!("could not learn from edits: {e}"),
        }
    }
    history::backup(work)?;
    let text = if pages.is_empty() {
        String::new()
    } else {
        read_pages(&pages, work, ocr, &learn::load(out))?
    };
    let reading = history::record(work, &text, history::Kind::Ocr)?;
    let n_bars = text.lines().filter(|l| l.starts_with("bar")).count();
    emit(Event::done(Stage::Ocr, Detail::Bars { bars: n_bars }));

    let edited = if opts.update {
        edited_tab(work, reading.as_ref(), &text)
    } else {
        None
    };
    // a hand-edited tab stays current, the new reading waits in the history
    meta.newer_reading = edited.as_ref().and(reading).map(|v| v.id);
    let text = edited.unwrap_or(text);

    emit(Event::progress(Stage::Pdf, 0.0).with_eta(Some(eta::PDF_SECONDS * speed)));
    let error = build(work, &text)?;
    meta.pipeline = crate::PIPELINE_VERSION.to_string();
    meta.status = if error.is_none() { "done" } else { "error" }.into();
    meta.warnings = Some(warnings);
    meta.error = Some(error.clone());
    write_meta(work, meta)?;
    emit(Event::done(Stage::Pdf, Detail::Pdf { error }));
    Ok(())
}

/// The tab as the user left it, when it was edited by hand, i.e. it differs from the
/// previous reading of the video (or there is none to compare with), and from the new
/// `reading` (`text`, recorded as that version if new). Taken from the history, which
/// records every tab before it is overwritten and every saved edit, so an edit saved
/// while the run was going is kept too.
fn edited_tab(work: &Path, reading: Option<&history::Version>, text: &str) -> Option<String> {
    let older: Vec<_> = history::list(work)
        .into_iter()
        .filter(|v| Some(&v.id) != reading.map(|r| &r.id))
        .collect();
    let current = history::read(work, &older.first()?.id)?;
    if current == text {
        return None;
    }
    let last_reading = older
        .iter()
        .find(|v| v.kind == history::Kind::Ocr)
        .and_then(|v| history::read(work, &v.id));
    (last_reading.as_deref() != Some(current.as_str())).then_some(current)
}

/// OCR all page strips (`learned`: digit samples from manual corrections); save
/// overlays and the tab text (`tab.txt`). Returns the text.
pub fn read_pages(
    pages: &[Page],
    out_dir: &Path,
    ocr: &dyn Ocr,
    learned: &[Sample],
) -> Result<String, PipelineError> {
    let ocr_dir = out_dir.join("ocr");
    std::fs::create_dir_all(&ocr_dir)?;
    let images = pages
        .iter()
        .map(|p| image::load_bgr(&p.strip))
        .collect::<Result<Vec<_>, _>>()?;
    let t0 = std::time::Instant::now();
    let mut tabs = bars::read_strips_learned(&images, ocr, learned)?;
    tracing::info!("strips read in {:.2}s", t0.elapsed().as_secs_f64());
    let mut overlays = vec![];
    for (p, tab) in pages.iter().zip(&tabs) {
        let ov = debug_overlay(&tab.image, tab);
        image::save(&ov, &ocr_dir.join(format!("page_{:03}.png", p.index)), 95)?;
        overlays.push(draw::resize_to_width(&ov, 960));
    }
    image::save(&Bgr::vstack(&overlays), &out_dir.join("ocr_sheet.jpg"), 85)?;
    let (merged, conflicts): (Merged, _) = bars::merge_bars(&mut tabs);
    for (num, page) in conflicts {
        tracing::warn!("bar {num} reads differently on page {}", pages[page].index);
    }
    // which bars each page shows (after renumbering), to jump from a strip to its bars
    let page_bars: Vec<serde_json::Value> = pages
        .iter()
        .zip(&tabs)
        .map(|(p, t)| {
            let nums: Vec<i64> = t.bars.iter().filter_map(|b| b.number).collect();
            serde_json::json!({ "index": p.index, "bars": nums })
        })
        .collect();
    std::fs::write(
        ocr_dir.join("bars.json"),
        serde_json::to_string_pretty(&page_bars)?,
    )?;
    let labels: Vec<String> = pages.iter().map(|p| p.label.clone()).collect();
    let tab = bars::format_tab(&merged, &tabs, &labels);
    let mut confidence = bars::note_confidences(&merged, &tab);
    let page_index: Vec<usize> = pages.iter().map(|p| p.index).collect();
    bars::locate_notes(&mut confidence, &tabs, &page_index);
    std::fs::write(
        out_dir.join("confidence.json"),
        serde_json::to_string(&confidence)?,
    )?;
    let run = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default();
    learn::save_digits(out_dir, &learn::note_digits(&merged, &tab, run))?;
    let text = tab.to_string();
    std::fs::write(out_dir.join("tab.txt"), &text)?;
    let video = timing::video_timings(pages, &tabs, &merged);
    std::fs::write(out_dir.join(VIDEO_TIMINGS), serde_json::to_string(&video)?)?;
    let onsets = onsets::load(out_dir);
    let (timings, r) = timing::refine(
        &video,
        &timing::infos_from_merged(&merged),
        onsets.as_ref(),
        open_strings(&load_meta(out_dir)),
    );
    log_refined(&r);
    std::fs::write(
        out_dir.join("timings.json"),
        serde_json::to_string_pretty(&timings)?,
    )?;
    Ok(text)
}

/// The bar timings seen in the video, before the audio (see [`timing::VideoTimings`]).
const VIDEO_TIMINGS: &str = "video_timings.json";

/// MIDI notes of the song's open strings 1..6, capo included: what is heard.
fn open_strings(meta: &SongMeta) -> [u8; 6] {
    // "E A D G B E", low to high
    let (_, _, names) = typst::tuning(&meta.tuning);
    let mut out = timing::STANDARD;
    for (string, name) in out.iter_mut().rev().zip(names.split_whitespace()) {
        let mut chars = name.chars();
        let Some(class) = chars.next().and_then(|c| "C D EF G A B".find(c)) else {
            continue;
        };
        let class = class as i32
            + match chars.next() {
                Some('#' | '♯') => 1,
                Some('b' | '♭') => -1,
                _ => 0,
            };
        // the octave nearest to standard tuning
        let off = (class - *string as i32).rem_euclid(12);
        let off = if off > 6 { off - 12 } else { off };
        *string = (*string as i32 + off + meta.capo as i32) as u8;
    }
    out
}

fn log_refined(r: &timing::Refined) {
    if r.audio {
        tracing::info!(
            "bars timed on the audio: {}/{} notes on an onset, {}/{} bar playings \
             snapped, {:.2}s a bar",
            r.matched,
            r.notes,
            r.bars,
            r.total,
            r.bar_duration
        );
    } else {
        tracing::info!(
            "bars timed on the video only ({:.2}s a bar)",
            r.bar_duration
        );
    }
}

/// Time the bars of a song again (`timings.json`) from its files, without reading the
/// video again: the image's timings (`video_timings.json`, else the current
/// `timings.json` of songs from before it with the notes' positions of
/// `confidence.json`, kept as `video_timings.json`), `pages.json`,
/// `onsets.json` and `tab.txt` (with its edits). `None` when the song has no timings.
pub fn retime(work: &Path) -> Result<Option<timing::Refined>, PipelineError> {
    let video: timing::VideoTimings = match std::fs::read_to_string(work.join(VIDEO_TIMINGS)) {
        Ok(s) => serde_json::from_str(&s)?,
        Err(_) => {
            let Ok(s) = std::fs::read_to_string(work.join("timings.json")) else {
                return Ok(None);
            };
            let old: timing::Timings = serde_json::from_str(&s)?;
            let pages: Vec<Page> = std::fs::read_to_string(work.join("pages.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            let positions = std::fs::read_to_string(work.join("confidence.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .map(|c| timing::strip_positions(&c))
                .unwrap_or_default();
            let video = timing::VideoTimings::from_timings(&old, &pages, &positions);
            std::fs::write(work.join(VIDEO_TIMINGS), serde_json::to_string(&video)?)?;
            video
        }
    };
    let infos = std::fs::read_to_string(work.join("tab.txt"))
        .ok()
        .and_then(|t| tabtext::parse(&t).ok())
        .map(|t| timing::infos_from_tab(&t))
        .unwrap_or_default();
    let open = open_strings(&load_meta(work));
    let (timings, r) = timing::refine(&video, &infos, onsets::load(work).as_ref(), open);
    log_refined(&r);
    std::fs::write(
        work.join("timings.json"),
        serde_json::to_string_pretty(&timings)?,
    )?;
    Ok(Some(r))
}

/// [`retime`] a song whose timings were written by an older version of the timing
/// (and that has the audio's onsets: without them there's nothing new to time on).
pub fn retime_if_stale(work: &Path) -> Result<Option<timing::Refined>, PipelineError> {
    if !work.join("onsets.json").is_file() {
        return Ok(None);
    }
    let version = std::fs::read_to_string(work.join("timings.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<timing::Timings>(&s).ok())
        .map(|t| t.version);
    match version {
        Some(v) if v < timing::VERSION => retime(work),
        _ => Ok(None),
    }
}

/// The strip with detections drawn on it, above a panel redrawing what was read at the
/// same positions, for side-by-side checking.
pub fn debug_overlay(img: &Bgr, tab: &StripTab) -> Bgr {
    let (w, h) = (img.w as i64, img.h as i64);
    let (top, bottom) = (tab.lines[0], tab.lines[tab.lines.len() - 1]);
    let mut out = img.clone();
    let (sx0, sx1) = (tab.staff_x.0 as i64, tab.staff_x.1 as i64 + 1);
    for &y in &tab.lines {
        draw::hline(&mut out, y as i64, sx0, sx1, 1, [255, 200, 0]);
    }
    for &x in &tab.barlines {
        draw::vline(&mut out, x as i64, 0, h, 2, [0, 160, 255]);
    }
    for g in &tab.glyphs {
        let b = g.bbox;
        let color = if g.label.is_empty() {
            [0, 0, 255]
        } else {
            [0, 180, 0]
        };
        draw::rect(
            &mut out,
            b.x as i64 - 2,
            b.y as i64 - 2,
            b.right() as i64 + 2,
            b.bottom() as i64 + 2,
            color,
        );
    }
    let mut panel = Bgr::filled(img.w, img.h, 3, 255);
    for &y in &tab.lines {
        draw::hline(&mut panel, y as i64, 0, w, 1, [190, 190, 190]);
    }
    for &x in &tab.barlines {
        draw::vline(
            &mut panel,
            x as i64,
            top as i64,
            bottom as i64,
            2,
            [0, 0, 0],
        );
    }
    for bar in &tab.bars {
        let num = bar.number.map_or("None".to_string(), |n| n.to_string());
        draw::text(
            &mut panel,
            &num,
            bar.x0 as i64 + 4,
            (top - 8.0) as i64,
            15.0,
            [0, 0, 200],
        );
        for (cx, name) in &bar.chords {
            draw::text(
                &mut panel,
                name,
                *cx as i64,
                (top - 30.0) as i64,
                24.0,
                [200, 0, 200],
            );
        }
        for ev in &bar.events {
            for nt in &ev.notes {
                let txt = if nt.dead {
                    "x".to_string()
                } else if nt.tied {
                    format!("({})", nt.fret)
                } else {
                    nt.fret.to_string()
                };
                let y = tab.lines[nt.string as usize - 1] as i64;
                let (tw, th) = draw::text_size(&txt, 18.0);
                let x0 = (nt.x - tw as f64 / 2.0) as i64;
                draw::fill_rect(
                    &mut panel,
                    x0 - 2,
                    y - th / 2 - 2,
                    x0 + tw + 2,
                    y + th / 2 + 2,
                    [255, 255, 255],
                );
                if nt.confidence < UNCERTAIN_BELOW {
                    // uncertain read: orange and underlined, to check first
                    draw::text(&mut panel, &txt, x0, y + th / 2, 18.0, [0, 120, 255]);
                    draw::hline(&mut panel, y + th / 2 + 3, x0, x0 + tw, 2, [0, 120, 255]);
                } else {
                    draw::text(&mut panel, &txt, x0, y + th / 2, 18.0, [200, 0, 0]);
                }
            }
        }
    }
    Bgr::vstack(&[out, panel])
}

/// (Re)write `tab.txt`, `song.typ` and `song.pdf` (+ SVG previews) from tab text.
/// Returns the Typst error, if any.
pub fn build(work: &Path, text: &str) -> Result<Option<String>, PipelineError> {
    let meta = load_meta(work);
    std::fs::write(work.join("tab.txt"), text)?;
    let typ = work.join("song.typ");
    std::fs::write(&typ, typst::to_typst_sheet(text, &sheet(&meta)))?;
    let t0 = std::time::Instant::now();
    let result =
        typst::compile_pdf(&typ).and_then(|_| typst::compile_svgs(&typ, &work.join("preview")));
    tracing::info!("typst in {:.2}s", t0.elapsed().as_secs_f64());
    Ok(result.err().map(|e| e.to_string()))
}

/// The sheet header of a song.
pub fn sheet(meta: &SongMeta) -> typst::Sheet {
    typst::Sheet {
        title: meta.title.clone(),
        music: meta.music.clone(),
        arranged: meta.arranged.clone(),
        tempo: meta.tempo,
        time: meta.time.clone(),
        tuning: meta.tuning.clone(),
        capo: meta.capo,
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

pub fn write_meta(work: &Path, meta: &SongMeta) -> Result<(), PipelineError> {
    std::fs::write(work.join("meta.json"), serde_json::to_string_pretty(meta)?)?;
    Ok(())
}

/// File name for the downloadable PDF.
pub fn pdf_name(meta: &SongMeta) -> String {
    format!(
        "{}.pdf",
        typst::slug(if meta.title.is_empty() {
            "tab"
        } else {
            &meta.title
        })
    )
}

#[cfg(test)]
mod tests {
    use super::edited_tab;
    use vtt_history::{self as history, Kind};

    #[test]
    fn hand_edits_are_told_apart_from_readings() {
        let w = std::env::temp_dir().join(format!("vtt-pipeline-edited-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&w);
        std::fs::create_dir_all(&w).unwrap();
        let read = |text: &str| history::record(&w, text, Kind::Ocr).unwrap();

        // nothing before: the reading is taken
        let v = read("bar 1: 0/1\n");
        assert_eq!(edited_tab(&w, v.as_ref(), "bar 1: 0/1\n"), None);
        // the tab is still the previous reading: the new one is taken
        let v = read("bar 1: 1/1\n");
        assert_eq!(edited_tab(&w, v.as_ref(), "bar 1: 1/1\n"), None);
        // edited by hand: kept
        history::record(&w, "bar 1: 2/1\n", Kind::Edit).unwrap();
        let v = read("bar 1: 3/1\n");
        assert_eq!(
            edited_tab(&w, v.as_ref(), "bar 1: 3/1\n").as_deref(),
            Some("bar 1: 2/1\n")
        );
        // the new reading is the edit: nothing to keep
        history::record(&w, "bar 1: 4/1\n", Kind::Edit).unwrap();
        let v = read("bar 1: 4/1\n");
        assert_eq!(v, None);
        assert_eq!(edited_tab(&w, v.as_ref(), "bar 1: 4/1\n"), None);
        let _ = std::fs::remove_dir_all(&w);

        // a tab from before the history (only kept as a backup): kept
        std::fs::create_dir_all(&w).unwrap();
        std::fs::write(w.join("tab.txt"), "bar 1: 5/1\n").unwrap();
        history::backup(&w).unwrap();
        let v = read("bar 1: 6/1\n");
        assert_eq!(
            edited_tab(&w, v.as_ref(), "bar 1: 6/1\n").as_deref(),
            Some("bar 1: 5/1\n")
        );
        let _ = std::fs::remove_dir_all(&w);
    }
}
