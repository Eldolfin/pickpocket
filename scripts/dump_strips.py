"""Dump the Python OCR intermediates of a case's strips as JSON (for diffing with the
Rust port: `cargo run -p vtt-core --example dump_strips`).

    uv run python scripts/dump_strips.py tests/cases/<id> > py.json
"""

import json
import sys
from pathlib import Path

import cv2

from video_to_tab.ocr import read_strips

case = Path(sys.argv[1])
paths = sorted((case / "strips").glob("*.webp"))
tabs = read_strips([cv2.imread(str(p)) for p in paths])
out = []
for t in tabs:
    out.append({
        "size": [t.image.shape[1], t.image.shape[0]],
        "lines": [round(float(y), 3) for y in t.lines],
        "spacing": round(float(t.spacing), 3),
        "barlines": [int(x) for x in t.barlines],
        "bars": [[b.number, b.x0, b.x1, b.repeat_start, b.repeat_end, [c[1] for c in b.chords]] for b in t.bars],
        "glyphs": [[list(map(int, g.box)), g.string, g.kind, g.label] for g in t.glyphs],
    })
json.dump(out, sys.stdout)
