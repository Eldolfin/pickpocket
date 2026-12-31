//! Job queue, offline: yt-dlp is pointed at a missing program so that every job fails
//! right away (no network), which is enough to see them go through the queue in order.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Vec<u8>) {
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
    let bytes = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, bytes)
}

async fn json(app: &Router, method: &str, uri: &str, body: Option<Value>) -> Value {
    let (status, bytes) = send(app, method, uri, body).await;
    assert!(status.is_success(), "{method} {uri}: {status}");
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn queue() {
    // SAFETY: the only test of this binary, set before any job (or yt-dlp lookup) runs
    unsafe { std::env::set_var("VTT_YTDLP", "/nonexistent/vtt-test/yt-dlp") };
    let tmp = std::env::temp_dir().join(format!("vtt-server-queue-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let app = vtt_server::app(&tmp, "").unwrap();

    // several URLs, as a list and whitespace-separated
    let res = json(
        &app,
        "POST",
        "/api/jobs",
        Some(json!({"urls": ["https://youtu.be/aaaaaaaaaaa", " bbbbbbbbbbb\nhttps://www.youtube.com/watch?v=ccccccccccc "]})),
    )
    .await;
    let queued = res["jobs"].as_array().unwrap();
    let songs: Vec<&str> = queued.iter().map(|j| j["song"].as_str().unwrap()).collect();
    assert_eq!(songs, ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"]);
    assert!(queued.iter().all(|j| j["job"].is_string()), "{res}");

    // nothing is queued if one URL is bad
    let (status, bytes) = send(
        &app,
        "POST",
        "/api/jobs",
        Some(json!({"urls": ["https://youtu.be/ddddddddddd", "https://example.com"]})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let err: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(
        err["detail"].as_str().unwrap().contains("example.com"),
        "{err}"
    );
    // playlists are read with yt-dlp, missing here
    let (status, _) = send(
        &app,
        "POST",
        "/api/jobs",
        Some(json!({"url": "https://www.youtube.com/playlist?list=PLnothing"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);

    // they all run (and fail), in order
    let mut list = Value::Null;
    for _ in 0..600 {
        list = json(&app, "GET", "/api/jobs", None).await;
        let jobs = list.as_array().unwrap();
        if jobs.iter().all(|j| j["status"] == "error") {
            break;
        }
        assert!(
            jobs.iter()
                .all(|j| ["queued", "running", "error"].contains(&j["status"].as_str().unwrap())),
            "{list}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let jobs = list.as_array().unwrap();
    let songs: Vec<&str> = jobs.iter().map(|j| j["song"].as_str().unwrap()).collect();
    assert_eq!(songs, ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"]);
    for j in jobs {
        assert_eq!(j["status"], "error", "{list}");
        assert!(!j["error"].as_str().unwrap().is_empty(), "{list}");
    }

    // a finished job's events end with the error
    let first = jobs[0]["job"].as_str().unwrap().to_string();
    let (status, bytes) = send(&app, "GET", &format!("/api/jobs/{first}/events"), None).await;
    assert_eq!(status, StatusCode::OK);
    let sse = String::from_utf8(bytes).unwrap();
    assert!(sse.contains(r#""stage":"error""#), "{sse}");

    // forgetting finished jobs
    json(&app, "DELETE", &format!("/api/jobs/{first}"), None).await;
    assert_eq!(
        json(&app, "GET", "/api/jobs", None)
            .await
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        send(&app, "DELETE", "/api/jobs/nope", None).await.0,
        StatusCode::NOT_FOUND
    );
    json(&app, "DELETE", "/api/jobs", None).await;
    assert_eq!(json(&app, "GET", "/api/jobs", None).await, json!([]));

    drop(app);
    let _ = std::fs::remove_dir_all(&tmp);
}
