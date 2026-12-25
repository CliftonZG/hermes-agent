//! REST response shapes, as `hermes serve` returns them. Unknown fields are ignored.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer};

/// The backend sends explicit `null` for many optional fields.
fn nullable<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct SessionSummary {
    pub id: String,
    pub title: Option<String>,
    pub preview: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub message_count: u32,
}

impl SessionSummary {
    #[must_use]
    pub fn display_title(&self) -> String {
        [&self.title, &self.preview]
            .into_iter()
            .flatten()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .map_or_else(
                || "Untitled conversation".into(),
                |s| s.chars().take(60).collect(),
            )
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SessionsResponse {
    pub sessions: Vec<SessionSummary>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Provider {
    pub slug: String,
    pub name: String,
    pub models: Vec<String>,
}

/// `GET /api/model/options`: the catalog by provider, and the current main model.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ModelCatalog {
    pub providers: Vec<Provider>,
    #[serde(deserialize_with = "nullable")]
    pub provider: String,
    #[serde(deserialize_with = "nullable")]
    pub model: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct StagedModel {
    pub id: String,
    pub size_label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct EngineInfo {
    pub name: String,
    pub label: String,
}

/// `GET /api/local-models/status`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct LocalModelsStatus {
    pub enabled: bool,
    pub tag: String,
    pub runtime_installed: bool,
    pub runtime_backend: Option<String>,
    pub server_running: bool,
    pub server_base_url: Option<String>,
    pub active_model_id: Option<String>,
    pub loaded_models: HashMap<String, String>,
    pub models: Vec<StagedModel>,
    pub engine: Option<String>,
    pub available_engines: Vec<EngineInfo>,
}

impl LocalModelsStatus {
    #[must_use]
    pub fn readiness_label(&self) -> &'static str {
        if self.server_running {
            "Running"
        } else if !self.runtime_installed {
            "Runtime not installed"
        } else if !self.enabled {
            "Off"
        } else {
            "Stopped"
        }
    }
}

/// A background install or download.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Job {
    pub kind: String,
    pub status: String,
    #[serde(deserialize_with = "nullable")]
    pub phase: String,
    pub percent: Option<f32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct JobsResponse {
    pub jobs: Vec<Job>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // Trimmed from real responses of `hermes serve` 1.1.1.
    #[test]
    fn decodes_a_real_session_row_with_float_timestamps() {
        let page: SessionsResponse = serde_json::from_str(
            r#"{"sessions":[{"id":"local-d1","title":"Say hello","preview":"Say hello","message_count":2,
            "last_active":1798184848.2744195,"started_at":1798184821.35,"pinned":false}],"total":1}"#,
        )
        .unwrap();
        assert_eq!(page.sessions[0].display_title(), "Say hello");
    }

    #[test]
    fn decodes_the_provider_grouped_model_catalog() {
        let catalog: ModelCatalog = serde_json::from_str(
            r#"{"providers":[{"slug":"custom","name":"Custom endpoint","models":["qwen2.5-0.5b"],
            "capabilities":{}}],"model":"qwen2.5-0.5b","provider":"custom"}"#,
        )
        .unwrap();
        assert_eq!(catalog.providers[0].models, ["qwen2.5-0.5b"]);
    }

    #[test]
    fn decodes_local_status_before_any_runtime_is_installed() {
        let status: LocalModelsStatus = serde_json::from_str(
            r#"{"enabled":false,"tag":"b12969","update_available":false,"runtime_installed":false,
            "runtime_backend":null,"server_running":false,"server_base_url":null,"active_model_id":null,
            "loaded_models":{},"models":[]}"#,
        )
        .unwrap();
        assert_eq!(status.readiness_label(), "Runtime not installed");
    }
}
