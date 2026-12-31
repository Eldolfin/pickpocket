//! Learning from a manual correction on the strips of a test case: the glyphs of a
//! corrected note must be read like the correction on the next run, and so must the
//! glyphs that look the same elsewhere, and nothing else. The case's digits are read
//! right, so the test goes the other way: a "correction" of one zero to 6 must turn the
//! zeros that look like it into 6s.

use std::path::Path;
use vtt_bars as bars;
use vtt_cv::image;
use vtt_learn::{self as learn, Sample};
use vtt_ocr as ocr;

// (no 6th fret anywhere in it)
const CASE: &str = "notation";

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
fn a_correction_applies_to_look_alikes_elsewhere() {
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
    let (read_as, fixed) = (" 0/3", " 6/3");
    assert!(
        text.matches(read_as).count() >= 3 && !text.contains("6/"),
        "expected zeros, and no 6:\n{text}"
    );
    // the glyphs behind the notes line up with the tab text
    let n_notes: usize = vtt_model::tabtext::parse(&text)
        .unwrap()
        .blocks
        .iter()
        .flat_map(|b| &b.bars)
        .flat_map(|b| &b.events)
        .map(|e| e.notes.len())
        .sum();
    assert_eq!(digits.notes.len(), n_notes);

    // "fix" the first one by hand, learn it (through the files a run and an edit use)
    let edited = text.replacen(read_as, fixed, 1);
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
    assert_eq!(samples[0].label, "6");

    let (again, _) = read(&images, &samples);
    // the corrected note now reads like the correction, and so do others that look the
    // same
    let i = text.lines().position(|l| l.contains(read_as)).unwrap();
    let line = again.lines().nth(i).unwrap();
    assert!(line.contains(fixed), "{line}");
    let after = again.matches(fixed).count();
    assert!(
        after > 1,
        "{after} notes read as corrected after learning:\n{again}"
    );
    // nothing else changes: only zeros became 6s
    assert_eq!(again.replace(" 6/", " 0/").replace("(6/", "(0/"), text);
}
