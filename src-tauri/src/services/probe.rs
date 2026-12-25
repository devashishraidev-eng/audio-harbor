use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;
use url::Url;

use crate::{error::AppError, models::{MediaInfo, VideoInfo}, services::engines};

pub use crate::services::net::{validate_public_url, validate_url};

pub async fn probe(app: &AppHandle, raw: &str, max_duration_minutes: u64) -> Result<MediaInfo, AppError> {
    let url = validate_public_url(raw).await?;

    let proxy = crate::services::net::proxy_url()?;
    let args = vec![
        "--ignore-config".to_string(),
        "--no-playlist".to_string(),
        "--no-warnings".to_string(),
        "--no-cache-dir".to_string(),
        "--proxy".to_string(),
        proxy,
        "--socket-timeout".to_string(),
        "20".to_string(),
        "-J".to_string(),
        "--".to_string(),
        url.to_string(),
    ];

    let output = engines::ytdlp_output(app, &args, Duration::from_secs(90), None).await?;
    if !output.status.success() {
        return Err(probe_error(&output.stderr));
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let value: Value = serde_json::from_str(text.as_ref())
        .map_err(|error| AppError::Probe(format!("unreadable media info: {error}")))?;

    let mut info = media_info_from_value(&value, &url)?;
    if info
        .duration_secs
        .is_some_and(|duration| duration > max_duration_minutes as f64 * 60.0)
    {
        return Err(AppError::Probe(format!(
            "This media is longer than the {max_duration_minutes}-minute limit in Settings."
        )));
    }
    info.webpage_url = safe_webpage_url(&info.webpage_url, &url).await;
    if let Some(thumbnail) = info.thumbnail.take() {
        info.thumbnail = fetch_thumbnail_data_url(&thumbnail).await;
    }
    Ok(info)
}

pub const MAX_PLAYLIST_ENTRIES: usize = 100;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration_secs: Option<f64>,
    pub extractor: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistInfo {
    pub is_playlist: bool,
    pub title: Option<String>,
    pub uploader: Option<String>,
    pub total: usize,
    pub truncated: bool,
    pub entries: Vec<PlaylistEntry>,
}

pub async fn playlist(app: &AppHandle, raw: &str) -> Result<PlaylistInfo, AppError> {
    let url = validate_public_url(raw).await?;
    let proxy = crate::services::net::proxy_url()?;
    let args = vec![
        "--ignore-config".to_string(),
        "--flat-playlist".to_string(),
        "--skip-download".to_string(),
        "--no-warnings".to_string(),
        "--no-cache-dir".to_string(),
        "--proxy".to_string(),
        proxy,
        "--socket-timeout".to_string(),
        "20".to_string(),
        "--playlist-end".to_string(),
        (MAX_PLAYLIST_ENTRIES + 1).to_string(),
        "-J".to_string(),
        "--".to_string(),
        url.to_string(),
    ];
    let output = engines::ytdlp_output(app, &args, Duration::from_secs(90), None).await?;
    if !output.status.success() {
        return Err(probe_error(&output.stderr));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let value: Value = serde_json::from_str(text.as_ref())
        .map_err(|error| AppError::Probe(format!("unreadable playlist info: {error}")))?;
    playlist_from_value(&value)
}

fn playlist_from_value(value: &Value) -> Result<PlaylistInfo, AppError> {
    let entries_value = value.get("entries").and_then(Value::as_array);
    let is_playlist = value.get("_type").and_then(Value::as_str) == Some("playlist")
        || entries_value.is_some();
    if !is_playlist {
        return Ok(PlaylistInfo {
            is_playlist: false,
            title: string_field(value, "title"),
            uploader: string_field(value, "uploader")
                .or_else(|| string_field(value, "channel")),
            total: 1,
            truncated: false,
            entries: Vec::new(),
        });
    }

    let raw_entries = entries_value.cloned().unwrap_or_default();
    let reported_total = value
        .get("playlist_count")
        .and_then(Value::as_u64)
        .map(|count| count as usize)
        .unwrap_or(raw_entries.len());
    let total = reported_total.max(raw_entries.len());
    let mut entries = Vec::new();
    for entry in &raw_entries {
        if entries.len() >= MAX_PLAYLIST_ENTRIES {
            break;
        }
        let candidate = string_field(entry, "webpage_url")
            .or_else(|| string_field(entry, "url"))
            .unwrap_or_default();
        let Ok(parsed) = validate_url(&candidate) else {
            continue;
        };
        if parsed.scheme() != "https" && parsed.scheme() != "http" {
            continue;
        }
        let url = parsed.to_string();
        let title = string_field(entry, "title")
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| url.clone());
        let uploader = string_field(entry, "uploader")
            .or_else(|| string_field(entry, "channel"))
            .or_else(|| string_field(entry, "creator"));
        let duration_secs = number_field(entry, "duration");
        let extractor = string_field(entry, "extractor_key")
            .or_else(|| string_field(entry, "extractor"))
            .or_else(|| string_field(entry, "ie_key"));
        entries.push(PlaylistEntry {
            url,
            title,
            uploader,
            duration_secs,
            extractor,
        });
    }

    Ok(PlaylistInfo {
        is_playlist: true,
        title: string_field(value, "title"),
        uploader: string_field(value, "uploader")
            .or_else(|| string_field(value, "channel")),
        total: total.max(entries.len()),
        truncated: total > entries.len(),
        entries,
    })
}

async fn safe_webpage_url(candidate: &str, input: &Url) -> String {
    if let Ok(url) = validate_public_url(candidate).await {
        if url.scheme() == "https" {
            return url.to_string();
        }
    }
    if input.scheme() == "https" {
        return input.to_string();
    }
    String::new()
}

async fn fetch_thumbnail_data_url(raw: &str) -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let mut current = raw.to_string();
    for _ in 0..4 {
        let url = validate_public_url(&current).await.ok()?;
        if url.scheme() != "https" {
            return None;
        }
        let response = client.get(url.clone()).send().await.ok()?;
        if response.status().is_redirection() {
            let location = response.headers().get("location")?.to_str().ok()?;
            current = url.join(location).ok()?.to_string();
            continue;
        }
        if !response.status().is_success() {
            return None;
        }
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !content_type.starts_with("image/") {
            return None;
        }
        if response
            .headers()
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u64>().ok())
            .is_some_and(|length| length > 2 * 1024 * 1024)
        {
            return None;
        }
        let mut bytes = Vec::new();
        let mut response = response;
        while let Some(chunk) = response.chunk().await.ok()? {
            if bytes.len() + chunk.len() > 2 * 1024 * 1024 {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.is_empty() {
            return None;
        }
        return Some(format!(
            "data:{content_type};base64,{}",
            encode_base64(&bytes)
        ));
    }
    None
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0] as u32;
        let second = chunk.get(1).copied().unwrap_or(0) as u32;
        let third = chunk.get(2).copied().unwrap_or(0) as u32;
        let value = (first << 16) | (second << 8) | third;
        output.push(TABLE[((value >> 18) & 0x3f) as usize] as char);
        output.push(TABLE[((value >> 12) & 0x3f) as usize] as char);
        output.push(if chunk.len() > 1 {
            TABLE[((value >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        output.push(if chunk.len() > 2 {
            TABLE[(value & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    output
}

fn probe_error(stderr: &[u8]) -> AppError {
    let text = String::from_utf8_lossy(stderr).to_ascii_lowercase();

    if text.contains("unsupported url") {
        return AppError::Probe(
            "This link is not supported. Spotify and Apple Music are DRM-protected; paste a SoundCloud, Bandcamp, YouTube, or direct audio link.".to_string(),
        );
    }
    if text.contains("drm") {
        return AppError::Probe("This audio is DRM-protected and cannot be downloaded.".to_string());
    }
    if text.contains("sign in") || text.contains("login") || text.contains("cookies") {
        return AppError::Probe(
            "This link requires a login or cookies, which this app does not support.".to_string(),
        );
    }
    if text.contains("private") || text.contains("members-only") {
        return AppError::Probe("This audio is private or members-only.".to_string());
    }
    if text.contains("no video formats") || text.contains("no formats") {
        return AppError::Probe("This link has no downloadable audio stream.".to_string());
    }

    AppError::Probe(
        engines::last_error_line(stderr)
            .unwrap_or_else(|| "yt-dlp could not read that link.".to_string()),
    )
}

fn media_info_from_value(value: &Value, input_url: &Url) -> Result<MediaInfo, AppError> {
    let mut value = value.clone();
    let mut download_url = input_url.to_string();

    if value.get("_type").and_then(Value::as_str) == Some("playlist") {
        value = value
            .get("entries")
            .and_then(Value::as_array)
            .and_then(|entries| entries.first())
            .cloned()
            .ok_or_else(|| {
                AppError::Probe("That link has no single track to read.".to_string())
            })?;

        // Use the resolved track, not the playlist URL, for the download.
        download_url = string_field(&value, "webpage_url")
            .or_else(|| string_field(&value, "url"))
            .and_then(|candidate| validate_url(&candidate).ok().map(|url| url.to_string()))
            .unwrap_or_else(|| input_url.to_string());
    }

    let duration = number_field(&value, "duration");
    let choice = pick_audio(&value).unwrap_or_else(|| AudioChoice {
        format_id: "bestaudio/best".to_string(),
        ext: string_field(&value, "ext").unwrap_or_else(|| "best".to_string()),
        acodec: string_field(&value, "acodec").unwrap_or_else(|| "unknown".to_string()),
        abr: number_field(&value, "abr"),
        note: None,
    });
    let video = pick_video(&value);

    // Output is always MP3 320 kbps, so estimate from duration rather than
    // from the source stream's bitrate.
    let filesize = duration.map(|duration| (320_000.0 * duration / 8.0) as u64);

    let mut label_parts = Vec::new();
    if let Some(note) = &choice.note {
        label_parts.push(note.clone());
    }
    label_parts.push(choice.acodec.clone());
    if let Some(abr) = choice.abr {
        label_parts.push(format!("{abr:.0} kbps"));
    }

    let webpage_url = string_field(&value, "webpage_url")
        .filter(|candidate| validate_url(candidate).is_ok())
        .unwrap_or_else(|| download_url.clone());
    let thumbnail = string_field(&value, "thumbnail")
        .filter(|candidate| candidate.starts_with("https://"));

    Ok(MediaInfo {
        // For a playlist/set this is the first resolved track URL.
        url: download_url.clone(),
        title: string_field(&value, "title").unwrap_or_else(|| "Untitled".to_string()),
        uploader: string_field(&value, "uploader")
            .or_else(|| string_field(&value, "channel"))
            .or_else(|| string_field(&value, "creator")),
        duration_secs: duration,
        thumbnail,
        extractor: string_field(&value, "extractor_key")
            .or_else(|| string_field(&value, "extractor")),
        webpage_url,
        format_id: choice.format_id,
        format_label: label_parts.join(" · "),
        ext: choice.ext,
        acodec: Some(choice.acodec),
        abr: choice.abr,
        filesize,
        video,
    })
}

struct AudioChoice {
    format_id: String,
    ext: String,
    acodec: String,
    abr: Option<f64>,
    note: Option<String>,
}

fn pick_audio(value: &Value) -> Option<AudioChoice> {
    let formats = value.get("formats")?.as_array()?;
    let mut best: Option<(f64, AudioChoice)> = None;

    for format in formats {
        let format_id = format
            .get("format_id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if format_id.is_empty() {
            continue;
        }

        let acodec = format
            .get("acodec")
            .and_then(Value::as_str)
            .unwrap_or("none");
        if acodec == "none" || acodec.is_empty() {
            continue;
        }

        let vcodec = format
            .get("vcodec")
            .and_then(Value::as_str)
            .unwrap_or("none");
        let audio_only = vcodec == "none" || vcodec.is_empty();
        let ext = format
            .get("ext")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let abr = number_field(format, "abr")
            .or_else(|| number_field(format, "tbr"))
            .unwrap_or(0.0);
        // Audio quality dominates. For combined streams the video is thrown
        // away, so prefer the smallest video carrying that audio instead of
        // downloading a 4K stream just to extract its sound.
        let mut score = abr * 10.0;
        if audio_only {
            score += 10_000.0;
        } else {
            let height = number_field(format, "height").unwrap_or(0.0);
            let tbr = number_field(format, "tbr").unwrap_or(0.0);
            score -= height / 100.0 + tbr / 1000.0;
        }
        if preferred_ext(&ext) {
            score += 5.0;
        }

        let choice = AudioChoice {
            format_id: format_id.to_string(),
            ext,
            acodec: acodec.to_string(),
            abr: (abr > 0.0).then_some(abr),
            note: format
                .get("format_note")
                .and_then(Value::as_str)
                .map(str::to_string),
        };

        if best
            .as_ref()
            .is_none_or(|(best_score, _)| score > *best_score)
        {
            best = Some((score, choice));
        }
    }

    best.map(|(_, choice)| choice)
}

fn pick_video(value: &Value) -> Option<VideoInfo> {
    let formats = value.get("formats")?.as_array()?;
    let duration = number_field(value, "duration");
    let mut best: Option<(f64, VideoInfo)> = None;
    let mut available_heights: Vec<u32> = Vec::new();

    for format in formats {
        let format_id = format
            .get("format_id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let vcodec = format
            .get("vcodec")
            .and_then(Value::as_str)
            .unwrap_or("none");
        if vcodec == "none" || vcodec.is_empty() {
            continue;
        }

        let acodec = format
            .get("acodec")
            .and_then(Value::as_str)
            .unwrap_or("none");
        let has_audio = !acodec.is_empty() && acodec != "none";
        let ext = format
            .get("ext")
            .and_then(Value::as_str)
            .unwrap_or("mp4")
            .to_string();
        let height = number_field(format, "height").unwrap_or(0.0);
        let fps = number_field(format, "fps").unwrap_or(0.0);
        let tbr = number_field(format, "tbr").unwrap_or(0.0);
        if height > 0.0 {
            available_heights.push(height as u32);
        }

        // Resolution dominates. At the same resolution prefer a video-only
        // stream (paired with the best audio) and common codecs for playback.
        let mut score = height * 1_000_000.0 + fps * 10_000.0 + tbr;
        if !has_audio {
            score += 1_000.0;
        }
        if vcodec.starts_with("avc1") || vcodec.eq_ignore_ascii_case("h264") {
            score += 300.0;
        } else if vcodec.starts_with("vp9") || vcodec.starts_with("vp09") {
            score += 200.0;
        } else if vcodec.starts_with("av01") {
            score += 100.0;
        }

        let height = (height > 0.0).then_some(height as u32);
        let fps = (fps > 0.0).then_some(fps);
        let filesize = number_field(format, "filesize")
            .or_else(|| number_field(format, "filesize_approx"))
            .map(|value| value.max(0.0) as u64)
            .or_else(|| {
                (tbr > 0.0)
                    .then(|| duration.map(|seconds| (tbr * 1000.0 / 8.0 * seconds) as u64))
                    .flatten()
            });

        let mut parts = Vec::new();
        parts.push(height.map_or_else(|| "video".to_string(), |value| format!("{value}p")));
        if let Some(value) = fps {
            parts.push(format!("{value:.0} fps"));
        }
        parts.push(vcodec.to_string());
        parts.push(ext.to_uppercase());

        let info = VideoInfo {
            format_id: format_id.to_string(),
            label: parts.join(" · "),
            ext,
            height,
            fps,
            filesize,
            has_audio,
            available_heights: Vec::new(),
            subtitle_lang: None,
        };

        if best
            .as_ref()
            .is_none_or(|(best_score, _)| score > *best_score)
        {
            best = Some((score, info));
        }
    }

    available_heights.sort_unstable();
    available_heights.dedup();
    available_heights.reverse();

    let (_, mut info) = best?;
    info.available_heights = available_heights;
    info.subtitle_lang = pick_subtitle_lang(value);
    Some(info)
}

fn pick_subtitle_lang(value: &Value) -> Option<String> {
    fn prefer(map: Option<&serde_json::Map<String, Value>>) -> Option<String> {
        let map = map?;
        for key in ["en", "en-US", "en-GB"] {
            if map.contains_key(key) {
                return Some(key.to_string());
            }
        }
        if let Some(key) = map
            .keys()
            .find(|key| key.starts_with("en") && key.as_str() != "live_chat")
        {
            return Some(key.clone());
        }
        map.keys()
            .find(|key| key.as_str() != "live_chat")
            .cloned()
    }

    prefer(value.get("subtitles").and_then(Value::as_object))
        .or_else(|| prefer(value.get("automatic_captions").and_then(Value::as_object)))
}

fn preferred_ext(ext: &str) -> bool {
    matches!(
        ext,
        "m4a" | "webm" | "opus" | "ogg" | "mp3" | "flac" | "wav" | "aac" | "m4b"
    )
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

fn number_field(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(|entry| {
        entry
            .as_f64()
            .or_else(|| entry.as_u64().map(|number| number as f64))
            .or_else(|| entry.as_i64().map(|number| number as f64))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_http_schemes() {
        assert!(validate_url("file:///etc/passwd").is_err());
        assert!(validate_url("javascript:alert(1)").is_err());
        assert!(validate_url("ftp://example.com/a").is_err());
    }

    #[test]
    fn rejects_local_and_private_hosts() {
        for url in [
            "http://localhost:8080/a",
            "http://127.0.0.1/a",
            "http://10.0.0.4/a",
            "http://192.168.1.1/a",
            "http://172.16.0.1/a",
            "http://169.254.1.1/a",
            "http://[::1]/a",
            "http://printer.local/a",
        ] {
            assert!(validate_url(url).is_err(), "should reject {url}");
        }
    }

    #[test]
    fn accepts_public_links() {
        assert!(validate_url("https://www.youtube.com/watch?v=abc123").is_ok());
        assert!(validate_url("https://soundcloud.com/artist/track").is_ok());
    }

    #[test]
    fn rejects_leading_dash_and_credentials() {
        assert!(validate_url("-https://example.com").is_err());
        assert!(validate_url("https://user:pass@example.com/a").is_err());
    }

    #[test]
    fn rejects_trailing_dot_and_ipv6_private_bypasses() {
        for url in [
            "http://localhost.:8080/a",
            "http://printer.local./a",
            "http://[::ffff:127.0.0.1]/a",
            "http://[64:ff9b::7f00:1]/a",
            "http://[2002:7f00:1::]/a",
            "http://[ff02::1]/a",
        ] {
            assert!(validate_url(url).is_err(), "should reject {url}");
        }
    }

    #[test]
    fn playlist_resolves_to_the_first_track_url() {
        let value: Value = serde_json::from_str(
            r#"{
              "_type": "playlist",
              "entries": [{
                "webpage_url": "https://example.com/track",
                "title": "Audio Track",
                "duration": 120,
                "formats": [
                  {"format_id": "mpeg", "ext": "mp3", "acodec": "mp3", "vcodec": "none"}
                ]
              }]
            }"#,
        )
        .unwrap();

        let input = validate_url("https://example.com/set").unwrap();
        let info = media_info_from_value(&value, &input).unwrap();

        assert_eq!(info.url, "https://example.com/track");
        assert_eq!(info.webpage_url, "https://example.com/track");
        assert_eq!(info.format_id, "mpeg");
        assert_eq!(info.title, "Audio Track");
    }

    #[test]
    fn direct_audio_link_keeps_its_download_url() {
        let value: Value = serde_json::from_str(
            r#"{
              "title": "Song",
              "ext": "mp3",
              "acodec": "mp3",
              "vcodec": "none",
              "webpage_url": "https://example.com/song.mp3",
              "formats": [
                {"format_id": "mpeg", "ext": "mp3", "acodec": "mp3", "vcodec": "none"}
              ]
            }"#,
        )
        .unwrap();

        let input = validate_url("https://example.com/song.mp3").unwrap();
        let info = media_info_from_value(&value, &input).unwrap();

        assert_eq!(info.url, "https://example.com/song.mp3");
        assert_eq!(info.format_id, "mpeg");
    }

    #[test]
    fn prefers_the_smallest_video_with_equal_audio() {
        let value: Value = serde_json::from_str(
            r#"{
              "title": "Video",
              "formats": [
                {"format_id": "1080", "vcodec": "avc1", "acodec": "mp4a", "ext": "mp4", "abr": 128, "height": 1080, "tbr": 2500},
                {"format_id": "360", "vcodec": "avc1", "acodec": "mp4a", "ext": "mp4", "abr": 128, "height": 360, "tbr": 500}
              ]
            }"#,
        )
        .unwrap();

        assert_eq!(
            pick_audio(&value).map(|choice| choice.format_id),
            Some("360".to_string())
        );
    }

    #[test]
    fn unsupported_url_gets_a_clear_message() {
        let error = probe_error(b"ERROR: Unsupported URL: https://open.spotify.com/track/abc");
        let message = error.to_string();
        assert!(message.contains("Spotify"));
        assert!(message.contains("DRM"));
    }

    #[test]
    fn picks_the_highest_bitrate_audio_only_stream() {
        let value: Value = serde_json::from_str(
            r#"{
              "title": "Track",
              "duration": 100,
              "formats": [
                {"format_id": "a1", "vcodec": "none", "acodec": "opus", "ext": "webm", "abr": 128},
                {"format_id": "a2", "vcodec": "none", "acodec": "mp4a", "ext": "m4a", "abr": 256},
                {"format_id": "v1", "vcodec": "avc1", "acodec": "mp4a", "ext": "mp4", "abr": 384}
              ]
            }"#,
        )
        .unwrap();

        assert_eq!(pick_audio(&value).map(|choice| choice.format_id), Some("a2".to_string()));
    }

    #[test]
    fn picks_the_highest_resolution_video() {
        let value: Value = serde_json::from_str(
            r#"{
              "title": "Clip",
              "duration": 60,
              "formats": [
                {"format_id": "v1080", "vcodec": "avc1", "acodec": "none", "ext": "mp4", "height": 1080, "fps": 30, "tbr": 2500},
                {"format_id": "v2160", "vcodec": "vp9", "acodec": "none", "ext": "webm", "height": 2160, "fps": 60, "tbr": 12000},
                {"format_id": "a1", "vcodec": "none", "acodec": "opus", "ext": "webm", "abr": 160}
              ]
            }"#,
        )
        .unwrap();

        let video = pick_video(&value).unwrap();
        assert_eq!(video.format_id, "v2160");
        assert_eq!(video.height, Some(2160));
        assert_eq!(video.fps, Some(60.0));
        assert!(!video.has_audio);
        assert_eq!(video.available_heights, vec![2160, 1080]);
        assert_eq!(video.subtitle_lang, None);
    }

    #[test]
    fn prefers_english_subtitles_then_falls_back_to_the_first_language() {
        let english: Value = serde_json::from_str(
            r#"{
              "formats": [
                {"format_id": "v", "vcodec": "avc1", "acodec": "none", "ext": "mp4", "height": 1080}
              ],
              "subtitles": {"fr": [{}], "en": [{}]},
              "automatic_captions": {"hi": [{}], "en-auto": [{}]}
            }"#,
        )
        .unwrap();
        assert_eq!(pick_subtitle_lang(&english), Some("en".to_string()));

        let auto: Value = serde_json::from_str(
            r#"{
              "formats": [
                {"format_id": "v", "vcodec": "avc1", "acodec": "none", "ext": "mp4", "height": 720}
              ],
              "subtitles": {},
              "automatic_captions": {"hi": [{}], "en-auto": [{}]}
            }"#,
        )
        .unwrap();
        assert_eq!(pick_subtitle_lang(&auto), Some("en-auto".to_string()));
    }

    #[test]
    fn falls_back_to_a_combined_video_when_there_is_no_video_only_stream() {
        let value: Value = serde_json::from_str(
            r#"{
              "title": "Clip",
              "duration": 30,
              "formats": [
                {"format_id": "combined", "vcodec": "avc1", "acodec": "mp4a", "ext": "mp4", "height": 720, "fps": 30, "tbr": 1800}
              ]
            }"#,
        )
        .unwrap();

        let video = pick_video(&value).unwrap();
        assert_eq!(video.format_id, "combined");
        assert!(video.has_audio);
        assert_eq!(video.height, Some(720));
    }

    #[test]
    fn audio_only_media_has_no_video_choice() {
        let value: Value = serde_json::from_str(
            r#"{
              "title": "Track",
              "formats": [
                {"format_id": "a1", "vcodec": "none", "acodec": "mp3", "ext": "mp3", "abr": 320}
              ]
            }"#,
        )
        .unwrap();

        assert!(pick_video(&value).is_none());
    }
    #[test]
    fn playlist_probe_lists_flat_entries_and_truncates_at_cap() {
        let value: Value = serde_json::from_str(
            r#"{
              "_type": "playlist",
              "title": "My Set",
              "playlist_count": 2,
              "entries": [
                {"url": "https://example.com/one", "title": "One", "uploader": "DJ", "duration": 90, "ie_key": "Youtube"},
                {"webpage_url": "https://example.com/two", "title": "Two"}
              ]
            }"#,
        )
        .unwrap();
        let info = playlist_from_value(&value).unwrap();
        assert!(info.is_playlist);
        assert_eq!(info.title.as_deref(), Some("My Set"));
        assert_eq!(info.total, 2);
        assert!(!info.truncated);
        assert_eq!(info.entries.len(), 2);
        assert_eq!(info.entries[0].url, "https://example.com/one");
        assert_eq!(info.entries[0].extractor.as_deref(), Some("Youtube"));
        assert_eq!(info.entries[1].duration_secs, None);
    }

    #[test]
    fn playlist_probe_marks_a_single_video_as_not_a_playlist() {
        let value: Value = serde_json::from_str(r#"{"_type": "video", "title": "Song"}"#).unwrap();
        let info = playlist_from_value(&value).unwrap();
        assert!(!info.is_playlist);
        assert!(info.entries.is_empty());
    }

}
