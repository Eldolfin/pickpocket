//! Step 4: tab text (`tab.txt`) -> Typst source using the
//! [fretwork](https://typst.app/universe/package/fretwork) package, in the same layout
//! as the hand-written ukulele tabs: one `== Section` + `#tab(...)` per section, one tab
//! line per video page, `|:` / `:|xN` repeats, `@Chord` names.
//!
//! The conversion works on the raw bar strings (not on the parsed [`crate::model::Tab`])
//! so that hand-edited text with things the parser doesn't know still goes through to
//! Typst, which reports the errors.
//!
//! Compiling to PDF/SVG happens in-process with the `typst` crate (feature
//! `embedded-typst`, on by default) against a vendored copy of fretwork, so neither a
//! typst install nor network access is needed. Without the feature, the `typst` CLI is
//! used.

use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const HEADER: &str = "#import \"@preview/fretwork:0.2.0\": *\n";
/// Helpers defined at the top of every sheet: boxed rehearsal marks for the sections
/// and the time signature / tuning / capo line under the title.
const PREAMBLE: &str = r#"// section labels as boxed rehearsal marks
#let rehearsal(name) = block(above: 6mm, below: 3mm, sticky: true, box(stroke: 0.8pt, inset: (x: 4pt, y: 3pt), text(size: 10pt, weight: 700, name)))
// time signature, tuning and capo under the title
#let sheet-info(info, capo: none) = block(below: 4mm, {
  text(size: 9pt, fill: luma(90), info)
  if capo != none {
    linebreak()
    text(size: 10pt, weight: 700, capo)
  }
})
"#;
const TAB_ARGS: &str =
    "  theme: theme(staff-space: 2.5mm),\n  warn: false,  // rhythm is approximated (all eighths)";

/// Tunings offered for the sheet: (fretwork `tunings.<key>`, name, notes from the
/// lowest string). The first one is the default.
pub const TUNINGS: &[(&str, &str, &str)] = &[
    ("standard", "Standard", "E A D G B E"),
    ("drop-d", "Drop D", "D A D G B E"),
    ("half-step-down", "Eb Standard", "Eb Ab Db Gb Bb Eb"),
    ("full-step-down", "D Standard", "D G C F A D"),
    ("open-g", "Open G", "D G D G B D"),
    ("open-d", "Open D", "D A D F# A D"),
    ("dadgad", "DADGAD", "D A D G A D"),
];

/// Everything printed in the sheet's header.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sheet {
    pub title: String,
    pub music: String,
    pub arranged: String,
    /// Quarter notes per minute, printed as `♩ = N`.
    pub tempo: Option<u32>,
    /// `"3/4"`; empty or invalid: 4/4.
    pub time: String,
    /// A [`TUNINGS`] key (or name); empty or unknown: standard.
    pub tuning: String,
    /// Capo fret, 0 for none.
    pub capo: u32,
}

/// The [`TUNINGS`] entry for a key or name (case-insensitive), standard otherwise.
pub fn tuning(key: &str) -> (&'static str, &'static str, &'static str) {
    let key = key.trim();
    TUNINGS
        .iter()
        .find(|(k, name, _)| k.eq_ignore_ascii_case(key) || name.eq_ignore_ascii_case(key))
        .copied()
        .unwrap_or(TUNINGS[0])
}

/// `"3/4"` -> `(3, 4)`; empty or invalid: `(4, 4)`.
pub fn time_signature(s: &str) -> (u32, u32) {
    let parsed = s
        .split_once('/')
        .and_then(|(n, d)| Some((n.trim().parse::<u32>().ok()?, d.trim().parse::<u32>().ok()?)));
    match parsed {
        Some((n, d)) if (1..=32).contains(&n) && matches!(d, 1 | 2 | 4 | 8 | 16 | 32) => (n, d),
        _ => (4, 4),
    }
}

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).expect("valid regex"));
    };
}

re!(BAR_LINE, r"^bar\s+\d+:\s*(.*)");
re!(NOTE_SPLIT, r"\(\d+\)/\d+|(?:\d+|x)/\d+");
re!(NOTE, r"^(\()?(\d+|x)(?:\))?/(\d+)$");
re!(REPEAT_END, r":\|x\d+$");

/// A section of the tab text: a name and lines (video pages) of bars (raw contents).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Section {
    pub name: String,
    pub lines: Vec<Vec<String>>,
}

/// Lenient parse of tab text into sections of lines of raw bar contents.
pub fn parse_tab_text(text: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = vec![];
    let mut new_line = true;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("==") {
            sections.push(Section {
                name: line.trim_start_matches(['=', ' ']).trim().to_string(),
                lines: vec![],
            });
            new_line = true;
        } else if line.is_empty() {
            new_line = true;
        } else if let Some(m) = BAR_LINE.captures(line) {
            if sections.is_empty() {
                sections.push(Section::default()); // bars before any heading
            }
            let sec = sections.last_mut().expect("section");
            if new_line {
                sec.lines.push(vec![]);
                new_line = false;
            }
            sec.lines.last_mut().expect("line").push(m[1].to_string());
        }
    }
    sections
}

/// `(7)/3` means "still holding the 7 on string 3": write it as a plain note and put
/// fretwork's tie mark `~` on the previous note played on that string.
fn resolve_ties(sections: &mut [Section]) {
    enum Part {
        Text(String),
        Note(usize),
    }
    // notes as (fret, string, suffix) so that a later tie can append "~" to the suffix
    let mut notes: Vec<(String, String, String)> = vec![];
    let mut last: HashMap<String, usize> = HashMap::new();
    // first pass, in playing order: tokens of every bar, split into text and notes
    let mut bars: Vec<Vec<Vec<Part>>> = vec![];
    for bar in sections.iter().flat_map(|s| &s.lines).flatten() {
        let mut tokens = vec![];
        for tok in bar.split_whitespace() {
            // split keeping the separators, like Python's re.split with a group
            let mut parts = vec![];
            let mut pos = 0;
            for m in NOTE_SPLIT.find_iter(tok) {
                parts.push(Part::Text(tok[pos..m.start()].to_string()));
                let c = NOTE.captures(m.as_str()).expect("note");
                let string = c[3].to_string();
                // (nothing rings on a dead string to hold)
                if c.get(1).is_some()
                    && let Some(&prev) = last.get(&string)
                    && notes[prev].0 != "x"
                {
                    notes[prev].2.push('~');
                }
                notes.push((c[2].to_string(), string.clone(), String::new()));
                last.insert(string, notes.len() - 1);
                parts.push(Part::Note(notes.len() - 1));
                pos = m.end();
            }
            parts.push(Part::Text(tok[pos..].to_string()));
            tokens.push(parts);
        }
        bars.push(tokens);
    }
    // second pass: render (a tie may add "~" to a note in an earlier bar)
    let rendered = bars.iter().map(|tokens| {
        tokens
            .iter()
            .map(|parts| {
                parts
                    .iter()
                    .map(|p| match p {
                        Part::Text(t) => t.clone(),
                        Part::Note(i) => {
                            let (f, s, suffix) = &notes[*i];
                            format!("{f}/{s}{suffix}")
                        }
                    })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join(" ")
    });
    for (bar, text) in sections
        .iter_mut()
        .flat_map(|s| &mut s.lines)
        .flatten()
        .zip(rendered)
    {
        *bar = text;
    }
}

/// One tab line (a video page) in fretwork's DSL.
fn tab_line(bars: &[String]) -> String {
    let mut out = String::new();
    let mut after_repeat_end = false;
    for (i, bar) in bars.iter().enumerate() {
        let (opener, content) = if let Some(rest) = bar.strip_prefix("|:") {
            ("|:", rest.trim())
        } else if after_repeat_end && i > 0 {
            ("", bar.as_str()) // ':|x2' already closes the previous bar
        } else {
            ("|", bar.as_str())
        };
        let content = if content.is_empty() { "r" } else { content }; // empty bar -> rest
        if !out.is_empty() {
            out.push(' ');
        }
        if opener.is_empty() {
            out.push_str(content);
        } else {
            out.push_str(&format!("{opener} {content}"));
        }
        after_repeat_end = REPEAT_END.is_match(content);
    }
    out
}

/// Typst source for a tab text and song metadata (other header fields at their
/// defaults).
pub fn to_typst(text: &str, title: &str, music: &str, arranged: &str) -> String {
    to_typst_sheet(
        text,
        &Sheet {
            title: title.into(),
            music: music.into(),
            arranged: arranged.into(),
            ..Default::default()
        },
    )
}

/// Typst source for a tab text and the sheet's header.
pub fn to_typst_sheet(text: &str, sheet: &Sheet) -> String {
    let mut sections = parse_tab_text(text);
    resolve_ties(&mut sections);
    let (tuning_key, tuning_name, tuning_notes) = tuning(&sheet.tuning);
    let (beats, unit) = time_signature(&sheet.time);
    let mut out: Vec<String> = vec![HEADER.into(), PREAMBLE.into(), "#show: song.with(".into()];
    out.push(format!("  title: {},", typst_str(&sheet.title)));
    if !sheet.music.is_empty() {
        out.push(format!("  music: {},", typst_str(&sheet.music)));
    }
    if !sheet.arranged.is_empty() {
        out.push(format!("  arranged: {},", typst_str(&sheet.arranged)));
    }
    if let Some(tempo) = sheet.tempo.filter(|t| (1..=999).contains(t)) {
        out.push(format!("  tempo: {tempo},"));
    }
    out.extend([")".into(), String::new()]);
    let info = typst_str(&format!(
        "Time: {beats}/{unit}  ·  Tuning: {tuning_name} ({tuning_notes})"
    ));
    out.push(if (1..=24).contains(&sheet.capo) {
        format!("#sheet-info({info}, capo: \"Capo {}\")", sheet.capo)
    } else {
        format!("#sheet-info({info})")
    });
    out.push(String::new());
    for (i, sec) in sections.iter().enumerate() {
        if !sec.name.is_empty() {
            out.extend([
                format!("#rehearsal({})", typst_str(&sec.name)),
                String::new(),
            ]);
        }
        out.push("#tab(".into());
        out.push(format!("  tuning: tunings.{tuning_key},"));
        out.push(format!("  time: ({beats}, {unit}),"));
        if i > 0 {
            out.push("  show-time: false,  // printed on the first section only".into());
        }
        out.extend([TAB_ARGS.into(), "  ```".into()]);
        let mut lines: Vec<String> = sec.lines.iter().map(|l| tab_line(l)).collect();
        if let Some(first) = lines.first_mut() {
            // note values are sticky: eighths unless written otherwise
            *first = if let Some(rest) = first.strip_prefix("|: ") {
                format!("|: e {rest}")
            } else if let Some(rest) = first.strip_prefix("| ") {
                format!("| e {rest}")
            } else if first.starts_with('|') {
                first.clone()
            } else {
                format!("e {first}")
            };
        }
        out.extend(lines.iter().map(|l| format!("  {l}")));
        out.extend(["  ```,".into(), ")".into(), String::new()]);
    }
    out.join("\n")
}

fn typst_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

const GENERIC_WORDS: &str = r"\b(fingerstyle|finger ?style|guitar|tutorial|tabs?|cover|lyrics?|chords?|easy|simple|intermediate|advanced?|level|lesson|arrangement|how to play)\b";

re!(GENERIC, &format!("(?i){GENERIC_WORDS}"));
re!(EMOJI, r"\p{So}");
re!(PARENS, r"\(([^)]*)\)");
re!(BRACKETS, r"\[([^\]]*)\]");
re!(HOW_TO_PLAY, r"(?i)^how to play\s+");
re!(PART_SEP, r"\s+[-–—|]\s+");
re!(NON_LETTERS, r"[^a-z]");
re!(
    TRAILING,
    &format!(r"(?i)(\s*[+&,]?\s*(?:{GENERIC_WORDS}))+\s*$")
);
re!(TITLE_ARTIST, r"^(.+?)\s*\(([^)]+)\)$");

/// Song metadata from a video title and uploader:
/// `"The Winner Takes It All - ABBA - Fingerstyle Guitar Tutorial + TAB"` ->
/// (title, music, arranged), following the ukulele tabs' conventions.
pub fn song_meta(video_title: &str, uploader: &str) -> (String, String, String) {
    let clean = EMOJI.replace_all(video_title, "");
    // drop "(Fingerstyle Guitar)", "[TAB]" ... but keep "(Yiruma)"
    let drop_generic = |c: &regex::Captures| {
        let inner = GENERIC.replace_all(&c[1], "");
        if inner.trim_matches([' ', '&', '+', ',']).is_empty() {
            String::new()
        } else {
            c[0].to_string()
        }
    };
    let clean = PARENS.replace_all(&clean, drop_generic);
    let clean = BRACKETS.replace_all(&clean, drop_generic);
    let clean = HOW_TO_PLAY.replace(&clean, "");
    let strip = |s: &str| s.trim_matches([' ', '.', ',']).to_string();
    let parts: Vec<String> = PART_SEP
        .split(&clean)
        .map(strip)
        .filter(|p| !p.is_empty())
        .collect();
    // drop the "Fingerstyle Guitar Tutorial + TAB & Lyrics" kind of parts
    let specific: Vec<String> = parts
        .iter()
        .filter(|p| {
            !NON_LETTERS
                .replace_all(&GENERIC.replace_all(p, "").to_lowercase(), "")
                .is_empty()
        })
        .cloned()
        .collect();
    let parts = if specific.is_empty() { parts } else { specific };
    // trailing generic words: "The Legend of Zelda Fingerstyle Guitar Cover" -> "The Legend of Zelda"
    let parts: Vec<String> = parts
        .into_iter()
        .map(|p| {
            let t = TRAILING
                .replace_all(&p, "")
                .trim_matches([
                    ' ', '\'', '"', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}',
                ])
                .to_string();
            if t.is_empty() { p } else { t }
        })
        .collect();
    let mut title = parts
        .first()
        .cloned()
        .unwrap_or_else(|| video_title.to_string());
    let mut music = parts.get(1).cloned().unwrap_or_default();
    if let Some(c) = TITLE_ARTIST.captures(&title.clone()) {
        // "River Flows In You (Yiruma)"
        title = c[1].to_string();
        if music.is_empty() {
            music = c[2].to_string();
        }
    }
    let arranged = if uploader.is_empty() {
        video_title.to_string()
    } else {
        format!("{uploader} - {video_title}")
    };
    (uncaps(&title), uncaps(&music), arranged)
}

/// `"SOMEONE YOU LOVED"` -> `"Someone You Loved"` (mixed-case text is left alone).
fn uncaps(s: &str) -> String {
    let is_upper = s.chars().any(char::is_uppercase) && !s.chars().any(char::is_lowercase);
    if is_upper && s.chars().count() > 4 {
        python_title(s)
    } else {
        s.to_string()
    }
}

/// Python's `str.title()`: uppercase the first letter of every run of letters.
fn python_title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_cased = false;
    for c in s.chars() {
        if prev_cased {
            out.extend(c.to_lowercase());
        } else {
            out.extend(c.to_uppercase());
        }
        prev_cased = c.is_uppercase() || c.is_lowercase();
    }
    out
}

/// File-name friendly version of a title.
pub fn slug(s: &str) -> String {
    re!(NON_ALNUM, r"[^a-z0-9]+");
    let s = NON_ALNUM
        .replace_all(&s.to_lowercase(), "-")
        .trim_matches('-')
        .to_string();
    if s.is_empty() { "tab".into() } else { s }
}

/// Typst compilation failure (the diagnostics, rendered as text).
#[derive(Debug, thiserror::Error)]
#[error("typst compile failed:\n{0}")]
pub struct CompileError(pub String);

/// Compile `typ` to a PDF next to it (`song.typ` -> `song.pdf`).
pub fn compile_pdf(typ: &Path) -> Result<PathBuf, CompileError> {
    let pdf = typ.with_extension("pdf");
    let source = std::fs::read_to_string(typ).map_err(|e| CompileError(e.to_string()))?;
    let bytes = compile::pdf(&source)?;
    std::fs::write(&pdf, bytes).map_err(|e| CompileError(e.to_string()))?;
    Ok(pdf)
}

/// One SVG per page (`page-1.svg`, ... zero-padded like the typst CLI's `{0p}`), for
/// previews.
pub fn compile_svgs(typ: &Path, out_dir: &Path) -> Result<Vec<PathBuf>, CompileError> {
    let io = |e: std::io::Error| CompileError(e.to_string());
    std::fs::create_dir_all(out_dir).map_err(io)?;
    for entry in std::fs::read_dir(out_dir).map_err(io)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("page-") && name.ends_with(".svg") {
            std::fs::remove_file(entry.path()).map_err(io)?;
        }
    }
    let source = std::fs::read_to_string(typ).map_err(io)?;
    let pages = compile::svgs(&source)?;
    let width = pages.len().to_string().len();
    let mut paths = vec![];
    for (i, svg) in pages.iter().enumerate() {
        let path = out_dir.join(format!("page-{:0width$}.svg", i + 1));
        std::fs::write(&path, svg).map_err(io)?;
        paths.push(path);
    }
    Ok(paths)
}

#[cfg(feature = "embedded-typst")]
mod compile {
    //! In-process compilation: a minimal [`World`] with the main source, the vendored
    //! fretwork package, and system + embedded fonts (loaded once per process).

    use super::CompileError;
    use include_dir::{Dir, include_dir};
    use std::sync::LazyLock;
    use typst::WorldExt;
    use typst::diag::{FileError, FileResult, SourceDiagnostic};
    use typst::foundations::Duration;
    use typst::foundations::{Bytes, Datetime};
    use typst::syntax::package::PackageSpec;
    use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
    use typst::text::{Font, FontBook};
    use typst::utils::LazyHash;
    use typst::{Library, LibraryExt, World};
    use typst_kit::fonts::FontStore;
    use typst_layout::PagedDocument;

    static FRETWORK: Dir = include_dir!("$CARGO_MANIFEST_DIR/vendor/fretwork-0.2.0");

    static LIBRARY: LazyLock<LazyHash<Library>> =
        LazyLock::new(|| LazyHash::new(Library::default()));

    static FONTS: LazyLock<FontStore> = LazyLock::new(|| {
        let mut fonts = FontStore::new();
        fonts.extend(typst_kit::fonts::system());
        fonts.extend(typst_kit::fonts::embedded());
        fonts
    });

    struct SongWorld {
        main: Source,
    }

    impl SongWorld {
        fn new(text: &str) -> Self {
            let id = FileId::new(RootedPath::new(
                VirtualRoot::Project,
                VirtualPath::new("/song.typ").expect("valid path"),
            ));
            Self {
                main: Source::new(id, text.to_string()),
            }
        }
    }

    impl World for SongWorld {
        fn library(&self) -> &LazyHash<Library> {
            &LIBRARY
        }

        fn book(&self) -> &LazyHash<FontBook> {
            FONTS.book()
        }

        fn main(&self) -> FileId {
            self.main.id()
        }

        fn source(&self, id: FileId) -> FileResult<Source> {
            if id == self.main.id() {
                return Ok(self.main.clone());
            }
            let bytes = self.file(id)?;
            let text = std::str::from_utf8(&bytes).map_err(|_| FileError::InvalidUtf8)?;
            Ok(Source::new(id, text.to_string()))
        }

        fn file(&self, id: FileId) -> FileResult<Bytes> {
            if id == self.main.id() {
                return Ok(Bytes::from_string(self.main.clone()));
            }
            let path = id.vpath().get_without_slash().to_string();
            let not_found = || FileError::NotFound(path.clone().into());
            match id.root() {
                VirtualRoot::Package(spec) if is_fretwork(spec) => FRETWORK
                    .get_file(&path)
                    .map(|f| Bytes::new(f.contents()))
                    .ok_or_else(not_found),
                VirtualRoot::Package(spec) => Err(FileError::Package(
                    typst::diag::PackageError::NotFound(spec.clone()),
                )),
                VirtualRoot::Project => Err(not_found()),
            }
        }

        fn font(&self, index: usize) -> Option<Font> {
            FONTS.font(index)
        }

        fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
            None
        }
    }

    fn is_fretwork(spec: &PackageSpec) -> bool {
        spec.namespace == "preview"
            && spec.name == "fretwork"
            && spec.version.to_string() == "0.2.0"
    }

    fn document(text: &str) -> Result<PagedDocument, CompileError> {
        let world = SongWorld::new(text);
        typst::compile::<PagedDocument>(&world)
            .output
            .map_err(|diags| CompileError(render(&world, &diags)))
    }

    /// `error: <message>` lines with the source position, like the CLI (short form).
    fn render(world: &SongWorld, diags: &[SourceDiagnostic]) -> String {
        let mut out = String::new();
        for d in diags {
            out.push_str(&format!("error: {}", d.message));
            if let Some(id) = d.span.id()
                && let Ok(src) = world.source(id)
                && let Some(range) = world.range(d.span)
            {
                let lines = src.lines();
                let line = lines.byte_to_line(range.start).unwrap_or(0) + 1;
                let col = lines.byte_to_column(range.start).unwrap_or(0) + 1;
                out.push_str(&format!("\n  --> {:?}:{line}:{col}", id.vpath()));
            }
            for hint in &d.hints {
                out.push_str(&format!("\n  hint: {}", hint.v));
            }
            out.push('\n');
        }
        out
    }

    pub fn pdf(text: &str) -> Result<Vec<u8>, CompileError> {
        let doc = document(text)?;
        typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).map_err(|diags| {
            CompileError(
                diags
                    .iter()
                    .map(|d| format!("error: {}\n", d.message))
                    .collect(),
            )
        })
    }

    pub fn svgs(text: &str) -> Result<Vec<String>, CompileError> {
        let doc = document(text)?;
        Ok(doc
            .pages()
            .iter()
            .map(|p| typst_svg::svg(p, &typst_svg::SvgOptions::default()))
            .collect())
    }
}

#[cfg(not(feature = "embedded-typst"))]
mod compile {
    //! Fallback: the `typst` CLI (needs it on the PATH, and network on first use to
    //! fetch fretwork).

    use super::CompileError;
    use std::process::Command;

    fn run(text: &str, format: &str) -> Result<Vec<Vec<u8>>, CompileError> {
        let dir = std::env::temp_dir().join(format!("vtt-typst-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| CompileError(e.to_string()))?;
        let src = dir.join("song.typ");
        std::fs::write(&src, text).map_err(|e| CompileError(e.to_string()))?;
        let out = dir.join(if format == "pdf" {
            "song.pdf"
        } else {
            "page-{0p}.svg"
        });
        let r = Command::new("typst")
            .args(["compile", "--format", format])
            .arg(&src)
            .arg(&out)
            .output()
            .map_err(|e| CompileError(format!("typst: {e}")))?;
        if !r.status.success() {
            return Err(CompileError(
                String::from_utf8_lossy(&r.stderr).into_owned(),
            ));
        }
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .map_err(|e| CompileError(e.to_string()))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == format))
            .collect();
        files.sort();
        let data = files
            .iter()
            .map(|f| std::fs::read(f).unwrap_or_default())
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        Ok(data)
    }

    pub fn pdf(text: &str) -> Result<Vec<u8>, CompileError> {
        Ok(run(text, "pdf")?.pop().unwrap_or_default())
    }

    pub fn svgs(text: &str) -> Result<Vec<String>, CompileError> {
        Ok(run(text, "svg")?
            .into_iter()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta() {
        let (t, m, _) = song_meta(
            "Fingerstyle Guitar - River Flows In You  (Yiruma) - TAB Tutorial.",
            "x",
        );
        assert_eq!((t.as_str(), m.as_str()), ("River Flows In You", "Yiruma"));
        let (t, m, a) = song_meta(
            "SOMEONE YOU LOVED - Lewis capaldi - Fingerstyle Guitar (TAB)",
            "",
        );
        assert_eq!(
            (t.as_str(), m.as_str()),
            ("Someone You Loved", "Lewis capaldi")
        );
        assert_eq!(
            a,
            "SOMEONE YOU LOVED - Lewis capaldi - Fingerstyle Guitar (TAB)"
        );
    }

    #[test]
    fn ties() {
        let typ = to_typst(
            "bar 1: 7/3 (5/2 0/1)\nbar 2: ((7)/3 (5)/2) 1/1\n",
            "t",
            "",
            "",
        );
        assert!(typ.contains("| e 7/3~ (5/2~ 0/1) | (7/3 5/2) 1/1"), "{typ}");
    }

    #[test]
    fn techniques() {
        // fretwork reads the same suffixes: they go through unchanged, ties included
        let typ = to_typst(
            "bar 1: 1/3s 4/3 (1/3h 0/1) 4/3p\nbar 2: 1/3S 7/3 (7)/3\n",
            "t",
            "",
            "",
        );
        assert!(
            typ.contains("| e 1/3s 4/3 (1/3h 0/1) 4/3p | 1/3S 7/3~ 7/3"),
            "{typ}"
        );
    }

    #[test]
    fn dead_notes() {
        // fretwork's `x/5` goes through unchanged; a tie never hangs on a dead string
        let typ = to_typst(
            "bar 1: (0/5 x/4) x/6 (x/5 2/3)\nbar 2: (0)/5 (2)/3\n",
            "t",
            "",
            "",
        );
        assert!(
            typ.contains("| e (0/5 x/4) x/6 (x/5 2/3~) | 0/5 2/3"),
            "{typ}"
        );
    }

    #[test]
    fn header() {
        let text = "== Intro\nbar 1: 5/4\n== Verse \"1\"\nbar 2: 7/3\n";
        let typ = to_typst(text, "t", "", "");
        assert!(
            typ.contains("#sheet-info(\"Time: 4/4  ·  Tuning: Standard (E A D G B E)\")\n"),
            "{typ}"
        );
        assert!(!typ.contains("tempo:") && !typ.contains("Capo"), "{typ}");
        assert!(typ.contains("#rehearsal(\"Intro\")"), "{typ}");
        assert!(typ.contains("#rehearsal(\"Verse \\\"1\\\"\")"), "{typ}");
        assert_eq!(typ.matches("show-time: false").count(), 1, "{typ}");
        let sheet = Sheet {
            title: "t".into(),
            tempo: Some(96),
            time: " 3 / 4".into(),
            tuning: "Drop D".into(),
            capo: 2,
            ..Default::default()
        };
        let typ = to_typst_sheet(text, &sheet);
        assert!(typ.contains("  tempo: 96,\n"), "{typ}");
        assert!(
            typ.contains("Time: 3/4  ·  Tuning: Drop D (D A D G B E)\", capo: \"Capo 2\")"),
            "{typ}"
        );
        assert!(
            typ.contains("  tuning: tunings.drop-d,\n  time: (3, 4),\n"),
            "{typ}"
        );
    }

    #[test]
    fn header_fallbacks() {
        assert_eq!(time_signature(""), (4, 4));
        assert_eq!(time_signature("6/8"), (6, 8));
        assert_eq!(time_signature("3/5"), (4, 4));
        assert_eq!(time_signature("0/4"), (4, 4));
        assert_eq!(tuning("dadgad").0, "dadgad");
        assert_eq!(tuning("nonsense").0, "standard");
        let typ = to_typst_sheet(
            "bar 1: 5/4\n",
            &Sheet {
                tempo: Some(0),
                capo: 0,
                ..Default::default()
            },
        );
        assert!(!typ.contains("tempo:") && !typ.contains("Capo"), "{typ}");
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("The Winner Takes It All"), "the-winner-takes-it-all");
        assert_eq!(slug("!!"), "tab");
    }
}

#[cfg(all(test, feature = "embedded-typst"))]
mod compile_tests {
    #[test]
    fn full_header_compiles() {
        let sheet = super::Sheet {
            title: "t".into(),
            music: "m".into(),
            tempo: Some(120),
            time: "3/4".into(),
            tuning: "open-g".into(),
            capo: 3,
            ..Default::default()
        };
        let typ = super::to_typst_sheet("== A\nbar 1: 5/4 0/3 2/1\n== B\nbar 2: 7/3\n", &sheet);
        let pdf = super::compile::pdf(&typ).unwrap_or_else(|e| panic!("{e}\n{typ}"));
        assert!(pdf.starts_with(b"%PDF"));
    }

    #[test]
    fn techniques_compile() {
        // slides, hammer-ons and pull-offs, within a bar and across a barline
        let text =
            "bar 1: 1/3s 4/3 (5/2h 0/1) 7/2p 5/2\nbar 2: 4/3S 2/3 7/3h\nbar 3: 9/3 9/3p 7/3\n";
        let typ = super::to_typst(text, "t", "", "");
        let svg = super::compile::svgs(&typ).unwrap_or_else(|e| panic!("{e}\n{typ}"));
        let plain = super::compile::svgs(&super::to_typst(
            &text.replace(['s', 'S', 'h', 'p'], ""),
            "t",
            "",
            "",
        ))
        .unwrap();
        // the slide slashes and arcs are drawn: more paths than without them
        assert!(svg[0].len() > plain[0].len(), "techniques not drawn");
    }

    #[test]
    fn dead_notes_compile() {
        let text = "bar 1: (0/5 x/4 x/3) x/6 (2/4 x/3) 0/5\n";
        let typ = super::to_typst(text, "t", "", "");
        let svg = super::compile::svgs(&typ).unwrap_or_else(|e| panic!("{e}\n{typ}"));
        // the x glyphs replace the zeros: a different drawing than the same notes as 0
        let zeros =
            super::compile::svgs(&super::to_typst(&text.replace('x', "0"), "t", "", "")).unwrap();
        assert_ne!(svg[0], zeros[0], "dead notes drawn as zeros");
    }

    #[test]
    fn reports_dsl_errors() {
        let typ = super::to_typst("bar 1: 5/4 ))\n", "t", "", "");
        let err = super::compile::pdf(&typ).unwrap_err().to_string();
        assert!(err.contains("unexpected character"), "{err}");
    }
}
