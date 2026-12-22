use std::fmt;

#[derive(Debug)]
pub enum AppError {
    InvalidUrl,
    PrivateHost,
    Engine(String),
    Probe(String),
    Download(String),
    License(String),
    Permission(String),
    NotFound,
    Io(std::io::Error),
    Json(serde_json::Error),
    Tauri(tauri::Error),
    Other(String),
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl From<tauri::Error> for AppError {
    fn from(error: tauri::Error) -> Self {
        Self::Tauri(error)
    }
}

impl std::error::Error for AppError {}

impl serde::Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::InvalidUrl => formatter.write_str("That does not look like an http(s) link."),
            AppError::PrivateHost => formatter.write_str("Local and private addresses are blocked."),
            AppError::Engine(message) => write!(formatter, "The engines are not ready: {message}"),
            AppError::Probe(message) => write!(formatter, "Could not read that link: {message}"),
            AppError::Download(message) => write!(formatter, "Download failed: {message}"),
            AppError::License(message) => write!(formatter, "{message}"),
            AppError::Permission(message) => write!(formatter, "Not allowed: {message}"),
            AppError::NotFound => formatter.write_str("Not found."),
            AppError::Io(error) => write!(formatter, "File error: {error}"),
            AppError::Json(error) => write!(formatter, "Data error: {error}"),
            AppError::Tauri(error) => write!(formatter, "Application error: {error}"),
            AppError::Other(message) => formatter.write_str(message),
        }
    }
}
