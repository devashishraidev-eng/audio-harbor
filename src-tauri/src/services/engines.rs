use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::Duration,
};

use sha2::{Digest, Sha256};

use tauri::{AppHandle, Manager};
use tauri_plugin_shell::process::Output;

use crate::{
    error::AppError,
    models::{EngineStatus, Settings},
    secure_fs,
};

#[derive(Clone, Debug)]
pub struct EnginePaths {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub dir: PathBuf,
    pub custom_ffmpeg: bool,
}

const YTDLP_RELEASE_BASE: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
const YTDLP_MAX_BYTES: u64 = 128 * 1024 * 1024;

fn ytdlp_asset_name() -> Result<&'static str, AppError> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        return Ok("yt-dlp.exe");
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        return Ok("yt-dlp_macos");
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        return Ok("yt-dlp_linux");
    }
    #[allow(unreachable_code)]
    Err(AppError::Engine(
        "Unsupported platform for yt-dlp updates.".to_string(),
    ))
}

fn updated_ytdlp_path(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?.join("engines");
    let file = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
    let path = dir.join(file);
    if !path.is_file() {
        return None;
    }
    let expected = std::fs::read_to_string(dir.join("yt-dlp.sha256"))
        .ok()?
        .trim()
        .to_string();
    if expected.len() != 64 {
        return None;
    }
    match sha256_file(&path) {
        Ok(actual) if actual == expected => Some(path),
        _ => {
            tracing::warn!("ignoring updated yt-dlp that failed its integrity check");
            None
        }
    }
}

#[derive(Clone, Debug)]
pub enum EngineProgram {
    Sidecar(&'static str),
    Path(PathBuf),
}

/// Prefer an explicitly updated, checked yt-dlp in app data; otherwise use
/// the bundled sidecar.
pub fn ytdlp_program(app: &AppHandle) -> EngineProgram {
    if let Some(path) = updated_ytdlp_path(app) {
        EngineProgram::Path(path)
    } else {
        EngineProgram::Sidecar("yt-dlp")
    }
}

pub async fn ytdlp_output(
    app: &AppHandle,
    args: &[String],
    timeout: Duration,
    writable: Option<&Path>,
) -> Result<Output, AppError> {
    let command = crate::services::sandbox::command(app, ytdlp_program(app), writable)?
        .kill_on_drop(true)
        .set_process_group(true);

    match tokio::time::timeout(timeout, command.args(args).output()).await {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(error)) => Err(AppError::Engine(format!("yt-dlp could not start: {error}"))),
        Err(_) => Err(AppError::Engine("yt-dlp timed out.".to_string())),
    }
}

pub async fn ytdlp_version(app: &AppHandle) -> Option<String> {
    let args = vec!["--version".to_string()];
    let output = ytdlp_output(app, &args, Duration::from_secs(10), None)
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    first_line(&output.stdout)
}

pub fn checksum_for_asset(sums: &str, asset: &str) -> Option<String> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name == asset
            && hash.len() == 64
            && hash.chars().all(|character| character.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn sha256_bytes(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

async fn download_latest_ytdlp() -> Result<(String, Vec<u8>), AppError> {
    let asset = ytdlp_asset_name()?;
    let proxy = crate::services::net::proxy_url()?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .redirect(reqwest::redirect::Policy::limited(5))
        .proxy(
            reqwest::Proxy::all(proxy)
                .map_err(|error| AppError::Engine(format!("Network guard unavailable: {error}")))?,
        )
        .build()
        .map_err(|error| AppError::Engine(format!("Could not start update client: {error}")))?;

    let sums_response = client
        .get(format!("{YTDLP_RELEASE_BASE}/SHA2-256SUMS"))
        .send()
        .await
        .map_err(|error| AppError::Engine(format!("Could not fetch yt-dlp checksums: {error}")))?;
    if !sums_response.status().is_success() {
        return Err(AppError::Engine(format!(
            "yt-dlp checksums returned HTTP {}.",
            sums_response.status()
        )));
    }
    let sums = sums_response
        .text()
        .await
        .map_err(|error| AppError::Engine(format!("Could not read yt-dlp checksums: {error}")))?;
    let expected = checksum_for_asset(&sums, asset).ok_or_else(|| {
        AppError::Engine("Latest yt-dlp release has no checksum for this platform.".to_string())
    })?;

    let response = client
        .get(format!("{YTDLP_RELEASE_BASE}/{asset}"))
        .send()
        .await
        .map_err(|error| AppError::Engine(format!("Could not download yt-dlp: {error}")))?;
    if !response.status().is_success() {
        return Err(AppError::Engine(format!(
            "yt-dlp download returned HTTP {}.",
            response.status()
        )));
    }
    if response
        .content_length()
        .is_some_and(|length| length > YTDLP_MAX_BYTES)
    {
        return Err(AppError::Engine(
            "yt-dlp update is unexpectedly large.".to_string(),
        ));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| AppError::Engine(format!("Could not read yt-dlp download: {error}")))?;
    if bytes.len() as u64 > YTDLP_MAX_BYTES {
        return Err(AppError::Engine(
            "yt-dlp update is unexpectedly large.".to_string(),
        ));
    }
    let actual = sha256_bytes(&bytes);
    if actual != expected {
        return Err(AppError::Engine(format!(
            "yt-dlp checksum mismatch (expected {}, got {}). Update rejected.",
            &expected[..12],
            &actual[..12]
        )));
    }
    Ok((actual, bytes.to_vec()))
}

/// Download the latest yt-dlp release asset, verify it against the release's
/// SHA2-256SUMS, and atomically install it under the app data directory. Only
/// this verified copy is preferred at launch; the bundled sidecar remains the
/// fallback. No API key or authentication is sent.
pub async fn update_ytdlp(app: &AppHandle) -> Result<String, AppError> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| AppError::Engine(format!("Could not resolve app data: {error}")))?;
    let dir = app_data.join("engines");
    secure_fs::create_private_dir(&dir)?;

    let (actual, bytes) = download_latest_ytdlp().await?;
    let file_name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
    let target = dir.join(file_name);
    let temp = dir.join(format!(".yt-dlp.{}.tmp", std::process::id()));
    secure_fs::write_private(&temp, &bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o755));
    }
    if std::fs::rename(&temp, &target).is_err() {
        let _ = std::fs::remove_file(&target);
        std::fs::rename(&temp, &target)?;
    }
    secure_fs::write_private(&dir.join("yt-dlp.sha256"), actual.as_bytes())?;

    Ok(ytdlp_version(app)
        .await
        .unwrap_or_else(|| "latest".to_string()))
}

pub fn resolve_ffmpeg(settings: &Settings) -> Option<EnginePaths> {
    let custom = settings
        .ffmpeg_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .and_then(|candidate| {
            if candidate.is_dir() {
                let binary = candidate.join(exe_name("ffmpeg"));
                binary.is_file().then_some(binary)
            } else if candidate.is_file() {
                Some(candidate)
            } else {
                None
            }
        });
    let custom_ffmpeg = custom.is_some();
    let ffmpeg = custom.or_else(|| find_bundled("ffmpeg"))?;

    let dir = ffmpeg.parent()?.to_path_buf();
    let ffprobe = find_bundled("ffprobe").or_else(|| {
        let sibling = dir.join(exe_name("ffprobe"));
        sibling.is_file().then_some(sibling)
    })?;

    Some(EnginePaths {
        ffmpeg,
        ffprobe,
        dir,
        custom_ffmpeg,
    })
}

const ENGINE_CHECKSUMS: &str = include_str!("../../../scripts/engine-checksums.json");

fn current_triple() -> Option<&'static str> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        return Some("x86_64-unknown-linux-gnu");
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        return Some("aarch64-apple-darwin");
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        return Some("x86_64-pc-windows-msvc");
    }
    #[allow(unreachable_code)]
    None
}

fn expected_hash(kind: &str) -> Result<String, String> {
    let triple = current_triple()
        .ok_or_else(|| "Unsupported platform for engine checksums.".to_string())?;
    let manifest: serde_json::Value = serde_json::from_str(ENGINE_CHECKSUMS)
        .map_err(|error| format!("Engine checksum manifest is unreadable: {error}"))?;
    manifest
        .get(triple)
        .and_then(|entry| entry.get(kind))
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "No pinned engine checksum for this platform.".to_string())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn verify_bundled_binary(kind: &str, path: &Path) -> Result<(), String> {
    type CheckCache = Mutex<HashMap<(String, PathBuf), Result<(), String>>>;
    static CACHE: OnceLock<CheckCache> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (kind.to_string(), path.to_path_buf());
    if let Some(result) = cache.lock().unwrap().get(&key).cloned() {
        return result;
    }
    let result = (|| {
        let expected = expected_hash(kind)?;
        let actual = sha256_file(path)?;
        if actual != expected {
            return Err(format!(
                "Bundled {kind} failed its integrity check (expected {}, got {}). Reinstall AudioHarbor.",
                &expected[..12],
                &actual[..12]
            ));
        }
        Ok(())
    })();
    cache.lock().unwrap().insert(key, result.clone());
    result
}

/// Verify bundled sidecars before executing them. A custom ffmpeg path is
/// allowed only as an explicit user override and is surfaced with a warning
/// in EngineStatus instead of being silently trusted.
pub fn verify_engine_paths(paths: &EnginePaths) -> Result<(), String> {
    if paths.custom_ffmpeg {
        return Ok(());
    }
    verify_bundled_binary("ffmpeg", &paths.ffmpeg)?;
    verify_bundled_binary("ffprobe", &paths.ffprobe)?;
    Ok(())
}

pub async fn probe_ffmpeg_version(path: &Path) -> Option<String> {
    let mut command = tokio::process::Command::new(path);
    command.arg("-version").kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(5), command.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    first_line(&output.stdout)
}

pub async fn status(app: &AppHandle, settings: &Settings) -> Result<EngineStatus, AppError> {
    let ytdlp_version = ytdlp_version(app).await;

    let mut ffmpeg_version = None;
    let mut ffmpeg_path = None;
    let mut ffprobe_path = None;
    let mut custom_ffmpeg = false;
    let mut problem = None;

    match resolve_ffmpeg(settings) {
        Some(paths) => {
            custom_ffmpeg = paths.custom_ffmpeg;
            ffmpeg_path = Some(paths.ffmpeg.display().to_string());
            ffprobe_path = Some(paths.ffprobe.display().to_string());
            match verify_engine_paths(&paths) {
                Ok(()) => {
                    ffmpeg_version = probe_ffmpeg_version(&paths.ffmpeg).await;
                    if ffmpeg_version.is_none() {
                        problem = Some("ffmpeg was found but would not run.".to_string());
                    }
                }
                Err(message) => {
                    problem = Some(message);
                }
            }
        }
        None => {
            problem = Some("ffmpeg and ffprobe were not found.".to_string());
        }
    }

    if ytdlp_version.is_none() {
        problem = Some("yt-dlp sidecar was not found.".to_string());
    }

    Ok(EngineStatus {
        ready: ytdlp_version.is_some() && ffmpeg_version.is_some(),
        ytdlp_version,
        ffmpeg_version,
        ffmpeg_path,
        ffprobe_path,
        custom_ffmpeg,
        problem,
    })
}

/// Tauri places external binaries next to the app executable.
fn find_bundled(binary: &str) -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    let candidate = executable.parent()?.join(exe_name(binary));
    candidate.is_file().then_some(candidate)
}

fn exe_name(binary: &str) -> String {
    if cfg!(windows) && !binary.ends_with(".exe") {
        format!("{binary}.exe")
    } else {
        binary.to_string()
    }
}

pub fn first_line(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

pub fn last_error_line(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    text.lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_has_hashes_for_every_supported_triple() {
        let manifest: serde_json::Value = serde_json::from_str(ENGINE_CHECKSUMS).unwrap();
        for triple in [
            "x86_64-unknown-linux-gnu",
            "aarch64-apple-darwin",
            "x86_64-pc-windows-msvc",
        ] {
            for kind in ["ffmpeg", "ffprobe"] {
                let hash = manifest[triple][kind].as_str().unwrap();
                assert_eq!(hash.len(), 64);
            }
        }
    }

    #[test]
    fn parses_release_checksum_for_the_target_asset() {
        let sums = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  yt-dlp_linux\nbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *yt-dlp.exe\n";
        assert_eq!(
            checksum_for_asset(sums, "yt-dlp_linux").as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert_eq!(
            checksum_for_asset(sums, "yt-dlp.exe").as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        assert_eq!(checksum_for_asset(sums, "yt-dlp_macos"), None);
        assert_eq!(
            checksum_for_asset("not-a-hash  yt-dlp_linux", "yt-dlp_linux"),
            None
        );
    }

    #[test]
    fn sha256_bytes_matches_known_digest_and_detects_change() {
        let digest = sha256_bytes(b"abc");
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_ne!(digest, sha256_bytes(b"abd"));
    }

    #[test]
    fn detects_a_tampered_engine_file() {
        let dir = std::env::temp_dir().join(format!(
            "audioharbor-engine-hash-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("ffmpeg");
        std::fs::write(&fake, b"not the real binary").unwrap();
        let result = verify_bundled_binary("ffmpeg", &fake);
        assert!(result.is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    #[ignore = "requires internet access"]
    async fn downloads_a_checksum_verified_latest_ytdlp() {
        let (hash, bytes) = download_latest_ytdlp().await.unwrap();
        assert_eq!(hash.len(), 64);
        assert!(
            bytes.len() > 1_000_000,
            "unexpectedly small yt-dlp: {}",
            bytes.len()
        );
        assert_eq!(hash, sha256_bytes(&bytes));
    }
}
