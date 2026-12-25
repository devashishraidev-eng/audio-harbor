use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex as StdMutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use tauri::{ipc::Channel, AppHandle, Emitter};
use tauri_plugin_shell::process::{CommandChild, CommandEvent};
use tracing::{info, warn};

use crate::{
    error::AppError,
    license,
    models::{DownloadKind, DownloadTask, Settings, TaskStatus},
    redact, repository, secure_fs,
    services::{engines, net, probe},
    state::{ActiveTask, Inner},
    usage::FREE_DOWNLOAD_LIMIT,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const MAX_PENDING_TASKS: usize = 100;
const MIN_FREE_DISK_BYTES: u64 = 512 * 1024 * 1024;
const FFMPEG_TIMEOUT: Duration = Duration::from_secs(900);

fn ensure_queue_capacity(active: usize) -> Result<(), AppError> {
    if active >= MAX_PENDING_TASKS {
        Err(AppError::Other(format!(
            "Download queue is full ({MAX_PENDING_TASKS} tasks). Wait for a download to finish."
        )))
    } else {
        Ok(())
    }
}

fn ensure_disk_headroom(available: Option<u64>) -> Result<(), AppError> {
    match available {
        Some(bytes) if bytes < MIN_FREE_DISK_BYTES => Err(AppError::Download(
            "Not enough free disk space. Keep at least 512 MB free before downloading.".to_string(),
        )),
        _ => Ok(()),
    }
}

fn ensure_duration_limit(duration_secs: Option<f64>, max_minutes: u64) -> Result<(), AppError> {
    if let Some(duration) = duration_secs {
        if duration.is_finite() && duration > max_minutes as f64 * 60.0 {
            return Err(AppError::Download(format!(
                "That media is longer than the {max_minutes}-minute limit in Settings."
            )));
        }
    }
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn new_id() -> String {
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("t{:x}{:x}", now_ms(), counter)
}

fn upsert(inner: &Inner, task: &DownloadTask) {
    let mut tasks = inner.tasks.lock().unwrap();
    if let Some(existing) = tasks.iter_mut().find(|item| item.id == task.id) {
        *existing = task.clone();
    } else {
        tasks.push(task.clone());
    }
}

fn snapshot(inner: &Inner, id: &str) -> Option<DownloadTask> {
    inner
        .tasks
        .lock()
        .unwrap()
        .iter()
        .find(|item| item.id == id)
        .cloned()
}

/// Terminal-only global event so history refreshes even if a channel is gone.
fn emit(app: &AppHandle, task: &DownloadTask) {
    let _ = app.emit("download://finished", task);
}

/// High-frequency path. Tauri documents channels as the fast route for
/// streaming progress; `send` is ordered and sidesteps the event system.
fn send(channel: &Channel<DownloadTask>, task: &DownloadTask) {
    let _ = channel.send(task.clone());
}

fn is_terminal(status: TaskStatus) -> bool {
    matches!(
        status,
        TaskStatus::Completed | TaskStatus::Cancelled | TaskStatus::Failed
    )
}

fn finish(app: &AppHandle, inner: &Inner, task: DownloadTask) {
    upsert(inner, &task);
    emit(app, &task);

    let mut stored = task.clone();
    stored.url = redact::redact_url(&stored.url);
    stored.error = stored.error.as_deref().map(redact::redact_urls_in_text);
    let mut history = inner.history.lock().unwrap();
    history.retain(|item| item.id != stored.id);
    history.insert(0, stored);
    if history.len() > 500 {
        history.truncate(500);
    }
    if let Err(error) = repository::save_history(&inner.history_path, &history) {
        warn!(%error, "failed to persist download history");
    }
}

/// The free allowance counts completed MP3 conversions only. Probe, queue,
/// cancel, and failure do not consume a download, and nothing here is
/// time-based: it is a single lifetime count.
fn record_free_download(inner: &Inner) {
    let mut usage = inner.usage.lock().unwrap();
    if !usage.record_success() {
        return;
    }
    if let Err(error) =
        repository::save_usage(&inner.usage_path, &inner.usage_backup_path, &usage)
    {
        warn!(%error, "failed to persist free download usage");
    }
}

/// Reserves one of the five lifetime free slots before a task is queued, so a
/// batch of concurrent starts cannot exceed the allowance.
pub struct FreeSlot {
    inner: Arc<Inner>,
    committed: bool,
}

impl FreeSlot {
    fn commit(mut self) {
        record_free_download(&self.inner);
        self.committed = true;
    }
}

impl Drop for FreeSlot {
    fn drop(&mut self) {
        if !self.committed {
            let mut in_flight = self.inner.free_in_flight.lock().unwrap();
            *in_flight = in_flight.saturating_sub(1);
        }
    }
}

fn reserve_free_slot(inner: &Arc<Inner>) -> Result<FreeSlot, AppError> {
    let usage = inner.usage.lock().unwrap();
    let mut in_flight = inner.free_in_flight.lock().unwrap();
    if usage.successful_downloads.saturating_add(*in_flight) >= FREE_DOWNLOAD_LIMIT {
        return Err(AppError::License(
            "Free downloads used. Open License and activate a pass to continue.".to_string(),
        ));
    }
    *in_flight += 1;
    drop(in_flight);
    drop(usage);
    Ok(FreeSlot {
        inner: inner.clone(),
        committed: false,
    })
}

fn fail(app: &AppHandle, inner: &Inner, id: &str, message: String) {
    if let Some(mut task) = snapshot(inner, id) {
        if is_terminal(task.status) {
            return;
        }
        task.status = TaskStatus::Failed;
        task.error = Some(message);
        task.speed = None;
        task.eta = None;
        finish(app, inner, task);
    }
    inner.active.lock().unwrap().remove(id);
}

fn mark_cancelled(app: &AppHandle, inner: &Inner, id: &str) {
    if let Some(mut task) = snapshot(inner, id) {
        if is_terminal(task.status) {
            return;
        }
        task.status = TaskStatus::Cancelled;
        task.speed = None;
        task.eta = None;
        finish(app, inner, task);
    }
    inner.active.lock().unwrap().remove(id);
}

#[allow(clippy::too_many_arguments)]
pub async fn start(
    app: AppHandle,
    inner: Arc<Inner>,
    url: String,
    kind: DownloadKind,
    format_id: Option<String>,
    quality: Option<u32>,
    subtitle_lang: Option<String>,
    output_dir: Option<String>,
    title: Option<String>,
    duration_secs: Option<f64>,
    on_event: Channel<DownloadTask>,
) -> Result<DownloadTask, AppError> {
    let parsed = probe::validate_public_url(&url).await?;
    let url = parsed.to_string();
    let settings = inner.settings.lock().unwrap().clone();
    let semaphore = inner.semaphore.lock().unwrap().clone();
    ensure_duration_limit(duration_secs, settings.max_duration_minutes)?;
    let download_dir = output_dir
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| settings.download_path());
    ensure_disk_headroom(secure_fs::available_space(&download_dir))?;
    let subtitle_lang = subtitle_lang
        .filter(|value| valid_subtitle_lang(value))
        .map(|value| value.trim().to_string());

    let licensed = license::check_download_access(&inner).await?;
    let free_slot = if licensed {
        None
    } else {
        Some(reserve_free_slot(&inner)?)
    };

    let id = new_id();
    let task = DownloadTask {
        id: id.clone(),
        url: redact::redact_url(&url),
        title: title
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| url.clone()),
        kind,
        status: TaskStatus::Queued,
        percent: 0.0,
        speed: None,
        eta: None,
        downloaded_bytes: None,
        total_bytes: None,
        path: None,
        error: None,
        created_at: now_ms(),
    };

    let cancelled = Arc::new(AtomicBool::new(false));
    let child_slot: Arc<StdMutex<Option<CommandChild>>> = Arc::new(StdMutex::new(None));
    {
        let mut active = inner.active.lock().unwrap();
        ensure_queue_capacity(active.len())?;
        active.insert(
            id.clone(),
            ActiveTask {
                child: child_slot.clone(),
                cancelled: cancelled.clone(),
            },
        );
    }
    upsert(&inner, &task);
    send(&on_event, &task);

    let app_task = app.clone();
    let inner_task = inner.clone();
    let task_id = id.clone();

    tauri::async_runtime::spawn(async move {
        let permit = match semaphore.acquire_owned().await {
            Ok(permit) => permit,
            Err(_) => {
                fail(
                    &app_task,
                    &inner_task,
                    &task_id,
                    "Download queue closed.".to_string(),
                );
                return;
            }
        };

        if cancelled.load(Ordering::SeqCst) {
            mark_cancelled(&app_task, &inner_task, &task_id);
            drop(permit);
            return;
        }

        let result = run(
            app_task.clone(),
            inner_task.clone(),
            task_id.clone(),
            url,
            kind,
            format_id,
            quality,
            subtitle_lang,
            download_dir,
            free_slot,
            settings,
            child_slot,
            cancelled.clone(),
            on_event,
        )
        .await;

        if let Err(error) = result {
            if cancelled.load(Ordering::SeqCst) {
                mark_cancelled(&app_task, &inner_task, &task_id);
            } else {
                fail(&app_task, &inner_task, &task_id, error.to_string());
            }
        }

        drop(permit);
    });

    Ok(task)
}

pub fn cancel(app: &AppHandle, inner: &Arc<Inner>, id: &str) {
    let active = inner.active.lock().unwrap().remove(id);
    if let Some(active) = active {
        active.cancelled.store(true, Ordering::SeqCst);
        if let Some(child) = active.child.lock().unwrap().take() {
            let _ = child.kill();
        }
    }
    mark_cancelled(app, inner, id);
}

/// Kill every sidecar before the process exits. Tauri's shell plugin does not
/// do this for Rust-spawned children unless `kill_on_drop` is set on each
/// command; this is the last-resort sweep for downloads still in flight.
pub fn shutdown_all(inner: &Arc<Inner>) {
    let active: Vec<ActiveTask> = {
        let mut tasks = inner.active.lock().unwrap();
        tasks.drain().map(|(_, task)| task).collect()
    };

    for task in active {
        task.cancelled.store(true, Ordering::SeqCst);
        if let Some(child) = task.child.lock().unwrap().take() {
            let _ = child.kill();
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run(
    app: AppHandle,
    inner: Arc<Inner>,
    id: String,
    url: String,
    kind: DownloadKind,
    format_id: Option<String>,
    quality: Option<u32>,
    subtitle_lang: Option<String>,
    download_dir: PathBuf,
    mut free_slot: Option<FreeSlot>,
    settings: Settings,
    child_slot: Arc<StdMutex<Option<CommandChild>>>,
    cancelled: Arc<AtomicBool>,
    on_event: Channel<DownloadTask>,
) -> Result<(), AppError> {
    std::fs::create_dir_all(&download_dir)?;
    let temp_dir = download_dir.join(".audioharbor-tmp").join(&id);
    std::fs::create_dir_all(&temp_dir)?;

    let engines = engines::resolve_ffmpeg(&settings).ok_or_else(|| {
        AppError::Engine(
            "ffmpeg and ffprobe are required. Install ffmpeg or set its path in Settings."
                .to_string(),
        )
    })?;
    engines::verify_engine_paths(&engines)
        .map_err(AppError::Engine)?;

    let mut task = snapshot(&inner, &id).ok_or(AppError::NotFound)?;

    let probed = if task.title == task.url {
        probe::probe(&app, &url, settings.max_duration_minutes).await.ok()
    } else {
        None
    };
    if let Some(info) = probed {
        task.title = info.title;
        upsert(&inner, &task);
        send(&on_event, &task);
    }

    task.status = TaskStatus::Downloading;
    upsert(&inner, &task);
    send(&on_event, &task);

    let format = match kind {
        DownloadKind::Video => video_format(quality),
        DownloadKind::Audio => format_id
            .filter(|value| !value.trim().is_empty())
            .map(with_fallback)
            .unwrap_or_else(|| "bestaudio/best".to_string()),
    };

    let proxy = net::proxy_url()?;
    let download_args = build_download_args(
        format,
        &temp_dir,
        &engines.dir,
        &settings,
        &url,
        if kind == DownloadKind::Video {
            Some("res,br")
        } else {
            None
        },
        Some(&proxy),
    );

    info!(task = %id, ffmpeg = %engines.ffmpeg.display(), "downloading source audio");

    let command = crate::services::sandbox::command(
        &app,
        engines::ytdlp_program(&app),
        Some(&temp_dir),
    )?
    .kill_on_drop(true)
    .set_process_group(true);
    let (mut events, child) = command
        .args(download_args)
        .spawn()
        .map_err(|error| AppError::Engine(format!("yt-dlp could not start: {error}")))?;

    *child_slot.lock().unwrap() = Some(child);

    let mut source_path: Option<String> = None;
    let mut last_error: Option<String> = None;
    let mut exit_code: Option<i32> = None;
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    while let Some(event) = events.recv().await {
        match event {
            CommandEvent::Stdout(bytes) => {
                let chunk = String::from_utf8_lossy(&bytes);
                for piece in chunk.split(['\r', '\n']) {
                    let piece = piece.trim();
                    if piece.is_empty() {
                        continue;
                    }

                    if let Some(rest) = piece.split_once("AH|").map(|(_, rest)| rest) {
                        if cancelled.load(Ordering::SeqCst) {
                            continue;
                        }
                        if let Some(progress) = parse_progress(rest) {
                            task.status = TaskStatus::Downloading;
                            task.percent = progress.percent;
                            task.speed = progress.speed;
                            task.eta = progress.eta;
                            task.downloaded_bytes = progress.downloaded;
                            task.total_bytes = progress.total.or(task.total_bytes);

                            if last_emit.elapsed() >= Duration::from_millis(250)
                                || progress.percent >= 99.9
                            {
                                upsert(&inner, &task);
                                send(&on_event, &task);
                                last_emit = Instant::now();
                            }
                        }
                    } else if let Some(rest) = piece.split_once("AHFILE|").map(|(_, rest)| rest) {
                        source_path = Some(rest.trim().to_string());
                    }
                }
            }
            CommandEvent::Stderr(bytes) => {
                if let Some(line) =
                    engines::last_error_line(&bytes).filter(|line| !line.is_empty())
                {
                    last_error = Some(line);
                }
            }
            CommandEvent::Terminated(payload) => {
                exit_code = payload.code;
            }
            CommandEvent::Error(error) => {
                last_error = Some(error);
            }
            _ => {}
        }
    }

    *child_slot.lock().unwrap() = None;

    let mut final_task = snapshot(&inner, &id).unwrap_or(task);
    let was_cancelled = cancelled.load(Ordering::SeqCst);

    if was_cancelled {
        final_task.status = TaskStatus::Cancelled;
        final_task.speed = None;
        final_task.eta = None;
        cleanup(&temp_dir).await;
        inner.active.lock().unwrap().remove(&id);
        finish(&app, &inner, final_task);
        return Ok(());
    }

    if exit_code != Some(0) {
        final_task.status = TaskStatus::Failed;
        final_task.error = Some(
            last_error
                .unwrap_or_else(|| format!("yt-dlp exited with code {:?}", exit_code)),
        );
        final_task.speed = None;
        final_task.eta = None;
        cleanup(&temp_dir).await;
        inner.active.lock().unwrap().remove(&id);
        finish(&app, &inner, final_task);
        return Ok(());
    }

    let source = match source_path
        .as_deref()
        .and_then(|raw| safe_output_path(&temp_dir, raw))
    {
        Some(path) => path,
        None => {
            final_task.status = TaskStatus::Failed;
            final_task.error = Some(match source_path {
                Some(raw) => {
                    format!("yt-dlp reported an output outside the download workspace: {raw}")
                }
                None => "yt-dlp finished but reported no output file.".to_string(),
            });
            cleanup(&temp_dir).await;
            inner.active.lock().unwrap().remove(&id);
            finish(&app, &inner, final_task);
            return Ok(());
        }
    };

    if cancelled.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(&source);
        cleanup(&temp_dir).await;
        final_task.status = TaskStatus::Cancelled;
        inner.active.lock().unwrap().remove(&id);
        finish(&app, &inner, final_task);
        return Ok(());
    }

    if kind == DownloadKind::Video {
        if let Some(lang) = subtitle_lang.as_deref() {
            fetch_subtitles(&app, &engines.dir, &settings, &temp_dir, &url, lang, &proxy).await;
            if cancelled.load(Ordering::SeqCst) {
                let _ = std::fs::remove_file(&source);
                cleanup(&temp_dir).await;
                final_task.status = TaskStatus::Cancelled;
                inner.active.lock().unwrap().remove(&id);
                finish(&app, &inner, final_task);
                return Ok(());
            }
        }
    }

    if kind == DownloadKind::Video {
        final_task.status = TaskStatus::Extracting;
        final_task.percent = 100.0;
        final_task.speed = None;
        final_task.eta = None;
        upsert(&inner, &final_task);
        send(&on_event, &final_task);

        let extension = source
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("mp4");
        let source_stem = source
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("video")
            .to_string();

        match place_output(&source, &download_dir, &source, extension) {
            Ok(output) => {
                let _ = place_subtitles(&temp_dir, &download_dir, &source_stem, &output);
                final_task.status = TaskStatus::Completed;
                final_task.percent = 100.0;
                final_task.path = Some(output.display().to_string());
                final_task.total_bytes = std::fs::metadata(&output)
                    .ok()
                    .map(|metadata| metadata.len())
                    .or(final_task.total_bytes);
                final_task.error = None;
                if let Some(slot) = free_slot.take() {
                    slot.commit();
                }
            }
            Err(error) => {
                let _ = std::fs::remove_file(&source);
                final_task.status = TaskStatus::Failed;
                final_task.error = Some(format!("Could not save the video: {error}"));
            }
        }

        cleanup(&temp_dir).await;
        inner.active.lock().unwrap().remove(&id);
        send(&on_event, &final_task);
        finish(&app, &inner, final_task);
        return Ok(());
    }

    final_task.status = TaskStatus::Extracting;
    final_task.percent = 100.0;
    final_task.speed = None;
    final_task.eta = None;
    upsert(&inner, &final_task);
    send(&on_event, &final_task);

    let temp_output = temp_dir.join("converted.mp3");

    let conversion = convert_to_mp3(
        &app,
        &engines.ffmpeg,
        &source,
        &temp_output,
        &final_task.title,
        settings.embed_metadata,
        &child_slot,
        &cancelled,
    )
    .await;

    match conversion {
        Ok(Conversion::Completed) => match place_output(&temp_output, &download_dir, &source, "mp3") {
            Ok(output) => {
                let _ = std::fs::remove_file(&source);
                final_task.status = TaskStatus::Completed;
                final_task.percent = 100.0;
                final_task.path = Some(output.display().to_string());
                final_task.total_bytes = std::fs::metadata(&output)
                    .ok()
                    .map(|metadata| metadata.len())
                    .or(final_task.total_bytes);
                final_task.error = None;
                if let Some(slot) = free_slot.take() {
                    slot.commit();
                }
            }
            Err(error) => {
                let _ = std::fs::remove_file(&source);
                let _ = std::fs::remove_file(&temp_output);
                final_task.status = TaskStatus::Failed;
                final_task.error = Some(format!("Could not save the MP3: {error}"));
            }
        },
        Ok(Conversion::Cancelled) => {
            let _ = std::fs::remove_file(&source);
            let _ = std::fs::remove_file(&temp_output);
            final_task.status = TaskStatus::Cancelled;
        }
        Err(error) => {
            let _ = std::fs::remove_file(&source);
            let _ = std::fs::remove_file(&temp_output);
            final_task.status = TaskStatus::Failed;
            final_task.error = Some(error.to_string());
        }
    }

    cleanup(&temp_dir).await;
    inner.active.lock().unwrap().remove(&id);
    send(&on_event, &final_task);
    finish(&app, &inner, final_task);
    Ok(())
}

/// If a site changes or expires the selected format, fall back to yt-dlp's
/// best audio selector instead of failing the whole download.
fn with_fallback(format: String) -> String {
    if format.contains('/') {
        format
    } else {
        format!("{format}/bestaudio/best")
    }
}

fn video_format(quality: Option<u32>) -> String {
    quality
        .map(|height| {
            format!(
                "bestvideo[height<={height}][protocol^=https]+bestaudio[protocol^=https]/bestvideo[height<={height}]+bestaudio/best[height<={height}]"
            )
        })
        .unwrap_or_else(|| {
            "bestvideo[protocol^=https]+bestaudio[protocol^=https]/bestvideo+bestaudio/best"
                .to_string()
        })
}

fn valid_subtitle_lang(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 32
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.'))
}

fn build_download_args(
    format: String,
    work_dir: &Path,
    ffmpeg_dir: &Path,
    settings: &Settings,
    url: &str,
    sort: Option<&str>,
    proxy: Option<&str>,
) -> Vec<String> {
    let mut args = vec![
        "--ignore-config".to_string(),
        "--no-playlist".to_string(),
        "--no-warnings".to_string(),
        "--no-quiet".to_string(),
        "--no-overwrites".to_string(),
        "--no-cache-dir".to_string(),
        "--max-filesize".to_string(),
        format!("{}M", settings.max_file_size_mb),
        // Chunked range requests bypass per-connection throttling (YouTube is
        // the common case); parallel fragments speed up HLS/DASH audio.
        "--http-chunk-size".to_string(),
        "10M".to_string(),
        "--concurrent-fragments".to_string(),
        "4".to_string(),
        "--retries".to_string(),
        "10".to_string(),
        "--fragment-retries".to_string(),
        "10".to_string(),
        "--progress".to_string(),
        "--newline".to_string(),
        "--progress-delta".to_string(),
        "0.5".to_string(),
        "--progress-template".to_string(),
        "download:AH|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes_estimate)s".to_string(),
        "--print".to_string(),
        "after_move:AHFILE|%(filepath)s".to_string(),
        "-f".to_string(),
        format,
        "--ffmpeg-location".to_string(),
        ffmpeg_dir.display().to_string(),
        // Download into the task workspace, never directly into the user's
        // library. The final media file is placed with a no-clobber move.
        "--paths".to_string(),
        format!("home:{}", work_dir.display()),
        "--paths".to_string(),
        format!("temp:{}", work_dir.display()),
        "-o".to_string(),
        settings.filename_template.clone(),
        "--no-mtime".to_string(),
    ];

    if let Some(proxy) = proxy {
        args.extend(["--proxy".to_string(), proxy.to_string()]);
    }

    if let Some(sort) = sort {
        args.extend(["-S".to_string(), sort.to_string()]);
    }

    args.push("--".to_string());
    args.push(url.to_string());
    args
}

fn build_subtitle_args(
    work_dir: &Path,
    ffmpeg_dir: &Path,
    settings: &Settings,
    url: &str,
    lang: &str,
    proxy: Option<&str>,
) -> Vec<String> {
    let mut args = vec![
        "--ignore-config".to_string(),
        "--no-playlist".to_string(),
        "--no-warnings".to_string(),
        "--no-quiet".to_string(),
        "--no-overwrites".to_string(),
        "--no-cache-dir".to_string(),
        "--skip-download".to_string(),
        "--write-subs".to_string(),
        "--write-auto-subs".to_string(),
        "--sub-langs".to_string(),
        lang.to_string(),
        "--convert-subs".to_string(),
        "srt".to_string(),
        "--sleep-subtitles".to_string(),
        "1".to_string(),
        "--retries".to_string(),
        "3".to_string(),
        "--ffmpeg-location".to_string(),
        ffmpeg_dir.display().to_string(),
        "--paths".to_string(),
        format!("home:{}", work_dir.display()),
        "--paths".to_string(),
        format!("temp:{}", work_dir.display()),
        "-o".to_string(),
        settings.filename_template.clone(),
        "--no-mtime".to_string(),
        "--".to_string(),
        url.to_string(),
    ];
    if let Some(proxy) = proxy {
        let insert_at = args.len().saturating_sub(2);
        args.splice(
            insert_at..insert_at,
            ["--proxy".to_string(), proxy.to_string()],
        );
    }
    args
}

/// Subtitles are fetched in a second yt-dlp pass. A 429 or any subtitle
/// failure is logged and ignored so the already-downloaded video still
/// completes.
async fn fetch_subtitles(
    app: &AppHandle,
    ffmpeg_dir: &Path,
    settings: &Settings,
    work_dir: &Path,
    url: &str,
    lang: &str,
    proxy: &str,
) {
    let args = build_subtitle_args(work_dir, ffmpeg_dir, settings, url, lang, Some(proxy));
    match engines::ytdlp_output(app, &args, Duration::from_secs(30), Some(work_dir)).await {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            warn!(
                detail = %engines::last_error_line(&output.stderr).unwrap_or_default(),
                "subtitle download failed; keeping video"
            );
        }
        Err(error) => {
            warn!(%error, "subtitle download failed; keeping video");
        }
    }
}

fn build_ffmpeg_args(
    source: &Path,
    output: &Path,
    title: &str,
    embed_metadata: bool,
) -> Vec<String> {    let mut args = [
        "-n",
        "-hide_banner",
        "-loglevel",
        "error",
        "-i",
    ]
    .iter()
    .map(|value| value.to_string())
    .collect::<Vec<_>>();

    args.push(source.display().to_string());
    args.extend(
        [
            "-vn",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "320k",
            "-ac",
            "2",
            "-ar",
            "44100",
        ]
        .iter()
        .map(|value| value.to_string()),
    );

    if embed_metadata {
        let title = sanitize_metadata(title);
        if !title.is_empty() {
            args.push("-metadata".to_string());
            args.push(format!("title={title}"));
        }
    }

    args.push(output.display().to_string());
    args
}

fn sanitize_metadata(value: &str) -> String {
    value
        .chars()
        .filter(|character| !character.is_control())
        .collect::<String>()
        .trim()
        .to_string()
}

/// Move the finished media file into the library without ever replacing an
/// existing file. Hard-linking is atomic and cheap; the copy fallback keeps
/// this working on filesystems without hard-link support.
fn place_output(
    temp_output: &Path,
    download_dir: &Path,
    source: &Path,
    extension: &str,
) -> Result<PathBuf, AppError> {
    let stem = source
        .file_stem()
        .and_then(|value| value.to_str())
        .map(str::trim)
        .map(|value| value.trim_end_matches(['.', ' ']))
        .filter(|value| !value.is_empty() && *value != "." && *value != "..")
        .unwrap_or("audio");
    let extension = extension.trim_start_matches('.').to_ascii_lowercase();
    let extension = if !extension.is_empty() && extension.chars().all(|c| c.is_ascii_alphanumeric()) {
        extension
    } else {
        "mp4".to_string()
    };

    place_named(temp_output, download_dir, &format!("{stem}.{extension}"))
}

/// Publish one file under `desired`, adding a numeric suffix if that name is
/// already taken. Never replaces an existing file.
fn place_named(
    temp_output: &Path,
    download_dir: &Path,
    desired: &str,
) -> Result<PathBuf, AppError> {
    let desired = Path::new(desired);
    let stem = desired
        .file_stem()
        .and_then(|value| value.to_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("download");
    let extension = desired
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| format!(".{value}"))
        .unwrap_or_default();

    for index in 0..100u32 {
        let name = if index == 0 {
            format!("{stem}{extension}")
        } else {
            format!("{stem} ({}){extension}", index + 1)
        };
        let candidate = download_dir.join(name);

        match std::fs::hard_link(temp_output, &candidate) {
            Ok(()) => {
                let _ = std::fs::remove_file(temp_output);
                return Ok(candidate);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                let mut input = std::fs::File::open(temp_output)?;
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&candidate)
                {
                    Ok(mut output) => {
                        if let Err(error) = std::io::copy(&mut input, &mut output) {
                            let _ = std::fs::remove_file(&candidate);
                            return Err(error.into());
                        }
                        let _ = output.sync_all();
                        drop(output);
                        let _ = std::fs::remove_file(temp_output);
                        return Ok(candidate);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => return Err(error.into()),
                }
            }
        }
    }

    Err(AppError::Other(
        "Could not find a free filename for the download.".to_string(),
    ))
}

/// Place any subtitle files yt-dlp wrote beside the video, renaming them to
/// match the final video stem (including any `(2)` collision suffix).
fn place_subtitles(
    work_dir: &Path,
    download_dir: &Path,
    source_stem: &str,
    video: &Path,
) -> Vec<PathBuf> {
    let final_stem = video
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("video");
    let prefix = format!("{source_stem}.");
    let Ok(entries) = std::fs::read_dir(work_dir) else {
        return Vec::new();
    };

    let mut placed = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !matches!(extension.as_str(), "srt" | "vtt" | "ass") {
            continue;
        }

        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        let suffix = name.strip_prefix(&prefix).unwrap_or(name);
        let desired = format!("{final_stem}.{suffix}");

        match place_named(&path, download_dir, &desired) {
            Ok(output) => placed.push(output),
            Err(error) => warn!(%error, "failed to place subtitle file"),
        }
    }

    placed
}

enum Conversion {
    Completed,
    Cancelled,
}

#[allow(clippy::too_many_arguments)]
async fn convert_to_mp3(
    app: &AppHandle,
    ffmpeg: &Path,
    source: &Path,
    temp_output: &Path,
    title: &str,
    embed_metadata: bool,
    child_slot: &Arc<StdMutex<Option<CommandChild>>>,
    cancelled: &Arc<AtomicBool>,
) -> Result<Conversion, AppError> {
    let args = build_ffmpeg_args(source, temp_output, title, embed_metadata);

    info!(source = %source.display(), output = %temp_output.display(), "converting to MP3 320k stereo 44.1kHz");

    let work_dir = temp_output.parent();
    let (mut events, child) = crate::services::sandbox::command(
        app,
        engines::EngineProgram::Path(ffmpeg.to_path_buf()),
        work_dir,
    )?
    .kill_on_drop(true)
    .set_process_group(true)
    .args(args)
    .spawn()
    .map_err(|error| AppError::Engine(format!("ffmpeg could not start: {error}")))?;

    *child_slot.lock().unwrap() = Some(child);

    let mut last_error: Option<String> = None;
    let mut exit_code: Option<i32> = None;
    let deadline = tokio::time::Instant::now() + FFMPEG_TIMEOUT;
    let mut timed_out = false;

    loop {
        match tokio::time::timeout_at(deadline, events.recv()).await {
            Ok(Some(event)) => match event {
                CommandEvent::Stderr(bytes) => {
                    if let Some(line) =
                        engines::last_error_line(&bytes).filter(|line| !line.is_empty())
                    {
                        last_error = Some(line);
                    }
                }
                CommandEvent::Terminated(payload) => {
                    exit_code = payload.code;
                }
                CommandEvent::Error(error) => {
                    last_error = Some(error);
                }
                _ => {}
            },
            Ok(None) => break,
            Err(_) => {
                timed_out = true;
                if let Some(child) = child_slot.lock().unwrap().take() {
                    let _ = child.kill();
                }
                break;
            }
        }
    }

    *child_slot.lock().unwrap() = None;

    if timed_out {
        let _ = std::fs::remove_file(temp_output);
        return Err(AppError::Download("ffmpeg timed out.".to_string()));
    }

    if cancelled.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(temp_output);
        return Ok(Conversion::Cancelled);
    }

    if exit_code != Some(0) {
        let _ = std::fs::remove_file(temp_output);
        return Err(AppError::Download(
            last_error.unwrap_or_else(|| format!("ffmpeg exited with code {:?}", exit_code)),
        ));
    }

    if !temp_output.is_file() || std::fs::metadata(temp_output).map(|m| m.len()).unwrap_or(0) == 0 {
        let _ = std::fs::remove_file(temp_output);
        return Err(AppError::Download(
            "ffmpeg produced no audio file.".to_string(),
        ));
    }

    Ok(Conversion::Completed)
}

struct Progress {
    percent: f64,
    speed: Option<String>,
    eta: Option<String>,
    downloaded: Option<u64>,
    total: Option<u64>,
}

fn parse_progress(rest: &str) -> Option<Progress> {
    let mut fields = rest.split('|');
    let percent_raw = fields.next()?.trim().trim_end_matches('%').trim();
    let percent = percent_raw.parse::<f64>().ok().unwrap_or(0.0);

    Some(Progress {
        percent: percent.clamp(0.0, 100.0),
        speed: clean(fields.next()),
        eta: clean(fields.next()),
        downloaded: clean_number(fields.next()),
        total: clean_number(fields.next()),
    })
}

fn clean(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    if value.is_empty() || value == "N/A" || value.eq_ignore_ascii_case("unknown") {
        None
    } else {
        Some(value.to_string())
    }
}

fn clean_number(value: Option<&str>) -> Option<u64> {
    let value = value?.trim();
    if value.is_empty() || value == "N/A" {
        return None;
    }
    value
        .parse::<f64>()
        .ok()
        .map(|number| number.max(0.0) as u64)
}

fn safe_output_path(directory: &Path, raw: &str) -> Option<PathBuf> {
    let path = PathBuf::from(raw);
    if !path.is_file() {
        return None;
    }
    let canonical_directory = std::fs::canonicalize(directory).ok()?;
    let canonical_path = std::fs::canonicalize(&path).ok()?;
    canonical_path
        .starts_with(&canonical_directory)
        .then_some(canonical_path)
}

async fn cleanup(directory: &Path) {
    let _ = tokio::fs::remove_dir_all(directory).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_lines() {
        let parsed = parse_progress(" 42.5%|1.20MiB/s|00:12|1048576|2621440").unwrap();
        assert!((parsed.percent - 42.5).abs() < f64::EPSILON);
        assert_eq!(parsed.downloaded, Some(1_048_576));
        assert_eq!(parsed.total, Some(2_621_440));
    }

    #[test]
    fn tolerates_missing_progress_fields() {
        let parsed = parse_progress("N/A|N/A|N/A|N/A|N/A").unwrap();
        assert_eq!(parsed.percent, 0.0);
        assert_eq!(parsed.speed, None);
        assert_eq!(parsed.downloaded, None);
    }

    #[test]
    fn downloads_source_without_ytdlp_postprocessing() {
        let settings = Settings {
            download_dir: "/tmp/ah".to_string(),
            concurrency: 2,
            filename_template: "%(title)s.%(ext)s".to_string(),
            ffmpeg_path: None,
            embed_metadata: false,
            max_file_size_mb: crate::models::DEFAULT_MAX_FILE_SIZE_MB,
            max_duration_minutes: crate::models::DEFAULT_MAX_DURATION_MINUTES,
        };
        let args = build_download_args(
            "bestaudio".to_string(),
            Path::new("/tmp/ah/work"),
            Path::new("/usr/bin"),
            &settings,
            "https://example.com/a",
            None,
            None,
        );
        let joined = args.join(" ");
        assert!(!joined.contains("--audio-format"));
        assert!(!joined.contains("--postprocessor-args"));
        assert!(joined.contains("--no-overwrites"));
        assert!(joined.contains("--paths home:/tmp/ah/work"));
        assert!(joined.contains("-f bestaudio"));
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://example.com/a")
        );
    }

    #[test]
    fn enables_chunked_and_parallel_downloads() {
        let settings = Settings {
            download_dir: "/tmp/ah".to_string(),
            concurrency: 2,
            filename_template: "%(title)s.%(ext)s".to_string(),
            ffmpeg_path: None,
            embed_metadata: false,
            max_file_size_mb: crate::models::DEFAULT_MAX_FILE_SIZE_MB,
            max_duration_minutes: crate::models::DEFAULT_MAX_DURATION_MINUTES,
        };
        let args = build_download_args(
            "bestaudio/best".to_string(),
            Path::new("/tmp/ah/work"),
            Path::new("/usr/bin"),
            &settings,
            "https://example.com/a",
            None,
            None,
        );
        let joined = args.join(" ");
        assert!(joined.contains("--http-chunk-size 10M"));
        assert!(joined.contains("--concurrent-fragments 4"));
        assert!(joined.contains("--retries 10"));
        assert!(joined.contains("--paths temp:/tmp/ah/work"));
        assert!(!joined.contains("-S res,br"));
    }

    #[test]
    fn video_download_uses_best_video_and_audio_without_transcoding() {
        let settings = Settings {
            download_dir: "/tmp/ah".to_string(),
            concurrency: 2,
            filename_template: "%(title)s.%(ext)s".to_string(),
            ffmpeg_path: None,
            embed_metadata: false,
            max_file_size_mb: crate::models::DEFAULT_MAX_FILE_SIZE_MB,
            max_duration_minutes: crate::models::DEFAULT_MAX_DURATION_MINUTES,
        };
        let args = build_download_args(
            "bestvideo+bestaudio/best".to_string(),
            Path::new("/tmp/ah/work"),
            Path::new("/usr/bin"),
            &settings,
            "https://example.com/v",
            Some("res,br"),
            None,
        );
        let joined = args.join(" ");
        assert!(joined.contains("-f bestvideo+bestaudio/best"));
        assert!(!joined.contains("--audio-format"));
        assert!(!joined.contains("--postprocessor-args"));
        assert!(!joined.contains("-c:v"));
        assert!(!joined.contains("-c:a"));
        assert!(joined.contains("-S res,br"));
        assert!(!joined.contains("--write-subs"));
        assert!(!joined.contains("--sub-langs"));
    }

    #[test]
    fn video_quality_builds_a_bounded_selector() {
        assert_eq!(
            video_format(Some(1080)),
            "bestvideo[height<=1080][protocol^=https]+bestaudio[protocol^=https]/bestvideo[height<=1080]+bestaudio/best[height<=1080]"
        );
        assert_eq!(
            video_format(None),
            "bestvideo[protocol^=https]+bestaudio[protocol^=https]/bestvideo+bestaudio/best"
        );
        assert!(video_format(Some(2160)).contains("height<=2160"));
        assert!(video_format(Some(2160)).contains("protocol^=https"));
    }

    #[test]
    fn subtitle_language_is_restricted_to_safe_characters() {
        assert!(valid_subtitle_lang("en"));
        assert!(valid_subtitle_lang("en-US"));
        assert!(valid_subtitle_lang("zh-Hans"));
        assert!(!valid_subtitle_lang(""));
        assert!(!valid_subtitle_lang("en.*"));
        assert!(!valid_subtitle_lang("en;rm -rf /"));
    }

    #[test]
    fn asks_ytdlp_for_subtitles_when_a_language_is_present() {
        let settings = Settings {
            download_dir: "/tmp/ah".to_string(),
            concurrency: 2,
            filename_template: "%(title)s.%(ext)s".to_string(),
            ffmpeg_path: None,
            embed_metadata: false,
            max_file_size_mb: crate::models::DEFAULT_MAX_FILE_SIZE_MB,
            max_duration_minutes: crate::models::DEFAULT_MAX_DURATION_MINUTES,
        };
        let args = build_subtitle_args(
            Path::new("/tmp/ah/work"),
            Path::new("/usr/bin"),
            &settings,
            "https://example.com/v",
            "en",
            None,
        );
        let joined = args.join(" ");
        assert!(joined.contains("--skip-download"));
        assert!(joined.contains("--write-subs"));
        assert!(joined.contains("--write-auto-subs"));
        assert!(joined.contains("--sub-langs en"));
        assert!(joined.contains("--convert-subs srt"));
    }

    #[test]
    fn places_subtitles_next_to_the_final_video_name() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("audioharbor-subs-{nonce}"));
        let work = root.join("work");
        let library = root.join("library");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&library).unwrap();

        let video = library.join("Clip [abc] (2).mp4");
        std::fs::write(&video, b"video").unwrap();
        let subtitle = work.join("Clip [abc].en.srt");
        std::fs::write(&subtitle, b"subtitle").unwrap();

        let placed = place_subtitles(&work, &library, "Clip [abc]", &video);

        assert_eq!(placed, vec![library.join("Clip [abc] (2).en.srt")]);
        assert_eq!(
            std::fs::read(&placed[0]).unwrap(),
            b"subtitle"
        );

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn download_kind_uses_camel_case_on_the_wire() {
        assert_eq!(
            serde_json::to_string(&DownloadKind::Video).unwrap(),
            "\"video\""
        );
        let parsed: DownloadKind = serde_json::from_str("\"video\"").unwrap();
        assert_eq!(parsed, DownloadKind::Video);
    }

    #[test]
    fn adds_a_format_fallback() {
        assert_eq!(
            with_fallback("mpeg".to_string()),
            "mpeg/bestaudio/best"
        );
        assert_eq!(
            with_fallback("bestaudio/best".to_string()),
            "bestaudio/best"
        );
        assert_eq!(
            with_fallback("251-drc".to_string()),
            "251-drc/bestaudio/best"
        );
    }

    #[test]
    fn forces_mp3_320_stereo_44k() {
        let args = build_ffmpeg_args(
            Path::new("/tmp/ah/in.webm"),
            Path::new("/tmp/ah/out.mp3"),
            "A track",
            true,
        );
        let joined = args.join(" ");
        assert!(joined.contains("-c:a libmp3lame"));
        assert!(joined.contains("-b:a 320k"));
        assert!(joined.contains("-ac 2"));
        assert!(joined.contains("-ar 44100"));
        assert!(joined.contains("-n"));
        assert!(!joined.contains("-y "));
        assert!(joined.contains("-metadata title=A track"));
        assert_eq!(
            args.last().map(String::as_str),
            Some("/tmp/ah/out.mp3")
        );
    }

    #[test]
    fn places_output_without_overwriting_an_existing_file() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("audioharbor-place-{nonce}"));
        let work = root.join("work");
        let library = root.join("library");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&library).unwrap();

        let source = work.join("Song.webm");
        std::fs::write(&source, b"source").unwrap();
        let temp = work.join("converted.mp3");
        std::fs::write(&temp, b"converted").unwrap();
        let existing = library.join("Song.mp3");
        std::fs::write(&existing, b"original").unwrap();

        let placed = place_output(&temp, &library, &source, "mp3").unwrap();

        assert_eq!(placed, library.join("Song (2).mp3"));
        assert_eq!(std::fs::read(&existing).unwrap(), b"original");
        assert_eq!(std::fs::read(&placed).unwrap(), b"converted");
        assert!(!temp.exists());

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn places_output_under_its_own_name_when_free() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("audioharbor-place-free-{nonce}"));
        let work = root.join("work");
        let library = root.join("library");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&library).unwrap();

        let source = work.join("Track.webm");
        std::fs::write(&source, b"source").unwrap();
        let temp = work.join("converted.mp3");
        std::fs::write(&temp, b"converted").unwrap();

        let placed = place_output(&temp, &library, &source, "mp3").unwrap();

        assert_eq!(placed, library.join("Track.mp3"));
        assert_eq!(std::fs::read(&placed).unwrap(), b"converted");

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn places_video_with_its_container_extension() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("audioharbor-place-video-{nonce}"));
        let work = root.join("work");
        let library = root.join("library");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&library).unwrap();

        let source = work.join("Clip [abc].webm");
        std::fs::write(&source, b"video").unwrap();

        let placed = place_output(&source, &library, &source, "webm").unwrap();

        assert_eq!(placed, library.join("Clip [abc].webm"));
        assert_eq!(std::fs::read(&placed).unwrap(), b"video");

        std::fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn enforces_queue_disk_and_duration_limits() {
        assert!(ensure_queue_capacity(MAX_PENDING_TASKS - 1).is_ok());
        assert!(ensure_queue_capacity(MAX_PENDING_TASKS).is_err());
        assert!(ensure_disk_headroom(Some(MIN_FREE_DISK_BYTES)).is_ok());
        assert!(ensure_disk_headroom(Some(MIN_FREE_DISK_BYTES - 1)).is_err());
        assert!(ensure_duration_limit(Some(3601.0), 60).is_err());
        assert!(ensure_duration_limit(Some(3600.0), 60).is_ok());
        assert!(ensure_duration_limit(Some(60.0), 60).is_ok());
        assert!(ensure_duration_limit(None, 60).is_ok());
    }

    #[test]
    fn download_args_include_cache_filter_and_proxy_guard() {
        let settings = Settings::default_for(Path::new("/tmp/ah"));
        let args = build_download_args(
            "bestaudio/best".to_string(),
            Path::new("/tmp/ah/work"),
            Path::new("/usr/bin"),
            &settings,
            "https://example.com/a",
            None,
            Some("http://127.0.0.1:9999"),
        );
        let joined = args.join(" ");
        assert!(joined.contains("--no-cache-dir"));
        assert!(joined.contains("--max-filesize 16384M"));
        assert!(joined.contains("--proxy http://127.0.0.1:9999"));
    }

    fn test_inner(root: &Path) -> Arc<Inner> {
        Arc::new(Inner {
            settings: StdMutex::new(Settings::default_for(&root.join("library"))),
            history: StdMutex::new(Vec::new()),
            tasks: StdMutex::new(Vec::new()),
            active: StdMutex::new(std::collections::HashMap::new()),
            semaphore: StdMutex::new(Arc::new(tokio::sync::Semaphore::new(2))),
            usage: StdMutex::new(crate::usage::FreeUsage::default()),
            free_in_flight: StdMutex::new(0),
            license: StdMutex::new(crate::license::LicenseState::default()),
            app_data_dir: root.to_path_buf(),
            settings_path: root.join("settings.json"),
            history_path: root.join("history.json"),
            usage_path: root.join("usage.json"),
            usage_backup_path: root.join("usage.backup.json"),
            license_path: root.join("license.json"),
            log_guard: StdMutex::new(None),
        })
    }

    #[test]
    fn free_slots_are_reserved_atomically_and_released_on_cancel() {
        let root = std::env::temp_dir().join(format!(
            "audioharbor-free-slots-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("library")).unwrap();
        let inner = test_inner(&root);

        let mut slots = Vec::new();
        for _ in 0..FREE_DOWNLOAD_LIMIT {
            slots.push(reserve_free_slot(&inner).unwrap());
        }
        assert!(reserve_free_slot(&inner).is_err());

        // Dropping an uncommitted reservation (cancel/error) frees the slot.
        slots.pop();
        let fifth = reserve_free_slot(&inner).unwrap();

        for slot in slots {
            slot.commit();
        }
        fifth.commit();
        assert_eq!(inner.usage.lock().unwrap().status().used, 5);
        assert!(reserve_free_slot(&inner).is_err());

        drop(inner);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn shutdown_all_marks_and_drains_active_tasks() {
        let root = std::env::temp_dir().join(format!(
            "audioharbor-shutdown-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("library")).unwrap();
        let inner = test_inner(&root);
        let cancelled = Arc::new(AtomicBool::new(false));
        inner.active.lock().unwrap().insert(
            "active-task".to_string(),
            ActiveTask {
                child: Arc::new(StdMutex::new(None)),
                cancelled: cancelled.clone(),
            },
        );

        shutdown_all(&inner);

        assert!(cancelled.load(Ordering::SeqCst));
        assert!(inner.active.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }

}
