"""Dump every digit glyph's OCR reads and feature (Python), to diff with the Rust port
(`cargo run -p vtt-core --example dump_glyphs`).

    uv run python scripts/dump_glyphs.py tests/cases/<id> > py_glyphs.json
"""

import json
import sys
from pathlib import Path

import cv2

from video_to_tab.ocr import _tess, analyse_strip

case = Path(sys.argv[1])
out = []
for i, p in enumerate(sorted((case / "strips").glob("*.webp"))):
    t = analyse_strip(cv2.imread(str(p)))
    for g in t.glyphs:
        if g.kind != "digit":
            continue
        a = _tess(g.crop, "0123456789", psm=10)
        b = _tess(g.crop, "0123456789", psm=8)
        out.append([i, list(map(int, g.box)), a, b, [round(float(v), 5) for v in g.feat]])
json.dump(out, sys.stdout)
