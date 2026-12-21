//! Strip geometry (staff lines, barlines, repeats, glyph candidates) against frozen
//! fixtures, on every page of the cases that have one: `tests/data/strips/<id>.json`,
//! dumped from the former Python implementation (the OpenCV reference; same format as
//! `examples/dump_strips.rs`), minus the glyph candidates dropped since on purpose (stems
//! joining chord digits, pieces of time signatures). OCR-independent (a dummy engine is
//! used).

use serde_json::Value;
use std::path::{Path, PathBuf};
use vtt_core::glyphs::GlyphKind;
use vtt_core::image::Gray;
use vtt_core::ocr::{Ocr, Psm};
use vtt_core::{image, strip};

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
            let want_bars: Vec<Value> = w["bars"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| serde_json::json!([b[1], b[2], b[3], b[4]]))
                .collect();
            // Python's dump is after build_bars (narrow empty bars dropped): subsequence
            assert!(
                want_bars.iter().all(|b| bars.contains(b)),
                "{at}: bars {bars:?} vs {want_bars:?}"
            );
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
            // Since the Python reference, the OCR cuts slide slashes and arc ends off the
            // digits they touch (so it finds digits the reference lost) and drops small
            // fragments (arrow heads, bits of slide lines: well under a digit's height, or
            // slivers a few pixels wide). So each reference glyph must be found, as is or
            // cut (a glyph inside it on the same string), unless it's such a fragment. The
            // tab read from the glyphs is checked in cases.rs.
            let rect =
                |g: &Value| -> [i64; 4] { std::array::from_fn(|i| g[0][i].as_i64().unwrap()) };
            let inside = |a: &Value, b: &Value| {
                let ([ax, ay, aw, ah], [bx, by, bw, bh]) = (rect(a), rect(b));
                a[1] == b[1] && ax >= bx && ay >= by && ax + aw <= bx + bw && ay + ah <= by + bh
            };
            let small = |g: &Value| rect(g)[3] < 15 || rect(g)[2] <= 6;
            for w in &want_glyphs {
                assert!(
                    small(w) || glyphs.iter().any(|g| inside(g, w)),
                    "{at}: lost glyph {w:?}"
                );
            }
        }
    }
}
