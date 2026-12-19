//! Parity gate: walks `tests/cases/*` (the language-neutral test data shared with the
//! Python implementation, see `tests/cases/README.md`); every case/check pair is its own
//! test, like the pytest parametrization.

use libtest_mimic::{Arguments, Failed, Trial};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use vtt_core::{tabtext, typst};

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct CaseData {
    url: String,
    title: String,
    uploader: String,
    time_tolerance: f64,
    pages: Vec<(f64, f64, String)>,
    known_chord_errors: Option<String>,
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
    for case in cases() {
        let name = case.name();
        let c = case.clone();
        trials.push(Trial::test(format!("tabtext::{name}"), move || {
            tabtext_round_trip(&c)
        }));
        let c = case.clone();
        trials.push(Trial::test(format!("typst::{name}"), move || {
            typst_source(&c)
        }));
    }
    let conclusion = libtest_mimic::run(&args, trials);
    let _ = std::fs::remove_dir_all(
        std::env::temp_dir().join(format!("vtt-tests-{}", std::process::id())),
    );
    conclusion.exit();
}
