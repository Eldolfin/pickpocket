//! When each bar is played in the video (`timings.json`), so the UI can seek the video to
//! a bar and highlight the bar being played.
//!
//! Per page, the playhead track recorded during page detection ([`Page::playhead`]: time,
//! x) is turned into a piecewise-linear map from strip x to time, anchored at the page's
//! start (staff start) and end (staff end); without a usable track the page time is
//! spread linearly over the staff. A page played more than once in a row (a repeat
//! without a page flip) shows as several passes of the playhead, each giving the bars it
//! covers one occurrence.
//!
//! Each note (event) of a bar gets a time the same way, from its x on the strip: tabs
//! space notes roughly by duration, and the playhead crosses each note when it's
//! played. With the audio's onsets ([`crate::onsets`]) the times are then snapped to the
//! attacks heard ([`refine`]); bars whose notes don't match the audio keep them.

use crate::bars::Merged;
use crate::model::Page;
use crate::onsets::Onsets;
use crate::strip::StripTab;
use serde::{Deserialize, Serialize};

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
    pub bars: Vec<BarTiming>,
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

/// Timings of all bars kept in the tab (`merged`), in playing order. `pages` and `tabs`
/// go together, the tabs after [`crate::bars::merge_bars`] (final bar numbers).
pub fn timings(pages: &[Page], tabs: &[StripTab], merged: &Merged) -> Timings {
    let mut bars: Vec<BarTiming> = pages
        .iter()
        .zip(tabs)
        .flat_map(|(p, t)| page_timings(p, t))
        .filter(|b| merged.contains_key(&b.bar))
        .map(|mut b| {
            // a page that reads the bar differently: spread the notes kept evenly
            let n = merged[&b.bar].events.len();
            if b.notes.len() != n {
                b.notes = (0..n)
                    .map(|i| round2(b.start + (b.end - b.start) * i as f64 / n as f64))
                    .collect();
            }
            b
        })
        .collect();
    bars.sort_by(|a, b| a.start.total_cmp(&b.start)); // stable
    Timings { bars }
}

/// Timings of the numbered bars of one page.
pub fn page_timings(page: &Page, tab: &StripTab) -> Vec<BarTiming> {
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
    bar_note_times(page.start, page.end, &page.playhead, staff, &bars, &notes)
        .into_iter()
        .map(|(bar, start, end, notes)| BarTiming {
            bar,
            start: round2(start),
            end: round2(end),
            page: page.index,
            notes: notes.into_iter().map(round2).collect(),
        })
        .collect()
}

/// How far (s) from its expected time an onset can be a note's attack.
const MATCH_WINDOW: f64 = 0.12;
/// Largest offset between the audio and the playhead looked for (s), and the
/// tolerance used to score an offset.
const MAX_OFFSET: f64 = 0.3;
const OFFSET_TOLERANCE: f64 = 0.04;
/// Below this share of notes near an onset at the best offset, the audio is not used
/// (no audio, talking, backing track...).
const MIN_AUDIO_MATCH: f64 = 0.25;
/// Share of a bar's plucked notes that must match an onset for its times to be refined.
const MIN_BAR_MATCH: f64 = 0.5;

/// What [`refine`] did.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Refined {
    /// Audio time minus playhead time (s).
    pub offset: f64,
    /// Bar playings refined, out of `total`.
    pub bars: usize,
    pub total: usize,
}

/// Snap the note times of `timings` to the onsets of the audio: a global offset
/// between the audio and the playhead first (the one putting the most notes next to an
/// onset), then per bar playing, a monotonic matching of its plucked notes (not only
/// tied ones) to the onsets nearby (dynamic programming, like DTW); notes without an
/// onset are placed between the matched ones. Bars where less than half the notes
/// match keep their times (the fallback for noisy audio), and so does everything if
/// the audio doesn't follow the tab at all. `merged` gives which notes are plucked.
pub fn refine(timings: &mut Timings, merged: &Merged, onsets: &Onsets) -> Refined {
    let mut out = Refined {
        total: timings.bars.len(),
        ..Default::default()
    };
    let times: Vec<f64> = onsets.onsets.iter().map(|o| o[0]).collect();
    if times.is_empty() || times.windows(2).any(|w| w[1] < w[0]) {
        return out;
    }
    let plucked = |b: &BarTiming| -> Vec<bool> {
        match merged.get(&b.bar) {
            Some(bar) if bar.events.len() == b.notes.len() => bar
                .events
                .iter()
                .map(|e| e.notes.iter().any(|n| !n.tied))
                .collect(),
            _ => vec![true; b.notes.len()],
        }
    };
    let expected: Vec<f64> = timings
        .bars
        .iter()
        .flat_map(|b| {
            b.notes
                .iter()
                .zip(plucked(b))
                .filter(|(_, p)| *p)
                .map(|(t, _)| *t)
                .collect::<Vec<_>>()
        })
        .collect();
    if expected.is_empty() {
        return out;
    }
    // the offset putting the notes closest to onsets (each note scores 1 on an onset,
    // down to 0 at the tolerance); the smallest one on ties
    let steps = (MAX_OFFSET * 100.0).round() as i64;
    let (_, offset, hits) = (-steps..=steps)
        .map(|k| {
            let off = k as f64 / 100.0;
            let (mut score, mut hits) = (0.0, 0);
            for &e in &expected {
                if let Some(d) = nearest(&times, e + off).filter(|&d| d <= OFFSET_TOLERANCE) {
                    score += 1.0 - d / OFFSET_TOLERANCE;
                    hits += 1;
                }
            }
            (score, off, hits)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.abs().total_cmp(&a.1.abs())))
        .unwrap_or((0.0, 0.0, 0));
    if (hits as f64) < MIN_AUDIO_MATCH * expected.len() as f64 {
        return out;
    }
    out.offset = offset;
    for b in &mut timings.bars {
        let plucked = plucked(b);
        let notes: Vec<(usize, f64)> = (0..b.notes.len())
            .filter(|&i| plucked[i])
            .map(|i| (i, b.notes[i] + offset))
            .collect();
        if notes.is_empty() {
            continue;
        }
        let lo = times.partition_point(|&t| t < b.start + offset - MATCH_WINDOW);
        let hi = times.partition_point(|&t| t <= b.end + offset + MATCH_WINDOW);
        let expect: Vec<f64> = notes.iter().map(|n| n.1).collect();
        let strength: Vec<f64> = onsets.onsets[lo..hi].iter().map(|o| o[1]).collect();
        let matched = align(&expect, &times[lo..hi], &strength);
        let found = matched.iter().filter(|m| m.is_some()).count();
        if found == 0 || (found as f64) < MIN_BAR_MATCH * notes.len() as f64 {
            continue;
        }
        // (expected, heard) anchors, by event index
        let anchors: Vec<(usize, f64, f64)> = notes
            .iter()
            .zip(&matched)
            .filter_map(|(&(i, e), m)| m.map(|j| (i, e, times[lo + j])))
            .collect();
        let mut last = b.start;
        for i in 0..b.notes.len() {
            let e = b.notes[i] + offset;
            let t = match anchors.iter().position(|a| a.0 >= i) {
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
            };
            last = t.clamp(last, b.end.max(last));
            b.notes[i] = round2(last);
        }
        out.bars += 1;
    }
    out
}

/// Distance from `t` to the nearest of `times` (sorted).
fn nearest(times: &[f64], t: f64) -> Option<f64> {
    let i = times.partition_point(|&x| x < t);
    let after = times.get(i).map(|x| x - t);
    let before = i.checked_sub(1).map(|j| t - times[j]);
    match (before, after) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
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

    fn bar(number: i64, tied: &[bool]) -> crate::model::Bar {
        let mut b = crate::model::Bar::new(Some(number), 0, 100);
        b.events = tied
            .iter()
            .enumerate()
            .map(|(i, &tied)| crate::model::Event {
                x: i as f64 * 10.0,
                notes: vec![crate::model::Note {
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

    fn playing(bar: i64, start: f64, end: f64, notes: &[f64]) -> BarTiming {
        BarTiming {
            bar,
            start,
            end,
            page: 0,
            notes: notes.to_vec(),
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
    fn refine_snaps_notes_to_the_onsets() {
        let merged: Merged = [
            (1, bar(1, &[false; 4])),
            (2, bar(2, &[false, true, false, false])),
        ]
        .into_iter()
        .collect();
        let mut timings = Timings {
            bars: vec![
                playing(1, 0.0, 2.0, &[0.1, 0.6, 1.1, 1.6]),
                playing(2, 2.0, 4.0, &[2.1, 2.6, 3.1, 3.6]),
            ],
        };
        // the audio is 0.05 s late on the playhead, with uneven notes, an extra onset
        // (talking) and a missed one; nothing for the tied note
        let heard = [0.15, 0.67, 0.9, 1.17, 1.65, 2.14, 3.63];
        let onsets = Onsets {
            onsets: heard.iter().map(|&t| [t, 0.8]).collect(),
        };
        let r = refine(&mut timings, &merged, &onsets);
        assert_eq!((r.bars, r.total), (2, 2));
        assert!((r.offset - 0.05).abs() < 1e-9, "{r:?}");
        assert_close(&timings.bars[0].notes, &[0.15, 0.67, 1.17, 1.65]);
        // the tied and the missed notes, placed between the matched ones
        assert_close(&timings.bars[1].notes, &[2.14, 2.64, 3.13, 3.63]);
    }

    #[test]
    fn refine_keeps_the_times_when_the_audio_does_not_match() {
        let merged: Merged = [(1, bar(1, &[false; 4]))].into_iter().collect();
        let notes = [0.1, 0.6, 1.1, 1.6];
        let mut timings = Timings {
            bars: vec![playing(1, 0.0, 2.0, &notes)],
        };
        let onsets = Onsets {
            onsets: vec![[0.35, 1.0]],
        };
        assert_eq!(refine(&mut timings, &merged, &onsets).bars, 0);
        assert_eq!(timings.bars[0].notes, notes);
        assert_eq!(refine(&mut timings, &merged, &Onsets::default()).bars, 0);
        assert_eq!(timings.bars[0].notes, notes);
    }

    #[test]
    fn align_is_monotonic_and_skips_extras() {
        let got = align(&[1.0, 1.5, 2.0], &[0.98, 1.2, 1.52, 1.55, 2.6], &[1.0; 5]);
        assert_eq!(got, vec![Some(0), Some(2), None]);
    }
}
