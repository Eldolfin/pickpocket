//! Ink masks shared by page detection and strip OCR.
//!
//! "Ink" is the dark tab content (staff lines, digits, chord names). The moving blue
//! playhead line must not count as ink: it is light blue in some videos (then digits
//! under it stay dark and are not part of it) and dark blue in others (then the whole
//! line is).

use crate as cv;
use crate::image::{Bgr, Mask};

/// Gray level below which a pixel is ink, in strips.
pub const INK_THRESHOLD: u16 = 190;

/// The blue playhead line.
pub fn playhead_mask(bgr: &Bgr) -> Mask {
    let (w, h) = (bgr.w, bgr.h);
    let gray = cv::gray(bgr);
    let hsv = cv::hsv(bgr);
    let mut blue = Mask::new(w, h, 1);
    let mut count = vec![0usize; w];
    let mut gray_sum = vec![0u64; w];
    for y in 0..h {
        for x in 0..w {
            let p = hsv.px(x, y);
            let b = p[0] > 70 && p[0] < 135 && p[1] > 15;
            if b {
                blue.data[y * w + x] = true;
                count[x] += 1;
                gray_sum[x] += gray.get(x, y) as u64;
            }
        }
    }
    // columns the playhead runs through, and whether it is dark there
    let dark_cols: Vec<bool> = (0..w)
        .map(|x| {
            let line = count[x] as f64 > 0.5 * h as f64;
            let mean = gray_sum[x] as f64 / count[x].max(1) as f64;
            line && mean < 140.0
        })
        .collect();
    for (i, b) in blue.data.iter_mut().enumerate() {
        *b = *b && (gray.data[i] > 120 || dark_cols[i % w]);
    }
    blue
}

/// Horizontal position of the playhead line, as a fraction (0..1) of the width: the
/// centre of the one narrow run of columns that are blue over most of the height. None
/// when there's no single clear line (no playhead, or only a wide coloured highlight).
pub fn playhead_x(bgr: &Bgr) -> Option<f64> {
    let (w, h) = (bgr.w, bgr.h);
    if w == 0 || h == 0 {
        return None;
    }
    let hsv = cv::hsv(bgr);
    let mut count = vec![0usize; w];
    for y in 0..h {
        for (x, c) in count.iter_mut().enumerate() {
            let p = hsv.px(x, y);
            if p[0] > 70 && p[0] < 135 && p[1] > 15 {
                *c += 1;
            }
        }
    }
    let line: Vec<bool> = count.iter().map(|&c| c as f64 > 0.6 * h as f64).collect();
    let max_width = (w / 60).max(2);
    let mut runs = vec![];
    let mut x = 0;
    while x < w {
        if !line[x] {
            x += 1;
            continue;
        }
        let x0 = x;
        while x < w && line[x] {
            x += 1;
        }
        if x - x0 <= max_width {
            runs.push((x0, x));
        }
    }
    match runs.as_slice() {
        [(x0, x1)] => Some((x0 + x1) as f64 / 2.0 / w as f64),
        _ => None,
    }
}

/// Pixels darker than `threshold`, except the playhead.
pub fn ink_mask(bgr: &Bgr, threshold: u16) -> Mask {
    let gray = cv::gray(bgr);
    let ph = playhead_mask(bgr);
    Mask::from_vec(
        bgr.w,
        bgr.h,
        1,
        gray.data
            .iter()
            .zip(&ph.data)
            .map(|(&g, &p)| (g as u16) < threshold && !p)
            .collect(),
    )
}
