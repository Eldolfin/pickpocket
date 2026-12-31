//! Web API, offline: a song folder made from a test case's tab text.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tower::ServiceExt;
use vtt_events::SongMeta;
use vtt_pipeline as pipeline;
use vtt_timing::{BarTiming, Timings};
use vtt_typst as typst;

/// The song's id (shaped like a YouTube one).
const CASE: &str = "synth-flips";

fn case_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cases/page-flips")
}

struct Client {
    app: Router,
    _tmp: TempDir,
}

/// A temporary directory removed on drop.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn client(name: &str) -> Client {
    let tmp = std::env::temp_dir().join(format!("vtt-server-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let song = tmp.join(CASE);
    std::fs::create_dir_all(&song).unwrap();
    let data: Value =
        serde_json::from_str(&std::fs::read_to_string(case_dir().join("case.json")).unwrap())
            .unwrap();
    let (title, music, arranged) = typst::song_meta(
        data["title"].as_str().unwrap(),
        data["uploader"].as_str().unwrap(),
    );
    let meta = SongMeta {
        id: CASE.into(),
        url: format!("https://www.youtube.com/watch?v={CASE}"),
        title,
        music,
        arranged,
        status: "done".into(),
        ..Default::default()
    };
    pipeline::write_meta(&song, &meta).unwrap();
    let text = std::fs::read_to_string(case_dir().join("tab.txt")).unwrap();
    assert_eq!(pipeline::build(&song, &text).unwrap(), None);
    Client {
        app: vtt_server::app(&tmp, "").unwrap(),
        _tmp: TempDir(tmp),
    }
}

impl Client {
    async fn send(
        &self,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Vec<u8>, header::HeaderMap) {
        let mut req = Request::builder().method(method).uri(uri);
        let body = match body {
            Some(b) => {
                req = req.header(header::CONTENT_TYPE, "application/json");
                Body::from(b.to_string())
            }
            None => Body::empty(),
        };
        let res = self
            .app
            .clone()
            .oneshot(req.body(body).unwrap())
            .await
            .unwrap();
        let (status, headers) = (res.status(), res.headers().clone());
        let bytes = res.into_body().collect().await.unwrap().to_bytes().to_vec();
        (status, bytes, headers)
    }

    async fn json(&self, method: &str, uri: &str, body: Option<Value>) -> Value {
        let (status, bytes, _) = self.send(method, uri, body).await;
        assert!(status.is_success(), "{method} {uri}: {status}");
        serde_json::from_slice(&bytes).unwrap()
    }
}

#[tokio::test]
async fn library_and_song() {
    let c = client("library");
    // channel info missing from meta.json is read from yt-dlp's cached info.json
    std::fs::write(
        c._tmp.0.join(CASE).join("info.json"),
        json!({"channel": "Some Channel", "avatar": "https://example.com/a.jpg",
               "youtube": {"views": 1200, "likes": 34, "uploaded": "2024-01-31",
                           "description": "1:23 solo"}})
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        c._tmp.0.join(CASE).join("comments.json"),
        json!([{"author": "@a", "text": "<b>hi</b>", "likes": 3}]).to_string(),
    )
    .unwrap();
    let songs = c.json("GET", "/api/songs", None).await;
    let [song] = songs.as_array().unwrap().as_slice() else {
        panic!("one song expected: {songs}")
    };
    assert_eq!(song["title"], "The Winner Takes It All");
    assert_eq!(song["has_pdf"], true);
    assert_eq!(song["running"], false);
    assert_eq!(song["channel"], "Some Channel");
    assert_eq!(song["avatar"], "https://example.com/a.jpg");
    assert_eq!(song["youtube"]["views"], 1200);
    assert!(song["youtube"].get("description").is_none());
    let id = song["id"].as_str().unwrap();
    let detail = c.json("GET", &format!("/api/songs/{id}"), None).await;
    assert_eq!(detail["youtube"]["description"], "1:23 solo");
    assert_eq!(detail["youtube"]["comments"], Value::Null);
    assert_eq!(detail["comments"][0]["text"], "<b>hi</b>");
    assert!(detail["tab"].as_str().unwrap().starts_with("== Intro"));
    assert!(detail["confidence"].is_null()); // no confidence.json: not OCR'd here
    let preview = detail["preview"].as_array().unwrap();
    assert!(!preview.is_empty());
    let (status, _, headers) = c
        .send(
            "GET",
            &format!("/files/{id}/{}", preview[0].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/svg+xml");
    // cache: revalidated (ETag, 304) without a version key, kept for good with one
    assert_eq!(headers[header::CACHE_CONTROL], "no-cache");
    let page = format!("/files/{id}/{}", preview[0].as_str().unwrap());
    let req = Request::get(&page)
        .header(header::IF_NONE_MATCH, headers[header::ETAG].clone())
        .body(Body::empty())
        .unwrap();
    let res = c.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_MODIFIED);
    let (_, _, headers) = c.send("GET", &format!("{page}?v=123"), None).await;
    assert!(
        headers[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("immutable")
    );
    let (status, bytes, headers) = c
        .send("GET", &format!("/api/songs/{id}/download"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/pdf");
    assert!(bytes.starts_with(b"%PDF"));
    assert!(
        headers[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .contains("the-winner-takes-it-all.pdf"),
        "{:?}",
        headers[header::CONTENT_DISPOSITION]
    );
}

#[tokio::test]
async fn edit_tab_and_meta() {
    let c = client("edit");
    let ok = c
        .json(
            "PUT",
            &format!("/api/songs/{CASE}/tab"),
            Some(json!({"text": "== Intro\nbar 1: 5/4 7/3\n"})),
        )
        .await;
    assert_eq!(ok["error"], Value::Null);
    assert!(!ok["preview"].as_array().unwrap().is_empty());
    let ok = c
        .json(
            "PUT",
            &format!("/api/songs/{CASE}/meta"),
            Some(json!({
                "title": "Renamed",
                "music": "ABBA",
                "tempo": 100,
                "time": "3/4",
                "tuning": "drop-d",
                "capo": 2
            })),
        )
        .await;
    assert_eq!(ok["error"], Value::Null);
    let detail = c.json("GET", &format!("/api/songs/{CASE}"), None).await;
    assert_eq!(detail["title"], "Renamed");
    assert_eq!(detail["music"], "ABBA");
    assert_eq!(detail["arranged"], "");
    assert_eq!(detail["tempo"], 100);
    assert_eq!(detail["time"], "3/4");
    assert_eq!(detail["tuning"], "drop-d");
    assert_eq!(detail["capo"], 2);
    let typ = detail["typst"].as_str().unwrap();
    assert!(typ.contains("Renamed"));
    assert!(typ.contains("tempo: 100,"), "{typ}");
    assert!(typ.contains("Tuning: Drop D"), "{typ}");
    assert!(typ.contains("Capo 2"), "{typ}");

    let bad = c
        .json(
            "PUT",
            &format!("/api/songs/{CASE}/tab"),
            Some(json!({"text": "bar 1: 5/4 ))\n"})),
        )
        .await;
    assert!(
        bad["error"]
            .as_str()
            .unwrap()
            .contains("unexpected character"),
        "{bad}"
    );
}

#[tokio::test]
async fn favorite_and_tags() {
    let c = client("tags");
    let songs = c.json("GET", "/api/songs", None).await;
    let song = &songs[0];
    assert_eq!(song["favorite"], false);
    assert_eq!(song["tags"], json!([]));
    assert!(song["added"].as_u64().unwrap() > 0, "{song}");
    let ok = c
        .json(
            "PUT",
            &format!("/api/songs/{CASE}/library"),
            Some(json!({"favorite": true, "tags": [" learning ", "", "Learning", "fingerstyle"]})),
        )
        .await;
    assert_eq!(
        ok,
        json!({"favorite": true, "tags": ["learning", "fingerstyle"]})
    );
    let detail = c.json("GET", &format!("/api/songs/{CASE}"), None).await;
    assert_eq!(detail["favorite"], true);
    assert_eq!(detail["tags"], json!(["learning", "fingerstyle"]));
    // editing the credits keeps them
    c.json(
        "PUT",
        &format!("/api/songs/{CASE}/meta"),
        Some(json!({"title": "Renamed"})),
    )
    .await;
    let songs = c.json("GET", "/api/songs", None).await;
    let song = &songs[0];
    assert_eq!(song["title"], "Renamed");
    assert_eq!(song["tags"], json!(["learning", "fingerstyle"]));
    assert_eq!(song["favorite"], true);
}

#[tokio::test]
async fn tab_history_and_restore() {
    let c = client("history");
    let original = std::fs::read_to_string(case_dir().join("tab.txt")).unwrap();
    let base = format!("/api/songs/{CASE}/history");
    assert_eq!(c.json("GET", &base, None).await, json!([]));

    // the first edit keeps the tab it replaces; quick successive edits make one version
    for text in ["== Intro\nbar 1: 5/4\n", "== Intro\nbar 1: 5/4 7/3\n"] {
        c.json(
            "PUT",
            &format!("/api/songs/{CASE}/tab"),
            Some(json!({ "text": text })),
        )
        .await;
    }
    let versions = c.json("GET", &base, None).await;
    let [edit, backup] = versions.as_array().unwrap().as_slice() else {
        panic!("two versions expected: {versions}")
    };
    assert_eq!(edit["kind"], "edit");
    assert_eq!(edit["current"], true);
    assert_eq!(edit["bars"], 1);
    assert_eq!(backup["kind"], "backup");
    assert_eq!(backup["current"], false);
    assert!(edit["time"].as_u64().unwrap() > backup["time"].as_u64().unwrap());
    let v = c
        .json(
            "GET",
            &format!("{base}/{}", edit["id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(v["text"], "== Intro\nbar 1: 5/4 7/3\n");

    let backup_id = backup["id"].as_str().unwrap();
    let res = c
        .json("POST", &format!("{base}/{backup_id}/restore"), None)
        .await;
    assert_eq!(res["error"], Value::Null);
    assert_eq!(res["tab"], original.as_str());
    let detail = c.json("GET", &format!("/api/songs/{CASE}"), None).await;
    assert_eq!(detail["tab"], original.as_str());
    let versions = c.json("GET", &base, None).await;
    let kinds: Vec<_> = versions
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["kind"].as_str().unwrap(), v["current"].as_bool().unwrap()))
        .collect();
    assert_eq!(
        kinds,
        [("restore", true), ("edit", false), ("backup", true)]
    );

    for uri in [
        format!("{base}/nope"),
        format!("{base}/1-edit"),
        format!("{base}/..%2F..%2Fmeta.json"),
    ] {
        assert_eq!(
            c.send("GET", &uri, None).await.0,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
    assert_eq!(
        c.send("POST", &format!("{base}/1-edit/restore"), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn bar_timings() {
    let c = client("timings");
    let uri = format!("/api/songs/{CASE}");
    let detail = c.json("GET", &uri, None).await;
    assert_eq!(detail["timings"], json!([]));
    let timings = Timings {
        bars: vec![BarTiming {
            bar: 1,
            start: 0.5,
            end: 2.25,
            page: 0,
            notes: vec![0.6, 1.4],
        }],
        ..Default::default()
    };
    let song = std::env::temp_dir()
        .join(format!("vtt-server-timings-{}", std::process::id()))
        .join(CASE);
    std::fs::write(
        song.join("timings.json"),
        serde_json::to_string(&timings).unwrap(),
    )
    .unwrap();
    let detail = c.json("GET", &uri, None).await;
    assert_eq!(
        detail["timings"],
        json!([{"bar": 1, "start": 0.5, "end": 2.25, "page": 0, "notes": [0.6, 1.4]}])
    );
}

#[tokio::test]
async fn check_uncertain_note() {
    let c = client("checked");
    let uri = format!("/api/songs/{CASE}/checked");
    let note = json!({"bar": 1, "event": 0, "note": 0, "fret": 3, "string": 5});
    // no confidence.json yet
    assert_eq!(
        c.send("PUT", &uri, Some(note.clone())).await.0,
        StatusCode::NOT_FOUND
    );
    let song = std::env::temp_dir()
        .join(format!("vtt-server-checked-{}", std::process::id()))
        .join(CASE);
    let conf = json!({"threshold": 0.7, "notes": [
        {"bar": 1, "event": 0, "note": 0, "fret": 3, "string": 5, "confidence": 0.4,
         "page": 0, "bbox": [0.1, 0.5, 0.02, 0.1]},
        {"bar": 1, "event": 1, "note": 0, "fret": 2, "string": 4, "confidence": 0.9},
    ]});
    std::fs::write(song.join("confidence.json"), conf.to_string()).unwrap();
    assert_eq!(
        c.json("PUT", &uri, Some(note.clone())).await,
        json!({"checked": true})
    );
    let detail = c.json("GET", &format!("/api/songs/{CASE}"), None).await;
    let notes = &detail["confidence"]["notes"];
    assert_eq!(notes[0]["checked"], true);
    assert_eq!(notes[0]["bbox"], json!([0.1, 0.5, 0.02, 0.1]));
    assert!(notes[1].get("checked").is_none());
    // edited since (other fret): not found
    let edited = json!({"bar": 1, "event": 0, "note": 0, "fret": 4, "string": 5});
    assert_eq!(
        c.send("PUT", &uri, Some(edited)).await.0,
        StatusCode::NOT_FOUND
    );
    let mut undo = note;
    undo["checked"] = json!(false);
    c.json("PUT", &uri, Some(undo)).await;
    let detail = c.json("GET", &format!("/api/songs/{CASE}"), None).await;
    assert!(detail["confidence"]["notes"][0].get("checked").is_none());
}

#[tokio::test]
async fn rejects_bad_input() {
    let c = client("bad");
    let (status, bytes, _) = c
        .send(
            "POST",
            "/api/jobs",
            Some(json!({"url": "https://example.com"})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let err: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(err["detail"].as_str().unwrap().contains("YouTube"));
    for uri in [
        format!("/files/{CASE}/../../etc/passwd"),
        format!("/files/{CASE}/%2e%2e/%2e%2e/etc/passwd"),
        "/files/../tab.txt".into(),
        "/api/songs/nope".into(),
        "/api/songs/..".into(),
    ] {
        assert_eq!(
            c.send("GET", &uri, None).await.0,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
}

#[tokio::test]
async fn existing_song_is_not_redone_and_ui_is_served() {
    let c = client("jobs");
    let res = c
        .json(
            "POST",
            "/api/jobs",
            Some(json!({"url": format!("https://youtu.be/{CASE}")})),
        )
        .await;
    assert_eq!(res, json!({"jobs": [{"job": null, "song": CASE}]}));
    assert_eq!(c.json("GET", "/api/jobs", None).await, json!([]));
    assert_eq!(
        c.send("GET", "/api/jobs/nope/events", None).await.0,
        StatusCode::NOT_FOUND
    );

    let (status, bytes, headers) = c.send("GET", "/", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    let html = String::from_utf8(bytes).unwrap();
    let asset = html
        .split('"')
        .find(|s| s.starts_with("/assets/") && s.ends_with(".js"))
        .unwrap();
    let (status, _, headers) = c.send("GET", asset, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .contains("javascript")
    );

    let (status, _, _) = c.send("DELETE", &format!("/api/songs/{CASE}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(c.json("GET", "/api/songs", None).await, json!([]));
}

#[tokio::test]
async fn health_lists_dependencies() {
    let c = client("health");
    let h = c.json("GET", "/api/health", None).await;
    assert!(
        ["ok", "degraded"].contains(&h["status"].as_str().unwrap()),
        "{h}"
    );
    assert_eq!(h["ocr"], "tesseract");
    let deps = h["dependencies"].as_array().unwrap();
    let names: Vec<&str> = deps.iter().map(|d| d["name"].as_str().unwrap()).collect();
    for name in [
        "ffmpeg",
        "ffprobe",
        "yt-dlp",
        "deno",
        "tesseract",
        "tesseract eng data",
    ] {
        assert!(names.contains(&name), "{name} missing: {h}");
    }
    for d in deps {
        // a hint whenever something's wrong
        assert!(d["ok"].as_bool().unwrap() || d["hint"].is_string(), "{d}");
    }
    // CI and dev machines have ffmpeg and tesseract (the tests above need them)
    for name in ["ffmpeg", "ffprobe", "tesseract", "tesseract eng data"] {
        let d = deps.iter().find(|d| d["name"] == name).unwrap();
        assert_eq!(d["ok"], true, "{d}");
        assert!(d["required"].as_bool().unwrap());
    }
    assert_eq!(h["status"], "ok", "{h}");
}

impl Client {
    async fn send_bytes(&self, uri: &str, body: Vec<u8>) -> (StatusCode, Value) {
        let req = Request::builder()
            .method("POST")
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/zip")
            .body(Body::from(body))
            .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }
}

#[tokio::test]
async fn export_and_import() {
    let c = client("backup");
    let song = c._tmp.0.join(CASE);
    std::fs::write(song.join("video.mp4"), b"not really a video").unwrap();
    let tab = c.json("GET", &format!("/api/songs/{CASE}"), None).await["tab"].clone();

    let (status, one, headers) = c
        .send("GET", &format!("/api/songs/{CASE}/export"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/zip");
    assert!(one.starts_with(b"PK"));
    let (status, all, _) = c.send("GET", "/api/export", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(all.starts_with(b"PK"));
    // the video is left out
    let has = |zip: &[u8], name: &[u8]| zip.windows(name.len()).any(|w| w == name);
    let video = format!("{CASE}/video.mp4");
    let meta = format!("{CASE}/meta.json");
    for zip in [&one, &all] {
        assert!(has(zip, meta.as_bytes()));
        assert!(!has(zip, video.as_bytes()));
    }

    // already there: skipped unless replacing
    let (status, res) = c.send_bytes("/api/import", one.clone()).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res, json!({"imported": [], "skipped": [CASE]}));
    let (status, res) = c.send_bytes("/api/import?replace=true", one).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res, json!({"imported": [CASE], "skipped": []}));

    // gone, then back from the library archive
    c.json("DELETE", &format!("/api/songs/{CASE}"), None).await;
    assert_eq!(c.json("GET", "/api/songs", None).await, json!([]));
    let (status, res) = c.send_bytes("/api/import", all).await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert_eq!(res, json!({"imported": [CASE], "skipped": []}));
    let detail = c.json("GET", &format!("/api/songs/{CASE}"), None).await;
    assert_eq!(detail["tab"], tab);
    assert_eq!(detail["title"], "The Winner Takes It All");
    assert_eq!(detail["has_pdf"], true);
    assert!(!song.join("video.mp4").exists());
    // no staging folder left behind
    let names: Vec<_> = std::fs::read_dir(&c._tmp.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, [CASE]);

    let (status, res) = c.send_bytes("/api/import", b"not a zip".to_vec()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(res["detail"].as_str().unwrap().contains("zip"), "{res}");
}

#[tokio::test]
async fn corrections_become_samples() {
    use vtt_learn::{self as learn, DigitGlyph, NoteDigits, NoteGlyphs};
    let c = client("learn");
    let (work, song) = (c._tmp.0.clone(), c._tmp.0.join(CASE));
    // what the OCR read: bar 1: 6/4 7/3
    let note = |event, string, fret: u32, feat: Vec<f32>| NoteGlyphs {
        bar: 1,
        event,
        note: 0,
        string,
        fret,
        digits: vec![DigitGlyph {
            label: fret.to_string(),
            feat,
        }],
    };
    let digits = NoteDigits {
        run: 1,
        notes: vec![note(0, 4, 6, vec![0.6, 0.8]), note(1, 3, 7, vec![1.0, 0.0])],
    };
    learn::save_digits(&song, &digits).unwrap();
    let res = c
        .json(
            "PUT",
            &format!("/api/songs/{CASE}/tab"),
            Some(json!({"text": "== Intro\nbar 1: 0/4 7/3\n"})),
        )
        .await;
    assert_eq!(res["learned"], json!({"added": 1, "removed": 0}));
    let samples = learn::load(&work);
    assert_eq!(samples.len(), 1);
    assert_eq!(
        (samples[0].label.as_str(), samples[0].song.as_str()),
        ("0", CASE)
    );
    // the song list ignores the store file
    let songs = c.json("GET", "/api/songs", None).await;
    assert_eq!(songs.as_array().unwrap().len(), 1);
    // back to what was read: forgotten
    let res = c
        .json(
            "PUT",
            &format!("/api/songs/{CASE}/tab"),
            Some(json!({"text": "== Intro\nbar 1: 6/4 7/3\n"})),
        )
        .await;
    assert_eq!(res["learned"], json!({"added": 0, "removed": 1}));
    assert!(learn::load(&work).is_empty());
}
