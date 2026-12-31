//! Strip geometry (staff lines, barlines, repeats, glyph candidates) of every page of
//! the test cases, against snapshots: `tests/data/strips/<case>.json`, made with
//! `vtt-bars`' `examples/dump_strips.rs`. OCR-independent (a dummy engine is used).

use serde_json::Value;
use std::path::{Path, PathBuf};
use vtt_cv::image;
use vtt_cv::image::Gray;
use vtt_glyphs::GlyphKind;
use vtt_ocr::{Ocr, Psm};
use vtt_strip as strip;

struct NoOcr;

impl Ocr for NoOcr {
    fn read(&self, _: &Gray, _: Psm, _: &str) -> String {
        String::new()
    }
}

#[test]
fn geometry_matches_fixtures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut fixtures: Vec<PathBuf> = std::fs::read_dir(root.join("tests/data/strips"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    fixtures.sort();
    assert!(!fixtures.is_empty());
    for fx in fixtures {
        let id = fx.file_stem().unwrap().to_string_lossy().into_owned();
        let want: Vec<Value> =
            serde_json::from_str(&std::fs::read_to_string(&fx).unwrap()).unwrap();
        for (page, w) in want.iter().enumerate() {
            let path = root.join(format!("../../tests/cases/{id}/strips/page_{page:03}.webp"));
            let t = strip::analyse_strip(&image::load_bgr(&path).unwrap(), &NoOcr).unwrap();
            let at = format!("{id} page {page}");
            assert_eq!(
                serde_json::json!([t.image.w, t.image.h]),
                w["size"],
                "{at}: size"
            );
            let lines: Vec<f64> = t
                .lines
                .iter()
                .map(|y| (y * 1000.0).round() / 1000.0)
                .collect();
            assert_eq!(serde_json::json!(lines), w["lines"], "{at}: lines");
            assert_eq!(
                serde_json::json!(t.barlines),
                w["barlines"],
                "{at}: barlines"
            );
            // bars before clef/empty-compartment removal: compare extents and repeats
            let bars: Vec<Value> = t
                .bars
                .iter()
                .map(|b| serde_json::json!([b.x0, b.x1, b.repeat_start, b.repeat_end]))
                .collect();
            for b in w["bars"].as_array().unwrap() {
                let b = serde_json::json!([b[1], b[2], b[3], b[4]]);
                assert!(bars.contains(&b), "{at}: bar {b} not in {bars:?}");
            }
            let glyphs: Vec<Value> = t
                .glyphs
                .iter()
                .map(|g| {
                    // (the reference has no marks: they were digit candidates)
                    let kind = if g.kind == GlyphKind::Paren {
                        "paren"
                    } else {
                        "digit"
                    };
                    serde_json::json!([[g.bbox.x, g.bbox.y, g.bbox.w, g.bbox.h], g.string, kind])
                })
                .collect();
            let want_glyphs: Vec<Value> = w["glyphs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|g| serde_json::json!([g[0], g[1], g[2]]))
                .collect();
            assert_eq!(glyphs, want_glyphs, "{at}: glyphs");
        }
    }
}
