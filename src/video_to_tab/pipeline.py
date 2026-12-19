"""The whole pipeline as one function emitting progress events, shared by the CLI and
the web UI. A song lives in work/<video id>/; meta.json describes it."""

from __future__ import annotations

import json
import re
from dataclasses import asdict
from pathlib import Path
from typing import Callable

from .download import download
from .frames import extract_pages
from .ocr import read_pages
from .typst import compile_pdf, compile_svgs, slug, song_meta, to_typst

Emit = Callable[[dict], None]
STAGES = ["download", "pages", "ocr", "pdf"]


def video_id(url: str) -> str | None:
    m = re.search(r"(?:v=|youtu\.be/|shorts/|embed/)([\w-]{11})", url)
    return m[1] if m else (url if re.fullmatch(r"[\w-]{11}", url) else None)


def run(url: str, out: Path, emit: Emit = lambda e: None) -> Path:
    """Download + pages + OCR + PDF. Returns the song directory."""
    emit({"stage": "download", "progress": 0.0})
    video = download(url, out, on_progress=lambda f: emit({"stage": "download", "progress": f}))
    work = video.path.parent
    title, music, arranged = song_meta(video.title, video.uploader)
    meta = {
        "id": video.id,
        "url": f"https://www.youtube.com/watch?v={video.id}",
        "video_title": video.title,
        "uploader": video.uploader,
        "duration": video.duration,
        "title": title,
        "music": music,
        "arranged": arranged,
        "status": "processing",
    }
    _write_meta(work, meta)
    emit({"stage": "download", "progress": 1.0, "meta": meta})
    try:
        return _process(video, work, meta, emit)
    except Exception as e:
        meta.update(status="error", error=str(e))
        _write_meta(work, meta)
        raise


def _process(video, work: Path, meta: dict, emit: Emit) -> Path:

    emit({"stage": "pages", "progress": 0.0})
    pages = extract_pages(
        video.path,
        work,
        on_progress=lambda f: emit({"stage": "pages", "progress": f}),
        on_page=lambda p: emit({"stage": "pages", "page": {**asdict(p), "image": _rel(p.strip, work)}}),
    )
    warnings = []
    if pages and sum(p.end - p.start for p in pages) / len(pages) < 2.5:
        warnings.append("The tab seems to scroll continuously instead of flipping pages: this layout "
                        "is not supported yet, expect duplicated or garbled bars.")
    if not pages:
        warnings.append("No tab found in this video.")
    emit({"stage": "pages", "progress": 1.0, "count": len(pages), "warnings": warnings})

    emit({"stage": "ocr", "progress": 0.0})
    text = read_pages(pages, work) if pages else ""
    emit({"stage": "ocr", "progress": 1.0, "bars": sum(1 for line in text.splitlines() if line.startswith("bar"))})

    emit({"stage": "pdf", "progress": 0.0})
    error = build(work, text)
    meta.update(status="done" if not error else "error", warnings=warnings, error=error)
    _write_meta(work, meta)
    emit({"stage": "pdf", "progress": 1.0, "error": error})
    return work


def build(work: Path, text: str) -> str | None:
    """(Re)write tab.txt, song.typ and song.pdf from tab text. Returns an error or None."""
    meta = load_meta(work)
    (work / "tab.txt").write_text(text)
    typ = work / "song.typ"
    typ.write_text(to_typst(text, meta.get("title", ""), meta.get("music", ""), meta.get("arranged", "")))
    try:
        compile_pdf(typ)
        compile_svgs(typ, work / "preview")
    except RuntimeError as e:
        return str(e)
    return None


def load_meta(work: Path) -> dict:
    p = work / "meta.json"
    return json.loads(p.read_text()) if p.exists() else {"id": work.name, "title": work.name}


def update_meta(work: Path, **changes) -> dict:
    meta = load_meta(work) | changes
    _write_meta(work, meta)
    return meta


def _write_meta(work: Path, meta: dict) -> None:
    (work / "meta.json").write_text(json.dumps(meta, indent=2))


def _rel(path: str, work: Path) -> str:
    return str(Path(path).resolve().relative_to(work.resolve()))


def pdf_name(meta: dict) -> str:
    return f"{slug(meta.get('title', 'tab'))}.pdf"
