//! Glyph candidates inside the staff and their classification.
//!
//! Candidates are connected components of the line-free ink mask, with two repairs:
//! digits on adjacent strings can touch (big fonts), so tall blobs are cut between the
//! lines; slides/ties drawn as thin lines can glue neighbouring digits, so wide blobs
//! are cut where a column holds almost no ink, slide slashes touching digits are cut
//! off ([`cut_slash`]), and so are arc ends making a digit too tall ([`trim_tails`]).
//! The heads of strum arrows are dropped ([`is_arrow_head`]). Size filters drop stem
//! fragments, time signatures and clef letters; taller thin blobs are parentheses of
//! tied notes, smaller
//! ones marks (slide lines, tie ends: [`GlyphKind::Mark`]). A glyph's appearance
//! ignores the glyphs on other strings next to it (big fonts reach into the window).
//!
//! Classification works over the *whole video at once*: glyphs on which two tesseract
//! modes (single character, single word) agree become self-labelled templates (the tab
//! font is uniform), then every glyph gets the similarity-weighted vote of its 5
//! nearest templates (cosine similarity of fixed-scale appearance windows); a low
//! similarity means junk (clef, line stubs) and leaves the glyph unlabelled.
//!
//! Dead notes are told by shape before that: a digit-sized glyph whose line-free ink
//! lies along both diagonals of its box is an `x` ([`cross_score`]).
//!
//! Digit samples learned from manual corrections (`vtt_learn`) join the seeds,
//! with a heavier vote ([`LEARNED_WEIGHT`]).
//!
//! A template only takes part in the vote if the other templates support its label
//! (leave-one-out, [`supported`]): a junk seed (a glyph both OCR modes misread the same
//! way, a strum arrow read as a digit) can't vouch for itself and for its look-alikes.
//!
//! Each label comes with a confidence: the winning label's share of the vote, lowered
//! when the glyph's own two OCR reads agree on another digit. Notes below
//! [`UNCERTAIN_BELOW`] are the ones to check first.

use rayon::prelude::*;
use vtt_cv::image::{Gray, Img, Mask};
use vtt_cv::{self as cv, Component};
use vtt_model::{Rect, Sample};
use vtt_ocr::{Ocr, Psm};

/// Feature window size (width, height).
pub const FEAT_W: usize = 20;
pub const FEAT_H: usize = 26;

/// Confidence below which a read is flagged as uncertain (to check first).
pub const UNCERTAIN_BELOW: f32 = 0.7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphKind {
    Digit,
    Paren,
    /// Smaller than digits (below 0.65x their height): a slide line, the end of a tie
    /// or arc, a speck. Never labelled (left out of the digit vote and the notes), kept
    /// for technique detection.
    Mark,
}

#[derive(Debug, Clone)]
pub struct Glyph {
    pub bbox: Rect,
    /// Nearest staff line, 1 = top (highest string).
    pub string: u8,
    /// Normalised appearance vector for template matching (FEAT_H x FEAT_W).
    pub feat: Vec<f32>,
    /// Grayscale crop (for OCR).
    pub crop: Gray,
    pub kind: GlyphKind,
    /// Recognised character ("" = unrecognised).
    pub label: String,
    /// How sure the classification is, 0..=1 (see [`knn_label`]).
    pub confidence: f32,
    /// How much the line-free ink looks like an `x` (a dead note), 0..=1, see
    /// [`cross_score`].
    pub cross: f32,
}

/// A candidate blob: box and pixel count.
#[derive(Debug, Clone, Copy)]
struct Blob {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
    area: i64,
}

impl From<Component> for Blob {
    fn from(c: Component) -> Self {
        Blob {
            x: c.x as i64,
            y: c.y as i64,
            w: c.w as i64,
            h: c.h as i64,
            area: c.area as i64,
        }
    }
}

/// Tight box of the set pixels of `mask[y0:y1, x0:x1]` (offset back to image
/// coordinates), if there are at least 15 of them.
fn tight_blob(mask: &Mask, x0: i64, y0: i64, x1: i64, y1: i64) -> Option<Blob> {
    let (mut minx, mut miny, mut maxx, mut maxy, mut n) = (i64::MAX, i64::MAX, -1, -1, 0);
    for y in y0.max(0)..y1.min(mask.h as i64) {
        for x in x0.max(0)..x1.min(mask.w as i64) {
            if mask.get(x as usize, y as usize) {
                minx = minx.min(x);
                miny = miny.min(y);
                maxx = maxx.max(x);
                maxy = maxy.max(y);
                n += 1;
            }
        }
    }
    (n >= 15).then_some(Blob {
        x: minx,
        y: miny,
        w: maxx - minx + 1,
        h: maxy - miny + 1,
        area: n,
    })
}

/// Whether a blob is a vertical stroke: at least 85% of its rows hold ink over at most
/// max(3, 0.2 x spacing) px, all within one such column band (a 7's diagonal isn't).
/// The 2 rows at each end don't count: that's where a stem meets the digits it joins.
fn is_stroke(mask: &Mask, b: &Blob, s: f64) -> bool {
    let max_w = (0.2 * s).max(3.0) as i64;
    let (mut lo, mut hi, mut thin) = (i64::MAX, i64::MIN, 0);
    let rows = b.y + 2..b.y + b.h - 2;
    let n = rows.end - rows.start;
    for y in rows {
        let xs: Vec<i64> = (b.x..b.x + b.w)
            .filter(|&x| mask.get(x as usize, y as usize))
            .collect();
        if let (Some(&first), Some(&last)) = (xs.first(), xs.last())
            && last - first < max_w
        {
            (lo, hi) = (lo.min(first), hi.max(last));
            thin += 1;
        }
    }
    n > 0 && 20 * thin >= 17 * n && hi - lo < max_w
}

/// A blob wider than a digit, split around the slide slashes glued to it (the slashes
/// are dropped). A slash shows as at least 0.25 spacing of consecutive columns holding
/// one short run of ink each, steadily moving up or down; a digit's columns hold two
/// runs or a tall one, except flat strokes (the bar of a 5 or a 7), which don't move.
/// Then what is left of a staff line where a slash ran along it is trimmed off the
/// pieces' ends (see [`trim_line_ends`]).
fn cut_slash(mask: &Mask, b: Blob, lines: &[f64], s: f64) -> Vec<Blob> {
    if (b.w as f64) < 0.9 * s || b.h as f64 > 1.3 * s {
        return vec![b];
    }
    let cols = column_runs(mask, &b);
    let mut slash = vec![false; cols.len()];
    let mut i = 0;
    while i < cols.len() {
        let thin = |c: Option<(i64, i64, usize)>| {
            c.is_some_and(|(y0, y1, n)| (y1 - y0 + 1) as usize == n && (n as f64) <= 0.3 * s)
        };
        if !thin(cols[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < cols.len() && thin(cols[i]) {
            i += 1;
        }
        let ys: Vec<f64> = cols[start..i]
            .iter()
            .flatten()
            .map(|&(y0, y1, _)| (y0 + y1) as f64 / 2.0)
            .collect();
        let travel = (ys[ys.len() - 1] - ys[0]).abs();
        let (lo, hi) = ys
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), &y| (l.min(y), h.max(y)));
        if (ys.len() as f64) >= 0.25 * s && travel >= 0.2 * s && hi - lo <= travel + 2.0 {
            slash[start..i].iter_mut().for_each(|v| *v = true);
        }
    }
    let mut pieces = vec![];
    let mut start = None;
    for cx in 0..=b.w {
        if cx < b.w && !slash[cx as usize] {
            start.get_or_insert(cx);
        } else if let Some(st) = start.take()
            && let Some(piece) = tight_blob(mask, b.x + st, b.y, b.x + cx, b.y + b.h)
        {
            pieces.extend(trim_line_ends(mask, piece, lines, s));
        }
    }
    pieces
}

/// A blob too tall for a digit without the thin tail it may have at its top or
/// bottom (rows holding one run of at most 0.12 spacing: the end of an arc or a slash
/// touching a digit), if that makes it shorter than `max_h`.
fn trim_tails(mask: &Mask, b: Blob, max_h: f64, s: f64) -> Option<Blob> {
    let thin = |y: i64| {
        let xs: Vec<i64> = (b.x..b.x + b.w)
            .filter(|&x| mask.get(x as usize, y as usize))
            .collect();
        match (xs.first(), xs.last()) {
            (Some(&a), Some(&z)) => {
                (z - a + 1) as usize == xs.len() && ((z - a + 1) as f64) <= 0.12 * s
            }
            _ => true,
        }
    };
    let (mut y0, mut y1) = (b.y, b.y + b.h);
    while ((y1 - y0) as f64) >= max_h {
        if thin(y0) {
            y0 += 1;
        } else if thin(y1 - 1) {
            y1 -= 1;
        } else {
            return None;
        }
    }
    tight_blob(mask, b.x, y0, b.x + b.w, y1)
}

/// Each column of a blob: first and last row holding ink, and how many do.
fn column_runs(mask: &Mask, b: &Blob) -> Vec<Option<(i64, i64, usize)>> {
    (b.x..b.x + b.w)
        .map(|x| {
            let ys: Vec<i64> = (b.y..b.y + b.h)
                .filter(|&y| mask.get(x as usize, y as usize))
                .collect();
            Some((*ys.first()?, *ys.last()?, ys.len()))
        })
        .collect()
}

/// A piece cut off a slash, without the bit of staff line it may still hold at its
/// left or right end: at least 0.2 spacing of columns whose ink all lies within 0.25
/// spacing of a line (a digit reaches further). Only for pieces wider than a digit.
fn trim_line_ends(mask: &Mask, b: Blob, lines: &[f64], s: f64) -> Option<Blob> {
    if (b.w as f64) < 0.7 * s {
        return Some(b);
    }
    let cols = column_runs(mask, &b);
    let on_line = |c: &Option<(i64, i64, usize)>| match *c {
        None => true,
        Some((y0, y1, _)) => lines
            .iter()
            .any(|&l| y0 as f64 >= l - 0.25 * s && y1 as f64 <= l + 0.25 * s),
    };
    let left = cols.iter().take_while(|c| on_line(c)).count();
    let right = cols.iter().rev().take_while(|c| on_line(c)).count();
    let min = (0.2 * s).ceil() as usize;
    let x0 = b.x + if left >= min { left as i64 } else { 0 };
    let x1 = b.x + b.w - if right >= min { right as i64 } else { 0 };
    if x0 >= x1 {
        return None;
    }
    tight_blob(mask, x0, b.y, x1, b.y + b.h)
}

/// Whether a blob is one half of the head of a strum arrow: the shaft (a long vertical
/// line, erased with the barlines, also through the head) runs along one side of it in
/// the strip, from its apex on through its base for at least 1.2 spacings more, and
/// its rows reach that side, growing from the apex to the base. Left
/// in, each half would pass for a digit (a 4 or a 1).
fn is_arrow_head(mask: &Mask, gray: &Gray, b: &Blob, s: f64) -> bool {
    let dark = |x: i64, y: i64| {
        x >= 0
            && y >= 0
            && (x as usize) < gray.w
            && (y as usize) < gray.h
            && u16::from(gray.get(x as usize, y as usize)) < vtt_cv::ink::INK_THRESHOLD
    };
    let rows: Vec<Option<(i64, i64)>> = (b.y..b.y + b.h)
        .map(|y| {
            let xs: Vec<i64> = (b.x..b.x + b.w)
                .filter(|&x| mask.get(x as usize, y as usize))
                .collect();
            Some((*xs.first()?, *xs.last()?))
        })
        .collect();
    if rows.iter().any(Option::is_none) {
        return false;
    }
    let rows: Vec<(i64, i64)> = rows.into_iter().flatten().collect();
    let widths: Vec<i64> = rows.iter().map(|r| r.1 - r.0 + 1).collect();
    // (the base's corner may be cut off: its last two rows don't count)
    let n = widths.len().saturating_sub(2);
    let grows = widths[..n].windows(2).all(|w| w[1] + 1 >= w[0]);
    let shrinks = widths[widths.len() - n..]
        .windows(2)
        .all(|w| w[1] <= w[0] + 1);
    let (top, bottom) = (b.y, b.y + b.h);
    let most = |n: usize| n * 4 >= rows.len() * 3;
    for (sx, touches) in [
        (
            b.x - 1,
            most(rows.iter().filter(|r| r.0 <= b.x + 1).count()),
        ),
        (
            b.x + b.w,
            most(rows.iter().filter(|r| r.1 >= b.x + b.w - 2).count()),
        ),
    ] {
        let Some(x) = [sx, if sx < b.x { sx - 1 } else { sx + 1 }]
            .into_iter()
            .find(|&x| (top..bottom).all(|y| dark(x, y)))
        else {
            continue;
        };
        let below = (bottom..).take_while(|&y| dark(x, y)).take(200).count();
        let above = (0..top).rev().take_while(|&y| dark(x, y)).take(200).count();
        // (the apex, on the shaft, sticks out a little)
        let (long, short) = (1.2 * s, 0.5 * s);
        if touches
            && ((grows && below as f64 >= long && (above as f64) < short)
                || (shrinks && above as f64 >= long && (below as f64) < short))
        {
            return true;
        }
    }
    false
}

/// Glyph candidates in a cleaned (line-free) ink mask. `gray` is the strip at the same
/// scale (for features and OCR crops), `x_range` the columns read (glyph centres
/// strictly inside: after the clef, within the staff).
pub fn find_glyphs(
    clean: &Mask,
    gray: &Gray,
    lines: &[f64],
    s: f64,
    x_range: (f64, f64),
) -> Vec<Glyph> {
    let n_lines = lines.len() as f64;
    let (comps, _) = cv::components(clean, true);
    // wide blobs: cut where a column holds (almost) no ink
    let mut unglued = vec![];
    for b in comps.into_iter().map(Blob::from) {
        if b.w as f64 >= 1.2 * s && (b.h as f64) < n_lines * s {
            let solid: Vec<bool> = (b.x..b.x + b.w)
                .map(|x| {
                    (b.y..b.y + b.h)
                        .filter(|&y| clean.get(x as usize, y as usize))
                        .count()
                        > 2
                })
                .collect();
            let mut start = None;
            for cx in 0..=b.w {
                if cx < b.w && solid[cx as usize] {
                    start.get_or_insert(cx);
                } else if let Some(st) = start.take()
                    && let Some(piece) = tight_blob(clean, b.x + st, b.y, b.x + cx, b.y + b.h)
                {
                    unglued.push(piece);
                }
            }
        } else {
            unglued.push(b);
        }
    }
    // a slide's slash touching the digits it joins: cut it off
    let unglued: Vec<Blob> = unglued
        .into_iter()
        .flat_map(|b| cut_slash(clean, b, lines, s))
        .collect();
    // tall blobs: cut between the staff lines (stacked digits touching, a digit glued to
    // a tie or a stem), unless they span 2.5+ spacings and are wider than digits: a time
    // signature, left whole, then dropped
    let (top, bot) = (lines[0] - 0.5 * s, lines[lines.len() - 1] + 0.5 * s);
    let digit_like = |b: &Blob| {
        let (w, h) = (b.w as f64, b.h as f64);
        let (cx, cy) = (b.x as f64 + w / 2.0, b.y as f64 + h / 2.0);
        top < cy
            && cy < bot
            && cx > x_range.0
            && cx < x_range.1
            && 0.18 * s < w
            && w < 1.2 * s
            && 0.45 * s < h
            && h < 1.3 * s
    };
    let med_w = {
        let ws: Vec<f64> = unglued
            .iter()
            .filter(|b| digit_like(b))
            .map(|b| b.w as f64)
            .collect();
        if ws.is_empty() {
            0.6 * s
        } else {
            cv::median(&ws)
        }
    };
    let mut pieces = vec![];
    for b in unglued {
        if 1.3 * s <= b.h as f64
            && (b.h as f64) < n_lines * s
            && (b.w as f64) < 1.2 * s
            && !(b.h as f64 >= 2.5 * s && b.w as f64 > 1.6 * med_w)
        {
            let mut cuts = vec![b.y];
            for pair in lines.windows(2) {
                let mid = (pair[0] + pair[1]) / 2.0;
                if (b.y as f64) < mid && mid < (b.y + b.h) as f64 {
                    cuts.push(mid as i64);
                }
            }
            cuts.push(b.y + b.h);
            for c in cuts.windows(2) {
                // a vertical stroke is the stem joining two digits of a chord or a
                // piece of a barline, not a "1" (its flag isn't thin)
                if let Some(piece) = tight_blob(clean, b.x, c[0], b.x + b.w, c[1])
                    && !is_stroke(clean, &piece, s)
                {
                    pieces.push(piece);
                }
            }
        } else {
            pieces.push(b);
        }
    }
    // size and position filters
    let comps: Vec<(Blob, f64, f64)> = pieces
        .into_iter()
        .filter_map(|b| {
            let (cx, cy) = (b.x as f64 + b.w as f64 / 2.0, b.y as f64 + b.h as f64 / 2.0);
            let (w, h) = (b.w as f64, b.h as f64);
            let ok = top < cy
                && cy < bot
                && cx > x_range.0
                && cx < x_range.1
                && b.area >= 15
                && 0.18 * s < w
                && w < 1.2 * s // thinner = stem fragment
                && 0.45 * s < h
                && h < 1.3 * s
                && !is_arrow_head(clean, gray, &b, s);
            ok.then_some((b, cx, cy))
        })
        .collect();
    let digit_h = if comps.is_empty() {
        s * 0.8
    } else {
        cv::median(&comps.iter().map(|c| c.0.h as f64).collect::<Vec<_>>())
    };
    let found: Vec<(Rect, u8, GlyphKind, f64, f64)> = comps
        .into_iter()
        .filter_map(|(b, cx, cy)| {
            // too tall for a digit, maybe because of the end of an arc touching it
            let (b, cx, cy) = if b.h as f64 >= 1.15 * digit_h && b.w as f64 >= 0.4 * s {
                let t = trim_tails(clean, b, 1.05 * digit_h, s)?;
                (
                    t,
                    t.x as f64 + t.w as f64 / 2.0,
                    t.y as f64 + t.h as f64 / 2.0,
                )
            } else {
                (b, cx, cy)
            };
            let (w, h) = (b.w as f64, b.h as f64);
            let kind = if h > 1.15 * digit_h && w < 0.4 * s {
                GlyphKind::Paren // taller than digits and thin
            } else if h < 0.65 * digit_h {
                GlyphKind::Mark // grace-note digits are ~0.7
            } else if h < 1.15 * digit_h {
                GlyphKind::Digit
            } else {
                return None; // time signature, clef letters
            };
            let string = nearest_line(lines, cy);
            let bbox = Rect::new(b.x as i32, b.y as i32, b.w as i32, b.h as i32);
            Some((bbox, string, kind, cx, cy))
        })
        .collect();
    // glyphs on other strings close enough to show in a glyph's feature window or crop
    let reach = s as i32;
    found
        .iter()
        .map(|&(bbox, string, kind, cx, cy)| {
            let others: Vec<Rect> = found
                .iter()
                .filter(|o| {
                    o.2 != GlyphKind::Mark
                        && o.1 != string
                        && o.0.x < bbox.right() + reach
                        && bbox.x < o.0.right() + reach
                        && o.0.y < bbox.bottom() + reach
                        && bbox.y < o.0.bottom() + reach
                })
                .map(|o| o.0)
                .collect();
            Glyph {
                bbox,
                string,
                feat: feature(gray, bbox, &others, cx, cy, s),
                crop: isolated_crop(gray, bbox, &others, 4),
                kind,
                label: String::new(),
                confidence: 1.0,
                cross: cross_score(clean, bbox),
            }
        })
        .collect()
}

/// Score at or above which a digit-sized glyph is read as an `x` (dead note).
pub const CROSS_MIN: f32 = 0.85;

/// How much the ink of `mask` in box `b` looks like an `x`, 0..=1: the lowest of the
/// share of its pixels lying along the box diagonals and how much of each diagonal is
/// inked. 0 for boxes far from square. No digit has both diagonals and nothing else.
pub fn cross_score(mask: &Mask, b: Rect) -> f32 {
    let (w, h) = (b.w as f64, b.h as f64);
    if w < 4.0 || h < 4.0 || !(0.55..=1.6).contains(&(w / h)) {
        return 0.0;
    }
    let ink = |x: i64, y: i64| {
        x >= 0 && y >= 0 && (x as usize) < mask.w && (y as usize) < mask.h && {
            mask.get(x as usize, y as usize)
        }
    };
    let (mut n, mut near) = (0usize, 0usize);
    for y in b.y as i64..b.bottom() as i64 {
        for x in b.x as i64..b.right() as i64 {
            if ink(x, y) {
                let u = (x - b.x as i64) as f64 / (w - 1.0);
                let v = (y - b.y as i64) as f64 / (h - 1.0);
                n += 1;
                if (u - v).abs().min((u + v - 1.0).abs()) < 0.2 {
                    near += 1;
                }
            }
        }
    }
    if n == 0 {
        return 0.0;
    }
    // is there ink around each of a few points along a diagonal
    let (rx, ry) = ((0.12 * w).max(1.0) as i64, (0.12 * h).max(1.0) as i64);
    let covered = |anti: bool| {
        let pts = 12;
        let hits = (0..pts)
            .filter(|&k| {
                let t = 0.1 + 0.8 * k as f64 / (pts - 1) as f64;
                let u = if anti { 1.0 - t } else { t };
                let (cx, cy) = (
                    b.x as i64 + (u * (w - 1.0)).round() as i64,
                    b.y as i64 + (t * (h - 1.0)).round() as i64,
                );
                (cy - ry..=cy + ry).any(|y| (cx - rx..=cx + rx).any(|x| ink(x, y)))
            })
            .count();
        hits as f32 / pts as f32
    };
    (near as f32 / n as f32)
        .min(covered(false))
        .min(covered(true))
}

/// 1-based index of the staff line nearest to `y` (first one on ties).
fn nearest_line(lines: &[f64], y: f64) -> u8 {
    let mut best = 0;
    for (i, ly) in lines.iter().enumerate() {
        if (y - ly).abs() < (y - lines[best]).abs() {
            best = i;
        }
    }
    best as u8 + 1
}

/// `gray[y-pad : y+h+pad, x-pad : x+w+pad]` (start clipped at 0).
pub fn crop(gray: &Gray, b: Rect, pad: i32) -> Gray {
    let (x, y, w, h) = (b.x as i64, b.y as i64, b.w as i64, b.h as i64);
    let pad = pad as i64;
    gray.py_crop(0.max(x - pad), 0.max(y - pad), x + w + pad, y + h + pad)
}

/// Whether `(x, y)` is within `b` grown by `m`.
fn in_box(b: Rect, m: i64, x: i64, y: i64) -> bool {
    b.x as i64 - m <= x
        && x < b.right() as i64 + m
        && b.y as i64 - m <= y
        && y < b.bottom() as i64 + m
}

/// Whether a pixel belongs to a neighbouring glyph (on another string) rather than to
/// glyph `b`: inside a neighbour's box (grown by 1 px for antialiasing), not in `b`'s.
fn neighbour_pixel(b: Rect, others: &[Rect], x: i64, y: i64) -> bool {
    !in_box(b, 0, x, y) && others.iter().any(|&o| in_box(o, 1, x, y))
}

/// Fixed-scale window around a glyph centre (keeps the aspect: '1' stays narrow),
/// resized to FEAT_W x FEAT_H, ink = high, background removed, L2-normalised. Glyphs on
/// other strings (`others`) are blanked to the background: with big fonts, a digit on
/// the next string reaches into the window and changes the shape (a 0 with the bottom
/// of another 0 above it looks like a 6).
pub fn feature(gray: &Gray, b: Rect, others: &[Rect], cx: f64, cy: f64, s: f64) -> Vec<f32> {
    let (hw, hh) = ((0.45 * s) as i64, (0.55 * s) as i64);
    let (x0, y0) = (cx as i64 - hw, cy as i64 - hh);
    // replicated border (the window may stick out of the strip)
    let mut win = Img::<f32>::new((2 * hw) as usize, (2 * hh) as usize, 1);
    for y in 0..2 * hh {
        for x in 0..2 * hw {
            let v = cv::at_replicate(gray, x0 + x, y0 + y);
            win.set(x as usize, y as usize, 0, v as f32);
        }
    }
    let bg = median_f32(&win.data);
    for y in 0..2 * hh {
        for x in 0..2 * hw {
            if neighbour_pixel(b, others, x0 + x, y0 + y) {
                win.set(x as usize, y as usize, 0, bg);
            }
        }
    }
    let win = cv::resize_area_up_f32(&win, FEAT_W, FEAT_H);
    let mut v: Vec<f32> = win.data.iter().map(|p| 255.0 - p).collect();
    let med = median_f32(&v);
    for p in &mut v {
        *p = (*p - med).max(0.0); // remove background (white or highlight yellow)
    }
    let norm = v.iter().map(|p| p * p).sum::<f32>().sqrt();
    if norm > 0.0 {
        v.iter_mut().for_each(|p| *p /= norm);
    }
    v
}

fn median_f32(v: &[f32]) -> f32 {
    let mut sorted = v.to_vec();
    sorted.sort_by(f32::total_cmp);
    let n = sorted.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    }
}

/// [`crop`] with glyphs on other strings set to the background (median of the crop),
/// for OCR.
pub fn isolated_crop(gray: &Gray, b: Rect, others: &[Rect], pad: i32) -> Gray {
    let mut c = crop(gray, b, pad);
    let (ox, oy) = (0.max(b.x - pad) as i64, 0.max(b.y - pad) as i64);
    let bg = cv::median_u8(c.data.iter().copied()) as u8;
    for y in 0..c.h {
        for x in 0..c.w {
            if neighbour_pixel(b, others, ox + x as i64, oy + y as i64) {
                c.set(x, y, 0, bg);
            }
        }
    }
    c
}

/// OCR of a small crop: upscale (cubic), Otsu binarisation, white margin.
pub fn ocr_crop(ocr: &dyn Ocr, crop: &Gray, whitelist: &str, psm: Psm, scale: f64) -> String {
    let big = cv::resize_cubic_u8(crop, scale);
    let bin = cv::threshold_otsu(&big);
    let padded = cv::pad_constant(&bin, 30, 255);
    ocr.read(&padded, psm, whitelist)
}

#[derive(Debug, thiserror::Error)]
#[error("no confidently recognised digits")]
pub struct NoSeeds;

/// OCR reads of a digit glyph in the two modes (single character, single word).
pub fn seed_reads(g: &Glyph, ocr: &dyn Ocr) -> (String, String) {
    const DIGITS: &str = "0123456789";
    (
        ocr_crop(ocr, &g.crop, DIGITS, Psm::Char, 3.0),
        ocr_crop(ocr, &g.crop, DIGITS, Psm::Word, 3.0),
    )
}

/// Seed (template) indices: glyphs whose two OCR reads agree on a single character.
pub fn seeds(reads: &[(String, String)]) -> Vec<usize> {
    (0..reads.len())
        .filter(|&k| reads[k].0 == reads[k].1 && reads[k].0.chars().count() == 1)
        .collect()
}

/// A glyph less similar than this to every template is read again (digits of the same
/// font are above 0.95).
const ODD_BELOW: f32 = 0.9;
/// Glyphs this similar are the same digit.
const SAME_GLYPH: f32 = 0.97;

fn best_similarity(feat: &[f32], refs: &[Ref]) -> f32 {
    refs.iter()
        .map(|r| feat.iter().zip(r.feat).map(|(a, b)| a * b).sum())
        .fold(0.0, f32::max)
}

/// The digit the OCR reads at other sizes than [`seed_reads`]', when all its reads
/// agree.
fn reread(g: &Glyph, ocr: &dyn Ocr) -> Option<String> {
    let reads: Vec<String> = [2.0, 4.0]
        .into_iter()
        .flat_map(|scale| {
            [Psm::Char, Psm::Word].map(|psm| ocr_crop(ocr, &g.crop, "0123456789", psm, scale))
        })
        .filter(|r| !r.is_empty())
        .collect();
    let first = reads.first()?;
    (reads.len() >= 2 && first.chars().count() == 1 && reads.iter().all(|r| r == first))
        .then(|| first.clone())
}

/// Similarity-weighted vote of the 5 most similar seeds (cosine similarity, features
/// are L2-normalised). "" when even the best match is below `min_sim`. Also returns
/// the confidence: the winner's share of the total vote weight (1 = unanimous).
pub fn knn_label(
    feat: &[f32],
    seed_feats: &[&[f32]],
    seed_labels: &[&str],
    min_sim: f32,
) -> (String, f32) {
    let refs: Vec<Ref> = seed_feats
        .iter()
        .zip(seed_labels)
        .map(|(f, l)| Ref {
            feat: f,
            label: l,
            learned: false,
        })
        .collect();
    let (label, confidence, _) = vote(feat, &refs, min_sim);
    (label, confidence)
}

/// Weight of a learned sample's vote (a self-labelled seed weighs its similarity): a
/// label someone checked outweighs the seeds it competes with among the 5 nearest.
pub const LEARNED_WEIGHT: f32 = 5.0;

/// A labelled glyph taking part in the vote: a seed or a learned sample.
struct Ref<'a> {
    feat: &'a [f32],
    label: &'a str,
    learned: bool,
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| *a as f64 * *b as f64)
        .sum::<f64>() as f32
}

/// See [`supported`].
const FEW_LOOKALIKES: usize = 5;

/// Which references take part in the vote: each one is checked against the others
/// (leave-one-out), so that a junk template can't vouch for itself.
///
/// - A seed is dropped when the mean appearance of another label is closer to it than
///   the mean of its own label (without it), and at least `min_sim` similar: a glyph
///   tesseract consistently misreads (a "1" on some string read as "4" every time)
///   forms a cluster of templates that support each other, but still looks like the
///   average glyph of its true label more than like the average of the label read.
/// - Then a seed is kept only if one of its 5 most similar other templates (seeds
///   kept by the first check and learned samples, at least `min_sim` similar) has its
///   label. Without any, nothing vouches for it: a lone misread (a strum arrow read as
///   "4") would otherwise label all its look-alikes. A minority label among the
///   neighbours is enough (a rare digit next to many look-alikes of another one).
///   Seeds that look like at most [`FEW_LOOKALIKES`] other glyphs (`glyphs`: all the
///   digit glyphs) are kept anyway: they hardly label anything but themselves, and
///   both OCR modes agreeing is the best clue there is for an odd glyph (a digit glued
///   to a slide line).
/// - A learned sample is checked against the other learned samples only (a correction
///   is meant to overrule the OCR seeds around it), and kept when none is nearby
///   (someone checked it).
fn supported(refs: &[Ref], glyphs: &[&[f32]], min_sim: f32) -> Vec<bool> {
    // sum and count of the seed appearances of each label
    let mut classes: Vec<(&str, Vec<f32>, usize)> = vec![];
    for r in refs.iter().filter(|r| !r.learned) {
        let i = match classes.iter().position(|c| c.0 == r.label) {
            Some(i) => i,
            None => {
                classes.push((r.label, vec![0.0; r.feat.len()], 0));
                classes.len() - 1
            }
        };
        let c = &mut classes[i];
        c.1.iter_mut().zip(r.feat).for_each(|(s, v)| *s += v);
        c.2 += 1;
    }
    let typical: Vec<bool> = refs
        .par_iter()
        .map(|r| {
            if r.learned {
                return true;
            }
            let (mut own, mut best) = (f32::MIN, (f32::MIN, ""));
            for (label, sum, n) in &classes {
                let mean: Vec<f32> = if *label == r.label {
                    if *n == 1 {
                        continue;
                    }
                    sum.iter().zip(r.feat).map(|(s, v)| s - v).collect()
                } else {
                    sum.clone()
                };
                let norm = dot(&mean, &mean).sqrt();
                let sim = if norm > 0.0 {
                    dot(&mean, r.feat) / norm
                } else {
                    0.0
                };
                if *label == r.label {
                    own = sim;
                }
                if sim > best.0 {
                    best = (sim, label);
                }
            }
            own >= best.0 || best.0 < min_sim
        })
        .collect();
    (0..refs.len())
        .into_par_iter()
        .map(|k| {
            let r = &refs[k];
            if !typical[k] {
                return false;
            }
            let mut sims: Vec<(f32, &str)> = refs
                .iter()
                .enumerate()
                .filter(|&(j, o)| j != k && typical[j] && (o.learned || !r.learned))
                .map(|(_, o)| (dot(r.feat, o.feat), o.label))
                .filter(|s| s.0 >= min_sim)
                .collect();
            sims.sort_by(|a, b| b.0.total_cmp(&a.0));
            sims.truncate(5);
            if r.learned {
                return sims.is_empty() || sims.iter().any(|s| s.1 == r.label);
            }
            sims.iter().any(|s| s.1 == r.label) || {
                // (the glyph itself is among them)
                let alike = glyphs.iter().filter(|g| dot(r.feat, g) >= min_sim).count();
                alike <= FEW_LOOKALIKES + 1
            }
        })
        .collect()
}

/// The vote behind [`knn_label`], over seeds and learned samples (the latter weigh
/// [`LEARNED_WEIGHT`] times more). Also tells whether a learned sample voted for the
/// winner.
fn vote(feat: &[f32], refs: &[Ref], min_sim: f32) -> (String, f32, bool) {
    let mut sims: Vec<(f32, usize)> = refs
        .iter()
        .enumerate()
        .map(|(k, r)| (dot(feat, r.feat), k))
        .collect();
    sims.sort_by(|a, b| b.0.total_cmp(&a.0)); // stable: ties keep seed order
    if sims.first().is_none_or(|s| s.0 < min_sim) {
        return (String::new(), 0.0, false);
    }
    // first seen wins ties, like Counter.most_common
    let mut votes: Vec<(&str, f32, bool)> = vec![];
    for &(sim, k) in sims.iter().take(5) {
        if sim >= min_sim {
            let r = &refs[k];
            let w = if r.learned { LEARNED_WEIGHT * sim } else { sim };
            match votes.iter_mut().find(|v| v.0 == r.label) {
                Some(v) => {
                    v.1 += w;
                    v.2 |= r.learned;
                }
                None => votes.push((r.label, w, r.learned)),
            }
        }
    }
    let mut best = votes[0];
    for &v in &votes[1..] {
        if v.1 > best.1 {
            best = v;
        }
    }
    let total: f32 = votes.iter().map(|v| v.1).sum();
    let confidence = if total > 0.0 { best.1 / total } else { 0.0 };
    (best.0.to_string(), confidence, best.2)
}

/// Label digit glyphs in place (kNN over self-labelled seeds and `learned` samples
/// from manual corrections), dead notes (`x`) and parentheses by shape. Unrecognised
/// glyphs get the label "".
pub fn classify_glyphs(
    glyphs: &mut [&mut Glyph],
    ocr: &dyn Ocr,
    min_sim: f32,
    learned: &[Sample],
) -> Result<(), NoSeeds> {
    // an `x` (dead note) is told by its shape, and kept out of the digit vote
    for g in glyphs.iter_mut() {
        if g.kind == GlyphKind::Digit && g.cross >= CROSS_MIN {
            g.label = "x".into();
            g.confidence = g.cross;
        }
    }
    let digit_idx: Vec<usize> = (0..glyphs.len())
        .filter(|&i| glyphs[i].kind == GlyphKind::Digit && glyphs[i].label.is_empty())
        .collect();
    let reads: Vec<(String, String)> = digit_idx
        .par_iter()
        .map(|&i| seed_reads(glyphs[i], ocr))
        .collect();
    let seeds = seeds(&reads);
    if seeds.is_empty() {
        return Err(NoSeeds);
    }
    let refs: Vec<Ref> = seeds
        .iter()
        .map(|&k| Ref {
            feat: &glyphs[digit_idx[k]].feat,
            label: &reads[k].0,
            learned: false,
        })
        // (a sample from another feature layout can't be compared)
        .chain(
            learned
                .iter()
                .filter(|s| s.feat.len() == FEAT_W * FEAT_H)
                .map(|s| Ref {
                    feat: &s.feat,
                    label: &s.label,
                    learned: true,
                }),
        )
        .collect();
    let feats: Vec<&[f32]> = digit_idx.iter().map(|&i| &glyphs[i].feat[..]).collect();
    let keep = supported(&refs, &feats, min_sim);
    tracing::info!(
        "{} of {} digit templates supported by the others",
        keep.iter().filter(|&&k| k).count(),
        refs.len()
    );
    let refs: Vec<Ref> = refs
        .into_iter()
        .zip(keep)
        .filter_map(|(r, keep)| keep.then_some(r))
        .collect();
    let labels: Vec<(String, f32, bool)> = digit_idx
        .par_iter()
        .map(|&i| vote(&glyphs[i].feat, &refs, min_sim))
        .collect();
    // a digit unlike every template may be one the video has no template of (a lone
    // 9 read as the nearest 0): ask the OCR again, at other sizes
    let odd: Vec<(usize, String)> = digit_idx
        .par_iter()
        .zip(&labels)
        .filter(|(i, l)| !l.0.is_empty() && best_similarity(&glyphs[**i].feat, &refs) < ODD_BELOW)
        .filter_map(|(&i, _)| Some((i, reread(glyphs[i], ocr)?)))
        .filter(|(_, read)| !refs.iter().any(|r| r.label == read))
        .collect();
    for ((&i, (label, confidence, taught)), read) in digit_idx.iter().zip(labels).zip(&reads) {
        // both OCR modes agree on another digit: the neighbours may well be wrong
        // (unless a learned sample says so: then it's the OCR that was wrong before)
        let contradicted = !taught
            && !label.is_empty()
            && read.0 == read.1
            && read.0.chars().count() == 1
            && read.0 != label;
        glyphs[i].confidence = if contradicted {
            confidence.min(0.5)
        } else {
            confidence
        };
        glyphs[i].label = label;
    }
    // and the same digit elsewhere is read the same
    for (i, read) in odd {
        let feat = glyphs[i].feat.clone();
        for &j in &digit_idx {
            let same: f32 = glyphs[j].feat.iter().zip(&feat).map(|(a, b)| a * b).sum();
            if same >= SAME_GLYPH {
                glyphs[j].label = read.clone();
                glyphs[j].confidence = 0.5; // worth checking
            }
        }
    }
    for g in glyphs.iter_mut().filter(|g| g.kind == GlyphKind::Paren) {
        // which half of the centred window holds more ink tells "(" from ")"
        let (mut left, mut right) = (0f32, 0f32);
        for (i, v) in g.feat.iter().enumerate() {
            if i % FEAT_W < FEAT_W / 2 {
                left += v;
            } else {
                right += v;
            }
        }
        g.label = if left < right { "(" } else { ")" }.into();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cross_shape() {
        // 18x22 glyphs drawn 2 px thick at (5, 5) in a 30x32 mask
        let draw = |ink: &dyn Fn(f64, f64) -> bool| {
            let mut m = Mask::new(30, 32, 1);
            for y in 0..22 {
                for x in 0..18 {
                    let (u, v) = (x as f64 / 17.0, y as f64 / 21.0);
                    m.set(x + 5, y + 5, 0, ink(u, v));
                }
            }
            m
        };
        let b = Rect::new(5, 5, 18, 22);
        let x = draw(&|u, v| (u - v).abs() < 0.08 || (u + v - 1.0).abs() < 0.08);
        assert!(cross_score(&x, b) >= CROSS_MIN, "{}", cross_score(&x, b));
        // a 0 (ring), a 7 (top bar + diagonal), a 4 (diagonal, bar, stem)
        let zero = draw(&|u, v| !(0.12..=0.88).contains(&u) || !(0.1..=0.9).contains(&v));
        let seven = draw(&|u, v| v < 0.1 || (u + v - 1.0).abs() < 0.08);
        let four = draw(&|u, v| {
            (u + v * 0.7 - 0.7).abs() < 0.08 || (v - 0.7).abs() < 0.06 || (u - 0.7).abs() < 0.07
        });
        for (name, m) in [("0", zero), ("7", seven), ("4", four)] {
            assert!(
                cross_score(&m, b) < CROSS_MIN,
                "{name}: {}",
                cross_score(&m, b)
            );
        }
        // far from square: a 1, a dash
        assert_eq!(cross_score(&x, Rect::new(5, 5, 8, 22)), 0.0);
    }

    #[test]
    fn knn_confidence() {
        let (a, b): (&[f32], &[f32]) = (&[1.0, 0.0], &[0.9, 0.435_89]);
        let (label, conf) = knn_label(&[1.0, 0.0], &[a, a, b], &["1", "1", "7"], 0.75);
        assert_eq!(label, "1");
        assert!((conf - 2.0 / 2.9).abs() < 1e-3, "{conf}");
        let (label, conf) = knn_label(&[1.0, 0.0], &[a, a], &["1", "1"], 0.75);
        assert_eq!((label.as_str(), conf), ("1", 1.0));
        let (label, conf) = knn_label(&[0.0, 1.0], &[a], &["1"], 0.75);
        assert_eq!((label.as_str(), conf), ("", 0.0));
    }

    #[test]
    fn learned_samples_outvote_seeds_nearby_only() {
        let r = |feat, label, learned| Ref {
            feat,
            label,
            learned,
        };
        let (six, zero): (&[f32], &[f32]) = (&[1.0, 0.0], &[0.0, 1.0]);
        // a "0" misread as "6" by four seeds, corrected once by hand
        let fixed: &[f32] = &[0.999, 0.044_710];
        let mut refs: Vec<Ref> = (0..4).map(|_| r(six, "6", false)).collect();
        refs.push(r(zero, "0", false));
        let (label, _, taught) = vote(&[1.0, 0.0], &refs, 0.75);
        assert_eq!((label.as_str(), taught), ("6", false));
        refs.push(r(fixed, "0", true));
        let (label, conf, taught) = vote(&[1.0, 0.0], &refs, 0.75);
        assert_eq!((label.as_str(), taught), ("0", true));
        assert!(conf > 0.5, "{conf}");
        // a glyph far from the sample keeps its seeds' label
        let other: &[f32] = &[0.6, 0.8];
        let mut refs: Vec<Ref> = (0..5).map(|_| r(other, "8", false)).collect();
        refs.push(r(fixed, "0", true));
        let (label, conf, taught) = vote(&[0.6, 0.8], &refs, 0.75);
        assert_eq!((label.as_str(), conf, taught), ("8", 1.0, false));
    }

    #[test]
    fn templates_need_support() {
        let r = |feat, label, learned| Ref {
            feat,
            label,
            learned,
        };
        let (one, b, c): (&[f32], &[f32], &[f32]) =
            (&[1.0, 0.0, 0.0], &[0.0, 1.0, 0.0], &[0.0, 0.0, 1.0]);
        // a "1" read as "4" each time it shows up (twice): its copies vouch for each
        // other, but it looks like the average "1", not like the average "4"
        let misread: &[f32] = &[0.980_58, 0.196_12, 0.0];
        let mut refs: Vec<Ref> = (0..6).map(|_| r(one, "1", false)).collect();
        refs.extend((0..2).map(|_| r(misread, "4", false)));
        refs.extend((0..6).map(|_| r(b, "4", false)));
        // a lone "4" nothing else looks like (a strum arrow)
        refs.push(r(c, "4", false));
        // a correction among the seeds of another digit
        refs.push(r(one, "6", true));
        let mut want = vec![true; 6];
        want.extend([false; 2]);
        want.extend([true; 6]);
        want.extend([false, true]);
        // the arrow drops out when many glyphs look like it...
        let glyphs: Vec<&[f32]> = (0..10).map(|_| c).collect();
        assert_eq!(supported(&refs, &glyphs, 0.75), want);
        // ...but is kept when it's (nearly) alone of its kind: then it only labels itself
        want[14] = true;
        assert_eq!(supported(&refs, &[c, c], 0.75), want);
    }
}
