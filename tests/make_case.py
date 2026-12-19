"""Turn a video processed by the tool (work/<id>/) into a test case (tests/cases/<id>/).

    uv run python tests/make_case.py <video id> [--title ... --uploader ...]

The expected outputs are a snapshot of what the tool produces now: review them
(contact_sheet.jpg, ocr_sheet.jpg, the PDF) and fix tab.txt by hand where it's wrong.
"""

import argparse
import json
import shutil
import subprocess
from pathlib import Path

import tempfile
from dataclasses import asdict

import cv2

from video_to_tab.frames import detect_strip, extract_pages
from video_to_tab.ocr import format_tab, merge_bars, read_strips
from video_to_tab.typst import song_meta, to_typst

ROOT = Path(__file__).parent.parent


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("id")
    args = ap.parse_args()
    work, case = ROOT / "work" / args.id, ROOT / "tests" / "cases" / args.id
    case.mkdir(parents=True, exist_ok=True)
    info = json.loads(subprocess.run(
        ["uv", "run", "yt-dlp", "-j", "--skip-download", args.id], capture_output=True, text=True, check=True,
    ).stdout)

    # small offline clip: just the tab strip + the label area above it, 4 fps, no audio
    cap = cv2.VideoCapture(str(work / "video.mp4"))
    w, h = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH)), int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
    top = max(0, detect_strip(cap) - w * 9 // 192 - 8) // 2 * 2
    subprocess.run([
        "ffmpeg", "-loglevel", "error", "-y", "-i", str(work / "video.mp4"), "-an", "-r", "4",
        "-vf", f"crop={w}:{h - top}:0:{top}", "-c:v", "libx264", "-crf", "30", "-g", "8", "-preset", "slow",  # keyframe every 2s: fast seeking
        str(case / "video.mp4"),
    ], check=True)

    # expected pages/labels: what the tool reads from the clip itself (the test's input)
    pages = [asdict(p) for p in extract_pages(case / "video.mp4", Path(tempfile.mkdtemp()))]
    work_pages = json.loads((work / "pages.json").read_text())
    if len(work_pages) != len(pages):
        raise SystemExit(f"clip gives {len(pages)} pages but the full video {len(work_pages)}")
    shutil.rmtree(case / "strips", ignore_errors=True)
    (case / "strips").mkdir()
    for p in work_pages:
        cv2.imwrite(str(case / "strips" / f"page_{p['index']:03d}.webp"), cv2.imread(p["strip"]), [cv2.IMWRITE_WEBP_QUALITY, 101])  # lossless

    title, music, arranged = song_meta(info["title"], info.get("uploader", ""))
    data = {
        "url": f"https://www.youtube.com/watch?v={args.id}",
        "title": info["title"],
        "uploader": info.get("uploader", ""),
        "time_tolerance": 1.0,
        "pages": [[p["start"], p["end"], p["label"]] for p in pages],
    }
    text = json.dumps(data, indent=2)
    import re
    text = re.sub(r"\[\s+([\d.]+),\s+([\d.]+),\s+(\"[^\"]*\")\s+\]", r"[\1, \2, \3]", text)
    (case / "case.json").write_text(text + "\n")
    strips = sorted((case / "strips").glob("*.webp"))
    tabs = read_strips([cv2.imread(str(p)) for p in strips])
    tab = format_tab(merge_bars(tabs)[0], tabs, [p["label"] for p in pages])
    (case / "tab.txt").write_text(tab)
    (case / "song.typ").write_text(to_typst(tab, title, music, arranged))
    size = sum(f.stat().st_size for f in case.rglob("*") if f.is_file())
    print(f"{case}: {len(pages)} pages, {size / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
