//! Debug helper: run page detection on a video and print the pages (RUST_LOG=info for timings).
//!
//!     cargo run --release -p vtt-pages --example pages_only -- <video> [out_dir]

use std::path::PathBuf;
use vtt_ocr as ocr;
use vtt_pages as pages;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let a: Vec<String> = std::env::args().collect();
    let out = PathBuf::from(a.get(2).cloned().unwrap_or_else(|| "/tmp/vtt-pages".into()));
    std::fs::create_dir_all(&out).unwrap();
    let engine = ocr::default_engine().unwrap();
    let t = std::time::Instant::now();
    let pages = pages::extract_pages(
        a[1].as_ref(),
        &out,
        &Default::default(),
        engine.as_ref(),
        &mut |_| {},
        &mut |_| {},
    )
    .unwrap();
    for p in &pages {
        println!("{:3} {:7.2} {:7.2} {}", p.index, p.start, p.end, p.label);
    }
    eprintln!("{:.2}s", t.elapsed().as_secs_f64());
}
