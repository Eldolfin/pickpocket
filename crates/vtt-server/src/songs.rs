//! Songs: the library, a song and its edits (tab, metadata, tags, checked notes),
//! its PDF and files.

use super::*;

impl AppState {
    /// The directory of a song, refusing anything outside the work dir.
    pub(crate) fn song_dir(&self, id: &str) -> ApiResult<PathBuf> {
        let d = self
            .work
            .join(id)
            .canonicalize()
            .map_err(|_| ApiError::not_found("no such song"))?;
        if d.parent() != Some(self.work.as_path()) || !d.is_dir() {
            return Err(ApiError::not_found("no such song"));
        }
        Ok(d)
    }

    pub(crate) fn song_status(&self, song_id: &str, status: Status) -> bool {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .any(|j| j.song_id == song_id && j.status() == status)
    }

    pub(crate) fn job(&self, id: &str) -> ApiResult<Arc<Job>> {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .find(|j| j.id == id)
            .cloned()
            .ok_or_else(|| ApiError::not_found("Not Found"))
    }

    pub(crate) fn summary(&self, d: &Path) -> Value {
        let id = name(d);
        let mut meta = pipeline::load_meta(d);
        fill_channel(d, &mut meta);
        if meta.added == 0 {
            meta.added = added_fallback(d);
        }
        if let Some(id) = &meta.newer_reading
            && history::read(d, id).is_none_or(|t| t == read_text(&d.join("tab.txt")))
        {
            meta.newer_reading = None;
        }
        let mut v = serde_json::to_value(meta).unwrap_or_else(|_| json!({}));
        let extra = json!({
            "id": id,
            "pages": read_pages(d).len(),
            "thumbnail": format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
            "has_pdf": d.join("song.pdf").exists(),
            "running": self.song_status(&id, Status::Running),
            "queued": self.song_status(&id, Status::Queued),
            // the numbers only: the description and chapters are in the song itself
            "youtube": download::read_youtube(d).map(|y| json!({
                "views": y.views,
                "likes": y.likes,
                "comments": y.comments,
                "followers": y.followers,
                "uploaded": y.uploaded,
            })),
        });
        merge(&mut v, extra);
        v
    }
}

/// Channel fields missing from `meta.json` (songs made before they were recorded), from
/// `info.json` when it has them, the uploader's name otherwise.
pub(crate) fn fill_channel(d: &Path, meta: &mut vtt_events::SongMeta) {
    if meta.channel.is_empty() || meta.avatar.is_empty() {
        let info: Value = std::fs::read_to_string(d.join("info.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let field = |k: &str| info[k].as_str().unwrap_or_default().to_string();
        for (have, k) in [
            (&mut meta.channel, "channel"),
            (&mut meta.channel_url, "channel_url"),
            (&mut meta.avatar, "avatar"),
        ] {
            if have.is_empty() {
                *have = field(k);
            }
        }
    }
    if meta.channel.is_empty() {
        meta.channel = meta.uploader.clone();
    }
}

/// "Date added" of songs made before it was recorded in `meta.json`: when the video's
/// metadata was first written (`info.json` is never rewritten), else `meta.json`.
pub(crate) fn added_fallback(d: &Path) -> u64 {
    ["info.json", "meta.json"]
        .iter()
        .find_map(|f| d.join(f).metadata().ok()?.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|t| t.as_secs())
        .unwrap_or_default()
}

pub(crate) fn name(d: &Path) -> String {
    d.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(crate) fn merge(into: &mut Value, from: Value) {
    if let (Value::Object(a), Value::Object(b)) = (into, from) {
        a.extend(b);
    }
}

pub(crate) fn read_pages(d: &Path) -> Vec<Value> {
    std::fs::read_to_string(d.join("pages.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Bar numbers shown on each page (`ocr/bars.json`), by page index. Empty for songs
/// processed before it existed.
pub(crate) fn read_page_bars(d: &Path) -> HashMap<u64, Value> {
    let list: Vec<Value> = std::fs::read_to_string(d.join("ocr").join("bars.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    list.into_iter()
        .filter_map(|mut e| {
            let index = e.get("index")?.as_u64()?;
            Some((index, e.get_mut("bars")?.take()))
        })
        .collect()
}

/// When each bar is played (`timings.json`, empty when missing).
pub(crate) fn read_timings(d: &Path) -> timing::Timings {
    std::fs::read_to_string(d.join("timings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub(crate) fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// A JSON file, `null` when missing or invalid.
pub(crate) fn read_json(path: &Path) -> Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null)
}

/// SVG previews (relative to the song dir), in page order.
pub(crate) fn preview(d: &Path) -> Vec<String> {
    let mut pages: Vec<(u32, String)> = std::fs::read_dir(d.join("preview"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let num = n
                .strip_prefix("page-")?
                .strip_suffix(".svg")?
                .parse()
                .ok()?;
            Some((num, format!("preview/{n}")))
        })
        .collect();
    pages.sort();
    pages.into_iter().map(|(_, p)| p).collect()
}

pub(crate) async fn songs(State(s): State<Shared>) -> ApiResult<Json<Vec<Value>>> {
    let mut songs: Vec<Value> = std::fs::read_dir(&s.work)
        .map_err(ApiError::internal)?
        .flatten()
        .map(|e| e.path())
        .filter(|d| d.is_dir() && d.join("meta.json").is_file())
        .map(|d| s.summary(&d))
        .collect();
    // most recently added first (the UI can re-sort)
    songs.sort_by_key(|v| std::cmp::Reverse(v["added"].as_u64().unwrap_or(0)));
    Ok(Json(songs))
}

pub(crate) async fn song(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    // timed by an older version: again, on the audio (a few ms, no video needed)
    if let Err(e) = pipeline::retime_if_stale(&d) {
        tracing::warn!("could not re-time {id}: {e}");
    }
    let mut pages = read_pages(&d);
    let bars = read_page_bars(&d);
    for p in &mut pages {
        if let Value::Object(o) = p {
            o.remove("playhead"); // raw track, only used for the timings
        }
        let strip = p["strip"].as_str().map(PathBuf::from).unwrap_or_default();
        let index = p["index"].as_u64().unwrap_or(0);
        merge(
            p,
            json!({
                "image": format!("frames/{}", name(&strip)),
                "ocr": format!("ocr/page_{index:03}.png"),
            }),
        );
        if let Some(b) = bars.get(&index) {
            merge(p, json!({ "bars": b }));
        }
    }
    let mut v = s.summary(&d);
    merge(
        &mut v,
        json!({
            "page_list": pages,
            "tab": read_text(&d.join("tab.txt")),
            "confidence": read_json(&d.join("confidence.json")),
            "typst": read_text(&d.join("song.typ")),
            "preview": preview(&d),
            "timings": read_timings(&d).bars,
            "youtube": download::read_youtube(&d),
            "comments": download::read_comments(&d),
        }),
    );
    Ok(Json(v))
}

#[derive(Deserialize)]
pub(crate) struct TabIn {
    text: String,
}

/// Rebuild a song from tab text, off the async threads (Typst takes a moment).
pub(crate) async fn build(d: PathBuf, text: String) -> ApiResult<Option<String>> {
    tokio::task::spawn_blocking(move || pipeline::build(&d, &text))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)
}

pub(crate) async fn save_tab(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<TabIn>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    history::backup(&d).map_err(ApiError::internal)?;
    history::record(&d, &body.text, history::Kind::Edit).map_err(ApiError::internal)?;
    let learned = learn_from(&s.work, &d, &body.text).await;
    let error = build(d.clone(), body.text).await?;
    Ok(Json(
        json!({ "error": error, "preview": preview(&d), "learned": learned }),
    ))
}

/// Learn the corrections a tab text makes to the OCR output (a failure only skips it).
pub(crate) async fn learn_from(work: &Path, d: &Path, text: &str) -> learn::Learned {
    let (work, d, text) = (work.to_path_buf(), d.to_path_buf(), text.to_string());
    let learned = tokio::task::spawn_blocking(move || learn::learn(&work, &d, &text))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r.map_err(|e| e.to_string()));
    learned.unwrap_or_else(|e| {
        tracing::warn!("could not learn from the edit: {e}");
        learn::Learned::default()
    })
}

#[derive(Deserialize)]
pub(crate) struct MetaIn {
    title: String,
    #[serde(default)]
    music: String,
    #[serde(default)]
    arranged: String,
    #[serde(default)]
    tempo: Option<u32>,
    #[serde(default)]
    time: String,
    #[serde(default)]
    tuning: String,
    #[serde(default)]
    capo: u32,
}

pub(crate) async fn save_meta(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<MetaIn>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    let mut meta = pipeline::load_meta(&d);
    meta.title = body.title;
    meta.music = body.music;
    meta.arranged = body.arranged;
    meta.tempo = body.tempo.filter(|&t| t > 0);
    meta.time = body.time.trim().to_string();
    meta.tuning = body.tuning.trim().to_string();
    meta.capo = body.capo;
    if meta.added == 0 {
        meta.added = added_fallback(&d);
    }
    pipeline::write_meta(&d, &meta).map_err(ApiError::internal)?;
    let text = read_text(&d.join("tab.txt"));
    let error = build(d, text).await?;
    Ok(Json(json!({ "error": error })))
}

#[derive(Deserialize)]
pub(crate) struct LibraryIn {
    #[serde(default)]
    favorite: bool,
    #[serde(default)]
    tags: Vec<String>,
}

/// Tags as stored: trimmed, inner whitespace collapsed, no empty ones, no duplicates
/// (case-insensitive, first spelling kept), in the given order.
pub(crate) fn clean_tags(tags: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if !t.is_empty() && !out.iter().any(|o| o.to_lowercase() == t.to_lowercase()) {
            out.push(t);
        }
    }
    out
}

/// Favorite and tags: library-only, the sheet isn't rebuilt.
pub(crate) async fn save_library(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<LibraryIn>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    let mut meta = pipeline::load_meta(&d);
    meta.favorite = body.favorite;
    meta.tags = clean_tags(body.tags);
    if meta.added == 0 {
        meta.added = added_fallback(&d);
    }
    pipeline::write_meta(&d, &meta).map_err(ApiError::internal)?;
    Ok(Json(
        json!({ "favorite": meta.favorite, "tags": meta.tags }),
    ))
}

#[derive(Deserialize)]
pub(crate) struct CheckedIn {
    bar: i64,
    event: usize,
    note: usize,
    fret: u32,
    string: u8,
    #[serde(default)]
    dead: bool,
    #[serde(default = "yes")]
    checked: bool,
}

pub(crate) fn yes() -> bool {
    true
}

/// Mark a note of `confidence.json` as checked (or not) by the user. The note must
/// still be the one read (`fret`/`string`), else 404.
pub(crate) async fn save_checked(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<CheckedIn>,
) -> ApiResult<Json<Value>> {
    let path = s.song_dir(&id)?.join("confidence.json");
    let mut conf: Confidence = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| ApiError::not_found("no confidence data"))?;
    let note = conf
        .notes
        .iter_mut()
        .find(|n| {
            (n.bar, n.event, n.note, n.fret, n.string, n.dead)
                == (
                    body.bar,
                    body.event,
                    body.note,
                    body.fret,
                    body.string,
                    body.dead,
                )
        })
        .ok_or_else(|| ApiError::not_found("no such note"))?;
    note.checked = body.checked;
    let text = serde_json::to_string(&conf).map_err(ApiError::internal)?;
    std::fs::write(&path, text).map_err(ApiError::internal)?;
    Ok(Json(json!({ "checked": body.checked })))
}

pub(crate) fn clear_newer_reading(d: &Path) -> ApiResult<()> {
    let mut meta = pipeline::load_meta(d);
    if meta.newer_reading.take().is_some() {
        pipeline::write_meta(d, &meta).map_err(ApiError::internal)?;
    }
    Ok(())
}

/// Dismiss the notice of a newer reading of the video (the tab stays as it is).
pub(crate) async fn dismiss_reading(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Json<Value>> {
    clear_newer_reading(&s.song_dir(&id)?)?;
    Ok(Json(json!({})))
}

pub(crate) async fn delete_song(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    std::fs::remove_dir_all(d).map_err(ApiError::internal)?;
    Ok(Json(json!({})))
}

pub(crate) fn file_response(
    path: &Path,
    extra: &[(header::HeaderName, String)],
) -> ApiResult<Response> {
    let bytes = std::fs::read(path).map_err(|_| ApiError::not_found("Not Found"))?;
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let mut res = ([(header::CONTENT_TYPE, mime.to_string())], bytes).into_response();
    for (k, v) in extra {
        if let Ok(v) = v.parse() {
            res.headers_mut().insert(k, v);
        }
    }
    Ok(res)
}

pub(crate) async fn download_pdf(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Response> {
    let d = s.song_dir(&id)?;
    let pdf = d.join("song.pdf");
    if !pdf.exists() {
        return Err(ApiError::not_found("no PDF yet"));
    }
    let filename = pipeline::pdf_name(&pipeline::load_meta(&d));
    file_response(
        &pdf,
        &[(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename.replace('"', "")),
        )],
    )
}

pub(crate) async fn files(
    State(s): State<Shared>,
    UrlPath((id, path)): UrlPath<(String, String)>,
    uri: Uri,
    req: axum::http::HeaderMap,
) -> ApiResult<Response> {
    let d = s.song_dir(&id)?;
    let f = d
        .join(&path)
        .canonicalize()
        .map_err(|_| ApiError::not_found("Not Found"))?;
    if !f.starts_with(&d) || f == d || !f.is_file() {
        return Err(ApiError::not_found("Not Found"));
    }
    // `?v=<key>` names one version of the file (the UI changes the key when the file
    // changes, e.g. sheet pages after a rebuild): the browser can keep it for good, so
    // prefetched pages are reused. Without a key, revalidate.
    let versioned = uri
        .query()
        .is_some_and(|q| q.split('&').any(|kv| kv.starts_with("v=")));
    let cache = if versioned { IMMUTABLE } else { "no-cache" };
    // revalidation is a 304 when the file didn't change (size + modification time)
    let etag = std::fs::metadata(&f).ok().map(|m| {
        let t = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        format!("\"{:x}-{t:x}\"", m.len())
    });
    if let Some(e) = &etag
        && req
            .get(header::IF_NONE_MATCH)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.split(',').any(|t| t.trim() == e))
    {
        return Ok((
            StatusCode::NOT_MODIFIED,
            [
                (header::ETAG, e.clone()),
                (header::CACHE_CONTROL, cache.into()),
            ],
        )
            .into_response());
    }
    let mut headers = vec![(header::CACHE_CONTROL, cache.into())];
    headers.extend(etag.map(|e| (header::ETAG, e)));
    file_response(&f, &headers)
}
