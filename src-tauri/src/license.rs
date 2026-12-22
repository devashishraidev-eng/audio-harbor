use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use crate::{
    error::AppError,
    repository,
    state::Inner,
};

const GRACE_MS: u64 = 60 * 60 * 1000;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub fn is_unlimited() -> bool {
    false
}

fn api_base() -> &'static str {
    if cfg!(feature = "dodo-test") {
        "https://test.dodopayments.com"
    } else {
        "https://live.dodopayments.com"
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseState {
    #[serde(default)]
    pub license_key: Option<String>,
    #[serde(default)]
    pub instance_id: Option<String>,
    #[serde(default)]
    pub product_id: Option<String>,
    #[serde(default)]
    pub product_name: Option<String>,
    #[serde(default)]
    pub last_validated_at: Option<u64>,
}

impl LicenseState {
    fn activated(&self) -> bool {
        self.license_key.is_some() && self.instance_id.is_some()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseStatus {
    pub unlimited: bool,
    pub activated: bool,
    pub valid: bool,
    pub plan: Option<String>,
    pub product_id: Option<String>,
    pub last_validated_at: Option<u64>,
    pub grace: bool,
    pub message: Option<String>,
}

fn status_from(
    state: &LicenseState,
    valid: bool,
    grace: bool,
    message: Option<String>,
) -> LicenseStatus {
    let unlimited = is_unlimited();
    let activated = state.activated();
    LicenseStatus {
        unlimited,
        activated,
        valid: unlimited || valid,
        plan: state.product_name.clone(),
        product_id: state.product_id.clone(),
        last_validated_at: state.last_validated_at,
        grace,
        message,
    }
}

#[derive(Debug, Default, Deserialize)]
struct ProductInfo {
    #[serde(default)]
    product_id: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ActivateResponse {
    id: String,
    #[serde(default)]
    product: Option<ProductInfo>,
}

#[derive(Debug, Deserialize)]
struct ValidateResponse {
    valid: bool,
}

fn client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent(format!("AudioHarbor/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| AppError::License("Could not create the license client.".to_string()))
}

fn device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|name| name.trim().chars().take(80).collect::<String>())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "AudioHarbor Desktop".to_string())
}

fn error_for_status(status: StatusCode) -> AppError {
    let message = match status.as_u16() {
        403 => "This license key is inactive.",
        404 => "License key not found.",
        422 => "License key activation limit reached (2 devices).",
        _ => "The license server could not process the request.",
    };
    AppError::License(message.to_string())
}

async fn activate_request(license_key: &str) -> Result<ActivateResponse, AppError> {
    let response = client()?
        .post(format!("{}/licenses/activate", api_base()))
        .json(&serde_json::json!({
            "license_key": license_key,
            "name": device_name(),
        }))
        .send()
        .await
        .map_err(|_| AppError::License("Could not reach the license server. Check your connection.".to_string()))?;

    let status = response.status();
    if !status.is_success() {
        return Err(error_for_status(status));
    }
    let body = response
        .text()
        .await
        .map_err(|_| AppError::License("Could not read the license server response.".to_string()))?;
    serde_json::from_str(&body)
        .map_err(|_| AppError::License("The license server returned an unexpected activation response.".to_string()))
}

async fn validate_request(
    license_key: &str,
    instance_id: &str,
) -> Result<bool, AppError> {
    let response = client()?
        .post(format!("{}/licenses/validate", api_base()))
        .json(&serde_json::json!({
            "license_key": license_key,
            "license_key_instance_id": instance_id,
        }))
        .send()
        .await
        .map_err(|_| AppError::License("network".to_string()))?;

    let status = response.status();
    if status == StatusCode::NOT_FOUND || status == StatusCode::FORBIDDEN {
        return Ok(false);
    }
    if !status.is_success() {
        return Err(error_for_status(status));
    }
    let body = response
        .text()
        .await
        .map_err(|_| AppError::License("network".to_string()))?;
    let parsed: ValidateResponse = serde_json::from_str(&body)
        .map_err(|_| AppError::License("The license server returned an unexpected validation response.".to_string()))?;
    Ok(parsed.valid)
}

async fn deactivate_request(license_key: &str, instance_id: &str) -> Result<(), AppError> {
    let response = client()?
        .post(format!("{}/licenses/deactivate", api_base()))
        .json(&serde_json::json!({
            "license_key": license_key,
            "license_key_instance_id": instance_id,
        }))
        .send()
        .await
        .map_err(|_| AppError::License("Could not reach the license server. Check your connection.".to_string()))?;

    let status = response.status();
    if !status.is_success() {
        return Err(error_for_status(status));
    }
    Ok(())
}

pub fn get_status(inner: &Arc<Inner>) -> LicenseStatus {
    let state = inner.license.lock().unwrap().clone();
    let activated = state.activated();
    status_from(&state, activated, false, None)
}

pub async fn activate(inner: &Arc<Inner>, raw_key: &str) -> Result<LicenseStatus, AppError> {
    let key = raw_key.trim();
    if key.is_empty() || key.len() > 200 {
        return Err(AppError::License("Paste a valid license key.".to_string()));
    }

    let response = activate_request(key).await?;
    let product = response.product.unwrap_or_default();
    let state = LicenseState {
        license_key: Some(key.to_string()),
        instance_id: Some(response.id),
        product_id: product.product_id,
        product_name: product.name,
        last_validated_at: Some(now_ms()),
    };

    {
        let mut stored = inner.license.lock().unwrap();
        *stored = state.clone();
        repository::save_license(&inner.license_path, &stored)?;
    }

    Ok(status_from(&state, true, false, None))
}

pub async fn validate(inner: &Arc<Inner>) -> LicenseStatus {
    let snapshot = inner.license.lock().unwrap().clone();
    if !snapshot.activated() {
        return status_from(&snapshot, false, false, None);
    }
    let key = snapshot.license_key.clone().unwrap_or_default();
    let instance = snapshot.instance_id.clone().unwrap_or_default();

    match validate_request(&key, &instance).await {
        Ok(true) => {
            let mut stored = inner.license.lock().unwrap();
            if stored.instance_id.as_deref() == Some(instance.as_str()) {
                stored.last_validated_at = Some(now_ms());
                if let Err(error) = repository::save_license(&inner.license_path, &stored) {
                    tracing::warn!(%error, "failed to persist license validation time");
                }
                status_from(&stored, true, false, None)
            } else {
                status_from(&snapshot, true, false, None)
            }
        }
        Ok(false) => status_from(
            &snapshot,
            false,
            false,
            Some("License expired, revoked, or deactivated.".to_string()),
        ),
        Err(error) => {
            let now = now_ms();
            if let Some(last) = snapshot.last_validated_at {
                if now.saturating_sub(last) <= GRACE_MS {
                    return status_from(
                        &snapshot,
                        true,
                        true,
                        Some("Offline: using the last verification (valid for up to 1 hour).".to_string()),
                    );
                }
            }
            let message = match error {
                AppError::License(message) if message == "network" => {
                    "Could not verify the license. Connect to the internet and try again.".to_string()
                }
                AppError::License(message) => message,
                other => other.to_string(),
            };
            status_from(&snapshot, false, false, Some(message))
        }
    }
}

pub async fn deactivate(inner: &Arc<Inner>) -> Result<LicenseStatus, AppError> {
    let snapshot = inner.license.lock().unwrap().clone();
    if !snapshot.activated() {
        return Ok(status_from(&snapshot, false, false, None));
    }

    let key = snapshot.license_key.clone().unwrap_or_default();
    let instance = snapshot.instance_id.clone().unwrap_or_default();
    deactivate_request(&key, &instance).await?;

    let empty = LicenseState::default();
    {
        let mut stored = inner.license.lock().unwrap();
        *stored = empty.clone();
        repository::clear_license(&inner.license_path)?;
    }
    Ok(status_from(&empty, false, false, Some("This device was deactivated.".to_string())))
}

/// Returns:
/// - Ok(true) when unlimited or a stored license verifies
/// - Ok(false) when no license is stored (free allowance applies)
/// - Err when a stored license is invalid or cannot be verified outside grace
pub async fn check_download_access(inner: &Arc<Inner>) -> Result<bool, AppError> {
    if is_unlimited() {
        return Ok(true);
    }
    let has_license = inner.license.lock().unwrap().activated();
    if !has_license {
        return Ok(false);
    }
    let status = validate(inner).await;
    if status.valid {
        Ok(true)
    } else {
        Err(AppError::License(
            status
                .message
                .unwrap_or_else(|| "License is not valid. Open License to reactivate.".to_string()),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_license_state_needs_both_key_and_instance() {
        let empty = LicenseState::default();
        assert!(!empty.activated());
        let partial = LicenseState {
            license_key: Some("key".to_string()),
            ..Default::default()
        };
        assert!(!partial.activated());
        let complete = LicenseState {
            license_key: Some("key".to_string()),
            instance_id: Some("lki_x".to_string()),
            ..Default::default()
        };
        assert!(complete.activated());
    }

    #[test]
    fn api_base_uses_the_live_host_for_public_builds() {
        if cfg!(feature = "dodo-test") {
            assert_eq!(api_base(), "https://test.dodopayments.com");
        } else {
            assert_eq!(api_base(), "https://live.dodopayments.com");
        }
    }

    #[tokio::test]
    async fn dodo_license_roundtrip_when_a_test_key_is_provided() {
        let Ok(key) = std::env::var("AUDIOHARBOR_TEST_LICENSE_KEY") else {
            return;
        };
        if !cfg!(feature = "dodo-test") {
            return;
        }
        let activated = activate_request(&key).await.expect("activate");
        assert!(activated.id.starts_with("lki_"));
        assert!(validate_request(&key, &activated.id).await.expect("validate"));
        deactivate_request(&key, &activated.id)
            .await
            .expect("deactivate");
        assert!(!validate_request(&key, &activated.id).await.expect("validate after"));
    }
}
