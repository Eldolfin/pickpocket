//! `video-to-tab <url> [-o work]`: YouTube guitar tutorial -> Typst/PDF tab.
//!
//! Same usage and outputs as the Python tool. `video-to-tab serve` (the web UI) is not
//! ported yet: it is delegated to the Python tool when available.

use anyhow::{Context, Result, bail};
use clap::Parser;
use std::path::PathBuf;
use vtt_core::events::{Detail, Event, Stage};
use vtt_core::{ocr, pipeline};

#[derive(Parser)]
#[command(
    name = "video-to-tab",
    version,
    about = "YouTube guitar tutorial -> Typst/PDF tab. `video-to-tab serve` starts the web UI (Python version)."
)]
struct Args {
    /// YouTube video URL (or id)
    url: String,
    /// Work directory
    #[arg(short, long, default_value = "work")]
    out: PathBuf,
    /// OCR engine: tesseract (default) or ocrs (if built with the `ocrs` feature)
    #[arg(long, env = "VTT_OCR", default_value = "")]
    ocr: String,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()),
        )
        .with_target(false)
        .without_time()
        .init();
    if std::env::args().nth(1).as_deref() == Some("serve") {
        return serve();
    }
    let args = Args::parse();
    let engine = ocr::engine(&args.ocr)?;
    let mut last: Option<Stage> = None;
    let mut emit = |e: Event| {
        match &e.detail {
            Detail::Meta { meta } => {
                println!(
                    "Downloaded: {} by {} ({:.0}s)",
                    py_repr(&meta.video_title),
                    meta.uploader,
                    meta.duration
                )
            }
            Detail::Page { page, .. } => {
                println!(
                    "  page {:<3} {:7.1}s - {:7.1}s  {}",
                    page.index, page.start, page.end, page.label
                )
            }
            Detail::Pages { count, warnings } => {
                println!("{count} tab pages");
                for w in warnings {
                    println!("  ! {w}");
                }
            }
            Detail::Bars { bars } => println!("{bars} bars read"),
            Detail::Pdf { error } => match error {
                Some(err) => println!("PDF failed: {err}"),
                None => println!("PDF done"),
            },
            Detail::None {} => {
                if last != Some(e.stage) {
                    println!(
                        "[{}]",
                        serde_json::to_value(e.stage)
                            .unwrap()
                            .as_str()
                            .unwrap_or("")
                    );
                }
            }
        }
        last = Some(e.stage);
    };
    let work = pipeline::run(&args.url, &args.out, engine.as_ref(), &mut emit)?;
    drop(engine);
    println!(
        "-> {}  (tab text: {}, checks: contact_sheet.jpg, ocr_sheet.jpg)",
        work.join("song.pdf").display(),
        work.join("tab.txt").display()
    );
    Ok(())
}

/// A string quoted like Python's `repr` (as the Python tool prints titles).
fn py_repr(s: &str) -> String {
    if s.contains('\'') && !s.contains('"') {
        format!("\"{s}\"")
    } else {
        format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
    }
}

/// The web UI lives in the Python package for now: run it if `uv` is available.
fn serve() -> Result<()> {
    let rest: Vec<String> = std::env::args().skip(2).collect();
    let status = std::process::Command::new("uv")
        .args(["run", "video-to-tab", "serve"])
        .args(&rest)
        .status()
        .context("the web UI is not ported to Rust yet; it needs the Python tool (`uv run video-to-tab serve`)")?;
    if !status.success() {
        bail!("`uv run video-to-tab serve` failed");
    }
    Ok(())
}
