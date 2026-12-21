//! Time the stages on every test case.
//!
//!     cargo run --release -p vtt-pipeline --example time_cases

use std::path::{Path, PathBuf};
use std::time::Instant;
use vtt_bars as bars;
use vtt_cv::image;
use vtt_ocr as ocr;
use vtt_pages as pages;
use vtt_typst as typst;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cases");
    let mut cases: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("case.json").exists())
        .collect();
    cases.sort();
    let engine = ocr::default_engine().unwrap();
    let tmp = std::env::temp_dir().join(format!("vtt-time-{}", std::process::id()));
    for case in cases {
        let name = case.file_name().unwrap().to_string_lossy().into_owned();
        let data: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(case.join("case.json")).unwrap())
                .unwrap();
        let dir = tmp.join(&name);
        std::fs::create_dir_all(&dir).unwrap();
        let t0 = Instant::now();
        pages::extract_pages(
            &case.join("video.mp4"),
            &dir,
            &Default::default(),
            engine.as_ref(),
            &mut |_| {},
            &mut |_| {},
        )
        .unwrap();
        let t1 = Instant::now();
        let mut strips: Vec<PathBuf> = std::fs::read_dir(case.join("strips"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        strips.sort();
        let images: Vec<_> = strips.iter().map(|p| image::load_bgr(p).unwrap()).collect();
        let mut tabs = bars::read_strips(&images, engine.as_ref()).unwrap();
        let (merged, _) = bars::merge_bars(&mut tabs);
        let labels: Vec<String> = data["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p[2].as_str().unwrap().to_string())
            .collect();
        let text = bars::format_tab(&merged, &tabs, &labels).to_string();
        let t2 = Instant::now();
        let (title, music, arranged) = typst::song_meta(
            data["title"].as_str().unwrap(),
            data["uploader"].as_str().unwrap(),
        );
        let typ = dir.join("song.typ");
        std::fs::write(&typ, typst::to_typst(&text, &title, &music, &arranged)).unwrap();
        typst::compile_pdf(&typ).unwrap();
        let t3 = Instant::now();
        let s = |a: Instant, b: Instant| (b - a).as_secs_f64();
        println!(
            "{name:<12} pages {:6.2}s  ocr {:6.2}s  typst {:5.2}s  total {:6.2}s",
            s(t0, t1),
            s(t1, t2),
            s(t2, t3),
            s(t0, t3)
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
