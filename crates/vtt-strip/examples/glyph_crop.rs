//! Debug helper: save the grayscale crop of one glyph (and its OCR input), and print the reads.
//!
//!     cargo run --release -p vtt-strip --example glyph_crop -- <strip.webp> x y out_prefix

use vtt_cv as cv;
use vtt_cv::image;
use vtt_glyphs as glyphs;
use vtt_ocr as ocr;
use vtt_ocr::Psm;
use vtt_strip as strip;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (x, y): (i32, i32) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let engine = ocr::default_engine().unwrap();
    let t =
        strip::analyse_strip(&image::load_bgr(a[1].as_ref()).unwrap(), engine.as_ref()).unwrap();
    let g = t
        .glyphs
        .iter()
        .find(|g| g.bbox.x == x && g.bbox.y == y)
        .expect("glyph");
    image::save(&g.crop, format!("{}_crop.png", a[4]).as_ref(), 95).unwrap();
    let big = cv::threshold_otsu(&cv::resize_cubic_u8(&g.crop, 3.0));
    image::save(
        &cv::pad_constant(&big, 30, 255),
        format!("{}_bin.png", a[4]).as_ref(),
        95,
    )
    .unwrap();
    for psm in [Psm::Char, Psm::Word] {
        println!(
            "{psm:?}: {:?}",
            glyphs::ocr_crop(engine.as_ref(), &g.crop, "0123456789", psm, 3.0)
        );
    }
}
