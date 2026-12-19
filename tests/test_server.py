"""Web API, offline: a song folder made from a test case's tab text."""

import json
import shutil
from pathlib import Path

import pytest
from fastapi.testclient import TestClient

from video_to_tab import pipeline
from video_to_tab.server import create_app
from video_to_tab.typst import song_meta

CASE = Path(__file__).parent / "cases" / "K643ZIiG-18"


@pytest.fixture
def client(tmp_path):
    song = tmp_path / CASE.name
    song.mkdir()
    data = json.loads((CASE / "case.json").read_text())
    title, music, arranged = song_meta(data["title"], data["uploader"])
    pipeline.update_meta(song, id=CASE.name, url=data["url"], title=title, music=music, arranged=arranged, status="done")
    pipeline.build(song, (CASE / "tab.txt").read_text())
    return TestClient(create_app(tmp_path))


def test_library_and_song(client):
    [song] = client.get("/api/songs").json()
    assert song["title"] == "The Winner Takes It All" and song["has_pdf"]
    detail = client.get(f"/api/songs/{song['id']}").json()
    assert detail["tab"].startswith("== Intro") and detail["preview"]
    assert client.get(f"/files/{song['id']}/{detail['preview'][0]}").status_code == 200
    assert client.get(f"/api/songs/{song['id']}/download").headers["content-type"] == "application/pdf"


def test_edit_tab(client):
    ok = client.put("/api/songs/K643ZIiG-18/tab", json={"text": "== Intro\nbar 1: 5/4 7/3\n"}).json()
    assert ok["error"] is None and ok["preview"]
    bad = client.put("/api/songs/K643ZIiG-18/tab", json={"text": "bar 1: 5/4 ))\n"}).json()
    assert "unexpected character" in bad["error"]


def test_rejects_bad_input(client):
    assert client.post("/api/jobs", json={"url": "https://example.com"}).status_code == 400
    assert client.get("/files/K643ZIiG-18/../../etc/passwd").status_code == 404
    assert client.get("/api/songs/nope").status_code == 404
