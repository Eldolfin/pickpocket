//! System: dependency check (`/api/health`) and the running commit (`/api/version`).

use super::*;

/// Recent pipeline runs shown with the health report.
pub(crate) const RECENT_JOBS: usize = 20;

#[derive(Serialize)]
pub(crate) struct HealthReport {
    #[serde(flatten)]
    health: health::Health,
    recent_jobs: Vec<joblog::JobRecord>,
}

/// Always 200: the overall state is in `status` ("ok" / "degraded").
pub(crate) async fn health_check(State(s): State<Shared>) -> ApiResult<Json<HealthReport>> {
    let (ocr, work) = (s.ocr.clone(), s.work.clone());
    let report = tokio::task::spawn_blocking(move || HealthReport {
        health: health::check(&ocr),
        recent_jobs: joblog::recent(&work, RECENT_JOBS),
    })
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(report))
}

/// A commit: full sha, subject line, committer date (ISO 8601).
#[derive(Serialize, serde::Deserialize, Clone)]
pub(crate) struct Commit {
    sha: String,
    subject: String,
    date: String,
}

/// What `GET /api/version` returns: the commit this server was built from and, when
/// it runs as the local always-on instance, the deploy watcher's view of `master`
/// (written by `deploy/local/deploy.sh` into the file `VTT_DEPLOY_STATUS` names).
#[derive(Serialize)]
pub(crate) struct VersionReport {
    commit: Option<Commit>,
    /// Built from a checkout with uncommitted changes.
    dirty: bool,
    deploy: Option<serde_json::Value>,
}

pub(crate) fn build_commit() -> Option<Commit> {
    let sha = env!("VTT_BUILD_COMMIT");
    (!sha.is_empty()).then(|| Commit {
        sha: sha.to_string(),
        subject: env!("VTT_BUILD_SUBJECT").to_string(),
        date: env!("VTT_BUILD_DATE").to_string(),
    })
}

pub(crate) async fn version() -> Json<VersionReport> {
    let deploy = std::env::var_os("VTT_DEPLOY_STATUS")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok());
    Json(VersionReport {
        commit: build_commit(),
        dirty: env!("VTT_BUILD_DIRTY") == "true",
        deploy,
    })
}
