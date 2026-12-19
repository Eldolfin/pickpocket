"""End-to-end tests driven by data in tests/cases/<video id>/:
  case.json  - url, title, expected tab pages [[start, end], ...] in seconds
  strips/    - tab strip images (input of the OCR step)
  bars.txt   - expected tab, one bar per line: "bar N: @Chord fret/string (chord notes) ..."
Tests marked `network` download the video (cached in work/); skip with `-m "not network"`.
"""

import json
import re
from pathlib import Path

import cv2
import pytest

from video_to_tab.download import download
from video_to_tab.frames import extract_pages
from video_to_tab.ocr import format_bars, merge_bars, read_strips

CASES = sorted(p for p in (Path(__file__).parent / "cases").iterdir() if (p / "case.json").exists())
WORK = Path(__file__).parent.parent / "work"


def load(case: Path) -> dict:
    return json.loads((case / "case.json").read_text())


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


@pytest.mark.network
def test_download_and_pages(case):
    data = load(case)
    video = download(data["url"], WORK)
    assert video.title == data["title"]
    assert video.height >= 720
    pages = extract_pages(video.path, video.path.parent)
    got = [[p.start, p.end] for p in pages]
    assert len(got) == len(data["pages"])
    tol = data["time_tolerance"]
    for g, e in zip(got, data["pages"]):
        assert abs(g[0] - e[0]) <= tol and abs(g[1] - e[1]) <= tol, (g, e)


def test_ocr_notes(case, ocr_lines):
    assert strip_chords(ocr_lines) == strip_chords(expected_lines(case))


@pytest.mark.xfail(reason="chord-name OCR: Em read as E, D/F# as D/F", strict=True)
def test_ocr_chords(case, ocr_lines):
    assert ocr_lines == expected_lines(case)
