//! Automatic updates of songs made by an older pipeline version, offline: the song's
//! "video" isn't one, so its update fails right away, which must leave it as it was.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use vtt_events::SongMeta;
use vtt_pipeline as pipeline;

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(b) => {
            req = req.header(header::CONTENT_TYPE, "application/json");
            Body::from(b.to_string())
        }
        None => Body::empty(),
    };
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

const ID: &str = "aaaaaaaaaaa";
const TAB: &str = "bar 1: 0/1\n";

#[tokio::test]
async fn outdated_songs_are_updated_and_left_alone_on_failure() {
    // SAFETY: the only test of this binary, set before any job runs
    unsafe {
        std::env::set_var("VTT_YTDLP", "/nonexistent/vtt-test/yt-dlp");
        std::env::remove_var("VTT_AUTO_UPDATE");
    }
    let tmp = std::env::temp_dir().join(format!("vtt-server-updates-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let song = tmp.join(ID);
    std::fs::create_dir_all(&song).unwrap();
    let meta = SongMeta {
        id: ID.into(),
        url: format!("https://www.youtube.com/watch?v={ID}"),
        title: "My title".into(),
        capo: 2,
        status: "done".into(),
        added: 1,
        pipeline: "old".into(),
        ..Default::default()
    };
    pipeline::write_meta(&song, &meta).unwrap();
    std::fs::write(song.join("tab.txt"), TAB).unwrap();
    std::fs::write(song.join("video.mp4"), "not a video").unwrap();
    std::fs::write(
        song.join("info.json"),
        json!({"id": ID, "title": "t", "uploader": "u", "channel_url": "https://example.com",
               "duration": 1.0, "width": 1, "height": 1, "file": "video.mp4"})
        .to_string(),
    )
    .unwrap();
    // off in the settings: nothing runs
    std::fs::write(tmp.join("settings.json"), r#"{"auto_update": false}"#).unwrap();

    let app = vtt_server::app(&tmp, "").unwrap();
    let (_, u) = send(&app, "GET", "/api/updates", None).await;
    assert_eq!(u["enabled"], false, "{u}");
    assert_eq!(u["pending"], 1, "{u}");
    assert_eq!(u["version"], vtt_pipeline::PIPELINE_VERSION);
    std::thread::sleep(std::time::Duration::from_millis(200));
    let (_, jobs) = send(&app, "GET", "/api/jobs", None).await;
    assert_eq!(jobs, json!([]));

    // turned on: the song is updated in the background, and fails
    let (status, u) = send(&app, "PUT", "/api/updates", Some(json!({"enabled": true}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(u["enabled"], true, "{u}");
    let mut jobs = Value::Null;
    for _ in 0..600 {
        jobs = send(&app, "GET", "/api/jobs", None).await.1;
        if jobs[0]["status"] == "error" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(jobs.as_array().unwrap().len(), 1, "{jobs}");
    assert_eq!(jobs[0]["song"], ID);
    assert_eq!(jobs[0]["update"], true);
    assert_eq!(jobs[0]["status"], "error", "{jobs}");

    // left as it was, not tried again with this version
    let after = pipeline::load_meta(&song);
    assert_eq!(after.status, "done");
    assert_eq!((after.title.as_str(), after.capo), ("My title", 2));
    assert_eq!(after.pipeline, "old");
    assert_eq!(after.update_failed, vtt_pipeline::PIPELINE_VERSION);
    assert_eq!(std::fs::read_to_string(song.join("tab.txt")).unwrap(), TAB);
    let (_, u) = send(&app, "GET", "/api/updates", None).await;
    assert_eq!(u["pending"], 0, "{u}");

    // the setting is saved
    send(&app, "PUT", "/api/updates", Some(json!({"enabled": false}))).await;
    let settings = std::fs::read_to_string(tmp.join("settings.json")).unwrap();
    assert!(settings.contains("false"), "{settings}");

    // a newer reading can be dismissed
    let mut m = pipeline::load_meta(&song);
    std::fs::create_dir_all(song.join("history")).unwrap();
    std::fs::write(song.join("history/5-ocr.txt"), "bar 1: 1/1\n").unwrap();
    m.newer_reading = Some("5-ocr".into());
    pipeline::write_meta(&song, &m).unwrap();
    let (_, s) = send(&app, "GET", &format!("/api/songs/{ID}"), None).await;
    assert_eq!(s["newer_reading"], "5-ocr", "{s}");
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/songs/{ID}/newer-reading"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, s) = send(&app, "GET", &format!("/api/songs/{ID}"), None).await;
    assert!(s["newer_reading"].is_null(), "{s}");

    drop(app);
    let _ = std::fs::remove_dir_all(&tmp);
}
