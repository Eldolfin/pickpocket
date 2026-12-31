//! Debug helper: every digit glyph's OCR reads and feature, as JSON.
//!
//!     cargo run --release -p vtt-strip --example dump_glyphs -- tests/cases/<id> > rs_glyphs.json

use serde_json::json;
use std::path::PathBuf;
use vtt_cv::image;
use vtt_glyphs::{self as glyphs, GlyphKind};
use vtt_ocr as ocr;
use vtt_strip as strip;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("case directory"));
    let mut strips: Vec<PathBuf> = std::fs::read_dir(dir.join("strips"))
        .expect("strips/")
        .map(|e| e.unwrap().path())
        .collect();
    strips.sort();
    let engine = ocr::default_engine().unwrap();
    let mut out = vec![];
    for (i, p) in strips.iter().enumerate() {
        let t = strip::analyse_strip(&image::load_bgr(p).unwrap(), engine.as_ref()).unwrap();
        for g in t.glyphs.iter().filter(|g| g.kind == GlyphKind::Digit) {
            let (a, b) = glyphs::seed_reads(g, engine.as_ref());
            let feat: Vec<f64> = g
                .feat
                .iter()
                .map(|&v| (v as f64 * 1e5).round() / 1e5)
                .collect();
            out.push(json!([
                i,
                [g.bbox.x, g.bbox.y, g.bbox.w, g.bbox.h],
                a,
                b,
                feat
            ]));
        }
    }
    println!("{}", serde_json::to_string(&out).unwrap());
}
