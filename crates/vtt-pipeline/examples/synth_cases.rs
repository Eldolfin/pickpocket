//! Draw the test cases: from `tests/cases/<name>/tab.txt`, a clean tutorial video (tab
//! strip, bar numbers, chords, section labels, moving playhead) and the outputs
//! expected from it. What is expected is what gets drawn, not what the pipeline reads.
//!
//!     cargo run --release -p vtt-pipeline --example synth_cases [-- <name>...]
//!
//! Writes `video.mp4`, `case.json`, `song.typ`, `techniques.json` and `strips/` (the
//! pages the pipeline finds in the drawn video), and the song files of the timing tests
//! (`tests/data/timing/`). Needs ffmpeg and tesseract.
//!
//! `synth_cases -- tutorial <out.mp4>` makes the demo video instead (`synth/tutorial.rs`).

use ab_glyph::{Font, FontRef, PxScale};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use vtt_cv::image::Bgr;
use vtt_model::{Tab, TabBar, TabNote, Technique, tabtext};
use vtt_ocr as ocr;
use vtt_pages as pages;
use vtt_typst as typst;

#[path = "synth/tutorial.rs"]
mod tutorial;

const W: usize = 1920;
/// Height of the video above the tab strip (where the section label is).
const TOP: usize = 100;
/// Staff line spacing, px.
const S: i64 = 22;
/// Staff extent of a page that starts a system.
const X0: i64 = 55;
const X1: i64 = 1865;
const FPS: f64 = 4.0;
/// Seconds per bar (4/4 at 120 bpm).
const BAR: f64 = 2.0;
/// Seconds a scrolling tab takes to slide to the next window.
const SLIDE: f64 = 0.75;
/// Space between a barline and the first note slot.
const MARGIN: i64 = 36;

type Rgb = [u8; 3];
// colours are BGR
const INK: Rgb = [20, 20, 20];
const LINE: Rgb = [150, 150, 150];
const GREY: Rgb = [105, 105, 105];
const PAPER: Rgb = [245, 245, 245];
const CREAM: Rgb = [218, 246, 253];
const PLAYHEAD: Rgb = [235, 190, 130];

#[derive(Clone, Copy, PartialEq)]
enum Style {
    /// Pages flip.
    Flip,
    /// The tab slides to the next window, which starts mid-system with the last bar of
    /// the previous one.
    Scroll,
    /// A standard notation staff above the tab, on cream paper.
    Notation,
}

struct Spec {
    name: &'static str,
    style: Style,
    /// The video title the sheet header is made from.
    title: &'static str,
    /// Timing test data: with a playhead, or without one.
    timing: Option<bool>,
}

const CASES: &[Spec] = &[
    Spec {
        name: "page-flips",
        style: Style::Flip,
        title: "The Winner Takes It All - ABBA - Synthetic test video",
        timing: Some(true),
    },
    Spec {
        name: "scrolling",
        style: Style::Scroll,
        title: "Beautiful in White - Westlife - Synthetic test video",
        timing: Some(false),
    },
    Spec {
        name: "notation",
        style: Style::Notation,
        title: "I See The Light - Tangled - Synthetic test video",
        timing: None,
    },
    Spec {
        name: "techniques",
        style: Style::Flip,
        title: "Excerpts - Synthetic techniques - Synthetic test video",
        timing: None,
    },
];
const UPLOADER: &str = "pickpocket";

struct Fonts {
    digits: FontRef<'static>,
    bold: FontRef<'static>,
}

fn font(file_has: &str, bold: bool) -> FontRef<'static> {
    let data = typst_assets::fonts()
        .find(|data| {
            ttf_parser::Face::parse(data, 0).is_ok_and(|face| {
                let names: Vec<String> = face
                    .names()
                    .into_iter()
                    .filter_map(|n| n.to_string())
                    .collect();
                names.iter().any(|n| n == file_has) && face.is_bold() == bold && !face.is_italic()
            })
        })
        .expect("embedded font");
    FontRef::try_from_slice(data).expect("valid font")
}

fn blend(img: &mut Bgr, x: i64, y: i64, color: Rgb, cov: f32) {
    if x < 0 || y < 0 || x >= img.w as i64 || y >= img.h as i64 || cov <= 0.0 {
        return;
    }
    let i = (y as usize * img.w + x as usize) * 3;
    for (c, &col) in color.iter().enumerate() {
        let old = img.data[i + c] as f32;
        img.data[i + c] = (old + (col as f32 - old) * cov.min(1.0)).round() as u8;
    }
}

fn fill(img: &mut Bgr, x0: i64, y0: i64, x1: i64, y1: i64, color: Rgb) {
    vtt_cv::draw::fill_rect(img, x0, y0, x1, y1, color);
}

/// An antialiased stroke `t` px thick.
fn line(img: &mut Bgr, a: (f64, f64), b: (f64, f64), t: f64, color: Rgb) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = (dx * dx + dy * dy).max(1e-9);
    for y in (a.1.min(b.1) - t) as i64..=(a.1.max(b.1) + t) as i64 {
        for x in (a.0.min(b.0) - t) as i64..=(a.0.max(b.0) + t) as i64 {
            let (px, py) = (x as f64 - a.0, y as f64 - a.1);
            let u = ((px * dx + py * dy) / len2).clamp(0.0, 1.0);
            let d = (px - u * dx).hypot(py - u * dy);
            blend(img, x, y, color, (t / 2.0 + 0.5 - d) as f32);
        }
    }
}

/// A curve from `a` to `b` bulging by `rise` px (negative: downwards).
fn curve(img: &mut Bgr, a: (f64, f64), b: (f64, f64), rise: f64, t: f64, color: Rgb) {
    let point = |k: f64| {
        (
            a.0 + k * (b.0 - a.0),
            a.1 + k * (b.1 - a.1) - rise * 4.0 * k * (1.0 - k),
        )
    };
    for i in 0..32 {
        line(
            img,
            point(i as f64 / 32.0),
            point((i + 1) as f64 / 32.0),
            t,
            color,
        );
    }
}

/// Text `cap` px high (the height of a capital), centred on `cy`, from `x` (its left
/// edge, or its centre). Returns the x extent of the ink.
#[allow(clippy::too_many_arguments)]
fn text(
    img: &mut Bgr,
    font: &FontRef<'static>,
    text: &str,
    x: i64,
    cy: i64,
    cap: i64,
    centred: bool,
    color: Rgb,
) -> (i64, i64) {
    // pixel scale giving capitals of that height
    let unit = font
        .outline(font.glyph_id('H'))
        .expect("H outline")
        .bounds
        .height()
        .abs();
    let px = cap as f32 * font.height_unscaled() / unit;
    let scale = PxScale::from(px);
    let k = px / font.height_unscaled();
    // (the zero of the sans font has a dot: its O is the zero of the videos)
    let text = text.replace('0', "O");
    let width: f32 = text
        .chars()
        .map(|c| font.h_advance_unscaled(font.glyph_id(c)) * k)
        .sum();
    let mut pen = x as f32 - if centred { width / 2.0 } else { 0.0 };
    let baseline = cy as f32 + cap as f32 / 2.0;
    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
    for c in text.chars() {
        let id = font.glyph_id(c);
        let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen.round(), baseline));
        pen += font.h_advance_unscaled(id) * k;
        let Some(outline) = font.outline_glyph(glyph) else {
            continue;
        };
        let b = outline.px_bounds();
        lo = lo.min(b.min.x as i64);
        hi = hi.max(b.max.x as i64);
        outline.draw(|gx, gy, cov| {
            blend(
                img,
                b.min.x as i64 + gx as i64,
                b.min.y as i64 + gy as i64,
                color,
                cov,
            );
        });
    }
    (lo, hi)
}

/// A bar placed on a strip.
struct Placed<'a> {
    bar: &'a TabBar,
    x0: i64,
    x1: i64,
    /// x of each event.
    xs: Vec<i64>,
    /// Played while this page is shown (not the bar kept from the previous window).
    new: bool,
}

/// One page (or window) of the video.
struct Sheet<'a> {
    strip: Bgr,
    bars: Vec<Placed<'a>>,
    label: String,
    start: f64,
    end: f64,
}

struct Layout {
    height: usize,
    /// y of the top tab line in the strip.
    top: i64,
    paper: Rgb,
}

fn layout(style: Style) -> Layout {
    match style {
        Style::Notation => Layout {
            height: 440,
            top: 250,
            paper: CREAM,
        },
        _ => Layout {
            height: 300,
            top: 100,
            paper: PAPER,
        },
    }
}

fn slots(bar: &TabBar) -> i64 {
    bar.events.len().max(4) as i64
}

fn event_x(x0: i64, x1: i64, i: usize, n: usize) -> i64 {
    x0 + MARGIN + (i as i64 * (x1 - x0 - MARGIN)) / n as i64
}

/// Draw the strip of one page: `shown` bars (with whether each is new), `tail` the
/// previous bar partly seen on the left (scrolling windows).
fn draw_sheet<'a>(
    style: Style,
    fonts: &Fonts,
    shown: &[(&'a TabBar, bool)],
    tail: Option<&TabBar>,
) -> (Bgr, Vec<Placed<'a>>) {
    let l = layout(style);
    let mut img = Bgr::filled(W, l.height, 3, 255);
    fill(&mut img, 0, 0, W as i64, l.height as i64, l.paper);
    let y = |string: u8| l.top + (string as i64 - 1) * S;
    let (top, bottom) = (y(1), y(6));
    let middle = (top + bottom) / 2;
    let scrolled = tail.is_some();
    let (left, right) = if scrolled {
        (0, W as i64 - 1)
    } else {
        (X0, X1)
    };
    for s in 1..=6 {
        fill(&mut img, left, y(s), right, y(s), LINE);
    }

    // barline positions: bar widths follow their number of events
    // a repeat opening the system gets its barline after the clef
    let repeats = !scrolled && shown[0].0.repeat_start;
    let first = match (scrolled, repeats) {
        (true, _) => 250,
        (_, true) => X0 + 70,
        _ => X0,
    };
    let clef = if scrolled || repeats { 0 } else { 70 };
    let last = if scrolled { 1780 } else { X1 };
    let total: i64 = shown.iter().map(|(b, _)| slots(b)).sum();
    let width = last - first - clef;
    let mut bars = vec![];
    let (mut x, mut done) = (first, 0);
    for (i, &(bar, new)) in shown.iter().enumerate() {
        done += slots(bar);
        let x1 = first + clef + width * done / total;
        let from = if i == 0 { x + clef } else { x };
        let n = bar.events.len();
        let xs = (0..n).map(|e| event_x(from, x1, e, n)).collect();
        bars.push(Placed {
            bar,
            x0: x,
            x1,
            xs,
            new,
        });
        x = x1;
    }

    let thin = |img: &mut Bgr, x: i64| fill(img, x, top, x + 1, bottom, INK);
    if repeats {
        thin(&mut img, X0);
    }
    for (i, b) in bars.iter().enumerate() {
        let thick = |img: &mut Bgr, x: i64| fill(img, x, top, x + 4, bottom, INK);
        let dots = |img: &mut Bgr, x: i64| {
            for yy in [(y(2) + y(3)) / 2, (y(4) + y(5)) / 2] {
                line(img, (x as f64, yy as f64), (x as f64, yy as f64), 8.0, INK);
            }
        };
        if b.bar.repeat_start {
            thick(&mut img, b.x0);
            thin(&mut img, b.x0 + 9);
            dots(&mut img, b.x0 + 20);
        } else if i == 0 || bars[i - 1].bar.repeat_end.is_none() {
            thin(&mut img, b.x0);
        }
        if b.bar.repeat_end.is_some() {
            dots(&mut img, b.x1 - 19);
            thin(&mut img, b.x1 - 10);
            thick(&mut img, b.x1 - 4);
        } else if i + 1 == bars.len() {
            thin(&mut img, b.x1 - 1);
        }
        // bar number
        text(
            &mut img,
            &fonts.digits,
            &b.bar.number.to_string(),
            b.x0 + 2,
            top - 13,
            13,
            true,
            GREY,
        );
    }
    if !scrolled {
        for (k, c) in ["T", "A", "B"].iter().enumerate() {
            let yy = middle + (k as i64 - 1) * 30;
            text(&mut img, &fonts.digits, c, X0 + 16, yy, 24, true, INK);
        }
    }

    // notes, chords, techniques
    for b in &bars {
        // x extent of each drawn note, by (event, string)
        let mut drawn: BTreeMap<(usize, u8), (i64, i64)> = BTreeMap::new();
        for (e, ev) in b.bar.events.iter().enumerate() {
            if let Some(chord) = &ev.chord {
                let yy = top - 57;
                text(
                    &mut img,
                    &fonts.bold,
                    chord,
                    b.xs[e] - 6,
                    yy,
                    22,
                    false,
                    INK,
                );
            }
            for n in &ev.notes {
                let ext = draw_note(&mut img, fonts, n, b.xs[e], y(n.string), l.paper);
                drawn.insert((e, n.string), ext);
            }
            // stems and beams below the staff, pairs of eighths
            let sx = b.xs[e] as f64;
            fill(
                &mut img,
                b.xs[e],
                bottom + 18,
                b.xs[e] + 1,
                bottom + 55,
                INK,
            );
            if e % 2 == 1 {
                let prev = b.xs[e - 1] as f64;
                line(
                    &mut img,
                    (prev, bottom as f64 + 54.0),
                    (sx + 1.0, bottom as f64 + 54.0),
                    6.0,
                    INK,
                );
            }
        }
        for (e, ev) in b.bar.events.iter().enumerate() {
            for n in &ev.notes {
                let Some(t) = n.technique else { continue };
                let Some(next) =
                    (e + 1..b.bar.events.len()).find(|k| drawn.contains_key(&(*k, n.string)))
                else {
                    continue;
                };
                let to = b.bar.events[next]
                    .notes
                    .iter()
                    .find(|m| m.string == n.string)
                    .expect("drawn");
                let (a, z) = (drawn[&(e, n.string)], drawn[&(next, n.string)]);
                let yy = y(n.string) as f64;
                match t {
                    Technique::Slide | Technique::ShiftSlide => {
                        let mid = (a.1 + z.0) as f64 / 2.0;
                        let half = ((z.0 - a.1) as f64 / 2.0 - 4.0).min(8.0);
                        let up = if to.fret > n.fret { 1.0 } else { -1.0 };
                        line(
                            &mut img,
                            (mid - half, yy + up * 5.0),
                            (mid + half, yy - up * 5.0),
                            1.8,
                            INK,
                        );
                    }
                    Technique::Hammer | Technique::Pull => {
                        // clear of the digits, or it would join them
                        let (from, to) = (b.xs[e] as f64 + 2.0, b.xs[next] as f64 - 2.0);
                        curve(&mut img, (from, yy - 14.0), (to, yy - 14.0), 7.0, 1.8, INK);
                    }
                }
            }
        }
    }

    // the previous bar's last notes and the next one's first, beside the barlines
    if let Some(t) = tail {
        for (k, ev) in t.events.iter().rev().take(2).enumerate() {
            for n in &ev.notes {
                draw_note(
                    &mut img,
                    fonts,
                    n,
                    190 - 90 * k as i64,
                    y(n.string),
                    l.paper,
                );
            }
        }
    }
    if style == Style::Notation {
        draw_notation(&mut img, fonts, &bars, l.top);
    }
    (img, bars)
}

/// A fret number, tied "(7)" or dead "x" centred at `x` on a line. Returns its extent.
fn draw_note(img: &mut Bgr, fonts: &Fonts, n: &TabNote, x: i64, y: i64, paper: Rgb) -> (i64, i64) {
    if n.dead {
        fill(img, x - 8, y - 9, x + 8, y + 9, paper);
        let (x, y) = (x as f64, y as f64);
        line(img, (x - 6.0, y - 7.0), (x + 6.0, y + 7.0), 2.2, INK);
        line(img, (x - 6.0, y + 7.0), (x + 6.0, y - 7.0), 2.2, INK);
        return (x as i64 - 7, x as i64 + 7);
    }
    let fret = n.fret.to_string();
    let half = 6 * fret.len() as i64;
    let pad = if n.tied { 12 } else { 2 };
    fill(img, x - half - pad, y - 8, x + half + pad, y + 8, paper);
    let (mut lo, mut hi) = text(img, &fonts.digits, &fret, x, y, 17, true, INK);
    if n.tied {
        let (top, bottom) = (y as f64 - 10.0, y as f64 + 10.0);
        let (l, r) = ((lo - 3) as f64, (hi + 3) as f64);
        // curve() bulges upwards: draw the parentheses as two segments each
        for (from, to) in [(l, l - 4.0), (r, r + 4.0)] {
            let mid = (top + bottom) / 2.0;
            line(img, (from, top), (to, mid - 4.0), 1.8, INK);
            line(img, (to, mid - 4.0), (to, mid + 4.0), 1.8, INK);
            line(img, (to, mid + 4.0), (from, bottom), 1.8, INK);
        }
        lo -= 8;
        hi += 8;
    }
    (lo, hi)
}

/// A standard notation staff above the tab (decoration the pipeline must skip).
fn draw_notation(img: &mut Bgr, fonts: &Fonts, bars: &[Placed], tab_top: i64) {
    let top = tab_top - 195;
    let gap = 13;
    for k in 0..5 {
        fill(img, X0, top + k * gap, X1, top + k * gap, LINE);
    }
    let bottom = top + 4 * gap;
    text(
        img,
        &fonts.digits,
        "&",
        X0 + 25,
        top + 2 * gap,
        45,
        true,
        INK,
    );
    for b in bars {
        fill(img, b.x0, top, b.x0 + 1, bottom, INK);
        fill(img, b.x1 - 1, top, b.x1, bottom, INK);
        for (e, ev) in b.bar.events.iter().enumerate() {
            let mut highest = i64::MAX;
            for n in &ev.notes {
                // semitones above the low E, about half a staff position each
                let pitch = [24, 19, 15, 10, 5, 0][n.string as usize - 1] + n.fret as i64;
                let yy = bottom + 26 - pitch * 7 / 3;
                highest = highest.min(yy);
                let x = b.xs[e] as f64;
                line(img, (x - 4.0, yy as f64), (x + 3.0, yy as f64), 10.0, INK);
            }
            let x = b.xs[e] + 7;
            fill(img, x, top - 30, x + 1, highest, INK);
            if e % 2 == 1 {
                line(
                    img,
                    (b.xs[e - 1] as f64 + 7.0, top as f64 - 28.0),
                    (x as f64 + 1.0, top as f64 - 28.0),
                    6.0,
                    INK,
                );
            }
        }
    }
}

/// The pages of a video drawn from a tab.
fn sheets<'a>(style: Style, fonts: &Fonts, tab: &'a Tab) -> Vec<Sheet<'a>> {
    let mut out: Vec<Sheet> = vec![];
    let mut label = String::new();
    let mut t = 0.0;
    let mut previous: Vec<&TabBar> = vec![];
    for block in &tab.blocks {
        if let Some(h) = &block.heading {
            label = h.clone();
        }
        let mut shown: Vec<(&TabBar, bool)> = block.bars.iter().map(|b| (b, true)).collect();
        let mut tail = None;
        if style == Style::Scroll
            && let Some((&kept, before)) = previous.split_last()
        {
            shown.insert(0, (kept, false));
            tail = before.last().copied();
        }
        let (strip, bars) = draw_sheet(style, fonts, &shown, tail);
        let slide = if tail.is_some() { SLIDE } else { 0.0 };
        let start = t + slide;
        let end = start + BAR * block.bars.len() as f64;
        t = end;
        out.push(Sheet {
            strip,
            bars,
            label: label.clone(),
            start,
            end,
        });
        previous.extend(&block.bars);
    }
    out
}

/// Where the playhead is on a page at time `t`: in the bar played, at the pace of its
/// events. Also the bar.
fn playhead(sheet: &Sheet, t: f64) -> (usize, i64) {
    let new: Vec<usize> = (0..sheet.bars.len())
        .filter(|&i| sheet.bars[i].new)
        .collect();
    let pos = ((t - sheet.start) / BAR).max(0.0);
    let k = (pos as usize).min(new.len() - 1);
    let b = &sheet.bars[new[k]];
    let frac = (pos - k as f64).min(0.999);
    let from = b.xs.first().copied().unwrap_or(b.x0);
    (new[k], from + (frac * (b.x1 - from) as f64) as i64)
}

/// The frame at time `t`.
fn frame(style: Style, sheets: &[Sheet], t: f64) -> Bgr {
    let l = layout(style);
    let i = sheets
        .iter()
        .rposition(|s| {
            let slide = if style == Style::Scroll { SLIDE } else { 0.0 };
            t >= s.start - slide - 1e-9
        })
        .unwrap_or(0);
    let sheet = &sheets[i];
    let mut strip = sheet.strip.clone();
    if t < sheet.start - 1e-9 && i > 0 {
        // the windows slide past
        let done = 1.0 - (sheet.start - t) / SLIDE;
        let shift = ((0.15 + 0.7 * done) * W as f64) as usize;
        let prev = &sheets[i - 1].strip;
        for y in 0..strip.h {
            let row = y * W * 3;
            let cut = shift * 3;
            strip.data[row..row + W * 3 - cut].copy_from_slice(&prev.data[row + cut..row + W * 3]);
            strip.data[row + W * 3 - cut..row + W * 3]
                .copy_from_slice(&sheet.strip.data[row..row + cut]);
        }
    } else {
        let (bar, x) = playhead(sheet, t);
        let b = &sheet.bars[bar];
        // a pale yellow box over the bar played, the playhead behind the ink
        for y in 8..strip.h as i64 - 8 {
            for xx in b.x0..b.x1 {
                let k = (y as usize * W + xx as usize) * 3;
                strip.data[k] = (strip.data[k] as u32 * 218 / 256) as u8;
                strip.data[k + 2] = (strip.data[k + 2] as u32 * 253 / 256) as u8;
            }
        }
        for y in 0..strip.h {
            for xx in x - 1..=x + 1 {
                let k = (y * W + xx as usize) * 3;
                if strip.data[k + 1] > 140 {
                    strip.data[k..k + 3].copy_from_slice(&PLAYHEAD);
                }
            }
        }
    }
    let mut out = Bgr::filled(W, TOP + l.height, 3, 45);
    out.data[TOP * W * 3..].copy_from_slice(&strip.data);
    out
}

fn draw_label(img: &mut Bgr, fonts: &Fonts, label: &str) {
    text(
        img,
        &fonts.bold,
        label,
        30,
        TOP as i64 - 40,
        34,
        false,
        [255, 255, 255],
    );
}

fn write_video(path: &Path, style: Style, fonts: &Fonts, sheets: &[Sheet]) {
    let h = TOP + layout(style).height;
    let mut ffmpeg = Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgr24",
        ])
        .args(["-s", &format!("{W}x{h}"), "-r", "4", "-i", "-"])
        // keyframe every 2 s: fast seeking
        .args([
            "-c:v", "libx264", "-crf", "28", "-g", "8", "-preset", "slow",
        ])
        .args(["-pix_fmt", "yuv420p", "-fflags", "+bitexact"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .expect("ffmpeg");
    let mut stdin = ffmpeg.stdin.take().expect("stdin");
    let end = sheets.last().expect("pages").end;
    for i in 0..(end * FPS) as usize {
        let t = i as f64 / FPS;
        let mut f = frame(style, sheets, t);
        let slide = if style == Style::Scroll { SLIDE } else { 0.0 };
        let label = &sheets
            .iter()
            .rfind(|s| t >= s.start - slide - 1e-9)
            .unwrap_or(&sheets[0])
            .label;
        draw_label(&mut f, fonts, label);
        stdin.write_all(&f.data).expect("ffmpeg input");
    }
    drop(stdin);
    assert!(ffmpeg.wait().expect("ffmpeg").success(), "ffmpeg failed");
}

fn save_webp(img: &::image::RgbImage, path: &Path) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    img.write_with_encoder(::image::codecs::webp::WebPEncoder::new_lossless(file))
        .unwrap();
}

/// The slides, hammer-ons and pull-offs drawn.
fn techniques(tab: &Tab) -> Vec<String> {
    let mut out = vec![];
    for bar in tab.blocks.iter().flat_map(|b| &b.bars) {
        let notes: Vec<&TabNote> = bar.events.iter().flat_map(|e| &e.notes).collect();
        for (i, n) in notes.iter().enumerate() {
            let Some(t) = n.technique else { continue };
            let next = notes[i + 1..]
                .iter()
                .find(|m| m.string == n.string)
                .unwrap_or_else(|| panic!("bar {}: technique to nowhere", bar.number));
            let kind = match t {
                Technique::Slide | Technique::ShiftSlide => "slide",
                Technique::Hammer => "hammer",
                Technique::Pull => "pull",
            };
            out.push(format!(
                "  {{\"bar\": {}, \"string\": {}, \"from\": {}, \"to\": {}, \"kind\": \"{kind}\"}}",
                bar.number, n.string, n.fret, next.fret
            ));
        }
    }
    out
}

/// The files of a processed song, for the timing tests, and the true times. With
/// `playhead_seen`, `pages.json` has the playhead track. `old_timings.json` is what a
/// timing from the image alone gave: each page's time spread over its bars, ignoring
/// the margins, and (without a playhead, as when the tab slides) shifted.
fn write_timing(dir: &Path, sheets: &[Sheet], text: &str, playhead_seen: bool) {
    std::fs::create_dir_all(dir).unwrap();
    let mut pages_json = vec![];
    let mut onsets = vec![];
    let mut confidence = vec![];
    let mut old = vec![];
    let (mut bar_truth, mut note_truth) = (BTreeMap::new(), BTreeMap::new());
    let height = sheets[0].strip.h as f64;
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let mut played = 0;
    for (index, sheet) in sheets.iter().enumerate() {
        let track: Vec<[f64; 2]> = if playhead_seen {
            (0..)
                .map(|i| sheet.start + i as f64 / FPS)
                .take_while(|&t| t < sheet.end)
                .map(|t| [t, round(playhead(sheet, t).1 as f64 / W as f64)])
                .collect()
        } else {
            vec![]
        };
        pages_json.push(json!({
            "index": index, "start": sheet.start, "end": sheet.end - 1.0 / FPS,
            "strip": "", "frame": "", "label": sheet.label, "playhead": track,
        }));
        let new: Vec<&Placed> = sheet.bars.iter().filter(|b| b.new).collect();
        // the page's time spread from the left edge of the tab to its right
        let (from, to) = (if index == 0 { 0 } else { new[0].x0 }, W as i64);
        let shift = if playhead_seen {
            0.0
        } else {
            [0.6, -0.4, 0.9, -0.7, 0.3][index % 5]
        };
        for b in new {
            let n = b.bar.events.len();
            // the downbeat is the first note: the lead of a recording
            let start = 1.0 + played as f64 * BAR;
            played += 1;
            let times: Vec<f64> = (0..n)
                .map(|e| round(start + BAR * e as f64 / n as f64))
                .collect();
            for (e, ev) in b.bar.events.iter().enumerate() {
                if ev.notes.iter().any(|n| !n.tied) {
                    // a few ms off, like heard onsets
                    let jitter = ((played * 7 + e * 3) % 5) as f64 * 0.006 - 0.012;
                    onsets.push([round(times[e] + jitter), 0.9]);
                }
                for (k, note) in ev.notes.iter().enumerate() {
                    confidence.push(json!({
                        "bar": b.bar.number, "event": e, "note": k, "fret": note.fret,
                        "string": note.string, "confidence": 1.0, "page": index,
                        "bbox": [(b.xs[e] - 6) as f64 / W as f64, 0.5, 12.0 / W as f64,
                                 16.0 / height],
                    }));
                }
            }
            // a stray sound between two notes
            if played % 3 == 0 {
                onsets.push([round(start + BAR * 0.55), 0.1]);
            }
            let spread = |x: i64| {
                sheet.start
                    + shift
                    + (sheet.end - sheet.start) * (x - from) as f64 / (to - from) as f64
            };
            old.push(json!({
                "bar": b.bar.number, "start": round(spread(b.x0)), "end": round(spread(b.x1)),
                "page": index,
                "notes": b.xs.iter().map(|&x| round(spread(x))).collect::<Vec<_>>(),
            }));
            bar_truth.insert(b.bar.number.to_string(), times[0]);
            note_truth.insert(b.bar.number.to_string(), times);
        }
    }
    // (the video starts 1 s before the music)
    for p in &mut pages_json {
        for key in ["start", "end"] {
            p[key] = json!(round(p[key].as_f64().unwrap() + 1.0));
        }
        for s in p["playhead"].as_array_mut().unwrap() {
            s[0] = json!(round(s[0].as_f64().unwrap() + 1.0));
        }
    }
    for b in &mut old {
        for key in ["start", "end"] {
            b[key] = json!(round(b[key].as_f64().unwrap() + 1.0));
        }
        for t in b["notes"].as_array_mut().unwrap() {
            *t = json!(round(t.as_f64().unwrap() + 1.0));
        }
    }
    onsets.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let write = |name: &str, v: Value| {
        std::fs::write(dir.join(name), serde_json::to_string(&v).unwrap() + "\n").unwrap();
    };
    write("pages.json", json!(pages_json));
    write("onsets.json", json!({ "onsets": onsets }));
    write(
        "confidence.json",
        json!({ "threshold": 0.7, "notes": confidence }),
    );
    write("old_timings.json", json!({ "bars": old }));
    write(
        "truth.json",
        json!({ "bars": bar_truth, "notes": note_truth }),
    );
    std::fs::write(dir.join("tab.txt"), text).unwrap();
}

fn main() {
    let names: Vec<String> = std::env::args().skip(1).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fonts = Fonts {
        digits: font("DejaVu Sans Mono", false),
        bold: font("Libertinus Serif", true),
    };
    if let [cmd, out] = &names[..]
        && cmd == "tutorial"
    {
        tutorial::run(Path::new(out), &root, &fonts);
        return;
    }
    let engine = ocr::default_engine().expect("OCR engine");
    let mut failed = false;
    for spec in CASES {
        if !names.is_empty() && !names.iter().any(|n| n == spec.name) {
            continue;
        }
        let dir = root.join("tests/cases").join(spec.name);
        let source = std::fs::read_to_string(dir.join("tab.txt")).expect("tab.txt");
        let tab = tabtext::parse(&source).expect("tab.txt");
        assert_eq!(tab.to_string(), source, "tab.txt is not in printed form");
        let sheets = sheets(spec.style, &fonts, &tab);
        let video = dir.join("video.mp4");
        write_video(&video, spec.style, &fonts, &sheets);

        // the strips the pipeline makes from this video
        let tmp = std::env::temp_dir().join(format!("vtt-synth-{}", spec.name));
        let found = pages::extract_pages(
            &video,
            &tmp,
            &pages::Options::default(),
            engine.as_ref(),
            &mut |_| {},
            &mut |_| {},
        )
        .unwrap();
        let strips = dir.join("strips");
        let _ = std::fs::remove_dir_all(&strips);
        std::fs::create_dir_all(&strips).unwrap();
        for p in &found {
            let img = ::image::open(&p.strip).unwrap().to_rgb8();
            save_webp(&img, &strips.join(format!("page_{:03}.webp", p.index)));
        }
        let _ = std::fs::remove_dir_all(&tmp);
        let drawn: Vec<(f64, f64, &str)> = sheets
            .iter()
            .map(|s| (s.start, s.end - 1.0 / FPS, s.label.as_str()))
            .collect();
        let same = found.len() == drawn.len()
            && found.iter().zip(&drawn).all(|(f, d)| {
                (f.start - d.0).abs() <= 1.0 && (f.end - d.1).abs() <= 1.0 && f.label == d.2
            });
        if !same {
            let got: Vec<_> = found.iter().map(|p| (p.start, p.end, &p.label)).collect();
            eprintln!("{}: pages found {got:?}\n  drawn {drawn:?}", spec.name);
            failed = true;
        }

        let rows: Vec<String> = drawn
            .iter()
            .map(|p| format!("    [{:?}, {:?}, {}]", p.0, p.1, json!(p.2)))
            .collect();
        std::fs::write(
            dir.join("case.json"),
            format!(
                "{{\n  \"title\": {},\n  \"uploader\": {},\n  \"time_tolerance\": 1.0,\n  \"pages\": [\n{}\n  ]\n}}\n",
                json!(spec.title),
                json!(UPLOADER),
                rows.join(",\n")
            ),
        )
        .unwrap();
        let (title, music, arranged) = typst::song_meta(spec.title, UPLOADER);
        std::fs::write(
            dir.join("song.typ"),
            typst::to_typst(&source, &title, &music, &arranged),
        )
        .unwrap();
        let list = techniques(&tab);
        if !list.is_empty() {
            std::fs::write(
                dir.join("techniques.json"),
                format!("[\n{}\n]\n", list.join(",\n")),
            )
            .unwrap();
        }
        if let Some(playhead_seen) = spec.timing {
            let out = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/data/timing")
                .join(spec.name);
            write_timing(&out, &sheets, &source, playhead_seen);
        }
        println!("{}: {} pages", spec.name, sheets.len());
    }
    drop(engine);
    if failed {
        std::process::exit(1);
    }
}
