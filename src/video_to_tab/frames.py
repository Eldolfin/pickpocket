"""Step 2: extract one image per distinct tab "page" shown in the video.

The tab is a bright strip at the bottom of the frame. While a page is shown, a
coloured highlight box and a playhead move across it, so raw pixel diffs are
useless. Instead we compare only the *ink* (dark pixels: staff lines, digits,
chord names), which the light highlight/playhead don't affect.
"""

from __future__ import annotations

import json
from collections import Counter
from dataclasses import asdict, dataclass
from pathlib import Path

import cv2
import numpy as np

INK_THRESHOLD = 110  # gray level below which a pixel counts as ink
INK_CONTRAST = 70  # how much darker than its surroundings a pixel must be to count as ink
BRIGHT_THRESHOLD = 200  # gray level above which a pixel counts as strip background


@dataclass
class Page:
    index: int
    start: float  # seconds
    end: float
    strip: str  # path to cropped tab strip
    frame: str  # path to full frame (for debugging)
    label: str = ""  # section label shown above the tab ("Intro", "Verse 1", ...)


def _strip_top(gray: np.ndarray, min_height: int) -> int | None:
    """Return the y where the bright bottom strip starts, or None if there's none."""
    h = gray.shape[0]
    bright_rows = (gray > BRIGHT_THRESHOLD).mean(axis=1) > 0.6
    # Walk up from the bottom, tolerating short non-bright runs (staff/rhythm lines, digits).
    y, gap, top = h - 1, 0, None
    while y >= 0:
        if bright_rows[y]:
            top, gap = y, 0
        else:
            gap += 1
            if gap > gray.shape[1] // 75:  # ~25px at 1920 wide
                break
        y -= 1
    if top is None or h - top < min_height:
        return None
    return top


@dataclass
class Region:
    """Where the tab is in the frame. `invert`: light-on-dark tab, flipped to dark-on-light
    (lightness only, colours kept) so the rest of the pipeline sees the usual look."""

    top: int
    bottom: int
    invert: bool = False
    at_bottom: bool = True  # the classic layout: a light strip along the bottom edge

    def crop(self, frame: np.ndarray) -> np.ndarray:
        strip = frame[self.top : self.bottom]
        if not self.invert:
            return strip
        lab = cv2.cvtColor(strip, cv2.COLOR_BGR2LAB)
        lab[..., 0] = 255 - lab[..., 0]
        return cv2.cvtColor(lab, cv2.COLOR_LAB2BGR)


def _find_staff(gray: np.ndarray, dark_lines: bool) -> tuple[float, float] | None:
    """(first line y, spacing) of a 6-line staff: thin lines across most of the width."""
    g = gray.astype(np.int16)
    up, down = np.roll(g, 3, axis=0), np.roll(g, -3, axis=0)
    contrast = ((up + down) // 2 - g) if dark_lines else (g - (up + down) // 2)
    w = g.shape[1]
    score = (contrast[:, w // 10 : w - w // 10] > 20).mean(axis=1)
    score[:4] = score[-4:] = 0
    rows = np.flatnonzero(score > 0.4)
    groups: list[list[int]] = []
    for y in rows:
        if groups and y - groups[-1][-1] <= 2:
            groups[-1].append(int(y))
        else:
            groups.append([int(y)])
    centers = [float(np.mean(gr)) for gr in groups]
    best: list[float] = []
    for i in range(len(centers)):
        for j in range(i + 1, len(centers)):
            d = centers[j] - centers[i]
            if d < 6:
                continue
            run = [centers[i]]
            for c in centers[i + 1 :]:
                if abs(c - run[-1] - d) < 2.5:
                    run.append(c)
            if len(run) > len(best):
                best = run
    if len(best) < 6:
        return None
    return best[0], float(np.median(np.diff(best[:6])))


def detect_region(cap: cv2.VideoCapture, samples: int = 30) -> Region:
    """The classic light strip at the bottom if there is one; otherwise wherever a 6-line
    staff is visible (tab in the middle of the screen, light-on-dark tab, ...)."""
    h = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
    try:
        return Region(detect_strip(cap, samples), h)
    except RuntimeError:
        pass
    n = int(cap.get(cv2.CAP_PROP_FRAME_COUNT))
    found: list[tuple[float, float, bool]] = []
    for i in np.linspace(0, n - 1, samples + 2)[1:-1]:
        cap.set(cv2.CAP_PROP_POS_FRAMES, int(i))
        ok, frame = cap.read()
        if not ok:
            continue
        gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
        for dark in (True, False):
            if staff := _find_staff(gray, dark):
                y, sp = staff
                # polarity from the staff's background: light-on-dark tab gets inverted
                band = gray[int(y) : int(y + 5 * sp)]
                found.append((y, sp, float(np.median(band)) < 110))
                break
    if not found:
        raise RuntimeError("Could not find a guitar tab (6-line staff) in the video")
    invert = Counter(f[2] for f in found).most_common(1)[0][0]
    ys = [f[0] for f in found if f[2] == invert]
    sp = float(np.median([f[1] for f in found if f[2] == invert]))
    y0 = float(np.median(ys))
    top = max(0, int(y0 - 3.5 * sp))
    bottom = min(h, int(y0 + 5 * sp + 3 * sp))
    return Region(top, bottom, invert, at_bottom=False)


def detect_strip(cap: cv2.VideoCapture, samples: int = 30) -> int:
    """Find the tab strip's top y by taking the median over frames sampled across the video."""
    n = int(cap.get(cv2.CAP_PROP_FRAME_COUNT))
    h = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
    tops = []
    for i in np.linspace(0, n - 1, samples + 2)[1:-1]:
        cap.set(cv2.CAP_PROP_POS_FRAMES, int(i))
        ok, frame = cap.read()
        if not ok:
            continue
        top = _strip_top(cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY), min_height=h // 10)
        if top is not None:
            tops.append(top)
    if not tops:
        raise RuntimeError("Could not find a tab strip at the bottom of the video")
    return int(np.median(tops))


def ink_mask(bgr: np.ndarray, threshold: int) -> np.ndarray:
    """Dark pixels, except the blue playhead line."""
    gray = cv2.cvtColor(bgr, cv2.COLOR_BGR2GRAY)
    return (gray < threshold) & ~playhead_mask(bgr)


def playhead_mask(bgr: np.ndarray) -> np.ndarray:
    """The blue playhead line. It is light blue in some videos (then digits under it stay
    dark and are not part of it) and dark blue in others (then the whole line is)."""
    gray = cv2.cvtColor(bgr, cv2.COLOR_BGR2GRAY)
    hsv = cv2.cvtColor(bgr, cv2.COLOR_BGR2HSV)
    blue = (hsv[..., 0] > 70) & (hsv[..., 0] < 135) & (hsv[..., 1] > 15)
    count = blue.sum(axis=0)
    line_cols = count > 0.5 * bgr.shape[0]  # columns the playhead runs through
    mean_gray = (gray * blue).sum(axis=0) / np.maximum(count, 1)
    dark_cols = line_cols & (mean_gray < 140)
    return blue & ((gray > 120) | dark_cols[None, :])


def _ink(strip_bgr: np.ndarray) -> np.ndarray:
    """Downscaled binary ink mask, slightly dilated to tolerate compression jitter."""
    h, w = strip_bgr.shape[:2]
    if w > 1000:
        strip_bgr = cv2.resize(strip_bgr, (w // 2, h // 2), interpolation=cv2.INTER_AREA)
    # Ink = strong contrast with the local background (not a fixed grey level): a coloured
    # highlight box darkens light-grey digits, which must not make them count as new ink.
    gray = cv2.cvtColor(strip_bgr, cv2.COLOR_BGR2GRAY).astype(np.int16)
    background = cv2.dilate(gray, np.ones((9, 9), np.uint8))
    mask = ((background - gray) > INK_CONTRAST) & ink_mask(strip_bgr, 256)  # 256: only drops the playhead
    return cv2.dilate(mask.astype(np.uint8), np.ones((3, 3), np.uint8)).astype(bool)


def _change(a: np.ndarray, b: np.ndarray, bands: int = 8) -> float:
    """How much the tab changed between two ink masks: the largest _diff over horizontal
    bands, so a change confined to one thin row (e.g. only the bar numbers, when a
    phrase repeats with identical notes) still counts as a new page."""
    h = a.shape[0]
    out = [0.0]
    for i in range(bands):
        sa, sb = a[i * h // bands : (i + 1) * h // bands], b[i * h // bands : (i + 1) * h // bands]
        if max(sa.sum(), sb.sum()) >= 30:  # ignore near-empty bands (noise)
            out.append(_diff(sa, sb))
    return max(out)


def _diff(a: np.ndarray, b: np.ndarray) -> float:
    """Fraction of ink that differs between two masks (0 = identical, 1 = disjoint)."""
    union = np.logical_or(a, b).sum()
    if union == 0:
        return 0.0
    return float(np.logical_xor(a, b).sum() / union)


def extract_pages(
    video: Path,
    out_dir: Path,
    sample_fps: float = 4.0,
    change_threshold: float = 0.65,
    min_duration: float = 1.0,
    on_progress=None,  # (fraction 0-1) while scanning the video
    on_page=None,  # (Page) as each page is saved
) -> list[Page]:
    cap = cv2.VideoCapture(str(video))
    fps = cap.get(cv2.CAP_PROP_FPS)
    region = detect_region(cap)
    top, height = region.top, region.bottom
    total_frames = int(cap.get(cv2.CAP_PROP_FRAME_COUNT))
    min_ink = 0.01  # below this, there's no tab displayed (e.g. title card)

    # 1. Sample frames and group consecutive ones with the same ink into segments.
    step = max(1, round(fps / sample_fps))
    segments: list[dict] = []  # {start, end, ref_mask, frames: [frame_idx]}
    cap.set(cv2.CAP_PROP_POS_FRAMES, 0)
    idx = 0
    while True:
        ok = cap.grab()
        if not ok:
            break
        if idx % step == 0:
            ok, frame = cap.retrieve()
            if not ok:
                break
            strip = region.crop(frame)
            mask = _ink(strip)
            t = idx / fps
            if on_progress and idx % (step * 20) == 0:
                on_progress(min(1.0, idx / max(1, total_frames)))
            if region.at_bottom:
                has_tab = mask.mean() > min_ink and _strip_top(
                    cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY), min_height=(height - top) // 2
                ) is not None
            else:
                has_tab = mask.mean() > min_ink and _find_staff(
                    cv2.cvtColor(strip, cv2.COLOR_BGR2GRAY), dark_lines=True
                ) is not None
            cur = segments[-1] if segments else None
            if not has_tab:
                if cur is not None and cur["mask"] is not None:
                    segments.append({"start": t, "end": t, "mask": None, "frames": []})
            elif cur is None or cur["mask"] is None or _change(cur["last"], mask) > change_threshold:
                segments.append({"start": t, "end": t, "mask": mask, "last": mask, "frames": [idx]})
            else:  # compare consecutive samples: page flips are abrupt, playhead drift is not
                cur["frames"].append(idx)
                cur["last"] = mask
            if segments:
                segments[-1]["end"] = t
        idx += 1

    # 2. Keep stable tab segments; merge a segment into the previous one if it's the same
    #    page (happens when a short transition/fade split it).
    kept: list[dict] = []
    for seg in segments:
        if seg["mask"] is None or seg["end"] - seg["start"] < min_duration:
            continue
        if kept and _change(kept[-1]["last"], seg["mask"]) <= change_threshold:
            kept[-1]["end"] = seg["end"]
            kept[-1]["frames"] += seg["frames"]
            kept[-1]["last"] = seg["last"]
        else:
            kept.append(seg)

    # 3. Per page: the strip is the per-pixel median of a few frames spread over the page.
    #    The playhead and highlight move while the tab stays, so the median keeps only the
    #    tab (a single frame would lose the digits hidden under the playhead).
    frames_dir = out_dir / "frames"
    frames_dir.mkdir(parents=True, exist_ok=True)
    for old in frames_dir.glob("*"):
        old.unlink()
    pages: list[Page] = []
    for i, seg in enumerate(kept):
        idxs = seg["frames"]
        picks = sorted({idxs[int(k)] for k in np.linspace(len(idxs) * 0.1, len(idxs) * 0.9 - 1, 5).clip(0)})
        frames = []
        for f_idx in picks:
            cap.set(cv2.CAP_PROP_POS_FRAMES, f_idx)
            ok, f = cap.read()
            if ok:
                frames.append(f)
        if not frames:
            continue
        strip = np.median(np.stack([region.crop(f) for f in frames]), axis=0).astype(np.uint8)
        strip_path = frames_dir / f"page_{i:03d}_strip.png"
        frame_path = frames_dir / f"page_{i:03d}_frame.jpg"
        cv2.imwrite(str(strip_path), strip)
        cv2.imwrite(str(frame_path), frames[len(frames) // 2], [cv2.IMWRITE_JPEG_QUALITY, 90])
        # the label OCR is a bit noisy: vote over the same frames
        votes = [read_label(f, top) for f in frames]
        label = Counter(v for v in votes if v).most_common(1)[0][0] if any(votes) else ""
        pages.append(Page(i, round(seg["start"], 2), round(seg["end"], 2), str(strip_path), str(frame_path), label))
        if on_page:
            on_page(pages[-1])
    cap.release()

    (out_dir / "pages.json").write_text(json.dumps([asdict(p) for p in pages], indent=2))
    _contact_sheet(pages, out_dir / "contact_sheet.jpg")
    return pages


def read_label(frame: np.ndarray, strip_top: int) -> str:
    """OCR the section label just above the tab strip, bottom-left. Styles differ between
    videos (white outlined text, dark text on a light box), so try both polarities."""
    from . import tess

    h, w = frame.shape[:2]
    crop = frame[max(0, strip_top - w * 9 // 192) : strip_top, : w // 4]  # ~90px tall at 1920 wide
    if crop.size == 0:
        return ""
    hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)
    white_text = (hsv[..., 2] > 200) & (hsv[..., 1] < 60)
    dark_text = (hsv[..., 2] < 110) & (hsv[..., 1] < 80)
    scale = 2 * 1920 / w
    for text_mask in (white_text, dark_text):
        img = np.where(text_mask, 0, 255).astype(np.uint8)  # black text on white
        img = cv2.resize(img, None, fx=scale, fy=scale, interpolation=cv2.INTER_CUBIC)
        img = cv2.copyMakeBorder(img, 20, 20, 20, 20, cv2.BORDER_CONSTANT, value=255)
        text = tess.ocr(img, psm=7)
        if label := _clean_label(" ".join(t for t in text.split() if any(c.isalnum() for c in t))):
            return label
    return ""


SECTION_WORDS = set(
    """intro outro verse chorus pre-chorus prechorus post-chorus refrain reff ref bridge solo riff
    interlude instrumental part section theme coda ending break hook breakdown""".split()
)


def _clean_label(text: str) -> str:
    """Keep '<section word> [number]' and drop anything else (OCR noise from the video).
    Also fixes the classic 1 -> l/I/| confusion: "Versel", "Verse l" -> "Verse 1"."""
    tokens = text.replace("|", " | ").split()
    for i, t in enumerate(tokens):
        word, number = t, ""
        if t[-1:] in ("l", "I") and t[:-1].lower() in SECTION_WORDS:
            word, number = t[:-1], "1"
        if word.lower() not in SECTION_WORDS:
            continue
        if not number and i + 1 < len(tokens):
            nxt = tokens[i + 1]
            number = "1" if nxt in ("l", "I", "|") else nxt if nxt.isdigit() else ""
        label = word[:1].upper() + word[1:].lower()
        return f"{label} {number}".strip()
    return ""


def _contact_sheet(pages: list[Page], path: Path, width: int = 960) -> None:
    """Stack all strips vertically with a timestamp label for quick visual review."""
    rows = []
    for p in pages:
        img = cv2.imread(p.strip)
        img = cv2.resize(img, (width, int(img.shape[0] * width / img.shape[1])))
        label = np.full((28, width, 3), 40, np.uint8)
        text = f"#{p.index}  {p.start:.1f}s - {p.end:.1f}s"
        cv2.putText(label, text, (8, 20), cv2.FONT_HERSHEY_SIMPLEX, 0.6, (255, 255, 255), 1, cv2.LINE_AA)
        rows += [label, img]
    if rows:
        cv2.imwrite(str(path), np.vstack(rows), [cv2.IMWRITE_JPEG_QUALITY, 85])
