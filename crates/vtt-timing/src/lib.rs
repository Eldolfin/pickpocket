//! When each bar is played in the video (`timings.json`), so the UI can seek the video to
//! a bar and highlight the bar being played.
//!
//! Two sources: the video's image and its audio. The audio leads; the image gives the
//! order of the bars, where the notes sit in each bar, and coarse times.
//!
//! From the image ([`video_timings`], kept in `video_timings.json`): per page, the
//! playhead track recorded during page detection ([`Page::playhead`]: time, x) is turned
//! into a piecewise-linear map from strip x to time, anchored at the page's start (staff
//! start) and end (staff end); without a usable track the page time is spread linearly
//! over the staff (rough: tabs that scroll or slide between pages are shown longer or
//! shorter than they're played). A page played more than once in a row (a repeat
//! without a page flip) shows as several passes of the playhead, each giving the bars it
//! covers one occurrence. Each note (event) of a bar gets a time the same way, from its
//! x on the strip.
//!
//! With the audio's onsets ([`crate::onsets`]), [`refine`] puts each note of the tab on
//! the attack that plays its pitch (`align`). When that doesn't work (no pitches kept,
//! or the audio doesn't follow the tab), it times the bars on the onsets alone: bars last about the same time (tempo continuity), notes sit in their bar as on
//! the strip, and each plucked note should fall on an onset heard. A dynamic programming
//! search over every bar's start and duration finds the timing that best explains the
//! onsets, staying near the image's times (loosely when they come without a playhead);
//! then each note is snapped to its onset. Without usable audio (none, talking, a
//! backing track that doesn't follow the tab), the image's times are kept, only
//! smoothed to a steady tempo.

mod align;
pub mod onsets;

use crate::onsets::Onsets;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use vtt_bars::Merged;
use vtt_model::{Confidence, Page, Tab};
use vtt_strip::StripTab;

/// Version of the timing written in `timings.json`: songs timed by an older one are
/// re-timed from their files (see `vtt_pipeline::retime`).
pub const VERSION: u32 = 3;

/// MIDI notes of the open strings 1 (high e) .. 6 (low E) in standard tuning.
pub const STANDARD: [u8; 6] = [64, 59, 55, 50, 45, 40];

/// One playing of a bar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarTiming {
    /// Bar number (as in `tab.txt`).
    pub bar: i64,
    /// Seconds.
    pub start: f64,
    pub end: f64,
    /// Index of the video page it was read from.
    pub page: usize,
    /// When each event (note or chord, in `tab.txt` order) of the bar starts, seconds:
    /// from the notes' positions on the strip, refined on the audio's onsets when they
    /// match (see [`refine`]). Empty when unknown (older songs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<f64>,
}

/// All bar playings of a song, in playing order (`timings.json`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Timings {
    /// [`VERSION`] of the timing that wrote it (0: older).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub version: u32,
    pub bars: Vec<BarTiming>,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// A bar playing as the video's image shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoBar {
    #[serde(flatten)]
    pub timing: BarTiming,
    /// Where each event sits in the bar, as a fraction of the bar's width (barline to
    /// barline).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub x: Vec<f64>,
    /// The times follow a playhead seen in the video (else they are only the page's
    /// time spread over the staff).
    #[serde(default)]
    pub playhead: bool,
    /// The bar's width as a fraction of the strip's (0: unknown).
    #[serde(default)]
    pub width: f64,
}

/// The bar playings of a song as the video's image shows them, in playing order
/// (`video_timings.json`): what [`refine`] starts from.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct VideoTimings {
    pub bars: Vec<VideoBar>,
}

impl VideoTimings {
    /// Rebuilt from a `timings.json` written before `video_timings.json` existed.
    /// `positions` ([`strip_positions`]) gives where the notes sit on the strips; for
    /// bars without them, they are read back from the note times. `pages` tells which
    /// pages had a playhead.
    pub fn from_timings(timings: &Timings, pages: &[Page], positions: &Positions) -> Self {
        let bars = timings
            .bars
            .iter()
            .map(|b| {
                let n = b.notes.len();
                let x = match positions.get(&b.bar) {
                    Some((page, xs)) if xs.len() == n && n > 0 => {
                        // up to the next bar's first note, if on the same strip
                        let next = positions
                            .get(&(b.bar + 1))
                            .filter(|(p, next)| p == page && !next.is_empty())
                            .map(|(_, next)| next[0] - xs[0]);
                        let mut gaps: Vec<f64> = xs.windows(2).map(|w| w[1] - w[0]).collect();
                        let span = xs[n - 1] - xs[0] + median(&mut gaps).unwrap_or(0.0);
                        let width = next.filter(|w| *w > 0.0).unwrap_or(span);
                        if width > 0.0 {
                            xs.iter().map(|x| ((x - xs[0]) / width).max(0.0)).collect()
                        } else {
                            vec![]
                        }
                    }
                    // from the times, the first note on the downbeat (the bar's start
                    // can be the page's, long before)
                    _ => match b.notes.first() {
                        Some(&first) if b.end > first => b
                            .notes
                            .iter()
                            .map(|t| ((t - first) / (b.end - first)).clamp(0.0, 1.0))
                            .collect(),
                        _ => vec![],
                    },
                };
                let playhead = pages
                    .iter()
                    .find(|p| p.index == b.page)
                    .is_some_and(|p| !passes(&p.playhead).is_empty());
                VideoBar {
                    timing: b.clone(),
                    x,
                    playhead,
                    width: 0.0,
                }
            })
            .collect();
        Self { bars }
    }

    /// The image's times as they are.
    pub fn to_timings(&self) -> Timings {
        Timings {
            version: 0,
            bars: self.bars.iter().map(|b| b.timing.clone()).collect(),
        }
    }
}

/// Where the events of each bar sit on a strip: bar number -> (page index, x of each
/// event as a fraction of the strip's width).
pub type Positions = BTreeMap<i64, (usize, Vec<f64>)>;

/// The [`Positions`] of the notes read (`confidence.json`: their boxes on the strip
/// they were read on). Bars with an event without a box are left out.
pub fn strip_positions(confidence: &Confidence) -> Positions {
    // bar -> page, per event (sum of x, count)
    let mut acc: BTreeMap<i64, (usize, Vec<(f64, usize)>)> = BTreeMap::new();
    let mut incomplete = vec![];
    for n in &confidence.notes {
        let (Some(page), Some(b)) = (n.page, n.bbox) else {
            incomplete.push(n.bar);
            continue;
        };
        let (_, events) = acc.entry(n.bar).or_insert((page, vec![]));
        if events.len() <= n.event {
            events.resize(n.event + 1, (0.0, 0));
        }
        events[n.event].0 += (b[0] + b[2] / 2.0) as f64;
        events[n.event].1 += 1;
    }
    acc.into_iter()
        .filter(|(bar, (_, events))| !incomplete.contains(bar) && events.iter().all(|e| e.1 > 0))
        .map(|(bar, (page, events))| {
            let xs = events.iter().map(|e| e.0 / e.1 as f64).collect();
            (bar, (page, xs))
        })
        .collect()
}

/// What [`refine`] needs to know of a bar of the tab.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BarInfo {
    /// Per event: whether a note is plucked (not only tied ones), so heard.
    pub plucked: Vec<bool>,
    /// Starts or ends a repeat.
    pub repeat: bool,
    /// Per event: (string, fret) of each plucked note.
    pub frets: Vec<Vec<(u8, u32)>>,
}

/// [`BarInfo`] by bar number.
pub type BarInfos = BTreeMap<i64, BarInfo>;

/// The [`BarInfo`]s of bars read from the strips.
pub fn infos_from_merged(merged: &Merged) -> BarInfos {
    merged
        .iter()
        .map(|(&n, b)| {
            let info = BarInfo {
                plucked: b
                    .events
                    .iter()
                    .map(|e| e.notes.iter().any(|n| !n.tied))
                    .collect(),
                repeat: b.repeat_start || b.repeat_end,
                frets: b
                    .events
                    .iter()
                    .map(|e| {
                        let plucked = e.notes.iter().filter(|n| !n.tied);
                        plucked.map(|n| (n.string, n.fret)).collect()
                    })
                    .collect(),
            };
            (n, info)
        })
        .collect()
}

/// The [`BarInfo`]s of a tab (`tab.txt`, maybe edited).
pub fn infos_from_tab(tab: &Tab) -> BarInfos {
    tab.blocks
        .iter()
        .flat_map(|b| &b.bars)
        .map(|b| {
            let info = BarInfo {
                plucked: b
                    .events
                    .iter()
                    .map(|e| e.notes.iter().any(|n| !n.tied))
                    .collect(),
                repeat: b.repeat_start || b.repeat_end.is_some(),
                frets: b
                    .events
                    .iter()
                    .map(|e| {
                        let plucked = e.notes.iter().filter(|n| !n.tied);
                        plucked.map(|n| (n.string, n.fret)).collect()
                    })
                    .collect(),
            };
            (b.number, info)
        })
        .collect()
}

/// A sample further than this (fraction of the width) from both neighbours, on the same
/// side, is a misdetection.
const SPIKE: f64 = 0.2;
/// The playhead moving back by more than this starts a new pass.
const JUMP: f64 = 0.15;
/// Passes need this many samples and this much movement to be trusted.
const MIN_PASS: usize = 3;
const MIN_SPAN: f64 = 0.1;
/// How far past its last sample a pass that is followed by another one is extended.
const TAIL: f64 = 0.02;
/// Bars must overlap a pass by this much (fraction of the width) to be played in it.
const OVERLAP: f64 = 0.005;

/// Image timings of all bars kept in the tab (`merged`), in playing order. `pages` and
/// `tabs` go together, the tabs after [`vtt_bars::merge_bars`] (final bar numbers).
pub fn video_timings(pages: &[Page], tabs: &[StripTab], merged: &Merged) -> VideoTimings {
    let mut bars: Vec<VideoBar> = pages
        .iter()
        .zip(tabs)
        .flat_map(|(p, t)| page_timings(p, t))
        .filter(|b| merged.contains_key(&b.timing.bar))
        .map(|mut b| {
            // a page that reads the bar differently: spread the notes kept evenly
            let n = merged[&b.timing.bar].events.len();
            if b.timing.notes.len() != n {
                let t = &mut b.timing;
                t.notes = (0..n)
                    .map(|i| round2(t.start + (t.end - t.start) * i as f64 / n as f64))
                    .collect();
                b.x = (0..n).map(|i| i as f64 / n as f64).collect();
            }
            b
        })
        .collect();
    bars.sort_by(|a, b| a.timing.start.total_cmp(&b.timing.start)); // stable
    VideoTimings { bars }
}

/// Image timings of the numbered bars of one page.
pub fn page_timings(page: &Page, tab: &StripTab) -> Vec<VideoBar> {
    let w = tab.image.w.max(1) as f64;
    let staff = (tab.staff_x.0 as f64 / w, tab.staff_x.1 as f64 / w);
    let numbered: Vec<_> = tab.bars.iter().filter(|b| b.number.is_some()).collect();
    let bars: Vec<(i64, f64, f64)> = numbered
        .iter()
        .filter_map(|b| Some((b.number?, b.x0 as f64 / w, b.x1 as f64 / w)))
        .collect();
    let notes: Vec<Vec<f64>> = numbered
        .iter()
        .map(|b| b.events.iter().map(|e| e.x / w).collect())
        .collect();
    let playhead = !passes(&page.playhead).is_empty();
    bar_note_times(page.start, page.end, &page.playhead, staff, &bars, &notes)
        .into_iter()
        .map(|(bar, start, end, times)| {
            let b = numbered.iter().find(|b| b.number == Some(bar));
            let x = b
                .map(|b| {
                    let w = (b.x1 - b.x0).max(1) as f64;
                    b.events.iter().map(|e| (e.x - b.x0 as f64) / w).collect()
                })
                .unwrap_or_default();
            VideoBar {
                timing: BarTiming {
                    bar,
                    start: round2(start),
                    end: round2(end),
                    page: page.index,
                    notes: times.into_iter().map(round2).collect(),
                },
                x,
                playhead,
                width: b.map_or(0.0, |b| (b.x1 - b.x0) as f64 / w),
            }
        })
        .collect()
}

/// How far (s) from its expected time an onset can be a note's attack.
const MATCH_WINDOW: f64 = 0.12;
/// Below this share of plucked notes on an onset, the audio is not used (no audio,
/// talking, backing track...).
const MIN_AUDIO_MATCH: f64 = 0.3;
/// Share of a bar's plucked notes that must match an onset for them to be snapped.
const MIN_BAR_MATCH: f64 = 0.5;

/// Resolution of the bar start search (s), and how far from the image's time a bar
/// can start.
const STEP: f64 = 0.02;
const WINDOW: f64 = 4.0;
/// Bar durations searched: steps of this (log) around the typical one, this many each
/// way (x0.6 to x1.65), and by at most this many steps from one bar to the next.
const TEMPO_STEP: f64 = 0.02;
const TEMPO_STEPS: usize = 25;
const MAX_TEMPO_CHANGE: usize = 3;
/// Cost of a tempo change of [`TEMPO_STEP`] between two bars.
const TEMPO_COST: f64 = 0.4;
/// Cost of a pause between two bars (the next one starts later than the tempo says),
/// and of anything else (the next bar starting before the previous one ends).
const BREAK_COST: f64 = 4.0;
const ESCAPE_COST: f64 = 30.0;
/// How far a note can be from an onset to be on it (s, gaussian sigma), and how much
/// a weak onset counts (strength 0) compared to a strong one (1).
const ONSET_SIGMA: f64 = 0.04;
const WEAK_ONSET: f64 = 0.4;
/// How far a bar start can be from the image's time (s, sigma), with or without a
/// playhead seen in the video, and the cost of one sigma.
const PRIOR_PLAYHEAD: f64 = 0.4;
const PRIOR_PAGE: f64 = 1.5;
const PRIOR_COST: f64 = 0.5;

/// What [`refine`] did.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Refined {
    /// Whether the audio was used.
    pub audio: bool,
    /// Plucked notes on an onset, out of `notes`.
    pub matched: usize,
    pub notes: usize,
    /// Bar playings whose notes were snapped to the onsets, out of `total`.
    pub bars: usize,
    pub total: usize,
    /// Typical bar duration found (s).
    pub bar_duration: f64,
}

/// A bar playing being timed.
#[derive(Debug, Clone)]
struct Playing {
    bar: i64,
    page: usize,
    start: f64,
    end: f64,
    /// When the image has its downbeat: its first note, if any.
    downbeat: f64,
    /// Event positions in the bar (fractions), and which are plucked.
    x: Vec<f64>,
    plucked: Vec<bool>,
    playhead: bool,
    width: f64,
}

/// Time the bars of `video` (the image's timings) on the audio's `onsets`, for the bars
/// of the tab (`infos`; all of `video` when empty), with the strings tuned to `open`
/// ([`STANDARD`]). See the module doc.
pub fn refine(
    video: &VideoTimings,
    infos: &BarInfos,
    onsets: Option<&Onsets>,
    open: [u8; 6],
) -> (Timings, Refined) {
    let plays = playings(video, infos);
    if let Some(timed) = onsets.and_then(|o| align::timings(&plays, infos, o, open)) {
        return timed;
    }
    let mut out = Refined {
        total: plays.len(),
        ..Default::default()
    };
    if plays.is_empty() {
        return (
            Timings {
                version: VERSION,
                bars: vec![],
            },
            out,
        );
    }
    let onsets: Vec<[f64; 2]> = onsets
        .map(|o| o.onsets.clone())
        .filter(|o| !o.is_empty() && o.windows(2).all(|w| w[0][0] <= w[1][0]))
        .unwrap_or_default();
    let times: Vec<f64> = onsets.iter().map(|o| o[0]).collect();
    let strength: Vec<f64> = onsets.iter().map(|o| o[1]).collect();
    let field = Field::new(&onsets);
    let duration = typical_duration(&plays);
    out.bar_duration = round2(duration);
    out.notes = plays
        .iter()
        .map(|p| p.plucked.iter().filter(|&&q| q).count())
        .sum();
    let mut placed = search(&plays, duration, (!times.is_empty()).then_some(&field));
    let on = plays
        .iter()
        .zip(&placed)
        .flat_map(|(p, &(s, d))| {
            let f = offsets(p);
            p.plucked
                .iter()
                .zip(f)
                .filter(|(q, _)| **q)
                .map(move |(_, f)| s + d * f)
                .collect::<Vec<_>>()
        })
        .filter(|&t| field.at(t) > 0.5)
        .count();
    out.audio = out.notes > 0 && on as f64 >= MIN_AUDIO_MATCH * out.notes as f64;
    if !out.audio && !times.is_empty() {
        placed = search(&plays, duration, None);
    }
    let mut bars: Vec<BarTiming> = vec![];
    for (k, (p, &(s, d))) in plays.iter().zip(&placed).enumerate() {
        // until the next bar, if it follows on
        let end = match placed.get(k + 1) {
            Some(&(next, _)) if (next - (s + d)).abs() < 1.5 * STEP => next,
            _ => s + d,
        };
        let expected: Vec<f64> = offsets(p).iter().map(|f| s + d * f).collect();
        let mut notes = expected.clone();
        if out.audio {
            let (found, snapped) = snap(&expected, &p.plucked, s, end, &times, &strength);
            out.matched += found;
            if let Some(n) = snapped {
                notes = n;
                out.bars += 1;
            }
        }
        // the bar starts with its first note when heard a little early
        let start = notes.first().map_or(s, |&n| n.min(s));
        let mut last = start;
        for t in &mut notes {
            last = t.clamp(last, end.max(last));
            *t = round2(last);
        }
        if let Some(prev) = bars.last_mut()
            && prev.end > round2(start)
        {
            prev.end = round2(start);
        }
        bars.push(BarTiming {
            bar: p.bar,
            start: round2(start),
            end: round2(end),
            page: p.page,
            notes,
        });
    }
    (
        Timings {
            version: VERSION,
            bars,
        },
        out,
    )
}

/// The bar playings of `video` kept in the tab, in playing order, without the copies
/// of a bar shown on two pages (tabs that scroll or slide show the bars at a page's
/// edge twice): a bar going back in the order is a repeat only if the tab marks one or
/// a playhead was seen playing it again.
fn playings(video: &VideoTimings, infos: &BarInfos) -> Vec<Playing> {
    let mut plays: Vec<Playing> = video
        .bars
        .iter()
        .filter(|b| infos.is_empty() || infos.contains_key(&b.timing.bar))
        .map(|b| {
            let t = &b.timing;
            let plucked = match infos.get(&t.bar) {
                Some(i) => i.plucked.clone(),
                None => vec![true; t.notes.len().max(b.x.len())],
            };
            let n = plucked.len();
            let x = if b.x.len() == n {
                b.x.clone()
            } else if t.notes.len() == n && t.end > t.start {
                t.notes
                    .iter()
                    .map(|n| ((n - t.start) / (t.end - t.start)).clamp(0.0, 1.0))
                    .collect()
            } else {
                (0..n).map(|i| i as f64 / n as f64).collect()
            };
            let downbeat = match t.notes.first() {
                Some(&n) if n >= t.start && n <= t.end => n,
                _ => t.start,
            };
            Playing {
                bar: t.bar,
                page: t.page,
                start: t.start,
                downbeat,
                end: t.end.max(t.start),
                x,
                plucked,
                playhead: b.playhead,
                width: b.width,
            }
        })
        .collect();
    plays.sort_by(|a, b| a.start.total_cmp(&b.start)); // stable
    let mut lengths: Vec<f64> = plays.iter().map(|p| p.end - p.start).collect();
    let median = median(&mut lengths).unwrap_or(0.0);
    let longest = |bar: i64| {
        plays
            .iter()
            .filter(|p| p.bar == bar)
            .map(|p| p.end - p.start)
            .fold(0.0, f64::max)
    };
    // a bar barely seen on a page, shown longer elsewhere
    let keep: Vec<bool> = plays
        .iter()
        .map(|p| {
            let len = p.end - p.start;
            len >= 0.25 * median || len >= longest(p.bar)
        })
        .collect();
    let repeat = |a: i64, b: i64| infos.range(a..=b).any(|(_, i)| i.repeat);
    let mut out: Vec<Playing> = vec![];
    for (p, keep) in plays.into_iter().zip(keep) {
        if !keep {
            continue;
        }
        if let Some(last) = out.last()
            && p.bar <= last.bar
            && !(p.playhead && last.playhead)
            && !repeat(p.bar, last.bar)
        {
            continue;
        }
        out.push(p);
    }
    out
}

fn median(v: &mut [f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    Some(v[v.len() / 2])
}

/// The typical bar duration of the image's timings: how fast the bars go by over a few
/// bars (a page's time is right on average even when it's wrong bar by bar).
fn typical_duration(plays: &[Playing]) -> f64 {
    let n = plays.len();
    let k = n.saturating_sub(1).min(8);
    let mut slopes: Vec<f64> = if k == 0 {
        vec![]
    } else {
        (0..n - k)
            .map(|i| (plays[i + k].downbeat - plays[i].downbeat) / k as f64)
            .filter(|d| *d > 0.0)
            .collect()
    };
    let mut lengths: Vec<f64> = plays
        .iter()
        .map(|p| p.end - p.start)
        .filter(|d| *d > 0.0)
        .collect();
    median(&mut slopes)
        .or_else(|| median(&mut lengths))
        .unwrap_or(2.0)
        .max(0.3)
}

/// When each event of a bar starts, as a fraction of the bar's duration from its
/// downbeat. Tabs space notes roughly by duration but lay out the margins around the
/// barlines their own way, so the notes are placed relative to each other: the first
/// one on the downbeat (unless it's far from the barline: a rest first), the last one
/// lasting as long as a typical gap between notes (the space before the barline says
/// little: tabs pad it their own way).
fn offsets(p: &Playing) -> Vec<f64> {
    const MARGIN: f64 = 0.12;
    let x = &p.x;
    let (Some(&first), Some(&last)) = (x.first(), x.last()) else {
        return vec![];
    };
    let lead = if first > 0.3 { first - MARGIN } else { 0.0 };
    let mut gaps: Vec<f64> = x.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect();
    let tail = match median(&mut gaps) {
        Some(g) if g > 0.0 => g,
        _ => (1.0 - last).max(0.1),
    };
    let total = lead + (last - first).max(0.0) + tail;
    x.iter()
        .map(|x| ((lead + x - first) / total).max(0.0))
        .collect()
}

/// How much an onset is heard at each time: 1 on a strong onset, less on weak ones,
/// fading over [`ONSET_SIGMA`].
struct Field {
    values: Vec<f32>,
}

impl Field {
    const RES: f64 = 0.01;

    fn new(onsets: &[[f64; 2]]) -> Self {
        let end = onsets.last().map_or(0.0, |o| o[0]) + 1.0;
        let mut values = vec![0f32; (end / Self::RES) as usize + 1];
        let reach = (3.0 * ONSET_SIGMA / Self::RES).ceil() as i64;
        for o in onsets {
            let w = WEAK_ONSET + (1.0 - WEAK_ONSET) * o[1].clamp(0.0, 1.0);
            let c = (o[0] / Self::RES).round() as i64;
            for i in (c - reach).max(0)..=(c + reach).min(values.len() as i64 - 1) {
                let d = (i as f64 * Self::RES - o[0]) / ONSET_SIGMA;
                let v = (w * (-0.5 * d * d).exp()) as f32;
                let slot = &mut values[i as usize];
                *slot = slot.max(v);
            }
        }
        Self { values }
    }

    fn at(&self, t: f64) -> f64 {
        let i = (t / Self::RES).round();
        if i < 0.0 {
            return 0.0;
        }
        self.values.get(i as usize).copied().unwrap_or(0.0) as f64
    }
}

/// Start and duration of each bar playing: the dynamic programming search over (start,
/// duration) of each bar in turn, the next bar starting when the previous one ends (or
/// later, at a cost). Costs: plucked notes off the onsets (when `field` is given), tempo
/// changes, and distance from the image's times.
fn search(plays: &[Playing], duration: f64, field: Option<&Field>) -> Vec<(f64, f64)> {
    let ns = (2.0 * WINDOW / STEP).round() as usize + 1;
    let nd = 2 * TEMPO_STEPS + 1;
    let durations: Vec<f64> = (0..nd)
        .map(|i| duration * ((i as f64 - TEMPO_STEPS as f64) * TEMPO_STEP).exp())
        .collect();
    // on one grid for all bars, so that bar ends land on the next bar's starts
    let origin = |b: usize| ((plays[b].downbeat - WINDOW) / STEP).floor() * STEP;
    let at = |b: usize, s: usize| origin(b) + s as f64 * STEP;
    let local = |b: usize, f: &[f64]| -> Vec<f64> {
        let p = &plays[b];
        let sigma = if p.playhead {
            PRIOR_PLAYHEAD
        } else {
            PRIOR_PAGE
        };
        let mut cost = vec![0.0; ns * nd];
        for s in 0..ns {
            let t = at(b, s);
            let z = ((t - p.downbeat) / sigma).abs();
            let prior = PRIOR_COST * if z < 1.0 { 0.5 * z * z } else { z - 0.5 };
            for (i, d) in durations.iter().enumerate() {
                let mut c = prior;
                if let Some(field) = field {
                    for (k, f) in f.iter().enumerate() {
                        if p.plucked[k] {
                            c += 1.0 - field.at(t + d * f);
                        }
                    }
                }
                cost[s * nd + i] = c;
            }
        }
        cost
    };
    const NONE: u32 = u32::MAX;
    let mut back: Vec<Vec<u32>> = Vec::with_capacity(plays.len());
    let mut cost = local(0, &offsets(&plays[0]));
    back.push(vec![NONE; ns * nd]);
    for (b, play) in plays.iter().enumerate().skip(1) {
        let here = local(b, &offsets(play));
        let mut best = vec![f64::INFINITY; ns * nd];
        let mut from = vec![NONE; ns * nd];
        // pauses: the best way to have ended by each start of this bar
        let mut ended = vec![(f64::INFINITY, NONE); ns];
        let mut escape = (f64::INFINITY, NONE);
        for s in 0..ns {
            for i in 0..nd {
                let c = cost[s * nd + i];
                if !c.is_finite() {
                    continue;
                }
                let state = (s * nd + i) as u32;
                if c < escape.0 {
                    escape = (c, state);
                }
                let next = (at(b - 1, s) + durations[i] - origin(b)) / STEP;
                let n = next.round();
                if n >= 0.0 && (n as usize) < ns {
                    let n = n as usize;
                    let lo = i.saturating_sub(MAX_TEMPO_CHANGE);
                    let hi = (i + MAX_TEMPO_CHANGE).min(nd - 1);
                    for j in lo..=hi {
                        let dj = (j as f64 - i as f64).abs();
                        let v = c + TEMPO_COST * dj * dj;
                        if v < best[n * nd + j] {
                            best[n * nd + j] = v;
                            from[n * nd + j] = state;
                        }
                    }
                }
                let e = next.ceil().max(0.0) as usize;
                if e < ns && c < ended[e].0 {
                    ended[e] = (c, state);
                }
            }
        }
        for s in 1..ns {
            if ended[s - 1].0 < ended[s].0 {
                ended[s] = ended[s - 1];
            }
        }
        for (s, &(ended_cost, ended_from)) in ended.iter().enumerate() {
            for j in 0..nd {
                let k = s * nd + j;
                if ended_cost + BREAK_COST < best[k] {
                    best[k] = ended_cost + BREAK_COST;
                    from[k] = ended_from;
                }
                if escape.0 + ESCAPE_COST < best[k] {
                    best[k] = escape.0 + ESCAPE_COST;
                    from[k] = escape.1;
                }
                best[k] += here[k];
            }
        }
        cost = best;
        back.push(from);
    }
    let mut state = (0..ns * nd)
        .min_by(|&a, &b| cost[a].total_cmp(&cost[b]))
        .unwrap_or(0) as u32;
    let mut out = vec![(0.0, 0.0); plays.len()];
    for b in (0..plays.len()).rev() {
        let (s, i) = (state as usize / nd, state as usize % nd);
        out[b] = (at(b, s), durations[i]);
        state = back[b][state as usize];
        if state == NONE && b > 0 {
            // unreachable: every state of a later bar has a predecessor
            state = 0;
        }
    }
    out
}

/// The notes of a bar snapped to the onsets (`times`, `strength`) around their
/// `expected` times: (plucked notes on an onset, the times when enough are). Notes
/// without an onset (or not plucked) are placed between the matched ones.
fn snap(
    expected: &[f64],
    plucked: &[bool],
    start: f64,
    end: f64,
    times: &[f64],
    strength: &[f64],
) -> (usize, Option<Vec<f64>>) {
    let notes: Vec<(usize, f64)> = (0..expected.len())
        .filter(|&i| plucked[i])
        .map(|i| (i, expected[i]))
        .collect();
    if notes.is_empty() {
        return (0, None);
    }
    let lo = times.partition_point(|&t| t < start - MATCH_WINDOW);
    let hi = times.partition_point(|&t| t <= end + MATCH_WINDOW);
    let expect: Vec<f64> = notes.iter().map(|n| n.1).collect();
    let matched = align(&expect, &times[lo..hi], &strength[lo..hi]);
    let found = matched.iter().filter(|m| m.is_some()).count();
    if found == 0 || (found as f64) < MIN_BAR_MATCH * notes.len() as f64 {
        return (found, None);
    }
    // (event index, expected, heard)
    let anchors: Vec<(usize, f64, f64)> = notes
        .iter()
        .zip(&matched)
        .filter_map(|(&(i, e), m)| m.map(|j| (i, e, times[lo + j])))
        .collect();
    let out = (0..expected.len())
        .map(|i| {
            let e = expected[i];
            match anchors.iter().position(|a| a.0 >= i) {
                Some(k) if anchors[k].0 == i => anchors[k].2,
                Some(0) => e + anchors[0].2 - anchors[0].1,
                None => {
                    let a = anchors[anchors.len() - 1];
                    e + a.2 - a.1
                }
                Some(k) => {
                    let (a, c) = (anchors[k - 1], anchors[k]);
                    if c.1 > a.1 {
                        a.2 + (c.2 - a.2) * (e - a.1) / (c.1 - a.1)
                    } else {
                        a.2
                    }
                }
            }
        })
        .collect();
    (found, Some(out))
}

/// Monotonic matching of `expected` note times to onset `times` (both sorted, with
/// the onsets' `strength`): for each note, the index of its onset, if any. Extra onsets
/// are free, a note without onset costs 1, a match less: its squared distance relative
/// to the note's window (narrower when notes are close) plus a bit for weak onsets.
fn align(expected: &[f64], times: &[f64], strength: &[f64]) -> Vec<Option<usize>> {
    let (n, m) = (expected.len(), times.len());
    let window: Vec<f64> = (0..n)
        .map(|i| {
            let gap = [
                i.checked_sub(1).map(|j| expected[i] - expected[j]),
                expected.get(i + 1).map(|x| x - expected[i]),
            ]
            .into_iter()
            .flatten()
            .fold(f64::INFINITY, f64::min);
            (0.45 * gap).clamp(0.03, MATCH_WINDOW)
        })
        .collect();
    // cost[i][j]: best cost of the first i notes with the first j onsets
    let mut cost = vec![vec![0f64; m + 1]; n + 1];
    // 0: onset j-1 skipped, 1: note i-1 skipped, 2: matched
    let mut step = vec![vec![0u8; m + 1]; n + 1];
    for i in 1..=n {
        cost[i][0] = i as f64;
        step[i][0] = 1;
        for j in 1..=m {
            let mut best = (cost[i][j - 1], 0);
            if cost[i - 1][j] + 1.0 < best.0 {
                best = (cost[i - 1][j] + 1.0, 1);
            }
            let d = (times[j - 1] - expected[i - 1]).abs();
            if d <= window[i - 1] {
                let c = cost[i - 1][j - 1]
                    + 0.7 * (d / window[i - 1]).powi(2)
                    + 0.25 * (1.0 - strength[j - 1].clamp(0.0, 1.0));
                if c < best.0 {
                    best = (c, 2);
                }
            }
            cost[i][j] = best.0;
            step[i][j] = best.1;
        }
    }
    let mut out = vec![None; n];
    let (mut i, mut j) = (n, m);
    while i > 0 {
        match step[i][j] {
            0 => j -= 1,
            1 => i -= 1,
            _ => {
                out[i - 1] = Some(j - 1);
                i -= 1;
                j -= 1;
            }
        }
    }
    out
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// (number, start, end) of `bars` ((number, x0, x1), x as fractions of the strip width)
/// on a page shown from `start` to `end`, from its playhead track (`[time, x]` samples)
/// and the staff extent (fractions).
pub fn bar_times(
    start: f64,
    end: f64,
    playhead: &[[f64; 2]],
    staff: (f64, f64),
    bars: &[(i64, f64, f64)],
) -> Vec<(i64, f64, f64)> {
    bar_note_times(start, end, playhead, staff, bars, &vec![vec![]; bars.len()])
        .into_iter()
        .map(|(n, a, b, _)| (n, a, b))
        .collect()
}

/// [`bar_times`], with the times of the notes of each bar (`notes[i]`: the x of the
/// events of `bars[i]`, fractions of the strip width).
pub fn bar_note_times(
    start: f64,
    end: f64,
    playhead: &[[f64; 2]],
    staff: (f64, f64),
    bars: &[(i64, f64, f64)],
    notes: &[Vec<f64>],
) -> Vec<(i64, f64, f64, Vec<f64>)> {
    let passes = passes(playhead);
    let n = passes.len().max(1);
    let mut out = vec![];
    for k in 0..n {
        let pass: &[[f64; 2]] = match passes.get(k) {
            Some(p) => p,
            None => &[],
        };
        let mut anchors: Vec<(f64, f64)> = vec![];
        if k == 0 {
            push_anchor(&mut anchors, staff.0, start);
        }
        for p in pass {
            push_anchor(&mut anchors, p[1], p[0]);
        }
        if k + 1 == n {
            push_anchor(&mut anchors, staff.1, end);
        } else if let Some(last) = pass.last() {
            // until the playhead jumps back
            push_anchor(&mut anchors, last[1] + TAIL, passes[k + 1][0][0]);
        }
        let (Some(first), Some(last)) = (anchors.first(), anchors.last()) else {
            continue;
        };
        if anchors.len() < 2 {
            continue;
        }
        let (c0, c1) = (first.0, last.0);
        for (&(num, x0, x1), xs) in bars.iter().zip(notes) {
            if x1 > c0 + OVERLAP && x0 < c1 - OVERLAP {
                let times = xs.iter().map(|&x| interp(&anchors, x)).collect();
                out.push((num, interp(&anchors, x0), interp(&anchors, x1), times));
            }
        }
    }
    out
}

/// Add an (x, t) anchor if it keeps x strictly and t weakly increasing.
fn push_anchor(anchors: &mut Vec<(f64, f64)>, x: f64, t: f64) {
    if anchors.last().is_none_or(|&(lx, lt)| x > lx && t >= lt) {
        anchors.push((x, t));
    }
}

/// Piecewise-linear t at x over anchors (x strictly increasing), clamped at the ends.
fn interp(anchors: &[(f64, f64)], x: f64) -> f64 {
    let (first, last) = (anchors[0], anchors[anchors.len() - 1]);
    if x <= first.0 {
        return first.1;
    }
    if x >= last.0 {
        return last.1;
    }
    for w in anchors.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x <= b.0 {
            return a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0);
        }
    }
    last.1
}

/// The playhead track split into left-to-right passes, misdetections removed.
fn passes(samples: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    let n = samples.len();
    let kept = (0..n).filter(|&i| {
        if i == 0 || i + 1 == n {
            return true;
        }
        let (a, b, c) = (samples[i - 1][1], samples[i][1], samples[i + 1][1]);
        let spike = (b - a).abs() > SPIKE && (b - c).abs() > SPIKE && (b > a) == (b > c);
        !spike
    });
    let mut out: Vec<Vec<[f64; 2]>> = vec![];
    let mut cur: Vec<[f64; 2]> = vec![];
    for i in kept {
        let p = samples[i];
        if let Some(last) = cur.last()
            && p[1] < last[1] - JUMP
        {
            out.push(std::mem::take(&mut cur));
        }
        cur.push(p);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out.into_iter()
        .map(|p| increasing(&p))
        .filter(|p| p.len() >= MIN_PASS && p[p.len() - 1][1] - p[0][1] >= MIN_SPAN)
        .collect()
}

/// Longest subsequence with strictly increasing x (jitter and stray detections dropped).
fn increasing(p: &[[f64; 2]]) -> Vec<[f64; 2]> {
    // (length of the longest such subsequence ending here, previous element)
    let mut best: Vec<(usize, Option<usize>)> = Vec::with_capacity(p.len());
    for pi in p {
        let b = best
            .iter()
            .zip(p)
            .enumerate()
            .filter(|(_, (_, pj))| pj[1] < pi[1])
            .max_by_key(|(_, (b, _))| b.0)
            .map_or((1, None), |(j, (b, _))| (b.0 + 1, Some(j)));
        best.push(b);
    }
    let Some(mut i) = (0..p.len()).max_by_key(|&i| best[i].0) else {
        return vec![];
    };
    let mut out = vec![p[i]];
    while let Some(j) = best[i].1 {
        i = j;
        out.push(p[i]);
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(got: &[(i64, f64, f64)], expected: &[(i64, f64, f64)]) {
        assert_eq!(got.len(), expected.len(), "{got:?} vs {expected:?}");
        for (g, e) in got.iter().zip(expected) {
            assert!(
                g.0 == e.0 && (g.1 - e.1).abs() < 1e-6 && (g.2 - e.2).abs() < 1e-6,
                "{got:?} vs {expected:?}"
            );
        }
    }

    const BARS: &[(i64, f64, f64)] = &[(1, 0.0, 0.5), (2, 0.5, 1.0)];

    #[test]
    fn without_playhead_time_is_spread_over_the_staff() {
        close(
            &bar_times(10.0, 20.0, &[], (0.0, 1.0), BARS),
            &[(1, 10.0, 15.0), (2, 15.0, 20.0)],
        );
    }

    #[test]
    fn follows_the_playhead() {
        let track = [
            [11.0, 0.1],
            [12.0, 0.2],
            [13.0, 0.3],
            [14.0, 0.4],
            [16.0, 0.5],
            [18.0, 0.75],
            [19.5, 0.95],
        ];
        close(
            &bar_times(10.0, 20.0, &track, (0.0, 1.0), BARS),
            &[(1, 10.0, 16.0), (2, 16.0, 20.0)],
        );
    }

    #[test]
    fn ignores_stray_detections() {
        let track = [
            [11.0, 0.1],
            [12.0, 0.2],
            [13.0, 0.9], // spike
            [14.0, 0.4],
            [16.0, 0.5],
            [18.0, 0.75],
            [19.5, 0.95],
        ];
        close(
            &bar_times(10.0, 20.0, &track, (0.0, 1.0), BARS),
            &[(1, 10.0, 16.0), (2, 16.0, 20.0)],
        );
    }

    #[test]
    fn repeat_on_the_same_page() {
        // bar 1 is played, then bars 1-2: two passes of the playhead
        let track = [
            [1.0, 0.1],
            [2.0, 0.2],
            [3.0, 0.3],
            [4.0, 0.45],
            [5.0, 0.05],
            [6.0, 0.15],
            [7.0, 0.25],
            [8.0, 0.35],
            [10.0, 0.6],
            [12.0, 0.8],
            [14.0, 0.95],
        ];
        close(
            &bar_times(0.0, 16.0, &track, (0.0, 1.0), BARS),
            &[(1, 0.0, 5.0), (1, 5.0, 9.2), (2, 9.2, 16.0)],
        );
    }

    #[test]
    fn notes_follow_the_playhead() {
        let track = [
            [12.0, 0.2],
            [14.0, 0.4],
            [16.0, 0.5],
            [18.0, 0.75],
            [19.5, 0.95],
        ];
        let got = bar_note_times(
            10.0,
            20.0,
            &track,
            (0.0, 1.0),
            BARS,
            &[vec![0.1, 0.3], vec![0.625, 0.75, 0.875]],
        );
        assert_eq!(got.len(), 2);
        assert_close(&got[0].3, &[11.0, 13.0]);
        assert_close(&got[1].3, &[17.0, 18.0, 18.94]);
    }

    fn bar(number: i64, tied: &[bool]) -> vtt_model::Bar {
        let mut b = vtt_model::Bar::new(Some(number), 0, 100);
        b.events = tied
            .iter()
            .enumerate()
            .map(|(i, &tied)| vtt_model::Event {
                x: i as f64 * 10.0,
                notes: vec![vtt_model::Note {
                    fret: 3,
                    string: 2,
                    x: i as f64 * 10.0,
                    tied,
                    dead: false,
                    bbox: Default::default(),
                    confidence: 1.0,
                    digits: vec![],
                    technique: None,
                }],
            })
            .collect();
        b
    }

    fn infos(bars: &[(i64, &[bool])]) -> BarInfos {
        let merged: Merged = bars.iter().map(|&(n, t)| (n, bar(n, t))).collect();
        infos_from_merged(&merged)
    }

    /// A bar playing seen on a page without playhead, events evenly spaced.
    fn seen(bar: i64, start: f64, end: f64, events: usize) -> VideoBar {
        let x: Vec<f64> = (0..events)
            .map(|i| 0.1 + 0.9 * i as f64 / events as f64)
            .collect();
        VideoBar {
            timing: BarTiming {
                bar,
                start,
                end,
                page: 0,
                notes: x.iter().map(|x| start + (end - start) * x).collect(),
            },
            x,
            playhead: false,
            width: 0.0,
        }
    }

    fn assert_close(got: &[f64], expected: &[f64]) {
        assert_eq!(got.len(), expected.len(), "{got:?} vs {expected:?}");
        assert!(
            got.iter().zip(expected).all(|(g, e)| (g - e).abs() < 0.011),
            "{got:?} vs {expected:?}"
        );
    }

    #[test]
    fn refine_follows_the_audio() {
        // 8 bars of 4 quarter notes at 2 s a bar from 10 s; the image has them a second
        // early and wide bars longer than narrow ones
        let truth = |b: usize, k: usize| 10.0 + 2.0 * b as f64 + 0.5 * k as f64;
        let mut heard: Vec<[f64; 2]> = (0..8)
            .flat_map(|b| (0..4).map(move |k| [truth(b, k), if k == 0 { 1.0 } else { 0.5 }]))
            .collect();
        heard.retain(|o| o[0] != truth(3, 2)); // a note not heard
        heard.push([truth(5, 1) + 0.25, 0.3]); // and a stray onset
        heard.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut t = 9.0;
        let video = VideoTimings {
            bars: (0..8)
                .map(|b| {
                    let len = if b % 2 == 0 { 2.6 } else { 1.4 };
                    t += len;
                    seen(b as i64 + 1, t - len, t, 4)
                })
                .collect(),
        };
        let all = [false; 4];
        let infos = infos(&(1..=8).map(|n| (n, &all[..])).collect::<Vec<_>>());
        let (got, r) = refine(
            &video,
            &infos,
            Some(&Onsets {
                onsets: heard,
                pitches: vec![],
            }),
            STANDARD,
        );
        assert!(r.audio && r.bars == 8 && got.version == VERSION, "{r:?}");
        assert_eq!(got.bars.len(), 8);
        for (b, timing) in got.bars.iter().enumerate() {
            assert!((timing.start - truth(b, 0)).abs() < 0.03, "{got:?}");
            // (the last bar has no next onset: its end comes from the duration grid)
            assert!((timing.end - truth(b + 1, 0)).abs() < 0.05, "{got:?}");
            let expected: Vec<f64> = (0..4).map(|k| truth(b, k)).collect();
            assert_close(&timing.notes, &expected);
        }
    }

    #[test]
    fn refine_without_audio_keeps_the_image_times_at_a_steady_tempo() {
        let video = VideoTimings {
            bars: (0..6)
                .map(|b| seen(b + 1, 2.0 * b as f64, 2.0 * b as f64 + 2.0, 2))
                .collect(),
        };
        for onsets in [
            None,
            Some(Onsets {
                onsets: vec![[0.35, 1.0]],
                pitches: vec![],
            }),
        ] {
            let (got, r) = refine(&video, &BarInfos::new(), onsets.as_ref(), STANDARD);
            assert!(!r.audio);
            let starts: Vec<f64> = got.bars.iter().map(|b| b.start).collect();
            // from the first note (the downbeat)
            assert_close(&starts, &[0.2, 2.2, 4.2, 6.2, 8.2, 10.2]);
            assert_close(&got.bars[1].notes, &[2.2, 3.2]);
        }
    }

    #[test]
    fn a_bar_shown_on_two_pages_is_played_once() {
        let mut video = VideoTimings {
            bars: vec![
                seen(1, 0.0, 2.0, 1),
                seen(2, 2.0, 3.0, 1),
                seen(2, 3.2, 5.0, 1),
                seen(3, 5.0, 6.0, 1),
            ],
        };
        let one = [false];
        let numbered = infos(&[(1, &one[..]), (2, &one[..]), (3, &one[..])]);
        let (got, _) = refine(&video, &numbered, None, STANDARD);
        let bars: Vec<i64> = got.bars.iter().map(|b| b.bar).collect();
        assert_eq!(bars, [1, 2, 3]);
        // unless the tab repeats it, or a playhead played it again
        let mut repeated = numbered.clone();
        repeated.get_mut(&2).unwrap().repeat = true;
        let (got, _) = refine(&video, &repeated, None, STANDARD);
        assert_eq!(got.bars.len(), 4);
        for b in &mut video.bars {
            b.playhead = true;
        }
        let (got, _) = refine(&video, &numbered, None, STANDARD);
        assert_eq!(got.bars.len(), 4);
    }

    #[test]
    fn snap_places_unheard_notes_between_heard_ones() {
        let plucked = [true, false, true, true];
        let expected = [2.1, 2.6, 3.1, 3.6];
        let heard = [2.14, 3.13, 3.63];
        let (found, got) = snap(&expected, &plucked, 2.0, 4.0, &heard, &[0.8; 3]);
        assert_eq!(found, 3);
        assert_close(&got.unwrap(), &[2.14, 2.635, 3.13, 3.63]);
        let (found, got) = snap(&expected, &plucked, 2.0, 4.0, &[3.13], &[0.8]);
        assert_eq!((found, got), (1, None));
    }

    #[test]
    fn video_timings_from_old_timings() {
        let old = Timings {
            version: 0,
            bars: vec![BarTiming {
                bar: 1,
                start: 1.0,
                end: 3.0,
                page: 0,
                notes: vec![1.5, 2.0],
            }],
        };
        let v = VideoTimings::from_timings(&old, &[], &Positions::new());
        // from the first note
        assert_close(&v.bars[0].x, &[0.0, 1.0 / 3.0]);
        assert!(!v.bars[0].playhead);
        assert_eq!(v.to_timings(), old);
        // the notes' boxes on the strip, up to the next bar's first note
        let positions: Positions = [(1, (0, vec![0.2, 0.3])), (2, (0, vec![0.6]))].into();
        let v = VideoTimings::from_timings(&old, &[], &positions);
        assert_close(&v.bars[0].x, &[0.0, 0.25]);
    }

    #[test]
    fn align_is_monotonic_and_skips_extras() {
        let got = align(&[1.0, 1.5, 2.0], &[0.98, 1.2, 1.52, 1.55, 2.6], &[1.0; 5]);
        assert_eq!(got, vec![Some(0), Some(2), None]);
    }

    /// Onsets at `times`, each sounding the MIDI note given.
    fn pitched(times: &[(f64, u8)]) -> Onsets {
        Onsets {
            onsets: times.iter().map(|&(t, _)| [t, 0.5]).collect(),
            pitches: times
                .iter()
                .map(|&(_, m)| {
                    let mut p = vec![0; 61];
                    p[(m - onsets::LOWEST) as usize] = 120;
                    p
                })
                .collect(),
        }
    }

    #[test]
    fn refine_puts_each_note_on_the_attack_with_its_pitch() {
        // the image is seconds off; the audio also has attacks of other pitches
        let video = VideoTimings {
            bars: (0..4)
                .map(|b| seen(b + 1, 2.0 * b as f64, 2.0 * b as f64 + 2.0, 3))
                .collect(),
        };
        let bars: BarInfos = (1..=4)
            .map(|n| {
                let info = BarInfo {
                    plucked: vec![true; 3],
                    frets: (0..3).map(|i| vec![(2, n as u32 + i)]).collect(),
                    repeat: false,
                };
                (n, info)
            })
            .collect();
        let truth = |b: usize, i: usize| 4.0 + 1.5 * b as f64 + 0.5 * i as f64;
        let mut heard: Vec<(f64, u8)> = (0..4)
            .flat_map(|b| (0..3).map(move |i| (truth(b, i), STANDARD[1] + (b + 1 + i) as u8)))
            .collect();
        heard.extend([(1.0, 40), (4.25, 41), (6.8, 42)]);
        heard.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (got, r) = refine(&video, &bars, Some(&pitched(&heard)), STANDARD);
        assert_eq!((r.audio, r.matched, r.notes), (true, 12, 12), "{r:?}");
        for (b, timing) in got.bars.iter().enumerate() {
            assert_close(&timing.notes, &[truth(b, 0), truth(b, 1), truth(b, 2)]);
        }
    }
}
