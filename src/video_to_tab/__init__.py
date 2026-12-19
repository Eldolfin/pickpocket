import argparse
from pathlib import Path

from .download import download
from .frames import extract_pages
from .ocr import read_pages


def main() -> None:
    parser = argparse.ArgumentParser(description="YouTube guitar tutorial -> Typst tab")
    parser.add_argument("url", help="YouTube video URL")
    parser.add_argument("-o", "--out", type=Path, default=Path("work"), help="work directory")
    args = parser.parse_args()

    video = download(args.url, args.out)
    print(f"Downloaded: {video.title!r} by {video.uploader}")
    print(f"  {video.width}x{video.height}, {video.duration:.0f}s -> {video.path}")

    work = video.path.parent
    pages = extract_pages(video.path, work)
    print(f"Extracted {len(pages)} tab pages -> {work / 'frames'}")
    for p in pages:
        print(f"  #{p.index:<3} {p.start:7.1f}s - {p.end:7.1f}s")
    print(f"Contact sheet: {work / 'contact_sheet.jpg'}")

    bars = read_pages(pages, work)
    missing = sorted(set(range(1, max(bars) + 1)) - set(bars)) if bars else []
    print(f"Read {len(bars)} bars -> {work / 'bars.txt'}" + (f" (missing: {missing})" if missing else ""))
    print(f"OCR check sheet: {work / 'ocr_sheet.jpg'}")
