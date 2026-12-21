//! Debug helper: the OCR intermediates of a case's strips as JSON (the format of the
//! `crates/vtt-strip/tests/data/strips/` fixtures), to diff before/after a change.
//!
//!     cargo run --release -p vtt-bars --example dump_strips -- tests/cases/<id> > rs.json

use serde_json::json;
use std::path::PathBuf;
use vtt_bars as bars;
use vtt_cv::image;
use vtt_glyphs::GlyphKind;
use vtt_ocr as ocr;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("case directory"));
    let mut strips: Vec<PathBuf> = std::fs::read_dir(dir.join("strips"))
        .expect("strips/")
        .map(|e| e.unwrap().path())
        .collect();
    strips.sort();
    let images: Vec<_> = strips.iter().map(|p| image::load_bgr(p).unwrap()).collect();
    let engine = ocr::default_engine().unwrap();
    let tabs = bars::read_strips(&images, engine.as_ref()).unwrap();
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    let out: Vec<_> = tabs
        .iter()
        .map(|t| {
            json!({
                "size": [t.image.w, t.image.h],
                "lines": t.lines.iter().map(|&y| r3(y)).collect::<Vec<_>>(),
                "spacing": r3(t.spacing),
                "barlines": t.barlines,
                "bars": t.bars.iter().map(|b| json!([b.number, b.x0, b.x1, b.repeat_start, b.repeat_end,
                    b.chords.iter().map(|c| c.1.clone()).collect::<Vec<_>>()])).collect::<Vec<_>>(),
                "glyphs": t.glyphs.iter().map(|g| json!([[g.bbox.x, g.bbox.y, g.bbox.w, g.bbox.h], g.string,
                    if g.kind == GlyphKind::Paren { "paren" } else { "digit" }, g.label])).collect::<Vec<_>>(),
            })
        })
        .collect();
    println!("{}", serde_json::to_string(&out).unwrap());
}
