//! Rough timings of the hot functions (no external profiler needed).
//!
//!     cargo run --release -p vtt-pipeline --example bench -- <video> <strip.webp>

use std::path::Path;
use std::time::Instant;
use vtt_cv as cv;
use vtt_cv::geometry;
use vtt_cv::image;
use vtt_cv::image::Gray;
use vtt_cv::ink;
use vtt_ocr::{Ocr, Psm};
use vtt_pages as pages;
use vtt_pages::video;
use vtt_strip as strip;

struct NoOcr;
impl Ocr for NoOcr {
    fn read(&self, _: &Gray, _: Psm, _: &str) -> String {
        String::new()
    }
}

fn time<T>(name: &str, n: usize, mut f: impl FnMut() -> T) -> T {
    let t = Instant::now();
    let mut out = None;
    for _ in 0..n {
        out = Some(f());
    }
    println!(
        "{name:<28} {:8.2} ms",
        t.elapsed().as_secs_f64() * 1000.0 / n as f64
    );
    out.unwrap()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let path = Path::new(&a[1]);
    let info = time("probe", 1, || video::probe(path).unwrap());
    time("detect_region", 1, || {
        pages::detect_region(path, &info, 30).unwrap()
    });
    let rows = (info.height * 2 / 3, info.height);
    time("decode every 8th (no work)", 1, || {
        video::decode(path, &info, &video::Select::Every(8), rows, |_, _| true).unwrap()
    });
    let frame = video::frame_at(path, &info, info.frames / 2, rows).unwrap();
    println!("frame {}x{}", frame.w, frame.h);
    time("gray", 20, || cv::gray(&frame));
    time("hsv", 20, || cv::hsv(&frame));
    time("playhead_mask", 20, || ink::playhead_mask(&frame));
    time("pages::ink", 20, || pages::ink(&frame));
    time("strip_top(gray)", 20, || {
        pages::strip_top(&cv::gray(&frame), 10)
    });
    time("lz4 pack", 20, || {
        lz4_flex::compress_prepend_size(&frame.data)
    });
    let s = image::load_bgr(Path::new(&a[2])).unwrap();
    let ink_mask = time("ink_mask", 10, || ink::ink_mask(&s, 190));
    time("open h 43", 10, || cv::open(&ink_mask, 43, 1));
    time("open v 43", 10, || cv::open(&ink_mask, 1, 43));
    time("components", 10, || cv::components(&ink_mask, true));
    time("erase_lines", 10, || {
        geometry::erase_lines(&ink_mask, 21.5, Some((100.0, 200.0)))
    });
    time("analyse_strip (no OCR)", 5, || {
        strip::analyse_strip(&s, &NoOcr).unwrap()
    });
}
