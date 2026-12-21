//! Links libtesseract (found with pkg-config) when the `tesseract` feature is on, and
//! derives the pipeline version (`VTT_PIPELINE_VERSION`, see `vtt_core::PIPELINE_VERSION`)
//! from the processing code: a hash of `src/` and `vendor/`, so that only changes to
//! what makes a song's outputs re-process the library, not UI-only or server changes.

use std::path::{Path, PathBuf};

/// Sources that don't change what a run produces (progress, logs, error messages,
/// dependency checks, downloading a video that is kept anyway).
const NOT_PROCESSING: &[&str] = &[
    "src/download.rs",
    "src/errors.rs",
    "src/eta.rs",
    "src/events.rs",
    "src/health.rs",
    "src/joblog.rs",
];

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

fn pipeline_version(root: &Path) -> String {
    let mut all = vec![];
    for dir in ["src", "vendor"] {
        files(&root.join(dir), &mut all);
    }
    let mut named: Vec<(String, PathBuf)> = all
        .into_iter()
        .filter_map(|p| {
            let rel = p
                .strip_prefix(root)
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
    for p in ["build.rs", "src", "vendor"] {
        println!("cargo:rerun-if-changed={p}");
    }
    println!(
        "cargo:rustc-env=VTT_PIPELINE_VERSION={}",
        pipeline_version(&root)
    );
    if std::env::var_os("CARGO_FEATURE_TESSERACT").is_some() {
        pkg_config::Config::new()
            .atleast_version("4.0")
            .probe("tesseract")
            .expect("libtesseract not found (install tesseract, e.g. `brew install tesseract` or `apt install libtesseract-dev`), or build without the `tesseract` feature");
    }
}
