//! Slides, hammer-ons and pull-offs drawn between two notes on the same string.
//!
//! Looked for in the ink left once the staff lines and the notes themselves are
//! removed:
//! - a slide is a slash (`/` or `\`) in the gap between two consecutive notes of a
//!   string: a thin, straight, slanted stroke;
//! - a hammer-on or pull-off is an arc above (or below) the notes it joins, told apart
//!   by the fret direction; an arc over several notes joins each consecutive pair. An
//!   arc between equal frets is a tie, not a technique.
//!
//! Both must be clear-cut: a wrong slide in a tab is worse than a missing one.

use crate::cv;
use crate::image::Mask;
use crate::ink;
use crate::model::{Note, Rect, Technique};
use crate::strip::{INK_THRESHOLD, StripTab};

/// A curve found above or below some notes.
#[derive(Debug, Clone, Copy)]
pub struct Arc {
    pub x0: i64,
    pub x1: i64,
    /// Mean y of the two ends.
    pub end_y: f64,
    /// Highest row.
    pub top: i64,
    /// Bulges upwards (drawn above the notes).
    pub up: bool,
}

/// The ink that is neither a staff line nor a note: where slashes and arcs are. Line
/// pixels are those of horizontal runs at least `line_run` spacings long on the line
/// rows: short for slashes (what is left of a line between two close notes would hide
/// a slash), long for arcs (the top of an arc can run along a line for a while).
pub fn residual_ink(tab: &StripTab, notes: &[Note], line_run: f64) -> Mask {
    let mut r = ink::ink_mask(&tab.image, INK_THRESHOLD);
    let k = 5.max((tab.spacing * line_run) as usize);
    let horiz = cv::open(&r, k, 1);
    for &ly in &tab.lines {
        for y in (ly - 2.0).floor().max(0.0) as usize..((ly + 2.0).ceil() as usize + 1).min(r.h) {
            for x in 0..r.w {
                if horiz.get(x, y) {
                    r.set(x, y, 0, false);
                }
            }
        }
    }
    for n in notes {
        let b = n.bbox;
        for y in (b.y - 1).max(0)..(b.bottom() + 1).min(r.h as i32) {
            for x in (b.x - 1).max(0)..(b.right() + 1).min(r.w as i32) {
                r.set(x as usize, y as usize, 0, false);
            }
        }
    }
    r
}

/// Whether the gap between notes `a` (left) and `b` on the string at `line_y` holds a
/// slash: its ink is one thin straight stroke, slanted by at least `min_deg`, at least
/// ~0.35 spacing long.
pub fn slash_between(r: &Mask, a: &Note, b: &Note, line_y: f64, s: f64, min_deg: f64) -> bool {
    let (x0, x1) = (a.bbox.right() as i64 + 1, b.bbox.x as i64 - 1);
    let (y0, y1) = ((line_y - 0.55 * s) as i64, (line_y + 0.55 * s) as i64);
    let mut pts = vec![];
    for y in y0.max(0)..=y1.min(r.h as i64 - 1) {
        for x in x0.max(0)..x1.min(r.w as i64) {
            if r.get(x as usize, y as usize) {
                pts.push((x as f64, y as f64));
            }
        }
    }
    is_slash(&pts, s, min_deg)
}

/// Whether points form a thin, straight, slanted stroke.
fn is_slash(pts: &[(f64, f64)], s: f64, min_deg: f64) -> bool {
    if (pts.len() as f64) < 0.4 * s {
        return false;
    }
    let n = pts.len() as f64;
    let (mx, my) = (
        pts.iter().map(|p| p.0).sum::<f64>() / n,
        pts.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for &(x, y) in pts {
        sxx += (x - mx) * (x - mx);
        syy += (y - my) * (y - my);
        sxy += (x - mx) * (y - my);
    }
    let (sxx, syy, sxy) = (sxx / n, syy / n, sxy / n);
    // principal axis
    let angle = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let (c, si) = (angle.cos(), angle.sin());
    let (mut lo, mut hi, mut across) = (f64::MAX, f64::MIN, 0.0);
    for &(x, y) in pts {
        let u = (x - mx) * c + (y - my) * si;
        let v = -(x - mx) * si + (y - my) * c;
        lo = lo.min(u);
        hi = hi.max(u);
        across += v * v;
    }
    let (len, width) = (hi - lo, (across / n).sqrt());
    let deg = angle.to_degrees().abs();
    let deg = if deg > 90.0 { 180.0 - deg } else { deg };
    len >= 0.35 * s && width <= 0.1 * s && (min_deg..=78.0).contains(&deg)
}

/// Arcs in the residual ink (see [`residual_ink`]) around the staff: thin, flat curves
/// whose middle is clearly higher (or lower) than both ends. Thin arcs break up into
/// pieces where they are light (antialiasing): pieces 1 px apart are joined.
pub fn find_arcs(r: &Mask, lines: &[f64], s: f64) -> Vec<Arc> {
    let (top, bot) = (
        (lines[0] - 1.6 * s) as i64,
        (lines[lines.len() - 1] + 1.2 * s) as i64,
    );
    let (comps, labels) = cv::components(&cv::dilate(r, 3, 3), true);
    let mut arcs = vec![];
    for (i, c) in comps.iter().enumerate() {
        let (cx, cy, w, h) = (c.x as i64, c.y as i64, c.w as i64, c.h as i64);
        if cy < top
            || cy + h > bot
            || (w as f64) < 0.6 * s
            || (w as f64) > 10.0 * s
            || (h as f64) > 1.2 * s
            || h as f64 > 0.5 * w as f64 + 2.0
        {
            continue;
        }
        // per column: mean y and thickness of the component's ink
        let label = i as u32 + 1;
        let mut cols: Vec<Option<(f64, i64)>> = vec![];
        for x in cx..cx + w {
            let ys: Vec<i64> = (cy..cy + h)
                .filter(|&y| {
                    let (x, y) = (x as usize, y as usize);
                    r.get(x, y) && labels.get(x, y) == label
                })
                .collect();
            cols.push((!ys.is_empty()).then(|| {
                (
                    ys.iter().sum::<i64>() as f64 / ys.len() as f64,
                    ys.len() as i64,
                )
            }));
        }
        let filled: Vec<(f64, i64)> = cols.iter().flatten().copied().collect();
        let thick = cv::median(&filled.iter().map(|c| c.1 as f64).collect::<Vec<_>>());
        if (filled.len() as f64) < 0.85 * w as f64 || thick > 0.2 * s {
            continue;
        }
        let mean = |a: usize, b: usize| {
            let v: Vec<f64> = cols[a..b].iter().flatten().map(|c| c.0).collect();
            (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
        };
        let n = cols.len();
        let e = (n * 15 / 100).max(1);
        let (Some(left), Some(mid), Some(right)) = (
            mean(0, e),
            mean(n * 35 / 100, (n * 65 / 100).max(n * 35 / 100 + 1)),
            mean(n - e, n),
        ) else {
            continue;
        };
        let rise = 0.5 * (left + right) - mid; // > 0: middle higher
        let need = (0.4 * (h as f64 - thick)).max(2.0);
        if rise.abs() < need || (left - right).abs() > 0.35 * s {
            continue;
        }
        arcs.push(Arc {
            x0: cx,
            x1: cx + w,
            end_y: 0.5 * (left + right),
            top: cy,
            up: rise > 0.0,
        });
    }
    arcs
}

/// "sl." labels above the staff: (x centre, bottom) of each. A small group of glyphs
/// (not a chord name) ending with a dot on its baseline; "H" and "P" are one glyph, bar
/// numbers have no dot.
pub fn find_slide_labels(tab: &StripTab) -> Vec<(f64, f64)> {
    let s = tab.spacing;
    let (y0, y1) = (
        0.max((tab.lines[0] - 3.0 * s) as i64),
        (tab.lines[0] - 0.3 * s) as i64,
    );
    if y1 <= y0 {
        return vec![];
    }
    let ink = ink::ink_mask(&tab.image, INK_THRESHOLD).py_rows(y0, y1);
    let (comps, _) = cv::components(&ink, true);
    let mut glyphs: Vec<Rect> = comps
        .iter()
        .filter(|c| c.area >= 2 && (c.h as f64) < 0.9 * s && (c.w as f64) < 0.9 * s)
        .map(|c| Rect::new(c.x, c.y + y0 as i32, c.w, c.h))
        .filter(|g| {
            !tab.chord_boxes.iter().any(|(b, _)| {
                g.x < b.right() && b.x < g.right() && g.y < b.bottom() && b.y < g.bottom()
            })
        })
        .collect();
    glyphs.sort_by_key(|g| g.x);
    let mut groups: Vec<Vec<Rect>> = vec![];
    for g in glyphs {
        match groups.last_mut() {
            Some(grp)
                if ((g.x - grp.iter().map(|o| o.right()).max().unwrap_or(0)) as f64) < 0.3 * s
                    && grp
                        .iter()
                        .any(|o| g.y < o.bottom() + 2 && o.y < g.bottom() + 2) =>
            {
                grp.push(g)
            }
            _ => groups.push(vec![g]),
        }
    }
    groups
        .into_iter()
        .filter_map(|grp| {
            let u = Rect::union(grp.iter().copied());
            let dot = grp.iter().max_by_key(|g| g.right())?;
            let is_dot = (dot.w as f64) <= 0.25 * s
                && (dot.h as f64) <= 0.25 * s
                && (dot.bottom() - u.bottom()).abs() <= 2
                && dot.right() == u.right();
            let ok = (2..=3).contains(&grp.len())
                && is_dot
                && (0.4 * s..=1.3 * s).contains(&(u.w as f64))
                && (0.4 * s..=0.9 * s).contains(&(u.h as f64));
            ok.then(|| (u.x as f64 + u.w as f64 / 2.0, u.bottom() as f64))
        })
        .collect()
}

/// Detect techniques and set them on the first note of each pair. `bars` are the
/// bars' x ranges: a technique joins two consecutive notes of a string within a bar.
pub fn detect(tab: &StripTab, notes: &mut [Note], bars: &[(i32, i32)]) {
    let s = tab.spacing;
    let r = residual_ink(tab, notes, 0.5);
    let arcs = find_arcs(&residual_ink(tab, notes, 2.0), &tab.lines, s);
    let slide_labels = find_slide_labels(tab);
    // consecutive notes of each string in each bar
    let mut runs: Vec<Vec<usize>> = vec![];
    for &(x0, x1) in bars {
        for string in 1..=tab.lines.len() as u8 {
            let mut idx: Vec<usize> = (0..notes.len())
                .filter(|&i| {
                    let n = &notes[i];
                    n.string == string && (x0 as f64) < n.x && n.x < x1 as f64
                })
                .collect();
            idx.sort_by(|&a, &b| notes[a].x.total_cmp(&notes[b].x));
            if idx.len() >= 2 {
                runs.push(idx);
            }
        }
    }
    let mut found: Vec<(usize, Technique)> = vec![];
    for run in &runs {
        let line_y = tab.lines[notes[run[0]].string as usize - 1];
        // top of the arc over each pair
        let mut arced: Vec<Option<i64>> = vec![None; run.len() - 1];
        for arc in &arcs {
            // ends just above the notes' tops (or below their bottoms), at their x
            let at_end = |n: &Note, end: i64| {
                let gap = if arc.up {
                    n.bbox.y as f64 - arc.end_y
                } else {
                    arc.end_y - n.bbox.bottom() as f64
                };
                (n.x - end as f64).abs() <= 0.8 * s && (-0.3 * s..=1.0 * s).contains(&gap)
            };
            let first = run.iter().position(|&i| at_end(&notes[i], arc.x0));
            let last = run.iter().rposition(|&i| at_end(&notes[i], arc.x1));
            if let (Some(a), Some(b)) = (first, last)
                && a < b
            {
                for v in &mut arced[a..b] {
                    *v = Some(v.map_or(arc.top, |t| t.min(arc.top)));
                }
            }
        }
        for k in 0..run.len() - 1 {
            let (a, b) = (&notes[run[k]], &notes[run[k + 1]]);
            // some channels draw the slash of a slurred slide almost flat
            let min_deg = if arced[k].is_some() { 4.0 } else { 15.0 };
            let t = if slash_between(&r, a, b, line_y, s, min_deg) {
                Some(Technique::Slide)
            } else if let Some(top) = arced[k] {
                // a slide's slash can be too faint or glued to a digit: an "sl." over
                // the arc says so too
                let labelled = slide_labels
                    .iter()
                    .any(|&(x, bottom)| a.x <= x && x <= b.x && bottom < top as f64);
                match b.fret.cmp(&a.fret) {
                    _ if labelled => Some(Technique::Slide),
                    std::cmp::Ordering::Greater => Some(Technique::Hammer),
                    std::cmp::Ordering::Less => Some(Technique::Pull),
                    std::cmp::Ordering::Equal => None, // a tie
                }
            } else {
                None
            };
            if let Some(t) = t
                && a.fret != b.fret
            {
                found.push((run[k], t));
            }
        }
    }
    for (i, t) in found {
        notes[i].technique = Some(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: f64 = 21.5;

    /// Points of a 2 px thick segment from (x0, y0) to (x1, y1).
    fn segment(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<(f64, f64)> {
        let n = ((x1 - x0).abs().max((y1 - y0).abs())) as usize;
        let mut pts = vec![];
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let (x, y) = ((x0 + t * (x1 - x0)).round(), (y0 + t * (y1 - y0)).round());
            pts.push((x, y));
            pts.push((x, y + 1.0));
        }
        pts
    }

    #[test]
    fn slashes() {
        assert!(is_slash(&segment(0.0, 0.0, 14.0, 8.0), S, 15.0)); // \
        assert!(is_slash(&segment(0.0, 8.0, 14.0, 0.0), S, 15.0)); // /
        assert!(!is_slash(&segment(0.0, 0.0, 14.0, 0.0), S, 15.0)); // a line stub
        assert!(!is_slash(&segment(0.0, 0.0, 3.0, 2.0), S, 15.0)); // a speck
        let mut x = segment(0.0, 0.0, 12.0, 12.0);
        x.extend(segment(0.0, 12.0, 12.0, 0.0));
        assert!(!is_slash(&x, S, 15.0)); // a dead note
        // an almost flat slash only counts when allowed
        let flat = segment(0.0, 0.0, 20.0, 2.5);
        assert!(!is_slash(&flat, S, 15.0));
        assert!(is_slash(&flat, S, 4.0));
    }

    fn mask_of(w: usize, h: usize, pts: &[(f64, f64)]) -> Mask {
        let mut m = Mask::new(w, h, 1);
        for &(x, y) in pts {
            m.set(x as usize, y as usize, 0, true);
        }
        m
    }

    #[test]
    fn arcs() {
        let lines: Vec<f64> = (0..6).map(|i| 60.0 + i as f64 * S).collect();
        // an arc over two notes of string 2, bulging up
        let arc: Vec<(f64, f64)> = (0..30)
            .flat_map(|i| {
                let t = (i as f64 - 14.5) / 14.5;
                let y = 70.0 + 6.0 * t * t;
                [
                    (100.0 + i as f64, y.round()),
                    (100.0 + i as f64, y.round() + 1.0),
                ]
            })
            .collect();
        let found = find_arcs(&mask_of(300, 220, &arc), &lines, S);
        assert_eq!(found.len(), 1, "{found:?}");
        // (the box is that of the joined pieces: 1 px wider each side)
        assert!(found[0].up && (99..=100).contains(&found[0].x0));
        assert!((130..=131).contains(&found[0].x1));
        // a slash or a flat line isn't one
        let slash = segment(100.0, 70.0, 125.0, 80.0);
        assert!(find_arcs(&mask_of(300, 220, &slash), &lines, S).is_empty());
        let flat = segment(100.0, 70.0, 130.0, 70.0);
        assert!(find_arcs(&mask_of(300, 220, &flat), &lines, S).is_empty());
    }
}
