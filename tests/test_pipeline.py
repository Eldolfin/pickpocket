"""Offline end-to-end tests driven by data in tests/cases/<video id>/ (see README there)."""

import json
import re
import shutil
import subprocess
from pathlib import Path

import cv2
import pytest

from video_to_tab.frames import extract_pages
from video_to_tab.ocr import format_tab, merge_bars, read_strips
from video_to_tab.typst import song_meta, to_typst

CASES = sorted(p for p in (Path(__file__).parent / "cases").iterdir() if (p / "case.json").exists())


@pytest.fixture(scope="module", params=CASES, ids=lambda p: p.name)
def case(request):
    return request.param


def load(case: Path) -> dict:
    return json.loads((case / "case.json").read_text())


@pytest.fixture(scope="module")
def ocr_text(case):
    tabs = read_strips([cv2.imread(str(p)) for p in sorted((case / "strips").glob("*.webp"))])
    bars, _ = merge_bars(tabs)
    return format_tab(bars, tabs, [p[2] for p in load(case)["pages"]])


def without_chords(text: str) -> str:
    return re.sub(r"@\S+ ", "", text)


def test_pages(case, tmp_path):
    data = load(case)
    got = [[p.start, p.end, p.label] for p in extract_pages(case / "video.mp4", tmp_path)]
    assert len(got) == len(data["pages"])
    tol = data["time_tolerance"]
    for g, e in zip(got, data["pages"]):
        assert abs(g[0] - e[0]) <= tol and abs(g[1] - e[1]) <= tol and g[2] == e[2], (g, e)


def test_ocr_notes(case, ocr_text):
    """Notes, bars, repeats, sections."""
    assert without_chords(ocr_text) == without_chords((case / "tab.txt").read_text())


def test_ocr_chords(case, ocr_text, request):
    if reason := load(case).get("known_chord_errors"):
        request.applymarker(pytest.mark.xfail(reason=reason, strict=True))
    assert ocr_text == (case / "tab.txt").read_text()


def test_typst(case, tmp_path):
    data = load(case)
    typ = to_typst((case / "tab.txt").read_text(), *song_meta(data["title"], data["uploader"]))
    assert typ == (case / "song.typ").read_text()
    if shutil.which("typst"):
        (tmp_path / "song.typ").write_text(typ)
        r = subprocess.run(["typst", "compile", str(tmp_path / "song.typ")], capture_output=True, text=True)
        assert r.returncode == 0, r.stderr
