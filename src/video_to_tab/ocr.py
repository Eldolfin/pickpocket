"""Step 3: read fret numbers (and bar numbers / chord names) from tab strip images.

Geometry does most of the work, OCR only has to recognise isolated glyphs:
  1. find the 6 staff lines (rows that are mostly grey/dark),
  2. find barlines (columns dark across the whole staff),
  3. erase lines, take connected components inside the staff -> candidate glyphs,
  4. classify glyphs over the *whole video at once*: glyphs on which two tesseract
     modes agree become self-labelled templates (the tab font is uniform), then every
     glyph is classified by nearest template; low similarity = junk (clef, line stubs),
  5. join adjacent glyphs into numbers ("10", "(7)"), assign string by nearest line,
  6. notes sharing an x position are played together (a chord).
"""

from __future__ import annotations

from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field

import cv2
import numpy as np

from . import tess
from .frames import ink_mask

LINE_THRESHOLD = 200  # staff lines are thin antialiased grey
INK_THRESHOLD = 190
FEAT_W, FEAT_H = 20, 26


@dataclass
class Glyph:
    box: tuple[int, int, int, int]  # x, y, w, h
    string: int  # nearest staff line, 1 = top (highest string)
    feat: np.ndarray  # normalised appearance vector for template matching
    crop: np.ndarray  # grayscale crop (for tesseract)
    kind: str = "digit"  # "digit" or "paren"
    label: str = ""  # recognised character


@dataclass
class Note:
    fret: int
    string: int
    x: float
    tied: bool = False  # written "(7)": continuation of a previous note
    box: tuple[int, int, int, int] = (0, 0, 0, 0)


@dataclass
class Event:
    x: float
    notes: list[Note]


@dataclass
class Bar:
    number: int | None
    x0: int
    x1: int
    events: list[Event] = field(default_factory=list)
    chords: list[tuple[float, str]] = field(default_factory=list)  # (x, name)
    repeat_start: bool = False
    repeat_end: bool = False
    repeat_count: int = 2  # times played, for a bar ending a repeat


@dataclass
class StripTab:
    lines: list[float]  # y of each staff line, top (string 1) to bottom
    spacing: float
    barlines: list[int]
    bars: list[Bar]
    glyphs: list[Glyph]
    chord_boxes: list[tuple[tuple[int, int, int, int], str]]


# ---------------------------------------------------------------- geometry


def find_staff_lines(gray: np.ndarray) -> list[float]:
    rows = (gray < LINE_THRESHOLD).mean(axis=1) > 0.5
    groups: list[list[int]] = []
    for y in np.flatnonzero(rows):
        if groups and y - groups[-1][-1] <= 2:
            groups[-1].append(int(y))
        else:
            groups.append([int(y)])
    centers = [float(np.mean(g)) for g in groups]
    # The staff is the longest run of equally spaced lines (beams etc. are not).
    best: list[float] = []
    for i in range(len(centers)):
        for j in range(i + 1, len(centers)):
            d = centers[j] - centers[i]
            if d < 8:
                continue
            run = [centers[i]]
            for c in centers[i + 1 :]:
                if abs(c - run[-1] - d) < 3:
                    run.append(c)
            if len(run) > len(best):
                best = run
    if len(best) < 4:
        raise ValueError(f"Could not find staff lines (found rows {centers})")
    return best


def find_barlines(gray: np.ndarray, lines: list[float]) -> list[tuple[int, int]]:
    """Barlines as (x0, x1) column extents (thick/double barlines are one extent)."""
    top, bot = int(lines[0]), int(round(lines[-1]))
    band = gray[top : bot + 1] < 170
    cols = band.mean(axis=0) > 0.95
    w = gray.shape[1]
    xs: list[list[int]] = []
    for x in np.flatnonzero(cols):
        if x < 4 or x > w - 5:  # image border artefacts
            continue
        if xs and x - xs[-1][-1] <= 12:  # double/thick/repeat barlines -> one
            xs[-1].append(int(x))
        else:
            xs.append([int(x)])
    return [(g[0], g[-1]) for g in xs]


def repeat_marks(gray: np.ndarray, lines: list[float], extent: tuple[int, int]) -> tuple[bool, bool]:
    """(ends a repeat ':|', starts a repeat '|:') for a barline. Repeat barlines are thick,
    with two dots in the middle spaces of the staff on the repeated side."""
    x0, x1 = extent
    if x1 - x0 < 6 or len(lines) < 5:
        return False, False
    s = float(np.median(np.diff(lines)))
    dot_rows = [(lines[1] + lines[2]) / 2, (lines[-3] + lines[-2]) / 2]

    def dots(a: int, b: int) -> bool:
        return all((gray[int(y - 4) : int(y + 5), max(0, a) : b] < 150).sum() >= 15 for y in dot_rows)

    return dots(int(x0 - 0.9 * s), x0 - 2), dots(x1 + 3, int(x1 + 0.9 * s))


def _erase_lines(ink: np.ndarray, spacing: float) -> np.ndarray:
    """Remove long horizontal (staff) and vertical (barline) strokes from an ink mask."""
    k = max(15, int(spacing * 2))
    horiz = cv2.morphologyEx(ink, cv2.MORPH_OPEN, cv2.getStructuringElement(cv2.MORPH_RECT, (k, 1)))
    vert = cv2.morphologyEx(ink, cv2.MORPH_OPEN, cv2.getStructuringElement(cv2.MORPH_RECT, (1, k)))
    out = ink & ~horiz & ~vert
    return cv2.morphologyEx(out, cv2.MORPH_CLOSE, np.ones((3, 1), np.uint8))


def _feature(gray: np.ndarray, cx: float, cy: float, s: float) -> np.ndarray:
    """Fixed-scale window around a glyph centre (keeps aspect: '1' stays narrow)."""
    hw, hh = int(0.45 * s), int(0.55 * s)
    x0, y0 = int(cx) - hw, int(cy) - hh
    pad = cv2.copyMakeBorder(gray, 50, 50, 50, 50, cv2.BORDER_REPLICATE)
    win = pad[y0 + 50 : y0 + 50 + 2 * hh, x0 + 50 : x0 + 50 + 2 * hw].astype(np.float32)
    win = cv2.resize(win, (FEAT_W, FEAT_H), interpolation=cv2.INTER_AREA)
    win = 255 - win  # ink = high
    win -= np.median(win)  # remove background (white or highlight yellow)
    win = np.clip(win, 0, None)
    n = np.linalg.norm(win)
    return (win / n).ravel() if n else win.ravel()


# ---------------------------------------------------------------- OCR helpers


def _tess(crop: np.ndarray, whitelist: str, psm: int, scale: float = 3) -> str:
    crop = cv2.resize(crop, None, fx=scale, fy=scale, interpolation=cv2.INTER_CUBIC)
    _, crop = cv2.threshold(crop, 0, 255, cv2.THRESH_BINARY + cv2.THRESH_OTSU)
    crop = cv2.copyMakeBorder(crop, 30, 30, 30, 30, cv2.BORDER_CONSTANT, value=255)
    return tess.ocr(crop, psm, whitelist)


def _crop(gray: np.ndarray, box: tuple[int, int, int, int], pad: int = 4) -> np.ndarray:
    x, y, w, h = box
    return gray[max(0, y - pad) : y + h + pad, max(0, x - pad) : x + w + pad]


def _boxes_union(boxes) -> tuple[int, int, int, int]:
    x0, y0 = min(b[0] for b in boxes), min(b[1] for b in boxes)
    x1, y1 = max(b[0] + b[2] for b in boxes), max(b[1] + b[3] for b in boxes)
    return (x0, y0, x1 - x0, y1 - y0)


# ---------------------------------------------------------------- per-strip analysis


def analyse_strip(img_bgr: np.ndarray) -> StripTab:
    """Geometry + candidate glyphs + bar numbers + chord names. Digits are classified later."""
    gray = cv2.cvtColor(img_bgr, cv2.COLOR_BGR2GRAY)
    lines = find_staff_lines(gray)
    s = float(np.median(np.diff(lines)))
    extents = find_barlines(gray, lines)
    barlines = [(a + b) // 2 for a, b in extents]
    marks = [repeat_marks(gray, lines, e) for e in extents]

    ink = ink_mask(img_bgr, INK_THRESHOLD).astype(np.uint8)
    clean = _erase_lines(ink, s)

    # --- candidate glyphs inside the staff
    top, bot = lines[0] - 0.5 * s, lines[-1] + 0.5 * s
    n, _, stats, _ = cv2.connectedComponentsWithStats(clean, connectivity=8)
    clef_end = barlines[0] + 2.2 * s if barlines else 0
    comps = []
    for i in range(1, n):
        x, y, w, h, area = (int(v) for v in stats[i])
        cx, cy = x + w / 2, y + h / 2
        if top < cy < bot and cx > clef_end and area >= 15 and w < 1.2 * s and 0.45 * s < h < 1.3 * s:
            comps.append((x, y, w, h, cx, cy))
    digit_h = float(np.median([c[3] for c in comps])) if comps else s * 0.8
    glyphs: list[Glyph] = []
    for x, y, w, h, cx, cy in comps:
        if h > 1.15 * digit_h and w < 0.4 * s:
            kind = "paren"  # taller than digits and thin
        elif h < 1.15 * digit_h:
            kind = "digit"
        else:  # time signature, clef letters
            continue
        string = int(np.argmin([abs(cy - ly) for ly in lines])) + 1
        glyphs.append(
            Glyph((x, y, w, h), string, _feature(gray, cx, cy, s), _crop(gray, (x, y, w, h)), kind)
        )

    # --- bars + bar numbers (small grey digits above the top line, around each barline)
    bars = [
        Bar(None, barlines[i], barlines[i + 1], repeat_start=marks[i][1], repeat_end=marks[i + 1][0])
        for i in range(len(barlines) - 1)
    ]
    num_y0, num_y1 = int(lines[0] - 1.6 * s), int(lines[0] - 0.3 * s)
    num_ink = clean[num_y0:num_y1]
    n, _, nstats, _ = cv2.connectedComponentsWithStats(num_ink, connectivity=8)
    num_glyphs = [tuple(int(v) for v in nstats[i][:4]) for i in range(1, n) if nstats[i][4] > 8]
    for bar in bars:
        # first bar of a page: number may be shifted right past the clef
        near = [g for g in num_glyphs if bar.x0 - s < g[0] < bar.x0 + (3.5 * s if bar is bars[0] else s)]
        if near:
            bx, by, bw, bh = _boxes_union(near)
            t = _tess(_crop(gray, (bx, by + num_y0, bw, bh)), "0123456789", psm=7, scale=4)
            bar.number = int(t) if t.isdigit() else None

    # --- chord names (bold text row above the bar numbers)
    chord_ink = clean[: int(lines[0] - 1.3 * s)]
    n, _, cstats, _ = cv2.connectedComponentsWithStats(chord_ink, connectivity=8)
    cg = sorted(
        (tuple(int(v) for v in cstats[i][:4]) for i in range(1, n) if cstats[i][4] > 20 and cstats[i][3] > 0.5 * s),
        key=lambda g: g[0],
    )
    groups: list[list[tuple]] = []
    for g in cg:
        if groups and g[0] - (groups[-1][-1][0] + groups[-1][-1][2]) < s * 0.5:
            groups[-1].append(g)
        else:
            groups.append([g])
    chord_boxes = []
    for grp in groups:
        box = _boxes_union(grp)
        t = _tess(_crop(gray, box, pad=6), "ABCDEFGmajsudi0123456789#b/+", psm=7, scale=2)
        if t:
            chord_boxes.append((box, t))
    for bar in bars:
        for box, t in chord_boxes:
            if bar.x0 - s < box[0] < bar.x1 - s:
                bar.chords.append((float(box[0]), t))

    return StripTab(lines, s, barlines, bars, glyphs, chord_boxes)


# ---------------------------------------------------------------- glyph classification


def classify_glyphs(glyphs: list[Glyph], min_sim: float = 0.75) -> None:
    """Label digit glyphs in place. Unrecognised glyphs get label ''."""
    digits = [g for g in glyphs if g.kind == "digit"]
    with ThreadPoolExecutor(8) as pool:
        a = list(pool.map(lambda g: _tess(g.crop, "0123456789", psm=10), digits))
        b = list(pool.map(lambda g: _tess(g.crop, "0123456789", psm=8), digits))
    seed_idx = [i for i, (x, y) in enumerate(zip(a, b)) if x == y and len(x) == 1]
    if not seed_idx:
        raise RuntimeError("No confidently recognised digits")
    feats = np.stack([g.feat for g in digits])
    seeds = feats[seed_idx]
    seed_labels = [a[i] for i in seed_idx]
    sims = feats @ seeds.T  # cosine similarity (features are L2-normalised)
    k = 5
    for i, g in enumerate(digits):
        order = np.argsort(-sims[i])[:k]
        if sims[i, order[0]] < min_sim:
            g.label = ""
            continue
        votes = Counter()
        for j in order:
            if sims[i, j] >= min_sim:
                votes[seed_labels[j]] += sims[i, j]
        g.label = votes.most_common(1)[0][0]
    for g in glyphs:
        if g.kind == "paren":
            g.label = "(" if g.feat.reshape(FEAT_H, FEAT_W)[:, : FEAT_W // 2].sum() < g.feat.reshape(FEAT_H, FEAT_W)[:, FEAT_W // 2 :].sum() else ")"


def build_bars(tab: StripTab) -> None:
    """Turn classified glyphs into notes/events per bar (in place)."""
    s = tab.spacing
    glyphs = sorted((g for g in tab.glyphs if g.label), key=lambda g: g.box[0])
    # join adjacent glyphs on the same string: "1"+"0" -> 10, "("+"7"+")" -> tied 7
    tokens: list[list[Glyph]] = []
    for g in glyphs:
        for tok in reversed(tokens[-6:]):
            last = tok[-1]
            if last.string == g.string and g.box[0] - (last.box[0] + last.box[2]) < 0.3 * s:
                tok.append(g)
                break
        else:
            tokens.append([g])
    notes = []
    for tok in tokens:
        text = "".join(g.label for g in tok)
        digits = "".join(c for c in text if c.isdigit())
        if not digits:
            continue
        box = _boxes_union([g.box for g in tok])
        notes.append(Note(int(digits), tok[0].string, box[0] + box[2] / 2, "(" in text or ")" in text, box))
    # Drop the clef/time-signature compartment (narrow and empty).
    tab.bars = [b for b in tab.bars if b.x1 - b.x0 > 5 * s or any(b.x0 < nt.x < b.x1 for nt in notes)]
    # Bars on a page are consecutive: fix misread bar numbers by voting on the offset.
    offsets = Counter(b.number - i for i, b in enumerate(tab.bars) if b.number is not None)
    if offsets:
        start = offsets.most_common(1)[0][0]
        for i, b in enumerate(tab.bars):
            b.number = start + i
    for bar in tab.bars:
        bar.events = []
        for nt in sorted((nt for nt in notes if bar.x0 < nt.x < bar.x1), key=lambda nt: nt.x):
            if bar.events and abs(bar.events[-1].x - nt.x) < s * 0.6:
                bar.events[-1].notes.append(nt)
            else:
                bar.events.append(Event(nt.x, [nt]))


def read_strips(images: list[np.ndarray]) -> list[StripTab]:
    tabs = [analyse_strip(im) for im in images]
    classify_glyphs([g for t in tabs for g in t.glyphs])
    for t in tabs:
        build_bars(t)
    return tabs


# ---------------------------------------------------------------- output helpers


def event_to_dsl(ev: Event) -> str:
    notes = sorted(ev.notes, key=lambda n: -n.string)  # low string first, like the ukulele tabs
    parts = [f"{'(' if n.tied else ''}{n.fret}{')' if n.tied else ''}/{n.string}" for n in notes]
    return parts[0] if len(parts) == 1 else "(" + " ".join(parts) + ")"


def bar_to_text(bar: Bar) -> str:
    out = []
    chords = list(bar.chords)
    for ev in bar.events:
        prefix = ""
        if chords and chords[0][0] < ev.x + 10:
            prefix = f"@{chords.pop(0)[1]} "
        out.append(prefix + event_to_dsl(ev))
    if bar.repeat_start:
        out.insert(0, "|:")
    if bar.repeat_end:
        out.append(f":|x{bar.repeat_count}")
    return " ".join(out)


def debug_overlay(img_bgr: np.ndarray, tab: StripTab) -> np.ndarray:
    """Original strip on top, detections drawn below it for side-by-side checking."""
    h, w = img_bgr.shape[:2]
    out = img_bgr.copy()
    for y in tab.lines:
        cv2.line(out, (0, int(y)), (w, int(y)), (255, 200, 0), 1)
    for x in tab.barlines:
        cv2.line(out, (x, 0), (x, h), (0, 160, 255), 2)
    for g in tab.glyphs:
        x, y, gw, gh = g.box
        color = (0, 180, 0) if g.label else (0, 0, 255)
        cv2.rectangle(out, (x - 2, y - 2), (x + gw + 2, y + gh + 2), color, 1)
    # reconstruction panel: what we read, drawn on clean lines at the same positions
    panel = np.full_like(img_bgr, 255)
    for y in tab.lines:
        cv2.line(panel, (0, int(y)), (w, int(y)), (190, 190, 190), 1)
    for x in tab.barlines:
        cv2.line(panel, (x, int(tab.lines[0])), (x, int(tab.lines[-1])), (0, 0, 0), 2)
    for bar in tab.bars:
        cv2.putText(panel, str(bar.number), (bar.x0 + 4, int(tab.lines[0] - 8)), 0, 0.5, (0, 0, 200), 1)
        for cx, name in bar.chords:
            cv2.putText(panel, name, (int(cx), int(tab.lines[0] - 30)), 0, 0.8, (200, 0, 200), 2)
        for ev in bar.events:
            for nt in ev.notes:
                txt = f"({nt.fret})" if nt.tied else str(nt.fret)
                y = int(tab.lines[nt.string - 1])
                (tw, th), _ = cv2.getTextSize(txt, 0, 0.6, 2)
                cv2.rectangle(panel, (int(nt.x - tw / 2) - 2, y - th // 2 - 2), (int(nt.x + tw / 2) + 2, y + th // 2 + 2), (255, 255, 255), -1)
                cv2.putText(panel, txt, (int(nt.x - tw / 2), y + th // 2), 0, 0.6, (200, 0, 0), 2)
    return np.vstack([out, panel])


# ---------------------------------------------------------------- pipeline step


def merge_bars(tabs: list[StripTab]) -> tuple[dict[int, Bar], list[tuple[int, int]]]:
    """Merge pages by bar number (first reading wins). Repeated pages double as a
    consistency check: returns (bars, [(bar number, page position) that disagree]).
    A repeat's play count is how many times the video shows its first bar."""
    merged: dict[int, Bar] = {}
    shown: Counter[int] = Counter()
    conflicts = []
    for i, tab in enumerate(tabs):
        for bar in tab.bars:
            if bar.number is None:
                continue
            shown[bar.number] += 1
            if bar.number not in merged:
                merged[bar.number] = bar
            elif bar_to_text(merged[bar.number]) != bar_to_text(bar):
                conflicts.append((bar.number, i))
    start = None
    for n, bar in sorted(merged.items()):
        if bar.repeat_start:
            start = n
        if bar.repeat_end:
            bar.repeat_count = max(2, shown[start]) if start is not None else 2
    return merged, conflicts


def format_bars(bars: dict[int, Bar]) -> str:
    return "".join(f"bar {n:>3}: {bar_to_text(b)}\n" for n, b in sorted(bars.items()))


def format_tab(bars: dict[int, Bar], tabs: list[StripTab], labels: list[str]) -> str:
    """The intermediate tab text: '== Section' headings (from the video labels), one
    block of bars per video page (blank line between), each bar only once."""
    out, seen, section = [], set(), None
    for tab, label in zip(tabs, labels):
        nums = [b.number for b in tab.bars if b.number in bars and b.number not in seen]
        if not nums:
            continue
        seen.update(nums)
        if label != section:
            out.append(f"\n== {label or 'Section'}\n")
            section = label
        else:
            out.append("\n")
        out += [f"bar {n:>3}: {bar_to_text(bars[n])}\n" for n in nums]
    return "".join(out).lstrip("\n")


def read_pages(pages, out_dir) -> str:
    """OCR all page strips; save overlays and the tab text (tab.txt). Returns the tab text."""
    from pathlib import Path

    out_dir = Path(out_dir)
    ocr_dir = out_dir / "ocr"
    ocr_dir.mkdir(exist_ok=True)
    images = [cv2.imread(p.strip) for p in pages]
    tabs = read_strips(images)

    overlays = []
    for p, im, tab in zip(pages, images, tabs):
        ov = debug_overlay(im, tab)
        cv2.imwrite(str(ocr_dir / f"page_{p.index:03d}.png"), ov)
        overlays.append(cv2.resize(ov, None, fx=0.5, fy=0.5))
    cv2.imwrite(str(out_dir / "ocr_sheet.jpg"), np.vstack(overlays), [cv2.IMWRITE_JPEG_QUALITY, 85])

    merged, conflicts = merge_bars(tabs)
    for num, page in conflicts:
        print(f"  ! bar {num} reads differently on page {pages[page].index}")
    text = format_tab(merged, tabs, [p.label for p in pages])
    (out_dir / "tab.txt").write_text(text)
    return text
