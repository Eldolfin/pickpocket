"""Dump OpenCV reference outputs for the Rust ports in crates/vtt-core/src/cv.rs.

    uv run python scripts/dump_cv_vectors.py   # -> crates/vtt-core/tests/data/cv.json
"""

import json
from pathlib import Path

import cv2
import numpy as np

rng = np.random.default_rng(42)


def img(h, w, c=None):
    """Smooth-ish random image with sharp edges (like text on a strip)."""
    shape = (h, w) if c is None else (h, w, c)
    base = rng.integers(0, 256, shape).astype(np.float32)
    base = cv2.GaussianBlur(base, (3, 3), 0)
    edges = rng.random(shape) < 0.2
    base[edges] = rng.choice([0, 255], edges.sum())
    return base.clip(0, 255).astype(np.uint8)


def enc(a):
    a = np.asarray(a)
    return {"shape": list(a.shape), "data": a.ravel().tolist()}


out = {}
bgr = img(17, 23, 3)
out["bgr"] = enc(bgr)
out["gray"] = enc(cv2.cvtColor(bgr, cv2.COLOR_BGR2GRAY))
out["hsv"] = enc(cv2.cvtColor(bgr, cv2.COLOR_BGR2HSV))
allpx = np.array([[[b, g, r] for b in range(0, 256, 15) for g in range(0, 256, 17) for r in range(0, 256, 5)]], np.uint8)
out["hsv_all_src"] = enc(allpx)
out["hsv_all"] = enc(cv2.cvtColor(allpx, cv2.COLOR_BGR2HSV))

area = []
for (h, w, c, dw, dh) in [(37, 60, 3, 30, 18), (36, 60, 3, 30, 18), (29, 41, 1, 13, 10), (20, 20, 1, 7, 6)]:
    src = img(h, w, c if c > 1 else None)
    area.append({"src": enc(src), "dw": dw, "dh": dh, "out": enc(cv2.resize(src, (dw, dh), interpolation=cv2.INTER_AREA))})
out["area"] = area

area_up = []
for (h, w) in [(22, 18), (20, 16), (24, 20), (22, 20)]:
    src = img(h, w).astype(np.float32) * 0.73
    area_up.append({"src": enc(src), "out": enc(cv2.resize(src, (20, 26), interpolation=cv2.INTER_AREA))})
out["area_up"] = area_up

cubic = []
for (h, w, c, f) in [(12, 9, 1, 3.0), (11, 15, 1, 4.0), (9, 40, 1, 2.0), (25, 37, 3, 21.5 / 23.4), (13, 21, 3, 21.5 / 19.6), (14, 20, 1, 2 * 1920 / 1280)]:
    src = img(h, w, c if c > 1 else None)
    cubic.append({"src": enc(src), "f": f, "out": enc(cv2.resize(src, None, fx=f, fy=f, interpolation=cv2.INTER_CUBIC))})
out["cubic"] = cubic

otsu = []
for _ in range(5):
    src = img(19, 31)
    t, th = cv2.threshold(src, 0, 255, cv2.THRESH_BINARY + cv2.THRESH_OTSU)
    otsu.append({"src": enc(src), "t": t, "out": enc(th)})
out["otsu"] = otsu

mask = (img(40, 50) < 90).astype(np.uint8)
out["mask"] = enc(mask)
out["open_h"] = enc(cv2.morphologyEx(mask, cv2.MORPH_OPEN, cv2.getStructuringElement(cv2.MORPH_RECT, (4, 1))))
out["open_v"] = enc(cv2.morphologyEx(mask, cv2.MORPH_OPEN, cv2.getStructuringElement(cv2.MORPH_RECT, (1, 3))))
out["close_31"] = enc(cv2.morphologyEx(mask, cv2.MORPH_CLOSE, np.ones((3, 1), np.uint8)))
out["dilate_33"] = enc(cv2.dilate(mask, np.ones((3, 3), np.uint8)))
g16 = img(40, 50).astype(np.int16)
out["g16"] = enc(g16)
out["dilate_99"] = enc(cv2.dilate(g16, np.ones((9, 9), np.uint8)))
for conn in (4, 8):
    n, labels, stats, _ = cv2.connectedComponentsWithStats(mask, connectivity=conn)
    out[f"cc{conn}"] = enc(stats[1:])

Path("crates/vtt-core/tests/data/cv.json").write_text(json.dumps(out))
