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
    """Dark pixels, except the light-blue playhead (bluish and not very dark)."""
    gray = cv2.cvtColor(bgr, cv2.COLOR_BGR2GRAY)
    hsv = cv2.cvtColor(bgr, cv2.COLOR_BGR2HSV)
    playhead = (hsv[..., 0] > 70) & (hsv[..., 0] < 130) & (hsv[..., 1] > 15) & (gray > 120)
    return (gray < threshold) & ~playhead


def _ink(strip_bgr: np.ndarray) -> np.ndarray:
    """Downscaled binary ink mask, slightly dilated to tolerate compression jitter."""
    h, w = strip_bgr.shape[:2]
    if w > 1000:
        strip_bgr = cv2.resize(strip_bgr, (w // 2, h // 2), interpolation=cv2.INTER_AREA)
    mask = ink_mask(strip_bgr, INK_THRESHOLD).astype(np.uint8)
    return cv2.dilate(mask, np.ones((3, 3), np.uint8)).astype(bool)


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
    change_threshold: float = 0.25,
    min_duration: float = 1.0,
) -> list[Page]:
    cap = cv2.VideoCapture(str(video))
    fps = cap.get(cv2.CAP_PROP_FPS)
    height = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
    top = detect_strip(cap)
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
            strip = frame[top:height]
            mask = _ink(strip)
            t = idx / fps
            has_tab = mask.mean() > min_ink and _strip_top(
                cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY), min_height=(height - top) // 2
            ) is not None
            cur = segments[-1] if segments else None
            if not has_tab:
                if cur is not None and cur["mask"] is not None:
                    segments.append({"start": t, "end": t, "mask": None, "frames": []})
            elif cur is None or cur["mask"] is None or _diff(cur["mask"], mask) > change_threshold:
                segments.append({"start": t, "end": t, "mask": mask, "frames": [idx]})
            else:
                cur["frames"].append(idx)
            if segments:
                segments[-1]["end"] = t
        idx += 1

    # 2. Keep stable tab segments; merge a segment into the previous one if it's the same
    #    page (happens when a short transition/fade split it).
    kept: list[dict] = []
    for seg in segments:
        if seg["mask"] is None or seg["end"] - seg["start"] < min_duration:
            continue
        if kept and _diff(kept[-1]["mask"], seg["mask"]) <= change_threshold:
            kept[-1]["end"] = seg["end"]
            kept[-1]["frames"] += seg["frames"]
        else:
            kept.append(seg)

    # 3. Save the middle frame of each segment (furthest from any transition).
    frames_dir = out_dir / "frames"
    frames_dir.mkdir(parents=True, exist_ok=True)
    for old in frames_dir.glob("*"):
        old.unlink()
    pages: list[Page] = []
    for i, seg in enumerate(kept):
        cap.set(cv2.CAP_PROP_POS_FRAMES, seg["frames"][len(seg["frames"]) // 2])
        ok, frame = cap.read()
        if not ok:
            continue
        strip_path = frames_dir / f"page_{i:03d}_strip.png"
        frame_path = frames_dir / f"page_{i:03d}_frame.jpg"
        cv2.imwrite(str(strip_path), frame[top:height])
        cv2.imwrite(str(frame_path), frame, [cv2.IMWRITE_JPEG_QUALITY, 90])
        # the label OCR is a bit noisy: vote over a few frames of the page
        votes = []
        for f_idx in seg["frames"][:: max(1, len(seg["frames"]) // 5)][:5]:
            cap.set(cv2.CAP_PROP_POS_FRAMES, f_idx)
            ok, f = cap.read()
            if ok:
                votes.append(read_label(f, top))
        label = Counter(v for v in votes if v).most_common(1)[0][0] if any(votes) else ""
        pages.append(Page(i, round(seg["start"], 2), round(seg["end"], 2), str(strip_path), str(frame_path), label))
    cap.release()

    (out_dir / "pages.json").write_text(json.dumps([asdict(p) for p in pages], indent=2))
    _contact_sheet(pages, out_dir / "contact_sheet.jpg")
    return pages


def read_label(frame: np.ndarray, strip_top: int) -> str:
    """OCR the section label: white outlined text just above the tab strip, bottom-left."""
    from . import tess

    h, w = frame.shape[:2]
    crop = frame[max(0, strip_top - w * 9 // 192) : strip_top, : w // 4]  # ~90px tall at 1920 wide
    if crop.size == 0:
        return ""
    hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)
    white = (hsv[..., 2] > 200) & (hsv[..., 1] < 60)
    img = np.where(white, 0, 255).astype(np.uint8)  # black text on white
    scale = 2 * 1920 / w
    img = cv2.resize(img, None, fx=scale, fy=scale, interpolation=cv2.INTER_CUBIC)
    img = cv2.copyMakeBorder(img, 20, 20, 20, 20, cv2.BORDER_CONSTANT, value=255)
    text = tess.ocr(img, psm=7)
    return _clean_label(" ".join(t for t in text.split() if any(c.isalnum() for c in t)))


SECTION_WORDS = "intro outro verse chorus pre-chorus prechorus bridge solo riff interlude part section theme".split()


def _clean_label(text: str) -> str:
    """Fix the classic 1 -> l/I/| confusion: "Versel", "Verse l" -> "Verse 1"."""
    words = []
    for t in text.split():
        if t in ("l", "I", "|"):
            t = "1"
        elif t[-1] in "lI|" and t[:-1].lower() in SECTION_WORDS:
            t = t[:-1] + " 1"
        words.append(t)
    text = " ".join(words)
    return text[:1].upper() + text[1:]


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
