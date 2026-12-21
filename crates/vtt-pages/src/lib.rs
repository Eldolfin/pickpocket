//! Step 2: extract one image per distinct tab "page" shown in the video.
//!
//! The tab is usually a bright strip at the bottom of the frame (otherwise: wherever a
//! 6-line staff is visible, possibly light-on-dark, see [`detect_region`]). While a page
//! is shown, a coloured highlight box and a playhead move across it, so raw pixel diffs
//! are useless. Instead we compare only the *ink* (pixels much darker than their
//! surroundings: staff lines, digits, chord names), which the light highlight and the
//! playhead don't affect, band by band so that a change confined to one thin row (only
//! the bar numbers, when a phrase repeats with identical notes) still counts.
//!
//! Each page's strip is the per-pixel median of a few frames spread over the page: the
//! playhead and highlight move while the tab stays, so the median keeps only the tab
//! (a single frame would lose the digits hidden under the playhead). The section label
//! above the tab is OCR'd on the same frames, with a majority vote.

pub mod video;

use crate::video::{Select, VideoError, VideoInfo};
use std::path::Path;
use vtt_cv as cv;
use vtt_cv::geometry::{group_runs, longest_equal_run};
use vtt_cv::image::{self, Bgr, Gray, Img, Mask};
use vtt_cv::ink;
use vtt_model::Page;
use vtt_ocr::{Ocr, Psm};

/// How much darker than its surroundings a pixel must be to count as ink.
const INK_CONTRAST: i16 = 70;
/// Gray level above which a pixel counts as strip background.
const BRIGHT_THRESHOLD: u8 = 200;

/// Parameters of page segmentation.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Frames per second to compare.
    pub sample_fps: f64,
    /// Ink change (0..1) above which a new page starts.
    pub change_threshold: f64,
    /// Shorter segments (seconds) are transitions, not pages.
    pub min_duration: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            sample_fps: 4.0,
            change_threshold: 0.65,
            min_duration: 1.0,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PagesError {
    #[error(transparent)]
    Video(#[from] VideoError),
    #[error("Could not find a guitar tab (6-line staff) in the video")]
    NoTab,
    #[error(transparent)]
    Image(#[from] image::ImageError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// Where the tab is in the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub top: usize,
    pub bottom: usize,
    /// Light-on-dark tab, flipped to dark-on-light (lightness only, colours kept) so the
    /// rest of the pipeline sees the usual look.
    pub invert: bool,
    /// The classic layout: a light strip along the bottom edge.
    pub at_bottom: bool,
}

impl Region {
    /// The tab part of a frame whose first row is frame row `y0`.
    pub fn crop(&self, frame: &Bgr, y0: usize) -> Bgr {
        let strip = frame.rows((self.top - y0) as i64, (self.bottom - y0) as i64);
        if self.invert {
            cv::invert_lightness(&strip)
        } else {
            strip
        }
    }
}

/// The y where the bright bottom strip starts, or None if there's none (walking up from
/// the bottom, tolerating short non-bright runs: staff/rhythm lines, digits).
pub fn strip_top(gray: &Gray, min_height: usize) -> Option<usize> {
    let h = gray.h;
    let bright = |y: usize| {
        let n = gray
            .row(y)
            .iter()
            .filter(|&&v| v > BRIGHT_THRESHOLD)
            .count();
        n as f64 / gray.w as f64 > 0.6
    };
    let (mut gap, mut top) = (0, None);
    for y in (0..h).rev() {
        if bright(y) {
            top = Some(y);
            gap = 0;
        } else {
            gap += 1;
            if gap > gray.w / 75 {
                break; // ~25px at 1920 wide
            }
        }
    }
    top.filter(|&t| h - t >= min_height)
}

/// (first line y, spacing) of a 6-line staff: thin lines across most of the width,
/// darker (`dark_lines`) or lighter than the rows 3px above and below.
pub fn find_staff(gray: &Gray, dark_lines: bool) -> Option<(f64, f64)> {
    let (w, h) = (gray.w, gray.h);
    if h < 8 {
        return None;
    }
    let (x0, x1) = (w / 10, w - w / 10);
    let mut score = vec![0f64; h];
    for (y, sc) in score.iter_mut().enumerate() {
        let (up, down) = (gray.row((y + h - 3) % h), gray.row((y + 3) % h)); // np.roll wraps
        let g = gray.row(y);
        let n = (x0..x1)
            .filter(|&x| {
                let avg = (up[x] as i16 + down[x] as i16) / 2;
                let c = if dark_lines {
                    avg - g[x] as i16
                } else {
                    g[x] as i16 - avg
                };
                c > 20
            })
            .count();
        *sc = n as f64 / (x1 - x0) as f64;
    }
    for y in (0..4.min(h)).chain(h.saturating_sub(4)..h) {
        score[y] = 0.0;
    }
    let rows = (0..h).filter(|&y| score[y] > 0.4);
    let centers: Vec<f64> = group_runs(rows, 2)
        .iter()
        .map(|g| g.iter().sum::<usize>() as f64 / g.len() as f64)
        .collect();
    let best = longest_equal_run(&centers, 6.0, 2.5);
    if best.len() < 6 {
        return None;
    }
    Some((best[0], cv::median(&cv::diff(&best[..6]))))
}

/// numpy's `linspace(start, stop, num)`.
fn linspace(start: f64, stop: f64, num: usize) -> Vec<f64> {
    if num == 1 {
        return vec![start];
    }
    let step = (stop - start) / (num - 1) as f64;
    let mut v: Vec<f64> = (0..num).map(|i| i as f64 * step + start).collect();
    if let Some(last) = v.last_mut() {
        *last = stop;
    }
    v
}

/// The classic light strip at the bottom if there is one (median top over frames sampled
/// across the video); otherwise wherever a 6-line staff is visible (tab in the middle of
/// the screen, light-on-dark tab, ...).
///
/// The samples are the keyframes nearest to `samples` positions spread over the video
/// (decoding only keyframes is much cheaper than seeking to exact frames); with too few
/// keyframes, exact frames are decoded.
pub fn detect_region(path: &Path, info: &VideoInfo, samples: usize) -> Result<Region, PagesError> {
    let h = info.height;
    let positions = &linspace(0.0, 1.0, samples + 2)[1..=samples];
    let n = video::keyframe_count(path)?;
    let grays: Vec<Gray> = if n >= samples / 2 {
        let mut picked: Vec<usize> = positions
            .iter()
            .map(|p| (p * (n - 1) as f64).round() as usize)
            .collect();
        picked.dedup();
        video::keyframes(path, info, &picked, |f| cv::gray(&f))?
    } else {
        let idx: Vec<usize> = positions
            .iter()
            .map(|p| (p * info.frames.saturating_sub(1) as f64) as usize)
            .collect();
        video::frames_at(path, info, &idx)?
            .iter()
            .map(|(_, f)| cv::gray(f))
            .collect()
    };
    let tops: Vec<f64> = grays
        .iter()
        .filter_map(|g| strip_top(g, h / 10))
        .map(|t| t as f64)
        .collect();
    if !tops.is_empty() {
        return Ok(Region {
            top: cv::median(&tops) as usize,
            bottom: h,
            invert: false,
            at_bottom: true,
        });
    }
    let mut found: Vec<(f64, f64, bool)> = vec![];
    for g in &grays {
        for dark in [true, false] {
            if let Some((y, sp)) = find_staff(g, dark) {
                // polarity from the staff's background: light-on-dark tab gets inverted
                let band = g.py_rows(y as i64, (y + 5.0 * sp) as i64);
                found.push((y, sp, cv::median_u8(band.data.iter().copied()) < 110.0));
                break;
            }
        }
    }
    let first = found.first().ok_or(PagesError::NoTab)?;
    let n_inv = found.iter().filter(|f| f.2).count();
    let n_norm = found.len() - n_inv;
    // majority (the first one seen wins ties)
    let invert = if n_inv == n_norm {
        first.2
    } else {
        n_inv > n_norm
    };
    let ys: Vec<f64> = found
        .iter()
        .filter(|f| f.2 == invert)
        .map(|f| f.0)
        .collect();
    let sp = cv::median(
        &found
            .iter()
            .filter(|f| f.2 == invert)
            .map(|f| f.1)
            .collect::<Vec<_>>(),
    );
    let y0 = cv::median(&ys);
    Ok(Region {
        top: 0.max((y0 - 3.5 * sp) as i64) as usize,
        bottom: h.min((y0 + 5.0 * sp + 3.0 * sp) as usize),
        invert,
        at_bottom: false,
    })
}

/// Downscaled binary ink mask, slightly dilated to tolerate compression jitter. Ink =
/// strong contrast with the local background (not a fixed grey level): a coloured
/// highlight box darkens light-grey digits, which must not make them count as new ink.
pub fn ink(strip: &Bgr) -> Mask {
    let strip = if strip.w > 1000 {
        cv::resize_area_u8(strip, strip.w / 2, strip.h / 2)
    } else {
        strip.clone()
    };
    let gray: Img<i16> = cv::gray(&strip).map(|v| v as i16);
    let background = cv::morph_rect(&gray, 9, 9, true);
    let playhead = ink::playhead_mask(&strip);
    let mask = Mask::from_vec(
        strip.w,
        strip.h,
        1,
        (0..gray.data.len())
            .map(|i| background.data[i] - gray.data[i] > INK_CONTRAST && !playhead.data[i])
            .collect(),
    );
    cv::dilate(&mask, 3, 3)
}

/// Fraction of ink that differs between two masks (0 = identical, 1 = disjoint).
fn diff(a: &[bool], b: &[bool]) -> f64 {
    let (mut union, mut xor) = (0usize, 0usize);
    for (&x, &y) in a.iter().zip(b) {
        union += (x | y) as usize;
        xor += (x ^ y) as usize;
    }
    if union == 0 {
        0.0
    } else {
        xor as f64 / union as f64
    }
}

/// How much the tab changed between two ink masks: the largest [`diff`] over 8
/// horizontal bands, ignoring near-empty bands (noise).
pub fn change(a: &Mask, b: &Mask) -> f64 {
    const BANDS: usize = 8;
    let (h, w) = (a.h, a.w);
    let mut out = 0.0f64;
    for i in 0..BANDS {
        let (y0, y1) = (i * h / BANDS, (i + 1) * h / BANDS);
        let (sa, sb) = (&a.data[y0 * w..y1 * w], &b.data[y0 * w..y1 * w]);
        let na = sa.iter().filter(|&&v| v).count();
        let nb = sb.iter().filter(|&&v| v).count();
        if na.max(nb) >= 30 {
            out = out.max(diff(sa, sb));
        }
    }
    out
}

/// A sampled frame (rows from `crop_top` to the region bottom), LZ4-compressed: the
/// frames of the pages still being decided are kept in memory so that the median strips
/// and labels don't need a second decoding pass.
struct Packed {
    w: usize,
    h: usize,
    data: Vec<u8>,
}

impl Packed {
    fn new(img: &Bgr) -> Self {
        Self {
            w: img.w,
            h: img.h,
            data: lz4_flex::compress_prepend_size(&img.data),
        }
    }

    fn unpack(&self) -> Bgr {
        Bgr::from_vec(
            self.w,
            self.h,
            3,
            lz4_flex::decompress_size_prepended(&self.data).expect("lz4"),
        )
    }
}

/// A run of samples showing the same page (or no tab: `mask` None).
struct Segment {
    start: f64,
    end: f64,
    mask: Option<Mask>,
    last: Option<Mask>,
    frames: Vec<(usize, Packed)>,
    /// `[time, x]` of the playhead (fraction of the strip width), where it was found.
    playhead: Vec<[f64; 2]>,
}

/// Python's `round(x, 2)` (close enough: binary floats rounded half to even).
fn round2(x: f64) -> f64 {
    (x * 100.0).round_ties_even() / 100.0
}

/// One analysed sample.
struct Sample {
    idx: usize,
    mask: Mask,
    has_tab: bool,
    frame: Option<Packed>,
    playhead: Option<f64>,
}

/// Find the distinct tab pages of a video. Writes `frames/page_NNN_strip.png` and
/// `page_NNN_frame.jpg` (the label area + strip of a frame), `pages.json` and
/// `contact_sheet.jpg` into `out_dir`.
///
/// One decoding pass: ffmpeg streams every `fps / sample_fps`-th frame, a pool of
/// threads computes ink masks, segmentation runs online in playing order, and each page
/// is finished (median strip, label) by a worker thread as soon as it can no longer be
/// merged with the next one.
pub fn extract_pages(
    path: &Path,
    out_dir: &Path,
    opts: &Options,
    ocr: &dyn Ocr,
    on_progress: &mut dyn FnMut(f64),
    on_page: &mut dyn FnMut(&Page),
) -> Result<Vec<Page>, PagesError> {
    use rayon::prelude::*;
    use std::sync::mpsc;

    let t0 = std::time::Instant::now();
    let info = video::probe(path)?;
    let region = detect_region(path, &info, 30)?;
    tracing::info!("region {region:?} in {:.2}s", t0.elapsed().as_secs_f64());
    let (top, height) = (region.top, region.bottom);
    let min_ink = 0.01; // below this, there's no tab displayed (e.g. title card)
    let fps = info.fps;
    let step = 1.max((fps / opts.sample_fps).round_ties_even() as usize);
    // the label area above the strip is kept too (label OCR)
    let crop_top = top.saturating_sub(info.width * 9 / 192);

    let frames_dir = out_dir.join("frames");
    std::fs::create_dir_all(&frames_dir)?;
    for entry in std::fs::read_dir(&frames_dir)?.flatten() {
        std::fs::remove_file(entry.path())?;
    }

    let analyse = |idx: usize, frame: Bgr| -> Sample {
        let strip = region.crop(&frame, crop_top);
        let mask = ink(&strip);
        let has_tab = mask.mean() > min_ink
            && if region.at_bottom {
                // the strip must still be there (on the cropped frame: strip_top's walk
                // stops long before the crop's top edge either way)
                strip_top(&cv::gray(&frame), (height - top) / 2).is_some()
            } else {
                find_staff(&cv::gray(&strip), true).is_some()
            };
        // only frames showing a tab can end up in a page
        let (frame, playhead) = if has_tab {
            (Some(Packed::new(&frame)), ink::playhead_x(&strip))
        } else {
            (None, None)
        };
        Sample {
            idx,
            mask,
            has_tab,
            frame,
            playhead,
        }
    };

    // Page finishing (worker thread): picks, median strip, label vote, files.
    let finish = |i: usize, seg: Segment| -> Result<Page, PagesError> {
        let n = seg.frames.len() as f64;
        let mut picks: Vec<usize> = linspace(n * 0.1, n * 0.9 - 1.0, 5)
            .into_iter()
            .map(|k| k.max(0.0) as usize)
            .collect();
        picks.sort_unstable();
        picks.dedup(); // positions; frame indices are increasing so this matches Python's set
        let frames: Vec<Bgr> = picks.iter().map(|&k| seg.frames[k].1.unpack()).collect();
        let crops: Vec<Bgr> = frames.iter().map(|f| region.crop(f, crop_top)).collect();
        let strip = median_image(&crops);
        let strip_path = frames_dir.join(format!("page_{i:03}_strip.png"));
        let frame_path = frames_dir.join(format!("page_{i:03}_frame.jpg"));
        image::save(&strip, &strip_path, 95)?;
        image::save(&frames[frames.len() / 2], &frame_path, 90)?;
        // the label OCR is a bit noisy: vote over the same frames
        let t_label = std::time::Instant::now();
        let votes: Vec<String> = frames
            .par_iter()
            .map(|f| read_label(f, top - crop_top, ocr))
            .collect();
        tracing::debug!(
            "page {i}: labels in {:.2}s",
            t_label.elapsed().as_secs_f64()
        );
        Ok(Page {
            index: i,
            start: round2(seg.start),
            end: round2(seg.end),
            strip: strip_path,
            frame: frame_path,
            label: majority(&votes),
            playhead: seg
                .playhead
                .iter()
                .map(|&[t, x]| [round2(t), (x * 1e4).round() / 1e4])
                .collect(),
        })
    };

    let mut pages: Vec<Page> = vec![];
    std::thread::scope(|scope| -> Result<(), PagesError> {
        let (frame_tx, frame_rx) = mpsc::sync_channel::<(usize, Bgr)>(48);
        let decoder = scope.spawn(|| {
            video::decode(
                path,
                &info,
                &Select::Every(step),
                (crop_top, height),
                move |idx, f| frame_tx.send((idx, f)).is_ok(),
            )
        });
        let (page_tx, page_rx) = mpsc::channel::<(usize, Segment)>();
        let (done_tx, done_rx) = mpsc::channel::<Result<Page, PagesError>>();
        let finisher = scope.spawn(move || {
            for (i, seg) in page_rx {
                if done_tx.send(finish(i, seg)).is_err() {
                    break;
                }
            }
        });

        // Online segmentation (same rules as a two-step pass over all samples):
        // 1. consecutive samples with the same ink form segments;
        // 2. stable segments are kept, merged into the previous kept one if it's the same
        //    page (a short transition/fade split it).
        let mut cur: Option<Segment> = None;
        let mut kept: Option<Segment> = None;
        let mut n_kept = 0usize;
        let mut complete = |seg: Segment, kept: &mut Option<Segment>| {
            let Some(mask) = &seg.mask else { return };
            if seg.end - seg.start < opts.min_duration {
                return;
            }
            if let Some(prev) = kept.as_mut()
                && change(prev.last.as_ref().expect("kept has ink"), mask) <= opts.change_threshold
            {
                prev.end = seg.end;
                prev.frames.extend(seg.frames);
                prev.playhead.extend(seg.playhead);
                prev.last = seg.last;
            } else if let Some(prev) = kept.replace(seg) {
                let _ = page_tx.send((n_kept, prev));
                n_kept += 1;
            }
        };
        let mut batch: Vec<(usize, Bgr)> = Vec::with_capacity(32);
        let mut deliver = |pages: &mut Vec<Page>| -> Result<(), PagesError> {
            while let Ok(p) = done_rx.try_recv() {
                let p = p?;
                on_page(&p);
                pages.push(p);
            }
            Ok(())
        };
        loop {
            batch.clear();
            match frame_rx.recv() {
                Ok(f) => batch.push(f),
                Err(_) => break,
            }
            while batch.len() < 32
                && let Ok(f) = frame_rx.try_recv()
            {
                batch.push(f);
            }
            let tb = std::time::Instant::now();
            let nb = batch.len();
            let samples: Vec<Sample> = batch
                .par_drain(..)
                .map(|(idx, f)| analyse(idx, f))
                .collect();
            tracing::trace!("batch of {nb} in {:.1}ms", tb.elapsed().as_secs_f64() * 1e3);
            for s in samples {
                let t = s.idx as f64 / fps;
                if s.idx % (step * 20) == 0 {
                    on_progress((s.idx as f64 / info.frames.max(1) as f64).min(1.0));
                }
                let cur_has_mask = cur.as_ref().map(|c| c.mask.is_some());
                if !s.has_tab {
                    if cur_has_mask == Some(true) {
                        let done = cur.replace(Segment {
                            start: t,
                            end: t,
                            mask: None,
                            last: None,
                            frames: vec![],
                            playhead: vec![],
                        });
                        complete(done.expect("segment"), &mut kept);
                    }
                } else if cur_has_mask != Some(true)
                    || change(cur.as_ref().unwrap().last.as_ref().unwrap(), &s.mask)
                        > opts.change_threshold
                {
                    let new = Segment {
                        start: t,
                        end: t,
                        mask: Some(s.mask.clone()),
                        last: Some(s.mask),
                        frames: vec![(s.idx, s.frame.expect("tab frame"))],
                        playhead: s.playhead.map(|x| [t, x]).into_iter().collect(),
                    };
                    if let Some(done) = cur.replace(new) {
                        complete(done, &mut kept);
                    }
                } else {
                    // compare consecutive samples: page flips are abrupt, playhead drift is not
                    let c = cur.as_mut().unwrap();
                    c.frames.push((s.idx, s.frame.expect("tab frame")));
                    c.playhead.extend(s.playhead.map(|x| [t, x]));
                    c.last = Some(s.mask);
                }
                if let Some(c) = cur.as_mut() {
                    c.end = t;
                }
            }
            deliver(&mut pages)?;
        }
        if let Some(done) = cur.take() {
            complete(done, &mut kept);
        }
        tracing::info!("scan done at {:.2}s", t0.elapsed().as_secs_f64());
        if let Some(last) = kept.take() {
            let _ = page_tx.send((n_kept, last));
        }
        drop(page_tx); // the finisher ends after the last page
        finisher.join().expect("finisher thread");
        tracing::info!("pages finished at {:.2}s", t0.elapsed().as_secs_f64());
        deliver(&mut pages)?;
        decoder.join().expect("decoder thread")?;
        Ok(())
    })?;
    tracing::info!("pages done at {:.2}s", t0.elapsed().as_secs_f64());
    std::fs::write(
        out_dir.join("pages.json"),
        serde_json::to_string_pretty(&pages).expect("json"),
    )?;
    contact_sheet(&pages, &out_dir.join("contact_sheet.jpg"))?;
    Ok(pages)
}

/// Most common non-empty value (first seen wins ties), "" if none.
fn majority(votes: &[String]) -> String {
    let mut counts: Vec<(&str, usize)> = vec![];
    for v in votes.iter().filter(|v| !v.is_empty()) {
        match counts.iter_mut().find(|c| c.0 == v) {
            Some(c) => c.1 += 1,
            None => counts.push((v, 1)),
        }
    }
    let mut best: Option<(&str, usize)> = None;
    for c in counts {
        if best.is_none_or(|b| c.1 > b.1) {
            best = Some(c);
        }
    }
    best.map_or(String::new(), |b| b.0.to_string())
}

/// Per-pixel median of same-sized images (`np.median(..., axis=0).astype(uint8)`).
pub fn median_image(images: &[Bgr]) -> Bgr {
    let first = &images[0];
    let mut out = first.clone();
    let mut vals = vec![0u8; images.len()];
    for i in 0..first.data.len() {
        for (v, im) in vals.iter_mut().zip(images) {
            *v = im.data[i];
        }
        vals.sort_unstable();
        let n = vals.len();
        out.data[i] = if n % 2 == 1 {
            vals[n / 2]
        } else {
            ((vals[n / 2 - 1] as u16 + vals[n / 2] as u16) / 2) as u8
        };
    }
    out
}

/// OCR the section label just above the tab strip, bottom-left. Styles differ between
/// videos (white outlined text, dark text on a light box), so try both polarities.
pub fn read_label(frame: &Bgr, strip_top: usize, ocr: &dyn Ocr) -> String {
    let w = frame.w;
    let crop = frame.py_crop(
        0,
        0.max(strip_top as i64 - (w * 9 / 192) as i64),
        (w / 4) as i64,
        strip_top as i64,
    );
    if crop.is_empty() {
        return String::new();
    }
    let hsv = cv::hsv(&crop);
    let px = |i: usize| (hsv.data[3 * i + 1], hsv.data[3 * i + 2]); // (S, V)
    let n = crop.w * crop.h;
    let white: Vec<bool> = (0..n).map(|i| px(i).1 > 200 && px(i).0 < 60).collect();
    let dark: Vec<bool> = (0..n).map(|i| px(i).1 < 110 && px(i).0 < 80).collect();
    let scale = 2.0 * 1920.0 / w as f64;
    for text_mask in [white, dark] {
        let img = Gray::from_vec(
            crop.w,
            crop.h,
            1,
            text_mask.iter().map(|&t| if t { 0 } else { 255 }).collect(),
        );
        let img = cv::pad_constant(&cv::resize_cubic_u8(&img, scale), 20, 255);
        let text = ocr.read(&img, Psm::Line, "");
        let words: Vec<&str> = text
            .split_whitespace()
            .filter(|t| t.chars().any(char::is_alphanumeric))
            .collect();
        let label = clean_label(&words.join(" "));
        if !label.is_empty() {
            return label;
        }
    }
    String::new()
}

const SECTION_WORDS: &[&str] = &[
    "intro",
    "outro",
    "verse",
    "chorus",
    "pre-chorus",
    "prechorus",
    "post-chorus",
    "refrain",
    "reff",
    "ref",
    "bridge",
    "solo",
    "riff",
    "interlude",
    "instrumental",
    "part",
    "section",
    "theme",
    "coda",
    "ending",
    "break",
    "hook",
    "breakdown",
];

fn is_section_word(w: &str) -> bool {
    SECTION_WORDS.contains(&w.to_lowercase().as_str())
}

/// Keep `<section word> [number]` and drop anything else (OCR noise from the video).
/// Also fixes the classic 1 -> l/I/| confusion: "Versel", "Verse l" -> "Verse 1".
pub fn clean_label(text: &str) -> String {
    let spaced = text.replace('|', " | ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    for (i, &t) in tokens.iter().enumerate() {
        let (mut word, mut number) = (t, "");
        if let Some(stem) = t.strip_suffix(['l', 'I'])
            && is_section_word(stem)
        {
            (word, number) = (stem, "1");
        }
        if !is_section_word(word) {
            continue;
        }
        if number.is_empty()
            && let Some(&next) = tokens.get(i + 1)
        {
            number = if ["l", "I", "|"].contains(&next) {
                "1"
            } else if next.chars().all(char::is_numeric) {
                next
            } else {
                ""
            };
        }
        let mut chars = word.chars();
        let first = chars
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default();
        let label = format!("{first}{} {number}", chars.as_str().to_lowercase());
        return label.trim().to_string();
    }
    String::new()
}

/// Stack all strips vertically with a timestamp label for quick visual review.
pub fn contact_sheet(pages: &[Page], path: &Path) -> Result<(), PagesError> {
    const WIDTH: usize = 960;
    let mut rows = vec![];
    for p in pages {
        let img = image::load_bgr(&p.strip)?;
        let img = vtt_cv::draw::resize_to_width(&img, WIDTH);
        let mut label = Bgr::filled(WIDTH, 28, 3, 40);
        let text = format!("#{}  {:.1}s - {:.1}s", p.index, p.start, p.end);
        vtt_cv::draw::text(&mut label, &text, 8, 20, 18.0, [255, 255, 255]);
        rows.push(label);
        rows.push(img);
    }
    if !rows.is_empty() {
        image::save(&Bgr::vstack(&rows), path, 85)?;
    }
    Ok(())
}
