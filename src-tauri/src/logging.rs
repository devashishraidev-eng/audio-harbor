use std::path::Path;

use tauri::{AppHandle, Manager};
use tracing_appender::non_blocking::WorkerGuard;

pub const LOG_RETENTION_FILES: usize = 30;

pub fn init(app: &AppHandle) -> Option<WorkerGuard> {
    let dir = app.path().app_log_dir().ok()?;
    crate::secure_fs::create_private_dir(&dir).ok()?;
    prune_old_logs(&dir, LOG_RETENTION_FILES);
    crate::secure_fs::harden_dir_files(&dir);

    let appender = tracing_appender::rolling::daily(dir, "audioharbor.log");
    let (writer, guard) = tracing_appender::non_blocking(appender);

    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(writer)
        .with_max_level(tracing::Level::INFO);

    if subscriber.try_init().is_ok() {
        Some(guard)
    } else {
        None
    }
}

/// Keep only the most recent daily log files. Log filenames embed the date,
/// so lexical order is chronological; pruning is best-effort and never
/// prevents the app from starting.
pub fn prune_old_logs(dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut logs: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("audioharbor.log"))
        .filter(|entry| entry.path().is_file())
        .map(|entry| entry.path())
        .collect();
    if logs.len() <= keep {
        return;
    }
    logs.sort();
    let remove_count = logs.len().saturating_sub(keep);
    for path in logs.into_iter().take(remove_count) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prunes_old_daily_logs_to_the_retention_cap() {
        let dir = std::env::temp_dir().join(format!(
            "audioharbor-logs-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        for day in 1..=35 {
            std::fs::write(
                dir.join(format!("audioharbor.log.2026-11-{day:02}")),
                b"log",
            )
            .unwrap();
        }
        prune_old_logs(&dir, 30);
        let mut remaining: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        remaining.sort();
        assert_eq!(remaining.len(), 30);
        assert!(!remaining.contains(&"audioharbor.log.2026-11-01".to_string()));
        assert!(remaining.contains(&"audioharbor.log.2026-11-35".to_string()));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
