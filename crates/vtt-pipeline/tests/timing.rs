//! Timing accuracy on real songs (`tests/data/timing/<video id>/`): the files a song
//! keeps (`pages.json` without the images, `onsets.json`, `tab.txt`, and the
//! `timings.json` written before the audio led the timing, as `old_timings.json`), and
//! `truth.json`: bar start and note times known from the audio (how, in its `source`).
//!
//! Each song is re-timed as an existing song would be ([`pipeline::retime`]), and the
//! errors before (old timings) and after are printed (`--nocapture`) and bounded.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use vtt_pipeline as pipeline;
use vtt_timing::{Timings, VERSION};

#[derive(Deserialize)]
struct Truth {
    bars: BTreeMap<i64, f64>,
    notes: BTreeMap<i64, Vec<Option<f64>>>,
}

/// Errors of some timings against the truth.
struct Errors {
    /// Bars with a known start: mean |error| of their (first) playing, share within
    /// 0.1 s.
    bars: f64,
    bars_ok: f64,
    /// Same for the known notes.
    notes: f64,
    notes_ok: f64,
}

impl Errors {
    fn show(&self) -> String {
        format!(
            "bar starts {:.3}s off on average ({:.0}% within 0.1s), notes {:.3}s ({:.0}%)",
            self.bars,
            100.0 * self.bars_ok,
            self.notes,
            100.0 * self.notes_ok
        )
    }
}

fn errors(t: &Timings, truth: &Truth) -> Errors {
    let first = |bar: i64| t.bars.iter().find(|b| b.bar == bar);
    let bar_err: Vec<f64> = truth
        .bars
        .iter()
        .map(|(n, s)| first(*n).map_or(10.0, |b| (b.start - s).abs().min(10.0)))
        .collect();
    let note_err: Vec<f64> = truth
        .notes
        .iter()
        .flat_map(|(n, notes)| {
            let got = first(*n).map(|b| b.notes.clone()).unwrap_or_default();
            notes
                .iter()
                .enumerate()
                .filter_map(|(i, e)| e.map(|e| (i, e)))
                .map(|(i, e)| got.get(i).map_or(10.0, |g| (g - e).abs().min(10.0)))
                .collect::<Vec<_>>()
        })
        .collect();
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let ok = |v: &[f64]| v.iter().filter(|&&e| e <= 0.1).count() as f64 / v.len().max(1) as f64;
    Errors {
        bars: mean(&bar_err),
        bars_ok: ok(&bar_err),
        notes: mean(&note_err),
        notes_ok: ok(&note_err),
    }
}

fn data(id: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/timing")
        .join(id)
}

/// The song's files in a scratch song directory, re-timed.
fn retime(id: &str) -> (Timings, Timings) {
    let src = data(id);
    let work = std::env::temp_dir().join(format!("vtt-timing-{id}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    for f in ["pages.json", "onsets.json", "tab.txt", "confidence.json"] {
        std::fs::copy(src.join(f), work.join(f)).unwrap();
    }
    std::fs::copy(src.join("old_timings.json"), work.join("timings.json")).unwrap();
    let old: Timings =
        serde_json::from_str(&std::fs::read_to_string(work.join("timings.json")).unwrap()).unwrap();
    let r = pipeline::retime_if_stale(&work).unwrap().expect("re-timed");
    println!("{id}: {r:?}");
    let new: Timings =
        serde_json::from_str(&std::fs::read_to_string(work.join("timings.json")).unwrap()).unwrap();
    assert_eq!(new.version, VERSION);
    if let Ok(dir) = std::env::var("VTT_TIMING_DUMP") {
        // to look at the result: VTT_TIMING_DUMP=<dir> cargo test --test timing
        std::fs::write(
            Path::new(&dir).join(format!("{id}.json")),
            serde_json::to_string_pretty(&new).unwrap(),
        )
        .unwrap();
    }
    // up to date now: not re-timed again
    assert!(pipeline::retime_if_stale(&work).unwrap().is_none());
    // and re-timing again gives the same (the image's timings were kept)
    pipeline::retime(&work).unwrap();
    let again: Timings =
        serde_json::from_str(&std::fs::read_to_string(work.join("timings.json")).unwrap()).unwrap();
    assert_eq!(again, new);
    std::fs::remove_dir_all(&work).unwrap();
    (old, new)
}

fn check(id: &str, max_bar: f64, max_note: f64) {
    let truth: Truth =
        serde_json::from_str(&std::fs::read_to_string(data(id).join("truth.json")).unwrap())
            .unwrap();
    let (old, new) = retime(id);
    let (before, after) = (errors(&old, &truth), errors(&new, &truth));
    println!("{id} before: {}", before.show());
    println!("{id} after:  {}", after.show());
    assert!(after.bars <= max_bar, "{id}: {}", after.show());
    assert!(after.notes <= max_note, "{id}: {}", after.show());
    assert!(after.bars < before.bars / 2.0, "{id}: {}", after.show());
}

/// Flower In A Hurricane (Kenneth Acoustic): the tab slides between pages, no playhead
/// is found, the image's times are off by up to two seconds.
#[test]
fn sliding_tab() {
    check("z6hea9QIsI4", 0.05, 0.05);
}

/// A yunus guitarist video: pages switch, a playhead is found.
#[test]
fn switching_pages() {
    check("K_PrJNNpZLY", 0.05, 0.05);
}

/// Another yunus guitarist video (no hand-annotated truth): re-timing keeps every bar
/// once, in order, without overlaps.
#[test]
fn switching_pages_no_truth() {
    let (_, new) = retime("3V9fc7R6Ws0");
    let bars: Vec<i64> = new.bars.iter().map(|b| b.bar).collect();
    assert!(bars.windows(2).all(|w| w[0] < w[1]), "{bars:?}");
    assert!(new.bars.windows(2).all(|w| w[0].end <= w[1].start + 1e-9));
}
