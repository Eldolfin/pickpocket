//! Learning from a manual correction on real strips: in the Kenneth Acoustic case,
//! zeros written under another digit on string 4 are read as 6 (`(6/4 0/3)`).
//! Correcting one of them by hand must fix the others on the next run.

use std::path::Path;
use vtt_core::learn::{self, Sample};
use vtt_core::{bars, image, ocr};

const CASE: &str = "z6hea9QIsI4";

fn read(images: &[image::Bgr], learned: &[Sample]) -> (String, learn::NoteDigits) {
    let engine = ocr::default_engine().expect("OCR engine");
    let mut tabs = bars::read_strips_learned(images, engine.as_ref(), learned).unwrap();
    let (merged, _) = bars::merge_bars(&mut tabs);
    let labels = vec![String::new(); tabs.len()];
    let tab = bars::format_tab(&merged, &tabs, &labels);
    let digits = learn::note_digits(&merged, &tab, 1);
    (tab.to_string(), digits)
}

#[test]
fn a_correction_fixes_the_same_misread_elsewhere() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/cases")
        .join(CASE)
        .join("strips");
    let mut strips: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "webp"))
        .collect();
    strips.sort();
    // (all of them: the seeds, hence the misreads, depend on the whole video)
    let images: Vec<image::Bgr> = strips.iter().map(|p| image::load_bgr(p).unwrap()).collect();
    let (text, digits) = read(&images, &[]);
    let misread = "(6/4 0/3)";
    let before = text.matches(misread).count();
    assert!(before >= 3, "expected the known misread:\n{text}");
    // the glyphs behind the notes line up with the tab text
    let n_notes: usize = vtt_core::tabtext::parse(&text)
        .unwrap()
        .blocks
        .iter()
        .flat_map(|b| &b.bars)
        .flat_map(|b| &b.events)
        .map(|e| e.notes.len())
        .sum();
    assert_eq!(digits.notes.len(), n_notes);

    // fix the first one by hand, learn it (through the files a run and an edit use)
    let edited = text.replacen(misread, "(0/4 0/3)", 1);
    let work = std::env::temp_dir().join(format!("vtt-learn-case-{}", std::process::id()));
    let song = work.join(CASE);
    std::fs::create_dir_all(&song).unwrap();
    learn::save_digits(&song, &digits).unwrap();
    let learned = learn::learn(&work, &song, &edited);
    let samples = learn::load(&work);
    let _ = std::fs::remove_dir_all(&work);
    let learned = learned.unwrap();
    assert_eq!((learned.added, learned.removed), (1, 0));
    assert_eq!(samples.len(), 1);
    assert_eq!(samples[0].label, "0");

    let (again, _) = read(&images, &samples);
    // the corrected note now reads right, and so do others that look the same
    let i = text.lines().position(|l| l.contains(misread)).unwrap();
    let in_line = |t: &str| t.lines().nth(i).unwrap().matches(misread).count();
    assert!(
        in_line(&again) < in_line(&text),
        "{}",
        again.lines().nth(i).unwrap()
    );
    let after = again.matches(misread).count();
    assert!(
        after < before,
        "{before} -> {after} misreads after learning:\n{again}"
    );
    // nothing else changes: only these 6s became 0s
    assert_eq!(again.replace("6/4", "0/4"), text.replace("6/4", "0/4"));
}
