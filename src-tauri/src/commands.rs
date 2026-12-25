use std::path::PathBuf;

use tauri::{AppHandle, State};

use crate::{
    error::AppError,
    license::{self, LicenseStatus},
    models::{DownloadKind, DownloadTask, EngineStatus, MediaInfo, Settings},
    repository,
    services,
    secure_fs,
    state::AppState,
    usage::FreeUsageStatus,
};

#[tauri::command]
pub async fn get_engine_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EngineStatus, AppError> {
    let settings = state.inner.settings.lock().unwrap().clone();
    services::engines::status(&app, &settings).await
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<Settings, AppError> {
    Ok(state.inner.settings.lock().unwrap().clone())
}

#[tauri::command]
pub fn set_settings(
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, AppError> {
    let settings = settings.normalized()?;
    secure_fs::validate_download_dir(&settings.download_path()).map_err(AppError::Other)?;
    repository::save_settings(&state.inner.settings_path, &settings)?;

    *state.inner.settings.lock().unwrap() = settings.clone();
    *state.inner.semaphore.lock().unwrap() =
        std::sync::Arc::new(tokio::sync::Semaphore::new(settings.concurrency as usize));

    Ok(settings)
}

#[tauri::command]
pub fn get_free_usage(state: State<'_, AppState>) -> Result<FreeUsageStatus, AppError> {
    Ok(state.inner.usage.lock().unwrap().status())
}

#[tauri::command]
pub async fn choose_download_dir(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, AppError> {
    use tauri_plugin_dialog::DialogExt;

    let current = state.inner.settings.lock().unwrap().download_path();
    let picked = app
        .dialog()
        .file()
        .set_title("Choose where to save AudioHarbor downloads")
        .set_directory(current)
        .blocking_pick_folder();

    Ok(picked
        .and_then(|path| path.into_path().ok())
        .map(|path| path.display().to_string()))
}

#[tauri::command]
pub fn get_license_status(state: State<'_, AppState>) -> Result<LicenseStatus, AppError> {
    Ok(license::get_status(&state.inner))
}

#[tauri::command]
pub async fn activate_license(
    state: State<'_, AppState>,
    license_key: String,
) -> Result<LicenseStatus, AppError> {
    license::activate(&state.inner, &license_key).await
}

#[tauri::command]
pub async fn validate_license(state: State<'_, AppState>) -> Result<LicenseStatus, AppError> {
    Ok(license::validate(&state.inner).await)
}

#[tauri::command]
pub async fn deactivate_license(state: State<'_, AppState>) -> Result<LicenseStatus, AppError> {
    license::deactivate(&state.inner).await
}

#[tauri::command]
pub fn open_checkout_url(url: String) -> Result<(), AppError> {
    let parsed = url::Url::parse(&url).map_err(|_| AppError::InvalidUrl)?;
    if parsed.scheme() != "https" {
        return Err(AppError::Permission("Only HTTPS checkout links are allowed.".to_string()));
    }
    let host = parsed.host_str().unwrap_or_default();
    if host != "dodopayments.com" && !host.ends_with(".dodopayments.com") {
        return Err(AppError::Permission("That is not a supported checkout link.".to_string()));
    }
    services::reveal::open_url(parsed.as_str())
}

#[tauri::command]
pub async fn open_source_url(url: String) -> Result<(), AppError> {
    let parsed = services::net::validate_public_url(&url).await?;
    if parsed.scheme() != "https" {
        return Err(AppError::InvalidUrl);
    }
    services::reveal::open_url(parsed.as_str())
}

#[tauri::command]
pub async fn probe_url(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<MediaInfo, AppError> {
    let max_minutes = state.inner.settings.lock().unwrap().max_duration_minutes;
    services::probe::probe(&app, &url, max_minutes).await
}

#[tauri::command]
pub async fn probe_playlist(
    app: AppHandle,
    url: String,
) -> Result<services::probe::PlaylistInfo, AppError> {
    services::probe::playlist(&app, &url).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn start_download(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    kind: DownloadKind,
    format_id: Option<String>,
    quality: Option<u32>,
    subtitle_lang: Option<String>,
    output_dir: Option<String>,
    title: Option<String>,
    duration_secs: Option<f64>,
    on_event: tauri::ipc::Channel<DownloadTask>,
) -> Result<DownloadTask, AppError> {
    services::download::start(
        app,
        state.inner.clone(),
        url,
        kind,
        format_id,
        quality,
        subtitle_lang,
        output_dir,
        title,
        duration_secs,
        on_event,
    )
    .await
}

#[tauri::command]
pub fn cancel_download(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), AppError> {
    services::download::cancel(&app, &state.inner, &id);
    Ok(())
}

#[tauri::command]
pub fn list_tasks(state: State<'_, AppState>) -> Result<Vec<DownloadTask>, AppError> {
    Ok(state.inner.tasks.lock().unwrap().clone())
}

#[tauri::command]
pub fn list_history(state: State<'_, AppState>) -> Result<Vec<DownloadTask>, AppError> {
    Ok(state.inner.history.lock().unwrap().clone())
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<(), AppError> {
    let mut history = state.inner.history.lock().unwrap();
    history.clear();
    repository::save_history(&state.inner.history_path, &history)
}

#[tauri::command]
pub fn reveal_path(
    state: State<'_, AppState>,
    path: String,
) -> Result<(), AppError> {
    let settings = state.inner.settings.lock().unwrap().clone();
    let history_paths: Vec<String> = state
        .inner
        .history
        .lock()
        .unwrap()
        .iter()
        .filter_map(|task| task.path.clone())
        .collect();
    let target = allowed_reveal_target(&path, &settings.download_path(), &history_paths)?;
    services::reveal::reveal(&target)
}

fn allowed_reveal_target(
    raw: &str,
    download_dir: &std::path::Path,
    history_paths: &[String],
) -> Result<PathBuf, AppError> {
    let target = PathBuf::from(raw);
    let canonical = std::fs::canonicalize(&target)?;
    if let Ok(canonical_dir) = std::fs::canonicalize(download_dir) {
        if canonical.starts_with(&canonical_dir) {
            return Ok(canonical);
        }
    }
    for raw_history in history_paths {
        let Ok(history) = std::fs::canonicalize(PathBuf::from(raw_history)) else {
            continue;
        };
        if canonical == history {
            return Ok(canonical);
        }
        if history.parent() == Some(canonical.as_path()) {
            return Ok(canonical);
        }
    }
    Err(AppError::Permission(
        "That path is not in the download folder or download history.".to_string(),
    ))
}

#[tauri::command]
pub fn open_download_dir(state: State<'_, AppState>) -> Result<(), AppError> {
    let settings = state.inner.settings.lock().unwrap().clone();
    let dir = settings.download_path();
    std::fs::create_dir_all(&dir)?;
    services::reveal::reveal(&dir)
}

#[tauri::command]
pub async fn update_ytdlp(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EngineStatus, AppError> {
    services::engines::update_ytdlp(&app).await?;
    let settings = state.inner.settings.lock().unwrap().clone();
    services::engines::status(&app, &settings).await
}

#[tauri::command]
pub fn open_engine_page(which: String) -> Result<(), AppError> {
    let url = match which.as_str() {
        "ytdlp" => "https://github.com/yt-dlp/yt-dlp/releases/latest",
        "ffmpeg" => "https://ffmpeg.org/download.html",
        _ => return Err(AppError::Other("Unknown engine.".to_string())),
    };
    services::reveal::open_url(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_only_allows_download_dir_or_known_history_items() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("audioharbor-reveal-{nonce}"));
        let library = root.join("library");
        let elsewhere = root.join("elsewhere");
        std::fs::create_dir_all(&library).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        let downloaded = library.join("song.mp3");
        let unrelated = elsewhere.join("secret.txt");
        std::fs::write(&downloaded, b"ok").unwrap();
        std::fs::write(&unrelated, b"no").unwrap();

        let history = vec![downloaded.display().to_string()];
        assert!(allowed_reveal_target(
            &downloaded.display().to_string(),
            &library,
            &history
        )
        .is_ok());
        assert!(allowed_reveal_target(
            &library.display().to_string(),
            &library,
            &history
        )
        .is_ok());
        assert!(allowed_reveal_target(
            &unrelated.display().to_string(),
            &library,
            &history
        )
        .is_err());
        assert!(allowed_reveal_target(
            &elsewhere.display().to_string(),
            &library,
            &history
        )
        .is_err());

        std::fs::remove_dir_all(&root).unwrap();
    }
}
