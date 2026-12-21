//! Step 3b: classified glyphs -> notes -> bars, and bars of all pages -> one tab.
//!
//! - Adjacent glyphs on the same string join into numbers ("1"+"0" -> 10, "("+"7"+")"
//!   -> tied 7); notes sharing an x position are played together (an event).
//! - Bars on a page are consecutive: misread bar numbers are fixed by voting on the
//!   offset between read numbers and positions.
//! - Pages are merged by bar number (first reading wins); repeated pages double as a
//!   consistency check, and pages without trustworthy numbers are placed by playing
//!   order and content (see [`merge_bars`]).

use crate::glyphs::{self, Glyph, GlyphKind, NoSeeds};
use crate::image::Bgr;
use crate::learn::Sample;
use crate::model::{
    Bar, Confidence, Digit, Event, Note, NoteConfidence, Rect, Tab, TabBar, TabBlock,
};
use crate::ocr::Ocr;
use crate::strip::{self, StripTab};
use crate::techniques;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Text of a bar's content (what `tab.txt` shows after `bar N: `), techniques left
/// out: pages are matched on their notes (techniques are read less reliably).
pub fn bar_text(bar: &Bar) -> String {
    let mut tab = bar.to_tab();
    for n in tab.events.iter_mut().flat_map(|e| &mut e.notes) {
        n.technique = None;
    }
    tab.content()
}

/// Turn classified glyphs into notes/events per bar (in place).
pub fn build_bars(tab: &mut StripTab) {
    let s = tab.spacing;
    let mut glyphs: Vec<&Glyph> = tab.glyphs.iter().filter(|g| !g.label.is_empty()).collect();
    glyphs.sort_by_key(|g| g.bbox.x); // stable
    // join adjacent glyphs on the same string
    let mut tokens: Vec<Vec<&Glyph>> = vec![];
    for g in glyphs {
        let n = tokens.len();
        let joined = tokens[n.saturating_sub(6)..].iter_mut().rev().find(|tok| {
            let last = tok[tok.len() - 1];
            last.string == g.string && ((g.bbox.x - last.bbox.right()) as f64) < 0.3 * s
        });
        match joined {
            Some(tok) => tok.push(g),
            None => tokens.push(vec![g]),
        }
    }
    let mut notes: Vec<Note> = tokens
        .iter()
        .filter_map(|tok| {
            let text: String = tok.iter().map(|g| g.label.as_str()).collect();
            let digits: String = text.chars().filter(char::is_ascii_digit).collect();
            let fret = digits.parse().ok()?;
            let bbox = Rect::union(tok.iter().map(|g| g.bbox));
            Some(Note {
                fret,
                string: tok[0].string,
                x: bbox.x as f64 + bbox.w as f64 / 2.0,
                tied: text.contains('(') || text.contains(')'),
                bbox,
                confidence: tok.iter().map(|g| g.confidence).fold(1.0, f32::min),
                digits: tok
                    .iter()
                    .filter(|g| g.kind == GlyphKind::Digit)
                    .map(|g| Digit {
                        label: g.label.clone(),
                        feat: g.feat.clone(),
                    })
                    .collect(),
                technique: None,
            })
        })
        .collect();
    // drop the clef/time-signature compartment (narrow and empty)
    tab.bars.retain(|b| {
        (b.x1 - b.x0) as f64 > 5.0 * s
            || notes
                .iter()
                .any(|nt| (b.x0 as f64) < nt.x && nt.x < b.x1 as f64)
    });
    let ranges: Vec<(i32, i32)> = tab.bars.iter().map(|b| (b.x0, b.x1)).collect();
    techniques::detect(tab, &mut notes, &ranges);
    // bars on a page are consecutive: fix misread numbers by voting on the offset
    let offsets: Vec<i64> = tab
        .bars
        .iter()
        .enumerate()
        .filter_map(|(i, b)| b.number.map(|n| n - i as i64))
        .collect();
    if let Some(start) = most_common(&offsets) {
        for (i, b) in tab.bars.iter_mut().enumerate() {
            b.number = Some(start + i as i64);
        }
    }
    for bar in &mut tab.bars {
        bar.events.clear();
        let mut inside: Vec<&Note> = notes
            .iter()
            .filter(|nt| (bar.x0 as f64) < nt.x && nt.x < bar.x1 as f64)
            .collect();
        inside.sort_by(|a, b| a.x.total_cmp(&b.x));
        for nt in inside {
            match bar.events.last_mut() {
                Some(ev) if (ev.x - nt.x).abs() < s * 0.6 => ev.notes.push(nt.clone()),
                _ => bar.events.push(Event {
                    x: nt.x,
                    notes: vec![nt.clone()],
                }),
            }
        }
    }
}

/// Most frequent value (the first one seen wins ties), like `Counter.most_common(1)`.
fn most_common(values: &[i64]) -> Option<i64> {
    let mut counts: Vec<(i64, usize)> = vec![];
    for &v in values {
        match counts.iter_mut().find(|c| c.0 == v) {
            Some(c) => c.1 += 1,
            None => counts.push((v, 1)),
        }
    }
    let mut best: Option<(i64, usize)> = None;
    for c in counts {
        if best.is_none_or(|b| c.1 > b.1) {
            best = Some(c);
        }
    }
    best.map(|b| b.0)
}

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("strip {index}: {source}")]
    Staff {
        index: usize,
        source: crate::geometry::NoStaff,
    },
    #[error(transparent)]
    NoSeeds(#[from] NoSeeds),
}

/// Analyse all strips, classify the digits of all of them together, build bars.
pub fn read_strips(images: &[Bgr], ocr: &dyn Ocr) -> Result<Vec<StripTab>, ReadError> {
    read_strips_learned(images, ocr, &[])
}

/// [`read_strips`], with digit samples learned from manual corrections taking part in
/// the vote (see [`crate::learn`]).
pub fn read_strips_learned(
    images: &[Bgr],
    ocr: &dyn Ocr,
    learned: &[Sample],
) -> Result<Vec<StripTab>, ReadError> {
    let mut tabs = images
        .par_iter()
        .enumerate()
        .map(|(index, im)| {
            strip::analyse_strip(im, ocr).map_err(|source| ReadError::Staff { index, source })
        })
        .collect::<Result<Vec<_>, _>>()?;
    tracing::info!("strips analysed");
    let mut all: Vec<&mut Glyph> = tabs.iter_mut().flat_map(|t| t.glyphs.iter_mut()).collect();
    glyphs::classify_glyphs(&mut all, ocr, 0.75, learned)?;
    for t in &mut tabs {
        build_bars(t);
    }
    Ok(tabs)
}

/// Bars merged over all pages, by number.
pub type Merged = BTreeMap<i64, Bar>;

/// Merge pages by bar number (first reading wins). Repeated pages double as a
/// consistency check: returns (bars, [(bar number, page position) that disagree]).
/// A repeat's play count is how many times the video shows its first bar.
pub fn merge_bars(tabs: &mut [StripTab]) -> (Merged, Vec<(i64, usize)>) {
    let mut merged = Merged::new();
    let mut shown: HashMap<i64, u32> = HashMap::new();
    let mut conflicts = vec![];
    let mut last = 0;
    for (i, tab) in tabs.iter_mut().enumerate() {
        check_numbering(tab, &merged, last);
        if let Some(m) = tab.bars.iter().filter_map(|b| b.number).max() {
            last = m;
        }
        for bar in &tab.bars {
            let Some(n) = bar.number else { continue };
            *shown.entry(n).or_default() += 1;
            match merged.get_mut(&n) {
                None => {
                    merged.insert(n, bar.clone());
                }
                Some(m) if bar_text(m) != bar_text(bar) => conflicts.push((n, i)),
                Some(m) => add_techniques(m, bar),
            }
        }
    }
    let mut start = None;
    for (&n, bar) in merged.iter_mut() {
        if bar.repeat_start {
            start = Some(n);
        }
        if bar.repeat_end {
            bar.repeat_count = start.map_or(2, |s| 2.max(shown.get(&s).copied().unwrap_or(0)));
        }
    }
    (merged, conflicts)
}

/// Techniques seen on another reading of the same bar (same notes), where the first
/// reading has none: a slash or arc can be clearer on one page than on another.
fn add_techniques(first: &mut Bar, other: &Bar) {
    for (ev, oev) in first.events.iter_mut().zip(&other.events) {
        for nt in &mut ev.notes {
            if nt.technique.is_none() {
                nt.technique = oev
                    .notes
                    .iter()
                    .find(|o| (o.string, o.fret) == (nt.string, nt.fret))
                    .and_then(|o| o.technique);
            }
        }
    }
}

/// Fix bar numbers, which are tiny and often misread (57 -> 37, 18 -> 0) or missing.
/// Pages come in playing order, so in order of preference a page:
///  1. continues the previous page (its read numbers say so),
///  2. jumps back to bars whose content matches (a replayed repeat),
///  3. overlaps recent bars with the same content (scrolling tab videos),
///  4. otherwise simply continues the previous page.
fn check_numbering(tab: &mut StripTab, merged: &Merged, last: i64) {
    if tab.bars.is_empty() {
        return;
    }
    let nums: Vec<Option<i64>> = tab.bars.iter().map(|b| b.number).collect();
    let texts: Vec<String> = tab.bars.iter().map(bar_text).collect();
    let matches = |start: i64| {
        texts
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                merged
                    .get(&(start + *i as i64))
                    .is_some_and(|m| &bar_text(m) == *t)
            })
            .count()
    };
    let mut renumber = |start: i64| {
        for (i, b) in tab.bars.iter_mut().enumerate() {
            b.number = Some(start + i as i64);
        }
    };
    if let Some(first) = nums[0] {
        if first == last + 1 || (last == 0 && nums.iter().all(Option::is_some)) {
            return;
        }
        if first <= last && matches(first) * 2 >= nums.len() {
            return;
        }
    }
    let mut start = last;
    while start > 0.max(last - 8) {
        // overlap with the last few bars
        let overlap = texts.len().min((last - start + 1) as usize);
        if overlap > 0
            && matches(start) == overlap
            && texts[..overlap].iter().any(|t| !t.is_empty())
        {
            renumber(start);
            return;
        }
        start -= 1;
    }
    renumber(last + 1);
}

/// The tab: one block of bars per video page, each bar only once, `== Section`
/// headings from the video labels (unlabelled pages continue the current section).
pub fn format_tab(bars: &Merged, tabs: &[StripTab], labels: &[String]) -> Tab {
    let mut tab = Tab::default();
    let mut seen: HashSet<i64> = HashSet::new();
    let mut section: Option<&str> = None;
    for (st, label) in tabs.iter().zip(labels) {
        let nums: Vec<i64> = st
            .bars
            .iter()
            .filter_map(|b| b.number)
            .filter(|n| bars.contains_key(n) && !seen.contains(n))
            .collect();
        if nums.is_empty() {
            continue;
        }
        seen.extend(&nums);
        let heading = if !label.is_empty() && Some(label.as_str()) != section {
            section = Some(label);
            Some(label.clone())
        } else {
            None
        };
        let bars = nums
            .iter()
            .map(|n| TabBar {
                number: *n,
                ..bars[n].to_tab()
            })
            .collect();
        tab.blocks.push(TabBlock { heading, bars });
    }
    tab
}

/// Per-note confidence of a tab made by [`format_tab`] from `bars`, in `tab.txt`
/// order (`confidence.json`).
pub fn note_confidences(bars: &Merged, tab: &Tab) -> Confidence {
    let mut notes = vec![];
    for tab_bar in tab.blocks.iter().flat_map(|b| &b.bars) {
        let Some(bar) = bars.get(&tab_bar.number) else {
            continue;
        };
        for (e, ev) in bar.events.iter().enumerate() {
            for (k, nt) in ev.tab_order().into_iter().enumerate() {
                notes.push(NoteConfidence {
                    bar: tab_bar.number,
                    event: e,
                    note: k,
                    fret: nt.fret,
                    string: nt.string,
                    // two decimals are plenty
                    confidence: (nt.confidence * 100.0).round() / 100.0,
                    page: None,
                    bbox: None,
                    checked: false,
                });
            }
        }
    }
    Confidence {
        threshold: glyphs::UNCERTAIN_BELOW,
        notes,
    }
}

/// Where each note of `conf` was read, for the review mode: the page it was merged from
/// (the first of `tabs`, after [`merge_bars`], showing its bar; `pages[i]` is the page
/// index of `tabs[i]`) and its box on that strip, as fractions of the strip size.
pub fn locate_notes(conf: &mut Confidence, tabs: &[StripTab], pages: &[usize]) {
    let mut first: HashMap<i64, (usize, &Bar)> = HashMap::new();
    for (i, tab) in tabs.iter().enumerate() {
        for bar in &tab.bars {
            if let Some(n) = bar.number {
                first.entry(n).or_insert((i, bar));
            }
        }
    }
    for nc in &mut conf.notes {
        let Some(&(i, bar)) = first.get(&nc.bar) else {
            continue;
        };
        let note = bar
            .events
            .get(nc.event)
            .and_then(|ev| ev.tab_order().get(nc.note).copied());
        let (Some(note), Some(&page)) = (note, pages.get(i)) else {
            continue;
        };
        if (note.fret, note.string) != (nc.fret, nc.string) {
            continue;
        }
        let (w, h) = (tabs[i].image.w as f32, tabs[i].image.h as f32);
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        let b = note.bbox;
        // four decimals: well under a pixel
        let f = |v: i32, d: f32| (v as f32 / d * 1e4).round() / 1e4;
        nc.page = Some(page);
        nc.bbox = Some([f(b.x, w), f(b.y, h), f(b.w, w), f(b.h, h)]);
    }
}
