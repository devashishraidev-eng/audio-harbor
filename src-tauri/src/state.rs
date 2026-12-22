use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::AtomicBool,
        Arc, Mutex,
    },
};

use tauri::{AppHandle, Manager};
use tauri_plugin_shell::process::CommandChild;
use tokio::sync::Semaphore;
use tracing_appender::non_blocking::WorkerGuard;

use crate::{
    error::AppError,
    license::LicenseState,
    models::{DownloadTask, Settings},
    repository, secure_fs,
    usage::FreeUsage,
};

pub struct ActiveTask {
    pub child: Arc<Mutex<Option<CommandChild>>>,
    pub cancelled: Arc<AtomicBool>,
}

pub struct Inner {
    pub settings: Mutex<Settings>,
    pub history: Mutex<Vec<DownloadTask>>,
    pub tasks: Mutex<Vec<DownloadTask>>,
    pub active: Mutex<HashMap<String, ActiveTask>>,
    pub semaphore: Mutex<Arc<Semaphore>>,
    pub usage: Mutex<FreeUsage>,
    pub free_in_flight: Mutex<u32>,
    pub license: Mutex<LicenseState>,
    #[allow(dead_code)]
    pub app_data_dir: PathBuf,
    pub settings_path: PathBuf,
    pub history_path: PathBuf,
    pub usage_path: PathBuf,
    pub usage_backup_path: PathBuf,
    pub license_path: PathBuf,
    #[allow(dead_code)]
    pub log_guard: Mutex<Option<WorkerGuard>>,
}

#[derive(Clone)]
pub struct AppState {
    pub inner: Arc<Inner>,
}

impl AppState {
    pub fn new(app: &AppHandle) -> Result<Self, AppError> {
        let app_data_dir = app.path().app_data_dir()?;
        secure_fs::create_private_dir(&app_data_dir)?;
        secure_fs::harden_tree(&app_data_dir);

        let settings_path = app_data_dir.join("settings.json");
        let history_path = app_data_dir.join("history.json");
        let usage_path = app_data_dir.join("usage.json");
        let usage_backup_path = app_data_dir.join("usage.backup.json");
        let license_path = app_data_dir.join("license.json");
        for path in [
            &settings_path,
            &history_path,
            &usage_path,
            &usage_backup_path,
            &license_path,
        ] {
            secure_fs::harden_file(path);
        }
        let log_guard = crate::logging::init(app);

        let base = app
            .path()
            .audio_dir()
            .ok()
            .or_else(|| app.path().home_dir().ok().map(|home| home.join("Music")))
            .unwrap_or_else(|| app_data_dir.clone());
        let default_dir = base.join("AudioHarbor");
        std::fs::create_dir_all(&default_dir)?;

        let mut settings = repository::load_settings(&settings_path)
            .unwrap_or_else(|_| Settings::default_for(&default_dir))
            .normalized()
            .unwrap_or_else(|_| Settings::default_for(&default_dir));
        if secure_fs::validate_download_dir(&settings.download_path()).is_err() {
            settings = Settings::default_for(&default_dir);
            let _ = secure_fs::validate_download_dir(&settings.download_path());
        }

        let history = repository::load_history(&history_path).unwrap_or_default();
        let usage = repository::load_usage(&usage_path, &usage_backup_path).normalized();
        let license = repository::load_license(&license_path);
        // Heal a missing or edited copy at startup so one deleted file cannot
        // silently reset the allowance.
        if let Err(error) = repository::save_usage(&usage_path, &usage_backup_path, &usage) {
            tracing::warn!(%error, "failed to persist free download usage");
        }
        let permits = settings.concurrency.clamp(1, 4) as usize;

        Ok(Self {
            inner: Arc::new(Inner {
                settings: Mutex::new(settings),
                history: Mutex::new(history),
                tasks: Mutex::new(Vec::new()),
                active: Mutex::new(HashMap::new()),
                semaphore: Mutex::new(Arc::new(Semaphore::new(permits))),
                usage: Mutex::new(usage),
                free_in_flight: Mutex::new(0),
                license: Mutex::new(license),
                app_data_dir,
                settings_path,
                history_path,
                usage_path,
                usage_backup_path,
                license_path,
                log_guard: Mutex::new(log_guard),
            }),
        })
    }
}
