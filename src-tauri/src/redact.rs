use url::Url;

/// Remove query strings, fragments, and credentials from a URL before it is
/// written to history or logs. Signed media URLs (e.g. token=, sig=) must not
/// persist after the download finishes.
pub fn redact_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(mut url) = Url::parse(trimmed) {
        if matches!(url.scheme(), "http" | "https") {
            url.set_query(None);
            url.set_fragment(None);
            let _ = url.set_username("");
            let _ = url.set_password(None);
            return url.to_string();
        }
    }
    trimmed.to_string()
}

/// Redact every http(s) URL appearing in free-form text such as an error
/// message from yt-dlp. URLs are terminated at whitespace or common
/// delimiters so punctuation around them is preserved.
pub fn redact_urls_in_text(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((start, marker)) = next_url_start(rest) {
        output.push_str(&rest[..start]);
        let after = &rest[start..];
        let url_end = after[marker..]
            .char_indices()
            .find(|(_, character)| {
                character.is_whitespace()
                    || matches!(
                        character,
                        '"' | '\'' | '<' | '>' | ')' | ']' | '}' | ',' | ';'
                    )
            })
            .map(|(index, _)| marker + index)
            .unwrap_or(after.len());
        output.push_str(&redact_url(&after[..url_end]));
        rest = &after[url_end..];
    }
    output.push_str(rest);
    output
}

fn next_url_start(text: &str) -> Option<(usize, usize)> {
    let http = text.find("http://").map(|index| (index, 7usize));
    let https = text.find("https://").map(|index| (index, 8usize));
    match (http, https) {
        (Some(left), Some(right)) => Some(if left.0 <= right.0 { left } else { right }),
        (Some(left), None) => Some(left),
        (None, Some(right)) => Some(right),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tokens_and_credentials_from_urls() {
        assert_eq!(
            redact_url("https://cdn.example.com/a.mp3?token=secret&sig=abc#frag"),
            "https://cdn.example.com/a.mp3"
        );
        assert_eq!(
            redact_url("https://user:pass@example.com/track?x=1"),
            "https://example.com/track"
        );
        assert_eq!(
            redact_url("https://example.com/plain"),
            "https://example.com/plain"
        );
    }

    #[test]
    fn redacts_urls_inside_error_text() {
        let redacted = redact_urls_in_text(
            "download failed for \"https://cdn.example.com/a.mp3?token=secret\" with 403",
        );
        assert_eq!(
            redacted,
            "download failed for \"https://cdn.example.com/a.mp3\" with 403"
        );
        assert!(!redacted.contains("secret"));
    }
}
