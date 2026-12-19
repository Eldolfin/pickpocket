"""Step 1: download a YouTube video locally with yt-dlp."""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

import yt_dlp


@dataclass
class DownloadedVideo:
    id: str
    title: str
    uploader: str
    duration: float
    width: int
    height: int
    path: Path


def download(url: str, out_dir: Path, max_height: int = 1080, on_progress=None) -> DownloadedVideo:
    """Download video (no audio needed) at up to `max_height`p into out_dir/<id>/video.<ext>.

    Higher resolution matters: tab digits are small, so OCR needs sharp frames.
    Re-running is cheap: yt-dlp skips the download if the file already exists.
    """
    out_dir.mkdir(parents=True, exist_ok=True)
    opts = {
        # Video-only stream is enough for frame extraction; prefer mp4 for ffmpeg/opencv.
        "format": (
            f"bestvideo[height<={max_height}][ext=mp4]/"
            f"bestvideo[height<={max_height}]/best[height<={max_height}]/best"
        ),
        "outtmpl": str(out_dir / "%(id)s" / "video.%(ext)s"),
        "noplaylist": True,
        "quiet": True,
        "no_warnings": True,
        "noprogress": True,
    }
    if on_progress:

        def hook(d: dict) -> None:
            total = d.get("total_bytes") or d.get("total_bytes_estimate")
            if d.get("status") == "downloading" and total:
                on_progress(d.get("downloaded_bytes", 0) / total)

        opts["progress_hooks"] = [hook]
    with yt_dlp.YoutubeDL(opts) as ydl:
        info = ydl.extract_info(url, download=True)
        path = Path(ydl.prepare_filename(info))

    return DownloadedVideo(
        id=info["id"],
        title=info.get("title", ""),
        uploader=info.get("uploader", ""),
        duration=float(info.get("duration") or 0),
        width=int(info.get("width") or 0),
        height=int(info.get("height") or 0),
        path=path,
    )
