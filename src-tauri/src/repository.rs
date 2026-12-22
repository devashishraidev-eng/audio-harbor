use std::path::Path;

use crate::error::AppError;
use crate::license::LicenseState;
use crate::models::{DownloadTask, Settings};
use crate::redact;
use crate::secure_fs;
use crate::usage::FreeUsage;

const HISTORY_LIMIT: usize = 500;

pub fn load_settings(path: &Path) -> Result<Settings, AppError> {
    let text = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

pub fn save_settings(path: &Path, settings: &Settings) -> Result<(), AppError> {
    atomic_write(path, &serde_json::to_vec_pretty(settings)?)
}

pub fn load_history(path: &Path) -> Result<Vec<DownloadTask>, AppError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(path)?;
    let mut items: Vec<DownloadTask> = serde_json::from_str(&text)?;
    items.truncate(HISTORY_LIMIT);
    for item in &mut items {
        redact_task(item);
    }
    Ok(items)
}

pub fn save_history(path: &Path, items: &[DownloadTask]) -> Result<(), AppError> {
    let mut limited: Vec<DownloadTask> = items.iter().take(HISTORY_LIMIT).cloned().collect();
    for item in &mut limited {
        redact_task(item);
    }
    atomic_write(path, &serde_json::to_vec_pretty(&limited)?)
}

fn redact_task(task: &mut DownloadTask) {
    task.url = redact::redact_url(&task.url);
    task.error = task.error.as_deref().map(redact::redact_urls_in_text);
}

pub fn load_usage(path: &Path, backup: &Path) -> FreeUsage {
    match (read_usage(path), read_usage(backup)) {
        (Some(primary), Some(mirror)) => {
            if primary.successful_downloads >= mirror.successful_downloads {
                primary
            } else {
                mirror
            }
        }
        (Some(primary), None) => primary,
        (None, Some(mirror)) => mirror,
        (None, None) => FreeUsage::default(),
    }
}

pub fn save_usage(path: &Path, backup: &Path, usage: &FreeUsage) -> Result<(), AppError> {
    let bytes = serde_json::to_vec_pretty(usage)?;
    atomic_write(path, &bytes)?;
    atomic_write(backup, &bytes)
}

pub fn load_license(path: &Path) -> LicenseState {
    let Ok(text) = std::fs::read_to_string(path) else {
        return LicenseState::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_license(path: &Path, license: &LicenseState) -> Result<(), AppError> {
    atomic_write(path, &serde_json::to_vec_pretty(license)?)
}

pub fn clear_license(path: &Path) -> Result<(), AppError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn read_usage(path: &Path) -> Option<FreeUsage> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        secure_fs::create_private_dir(parent)?;
    }
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("state");
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    secure_fs::write_private(&tmp, bytes)?;
    if let Err(error) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(error.into());
    }
    secure_fs::harden_file(path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_usage_paths() -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("audioharbor-usage-{nonce}"));
        std::fs::create_dir_all(&dir).unwrap();
        (
            dir.join("usage.json"),
            dir.join("usage.backup.json"),
            dir,
        )
    }

    #[test]
    fn usage_round_trips_and_defaults_when_missing() {
        let (path, backup, dir) = temp_usage_paths();

        assert_eq!(load_usage(&path, &backup).status().used, 0);

        save_usage(
            &path,
            &backup,
            &FreeUsage {
                successful_downloads: 3,
            },
        )
        .unwrap();

        let loaded = load_usage(&path, &backup);
        assert_eq!(loaded.status().used, 3);
        assert_eq!(loaded.status().remaining, 2);
        assert!(backup.exists());
        let tmp = path.with_file_name(format!(".usage.json.{}.tmp", std::process::id()));
        assert!(!tmp.exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file_mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(file_mode, 0o600);
            let dir_mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
        }

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn deleting_the_primary_file_does_not_reset_the_count() {
        let (path, backup, dir) = temp_usage_paths();
        save_usage(
            &path,
            &backup,
            &FreeUsage {
                successful_downloads: 4,
            },
        )
        .unwrap();

        std::fs::remove_file(&path).unwrap();
        assert_eq!(load_usage(&path, &backup).status().used, 4);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_edited_primary_cannot_lower_the_backup_count() {
        let (path, backup, dir) = temp_usage_paths();
        std::fs::write(&path, r#"{"successfulDownloads":0}"#).unwrap();
        std::fs::write(&backup, r#"{"successfulDownloads":5}"#).unwrap();

        assert_eq!(load_usage(&path, &backup).status().used, 5);

        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn saved_history_redacts_url_tokens_and_errors() {
        let (usage_path, _, dir) = temp_usage_paths();
        let history_path = dir.join("history.json");
        let task: DownloadTask = serde_json::from_value(serde_json::json!({
            "id": "t1",
            "url": "https://cdn.example.com/a.mp3?token=secret",
            "title": "Song",
            "status": "completed",
            "percent": 100.0,
            "error": "failed https://cdn.example.com/a.mp3?sig=abc 403",
            "createdAt": 1
        }))
        .unwrap();
        save_history(&history_path, &[task]).unwrap();
        let raw = std::fs::read_to_string(&history_path).unwrap();
        assert!(!raw.contains("secret"));
        assert!(!raw.contains("sig=abc"));
        let loaded = load_history(&history_path).unwrap();
        assert_eq!(loaded[0].url, "https://cdn.example.com/a.mp3");
        assert_eq!(
            loaded[0].error.as_deref(),
            Some("failed https://cdn.example.com/a.mp3 403")
        );
        drop(usage_path);
        std::fs::remove_dir_all(&dir).unwrap();
    }

}
