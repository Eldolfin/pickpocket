//! Score following: each note of the tab on the attack in the audio that plays its
//! pitch. The tab gives the order of the notes, their pitches and how far apart they
//! are on the strip; the audio's onsets ([`crate::onsets`]) say when something was
//! plucked and which pitches came in with it. A dynamic programming search finds the
//! attacks, in order, that best match the pitches while keeping a steady tempo.

use crate::onsets::Onsets;
use crate::{BarInfos, BarTiming, Playing, Refined, Timings, VERSION, median, round2};

/// Attacks before an onset looked at for the previous note.
const LOOK_BACK: usize = 60;
/// Two notes are at least this far apart (s).
const MIN_GAP: f64 = 0.07;
/// Cost of playing a note at another tempo (per squared log ratio, capped).
const TEMPO_COST: f64 = 1.2;
const TEMPO_CAP: f64 = 2.5;
/// Cost per second of a long wait between two notes.
const WAIT_COST: f64 = 0.05;
/// A note can be this far from when its page was shown for free (s), then it costs.
const PAGE_SLACK: f64 = 6.0;
const PAGE_COST: f64 = 0.2;
/// A note's pitches are heard on its attack above this (1: a clear note).
const HEARD: f32 = 0.3;
/// Below this share of notes heard, the audio isn't this tab being played.
const MIN_HEARD: f64 = 0.6;
/// A bar's width on the strip when unknown.
const BAR_WIDTH: f64 = 0.25;

/// A plucked note (or chord) to find in the audio.
struct Note {
    /// (playing, event in its bar)
    at: (usize, usize),
    midi: Vec<u8>,
    /// Position along the strips, in strip widths from the song's start.
    u: f64,
    /// When the image showed its bar.
    shown: f64,
}

fn notes(plays: &[Playing], infos: &BarInfos, open: [u8; 6]) -> Vec<Note> {
    let mut out = vec![];
    let mut offset = 0.0;
    for (k, p) in plays.iter().enumerate() {
        let width = if p.width > 0.0 { p.width } else { BAR_WIDTH };
        if let Some(info) = infos.get(&p.bar) {
            for (i, frets) in info.frets.iter().enumerate() {
                if frets.is_empty() {
                    continue;
                }
                let midi = frets
                    .iter()
                    .map(|&(string, fret)| {
                        open[(string.clamp(1, 6) - 1) as usize].saturating_add(fret.min(36) as u8)
                    })
                    .collect();
                out.push(Note {
                    at: (k, i),
                    midi,
                    u: offset + width * p.x.get(i).copied().unwrap_or(0.0),
                    shown: p.start,
                });
            }
        }
        offset += width;
    }
    out
}

/// The attack of each note (indexes into the onsets), at `tempo` seconds per strip
/// width. `heard[i][j]`: how well onset `j` sounds like note `i`.
fn search(notes: &[Note], onsets: &[[f64; 2]], heard: &[Vec<f32>], tempo: f64) -> Vec<usize> {
    let (n, m) = (notes.len(), onsets.len());
    let score = |i: usize, j: usize| {
        let late = ((onsets[j][0] - notes[i].shown).abs() - PAGE_SLACK).max(0.0);
        2.0 * heard[i][j] as f64 + onsets[j][1] - PAGE_COST * late
    };
    let mut best: Vec<f64> = (0..m).map(|j| score(0, j) - 0.01 * onsets[j][0]).collect();
    let mut back = vec![vec![0usize; m]; n];
    for i in 1..n {
        let expected = ((notes[i].u - notes[i - 1].u).max(0.02) * tempo).max(MIN_GAP);
        let mut next = vec![f64::NEG_INFINITY; m];
        for j in i..m {
            for k in j.saturating_sub(LOOK_BACK)..j {
                let gap = onsets[j][0] - onsets[k][0];
                if gap < MIN_GAP {
                    continue;
                }
                let r = (gap / expected).ln();
                let v = best[k] - TEMPO_COST * (r * r).min(TEMPO_CAP) - WAIT_COST * gap;
                if v > next[j] {
                    next[j] = v;
                    back[i][j] = k;
                }
            }
            next[j] += score(i, j);
        }
        best = next;
    }
    let mut j = (0..m)
        .max_by(|&a, &b| best[a].total_cmp(&best[b]))
        .unwrap_or(0);
    let mut path = vec![j; n];
    for i in (1..n).rev() {
        j = back[i][j];
        path[i - 1] = j;
    }
    path
}

/// The timings of `plays` from the audio, or `None` when it doesn't follow the tab.
pub(crate) fn timings(
    plays: &[Playing],
    infos: &BarInfos,
    onsets: &Onsets,
    open: [u8; 6],
) -> Option<(Timings, Refined)> {
    let notes = notes(plays, infos, open);
    let times = &onsets.onsets;
    if notes.len() < 8 || times.len() < notes.len() || onsets.pitches.len() != times.len() {
        return None;
    }
    let heard: Vec<Vec<f32>> = notes
        .iter()
        .map(|n| (0..times.len()).map(|j| onsets.heard(j, &n.midi)).collect())
        .collect();
    let span = notes[notes.len() - 1].u - notes[0].u;
    let mut tempo = (notes[notes.len() - 1].shown - notes[0].shown) / span.max(0.1);
    tempo = tempo.clamp(0.5, 60.0);
    let mut path = vec![];
    // the tempo found by a pass is the next one's
    for _ in 0..4 {
        path = search(&notes, times, &heard, tempo);
        let mut rates: Vec<f64> = (1..notes.len())
            .map(|i| {
                let dx = (notes[i].u - notes[i - 1].u).max(0.02);
                (times[path[i]][0] - times[path[i - 1]][0]) / dx
            })
            .collect();
        tempo = median(&mut rates)?;
    }
    let matched = path
        .iter()
        .enumerate()
        .filter(|&(i, &j)| heard[i][j] >= HEARD)
        .count();
    if (matched as f64) < MIN_HEARD * notes.len() as f64 {
        return None;
    }

    // (playing, its events' times)
    let mut found: Vec<(usize, Vec<Option<f64>>)> = vec![];
    for (note, &j) in notes.iter().zip(&path) {
        let (k, event) = note.at;
        if found.last().is_none_or(|f| f.0 != k) {
            found.push((k, vec![None; infos[&plays[k].bar].frets.len()]));
        }
        if let Some(f) = found.last_mut() {
            f.1[event] = Some(times[j][0]);
        }
    }
    let firsts: Vec<f64> = found
        .iter()
        .map(|f| f.1.iter().flatten().copied().next().unwrap_or(0.0))
        .collect();
    let mut lengths: Vec<f64> = firsts.windows(2).map(|w| w[1] - w[0]).collect();
    let length = median(&mut lengths).unwrap_or(2.0);
    let mut bars = vec![];
    for (b, (k, events)) in found.iter().enumerate() {
        let p = &plays[*k];
        let next = firsts.get(b + 1).copied();
        // tied notes aren't plucked: they start evenly up to the next plucked one
        let mut out = vec![0.0; events.len()];
        let mut i = 0;
        let mut last = firsts[b];
        while i < events.len() {
            if let Some(t) = events[i] {
                out[i] = t;
                last = t;
                i += 1;
                continue;
            }
            let j = (i..events.len())
                .find(|&j| events[j].is_some())
                .unwrap_or(events.len());
            let to = events
                .get(j)
                .copied()
                .flatten()
                .or(next)
                .unwrap_or(last + 0.5);
            for (n, t) in out[i..j].iter_mut().enumerate() {
                *t = last + (to - last) * (n + 1) as f64 / (j - i + 1) as f64;
            }
            i = j;
        }
        let end = match next {
            Some(next) if next - last < 2.0 * length => next,
            _ => last + length / events.len().max(1) as f64,
        };
        bars.push(BarTiming {
            bar: p.bar,
            start: round2(out.first().copied().unwrap_or(firsts[b])),
            end: round2(end),
            page: p.page,
            notes: out.into_iter().map(round2).collect(),
        });
    }
    let refined = Refined {
        audio: true,
        matched,
        notes: notes.len(),
        bars: bars.len(),
        total: plays.len(),
        bar_duration: round2(length),
    };
    Some((
        Timings {
            version: VERSION,
            bars,
        },
        refined,
    ))
}
