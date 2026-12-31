//! Check the pipeline on real videos. Their expected tabs are other people's work, so
//! they are kept out of git, in `real-cases/` at the root of the checkout (or of one
//! above it; `$VTT_REAL_CASES` overrides): one folder per video id with `case.json` (`url`) and `tab.txt`.
//!
//!     cargo run --release -p vtt-pipeline --example real_cases            # all
//!     cargo run --release -p vtt-pipeline --example real_cases -- <id>    # one
//!     cargo run --release -p vtt-pipeline --example real_cases -- new <url>
//!
//! Each video is downloaded once into `~/.cache/pickpocket/real-cases/` (or
//! `$VTT_REAL_CACHE`), the whole pipeline runs on it and the differences from
//! `tab.txt` are shown. `new` adds a case: what the pipeline reads now, to fix by hand.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use vtt_ocr::{self as ocr, Ocr};
use vtt_pipeline as pipeline;

fn cases_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("VTT_REAL_CASES") {
        return dir.into();
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = root.canonicalize().unwrap_or(root);
    // the nearest one, so that a git worktree inside a checkout finds the checkout's
    let found = root
        .ancestors()
        .map(|d| d.join("real-cases"))
        .find(|d| d.is_dir());
    found.unwrap_or_else(|| root.join("real-cases"))
}

fn cache_dir() -> PathBuf {
    std::env::var("VTT_REAL_CACHE").map_or_else(
        |_| vtt_download::cache_dir().join("real-cases"),
        PathBuf::from,
    )
}

/// The song folder of the pipeline run on `url`.
fn run(url: &str, engine: &dyn Ocr) -> Result<PathBuf, pipeline::PipelineError> {
    pipeline::run(url, &cache_dir(), engine, &mut |_| {})
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn new_case(url: &str, engine: &dyn Ocr) -> ExitCode {
    let work = match run(url, engine) {
        Ok(work) => work,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let meta = pipeline::load_meta(&work);
    let case = cases_dir().join(&meta.id);
    if case.join("tab.txt").exists() {
        eprintln!("{} already exists", case.display());
        return ExitCode::FAILURE;
    }
    std::fs::create_dir_all(&case).expect("case folder");
    let data = json!({ "url": meta.url, "title": meta.video_title, "uploader": meta.uploader });
    let data = serde_json::to_string_pretty(&data).expect("json") + "\n";
    std::fs::write(case.join("case.json"), data).expect("case.json");
    std::fs::copy(work.join("tab.txt"), case.join("tab.txt")).expect("tab.txt");
    println!(
        "{}: check tab.txt against {}",
        case.display(),
        work.join("song.pdf").display()
    );
    ExitCode::SUCCESS
}

/// Runs a case and prints the differences; whether there were none.
fn check(case: &Path, engine: &dyn Ocr) -> bool {
    let id = case.file_name().expect("case folder").to_string_lossy();
    let data: Value = serde_json::from_str(&read(&case.join("case.json"))).expect("case.json");
    let url = data["url"].as_str().expect("case.json: url");
    let work = match run(url, engine) {
        Ok(work) => work,
        Err(e) => {
            println!("{id}: FAILED: {e}");
            return false;
        }
    };
    let (want, got) = (case.join("tab.txt"), work.join("tab.txt"));
    let (a, b) = (read(&want), read(&got));
    if a == b {
        println!("{id}: same");
        return true;
    }
    let bars = |t: &str| {
        t.lines()
            .filter(|l| l.starts_with("bar"))
            .map(String::from)
            .collect::<Vec<_>>()
    };
    let (a, b) = (bars(&a), bars(&b));
    let wrong = a.iter().filter(|l| !b.contains(l)).count();
    println!("{id}: {wrong} of {} bars differ", a.len());
    let status = Command::new("diff")
        .args(["-u", "-U1", "--label", "expected", "--label", "got"])
        .args([&want, &got])
        .status();
    if status.is_err() {
        println!("compare {} and {}", want.display(), got.display());
    }
    false
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let engine = ocr::default_engine().expect("OCR engine");
    let code = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["new", url] => new_case(url, engine.as_ref()),
        ref ids @ ([] | [_]) => {
            let dir = cases_dir();
            let mut cases: Vec<PathBuf> = std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.join("case.json").exists())
                .filter(|p| ids.first().is_none_or(|id| p.ends_with(id)))
                .collect();
            cases.sort();
            if cases.is_empty() {
                eprintln!("no case found in {}", dir.display());
                ExitCode::FAILURE
            } else {
                let same = cases.iter().filter(|c| check(c, engine.as_ref())).count();
                println!("{same} of {} cases as expected", cases.len());
                if same == cases.len() {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("usage: real_cases [<id> | new <url>]");
            ExitCode::FAILURE
        }
    };
    drop(engine); // shut tesseract down before its static destructors run
    code
}
