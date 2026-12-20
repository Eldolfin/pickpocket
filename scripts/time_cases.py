"""Time the Python implementation's stages on every test case (compare with
`cargo run --release -p vtt-core --example time_cases`).

    uv run python scripts/time_cases.py
"""

import json
import subprocess
import tempfile
import time
from pathlib import Path

import cv2

from video_to_tab.frames import extract_pages
from video_to_tab.ocr import format_tab, merge_bars, read_strips
from video_to_tab.typst import song_meta, to_typst

for case in sorted(p for p in Path("tests/cases").iterdir() if (p / "case.json").exists()):
    data = json.loads((case / "case.json").read_text())
    t0 = time.perf_counter()
    extract_pages(case / "video.mp4", Path(tempfile.mkdtemp()))
    t1 = time.perf_counter()
    tabs = read_strips([cv2.imread(str(p)) for p in sorted((case / "strips").glob("*.webp"))])
    bars, _ = merge_bars(tabs)
    text = format_tab(bars, tabs, [p[2] for p in data["pages"]])
    t2 = time.perf_counter()
    d = Path(tempfile.mkdtemp())
    (d / "song.typ").write_text(to_typst(text, *song_meta(data["title"], data["uploader"])))
    subprocess.run(["typst", "compile", str(d / "song.typ")], capture_output=True, check=True)
    t3 = time.perf_counter()
    print(f"{case.name:<12} pages {t1 - t0:6.2f}s  ocr {t2 - t1:6.2f}s  typst {t3 - t2:5.2f}s  total {t3 - t0:6.2f}s")
