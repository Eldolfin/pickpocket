"""Tesseract OCR in-process (tesserocr) instead of one `tesseract` subprocess per call:
same engine and model, ~10x faster when reading hundreds of tiny glyphs."""

from __future__ import annotations

import os
import re
import subprocess
import threading
from functools import cache

import numpy as np
import tesserocr

_local = threading.local()


@cache
def _tessdata() -> str:
    if os.environ.get("TESSDATA_PREFIX"):
        return os.environ["TESSDATA_PREFIX"]
    # Reuse the language data of the installed tesseract CLI.
    out = subprocess.run(["tesseract", "--list-langs"], capture_output=True, text=True).stdout
    m = re.search(r'"(.+?)"', out)
    if not m:
        raise RuntimeError("Could not locate tessdata; set TESSDATA_PREFIX")
    return m[1]


def _api(psm: int, whitelist: str) -> tesserocr.PyTessBaseAPI:
    """One engine per thread and config (engines aren't thread-safe, and init is slow)."""
    apis = _local.__dict__.setdefault("apis", {})
    key = (psm, whitelist)
    if key not in apis:
        api = tesserocr.PyTessBaseAPI(path=_tessdata(), lang="eng", psm=psm)
        # A subprocess starts fresh each call; a reused engine would otherwise adapt to
        # earlier images, making results depend on call order (non-deterministic with threads).
        api.SetVariable("classify_enable_learning", "0")
        if whitelist:
            api.SetVariable("tessedit_char_whitelist", whitelist)
        apis[key] = api
    return apis[key]


def ocr(img: np.ndarray, psm: int, whitelist: str = "") -> str:
    api = _api(psm, whitelist)
    img = np.ascontiguousarray(img, dtype=np.uint8)  # 8-bit grayscale
    api.SetImageBytes(img.tobytes(), img.shape[1], img.shape[0], 1, img.shape[1])
    return api.GetUTF8Text().strip()


def ocr_words(img: np.ndarray, psm: int, whitelist: str = "") -> list[tuple[str, int]]:
    """Words with tesseract's confidence (0-100)."""
    api = _api(psm, whitelist)
    img = np.ascontiguousarray(img, dtype=np.uint8)
    api.SetImageBytes(img.tobytes(), img.shape[1], img.shape[0], 1, img.shape[1])
    api.Recognize()
    return [(w, int(c)) for w, c in api.MapWordConfidences() if w.strip()]
