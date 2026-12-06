use serde::{Deserialize, Serialize};

/// Smoke-only IPC payload; no file paths, template code or database credentials.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmokeRequest {
    pub schema_version: u32,
    pub label: String,
}
