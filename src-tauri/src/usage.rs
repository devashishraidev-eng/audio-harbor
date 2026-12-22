use serde::{Deserialize, Serialize};

/// Free downloads are a one-time allowance for the lifetime of an install.
/// There is deliberately no date, window, or reset in this model: the only
/// state is a monotonically increasing count capped at the limit.
pub const FREE_DOWNLOAD_LIMIT: u32 = 5;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeUsage {
    #[serde(default)]
    pub successful_downloads: u32,
}

impl FreeUsage {
    /// Clamp a stored value that was edited or written by an older build.
    pub fn normalized(mut self) -> Self {
        self.successful_downloads = self.successful_downloads.min(FREE_DOWNLOAD_LIMIT);
        self
    }

    /// Count one completed download. Returns false once the limit is reached,
    /// so the caller only persists real changes.
    pub fn record_success(&mut self) -> bool {
        if self.successful_downloads >= FREE_DOWNLOAD_LIMIT {
            return false;
        }
        self.successful_downloads += 1;
        true
    }

    pub fn status(&self) -> FreeUsageStatus {
        FreeUsageStatus {
            used: self.successful_downloads,
            limit: FREE_DOWNLOAD_LIMIT,
            remaining: FREE_DOWNLOAD_LIMIT.saturating_sub(self.successful_downloads),
            unlimited: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeUsageStatus {
    pub used: u32,
    pub limit: u32,
    pub remaining: u32,
    pub unlimited: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_install_has_five_left() {
        let status = FreeUsage::default().status();
        assert_eq!(status.used, 0);
        assert_eq!(status.limit, 5);
        assert_eq!(status.remaining, 5);
    }

    #[test]
    fn counts_up_to_five_then_stops() {
        let mut usage = FreeUsage::default();
        for expected in 1..=FREE_DOWNLOAD_LIMIT {
            assert!(usage.record_success());
            assert_eq!(usage.status().used, expected);
        }
        assert!(!usage.record_success());
        assert_eq!(usage.status().used, FREE_DOWNLOAD_LIMIT);
        assert_eq!(usage.status().remaining, 0);
    }

    #[test]
    fn normalizes_an_out_of_range_count() {
        let usage = FreeUsage {
            successful_downloads: 99,
        }
        .normalized();
        assert_eq!(usage.status().used, FREE_DOWNLOAD_LIMIT);
        assert_eq!(usage.status().remaining, 0);
    }

    #[test]
    fn persists_as_a_single_count_without_time_fields() {
        let usage = FreeUsage {
            successful_downloads: 2,
        };
        let json = serde_json::to_string(&usage).unwrap();
        assert_eq!(json, r#"{"successfulDownloads":2}"#);
    }

    #[test]
    fn public_builds_never_report_unlimited() {
        assert!(!FreeUsage::default().status().unlimited);
    }
}
