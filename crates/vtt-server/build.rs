//! Embed the commit the server is built from (shown in the UI's footer and system
//! page). Docker builds have no `.git`: they pass `VTT_COMMIT`, `VTT_COMMIT_SUBJECT`
//! and `VTT_COMMIT_DATE` as build args; other builds ask git.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}

fn main() {
    for var in ["VTT_COMMIT", "VTT_COMMIT_SUBJECT", "VTT_COMMIT_DATE"] {
        println!("cargo:rerun-if-env-changed={var}");
    }
    // rebuild when HEAD moves (a new commit or checkout)
    for path in ["HEAD", "logs/HEAD"] {
        if let Some(p) = git(&["rev-parse", "--git-path", path]) {
            println!("cargo:rerun-if-changed={p}");
        }
    }
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let (sha, subject, date) = match env("VTT_COMMIT") {
        Some(sha) => (Some(sha), env("VTT_COMMIT_SUBJECT"), env("VTT_COMMIT_DATE")),
        None => (
            git(&["rev-parse", "HEAD"]),
            git(&["log", "-1", "--format=%s"]),
            git(&["log", "-1", "--format=%cI"]),
        ),
    };
    let dirty = env("VTT_COMMIT").is_none()
        && git(&["status", "--porcelain", "--untracked-files=no"]).is_some();
    println!(
        "cargo:rustc-env=VTT_BUILD_COMMIT={}",
        sha.unwrap_or_default()
    );
    println!(
        "cargo:rustc-env=VTT_BUILD_SUBJECT={}",
        subject.unwrap_or_default()
    );
    println!(
        "cargo:rustc-env=VTT_BUILD_DATE={}",
        date.unwrap_or_default()
    );
    println!("cargo:rustc-env=VTT_BUILD_DIRTY={dirty}");
}
