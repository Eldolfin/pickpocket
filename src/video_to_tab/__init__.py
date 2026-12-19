import argparse
import sys
from pathlib import Path


def main() -> None:
    if len(sys.argv) > 1 and sys.argv[1] == "serve":
        return serve(sys.argv[2:])
    parser = argparse.ArgumentParser(
        description="YouTube guitar tutorial -> Typst/PDF tab. `video-to-tab serve` starts the web UI."
    )
    parser.add_argument("url", help="YouTube video URL")
    parser.add_argument("-o", "--out", type=Path, default=Path("work"), help="work directory")
    args = parser.parse_args()

    from .pipeline import run

    last = {}

    def emit(e: dict) -> None:
        stage = e["stage"]
        if "meta" in e:
            m = e["meta"]
            print(f"Downloaded: {m['video_title']!r} by {m['uploader']} ({m['duration']:.0f}s)")
        elif "page" in e:
            p = e["page"]
            print(f"  page {p['index']:<3} {p['start']:7.1f}s - {p['end']:7.1f}s  {p['label']}")
        elif "count" in e:
            print(f"{e['count']} tab pages")
            for w in e["warnings"]:
                print(f"  ! {w}")
        elif "bars" in e:
            print(f"{e['bars']} bars read")
        elif stage == "pdf" and e["progress"] == 1.0:
            print(f"PDF failed: {e['error']}" if e["error"] else "PDF done")
        elif stage != last.get("stage"):
            print(f"[{stage}]")
        last["stage"] = stage

    work = run(args.url, args.out, emit)
    print(f"-> {work / 'song.pdf'}  (tab text: {work / 'tab.txt'}, checks: contact_sheet.jpg, ocr_sheet.jpg)")


def serve(argv: list[str]) -> None:
    parser = argparse.ArgumentParser(prog="video-to-tab serve", description="Start the web UI")
    parser.add_argument("-o", "--out", type=Path, default=Path("work"), help="work directory")
    parser.add_argument("--port", type=int, default=8737)
    parser.add_argument("--no-browser", action="store_true")
    args = parser.parse_args(argv)
    from .server import serve as run_server

    run_server(args.out, args.port, open_browser=not args.no_browser)
