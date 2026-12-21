//! Jobs: the queue of pipeline runs, its worker thread and the `/api/jobs` routes
//! (progress over server-sent events).

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Status {
    Queued,
    Running,
    Done,
    Error,
    Cancelled,
}

/// A pipeline run requested from the UI. Its events are kept so that late subscribers
/// (page reloads, other tabs) get the whole story.
pub(crate) struct Job {
    pub(crate) id: String,
    pub(crate) url: String,
    pub(crate) song_id: String,
    /// From the playlist, then from the video's metadata once downloaded.
    pub(crate) title: Mutex<String>,
    /// An automatic update to the running pipeline version (see [`next_update`]).
    pub(crate) update: bool,
    pub(crate) status: Mutex<Status>,
    pub(crate) error: Mutex<Option<String>>,
    pub(crate) events: Mutex<Vec<Value>>,
    pub(crate) changed: watch::Sender<()>,
}

impl Job {
    pub(crate) fn new(url: String, song_id: String, title: String, update: bool) -> Arc<Self> {
        Arc::new(Job {
            id: new_job_id(),
            url,
            song_id,
            title: Mutex::new(title),
            update,
            status: Mutex::new(Status::Queued),
            error: Mutex::default(),
            events: Mutex::default(),
            changed: watch::Sender::new(()),
        })
    }

    pub(crate) fn emit(&self, event: Value) {
        if let Some(title) = event["meta"]["title"].as_str() {
            *self.title.lock().unwrap() = title.to_string();
        }
        self.events.lock().unwrap().push(event);
        self.changed.send_replace(());
    }

    pub(crate) fn status(&self) -> Status {
        *self.status.lock().unwrap()
    }

    /// Queued or running.
    pub(crate) fn active(&self) -> bool {
        matches!(self.status(), Status::Queued | Status::Running)
    }

    /// Queued -> running; false if it was cancelled meanwhile.
    pub(crate) fn begin(&self) -> bool {
        let mut status = self.status.lock().unwrap();
        if *status != Status::Queued {
            return false;
        }
        *status = Status::Running;
        drop(status);
        self.changed.send_replace(());
        true
    }

    /// Queued -> cancelled; false if it already started.
    pub(crate) fn cancel(&self) -> bool {
        let mut status = self.status.lock().unwrap();
        if *status != Status::Queued {
            return false;
        }
        // the event goes in before the status changes: subscribers see it
        self.events
            .lock()
            .unwrap()
            .push(json!({ "stage": "cancelled" }));
        *status = Status::Cancelled;
        drop(status);
        self.changed.send_replace(());
        true
    }

    /// Call after the last event was emitted.
    pub(crate) fn finish(&self, status: Status) {
        *self.status.lock().unwrap() = status;
        self.changed.send_replace(());
    }

    pub(crate) fn summary(&self) -> Value {
        json!({
            "job": self.id,
            "song": self.song_id,
            "url": self.url,
            "title": self.title.lock().unwrap().clone(),
            "status": self.status(),
            "error": self.error.lock().unwrap().clone(),
            "update": self.update,
        })
    }
}

#[derive(Deserialize)]
pub(crate) struct JobIn {
    #[serde(default)]
    url: String,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    force: bool,
    /// For a video URL that is also in a playlist (`watch?v=...&list=...`): queue the
    /// whole playlist rather than the video. Playlist-only URLs are always expanded.
    #[serde(default)]
    playlist: bool,
}

pub(crate) fn new_job_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default(),
    );
    format!("{:08x}", h.finish() as u32)
}

/// A video to queue: `(url, id, title)`.
pub(crate) type Wanted = (String, String, String);

/// The videos behind the submitted URLs, playlists expanded (blocking: asks yt-dlp).
pub(crate) fn resolve(inputs: &[String], expand: bool) -> ApiResult<Vec<Wanted>> {
    let bad = |u: &str| {
        ApiError(
            StatusCode::BAD_REQUEST,
            format!("That doesn't look like a YouTube video or playlist URL: {u}"),
        )
    };
    // check them all before the slow part
    for u in inputs {
        if download::video_id(u).is_none() && download::playlist_id(u).is_none() {
            return Err(bad(u.as_str()));
        }
    }
    let mut out = Vec::new();
    for u in inputs {
        let id = download::video_id(u);
        if download::playlist_id(u).is_some() && (expand || id.is_none()) {
            let entries = download::playlist(u).map_err(|e| {
                ApiError(
                    StatusCode::BAD_GATEWAY,
                    format!("Could not read the playlist: {e}"),
                )
            })?;
            if entries.is_empty() {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    format!("No videos in that playlist: {u}"),
                ));
            }
            out.extend(entries.into_iter().map(|e| {
                let url = format!("https://www.youtube.com/watch?v={}", e.id);
                (url, e.id, e.title)
            }));
        } else if let Some(id) = id {
            out.push((u.clone(), id, String::new()));
        } else {
            return Err(bad(u.as_str()));
        }
    }
    Ok(out)
}

pub(crate) async fn start(
    State(s): State<Shared>,
    Json(body): Json<JobIn>,
) -> ApiResult<Json<Value>> {
    let (force, expand) = (body.force, body.playlist);
    let inputs: Vec<String> = std::iter::once(body.url)
        .chain(body.urls)
        .flat_map(|u| u.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .collect();
    if inputs.is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "No URL given".into()));
    }
    let wanted = tokio::task::spawn_blocking(move || resolve(&inputs, expand))
        .await
        .map_err(ApiError::internal)??;

    let mut jobs = s.jobs.lock().unwrap();
    let mut out = Vec::new();
    for (url, song_id, title) in wanted {
        if let Some(j) = jobs.iter().find(|j| j.song_id == song_id && j.active()) {
            out.push(json!({ "job": j.id, "song": song_id }));
            continue;
        }
        if !force && s.work.join(&song_id).join("song.pdf").exists() {
            out.push(json!({ "job": null, "song": song_id }));
            continue;
        }
        let job = Job::new(url, song_id.clone(), title, false);
        jobs.push(job.clone());
        s.queue
            .send(Work::Job(job.clone()))
            .map_err(ApiError::internal)?;
        out.push(json!({ "job": job.id, "song": song_id }));
    }
    Ok(Json(json!({ "jobs": out })))
}

/// Runs the queued jobs, one at a time, in order; when none waits, updates a song made
/// by an older pipeline version, if any (see [`next_update`]).
pub(crate) fn worker(rx: mpsc::Receiver<Work>, state: Weak<AppState>, engine: &str) {
    let mut queued = VecDeque::new();
    // songs whose update was tried in this session
    let mut tried = HashSet::new();
    loop {
        while let Ok(w) = rx.try_recv() {
            if let Work::Job(j) = w {
                queued.push_back(j);
            }
        }
        let next = queued.pop_front().or_else(|| {
            let state = state.upgrade()?;
            next_update(&state, &mut tried)
        });
        let Some(job) = next else {
            // nothing to do: wait (no reference to the state is held, so dropping the
            // router ends this)
            match rx.recv() {
                Ok(Work::Job(j)) => queued.push_back(j),
                Ok(Work::Wake) => {}
                Err(_) => return,
            }
            continue;
        };
        let Some(work) = state.upgrade().map(|s| s.work.clone()) else {
            return;
        };
        run_job(&job, &work, engine);
        if job.update && job.status() == Status::Done {
            // done in the background: nothing to look at in the queue
            if let Some(s) = state.upgrade() {
                s.jobs.lock().unwrap().retain(|j| j.id != job.id);
            }
        }
    }
}

pub(crate) fn run_job(job: &Arc<Job>, work: &Path, engine: &str) {
    if !job.begin() {
        return; // cancelled
    }
    let recorder = Mutex::new(joblog::Recorder::new(&job.url));
    let run = || -> Result<PathBuf, String> {
        let ocr = ocr::engine(engine).map_err(|e| e.to_string())?;
        let mut emit = |e: vtt_events::Event| {
            recorder.lock().unwrap().observe(&e);
            job.emit(serde_json::to_value(e).unwrap_or(Value::Null))
        };
        let opts = pipeline::Options { update: job.update };
        pipeline::run_with(&job.url, work, ocr.as_ref(), opts, &mut emit).map_err(|e| e.to_string())
    };
    // a panic must not stop the queue
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
        .unwrap_or_else(|_| Err("internal error (panic), see the server log".into()));
    let recorder = recorder.into_inner().unwrap_or_else(|p| p.into_inner());
    let error = result.as_ref().err().map(|e| errors::explain(e).message);
    if let Err(e) = joblog::append(work, &recorder.finish(error)) {
        tracing::warn!("could not record the job: {e}");
    }
    match result {
        Ok(_) => {
            job.emit(json!({ "stage": "done" }));
            job.finish(Status::Done);
        }
        Err(e) => {
            tracing::error!("job for {}: {e}", job.url);
            let explained = errors::explain(&e);
            *job.error.lock().unwrap() = Some(explained.message.clone());
            job.emit(json!({
                "stage": "error",
                "error": explained.message,
                "hint": explained.hint,
                "details": explained.details,
            }));
            job.finish(Status::Error);
        }
    }
}

pub(crate) async fn list_jobs(State(s): State<Shared>) -> Json<Vec<Value>> {
    Json(s.jobs.lock().unwrap().iter().map(|j| j.summary()).collect())
}

/// Cancel a queued job, or forget a finished one.
pub(crate) async fn remove_job(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Json<Value>> {
    let job = s.job(&id)?;
    if job.cancel() {
        return Ok(Json(json!({})));
    }
    if job.status() == Status::Running {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "That job is running; it can't be stopped".into(),
        ));
    }
    s.jobs.lock().unwrap().retain(|j| j.id != id);
    Ok(Json(json!({})))
}

/// Forget the finished jobs.
pub(crate) async fn clear_jobs(State(s): State<Shared>) -> Json<Value> {
    s.jobs.lock().unwrap().retain(|j| j.active());
    Json(json!({}))
}

pub(crate) async fn events(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Sse<impl Stream<Item = Result<SseEvent, Infallible>>>> {
    let job = s.job(&id)?;
    // subscribed before reading the events: no wake-up can be missed
    let rx = job.changed.subscribe();
    let stream = stream::unfold((job, rx, 0usize), |(job, mut rx, sent)| async move {
        loop {
            let next = job.events.lock().unwrap().get(sent).cloned();
            if let Some(e) = next {
                let event = SseEvent::default().data(e.to_string());
                return Some((Ok(event), (job, rx, sent + 1)));
            }
            if !job.active() {
                // events are pushed before `done` is set: re-check once
                if job.events.lock().unwrap().len() <= sent {
                    return None;
                }
                continue;
            }
            if rx.changed().await.is_err() {
                return None;
            }
        }
    });
    Ok(Sse::new(stream))
}
