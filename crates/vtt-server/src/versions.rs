//! Versions of a song's tab (`history/`): list, read, restore.

use super::*;

/// The versions of a song's tab, newest first; `current` marks those identical to
/// `tab.txt`.
pub(crate) async fn versions(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Json<Vec<Value>>> {
    let d = s.song_dir(&id)?;
    let current = read_text(&d.join("tab.txt"));
    Ok(Json(
        history::list(&d)
            .into_iter()
            .map(|v| {
                let text = history::read(&d, &v.id).unwrap_or_default();
                let bars = text.lines().filter(|l| l.starts_with("bar")).count();
                let mut out = serde_json::to_value(&v).unwrap_or_else(|_| json!({}));
                merge(
                    &mut out,
                    json!({ "bars": bars, "current": text == current }),
                );
                out
            })
            .collect(),
    ))
}

pub(crate) async fn get_version(
    State(s): State<Shared>,
    UrlPath((id, version)): UrlPath<(String, String)>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    let v =
        history::Version::parse(&version).ok_or_else(|| ApiError::not_found("no such version"))?;
    let text = history::read(&d, &v.id).ok_or_else(|| ApiError::not_found("no such version"))?;
    let mut out = serde_json::to_value(&v).map_err(ApiError::internal)?;
    merge(&mut out, json!({ "text": text }));
    Ok(Json(out))
}

/// Make an old version the current tab (the current one is kept in the history).
pub(crate) async fn restore_version(
    State(s): State<Shared>,
    UrlPath((id, version)): UrlPath<(String, String)>,
) -> ApiResult<Json<Value>> {
    let d = s.song_dir(&id)?;
    if s.song_status(&id, Status::Running) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "The video is being processed, try again when it's done".into(),
        ));
    }
    let text = history::read(&d, &version).ok_or_else(|| ApiError::not_found("no such version"))?;
    history::backup(&d).map_err(ApiError::internal)?;
    history::record(&d, &text, history::Kind::Restore).map_err(ApiError::internal)?;
    // the newer reading was looked at
    clear_newer_reading(&d)?;
    learn_from(&s.work, &d, &text).await;
    let error = build(d.clone(), text.clone()).await?;
    Ok(Json(
        json!({ "error": error, "preview": preview(&d), "tab": text }),
    ))
}
