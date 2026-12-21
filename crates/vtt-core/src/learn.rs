//! Learning from manual corrections: when a note read by the OCR is fixed by hand in
//! `tab.txt`, the glyphs of that note (their appearance vectors, see
//! [`crate::glyphs::feature`]) are kept with the corrected digits as labelled samples,
//! which then join the kNN digit vote of later runs (on any video: a sample only
//! counts for glyphs it is among the nearest references of, i.e. the same font).
//!
//! - Each run writes the glyphs behind every note of `tab.txt` to
//!   `<song>/ocr/digits.json` ([`NoteDigits`], same note positions as
//!   `confidence.json`).
//! - [`learn`] compares a tab text with them (on each save from the editor, on
//!   restores, and before a re-run overwrites a possibly hand-edited `tab.txt`) and
//!   updates the sample store, `<work>/glyph-samples.json` ([`STORE`]), shared by all
//!   songs.
//!
//! A note is only compared when its bar still has the same number of events, its
//! event the same number of notes and the note the same string (otherwise notes were
//! added or removed and positions don't line up), and when the corrected fret has as
//! many digits as were read (each digit glyph gets one digit). A sample is keyed by the
//! run and position of its glyph: correcting it again replaces it, setting the note
//! back to what was read removes it. At most [`MAX_SAMPLES`] are kept (oldest dropped).

use crate::bars::Merged;
use crate::model::{Digit, Tab};
use crate::tabtext;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

/// The sample store, in the work directory.
pub const STORE: &str = "glyph-samples.json";
/// The glyphs of each note of a run, in the song directory.
pub const DIGITS: &str = "ocr/digits.json";
/// Maximum number of samples kept.
pub const MAX_SAMPLES: usize = 5000;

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

#[derive(Debug, Default, Serialize, Deserialize)]
struct Store {
    samples: Vec<Sample>,
}

/// `digits.json`: the glyphs behind the notes of a run's `tab.txt`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct NoteDigits {
    /// Identifies the run (Unix milliseconds).
    pub run: u64,
    pub notes: Vec<NoteGlyphs>,
}

/// A note as read, located like in `confidence.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteGlyphs {
    pub bar: i64,
    pub event: usize,
    pub note: usize,
    pub string: u8,
    pub fret: u32,
    pub digits: Vec<DigitGlyph>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DigitGlyph {
    pub label: String,
    #[serde(with = "feat_hex")]
    pub feat: Vec<f32>,
}

impl From<&Digit> for DigitGlyph {
    fn from(d: &Digit) -> Self {
        Self {
            label: d.label.clone(),
            feat: d.feat.clone(),
        }
    }
}

/// What [`learn`] changed in the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Learned {
    /// Samples added or relabelled.
    pub added: usize,
    /// Samples dropped (notes set back to what was read).
    pub removed: usize,
}

/// The glyphs of every note of a tab made by [`crate::bars::format_tab`] from `bars`,
/// in `tab.txt` order (like [`crate::bars::note_confidences`]).
pub fn note_digits(bars: &Merged, tab: &Tab, run: u64) -> NoteDigits {
    let mut notes = vec![];
    for tab_bar in tab.blocks.iter().flat_map(|b| &b.bars) {
        let Some(bar) = bars.get(&tab_bar.number) else {
            continue;
        };
        for (e, ev) in bar.events.iter().enumerate() {
            for (k, nt) in ev.tab_order().into_iter().enumerate() {
                notes.push(NoteGlyphs {
                    bar: tab_bar.number,
                    event: e,
                    note: k,
                    string: nt.string,
                    fret: nt.fret,
                    digits: nt.digits.iter().map(DigitGlyph::from).collect(),
                });
            }
        }
    }
    NoteDigits { run, notes }
}

/// Write `digits.json` of a song.
pub fn save_digits(song_dir: &Path, digits: &NoteDigits) -> std::io::Result<()> {
    let path = song_dir.join(DIGITS);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_string(digits)?)
}

/// The learned samples of a work directory (none when there is no store yet).
pub fn load(work: &Path) -> Vec<Sample> {
    let path = work.join(STORE);
    match std::fs::read_to_string(&path) {
        Ok(s) => match serde_json::from_str::<Store>(&s) {
            Ok(store) => store.samples,
            Err(e) => {
                tracing::warn!("ignoring {}: {e}", path.display());
                vec![]
            }
        },
        Err(_) => vec![],
    }
}

fn save(work: &Path, samples: Vec<Sample>) -> std::io::Result<()> {
    let tmp = work.join(format!("{STORE}.tmp"));
    std::fs::write(&tmp, serde_json::to_string(&Store { samples })?)?;
    std::fs::rename(tmp, work.join(STORE))
}

/// Serialises updates of the store (editor saves and pipeline runs).
static LOCK: Mutex<()> = Mutex::new(());

/// Learn the corrections `text` makes to the notes read in `song_dir` (needs its
/// `digits.json`; nothing to learn without it or when `text` doesn't parse), updating
/// the store of `work`.
pub fn learn(work: &Path, song_dir: &Path, text: &str) -> std::io::Result<Learned> {
    let Ok(digits) = std::fs::read_to_string(song_dir.join(DIGITS)) else {
        return Ok(Learned::default());
    };
    let Ok(digits) = serde_json::from_str::<NoteDigits>(&digits) else {
        return Ok(Learned::default());
    };
    let Ok(tab) = tabtext::parse(text) else {
        return Ok(Learned::default());
    };
    let song = song_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let channel = crate::pipeline::load_meta(song_dir).channel;
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut samples = load(work);
    let learned = apply(&mut samples, &digits, &tab, &song, &channel, unix_now());
    if learned != Learned::default() {
        save(work, samples)?;
    }
    Ok(learned)
}

/// Update `samples` with the corrections `tab` makes to the notes of `digits`.
pub fn apply(
    samples: &mut Vec<Sample>,
    digits: &NoteDigits,
    tab: &Tab,
    song: &str,
    channel: &str,
    now: u64,
) -> Learned {
    let mut learned = Learned::default();
    // shape of each bar as read: number of events, and of notes per event
    let mut shape: HashMap<i64, Vec<usize>> = HashMap::new();
    for n in &digits.notes {
        let events = shape.entry(n.bar).or_default();
        if events.len() <= n.event {
            events.resize(n.event + 1, 0);
        }
        events[n.event] = events[n.event].max(n.note + 1);
    }
    let mut edited = HashMap::new();
    for bar in tab.blocks.iter().flat_map(|b| &b.bars) {
        edited.entry(bar.number).or_insert(bar);
    }
    for n in &digits.notes {
        let Some(bar) = edited.get(&n.bar) else {
            continue;
        };
        let read_shape = &shape[&n.bar];
        if bar.events.len() != read_shape.len() {
            continue;
        }
        let event = &bar.events[n.event];
        if event.notes.len() != read_shape[n.event] {
            continue;
        }
        let note = &event.notes[n.note];
        let fret = note.fret.to_string();
        // (a dead note has no digits to learn)
        if note.dead || note.string != n.string || fret.chars().count() != n.digits.len() {
            continue;
        }
        for (i, (glyph, c)) in n.digits.iter().zip(fret.chars()).enumerate() {
            let key = format!("{}:{}.{}.{}.{i}", digits.run, n.bar, n.event, n.note);
            let label = c.to_string();
            let existing = samples.iter().position(|s| s.song == song && s.key == key);
            if label != glyph.label {
                let sample = Sample {
                    label,
                    feat: glyph.feat.clone(),
                    song: song.to_string(),
                    channel: channel.to_string(),
                    key,
                    time: now,
                };
                match existing {
                    Some(k) if samples[k].label == sample.label => {}
                    Some(k) => {
                        samples[k] = sample;
                        learned.added += 1;
                    }
                    None => {
                        samples.push(sample);
                        learned.added += 1;
                    }
                }
            } else if let Some(k) = existing
                && samples[k].label != label
            {
                samples.remove(k);
                learned.removed += 1;
            }
        }
    }
    if samples.len() > MAX_SAMPLES {
        samples.sort_by_key(|s| s.time); // stable: insertion order among equals
        let excess = samples.len() - MAX_SAMPLES;
        samples.drain(..excess);
        learned.removed += excess;
    }
    learned
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Appearance vectors as hex bytes (scaled to the largest value, renormalised on
/// load): a fifth of the size of a JSON float array, and plenty precise for the vote.
mod feat_hex {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn feat(seed: f32) -> Vec<f32> {
        let v: Vec<f32> = (0..8)
            .map(|i| ((i as f32 + seed) * 0.7).sin().abs())
            .collect();
        let n = v.iter().map(|p| p * p).sum::<f32>().sqrt();
        v.into_iter().map(|p| p / n).collect()
    }

    fn glyph(label: &str, seed: f32) -> DigitGlyph {
        DigitGlyph {
            label: label.into(),
            feat: feat(seed),
        }
    }

    /// Read: bar 1: (6/4 0/3) 12/2, bar 2: 5/1
    fn digits() -> NoteDigits {
        let note = |bar, event, note, string, fret, digits| NoteGlyphs {
            bar,
            event,
            note,
            string,
            fret,
            digits,
        };
        NoteDigits {
            run: 7,
            notes: vec![
                note(1, 0, 0, 4, 6, vec![glyph("6", 1.0)]),
                note(1, 0, 1, 3, 0, vec![glyph("0", 2.0)]),
                note(1, 1, 0, 2, 12, vec![glyph("1", 3.0), glyph("2", 4.0)]),
                note(2, 0, 0, 1, 5, vec![glyph("5", 5.0)]),
            ],
        }
    }

    fn apply_text(samples: &mut Vec<Sample>, text: &str) -> Learned {
        let tab = tabtext::parse(text).unwrap();
        apply(samples, &digits(), &tab, "song", "chan", 100)
    }

    fn labels(samples: &[Sample]) -> Vec<(&str, &str)> {
        samples
            .iter()
            .map(|s| (s.key.as_str(), s.label.as_str()))
            .collect()
    }

    #[test]
    fn learns_changed_digits_only() {
        let mut s = vec![];
        let l = apply_text(&mut s, "bar 1: (6/4 0/3) 12/2\nbar 2: 5/1\n");
        assert_eq!((l, s.len()), (Learned::default(), 0));
        // 6 -> 0 and 12 -> 17: one sample each, for the glyph that changed
        let l = apply_text(&mut s, "bar 1: (0/4 0/3) 17/2\nbar 2: 5/1\n");
        assert_eq!(
            l,
            Learned {
                added: 2,
                removed: 0
            }
        );
        assert_eq!(labels(&s), [("7:1.0.0.0", "0"), ("7:1.1.0.1", "7")]);
        assert_eq!(s[0].feat, feat(1.0));
        assert_eq!(
            (s[0].song.as_str(), s[0].channel.as_str()),
            ("song", "chan")
        );
        // saving the same text again changes nothing
        let l = apply_text(&mut s, "bar 1: (0/4 0/3) 17/2\nbar 2: 5/1\n");
        assert_eq!(l, Learned::default());
        // corrected again: relabelled; set back: removed
        let l = apply_text(&mut s, "bar 1: (8/4 0/3) 12/2\nbar 2: 5/1\n");
        assert_eq!(
            l,
            Learned {
                added: 1,
                removed: 1
            }
        );
        assert_eq!(labels(&s), [("7:1.0.0.0", "8")]);
    }

    #[test]
    fn skips_notes_that_moved() {
        for (text, want) in [
            // event added before: bar 1 skipped, bar 2 still compared
            (
                "bar 1: 0/5 (0/4 0/3) 17/2\nbar 2: 9/1\n",
                vec![("7:2.0.0.0", "9")],
            ),
            // note added to the event
            ("bar 1: (0/4 0/3 1/2) 12/2\nbar 2: 5/1\n", vec![]),
            // other string; fewer digits than read
            ("bar 1: (0/5 0/3) 7/2\nbar 2: 5/1\n", vec![]),
            // bar renumbered
            ("bar 2: 5/1\nbar 3: (0/4 0/3) 17/2\n", vec![]),
        ] {
            let mut s = vec![];
            apply_text(&mut s, text);
            assert_eq!(labels(&s), want, "{text}");
        }
    }

    #[test]
    fn keeps_other_songs_samples_and_caps_the_store() {
        let mut s: Vec<Sample> = (0..MAX_SAMPLES)
            .map(|i| Sample {
                label: "3".into(),
                feat: feat(0.0),
                song: "other".into(),
                channel: String::new(),
                key: format!("7:1.0.0.{i}"),
                time: 0,
            })
            .collect();
        let l = apply_text(&mut s, "bar 1: (0/4 0/3) 12/2\nbar 2: 5/1\n");
        assert_eq!(
            l,
            Learned {
                added: 1,
                removed: 1
            }
        );
        assert_eq!(s.len(), MAX_SAMPLES);
        assert_eq!(s[0].key, "7:1.0.0.1"); // the oldest went
        assert_eq!(s.last().unwrap().song, "song");
    }

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn store_round_trips_on_disk() {
        let work = Tmp(std::env::temp_dir().join(format!("vtt-learn-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(&work.0);
        let song = work.0.join("abc");
        std::fs::create_dir_all(&song).unwrap();
        // no digits.json yet: nothing to learn
        let l = learn(&work.0, &song, "bar 1: (0/4 0/3) 12/2\n").unwrap();
        assert_eq!(l, Learned::default());
        assert!(load(&work.0).is_empty());
        save_digits(&song, &digits()).unwrap();
        let l = learn(&work.0, &song, "bar 1: (0/4 0/3) 12/2\nbar 2: 5/1\n").unwrap();
        assert_eq!(
            l,
            Learned {
                added: 1,
                removed: 0
            }
        );
        let samples = load(&work.0);
        assert_eq!(labels(&samples), [("7:1.0.0.0", "0")]);
        assert_eq!(samples[0].song, "abc");
        // quantised to bytes, renormalised: still the same glyph
        let sim: f32 = samples[0]
            .feat
            .iter()
            .zip(feat(1.0))
            .map(|(a, b)| a * b)
            .sum();
        assert!(sim > 0.9999, "{sim}");
        let l = learn(&work.0, &song, "bar 1: (6/4 0/3) 12/2\nbar 2: 5/1\n").unwrap();
        assert_eq!(
            l,
            Learned {
                added: 0,
                removed: 1
            }
        );
        assert!(load(&work.0).is_empty());
    }
}
