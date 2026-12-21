//! Export and import of songs as zip archives (see [`crate::backup`]).

use super::*;

/// Largest archive accepted by `/api/import`.
pub(crate) const IMPORT_LIMIT: usize = 1 << 30;

pub(crate) async fn zip_response(dirs: Vec<PathBuf>, filename: &str) -> ApiResult<Response> {
    let bytes = tokio::task::spawn_blocking(move || backup::export(&dirs))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", filename.replace('"', "")),
            ),
        ],
        bytes,
    )
        .into_response())
}

pub(crate) async fn export_song(
    State(s): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> ApiResult<Response> {
    let d = s.song_dir(&id)?;
    zip_response(vec![d], &format!("{id}.zip")).await
}

pub(crate) async fn export_library(State(s): State<Shared>) -> ApiResult<Response> {
    let dirs = backup::library(&s.work).map_err(ApiError::internal)?;
    zip_response(dirs, "video-to-tab-library.zip").await
}

#[derive(Deserialize)]
pub(crate) struct ImportQuery {
    #[serde(default)]
    replace: bool,
}

pub(crate) async fn import(
    State(s): State<Shared>,
    Query(q): Query<ImportQuery>,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    let done = tokio::task::spawn_blocking(move || {
        backup::import(&s.work, &body, q.replace, |id| {
            s.song_status(id, Status::Running) || s.song_status(id, Status::Queued)
        })
    })
    .await
    .map_err(ApiError::internal)??;
    Ok(Json(
        json!({ "imported": done.imported, "skipped": done.skipped }),
    ))
}
