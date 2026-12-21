//! Debug helper: every glyph candidate of one page of a case, with its label, box, size
//! relative to the median digit height, and its best template similarity.
//!
//!     cargo run --release -p vtt-bars --example explain_page -- tests/cases/<id> <page>

use std::path::PathBuf;
use vtt_bars as bars;
use vtt_cv::image;
use vtt_glyphs::{self as glyphs, GlyphKind};
use vtt_ocr as ocr;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("case directory"));
    let page: usize = std::env::args().nth(2).expect("page").parse().unwrap();
    let mut strips: Vec<PathBuf> = std::fs::read_dir(dir.join("strips"))
        .expect("strips/")
        .map(|e| e.unwrap().path())
        .collect();
    strips.sort();
    let images: Vec<_> = strips.iter().map(|p| image::load_bgr(p).unwrap()).collect();
    let engine = ocr::default_engine().unwrap();
    let tabs = bars::read_strips(&images, engine.as_ref()).unwrap();
    // the templates, as classify_glyphs makes them
    let all: Vec<&glyphs::Glyph> = tabs
        .iter()
        .flat_map(|t| t.glyphs.iter())
        .filter(|g| g.kind == GlyphKind::Digit)
        .collect();
    let reads: Vec<(String, String)> = all
        .iter()
        .map(|g| glyphs::seed_reads(g, engine.as_ref()))
        .collect();
    let seeds = glyphs::seeds(&reads);
    let best = |g: &glyphs::Glyph| -> (f32, String) {
        seeds
            .iter()
            .map(|&k| {
                let dot: f32 = g.feat.iter().zip(&all[k].feat).map(|(a, b)| a * b).sum();
                (dot, reads[k].0.clone())
            })
            .filter(|(_, _)| true)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((0.0, String::new()))
    };
    let t = &tabs[page];
    let mut hs: Vec<i32> = t
        .glyphs
        .iter()
        .filter(|g| g.kind == GlyphKind::Digit)
        .map(|g| g.bbox.h)
        .collect();
    hs.sort();
    let med = hs.get(hs.len() / 2).copied().unwrap_or(1) as f64;
    println!(
        "page {page}: spacing {:.1}, staff x {:?}, barlines {:?}, median digit h {med}",
        t.spacing, t.staff_x, t.barlines
    );
    for g in &t.glyphs {
        let b = g.bbox;
        println!(
            "  x {:4} y {:3} w {:2} h {:2} ({:.2})  string {}  {:?} {:?}  best {:?}",
            b.x,
            b.y,
            b.w,
            b.h,
            b.h as f64 / med,
            g.string,
            g.kind,
            g.label,
            best(g)
        );
    }
    drop(engine);
}
