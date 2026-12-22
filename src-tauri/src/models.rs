use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub download_dir: String,
    pub concurrency: u8,
    pub filename_template: String,
    pub ffmpeg_path: Option<String>,
    pub embed_metadata: bool,
    #[serde(default = "default_max_file_size_mb")]
    pub max_file_size_mb: u64,
    #[serde(default = "default_max_duration_minutes")]
    pub max_duration_minutes: u64,
}

pub const DEFAULT_MAX_FILE_SIZE_MB: u64 = 16_384;
pub const DEFAULT_MAX_DURATION_MINUTES: u64 = 360;

fn default_max_file_size_mb() -> u64 {
    DEFAULT_MAX_FILE_SIZE_MB
}

fn default_max_duration_minutes() -> u64 {
    DEFAULT_MAX_DURATION_MINUTES
}

impl Settings {
    pub fn default_for(dir: &Path) -> Self {
        Self {
            download_dir: dir.display().to_string(),
            concurrency: 2,
            filename_template: "%(title)s [%(id)s].%(ext)s".to_string(),
            ffmpeg_path: None,
            embed_metadata: true,
            max_file_size_mb: DEFAULT_MAX_FILE_SIZE_MB,
            max_duration_minutes: DEFAULT_MAX_DURATION_MINUTES,
        }
    }

    pub fn normalized(mut self) -> Result<Self, AppError> {
        self.download_dir = self.download_dir.trim().to_string();
        if self.download_dir.is_empty() {
            return Err(AppError::Other("Choose a download folder.".to_string()));
        }

        self.filename_template = self.filename_template.trim().to_string();
        if self.filename_template.is_empty() {
            self.filename_template = "%(title)s [%(id)s].%(ext)s".to_string();
        }
        if self.filename_template.len() > 200 {
            return Err(AppError::Other(
                "The filename template is too long.".to_string(),
            ));
        }
        if self.filename_template.contains('/')
            || self.filename_template.contains('\\')
            || self.filename_template.contains(':')
            || self.filename_template.contains('\0')
            || self.filename_template.contains("..")
        {
            return Err(AppError::Other(
                "The filename template cannot contain path separators or '..'.".to_string(),
            ));
        }
        if !self.filename_template.contains("%(ext)s") {
            self.filename_template.push_str(".%(ext)s");
        }

        self.concurrency = self.concurrency.clamp(1, 4);
        self.max_file_size_mb = self.max_file_size_mb.clamp(1, 65_536);
        self.max_duration_minutes = self.max_duration_minutes.clamp(1, 1_440);

        if let Some(raw) = self.ffmpeg_path.clone() {
            let trimmed = raw.trim().to_string();
            self.ffmpeg_path = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            };
        }

        Ok(self)
    }

    pub fn download_path(&self) -> PathBuf {
        PathBuf::from(&self.download_dir)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadKind {
    #[default]
    Audio,
    Video,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration_secs: Option<f64>,
    pub thumbnail: Option<String>,
    pub extractor: Option<String>,
    pub webpage_url: String,
    pub format_id: String,
    pub format_label: String,
    pub ext: String,
    pub acodec: Option<String>,
    pub abr: Option<f64>,
    pub filesize: Option<u64>,
    pub video: Option<VideoInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub format_id: String,
    pub label: String,
    pub ext: String,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub filesize: Option<u64>,
    pub has_audio: bool,
    pub available_heights: Vec<u32>,
    pub subtitle_lang: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskStatus {
    Queued,
    Downloading,
    Extracting,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTask {
    pub id: String,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub kind: DownloadKind,
    pub status: TaskStatus,
    pub percent: f64,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub path: Option<String>,
    pub error: Option<String>,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub ytdlp_version: Option<String>,
    pub ffmpeg_version: Option<String>,
    pub ffmpeg_path: Option<String>,
    pub ffprobe_path: Option<String>,
    pub custom_ffmpeg: bool,
    pub ready: bool,
    pub problem: Option<String>,
}
