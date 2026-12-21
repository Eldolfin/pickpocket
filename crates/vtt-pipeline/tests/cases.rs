//! End-to-end checks on `tests/cases/*` (language-neutral test data, see
//! `tests/cases/README.md`); every case/check pair is its own test.

use libtest_mimic::{Arguments, Failed, Trial};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use vtt_bars as bars;
use vtt_cv::image;
use vtt_model::Technique as TabTechnique;
use vtt_model::tabtext;
use vtt_ocr as ocr;
use vtt_ocr::Ocr;
use vtt_pages as pages;
use vtt_typst as typst;

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct CaseData {
    url: String,
    title: String,
    uploader: String,
    time_tolerance: f64,
    pages: Vec<(f64, f64, String)>,
    known_chord_errors: Option<String>,
    /// Section label of each strip, when the strips (from the full video) and the clip's
    /// pages don't line up one to one.
    strip_labels: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
struct Case {
    dir: PathBuf,
}

impl Case {
    fn name(&self) -> String {
        self.dir.file_name().unwrap().to_string_lossy().into_owned()
    }
    fn data(&self) -> CaseData {
        serde_json::from_str(&std::fs::read_to_string(self.dir.join("case.json")).unwrap()).unwrap()
    }
    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.dir.join(file)).unwrap()
    }
}

fn cases() -> Vec<Case> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cases");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("case.json").exists())
        .collect();
    dirs.sort();
    dirs.into_iter().map(|dir| Case { dir }).collect()
}

fn check(cond: bool, msg: impl FnOnce() -> String) -> Result<(), Failed> {
    if cond { Ok(()) } else { Err(msg().into()) }
}

/// Page detection on the small offline clip: same pages (times within tolerance, labels).
fn pages_found(case: &Case) -> Result<(), Failed> {
    let data = case.data();
    let dir = tempdir(&format!("pages-{}", case.name()));
    let got = pages::extract_pages(
        &case.dir.join("video.mp4"),
        &dir,
        &pages::Options::default(),
        engine().as_ref(),
        &mut |_| {},
        &mut |_| {},
    )?;
    let got: Vec<(f64, f64, String)> = got.into_iter().map(|p| (p.start, p.end, p.label)).collect();
    let tol = data.time_tolerance;
    check(got.len() == data.pages.len(), || {
        format!(
            "{} pages, expected {}: {got:?}",
            got.len(),
            data.pages.len()
        )
    })?;
    for (g, e) in got.iter().zip(&data.pages) {
        let ok = (g.0 - e.0).abs() <= tol && (g.1 - e.1).abs() <= tol && g.2 == e.2;
        check(ok, || format!("got {g:?}, expected {e:?}"))?;
    }
    Ok(())
}

/// `tab.txt` parses and prints back identically.
fn tabtext_round_trip(case: &Case) -> Result<(), Failed> {
    let text = case.read("tab.txt");
    let tab = tabtext::parse(&text).map_err(|e| e.to_string())?;
    let printed = tab.to_string();
    check(printed == text, || diff(&text, &printed))
}

/// `song.typ` generated from `tab.txt` is identical; it compiles to a PDF.
fn typst_source(case: &Case) -> Result<(), Failed> {
    let data = case.data();
    let (title, music, arranged) = typst::song_meta(&data.title, &data.uploader);
    let typ = typst::to_typst(&case.read("tab.txt"), &title, &music, &arranged);
    let expected = case.read("song.typ");
    check(typ == expected, || diff(&expected, &typ))?;
    let dir = tempdir(&format!("typst-{}", case.name()));
    let path = dir.join("song.typ");
    std::fs::write(&path, &typ)?;
    let pdf = typst::compile_pdf(&path)?;
    check(std::fs::read(&pdf)?.starts_with(b"%PDF"), || {
        "not a PDF".into()
    })
}

fn tempdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("vtt-tests-{}", std::process::id()))
        .join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The OCR engine, shared by all tests (dropped before exit, see `main`).
static OCR: Mutex<Option<Arc<dyn Ocr>>> = Mutex::new(None);

fn engine() -> Arc<dyn Ocr> {
    OCR.lock()
        .unwrap()
        .get_or_insert_with(|| Arc::from(ocr::default_engine().expect("OCR engine")))
        .clone()
}

/// Known differences with the expected outputs that come from the tesseract version:
/// (check, case, reason). Such checks still run but don't fail; see docs/rust-status.md.
fn known_difference(check: &str, case: &str) -> Option<String> {
    let tess = ocr::tesseract::version();
    // The expected outputs were made with tesseract 5.5.4 (the build bundled with the
    // former Python tool) and 5.5.5; other versions read a few glyphs/labels
    // differently. Checks that depend on OCR are strict only with these two.
    if tess == "5.5.4" {
        return None;
    }
    if tess != "5.5.5" && matches!(check, "ocr_notes" | "ocr_chords" | "pages") {
        return Some(format!(
            "tesseract {tess}: expected outputs were checked with 5.5.4/5.5.5 only"
        ));
    }
    let reason = match (check, case) {
        ("ocr_notes" | "ocr_chords", "TFFwfZXMnS0") => {
            "3 notes seeded differently (bars 7, 62, 101; bar 62 is actually right with it)"
        }
        ("pages", "D4JwjgR0MZk") => {
            "page 12 label read as \"Reff\" (what the video shows) instead of \"Bridge\""
        }
        _ => return None,
    };
    Some(format!(
        "tesseract {tess} (expected outputs: 5.5.4): {reason}"
    ))
}

type Shared = Arc<OnceLock<Result<String, String>>>;
static OCR_TEXT: LazyLock<Mutex<HashMap<String, Shared>>> = LazyLock::new(Default::default);

/// The tab text read from the case's strips (computed once, shared by the OCR tests).
fn ocr_text(case: &Case) -> Result<String, Failed> {
    let cell = OCR_TEXT
        .lock()
        .unwrap()
        .entry(case.name())
        .or_default()
        .clone();
    cell.get_or_init(|| {
        let mut strips: Vec<PathBuf> = std::fs::read_dir(case.dir.join("strips"))
            .map_err(|e| e.to_string())?
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "webp"))
            .collect();
        strips.sort();
        let images = strips
            .iter()
            .map(|p| image::load_bgr(p))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let mut tabs = bars::read_strips(&images, engine().as_ref()).map_err(|e| e.to_string())?;
        let (merged, _) = bars::merge_bars(&mut tabs);
        let data = case.data();
        let labels: Vec<String> = data
            .strip_labels
            .unwrap_or_else(|| data.pages.into_iter().map(|p| p.2).collect());
        let tab = bars::format_tab(&merged, &tabs, &labels);
        // the per-note confidences line up with the notes of the tab text
        let mut confidence = bars::note_confidences(&merged, &tab);
        // and each is located on a strip (for the review mode)
        let pages: Vec<usize> = (0..tabs.len()).collect();
        bars::locate_notes(&mut confidence, &tabs, &pages);
        if let Some(n) = confidence.notes.iter().find(|n| {
            n.page.is_none_or(|p| p >= tabs.len())
                || n.bbox.is_none_or(|[x, y, w, h]| {
                    !(x >= 0.0 && y >= 0.0 && w > 0.0 && h > 0.0 && x + w <= 1.0 && y + h <= 1.0)
                })
        }) {
            return Err(format!("note not located on its strip: {n:?}"));
        }
        let mut want = vec![];
        for bar in tab.blocks.iter().flat_map(|b| &b.bars) {
            for (e, ev) in bar.events.iter().enumerate() {
                for (k, n) in ev.notes.iter().enumerate() {
                    want.push((bar.number, e, k, n.fret, n.string));
                }
            }
        }
        let got: Vec<_> = confidence
            .notes
            .iter()
            .map(|n| (n.bar, n.event, n.note, n.fret, n.string))
            .collect();
        if got != want
            || confidence
                .notes
                .iter()
                .any(|n| !(0.0..=1.0).contains(&n.confidence))
        {
            return Err("confidence.json doesn't match the tab".to_string());
        }
        Ok(tab.to_string())
    })
    .clone()
    .map_err(Failed::from)
}

fn without_chords(text: &str) -> String {
    regex::Regex::new(r"@\S+ ")
        .unwrap()
        .replace_all(text, "")
        .into_owned()
}

/// Notes, bars, repeats, sections.
fn ocr_notes(case: &Case) -> Result<(), Failed> {
    let (got, want) = (
        without_chords(&ocr_text(case)?),
        without_chords(&case.read("tab.txt")),
    );
    check(got == want, || diff(&want, &got))
}

/// Everything, chord names included (an expected failure where `case.json` says so).
fn ocr_chords(case: &Case) -> Result<(), Failed> {
    let (got, want) = (ocr_text(case)?, case.read("tab.txt"));
    let ok = got == want;
    match case.data().known_chord_errors {
        Some(reason) => check(!ok, || format!("expected failure ({reason}) passed")),
        None => check(ok, || diff(&want, &got)),
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Technique {
    bar: i64,
    string: u8,
    from: u32,
    to: u32,
    kind: String,
}

/// `techniques.json` (expected slides / hammer-ons / pull-offs) is well formed and
/// refers to bars of `tab.txt`.
fn techniques(case: &Case) -> Result<(), Failed> {
    let path = case.dir.join("techniques.json");
    if !path.exists() {
        return Ok(());
    }
    let list: Vec<Technique> = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    let tab = tabtext::parse(&case.read("tab.txt")).map_err(|e| e.to_string())?;
    let bars: Vec<i64> = tab
        .blocks
        .iter()
        .flat_map(|b| &b.bars)
        .map(|b| b.number)
        .collect();
    for t in &list {
        let ok = bars.contains(&t.bar)
            && (1..=6).contains(&t.string)
            && t.from != t.to
            && match t.kind.as_str() {
                "slide" => true,
                "hammer" => t.to > t.from,
                "pull" => t.to < t.from,
                _ => false,
            };
        check(ok, || format!("invalid technique: {t:?}"))?;
    }
    Ok(())
}

/// The techniques of a tab text, in `techniques.json` form: each note with a technique
/// joined to the next note on its string in the bar.
fn tab_techniques(text: &str) -> Result<Vec<Technique>, Failed> {
    let tab = tabtext::parse(text).map_err(|e| e.to_string())?;
    let mut out = vec![];
    for bar in tab.blocks.iter().flat_map(|b| &b.bars) {
        let notes: Vec<_> = bar.events.iter().flat_map(|e| &e.notes).collect();
        for (i, n) in notes.iter().enumerate() {
            let Some(t) = n.technique else { continue };
            let Some(next) = notes[i + 1..].iter().find(|m| m.string == n.string) else {
                continue;
            };
            let kind = match t {
                TabTechnique::Slide | TabTechnique::ShiftSlide => "slide",
                TabTechnique::Hammer => "hammer",
                TabTechnique::Pull => "pull",
            };
            out.push(Technique {
                bar: bar.number,
                string: n.string,
                from: n.fret,
                to: next.fret,
                kind: kind.into(),
            });
        }
    }
    Ok(out)
}

/// Detection floors (precision, recall) of the cases with a `techniques.json`, see
/// [`ocr_techniques`]. A bit below what the OCR reaches now: one or two techniques of
/// leeway.
const TECHNIQUE_FLOORS: &[(&str, f64, f64)] = &[
    ("2SnwOmYZ84E", 0.95, 0.83),
    ("8kkMcTtLUyM", 0.95, 0.95),
    ("AA1j5TaqRYs", 0.93, 0.93),
    ("TFFwfZXMnS0", 0.95, 0.95),
    ("UVSQrHJj06Q", 0.95, 0.93),
    ("z6hea9QIsI4", 0.95, 0.95),
];

/// Techniques read by the OCR against `techniques.json`, all cases at once: prints a
/// precision/recall table and fails below the floors of [`TECHNIQUE_FLOORS`]. A
/// detection matches an expected technique of the same bar, string and kind
/// (preferably with the same frets, "exact": some frets are misread, which `ocr_notes`
/// already measures). Cases without `techniques.json` only show how many were found.
fn ocr_techniques(cases: &[Case]) -> Result<(), Failed> {
    let mut failures = vec![];
    let mut table = format!(
        "{:<12} {:>8} {:>6} {:>7} {:>6} {:>9} {:>6}\n",
        "case", "expected", "found", "matched", "exact", "precision", "recall"
    );
    for case in cases {
        let path = case.dir.join("techniques.json");
        let got = tab_techniques(&ocr_text(case)?)?;
        if !path.exists() {
            table += &format!("{:<12} {:>8} {:>6}\n", case.name(), "-", got.len());
            continue;
        }
        let want: Vec<Technique> = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        let mut used = vec![false; want.len()];
        let mut done = vec![false; got.len()];
        let (mut matched, mut exact) = (0, 0);
        for same_frets in [true, false] {
            for (g, done) in got.iter().zip(&mut done) {
                let found = (0..want.len()).find(|&k| {
                    let w = &want[k];
                    !used[k]
                        && (w.bar, w.string, &w.kind) == (g.bar, g.string, &g.kind)
                        && (!same_frets || (w.from, w.to) == (g.from, g.to))
                });
                if let (false, Some(k)) = (*done, found) {
                    (used[k], *done) = (true, true);
                    matched += 1;
                    exact += usize::from(same_frets);
                }
            }
        }
        let ratio = |n: usize, d: usize| if d == 0 { 1.0 } else { n as f64 / d as f64 };
        let (p, r) = (ratio(matched, got.len()), ratio(matched, want.len()));
        table += &format!(
            "{:<12} {:>8} {:>6} {:>7} {:>6} {:>9.2} {:>6.2}\n",
            case.name(),
            want.len(),
            got.len(),
            matched,
            exact,
            p,
            r
        );
        match TECHNIQUE_FLOORS.iter().find(|f| f.0 == case.name()) {
            Some(&(_, min_p, min_r)) if p < min_p || r < min_r => failures.push(format!(
                "{}: precision {p:.2} recall {r:.2}, floor {min_p:.2} {min_r:.2}",
                case.name()
            )),
            None => failures.push(format!(
                "{}: no floor (precision {p:.2} recall {r:.2})",
                case.name()
            )),
            _ => {}
        }
    }
    eprintln!("{table}");
    check(failures.is_empty(), || failures.join("\n"))
}

/// First differing line, for readable failures.
fn diff(expected: &str, got: &str) -> String {
    for (i, (e, g)) in expected.lines().zip(got.lines()).enumerate() {
        if e != g {
            return format!("line {}:\n  expected: {e}\n       got: {g}", i + 1);
        }
    }
    format!(
        "{} lines expected, {} got",
        expected.lines().count(),
        got.lines().count()
    )
}

fn main() {
    let args = Arguments::from_args();
    let mut trials = vec![];
    type Check = fn(&Case) -> Result<(), Failed>;
    let checks: [(&str, Check); 6] = [
        ("pages", pages_found),
        ("tabtext", tabtext_round_trip),
        ("typst", typst_source),
        ("ocr_notes", ocr_notes),
        ("ocr_chords", ocr_chords),
        ("techniques", techniques),
    ];
    for case in cases() {
        for (check, f) in checks {
            let c = case.clone();
            let name = format!("{check}::{}", case.name());
            let trial = match known_difference(check, &case.name()) {
                None => Trial::test(name, move || f(&c)),
                Some(reason) => Trial::test(name, move || {
                    if let Err(e) = f(&c) {
                        eprintln!(
                            "known difference ({reason}):\n{}",
                            e.message().unwrap_or("")
                        );
                    }
                    Ok(())
                })
                .with_kind("known difference"),
            };
            trials.push(trial);
        }
    }
    let all = cases();
    trials.push(Trial::test("ocr_techniques", move || ocr_techniques(&all)));
    let conclusion = libtest_mimic::run(&args, trials);
    OCR.lock().unwrap().take(); // shut tesseract down before its static destructors run
    let _ = std::fs::remove_dir_all(
        std::env::temp_dir().join(format!("vtt-tests-{}", std::process::id())),
    );
    conclusion.exit();
}
