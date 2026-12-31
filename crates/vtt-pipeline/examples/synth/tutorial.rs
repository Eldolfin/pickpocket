//! A 1080p synthetic tutorial video with sound, drawn from a test case tab: title card,
//! the pages of the tab with a moving playhead (repeats played again), a fretboard, and
//! the notes played by a plucked-string synth in time with the playhead. To upload to
//! YouTube as a demo.
//!
//!     cargo run --release -p vtt-pipeline --example synth_cases -- tutorial <out.mp4>

use super::*;

const CASE: &str = "page-flips";
const SONG: &str = "The Winner Takes It All";
const ARTIST: &str = "ABBA";
const APP: &str = "Pickpocket";
const HEIGHT: usize = 1080;
const RATE: usize = 44100;
const VIDEO_FPS: f64 = 30.0;
/// Seconds per bar of the video (80 bpm).
const BAR_SECS: f64 = 3.0;
/// Seconds of title card before the music, and of still picture after it.
const TITLE: f64 = 4.0;
const TAIL: f64 = 2.0;

const BG: Rgb = [38, 32, 30];
const WHITE: Rgb = [240, 240, 240];
const DIM: Rgb = [165, 155, 150];
const ACCENT: Rgb = [80, 170, 245];
const WOOD: Rgb = [45, 62, 88];

/// A note of the video: when (seconds) and what.
struct Played<'a> {
    at: f64,
    notes: &'a [TabNote],
}

/// The tab with its repeated pages written out again, in the order played.
fn unroll(tab: &Tab) -> Tab {
    let mut out = tab.clone();
    out.blocks.clear();
    let mut from = 0;
    for block in &tab.blocks {
        if block.bars.iter().any(|b| b.repeat_start) {
            from = out.blocks.len();
        }
        out.blocks.push(block.clone());
        if let Some(times) = block.bars.iter().find_map(|b| b.repeat_end) {
            let section = out.blocks[from..].to_vec();
            for _ in 1..times {
                out.blocks.extend(section.clone());
            }
        }
    }
    out
}

fn timeline<'a>(sheets: &[Sheet<'a>]) -> Vec<Played<'a>> {
    let mut out = vec![];
    for sheet in sheets {
        for (i, b) in sheet.bars.iter().filter(|b| b.new).enumerate() {
            let n = b.bar.events.len();
            for (e, ev) in b.bar.events.iter().enumerate() {
                // where the playhead crosses the note
                let case_time = sheet.start + BAR * (i as f64 + e as f64 / n as f64);
                out.push(Played {
                    at: TITLE + case_time * BAR_SECS / BAR,
                    notes: &ev.notes,
                });
            }
        }
    }
    out
}

/// Karplus-Strong: a burst of noise in a tuned, damped delay line, added to `out`.
fn pluck(out: &mut [f32], at: usize, until: usize, freq: f64, seed: u32) {
    // the delay line, the averaging filter (half a sample) and an all-pass for the rest
    let period = RATE as f64 / freq - 0.5;
    let mut len = period.floor() as usize;
    let mut frac = period - len as f64;
    if frac < 0.1 {
        len -= 1;
        frac += 1.0;
    }
    let c = ((1.0 - frac) / (1.0 + frac)) as f32;
    let mut x = seed | 1;
    let mut low = 0.0f32;
    let mut line: Vec<f32> = (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let noise = x as f32 / u32::MAX as f32 * 2.0 - 1.0;
            low += 0.5 * (noise - low);
            low
        })
        .collect();
    // plucked at a fifth of the string, without a DC offset
    let pick = len / 5;
    let burst = line.clone();
    for (i, v) in line.iter_mut().enumerate() {
        *v -= burst[(i + len - pick) % len];
    }
    let mean = line.iter().sum::<f32>() / len as f32;
    line.iter_mut().for_each(|v| *v -= mean);
    // 60 dB down after 3 s
    let decay = 0.001f64.powf(1.0 / (freq * 3.0)) as f32;
    let release = RATE / 60;
    let (mut prev, mut x1, mut y1) = (0.0f32, 0.0f32, 0.0f32);
    let end = (until + release).min(out.len());
    for (n, sample) in out.iter_mut().enumerate().take(end).skip(at) {
        let i = (n - at) % len;
        let v = line[i];
        let avg = decay * 0.5 * (v + prev);
        prev = v;
        let y = c * avg + x1 - c * y1;
        x1 = avg;
        y1 = y;
        line[i] = y;
        let fade = ((end - n) as f32 / release as f32).min(1.0);
        *sample += v * fade;
    }
}

/// MIDI number of the open strings, string 1 (high e) first.
const OPEN: [i32; 6] = [64, 59, 55, 50, 45, 40];

fn audio(played: &[Played], seconds: f64) -> Vec<f32> {
    let mut out = vec![0.0f32; (seconds * RATE as f64) as usize];
    let sample = |t: f64| (t * RATE as f64) as usize;
    for (k, p) in played.iter().enumerate() {
        for n in p.notes.iter().filter(|n| !n.tied) {
            let s = n.string as usize - 1;
            // until the string is played again, 3 s at most
            let next = played[k + 1..]
                .iter()
                .find(|q| q.notes.iter().any(|m| m.string == n.string && !m.tied))
                .map_or(seconds, |q| q.at);
            let mut until = next.min(p.at + 3.0);
            if n.dead {
                until = p.at + 0.04;
            }
            let freq = 440.0 * 2f64.powf((OPEN[s] + n.fret as i32 - 69) as f64 / 12.0);
            pluck(
                &mut out,
                sample(p.at),
                sample(until),
                freq,
                (k as u32 * 6 + s as u32 + 1).wrapping_mul(2_654_435_761),
            );
        }
    }
    let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-6);
    out.iter_mut().for_each(|v| *v *= 0.85 / peak);
    out
}

fn say(img: &mut Bgr, font: &FontRef<'static>, what: &str, cy: i64, cap: i64, color: Rgb) {
    text(img, font, what, W as i64 / 2, cy, cap, true, color);
}

fn title_card(fonts: &Fonts) -> Bgr {
    let mut img = Bgr::filled(W, HEIGHT, 3, 0);
    fill(&mut img, 0, 0, W as i64, HEIGHT as i64, BG);
    say(&mut img, &fonts.bold, APP, 340, 110, ACCENT);
    say(
        &mut img,
        &fonts.bold,
        &format!("{SONG} - {ARTIST}"),
        540,
        55,
        WHITE,
    );
    say(&mut img, &fonts.bold, "Synthetic demo video", 700, 38, DIM);
    say(
        &mut img,
        &fonts.bold,
        "The tab is drawn and played by a program, to show what Pickpocket does",
        775,
        26,
        DIM,
    );
    img
}

/// What stays on screen above the tab.
fn background(fonts: &Fonts) -> Bgr {
    let mut img = Bgr::filled(W, HEIGHT, 3, 0);
    fill(&mut img, 0, 0, W as i64, HEIGHT as i64, BG);
    say(
        &mut img,
        &fonts.bold,
        &format!("{SONG} - {ARTIST}"),
        90,
        46,
        WHITE,
    );
    say(
        &mut img,
        &fonts.bold,
        &format!("{APP} synthetic demo"),
        170,
        24,
        DIM,
    );
    // the neck: nut, frets, strings (high e on top, like the tab)
    fill(
        &mut img,
        NECK,
        string_y(1) - 30,
        W as i64 - NECK,
        string_y(6) + 30,
        WOOD,
    );
    for f in 0..=FRETS {
        let x = NECK + f * FRET;
        let width = if f == 0 { 10 } else { 3 };
        fill(
            &mut img,
            x,
            string_y(1) - 30,
            x + width,
            string_y(6) + 30,
            DIM,
        );
    }
    for s in 1..=6 {
        fill(
            &mut img,
            NECK,
            string_y(s),
            W as i64 - NECK,
            string_y(s) + 1,
            DIM,
        );
    }
    img
}

const FRETS: i64 = 12;
const FRET: i64 = 130;
const NECK: i64 = (W as i64 - FRETS * FRET) / 2;

fn string_y(s: u8) -> i64 {
    300 + (s as i64 - 1) * 50
}

/// The notes sounding, on the neck.
fn dots(img: &mut Bgr, fonts: &Fonts, notes: &[TabNote]) {
    for n in notes.iter().filter(|n| !n.dead) {
        let y = string_y(n.string);
        let x = match n.fret {
            0 => NECK - 30,
            f => NECK + f as i64 * FRET - FRET / 2,
        };
        line(
            img,
            (x as f64, y as f64),
            (x as f64, y as f64),
            44.0,
            ACCENT,
        );
        text(img, &fonts.digits, &n.fret.to_string(), x, y, 18, true, INK);
    }
}

pub(crate) fn run(out: &Path, root: &Path, fonts: &Fonts) {
    let source = std::fs::read_to_string(root.join("tests/cases").join(CASE).join("tab.txt"))
        .expect("tab.txt");
    let tab = unroll(&tabtext::parse(&source).expect("tab.txt"));
    let sheets = sheets(Style::Flip, fonts, &tab);
    let played = timeline(&sheets);
    let music = sheets.last().expect("pages").end * BAR_SECS / BAR;
    let seconds = TITLE + music + TAIL;

    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).expect("output folder");
    }
    let sound = std::env::temp_dir().join(format!("vtt-tutorial-{}.f32", std::process::id()));
    let bytes: Vec<u8> = audio(&played, seconds)
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    std::fs::write(&sound, bytes).expect("audio");

    let size = format!("{W}x{HEIGHT}");
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-y"])
        .args(["-f", "rawvideo", "-pix_fmt", "bgr24", "-s", &size])
        .args(["-r", &VIDEO_FPS.to_string(), "-i", "-"])
        .args(["-f", "f32le", "-ar", &RATE.to_string(), "-ac", "1", "-i"])
        .arg(&sound)
        .args(["-c:v", "libx264", "-crf", "18", "-g", "60"])
        .args(["-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k"])
        .args(["-movflags", "+faststart"])
        .arg(out)
        .stdin(Stdio::piped())
        .spawn()
        .expect("ffmpeg");
    let mut stdin = ffmpeg.stdin.take().expect("stdin");
    let card = title_card(fonts);
    let back = background(fonts);
    let strip_height = layout(Style::Flip).height;
    let strip_top = HEIGHT - strip_height;
    let mut next = 0;
    for i in 0..(seconds * VIDEO_FPS) as usize {
        let t = i as f64 / VIDEO_FPS;
        if t < TITLE {
            stdin.write_all(&card.data).expect("ffmpeg input");
            continue;
        }
        while next < played.len() && played[next].at <= t {
            next += 1;
        }
        // the time of the case videos (2 s a bar), holding still once over
        let case_time = ((t - TITLE).min(music - 1e-3)) * BAR / BAR_SECS;
        let mut img = back.clone();
        if next > 0 && t < TITLE + music {
            dots(&mut img, fonts, played[next - 1].notes);
        }
        let drawn = frame(Style::Flip, &sheets, case_time);
        img.data[strip_top * W * 3..].copy_from_slice(&drawn.data[TOP * W * 3..]);
        let label = &sheets
            .iter()
            .rfind(|s| case_time >= s.start - 1e-9)
            .unwrap_or(&sheets[0])
            .label;
        // where the pipeline reads it: just above the strip, on the left
        text(
            &mut img,
            &fonts.bold,
            label,
            30,
            strip_top as i64 - 40,
            34,
            false,
            WHITE,
        );
        stdin.write_all(&img.data).expect("ffmpeg input");
    }
    drop(stdin);
    let ok = ffmpeg.wait().expect("ffmpeg").success();
    let _ = std::fs::remove_file(&sound);
    assert!(ok, "ffmpeg failed");
    println!("{}: {seconds:.0} s", out.display());
}
