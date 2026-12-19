import argparse
from pathlib import Path

from .download import download


def main() -> None:
    parser = argparse.ArgumentParser(description="YouTube guitar tutorial -> Typst tab")
    parser.add_argument("url", help="YouTube video URL")
    parser.add_argument("-o", "--out", type=Path, default=Path("work"), help="work directory")
    args = parser.parse_args()

    video = download(args.url, args.out)
    print(f"Downloaded: {video.title!r} by {video.uploader}")
    print(f"  {video.width}x{video.height}, {video.duration:.0f}s -> {video.path}")
