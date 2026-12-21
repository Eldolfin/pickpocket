//! Automatic updates: songs made by an older pipeline version are re-processed when
//! the queue is empty (`/api/updates` turns it on or off).

use super::*;

/// `<work>/settings.json`: server settings changed from the UI.
#[derive(Serialize, Deserialize)]
pub(crate) struct Settings {
    /// Update songs made by an older pipeline version.
    #[serde(default = "yes")]
    pub(crate) auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { auto_update: true }
    }
}

pub(crate) const SETTINGS: &str = "settings.json";

pub(crate) fn load_settings(work: &Path) -> Settings {
    std::fs::read_to_string(work.join(SETTINGS))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Songs made by another pipeline version that can be updated (their video is kept;
/// those without one would have to be downloaded again, they're left alone), not
/// already failed with this version: `(id, url, title)`, favorites first, then the most
/// recently added.
pub(crate) fn outdated(work: &Path) -> Vec<(String, String, String)> {
    let mut songs: Vec<_> = std::fs::read_dir(work)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|d| d.join("meta.json").is_file() && d.join("info.json").is_file())
        .filter(|d| {
            std::fs::read_dir(d)
                .into_iter()
                .flatten()
                .flatten()
                .any(|f| {
                    f.file_name()
                        .to_str()
                        .is_some_and(|n| n.starts_with("video."))
                })
        })
        .filter_map(|d| {
            let meta = pipeline::load_meta(&d);
            let current = vtt_pipeline::PIPELINE_VERSION;
            (meta.pipeline != current && meta.update_failed != current).then_some((name(&d), meta))
        })
        .collect();
    songs.sort_by_key(|(_, m)| (std::cmp::Reverse(m.favorite), std::cmp::Reverse(m.added)));
    songs
        .into_iter()
        .map(|(id, m)| {
            let url = format!("https://www.youtube.com/watch?v={id}");
            (id, url, m.title)
        })
        .collect()
}

/// The next song to update as a running job (added to the queue list), if updates are
/// on and one is left that wasn't tried yet and has no job of its own.
pub(crate) fn next_update(s: &AppState, tried: &mut HashSet<String>) -> Option<Arc<Job>> {
    if !*s.updates.lock().unwrap() {
        return None;
    }
    let (url, id, title) = outdated(&s.work).into_iter().find_map(|(id, url, title)| {
        let busy = s.song_status(&id, Status::Queued) || s.song_status(&id, Status::Running);
        (!busy && !tried.contains(&id)).then_some((url, id, title))
    })?;
    tried.insert(id.clone());
    tracing::info!(
        "updating {id} to pipeline version {}",
        vtt_pipeline::PIPELINE_VERSION
    );
    let job = Job::new(url, id, title, true);
    s.jobs.lock().unwrap().push(job.clone());
    Some(job)
}

pub(crate) fn updates_report(s: &AppState) -> Value {
    let work = s.work.clone();
    let pending = outdated(&work)
        .iter()
        .filter(|(id, ..)| !s.song_status(id, Status::Running))
        .count();
    json!({
        "enabled": *s.updates.lock().unwrap(),
        "locked": s.updates_locked,
        "version": vtt_pipeline::PIPELINE_VERSION,
        "pending": pending,
    })
}

pub(crate) async fn get_updates(State(s): State<Shared>) -> ApiResult<Json<Value>> {
    tokio::task::spawn_blocking(move || Json(updates_report(&s)))
        .await
        .map_err(ApiError::internal)
}

#[derive(Deserialize)]
pub(crate) struct UpdatesIn {
    enabled: bool,
}

pub(crate) async fn set_updates(
    State(s): State<Shared>,
    Json(body): Json<UpdatesIn>,
) -> ApiResult<Json<Value>> {
    if body.enabled && s.updates_locked {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Automatic updates are turned off on the server (VTT_AUTO_UPDATE)".into(),
        ));
    }
    let settings = Settings {
        auto_update: body.enabled,
    };
    let text = serde_json::to_string_pretty(&settings).map_err(ApiError::internal)?;
    std::fs::write(s.work.join(SETTINGS), text).map_err(ApiError::internal)?;
    *s.updates.lock().unwrap() = body.enabled;
    if body.enabled {
        let _ = s.queue.send(Work::Wake);
    }
    get_updates(State(s)).await
}
