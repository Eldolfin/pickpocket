//! Strip geometry: staff lines, barlines, repeat signs, and erasing lines from the ink
//! so that only glyphs remain.
//!
//! - Staff lines are thin antialiased grey rows across most of the width. The staff is
//!   the longest run of equally spaced line rows (beams, notation staves are not).
//! - Barlines are columns dark across the whole staff that don't continue below it
//!   (a note stem does, down to the beams). Thick/double/repeat barlines are one extent.
//! - A repeat barline has two dots in the middle spaces of the staff on the repeated
//!   side.
//! - Line erasing: long horizontal/vertical strokes are removed by morphological
//!   opening; staff-line pixels between close digits by a "nothing above and below"
//!   test; note stems are shorter vertical strokes running on outside the staff.

use crate as cv;
use crate::image::{Gray, Mask};
use crate::median;

/// Staff line spacing: median distance between consecutive lines.
pub fn spacing(lines: &[f64]) -> f64 {
    median(&cv::diff(lines))
}

/// Groups of sorted indices where consecutive members are at most `gap` apart.
pub fn group_runs(idx: impl IntoIterator<Item = usize>, gap: usize) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = vec![];
    for i in idx {
        match groups.last_mut() {
            Some(g) if i - g[g.len() - 1] <= gap => g.push(i),
            _ => groups.push(vec![i]),
        }
    }
    groups
}

/// The longest run of (approximately) equally spaced values in `centers`, trying every
/// pair as the first two members (`min_d`: smallest spacing, `tol`: tolerance).
pub fn longest_equal_run(centers: &[f64], min_d: f64, tol: f64) -> Vec<f64> {
    let mut best: Vec<f64> = vec![];
    for i in 0..centers.len() {
        for j in i + 1..centers.len() {
            let d = centers[j] - centers[i];
            if d < min_d {
                continue;
            }
            let mut run = vec![centers[i]];
            for &c in &centers[i + 1..] {
                if (c - run[run.len() - 1] - d).abs() < tol {
                    run.push(c);
                }
            }
            if run.len() > best.len() {
                best = run;
            }
        }
    }
    best
}

#[derive(Debug, thiserror::Error)]
#[error("could not find staff lines (found rows {0:?})")]
pub struct NoStaff(pub Vec<f64>);

/// y of each staff line, top (string 1) to bottom.
pub fn find_staff_lines(gray: &Gray) -> Result<Vec<f64>, NoStaff> {
    // how grey the lines are depends on the video: compare to the background
    let background = cv::median_u8(gray.data.iter().copied());
    let threshold = (200.0f64).max(background - 20.0);
    let rows = (0..gray.h).filter(|&y| {
        let dark = gray
            .row(y)
            .iter()
            .filter(|&&v| (v as f64) < threshold)
            .count();
        dark as f64 / gray.w as f64 > 0.5
    });
    let centers: Vec<f64> = group_runs(rows, 2)
        .iter()
        .map(|g| g.iter().sum::<usize>() as f64 / g.len() as f64)
        .collect();
    let best = longest_equal_run(&centers, 8.0, 3.0);
    if best.len() < 4 {
        return Err(NoStaff(centers));
    }
    Ok(best)
}

/// Horizontal extent `(x0, x1)` of the staff: the longest run of columns where at least
/// two staff lines are drawn (digits interrupt lines, so short gaps are bridged).
/// Anything beside the staff (a chord diagram box, a logo) is outside it.
pub fn staff_extent(gray: &Gray, lines: &[f64]) -> (usize, usize) {
    let background = cv::median_u8(gray.data.iter().copied());
    let threshold = (200.0f64).max(background - 20.0); // as in find_staff_lines
    let s = spacing(lines);
    let rows: Vec<(usize, usize)> = lines
        .iter()
        .map(|&ly| {
            let y = ly.round() as i64;
            (
                (y - 1).max(0) as usize,
                ((y + 1) as usize).min(gray.h.saturating_sub(1)),
            )
        })
        .collect();
    let on = (0..gray.w).filter(|&x| {
        rows.iter()
            .filter(|&&(y0, y1)| (y0..=y1).any(|y| (gray.get(x, y) as f64) < threshold))
            .count()
            >= 2
    });
    group_runs(on, 1.max((1.5 * s) as usize))
        .iter()
        .map(|g| (g[0], g[g.len() - 1]))
        .max_by_key(|&(a, b)| b - a)
        .unwrap_or((0, gray.w.saturating_sub(1)))
}

/// Whether the staff lines run on left of barline `x` (over the 3 spacings before it, at
/// least half the columns show 4+ lines): the page starts mid-system. Otherwise the
/// barline opens a system (clef and maybe time signature after it); a label beside the
/// staff start doesn't count, it isn't drawn on 4 lines.
pub fn staff_continues_left(gray: &Gray, lines: &[f64], x: usize) -> bool {
    let background = cv::median_u8(gray.data.iter().copied());
    let threshold = (200.0f64).max(background - 20.0);
    let s = spacing(lines);
    let x0 = x.saturating_sub((3.0 * s) as usize);
    let x1 = x.saturating_sub(2);
    if x1 <= x0 + (s as usize) {
        return false; // the barline is at the image edge
    }
    let full = (x0..x1)
        .filter(|&cx| {
            lines
                .iter()
                .filter(|&&ly| {
                    let y = ly.round() as i64;
                    ((y - 1).max(0)..=(y + 1).min(gray.h as i64 - 1))
                        .any(|y| (gray.get(cx, y as usize) as f64) < threshold)
                })
                .count()
                >= 4
        })
        .count();
    full * 2 >= x1 - x0
}

/// Python's `round()` (half to even).
fn py_round(v: f64) -> i64 {
    v.round_ties_even() as i64
}

/// Barlines as (x0, x1) column extents (thick/double barlines are one extent).
pub fn find_barlines(gray: &Gray, lines: &[f64]) -> Vec<(usize, usize)> {
    let top = lines[0] as i64;
    let bot = py_round(lines[lines.len() - 1]);
    let dark = (170.0f64).max(cv::median_u8(gray.data.iter().copied()) - 35.0); // barlines can be light grey
    let s = spacing(lines);
    let band = gray.py_rows(top, bot + 1);
    let below = gray.py_rows(bot + 3, bot + 4.max((0.6 * s) as i64)); // a stem goes on below the staff
    let frac = |img: &Gray, x: usize| -> f64 {
        let n = (0..img.h)
            .filter(|&y| (img.get(x, y) as f64) < dark)
            .count();
        n as f64 / img.h as f64 // NaN for no rows: comparisons are false, like numpy
    };
    let w = gray.w;
    let cols = (0..w).filter(|&x| {
        let stem = frac(&below, x) > 0.8; // false for NaN (no rows below), like numpy
        frac(&band, x) > 0.95 && !stem
    });
    let cols = cols.filter(|&x| x >= 4 && x + 5 <= w); // image border artefacts
    group_runs(cols, 12) // double/thick/repeat barlines -> one
        .iter()
        .map(|g| (g[0], g[g.len() - 1]))
        .collect()
}

/// (ends a repeat `:|`, starts a repeat `|:`) for a barline extent.
pub fn repeat_marks(gray: &Gray, lines: &[f64], extent: (usize, usize)) -> (bool, bool) {
    let (x0, x1) = (extent.0 as i64, extent.1 as i64);
    if x1 - x0 < 6 || lines.len() < 5 {
        return (false, false);
    }
    let s = spacing(lines);
    let n = lines.len();
    let dot_rows = [
        (lines[1] + lines[2]) / 2.0,
        (lines[n - 3] + lines[n - 2]) / 2.0,
    ];
    let dots = |a: i64, b: i64| {
        dot_rows.iter().all(|&y| {
            let win = gray.py_crop(a.max(0), (y - 4.0) as i64, b, (y + 5.0) as i64);
            win.data.iter().filter(|&&v| v < 150).count() >= 15
        })
    };
    (
        dots((x0 as f64 - 0.9 * s) as i64, x0 - 2),
        dots(x1 + 3, (x1 as f64 + 0.9 * s) as i64),
    )
}

/// Erase staff-line pixels even in short segments between close digits: on each line's
/// rows, drop pixels with nothing just above and below them (a digit stroke has both).
pub fn erase_staff_rows(ink: &Mask, lines: &[f64]) -> Mask {
    let mut out = ink.clone();
    let (w, h) = (ink.w, ink.h as i64);
    let min_run = 4.max((0.3 * spacing(lines)) as usize); // longer than a stroke crossing
    for &ly in lines {
        let (y0, y1) = ((ly - 1.0).floor() as i64, (ly + 1.0).ceil() as i64);
        if y0 - 2 < 0 || y1 + 3 > h {
            continue;
        }
        let (y0, y1) = (y0 as usize, y1 as usize);
        let thin: Vec<bool> = (0..w)
            .map(|x| !ink.get(x, y0 - 2) && !ink.get(x, y1 + 2) && (y0..=y1).any(|y| ink.get(x, y)))
            .collect();
        // the rows the line itself covers: ink on other rows of the band is a stroke
        // crossing it at a slant (the diagonal of a 2, which erasing would cut in half)
        let line_rows: Vec<bool> = (y0..=y1)
            .map(|y| 2 * (0..w).filter(|&x| ink.get(x, y)).count() > w)
            .collect();
        let stroke = |x: usize| (y0..=y1).any(|y| !line_rows[y - y0] && ink.get(x, y));
        // erase only long runs of thin columns: a digit stroke crossing the line is short
        let mut x = 0;
        while x < w {
            if !thin[x] {
                x += 1;
                continue;
            }
            let a = x;
            while x < w && thin[x] {
                x += 1;
            }
            if x - a >= min_run {
                // a stroke crossing at a slant inside a digit: ink close by above and
                // below, and the line interrupted around it (a slide crosses a whole
                // line, which is erased with it)
                let blank = |x: usize| (y0..=y1).all(|y| !ink.get(x, y));
                let reach = (0.6 * spacing(lines)) as usize;
                let digit = |x: usize| {
                    (x.saturating_sub(reach)..x).any(blank)
                        && (x + 1..(x + reach + 1).min(w)).any(blank)
                };
                let near = |x: usize, y: usize| {
                    (x.saturating_sub(8)..(x + 9).min(w)).any(|x| ink.get(x, y))
                };
                for x in a..x {
                    // (and its neighbours: where the stroke runs along the line)
                    if (x.saturating_sub(1)..(x + 2).min(w)).any(stroke)
                        && digit(x)
                        && near(x, y0 - 2)
                        && near(x, y1 + 2)
                    {
                        continue;
                    }
                    for y in y0..=y1 {
                        out.row_mut(y)[x] = false;
                    }
                }
            }
        }
    }
    out
}

/// Remove long horizontal (staff) and vertical (barline) strokes from an ink mask, and
/// with `staff = Some((top, bottom))` note stems: shorter vertical strokes that run on
/// below the staff (down to the beams) or above it (stems pointing up).
pub fn erase_lines(ink: &Mask, spacing: f64, staff: Option<(f64, f64)>) -> Mask {
    let k = 15.max((spacing * 2.0) as usize);
    let horiz = cv::open(ink, k, 1);
    let mut vert = cv::open(ink, 1, k);
    if let Some((staff_top, staff_bottom)) = staff {
        let kv = 10.max((spacing * 1.15) as usize); // longer than any digit stroke
        let short = cv::open(ink, 1, kv);
        let (comps, labels) = cv::components(&short, false);
        let is_stem: Vec<bool> = comps
            .iter()
            .map(|c| {
                let (top, bottom) = (c.y as f64, (c.y + c.h) as f64);
                let down = bottom > staff_bottom + 0.3 * spacing && top < staff_bottom;
                let up = top < staff_top - 0.8 * spacing && bottom > staff_top - 0.6 * spacing;
                down || up
            })
            .collect();
        if is_stem.iter().any(|&b| b) {
            for (v, &l) in vert.data.iter_mut().zip(&labels.data) {
                if l > 0 && is_stem[l as usize - 1] {
                    *v = true;
                }
            }
        }
    }
    let out = Mask::from_vec(
        ink.w,
        ink.h,
        1,
        (0..ink.data.len())
            .map(|i| ink.data[i] && !horiz.data[i] && !vert.data[i])
            .collect(),
    );
    cv::close(&out, 1, 3)
}
