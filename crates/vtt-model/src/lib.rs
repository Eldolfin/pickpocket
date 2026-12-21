//! Data model shared by the pipeline stages.
//!
//! Two families of types:
//! - what the OCR reads off a strip image, with pixel positions ([`Note`], [`Event`],
//!   [`Bar`]), used while reading and merging pages;
//! - the position-free tab ([`Tab`], [`TabBlock`], [`TabBar`], ...), i.e. the content
//!   of `tab.txt`, see [`tabtext`].

pub mod tabtext;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// An axis-aligned box in strip pixels: x, y, width, height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    /// Exclusive right edge.
    pub const fn right(&self) -> i32 {
        self.x + self.w
    }

    /// Exclusive bottom edge.
    pub const fn bottom(&self) -> i32 {
        self.y + self.h
    }

    /// Smallest box containing all `boxes` (which must not be empty).
    pub fn union(boxes: impl IntoIterator<Item = Rect>) -> Rect {
        let mut it = boxes.into_iter();
        let first = it.next().expect("union of no boxes");
        let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.right(), first.bottom());
        for b in it {
            x0 = x0.min(b.x);
            y0 = y0.min(b.y);
            x1 = x1.max(b.right());
            y1 = y1.max(b.bottom());
        }
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
}

/// One distinct tab page shown in the video.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub index: usize,
    /// Seconds.
    pub start: f64,
    pub end: f64,
    /// Path to the cropped (median) tab strip.
    pub strip: PathBuf,
    /// Path to a full frame (for debugging).
    pub frame: PathBuf,
    /// Section label shown above the tab ("Intro", "Verse 1", ...), may be empty.
    pub label: String,
    /// Playhead track while the page is shown: `[time (s), x]` samples, x as a fraction
    /// of the strip width (see `vtt_timing`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub playhead: Vec<[f64; 2]>,
}

/// A fret number read from a strip.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub fret: u32,
    /// 1 = top line (highest string).
    pub string: u8,
    /// Horizontal centre in strip pixels.
    pub x: f64,
    /// Written "(7)": continuation of a previous note.
    pub tied: bool,
    /// Written "x": a dead (muted) string, `fret` is 0.
    pub dead: bool,
    pub bbox: Rect,
    /// How sure the digit classification is, 0..=1 (lowest of its digits).
    pub confidence: f32,
    /// The fret's digit glyphs, left to right (parentheses excluded), kept so that a
    /// manual correction can be learned (see `vtt_learn`).
    pub digits: Vec<Digit>,
    /// How it runs into the next note on its string (see `vtt_strip::techniques`).
    pub technique: Option<Technique>,
}

/// A digit glyph as classified: its label and appearance vector
/// (`vtt_glyphs::feature`).
#[derive(Debug, Clone, PartialEq)]
pub struct Digit {
    pub label: String,
    pub feat: Vec<f32>,
}

/// Notes sharing an x position: played together.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub x: f64,
    pub notes: Vec<Note>,
}

impl Event {
    /// The notes in `tab.txt` order: low string first (stable: same-string notes keep
    /// their order).
    pub fn tab_order(&self) -> Vec<&Note> {
        let mut notes: Vec<&Note> = self.notes.iter().collect();
        notes.sort_by_key(|n| std::cmp::Reverse(n.string));
        notes
    }
}

/// A bar as read from a strip, between two barlines.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub number: Option<i64>,
    pub x0: i32,
    pub x1: i32,
    pub events: Vec<Event>,
    /// (x, name) of chord names written above the bar.
    pub chords: Vec<(f64, String)>,
    pub repeat_start: bool,
    pub repeat_end: bool,
    /// Times played, for a bar ending a repeat.
    pub repeat_count: u32,
}

impl Bar {
    pub fn new(number: Option<i64>, x0: i32, x1: i32) -> Self {
        Self {
            number,
            x0,
            x1,
            events: Vec::new(),
            chords: Vec::new(),
            repeat_start: false,
            repeat_end: false,
            repeat_count: 2,
        }
    }

    /// The position-free content of this bar (number defaults to 0 when unknown).
    pub fn to_tab(&self) -> TabBar {
        let mut chords = self.chords.iter();
        let mut next = chords.next();
        let events = self
            .events
            .iter()
            .map(|ev| {
                // a chord name belongs to the first event at (or just before) its x
                let chord = match next {
                    Some((x, name)) if *x < ev.x + 10.0 => {
                        next = chords.next();
                        Some(name.clone())
                    }
                    _ => None,
                };
                TabEvent {
                    chord,
                    notes: ev
                        .tab_order()
                        .into_iter()
                        .map(|n| TabNote {
                            fret: n.fret,
                            string: n.string,
                            tied: n.tied,
                            dead: n.dead,
                            technique: n.technique,
                        })
                        .collect(),
                }
            })
            .collect();
        TabBar {
            number: self.number.unwrap_or(0),
            repeat_start: self.repeat_start,
            repeat_end: self.repeat_end.then_some(self.repeat_count),
            events,
        }
    }
}

/// The tab as text (`tab.txt`): blocks of bars, one per video page.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Tab {
    pub blocks: Vec<TabBlock>,
}

/// One video page worth of bars, optionally starting a new section.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TabBlock {
    /// `== Section` heading starting this block, if any.
    pub heading: Option<String>,
    pub bars: Vec<TabBar>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TabBar {
    pub number: i64,
    /// Starts with `|:`.
    pub repeat_start: bool,
    /// Ends with `:|xN`: Some(N).
    pub repeat_end: Option<u32>,
    pub events: Vec<TabEvent>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TabEvent {
    /// `@Name ` chord name starting at this event.
    pub chord: Option<String>,
    pub notes: Vec<TabNote>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TabNote {
    pub fret: u32,
    pub string: u8,
    pub tied: bool,
    /// Written `x/5`: a dead (muted) string, a percussive click; `fret` is 0.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dead: bool,
    /// Written `5/3h`: a link to the next note played on that string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technique: Option<Technique>,
}

/// How a note runs into the next note on its string, written as a suffix after the
/// string number like fretwork does (`1/3s 4/3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Technique {
    /// `s`: legato slide (the second note is not picked).
    Slide,
    /// `S`: shift slide (the second note is picked).
    ShiftSlide,
    /// `h`: hammer-on.
    Hammer,
    /// `p`: pull-off.
    Pull,
}

impl Technique {
    pub const ALL: [Technique; 4] = [
        Technique::Slide,
        Technique::ShiftSlide,
        Technique::Hammer,
        Technique::Pull,
    ];

    /// The suffix in `tab.txt` (and fretwork's DSL).
    pub const fn suffix(self) -> &'static str {
        match self {
            Technique::Slide => "s",
            Technique::ShiftSlide => "S",
            Technique::Hammer => "h",
            Technique::Pull => "p",
        }
    }

    pub fn from_suffix(s: &str) -> Option<Technique> {
        Technique::ALL.into_iter().find(|t| t.suffix() == s)
    }
}

/// Confidence of one note of `tab.txt` (`confidence.json`), located by bar number,
/// event index in the bar and note index in the event (both 0-based, `tab.txt`
/// order); `fret`/`string` tell whether the note was edited since.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteConfidence {
    pub bar: i64,
    pub event: usize,
    pub note: usize,
    pub fret: u32,
    pub string: u8,
    /// A dead note (`x`, `fret` 0).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dead: bool,
    pub confidence: f32,
    /// Index of the page the note was read on (see `vtt_bars::locate_notes`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<usize>,
    /// Box of the note on that page's strip: x, y, width, height as fractions of the
    /// strip's width and height (so any scale of the strip image can be cropped).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox: Option<[f32; 4]>,
    /// Checked by the user in the review mode: no longer uncertain.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checked: bool,
}

/// `confidence.json`: every note read, and the level below which it is uncertain.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Confidence {
    pub threshold: f32,
    pub notes: Vec<NoteConfidence>,
}

/// A digit glyph labelled by hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    /// The corrected digit.
    pub label: String,
    #[serde(with = "feat_hex")]
    pub feat: Vec<f32>,
    /// Song it comes from.
    pub song: String,
    /// Channel of that song (for reference).
    #[serde(default)]
    pub channel: String,
    /// `<run>:<bar>.<event>.<note>.<digit>`: which glyph of which run.
    pub key: String,
    /// When it was learned (Unix seconds).
    pub time: u64,
}

/// Appearance vectors as hex bytes (scaled to the largest value, renormalised on
/// load): a fifth of the size of a JSON float array, and plenty precise for the vote.
pub mod feat_hex {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(feat: &[f32], s: S) -> Result<S::Ok, S::Error> {
        let max = feat.iter().copied().fold(0.0, f32::max);
        let mut out = String::with_capacity(feat.len() * 2);
        for &v in feat {
            let b = if max > 0.0 {
                (v.max(0.0) / max * 255.0).round() as u8
            } else {
                0
            };
            out.push_str(&format!("{b:02x}"));
        }
        s.serialize_str(&out)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f32>, D::Error> {
        let hex = String::deserialize(d)?;
        if hex.len() % 2 != 0 {
            return Err(D::Error::custom("odd-length feature"));
        }
        let mut v = (0..hex.len() / 2)
            .map(|i| {
                u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)
                    .map(f32::from)
                    .map_err(D::Error::custom)
            })
            .collect::<Result<Vec<f32>, _>>()?;
        let norm = v.iter().map(|p| p * p).sum::<f32>().sqrt();
        if norm > 0.0 {
            v.iter_mut().for_each(|p| *p /= norm);
        }
        Ok(v)
    }
}
