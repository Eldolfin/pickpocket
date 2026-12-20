//! When each bar is played in the video (`timings.json`), so the UI can seek the video to
//! a bar and highlight the bar being played.
//!
//! Per page, the playhead track recorded during page detection ([`Page::playhead`]: time,
//! x) is turned into a piecewise-linear map from strip x to time, anchored at the page's
//! start (staff start) and end (staff end); without a usable track the page time is
//! spread linearly over the staff. A page played more than once in a row (a repeat
//! without a page flip) shows as several passes of the playhead, each giving the bars it
//! covers one occurrence.

use crate::bars::Merged;
use crate::model::Page;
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
        .collect();
    bars.sort_by(|a, b| a.start.total_cmp(&b.start)); // stable
    Timings { bars }
}

/// Timings of the numbered bars of one page.
pub fn page_timings(page: &Page, tab: &StripTab) -> Vec<BarTiming> {
    let w = tab.image.w.max(1) as f64;
    let staff = (tab.staff_x.0 as f64 / w, tab.staff_x.1 as f64 / w);
    let bars: Vec<(i64, f64, f64)> = tab
        .bars
        .iter()
        .filter_map(|b| Some((b.number?, b.x0 as f64 / w, b.x1 as f64 / w)))
        .collect();
    bar_times(page.start, page.end, &page.playhead, staff, &bars)
        .into_iter()
        .map(|(bar, start, end)| BarTiming {
            bar,
            start: round2(start),
            end: round2(end),
            page: page.index,
        })
        .collect()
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
        for &(num, x0, x1) in bars {
            if x1 > c0 + OVERLAP && x0 < c1 - OVERLAP {
                out.push((num, interp(&anchors, x0), interp(&anchors, x1)));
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
}
