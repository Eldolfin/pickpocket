"""Step 4: tab text (tab.txt) -> Typst source using the fretwork package, in the same
layout as the hand-written ukulele tabs: one `== Section` + `#tab(...)` per section,
one tab line per video page, `|:` / `:|xN` repeats, `@Chord` names."""

from __future__ import annotations

import re
import unicodedata
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

HEADER = '#import "@preview/fretwork:0.2.0": *\n'
TAB_ARGS = "  tuning: tunings.standard,\n  theme: theme(staff-space: 2.5mm),\n  warn: false,  // rhythm is approximated (all eighths)\n"


@dataclass
class Section:
    name: str
    lines: list[list[str]] = field(default_factory=list)  # lines of bars, each bar = its tokens


def parse_tab_text(text: str) -> list[Section]:
    sections: list[Section] = []
    new_line = True
    for raw in text.splitlines():
        line = raw.strip()
        if line.startswith("=="):
            sections.append(Section(line.lstrip("= ").strip()))
            new_line = True
        elif not line:
            new_line = True
        elif m := re.match(r"bar\s+\d+:\s*(.*)", line):
            if not sections:
                sections.append(Section(""))  # bars before any heading
            if new_line:
                sections[-1].lines.append([])
                new_line = False
            sections[-1].lines[-1].append(m[1])
    return sections


def _resolve_ties(sections: list[Section]) -> None:
    """'(7)/3' means 'still holding the 7 on string 3': write it as a plain note and
    put fretwork's tie mark '~' on the previous note played on that string."""
    bars = [(line, b) for sec in sections for line in sec.lines for b in range(len(line))]
    tokens = [line[b].split() for line, b in bars]
    # notes are kept as [fret, string, suffix] so a later tie can append "~" to the suffix
    last: dict[str, list[str]] = {}
    for toks in tokens:
        for t, tok in enumerate(toks):
            parts = re.split(r"(\(\d+\)/\d+|\d+/\d+)", tok)
            for p, part in enumerate(parts):
                if m := re.fullmatch(r"(\()?(\d+)(?:\))?/(\d+)", part):
                    if m[1] and m[3] in last:
                        last[m[3]][2] += "~"
                    note = [m[2], m[3], ""]
                    last[m[3]] = note
                    parts[p] = note  # type: ignore[call-overload]
            toks[t] = parts  # type: ignore[call-overload]
    for (line, b), toks in zip(bars, tokens):
        line[b] = " ".join(
            "".join(f"{p[0]}/{p[1]}{p[2]}" if isinstance(p, list) else p for p in parts) for parts in toks
        )


def _tab_line(bars: list[str]) -> str:
    out = ""
    after_repeat_end = False
    for i, bar in enumerate(bars):
        content = bar
        if content.startswith("|:"):
            opener, content = "|:", content[2:].strip()
        elif after_repeat_end and i > 0:
            opener = ""  # ':|x2' already closes the previous bar
        else:
            opener = "|"
        content = content or "r"  # empty bar -> rest
        out += (" " if out else "") + (f"{opener} {content}" if opener else content)
        after_repeat_end = bool(re.search(r":\|x\d+$", content))
    return out


def to_typst(text: str, title: str, music: str = "", arranged: str = "") -> str:
    sections = parse_tab_text(text)
    _resolve_ties(sections)
    meta = [f"  title: {_str(title)},"]
    if music:
        meta.append(f"  music: {_str(music)},")
    if arranged:
        meta.append(f"  arranged: {_str(arranged)},")
    out = [HEADER, "#show: song.with(", *meta, ")", ""]
    for sec in sections:
        out += [f"== {sec.name}", ""] if sec.name else []
        out += ["#tab(", TAB_ARGS.rstrip("\n"), "  ```"]
        lines = [_tab_line(line) for line in sec.lines]
        if lines:  # note values are sticky: eighths unless written otherwise
            lines[0] = re.sub(r"^(\|:?) ", r"\1 e ", lines[0]) if lines[0].startswith("|") else "e " + lines[0]
        out += [f"  {line}" for line in lines]
        out += ["  ```,", ")", ""]
    return "\n".join(out)


def _str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


GENERIC = re.compile(
    r"\b(fingerstyle|finger ?style|guitar|tutorial|tabs?|cover|lyrics?|chords?|easy|simple|"
    r"intermediate|advanced?|level|lesson|arrangement|how to play)\b",
    re.IGNORECASE,
)


def song_meta(video_title: str, uploader: str) -> tuple[str, str, str]:
    """'The Winner Takes It All - ABBA - Fingerstyle Guitar Tutorial + TAB' ->
    (title, music, arranged), following the ukulele tabs' conventions."""
    clean = "".join(c for c in video_title if unicodedata.category(c) != "So")  # emoji
    generic = lambda m: "" if GENERIC.sub("", m[1]).strip(" &+,") == "" else m[0]  # noqa: E731
    clean = re.sub(r"\(([^)]*)\)", generic, clean)
    clean = re.sub(r"\[([^\]]*)\]", generic, clean)  # "[TAB]", "[TABS]"
    clean = re.sub(r"^how to play\s+", "", clean, flags=re.IGNORECASE).replace("'", "'")
    parts = [p.strip(" .,") for p in re.split(r"\s+[-–—|]\s+", clean) if p.strip(" .,")]
    # drop the "Fingerstyle Guitar Tutorial + TAB & Lyrics" kind of parts
    parts = [p for p in parts if re.sub(r"[^a-z]", "", GENERIC.sub("", p).lower())] or parts
    # trailing generic words: "The Legend of Zelda Fingerstyle Guitar Cover" -> "The Legend of Zelda"
    trailing = re.compile(rf"(\s*[+&,]?\s*(?:{GENERIC.pattern}))+\s*$", re.IGNORECASE)
    parts = [trailing.sub("", p).strip(" '\"\u2018\u2019\u201c\u201d") or p for p in parts]
    title = parts[0] if parts else video_title
    music = parts[1] if len(parts) > 1 else ""
    if m := re.fullmatch(r"(.+?)\s*\(([^)]+)\)", title):  # "River Flows In You (Yiruma)"
        title, music = m[1], music or m[2]
    title, music = _uncaps(title), _uncaps(music)
    arranged = f"{uploader} - {video_title}" if uploader else video_title
    return title, music, arranged


def _uncaps(s: str) -> str:
    """'SOMEONE YOU LOVED' -> 'Someone You Loved' (leave mixed-case text alone)."""
    return s.title() if s.isupper() and len(s) > 4 else s


def slug(s: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", s.lower()).strip("-") or "tab"


def compile_svgs(typ: Path, out_dir: Path) -> list[Path]:
    """One SVG per page (for previews in the UI)."""
    out_dir.mkdir(parents=True, exist_ok=True)
    for old in out_dir.glob("page-*.svg"):
        old.unlink()
    r = subprocess.run(
        ["typst", "compile", "--format", "svg", str(typ), str(out_dir / "page-{0p}.svg")], capture_output=True, text=True
    )
    if r.returncode != 0:
        raise RuntimeError(f"typst compile failed:\n{r.stderr}")
    return sorted(out_dir.glob("page-*.svg"))


def compile_pdf(typ: Path) -> Path:
    pdf = typ.with_suffix(".pdf")
    r = subprocess.run(["typst", "compile", str(typ), str(pdf)], capture_output=True, text=True)
    if r.returncode != 0:  # only show typst's output (incl. font warnings) on failure
        raise RuntimeError(f"typst compile failed:\n{r.stderr}")
    return pdf
