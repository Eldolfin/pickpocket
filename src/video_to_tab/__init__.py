import argparse
from pathlib import Path

from .download import download
from .frames import extract_pages
from .ocr import read_pages
from .typst import compile_pdf, slug, song_meta, to_typst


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
    if pages and sum(p.end - p.start for p in pages) / len(pages) < 2.5:
        print("  ! the tab seems to scroll continuously instead of flipping pages; this layout")
        print("    is not supported yet, expect duplicated or garbled bars")

    text = read_pages(pages, work)
    print(f"Tab text -> {work / 'tab.txt'}  (OCR check sheet: {work / 'ocr_sheet.jpg'})")

    title, music, arranged = song_meta(video.title, video.uploader)
    typ = work / f"{slug(title)}.typ"
    typ.write_text(to_typst(text, title, music, arranged))
    print(f"Typst -> {typ}")
    print(f"PDF -> {compile_pdf(typ)}")
