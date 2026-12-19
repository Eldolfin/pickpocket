"""Offline end-to-end tests driven by data in tests/cases/<video id>/ (see README there)."""

import json
import re
from pathlib import Path

import cv2
import pytest

from video_to_tab.frames import extract_pages
from video_to_tab.ocr import format_bars, merge_bars, read_strips

CASES = sorted(p for p in (Path(__file__).parent / "cases").iterdir() if (p / "case.json").exists())


@pytest.fixture(scope="module", params=CASES, ids=lambda p: p.name)
def case(request):
    return request.param


@pytest.fixture(scope="module")
def ocr_lines(case):
    images = [cv2.imread(str(p)) for p in sorted((case / "strips").glob("*.png"))]
    bars, _ = merge_bars(read_strips(images))
    return format_bars(bars).splitlines()


def expected_lines(case):
    return (case / "bars.txt").read_text().splitlines()


def strip_chords(lines):
    return [re.sub(r"@\S+ ", "", line) for line in lines]


def test_pages(case, tmp_path):
    data = json.loads((case / "case.json").read_text())
    got = [[p.start, p.end] for p in extract_pages(case / "video.mp4", tmp_path)]
    assert len(got) == len(data["pages"])
    for g, e in zip(got, data["pages"]):
        assert abs(g[0] - e[0]) <= data["time_tolerance"] and abs(g[1] - e[1]) <= data["time_tolerance"], (g, e)


def test_ocr_notes(case, ocr_lines):
    assert strip_chords(ocr_lines) == strip_chords(expected_lines(case))


@pytest.mark.xfail(reason="chord-name OCR: bar 3 Em read as E, bar 37 D/F# as D/Fi", strict=True)
def test_ocr_chords(case, ocr_lines):
    assert ocr_lines == expected_lines(case)
