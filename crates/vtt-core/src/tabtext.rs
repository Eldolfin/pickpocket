//! The `tab.txt` format: parser and printer (they round-trip).
//!
//! ```text
//! == Intro
//! bar   1: |: @G 5/4 7/3 (3/6 0/2) 8/1
//! bar   2: (7)/3 0/3 :|x2
//!
//! bar   3: ...
//! ```
//!
//! `== Section` headings, then one line per bar `bar N: <events>`, a blank line between
//! video pages (each becomes one tab line). An event is `fret/string` (string 1 = high
//! e), `(f/s f/s ...)` for notes played together, `(f)/s` for a tied note, `@Chord `
//! before the event where a chord name starts. A bar starting a repeat begins with
//! `|:`, one ending it ends with `:|xN`. A note can end with a technique linking it to
//! the next note on its string, as in fretwork: `1/3s 4/3` (slide), `1/3S 4/3` (shift
//! slide), `1/3h 4/3` (hammer-on), `4/3p 1/3` (pull-off). A dead (muted) note is
//! written `x/5`, as in fretwork.

use crate::model::{Tab, TabBar, TabBlock, TabEvent, TabNote, Technique};
use std::fmt;

impl fmt::Display for TabNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.dead {
            write!(f, "x/{}", self.string)?;
        } else if self.tied {
            write!(f, "({})/{}", self.fret, self.string)?;
        } else {
            write!(f, "{}/{}", self.fret, self.string)?;
        }
        if let Some(t) = self.technique {
            f.write_str(t.suffix())?;
        }
        Ok(())
    }
}

impl fmt::Display for TabEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(chord) = &self.chord {
            write!(f, "@{chord} ")?;
        }
        match self.notes.as_slice() {
            [one] => write!(f, "{one}"),
            notes => {
                f.write_str("(")?;
                for (i, n) in notes.iter().enumerate() {
                    if i > 0 {
                        f.write_str(" ")?;
                    }
                    write!(f, "{n}")?;
                }
                f.write_str(")")
            }
        }
    }
}

impl TabBar {
    /// The bar's content (what follows `bar N: `).
    pub fn content(&self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(self.events.len() + 2);
        if self.repeat_start {
            parts.push("|:".into());
        }
        parts.extend(self.events.iter().map(ToString::to_string));
        if let Some(n) = self.repeat_end {
            parts.push(format!(":|x{n}"));
        }
        parts.join(" ")
    }
}

impl fmt::Display for TabBar {
    /// A full `bar N: ...` line (without newline).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bar {:>3}: {}", self.number, self.content())
    }
}

impl fmt::Display for Tab {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for block in &self.blocks {
            // blocks are separated by a blank line; a heading follows it directly
            if !first {
                f.write_str("\n")?;
            }
            first = false;
            if let Some(h) = &block.heading {
                writeln!(f, "== {h}")?;
            }
            for bar in &block.bars {
                writeln!(f, "{bar}")?;
            }
        }
        Ok(())
    }
}

/// A syntax error in tab text, with its 1-based line number.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("line {line}: {message}")]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

/// Parse tab text. Strict about bar contents (unlike the lenient Typst conversion in
/// [`crate::typst`], which works on the raw bar strings).
pub fn parse(text: &str) -> Result<Tab, ParseError> {
    let mut tab = Tab::default();
    let mut open = false; // whether bars go to the last block
    for (i, raw) in text.lines().enumerate() {
        let err = |message: String| ParseError {
            line: i + 1,
            message,
        };
        let line = raw.trim();
        if let Some(h) = line.strip_prefix("==") {
            tab.blocks.push(TabBlock {
                heading: Some(h.trim_start_matches(['=', ' ']).trim().to_string()),
                bars: vec![],
            });
            open = true;
        } else if line.is_empty() {
            open = false;
        } else if let Some(rest) = line.strip_prefix("bar") {
            let (num, content) = rest
                .split_once(':')
                .ok_or_else(|| err("expected `bar N: ...`".into()))?;
            let number = num
                .trim()
                .parse()
                .map_err(|_| err(format!("bad bar number {num:?}")))?;
            let mut bar = parse_bar(content.trim()).map_err(err)?;
            bar.number = number;
            if !open {
                tab.blocks.push(TabBlock::default());
                open = true;
            }
            tab.blocks.last_mut().expect("block").bars.push(bar);
        } else {
            return Err(err(format!("unexpected line {line:?}")));
        }
    }
    Ok(tab)
}

/// Parse a bar's content (`|: @G 5/4 (3/6 0/2) :|x2`). The number is left at 0.
pub fn parse_bar(content: &str) -> Result<TabBar, String> {
    let mut bar = TabBar::default();
    let tokens = Tokens(content);
    let mut chord = None;
    for tok in tokens {
        if bar.repeat_end.is_some() {
            return Err(format!("{tok:?} after the end of a repeat"));
        }
        if tok == "|:" {
            if bar.repeat_start || !bar.events.is_empty() || chord.is_some() {
                return Err("`|:` must start the bar".into());
            }
            bar.repeat_start = true;
        } else if let Some(n) = tok.strip_prefix(":|x") {
            bar.repeat_end = Some(n.parse().map_err(|_| format!("bad repeat {tok:?}"))?);
        } else if let Some(name) = tok.strip_prefix('@') {
            if name.is_empty() || chord.is_some() {
                return Err(format!("bad chord {tok:?}"));
            }
            chord = Some(name.to_string());
        } else if let Some(group) = tok.strip_prefix('(').and_then(|t| t.strip_suffix(')'))
            && group.contains(' ')
        {
            let notes = group.split(' ').map(parse_note).collect::<Result<_, _>>()?;
            bar.events.push(TabEvent {
                chord: chord.take(),
                notes,
            });
        } else {
            bar.events.push(TabEvent {
                chord: chord.take(),
                notes: vec![parse_note(tok)?],
            });
        }
    }
    if chord.is_some() {
        return Err("chord name without a note".into());
    }
    Ok(bar)
}

fn parse_note(s: &str) -> Result<TabNote, String> {
    let bad = || format!("bad note {s:?}");
    let (fret, string) = s.split_once('/').ok_or_else(bad)?;
    let (fret, tied) = match fret.strip_prefix('(').and_then(|f| f.strip_suffix(')')) {
        Some(f) => (f, true),
        None => (fret, false),
    };
    let digits = string
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(string.len());
    let (string, suffix) = string.split_at(digits);
    let technique = match suffix {
        "" => None,
        s => Some(Technique::from_suffix(s).ok_or_else(|| {
            format!("unknown technique {s:?} (s: slide, S: shift slide, h: hammer-on, p: pull-off)")
        })?),
    };
    let dead = fret == "x";
    if dead && tied {
        return Err(format!("a dead note can't be tied: {s:?}"));
    }
    if dead && technique.is_some() {
        return Err(format!("a dead note can't slide, hammer or pull: {s:?}"));
    }
    Ok(TabNote {
        fret: if dead {
            0
        } else {
            fret.parse().map_err(|_| bad())?
        },
        string: string.parse().map_err(|_| bad())?,
        tied,
        dead,
        technique,
    })
}

/// Splits bar content into tokens: words, except that a parenthesised chord group
/// `(3/6 0/2)` (which contains spaces) is one token.
struct Tokens<'a>(&'a str);

impl<'a> Iterator for Tokens<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let s = self.0.trim_start();
        if s.is_empty() {
            return None;
        }
        let end = if s.starts_with('(') && !is_tied_note(s) {
            matching_paren(s).map_or(s.len(), |i| i + 1)
        } else {
            s.find(' ').unwrap_or(s.len())
        };
        self.0 = &s[end..];
        Some(&s[..end])
    }
}

/// Index of the `)` closing the `(` at the start of `s`.
fn matching_paren(s: &str) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// `(7)/3 ...`: a tied single note rather than a chord group.
fn is_tied_note(s: &str) -> bool {
    let word = s.split(' ').next().unwrap_or("");
    word.find(')').is_some_and(|i| {
        word[i + 1..].starts_with('/') && word[1..i].bytes().all(|b| b.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let text = "== Intro\nbar   1: |: @G 5/4 7/3 (3/6 0/2)\nbar   2: (7)/3 ((7)/3 0/2) :|x3\n\nbar   3: \n\n== Verse 1\nbar  10: @D/F# 2/6\n";
        let tab = parse(text).unwrap();
        assert_eq!(tab.blocks.len(), 3);
        assert!(tab.blocks[0].bars[1].events[1].notes[0].tied);
        assert_eq!(tab.to_string(), text);
    }

    #[test]
    fn techniques() {
        let text = "bar   1: 1/3s 4/3 1/3S 4/3 (1/3h 0/1) 4/3p (1)/3\n";
        let tab = parse(text).unwrap();
        let ev = &tab.blocks[0].bars[0].events;
        assert_eq!(ev[0].notes[0].technique, Some(Technique::Slide));
        assert_eq!(ev[1].notes[0].technique, None);
        assert_eq!(ev[2].notes[0].technique, Some(Technique::ShiftSlide));
        assert_eq!(ev[4].notes[0].technique, Some(Technique::Hammer));
        assert_eq!(ev[4].notes[1].technique, None);
        assert_eq!(ev[5].notes[0].technique, Some(Technique::Pull));
        assert!(ev[6].notes[0].tied);
        assert_eq!(tab.to_string(), text);
        // a tied note can carry one too
        let bar = parse_bar("(4)/3h 6/3").unwrap();
        assert!(bar.events[0].notes[0].tied);
        assert_eq!(bar.events[0].notes[0].technique, Some(Technique::Hammer));
        assert_eq!(bar.content(), "(4)/3h 6/3");
        assert!(parse_bar("1/3x").is_err());
        assert!(parse_bar("1/3hh").is_err());
        assert!(parse_bar("1/s").is_err());
    }

    #[test]
    fn dead_notes() {
        let text = "bar   1: (0/5 x/4 x/3) x/6 (x)/2 0/5\n";
        assert!(parse(text).is_err()); // can't be tied
        let text = "bar   1: (0/5 x/4 x/3) x/6 1/3h 3/3 0/5\n";
        let tab = parse(text).unwrap();
        let ev = &tab.blocks[0].bars[0].events;
        assert!(!ev[0].notes[0].dead);
        assert!(ev[0].notes[1].dead && ev[0].notes[2].dead);
        assert_eq!((ev[0].notes[1].fret, ev[0].notes[1].string), (0, 4));
        assert!(ev[1].notes[0].dead);
        assert_eq!(ev[1].notes[0].string, 6);
        assert!(!ev[2].notes[0].dead);
        assert_eq!(tab.to_string(), text);
        assert!(parse_bar("x/3h 4/3").is_err());
        assert!(parse_bar("X/3").is_err());
        assert!(parse_bar("x/").is_err());
        assert!(parse_bar("xx/3").is_err());
    }

    #[test]
    fn errors() {
        assert!(parse("bar 1: 5/4 ))").is_err());
        assert!(parse("bar x: 5/4").is_err());
        assert!(parse_bar("@G").is_err());
    }
}
