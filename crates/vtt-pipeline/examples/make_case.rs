//! Turn a video processed by the tool (`work/<id>/`) into a test case (`tests/cases/<id>/`).
//!
//!     cargo run --release -p vtt-cli -- <url>                       # creates work/<id>/
//!     cargo run --release -p vtt-pipeline --example make_case -- <id>   # creates tests/cases/<id>/
//!
//! The expected outputs are a snapshot of what the tool produces now: review them
//! (contact_sheet.jpg, ocr_sheet.jpg, the PDF) and fix tab.txt by hand where it's wrong.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use vtt_bars as bars;
use vtt_cv::image;
use vtt_ocr as ocr;
use vtt_pages as pages;
use vtt_pages::video;
use vtt_typst as typst;

fn main() {
    let id = std::env::args()
        .nth(1)
        .expect("usage: make_case <video id>");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (work, case) = (
        root.join("work").join(&id),
        root.join("tests/cases").join(&id),
    );
    std::fs::create_dir_all(&case).unwrap();
    let info: Value = serde_json::from_str(
        &std::fs::read_to_string(work.join("info.json"))
            .expect("work/<id>/info.json: run the tool first"),
    )
    .unwrap();
    let (title, uploader) = (
        info["title"].as_str().unwrap_or_default(),
        info["uploader"].as_str().unwrap_or_default(),
    );
    let src = work.join(info["file"].as_str().unwrap_or("video.mp4"));
    let engine = ocr::default_engine().unwrap();

    // small offline clip: just the tab strip + the label area above it, 4 fps, no audio
    let vinfo = video::probe(&src).unwrap();
    let (w, h) = (vinfo.width, vinfo.height);
    let region = pages::detect_region(&src, &vinfo, 30).unwrap();
    let top = (region.top as i64 - (w * 9 / 192) as i64 - 8).max(0) as usize / 2 * 2;
    let clip = case.join("video.mp4");
    let status = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-y", "-i"])
        .arg(&src)
        .args(["-an", "-r", "4", "-vf"])
        .arg(format!("crop={w}:{}:0:{top}", h - top))
        // keyframe every 2 s: fast seeking
        .args([
            "-c:v", "libx264", "-crf", "30", "-g", "8", "-preset", "slow",
        ])
        .arg(&clip)
        .status()
        .expect("ffmpeg");
    assert!(status.success(), "ffmpeg failed");

    // expected pages/labels: what the tool reads from the clip itself (the test's input)
    let tmp = std::env::temp_dir().join(format!("vtt-make-case-{id}"));
    let found = pages::extract_pages(
        &clip,
        &tmp,
        &pages::Options::default(),
        engine.as_ref(),
        &mut |_| {},
        &mut |_| {},
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
    let work_pages: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(work.join("pages.json")).unwrap()).unwrap();
    // the full video and the clip can segment pages differently (the strips come from
    // the full video): then case.json also lists each strip's label
    let strip_labels: Option<Vec<String>> = (work_pages.len() != found.len()).then(|| {
        eprintln!(
            "note: the clip gives {} pages, the full video {}: writing strip_labels",
            found.len(),
            work_pages.len()
        );
        work_pages
            .iter()
            .map(|p| p["label"].as_str().unwrap_or_default().to_string())
            .collect()
    });

    // lossless strips of the full video's pages
    let strips_dir = case.join("strips");
    let _ = std::fs::remove_dir_all(&strips_dir);
    std::fs::create_dir_all(&strips_dir).unwrap();
    let mut strips: Vec<PathBuf> = vec![];
    for p in &work_pages {
        let img = ::image::open(p["strip"].as_str().unwrap())
            .unwrap()
            .to_rgb8();
        let out = strips_dir.join(format!("page_{:03}.webp", p["index"].as_u64().unwrap()));
        let file = std::io::BufWriter::new(std::fs::File::create(&out).unwrap());
        img.write_with_encoder(::image::codecs::webp::WebPEncoder::new_lossless(file))
            .unwrap();
        strips.push(out);
    }

    // case.json (keeping a hand-written `known_chord_errors`), one line per page
    let old: Option<Value> = std::fs::read_to_string(case.join("case.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let js = |s: &str| serde_json::to_string(s).unwrap();
    let mut text = format!(
        "{{\n  \"url\": {},\n  \"title\": {},\n  \"uploader\": {},\n",
        js(&format!("https://www.youtube.com/watch?v={id}")),
        js(title),
        js(uploader)
    );
    if let Some(k) = old.as_ref().and_then(|v| v["known_chord_errors"].as_str()) {
        text += &format!("  \"known_chord_errors\": {},\n", js(k));
    }
    let rows: Vec<String> = found
        .iter()
        .map(|p| format!("    [{:?}, {:?}, {}]", p.start, p.end, js(&p.label)))
        .collect();
    text += "  \"time_tolerance\": 1.0,\n";
    if let Some(labels) = &strip_labels {
        let l: Vec<String> = labels.iter().map(|l| js(l)).collect();
        text += &format!("  \"strip_labels\": [{}],\n", l.join(", "));
    }
    text += &format!("  \"pages\": [\n{}\n  ]\n}}\n", rows.join(",\n"));
    std::fs::write(case.join("case.json"), text).unwrap();

    // expected tab text and Typst source, read from the saved strips (the test's input)
    let images: Vec<_> = strips.iter().map(|p| image::load_bgr(p).unwrap()).collect();
    let mut tabs = bars::read_strips(&images, engine.as_ref()).unwrap();
    let (merged, _) = bars::merge_bars(&mut tabs);
    let labels: Vec<String> = strip_labels
        .clone()
        .unwrap_or_else(|| found.iter().map(|p| p.label.clone()).collect());
    let tab = bars::format_tab(&merged, &tabs, &labels).to_string();
    std::fs::write(case.join("tab.txt"), &tab).unwrap();
    let (t, music, arranged) = typst::song_meta(title, uploader);
    std::fs::write(
        case.join("song.typ"),
        typst::to_typst(&tab, &t, &music, &arranged),
    )
    .unwrap();
    drop(engine);

    let size: u64 = walk(&case)
        .iter()
        .map(|f| f.metadata().map_or(0, |m| m.len()))
        .sum();
    println!(
        "{}: {} pages, {:.1} MB",
        case.display(),
        found.len(),
        size as f64 / 1e6
    );
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}
