//! Minimal drawing for the debug sheets (contact sheet, OCR overlays): axis-aligned
//! lines and rectangles, and text rendered with DejaVu Sans Mono (from `typst-assets`).

use crate as cv;
use crate::image::Bgr;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use std::sync::LazyLock;

static FONT: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    let data = typst_assets::fonts()
        .find(|data| {
            ttf_parser::Face::parse(data, 0).is_ok_and(|face| {
                let names: Vec<String> = face
                    .names()
                    .into_iter()
                    .filter_map(|n| n.to_string())
                    .collect();
                names.iter().any(|n| n == "DejaVu Sans Mono")
                    && !names
                        .iter()
                        .any(|n| n.contains("Bold") || n.contains("Oblique"))
            })
        })
        .or_else(|| typst_assets::fonts().last())
        .expect("embedded fonts");
    FontRef::try_from_slice(data).expect("valid font")
});

/// Fill the rectangle `[x0, x1] x [y0, y1]` (inclusive, clipped).
pub fn fill_rect(img: &mut Bgr, x0: i64, y0: i64, x1: i64, y1: i64, color: [u8; 3]) {
    let (x0, x1) = (x0.max(0), x1.min(img.w as i64 - 1));
    let (y0, y1) = (y0.max(0), y1.min(img.h as i64 - 1));
    for y in y0..=y1 {
        for x in x0..=x1 {
            let i = (y as usize * img.w + x as usize) * 3;
            img.data[i..i + 3].copy_from_slice(&color);
        }
    }
}

/// Horizontal line at `y` (thickness `t`, centred).
pub fn hline(img: &mut Bgr, y: i64, x0: i64, x1: i64, t: i64, color: [u8; 3]) {
    fill_rect(img, x0, y - (t - 1) / 2, x1, y + t / 2, color);
}

/// Vertical line at `x` (thickness `t`, centred).
pub fn vline(img: &mut Bgr, x: i64, y0: i64, y1: i64, t: i64, color: [u8; 3]) {
    fill_rect(img, x - (t - 1) / 2, y0, x + t / 2, y1, color);
}

/// 1px rectangle outline.
pub fn rect(img: &mut Bgr, x0: i64, y0: i64, x1: i64, y1: i64, color: [u8; 3]) {
    hline(img, y0, x0, x1, 1, color);
    hline(img, y1, x0, x1, 1, color);
    vline(img, x0, y0, y1, 1, color);
    vline(img, x1, y0, y1, 1, color);
}

/// (width, height) of `text` at pixel size `px`.
pub fn text_size(text: &str, px: f32) -> (i64, i64) {
    let font = FONT.as_scaled(PxScale::from(px));
    let w: f32 = text.chars().map(|c| font.h_advance(font.glyph_id(c))).sum();
    (w.ceil() as i64, font.ascent().ceil() as i64)
}

/// Draw `text` with its baseline starting at (x, y), like `cv2.putText`.
pub fn text(img: &mut Bgr, text: &str, x: i64, y: i64, px: f32, color: [u8; 3]) {
    let font = FONT.as_scaled(PxScale::from(px));
    let mut pen = x as f32;
    for c in text.chars() {
        let id = font.glyph_id(c);
        let glyph = id.with_scale_and_position(px, ab_glyph::point(pen, y as f32));
        pen += font.h_advance(id);
        let Some(outline) = FONT.outline_glyph(glyph) else {
            continue;
        };
        let b = outline.px_bounds();
        outline.draw(|gx, gy, cov| {
            let (px_, py_) = (b.min.x as i64 + gx as i64, b.min.y as i64 + gy as i64);
            if px_ < 0 || py_ < 0 || px_ >= img.w as i64 || py_ >= img.h as i64 {
                return;
            }
            let i = (py_ as usize * img.w + px_ as usize) * 3;
            for (c, &col) in color.iter().enumerate() {
                let old = img.data[i + c] as f32;
                img.data[i + c] = (old + (col as f32 - old) * cov.min(1.0)).round() as u8;
            }
        });
    }
}

/// Resize to a given width, keeping the aspect ratio.
pub fn resize_to_width(img: &Bgr, width: usize) -> Bgr {
    let h = ((img.h * width) as f64 / img.w as f64) as usize;
    if width <= img.w && h <= img.h {
        cv::resize_area_u8(img, width, h.max(1))
    } else {
        let f = width as f64 / img.w as f64;
        cv::resize_cubic_u8_to(img, width, h.max(1), f, h as f64 / img.h as f64)
    }
}
