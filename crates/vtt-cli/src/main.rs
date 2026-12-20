//! `video-to-tab <url> [-o work]`: YouTube guitar tutorial -> Typst/PDF tab.
//!
//! `video-to-tab serve [-o work] [--host 127.0.0.1] [--port 8737] [--no-browser]`: the web UI.

use anyhow::Result;
use clap::Parser;
use std::path::PathBuf;
use vtt_core::events::{Detail, Event, Stage};
use vtt_core::{errors, ocr, pipeline};

#[derive(Parser)]
#[command(
    name = "video-to-tab",
    version,
    about = "YouTube guitar tutorial -> Typst/PDF tab. `video-to-tab serve` starts the web UI."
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

#[derive(Parser)]
#[command(name = "video-to-tab serve", about = "Start the web UI")]
struct ServeArgs {
    /// Work directory
    #[arg(short, long, default_value = "work")]
    out: PathBuf,
    /// Address to listen on (`0.0.0.0` for all interfaces, e.g. in a container)
    #[arg(long, env = "VTT_HOST", default_value = "127.0.0.1")]
    host: String,
    #[arg(long, env = "VTT_PORT", default_value_t = 8737)]
    port: u16,
    /// Don't open a browser
    #[arg(long)]
    no_browser: bool,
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
        let args = ServeArgs::parse_from(
            std::iter::once("video-to-tab serve".to_string()).chain(std::env::args().skip(2)),
        );
        // fail early on a bad engine name
        ocr::engine(&args.ocr).unwrap_or_else(|e| fail(&e.to_string()));
        vtt_server::serve(
            &args.out,
            &args.host,
            args.port,
            &args.ocr,
            !args.no_browser,
        )?;
        return Ok(());
    }
    let args = Args::parse();
    let engine = ocr::engine(&args.ocr).unwrap_or_else(|e| fail(&e.to_string()));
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
            Detail::Page { page } => {
                let page = &page.page;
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
                    let eta = match e.eta {
                        Some(s) if s >= 1.0 => format!("  (about {})", fmt_duration(s)),
                        _ => String::new(),
                    };
                    println!(
                        "[{}]{eta}",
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
    let work = pipeline::run(&args.url, &args.out, engine.as_ref(), &mut emit)
        .unwrap_or_else(|e| fail(&e.to_string()));
    drop(engine);
    println!(
        "-> {}  (tab text: {}, checks: contact_sheet.jpg, ocr_sheet.jpg)",
        work.join("song.pdf").display(),
        work.join("tab.txt").display()
    );
    Ok(())
}

/// Print an error explained (message, hint, details) and exit.
fn fail(raw: &str) -> ! {
    eprintln!("Error: {}", errors::explain(raw));
    std::process::exit(1)
}

/// `42s`, `3m05s`.
fn fmt_duration(s: f64) -> String {
    let s = s.round() as u64;
    if s < 60 {
        format!("{s}s")
    } else {
        format!("{}m{:02}s", s / 60, s % 60)
    }
}

/// A string quoted like Python's `repr` (how titles have always been printed).
fn py_repr(s: &str) -> String {
    if s.contains('\'') && !s.contains('"') {
        format!("\"{s}\"")
    } else {
        format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
    }
}
