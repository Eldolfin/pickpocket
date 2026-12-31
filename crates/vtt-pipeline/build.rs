//! Derives the pipeline version (`VTT_PIPELINE_VERSION`, see `PIPELINE_VERSION`) from
//! the processing code: a hash of the sources of the crates that make a song's outputs,
//! so that only changes to them re-process the library, not UI-only or server changes.

use std::path::{Path, PathBuf};

/// Crates (and their directories hashed) whose code changes what a run produces. Not
/// download, events (progress, logs, error messages), history or the server.
const PROCESSING: &[&str] = &[
    "vtt-model",
    "vtt-cv",
    "vtt-ocr",
    "vtt-pages",
    "vtt-glyphs",
    "vtt-strip",
    "vtt-bars",
    "vtt-timing",
    "vtt-learn",
    "vtt-typst",
    "vtt-pipeline",
];
const DIRS: &[&str] = &["src", "vendor"];

/// Files of those crates that don't change what a run produces (dependency checks).
const NOT_PROCESSING: &[&str] = &["vtt-pipeline/src/health.rs"];

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// FNV-1a, 64 bits: stable across platforms and Rust versions.
fn fnv(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= b as u64;
        *hash = hash.wrapping_mul(0x100_0000_01b3);
    }
}

fn pipeline_version(crates: &Path) -> String {
    let mut all = vec![];
    for c in PROCESSING {
        for dir in DIRS {
            files(&crates.join(c).join(dir), &mut all);
        }
    }
    let mut named: Vec<(String, PathBuf)> = all
        .into_iter()
        .filter_map(|p| {
            let rel = p
                .strip_prefix(crates)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            (!NOT_PROCESSING.contains(&rel.as_str())).then_some((rel, p))
        })
        .collect();
    named.sort();
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for (rel, p) in named {
        let bytes = std::fs::read(&p).unwrap_or_default();
        fnv(&mut hash, rel.as_bytes());
        fnv(&mut hash, &(bytes.len() as u64).to_le_bytes());
        fnv(&mut hash, &bytes);
    }
    format!("{:012x}", hash >> 16)
}

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let crates = root.parent().expect("crates/").to_path_buf();
    println!("cargo:rerun-if-changed=build.rs");
    for c in PROCESSING {
        for dir in DIRS {
            let p = crates.join(c).join(dir);
            if p.exists() {
                println!("cargo:rerun-if-changed={}", p.display());
            }
        }
    }
    println!(
        "cargo:rustc-env=VTT_PIPELINE_VERSION={}",
        pipeline_version(&crates)
    );
}
