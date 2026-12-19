"""Web UI backend: a small JSON API + server-sent events for job progress, serving the
built front-end (ui/ -> src/video_to_tab/web/). Songs are the folders in the work dir."""

from __future__ import annotations

import asyncio
import json
import shutil
import threading
import traceback
import uuid
import webbrowser
from pathlib import Path

from fastapi import FastAPI, HTTPException
from fastapi.responses import FileResponse, StreamingResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel

from . import pipeline

WEB = Path(__file__).parent / "web"


class Job:
    def __init__(self, url: str):
        self.id = uuid.uuid4().hex[:8]
        self.url = url
        self.song_id = pipeline.video_id(url)
        self.events: list[dict] = []
        self.done = False

    def emit(self, event: dict) -> None:
        self.events.append(event)


class JobIn(BaseModel):
    url: str
    force: bool = False


class TabIn(BaseModel):
    text: str


class MetaIn(BaseModel):
    title: str
    music: str = ""
    arranged: str = ""


def create_app(work: Path) -> FastAPI:
    work.mkdir(parents=True, exist_ok=True)
    app = FastAPI(title="video-to-tab")
    jobs: dict[str, Job] = {}
    lock = threading.Lock()  # one pipeline at a time: it's CPU heavy

    def song_dir(song_id: str) -> Path:
        d = (work / song_id).resolve()
        if d.parent != work.resolve() or not d.is_dir():
            raise HTTPException(404, "no such song")
        return d

    def summary(d: Path) -> dict:
        meta = pipeline.load_meta(d)
        pages = json.loads((d / "pages.json").read_text()) if (d / "pages.json").exists() else []
        return {
            **meta,
            "id": d.name,
            "pages": len(pages),
            "thumbnail": f"https://i.ytimg.com/vi/{d.name}/mqdefault.jpg",
            "has_pdf": (d / "song.pdf").exists(),
            "running": any(j.song_id == d.name and not j.done for j in jobs.values()),
        }

    @app.get("/api/songs")
    def songs() -> list[dict]:
        dirs = [d for d in work.iterdir() if d.is_dir() and (d / "meta.json").exists()]
        return [summary(d) for d in sorted(dirs, key=lambda d: (d / "meta.json").stat().st_mtime, reverse=True)]

    @app.get("/api/songs/{song_id}")
    def song(song_id: str) -> dict:
        d = song_dir(song_id)
        pages = json.loads((d / "pages.json").read_text()) if (d / "pages.json").exists() else []
        for p in pages:
            p["image"] = f"frames/{Path(p['strip']).name}"
            p["ocr"] = f"ocr/page_{p['index']:03d}.png"
        return {
            **summary(d),
            "page_list": pages,
            "tab": (d / "tab.txt").read_text() if (d / "tab.txt").exists() else "",
            "typst": (d / "song.typ").read_text() if (d / "song.typ").exists() else "",
            "preview": preview(d),
        }

    def preview(d: Path) -> list[str]:
        return [f"preview/{p.name}" for p in sorted((d / "preview").glob("page-*.svg"))]

    @app.put("/api/songs/{song_id}/tab")
    def save_tab(song_id: str, body: TabIn) -> dict:
        d = song_dir(song_id)
        error = pipeline.build(d, body.text)
        return {"error": error, "preview": preview(d)}

    @app.put("/api/songs/{song_id}/meta")
    def save_meta(song_id: str, body: MetaIn) -> dict:
        d = song_dir(song_id)
        pipeline.update_meta(d, **body.model_dump())
        text = (d / "tab.txt").read_text() if (d / "tab.txt").exists() else ""
        return {"error": pipeline.build(d, text)}

    @app.delete("/api/songs/{song_id}")
    def delete(song_id: str) -> dict:
        shutil.rmtree(song_dir(song_id))
        return {}

    @app.get("/api/songs/{song_id}/download")
    def download_pdf(song_id: str) -> FileResponse:
        d = song_dir(song_id)
        if not (d / "song.pdf").exists():
            raise HTTPException(404, "no PDF yet")
        return FileResponse(d / "song.pdf", filename=pipeline.pdf_name(pipeline.load_meta(d)))

    @app.get("/files/{song_id}/{path:path}")
    def files(song_id: str, path: str) -> FileResponse:
        d = song_dir(song_id)
        f = (d / path).resolve()
        if d not in f.parents or not f.is_file():
            raise HTTPException(404)
        return FileResponse(f, headers={"Cache-Control": "no-cache"})

    @app.post("/api/jobs")
    def start(body: JobIn) -> dict:
        song_id = pipeline.video_id(body.url)
        if not song_id:
            raise HTTPException(400, "That doesn't look like a YouTube video URL")
        for j in jobs.values():
            if j.song_id == song_id and not j.done:
                return {"job": j.id, "song": song_id}
        if not body.force and (work / song_id / "song.pdf").exists():
            return {"job": None, "song": song_id}
        job = Job(body.url)
        jobs[job.id] = job

        def target() -> None:
            with lock:
                try:
                    pipeline.run(body.url, work, job.emit)
                    job.emit({"stage": "done"})
                except Exception as e:  # surfaced to the UI
                    traceback.print_exc()
                    job.emit({"stage": "error", "error": str(e)})
                finally:
                    job.done = True

        threading.Thread(target=target, daemon=True).start()
        return {"job": job.id, "song": song_id}

    @app.get("/api/jobs")
    def active() -> list[dict]:
        return [{"job": j.id, "song": j.song_id, "url": j.url} for j in jobs.values() if not j.done]

    @app.get("/api/jobs/{job_id}/events")
    async def events(job_id: str) -> StreamingResponse:
        job = jobs.get(job_id)
        if not job:
            raise HTTPException(404)

        async def stream():
            sent = 0
            while True:
                while sent < len(job.events):
                    yield f"data: {json.dumps(job.events[sent])}\n\n"
                    sent += 1
                if job.done and sent >= len(job.events):
                    return
                await asyncio.sleep(0.15)

        return StreamingResponse(stream(), media_type="text/event-stream")

    if WEB.exists():
        app.mount("/", StaticFiles(directory=WEB, html=True), name="web")
    return app


def serve(work: Path, port: int, open_browser: bool = True) -> None:
    import uvicorn

    if not WEB.exists():
        print("! web UI not built: run `npm install && npm run build` in ui/ (API only for now)")
    url = f"http://localhost:{port}"
    print(f"video-to-tab UI on {url}  (songs in {work.resolve()})")
    if open_browser:
        threading.Timer(1.0, lambda: webbrowser.open(url)).start()
    uvicorn.run(create_app(work), host="127.0.0.1", port=port, log_level="warning")
