use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GpuDevice {
    pub id: String,
    pub vendor: String,
    pub model: String,
    #[serde(default)]
    pub memory_mb: u64,
    #[serde(default)]
    pub render_node: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DevShellCapability {
    pub ssh_host: String,
    pub ssh_port: u16,
    pub ssh_user: String,
    pub max_session_seconds: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeRecord {
    pub node_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub price_micros_per_hour: i64,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default)]
    pub devices: Vec<GpuDevice>,
    #[serde(default)]
    pub last_heartbeat_ms: i64,
    #[serde(default)]
    pub lease_expires_ms: i64,
    #[serde(default)]
    pub online: bool,
    #[serde(default)]
    pub draining: bool,
    #[serde(default)]
    pub dev_shell: Option<DevShellCapability>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Artifact {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsageRecord {
    pub job_id: String,
    #[serde(default)]
    pub node_id: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub runtime_ms: i64,
    #[serde(default)]
    pub unit_price_micros_per_hour: i64,
    #[serde(default)]
    pub estimated_cost_micros: i64,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default)]
    pub estimated: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiError {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub retryable: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JobStatus {
    #[default]
    Queued,
    Dispatching,
    Running,
    Succeeded,
    Failed,
    Canceled,
    TimedOut,
    Lost,
    #[serde(other)]
    Unknown,
}

impl JobStatus {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Canceled | Self::TimedOut | Self::Lost
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "QUEUED",
            Self::Dispatching => "DISPATCHING",
            Self::Running => "RUNNING",
            Self::Succeeded => "SUCCEEDED",
            Self::Failed => "FAILED",
            Self::Canceled => "CANCELED",
            Self::TimedOut => "TIMED OUT",
            Self::Lost => "LOST",
            Self::Unknown => "UNKNOWN",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct JobSpec {
    pub image: String,
    pub script: String,
    #[serde(default = "default_gpu_count")]
    pub gpu_count: u32,
    #[serde(default)]
    pub min_gpu_memory_mb: u64,
    #[serde(default)]
    pub gpu_vendor: String,
    #[serde(default)]
    pub gpu_model: String,
    #[serde(default)]
    pub target_node: String,
    pub max_runtime_seconds: u64,
    pub max_price_micros_per_hour: i64,
    #[serde(default = "default_queue_timeout")]
    pub queue_timeout_seconds: u64,
}

impl JobSpec {
    /// Match the Manager's bounds before doing any network operation.
    pub fn validate(&self) -> Result<(), String> {
        if self.image.is_empty() || self.image.len() > 256 {
            return Err("Image must contain 1–256 bytes".into());
        }
        if self.script.is_empty() || self.script.len() > 262_144 {
            return Err("Script must contain 1–262144 bytes".into());
        }
        if !(1..=8).contains(&self.gpu_count) {
            return Err("GPU count must be between 1 and 8".into());
        }
        if !matches!(self.gpu_vendor.as_str(), "" | "AMD" | "NVIDIA") {
            return Err("GPU vendor must be AMD, NVIDIA, or Any".into());
        }
        if self.gpu_model.len() > 128 {
            return Err("GPU model filter exceeds 128 bytes".into());
        }
        if !(1..=86_400).contains(&self.max_runtime_seconds) {
            return Err("Runtime timeout must be between 1 and 86400 seconds".into());
        }
        if !(1..=86_400).contains(&self.queue_timeout_seconds) {
            return Err("Queue timeout must be between 1 and 86400 seconds".into());
        }
        if !(0..=1_000_000_000_000_000).contains(&self.max_price_micros_per_hour) {
            return Err("Maximum price is outside the supported range".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct LeaseChange {
    pub action: String,
    pub changed_at_ms: i64,
    pub previous_deadline_at_ms: i64,
    pub new_deadline_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JobRecord {
    pub job_id: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub node_id: String,
    #[serde(default)]
    pub gpu_ids: Vec<String>,
    #[serde(default)]
    pub status: JobStatus,
    #[serde(default)]
    pub spec: JobSpec,
    #[serde(default)]
    pub error: Option<ApiError>,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
    #[serde(default)]
    pub usage: Option<UsageRecord>,
    #[serde(default)]
    pub idempotency_key: String,
    #[serde(default)]
    pub created_at_ms: i64,
    #[serde(default)]
    pub updated_at_ms: i64,
    #[serde(default)]
    pub started_at_ms: i64,
    #[serde(default)]
    pub finished_at_ms: i64,
    #[serde(default)]
    pub runtime_ms: i64,
    #[serde(default)]
    pub accepted_price_micros_per_hour: i64,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default)]
    pub dev_shell: bool,
    #[serde(default)]
    pub node_revision: u64,
    #[serde(default)]
    pub grants_closed: bool,
    #[serde(default)]
    pub cancel_requested: bool,
    #[serde(default)]
    pub deadline_at_ms: i64,
    #[serde(default)]
    pub lease_limit_at_ms: i64,
    #[serde(default)]
    pub lease_changes: Vec<LeaseChange>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BillingRecord {
    pub job_id: String,
    pub node_id: String,
    pub status: JobStatus,
    pub dev_shell: bool,
    pub record_type: String,
    pub currency: String,
    pub unit_price_micros_per_hour: i64,
    pub billable_runtime_ms: i64,
    pub estimated_cost_micros: i64,
    pub started_at_ms: i64,
    pub billed_through_ms: i64,
    pub finished_at_ms: i64,
    pub deadline_at_ms: i64,
    pub lease_limit_at_ms: i64,
    pub lease_changes: Vec<LeaseChange>,
    pub rounding: String,
    pub milliseconds_per_hour: i64,
    pub formula: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LogChunk {
    #[serde(default)]
    pub cursor: u64,
    pub next_cursor: u64,
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub terminal: bool,
}

fn default_currency() -> String {
    "USD".into()
}
fn default_gpu_count() -> u32 {
    1
}
fn default_queue_timeout() -> u64 {
    300
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_future_status_is_not_mistaken_for_terminal() {
        let record: JobRecord =
            serde_json::from_str(r#"{"job_id":"job_test","status":"PAUSED_BY_FUTURE_VERSION"}"#).unwrap();
        assert_eq!(record.status, JobStatus::Unknown);
        assert!(!record.status.is_terminal());
    }

    #[test]
    fn job_validation_is_offline_and_bounded() {
        let mut spec = JobSpec {
            image: "example/image@sha256:abcd".into(),
            script: "echo ok".into(),
            max_runtime_seconds: 60,
            queue_timeout_seconds: 60,
            ..Default::default()
        };
        spec.gpu_count = 1;
        assert!(spec.validate().is_ok());
        spec.gpu_count = 0;
        assert!(spec.validate().is_err());
        spec.gpu_count = 1;
        spec.max_runtime_seconds = 0;
        assert!(spec.validate().is_err());
    }
}
