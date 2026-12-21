//! `video-to-tab <url> [-o work]`: YouTube guitar tutorial -> Typst/PDF tab.
//!
//! `video-to-tab serve [-o work] [--host 127.0.0.1] [--port 8737] [--no-browser]`: the web UI.
//!
//! `video-to-tab retime <song dir>...`: time the bars of existing songs again on their
//! audio (no download, no OCR).

use anyhow::Result;
use clap::{Parser, ValueEnum};
use std::path::PathBuf;
use vtt_events::errors;
use vtt_events::joblog;
use vtt_events::{Detail, Event, Stage};
use vtt_ocr as ocr;
use vtt_pipeline as pipeline;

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
    /// Log format: json for log collectors (one object per line; level from RUST_LOG)
    #[arg(long, env = "VTT_LOG_FORMAT", value_enum, default_value_t = LogFormat::Text)]
    log_format: LogFormat,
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
    /// Log format: json for log collectors (one object per line; level from RUST_LOG)
    #[arg(long, env = "VTT_LOG_FORMAT", value_enum, default_value_t = LogFormat::Text)]
    log_format: LogFormat,
}

#[derive(Parser)]
#[command(
    name = "video-to-tab retime",
    about = "Time the bars of existing songs again on their audio (no download, no OCR)"
)]
struct RetimeArgs {
    /// Song directories (`work/<video id>`)
    #[arg(required = true)]
    songs: Vec<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum LogFormat {
    Text,
    Json,
}

/// Level from RUST_LOG, by default warnings (text) or info, with job summaries (json).
fn init_logs(format: LogFormat) {
    let default = match format {
        LogFormat::Text => "warn",
        LogFormat::Json => "info",
    };
    let filter =
        tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| default.into());
    let logs = tracing_subscriber::fmt().with_env_filter(filter);
    match format {
        LogFormat::Text => logs.with_target(false).without_time().init(),
        LogFormat::Json => logs.json().init(),
    }
}

fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("serve") {
        let args = ServeArgs::parse_from(
            std::iter::once("video-to-tab serve".to_string()).chain(std::env::args().skip(2)),
        );
        init_logs(args.log_format);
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
    if std::env::args().nth(1).as_deref() == Some("retime") {
        let args = RetimeArgs::parse_from(
            std::iter::once("video-to-tab retime".to_string()).chain(std::env::args().skip(2)),
        );
        init_logs(LogFormat::Text);
        for song in &args.songs {
            match pipeline::retime(song) {
                Ok(Some(r)) if r.audio => println!(
                    "{}: {}/{} notes on an onset, {:.2}s a bar",
                    song.display(),
                    r.matched,
                    r.notes,
                    r.bar_duration
                ),
                Ok(Some(r)) => println!(
                    "{}: no usable audio, timed on the video ({:.2}s a bar)",
                    song.display(),
                    r.bar_duration
                ),
                Ok(None) => println!("{}: no timings to redo", song.display()),
                Err(e) => fail(&format!("{}: {e}", song.display())),
            }
        }
        return Ok(());
    }
    let args = Args::parse();
    init_logs(args.log_format);
    let engine = ocr::engine(&args.ocr).unwrap_or_else(|e| fail(&e.to_string()));
    let mut last: Option<Stage> = None;
    let mut recorder = joblog::Recorder::new(&args.url);
    let mut emit = |e: Event| {
        recorder.observe(&e);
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
    let result = pipeline::run(&args.url, &args.out, engine.as_ref(), &mut emit);
    drop(engine);
    let error = result
        .as_ref()
        .err()
        .map(|e| errors::explain(&e.to_string()).message);
    if let Err(e) = joblog::append(&args.out, &recorder.finish(error)) {
        tracing::warn!("could not record the job: {e}");
    }
    let work = result.unwrap_or_else(|e| fail(&e.to_string()));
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
