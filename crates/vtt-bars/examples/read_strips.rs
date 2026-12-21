//! Debug helper: read strip images and print the tab text.
//!
//!     cargo run --release -p vtt-bars --example read_strips -- tests/cases/<id>
//!
//! Labels come from the case's `case.json` when there is one.

use std::path::PathBuf;
use vtt_bars as bars;
use vtt_cv::image;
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
    let t = std::time::Instant::now();
    let mut tabs = bars::read_strips(&images, engine.as_ref()).unwrap();
    let (merged, conflicts) = bars::merge_bars(&mut tabs);
    let labels: Vec<String> = std::fs::read_to_string(dir.join("case.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .map(|v| {
            v["pages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p[2].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_else(|| vec![String::new(); tabs.len()]);
    print!("{}", bars::format_tab(&merged, &tabs, &labels));
    for (n, page) in conflicts {
        eprintln!("  ! bar {n} reads differently on page {page}");
    }
    eprintln!("{:.2}s", t.elapsed().as_secs_f64());
}
