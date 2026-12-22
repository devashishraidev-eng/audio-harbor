use std::path::Path;

use crate::error::AppError;

pub fn reveal(path: &Path) -> Result<(), AppError> {
    open::that(path)
        .map_err(|error| AppError::Other(format!("Could not open that location: {error}")))
}

pub fn open_url(url: &str) -> Result<(), AppError> {
    open::that(url).map_err(|error| AppError::Other(format!("Could not open the link: {error}")))
}
