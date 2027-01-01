//! Step 3a: analyse one tab strip image: geometry, candidate glyphs, bar numbers and
//! chord names (digits are classified later, over all strips at once).
//!
//! Geometry does most of the work, OCR only has to recognise isolated glyphs:
//!  1. paint out the playhead (it can look like a barline or ink),
//!  2. rescale so the staff spacing is ~[`REF_SPACING`] px (all pixel constants were
//!     tuned at that scale),
//!  3. find the 6 staff lines, the staff's horizontal extent (anything beside it, like
//!     a chord diagram box, is ignored), barlines and repeat signs ([`vtt_cv::geometry`]),
//!  4. erase lines, take connected components inside the staff -> candidate glyphs
//!     ([`vtt_glyphs`]),
//!  5. bar numbers: small grey digits above the top line, around each barline,
//!  6. chord names: bold text row above the bar numbers.

pub mod techniques;

use regex::Regex;
use std::sync::LazyLock;
use vtt_cv as cv;
use vtt_cv::geometry::{self, NoStaff};
use vtt_cv::image::{Bgr, Gray};
use vtt_cv::ink;
use vtt_glyphs::{self as glyphs, Glyph};
use vtt_model::{Bar, Rect};
use vtt_ocr::{Ocr, Psm};

/// Staff line spacing (px) all pixel constants were tuned for.
pub const REF_SPACING: f64 = 21.5;
pub use vtt_cv::ink::INK_THRESHOLD;

static CHORD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-G][#b]?(m|maj|min|dim|aug|sus|add)?\d{0,2}(sus\d|add\d)?(/[A-G][#b]?)?$")
        .expect("regex")
});

/// Everything read from one strip.
#[derive(Debug, Clone)]
pub struct StripTab {
    /// y of each staff line, top (string 1) to bottom.
    pub lines: Vec<f64>,
    pub spacing: f64,
    /// Horizontal extent of the staff (x0, x1).
    pub staff_x: (usize, usize),
    pub barlines: Vec<i32>,
    pub bars: Vec<Bar>,
    pub glyphs: Vec<Glyph>,
    pub chord_boxes: Vec<(Rect, String)>,
    /// The strip at the scale the coordinates refer to.
    pub image: Bgr,
}

/// Geometry + candidate glyphs + bar numbers + chord names of a strip.
pub fn analyse_strip(img: &Bgr, ocr: &dyn Ocr) -> Result<StripTab, NoStaff> {
    let mut img = img.clone();
    // paint out the playhead with the median colour of the rest
    let ph = ink::playhead_mask(&img);
    let fill: [u8; 3] = if ph.data.iter().any(|&p| !p) {
        let mut fill = [0u8; 3];
        for (c, f) in fill.iter_mut().enumerate() {
            let vals = img
                .data
                .as_chunks::<3>()
                .0
                .iter()
                .zip(&ph.data)
                .filter(|(_, p)| !**p)
                .map(|(px, _)| px[c]);
            *f = cv::median_u8(vals) as u8; // numpy float -> uint8 assignment truncates
        }
        fill
    } else {
        [255; 3]
    };
    for (px, &p) in img.data.as_chunks_mut::<3>().0.iter_mut().zip(&ph.data) {
        if p {
            px.copy_from_slice(&fill);
        }
    }
    let mut gray = cv::gray(&img);
    let mut lines = geometry::find_staff_lines(&gray)?;
    let mut s = geometry::spacing(&lines);
    if (s / REF_SPACING - 1.0).abs() > 0.08 {
        img = cv::resize_cubic_u8(&img, REF_SPACING / s);
        gray = cv::gray(&img);
        lines = geometry::find_staff_lines(&gray)?;
        s = geometry::spacing(&lines);
    }
    let staff_x = geometry::staff_extent(&gray, &lines);
    let (sx0, sx1) = (staff_x.0 as f64, staff_x.1 as f64);
    let extents: Vec<(usize, usize)> = geometry::find_barlines(&gray, &lines)
        .into_iter()
        .filter(|&(a, b)| b + 3 >= staff_x.0 && a <= staff_x.1 + 3)
        .collect();
    let barlines: Vec<i32> = extents.iter().map(|&(a, b)| ((a + b) / 2) as i32).collect();
    let marks: Vec<(bool, bool)> = extents
        .iter()
        .map(|&e| geometry::repeat_marks(&gray, &lines, e))
        .collect();

    let ink = ink::ink_mask(&img, INK_THRESHOLD);
    let n = lines.len();
    let clean = geometry::erase_lines(
        &geometry::erase_staff_rows(&ink, &lines),
        s,
        Some((lines[0], lines[n - 1])),
    );

    // a staff opening with a barline is the start of a system: clef (and maybe a time
    // signature) right after it. Otherwise the page starts mid-system: nothing to skip.
    let read_from = match barlines.first() {
        Some(&b) if !geometry::staff_continues_left(&gray, &lines, b as usize) => {
            b as f64 + 2.2 * s
        }
        _ => sx0,
    };
    let glyphs = glyphs::find_glyphs(&clean, &gray, &lines, s, (read_from, sx1));

    let mut bars: Vec<Bar> = (0..barlines.len().saturating_sub(1))
        .map(|i| {
            let mut b = Bar::new(None, barlines[i], barlines[i + 1]);
            b.repeat_start = marks[i].1;
            b.repeat_end = marks[i + 1].0;
            b
        })
        .collect();
    read_bar_numbers(&mut bars, &clean, &gray, &lines, s, ocr);
    // a page laid out in whole bars (it ends on a barline) that starts mid-system has its
    // first bar left of the first barline, the previous page's last one closing it
    if let (Some(&first), Some(&last)) = (barlines.first(), barlines.last())
        && sx1 - last as f64 <= s
        && (first as f64 - sx0) > 2.0 * s
        && geometry::staff_continues_left(&gray, &lines, first as usize)
        && glyphs
            .iter()
            .any(|g| g.kind == glyphs::GlyphKind::Digit && g.bbox.right() < first)
    {
        let mut b = Bar::new(None, sx0 as i32, first);
        b.repeat_end = marks[0].0;
        // its number is the one before the next bar's
        b.number = bars.first().and_then(|n| n.number).map(|n| n - 1);
        bars.insert(0, b);
    }
    let chord_boxes: Vec<(Rect, String)> = read_chords(&ink, &gray, &lines, s, ocr)
        .into_iter()
        .filter(|(b, _)| sx0 - s <= b.x as f64 && (b.x as f64) < sx1)
        .collect();
    for bar in &mut bars {
        for (b, name) in &chord_boxes {
            let x = b.x as f64;
            if bar.x0 as f64 - s < x && x < bar.x1 as f64 - s {
                bar.chords.push((x, name.clone()));
            }
        }
    }
    Ok(StripTab {
        lines,
        spacing: s,
        staff_x,
        barlines,
        bars,
        glyphs,
        chord_boxes,
        image: img,
    })
}

/// Bar numbers: small grey digits above the top line, near each bar's left barline
/// (shifted right past the clef on the first bar of a page).
fn read_bar_numbers(
    bars: &mut [Bar],
    clean: &vtt_cv::image::Mask,
    gray: &Gray,
    lines: &[f64],
    s: f64,
    ocr: &dyn Ocr,
) {
    let (num_y0, num_y1) = ((lines[0] - 1.6 * s) as i64, (lines[0] - 0.3 * s) as i64);
    let num_ink = clean.py_rows(num_y0, num_y1);
    let (comps, _) = cv::components(&num_ink, true);
    let num_glyphs: Vec<Rect> = comps
        .iter()
        .filter(|c| c.area > 8)
        .map(|c| Rect::new(c.x, c.y, c.w, c.h))
        .collect();
    for (i, bar) in bars.iter_mut().enumerate() {
        let x0 = bar.x0 as f64;
        let reach = if i == 0 { 3.5 * s } else { s };
        let mut near: Vec<Rect> = num_glyphs
            .iter()
            .filter(|g| x0 - s < g.x as f64 && (g.x as f64) < x0 + reach)
            .copied()
            .collect();
        // pull in the following digits of a multi-digit number
        while let Some(right) = near.iter().map(|g| g.right()).max() {
            let more: Vec<Rect> = num_glyphs
                .iter()
                .filter(|g| {
                    !near.contains(g)
                        && 0.0 <= (g.x - right) as f64
                        && ((g.x - right) as f64) < 0.5 * s
                })
                .copied()
                .collect();
            if more.is_empty() {
                break;
            }
            near.extend(more);
        }
        if near.is_empty() {
            continue;
        }
        let u = Rect::union(near.iter().copied());
        let b = Rect::new(u.x, u.y + num_y0 as i32, u.w, u.h);
        let t = glyphs::ocr_crop(ocr, &glyphs::crop(gray, b, 4), "0123456789", Psm::Line, 4.0);
        bar.number = if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
            t.parse().ok()
        } else {
            None
        };
    }
}

/// Chord names: the bold text row just above the tab (anything higher is e.g. a
/// notation staff). Returns (box, name) for groups that read as a chord name (which
/// drops technique marks like "sl.", "P", "H", and noise).
fn read_chords(
    ink: &vtt_cv::image::Mask,
    gray: &Gray,
    lines: &[f64],
    s: f64,
    ocr: &dyn Ocr,
) -> Vec<(Rect, String)> {
    let chord_y0 = 0.max((lines[0] - 4.0 * s) as i64);
    let chord_ink =
        geometry::erase_lines(ink, s, None).py_rows(chord_y0, (lines[0] - 1.3 * s) as i64);
    let (comps, _) = cv::components(&chord_ink, true);
    let mut cg: Vec<Rect> = comps
        .iter()
        .filter(|c| c.area > 20 && c.h as f64 > 0.5 * s)
        .map(|c| Rect::new(c.x, c.y + chord_y0 as i32, c.w, c.h))
        .collect();
    cg.sort_by_key(|g| g.x);
    let mut groups: Vec<Vec<Rect>> = vec![];
    for g in cg {
        match groups.last_mut() {
            Some(grp) if ((g.x - grp[grp.len() - 1].right()) as f64) < s * 0.5 => grp.push(g),
            _ => groups.push(vec![g]),
        }
    }
    groups
        .into_iter()
        .filter_map(|grp| {
            let b = Rect::union(grp);
            let t = glyphs::ocr_crop(
                ocr,
                &glyphs::crop(gray, b, 6),
                "ABCDEFGmajsudi0123456789#b/+",
                Psm::Line,
                2.0,
            );
            CHORD_RE.is_match(&t).then_some((b, t))
        })
        .collect()
}
