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
    /// Unix seconds of the last activity.
    pub last_active: Option<f64>,
    /// Pinned to the top of the list.
    #[serde(deserialize_with = "nullable")]
    pub pinned: bool,
    /// The owning agent/profile handle, present on sidebar rows (added by `_tag_rows`). Absent on
    /// plain `/api/sessions` rows, so keep `#[serde(default)]` — those rows still decode.
    pub profile: Option<String>,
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

/// One stored gateway connection (a "device") from the public registry.
///
/// NOTE: the public/stored shape carries NO live online/connected boolean. The Electron
/// "CONNECTED" badge is runtime state the desktop computes from a live socket, not from this
/// read; the only durable signal here is whether this connection is the registry `primary`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct GatewayConnection {
    pub id: String,
    pub label: String,
    pub url: String,
    /// `cloud` | `remote` | `local`.
    pub kind: String,
    #[serde(rename = "authMode")]
    pub auth_mode: Option<String>,
}

impl GatewayConnection {
    /// A name for the row: the label, falling back to the url, then the id.
    // Consumed by the tree view (FEAT-002); the data layer defines it here.
    #[allow(dead_code)]
    #[must_use]
    pub fn display_label(&self) -> &str {
        [self.label.as_str(), self.url.as_str(), self.id.as_str()]
            .into_iter()
            .map(str::trim)
            .find(|s| !s.is_empty())
            .unwrap_or("")
    }
}

/// `GET /api/gateway-connections`: the public registry of stored connections.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct GatewayConnections {
    pub version: Option<u32>,
    /// The id of the current/default connection, or `null`.
    pub primary: Option<String>,
    pub connections: Vec<GatewayConnection>,
}

impl GatewayConnections {
    /// Whether `id` is the registry's primary (current/default) connection.
    // Consumed by the tree view (FEAT-002); the data layer defines it here.
    #[allow(dead_code)]
    #[must_use]
    pub fn is_primary(&self, id: &str) -> bool {
        self.primary.as_deref() == Some(id)
    }
}

/// One slice of the sidebar payload (`recents`, `cron`, `messaging`). Only `sessions` is modeled.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct SidebarSlice {
    pub sessions: Vec<SessionSummary>,
}

/// `GET /api/profiles/sessions/sidebar`: sessions grouped by agent/profile. Only `recents` is
/// modeled; serde drops the `cron`/`messaging`/`errors`/`storage` slices.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct SidebarSessions {
    pub recents: SidebarSlice,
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
    /// Whether its binary can launch on this machine.
    pub installed: bool,
    /// How to install it when it can't.
    pub install_hint: Option<String>,
    /// Hermes can install it for the person (no terminal).
    pub can_install: bool,
    /// Loads one configured model at startup (uzu) instead of serving downloaded GGUFs.
    pub single_model: bool,
    /// The configured model of a single-model engine.
    pub model: Option<String>,
}

impl EngineInfo {
    #[must_use]
    pub fn display_name(&self) -> &str {
        if self.label.is_empty() {
            &self.name
        } else {
            &self.label
        }
    }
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
    /// The engine the running server actually is; differs from `engine` until a restart.
    pub serving_engine: Option<String>,
    pub serving_model: Option<String>,
}

impl LocalModelsStatus {
    #[must_use]
    pub fn readiness_label(&self) -> &'static str {
        let single_model = self.selected_engine().is_some_and(|e| e.single_model);
        if self.server_running {
            "Running"
        } else if single_model {
            if self.selected_engine().is_some_and(|e| e.installed) {
                "Stopped"
            } else {
                "Engine not installed"
            }
        } else if !self.runtime_installed {
            "Runtime not installed"
        } else if !self.enabled {
            "Off"
        } else {
            "Stopped"
        }
    }
}

impl LocalModelsStatus {
    /// The engine the config selects.
    #[must_use]
    pub fn selected_engine(&self) -> Option<&EngineInfo> {
        let name = self.engine.as_deref()?;
        self.available_engines.iter().find(|e| e.name == name)
    }

    /// The engine the running server is, by its display name.
    #[must_use]
    pub fn serving_engine_label(&self) -> Option<&str> {
        let name = self.serving_engine.as_deref()?;
        Some(
            self.available_engines
                .iter()
                .find(|e| e.name == name)
                .map_or(name, EngineInfo::display_name),
        )
    }

    /// True while the server runs a different engine than the config selects.
    #[must_use]
    pub fn restart_pending(&self) -> bool {
        self.server_running
            && matches!((&self.serving_engine, &self.engine), (Some(s), Some(e)) if s != e)
    }
}

/// A background install or download.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Job {
    pub job_id: String,
    pub kind: String,
    #[serde(deserialize_with = "nullable")]
    pub target: String,
    #[serde(deserialize_with = "nullable")]
    pub detail: String,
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

impl Job {
    /// A sentence for the jobs list: what it is and what it is doing.
    #[must_use]
    pub fn headline(&self) -> String {
        let what = match self.kind.as_str() {
            "engine-switch" => "Switching engine",
            "engine-install" => "Installing",
            "quickstart" => "Setting up",
            "runtime-install" => "Installing the runtime",
            "model-activate" => "Activating",
            "download" | "browsed-download" => "Downloading",
            _ => "Working",
        };
        if self.target.is_empty() {
            what.to_owned()
        } else {
            format!("{what}: {}", self.target)
        }
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.status == "running" || self.status == "paused"
    }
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

    // From `hermes serve` with mirai uzu selected and running (fake mirai in the sandbox).
    #[test]
    fn decodes_engine_rows_and_the_serving_engine() {
        let status: LocalModelsStatus = serde_json::from_str(
            r#"{"enabled":true,"server_running":true,"engine":"uzu","serving_engine":"llamacpp",
            "serving_model":null,"available_engines":[
            {"name":"llamacpp","label":"llama.cpp","installed":false,
             "install_hint":"Install the runtime from this pane.","single_model":false,"model":null},
            {"name":"uzu","label":"mirai uzu","installed":true,"install_hint":null,
             "single_model":true,"model":"trymirai/Qwen3.5-0.8B-M"}]}"#,
        )
        .unwrap();
        let uzu = status.selected_engine().unwrap();
        assert_eq!(uzu.model.as_deref(), Some("trymirai/Qwen3.5-0.8B-M"));
        assert_eq!(status.serving_engine_label(), Some("llama.cpp"));
        assert!(status.restart_pending());
        assert_eq!(status.readiness_label(), "Running");
    }

    #[test]
    fn a_job_reads_as_a_sentence() {
        let job: Job = serde_json::from_str(
            r#"{"job_id":"a1","kind":"engine-switch","target":"mirai uzu","status":"running",
            "phase":"starting-server","detail":"Starting mirai uzu","total_bytes":null}"#,
        )
        .unwrap();
        assert_eq!(job.headline(), "Switching engine: mirai uzu");
        assert!(job.is_active());
    }

    // A sidebar row carries the extra `_tag_rows` fields; the `profile` handle must decode and the
    // unknown `is_active`/`is_default_profile` are ignored.
    #[test]
    fn decodes_a_sidebar_row_with_its_profile_handle() {
        let row: SessionSummary = serde_json::from_str(
            r#"{"id":"local-a1","title":"Plan the week","preview":"Plan the week","message_count":4,
            "last_active":1798184848.27,"started_at":1798184821.35,"pinned":false,
            "profile":"henrybot","is_default_profile":false,"is_active":true}"#,
        )
        .unwrap();
        assert_eq!(row.profile.as_deref(), Some("henrybot"));
        assert_eq!(row.display_title(), "Plan the week");
    }

    // Trimmed public_registry from `GET /api/gateway-connections`.
    #[test]
    fn decodes_the_public_gateway_registry() {
        let reg: GatewayConnections = serde_json::from_str(
            r#"{"version":3,"primary":"conn-cloud","launchMode":"auto","lastUsed":"conn-cloud",
            "secureTokenStorage":true,"connections":[
            {"id":"conn-cloud","label":"Hermes Cloud","url":"https://cloud.hermes.dev","kind":"cloud",
             "authMode":"token","tokenSet":true,"tokenPreview":"sk-…abcd","headerNames":[]},
            {"id":"conn-local","label":"","url":"http://127.0.0.1:8873","kind":"local",
             "authMode":null,"tokenSet":false,"tokenPreview":null,"headerNames":["X-Hermes"]}],
            "quarantined":[{"reason":"bad url","label":"old box"}]}"#,
        )
        .unwrap();
        assert_eq!(reg.version, Some(3));
        assert_eq!(reg.primary.as_deref(), Some("conn-cloud"));
        assert_eq!(reg.connections.len(), 2);
        let cloud = &reg.connections[0];
        assert_eq!(cloud.id, "conn-cloud");
        assert_eq!(cloud.label, "Hermes Cloud");
        assert_eq!(cloud.url, "https://cloud.hermes.dev");
        assert_eq!(cloud.kind, "cloud");
        assert_eq!(cloud.auth_mode.as_deref(), Some("token"));
        assert_eq!(cloud.display_label(), "Hermes Cloud");
        assert!(reg.is_primary("conn-cloud"));
        // An empty label falls back to the url.
        assert_eq!(reg.connections[1].display_label(), "http://127.0.0.1:8873");
        assert!(!reg.is_primary("conn-local"));
    }

    // Trimmed `GET /api/profiles/sessions/sidebar`: two recents under different profiles; the
    // cron/messaging/errors/storage slices are ignored.
    #[test]
    fn decodes_the_sidebar_tree_grouped_by_profile() {
        let sidebar: SidebarSessions = serde_json::from_str(
            r#"{"recents":{"sessions":[
            {"id":"s1","title":"Daily standup","message_count":2,"pinned":false,
             "profile":"Hermes","is_default_profile":true,"is_active":true},
            {"id":"s2","title":"Debug the build","message_count":9,"pinned":true,
             "profile":"claudey","is_default_profile":false,"is_active":false}],
            "profiles_truncated":{"Hermes":false},"profiles_usage":{}},
            "cron":{"sessions":[]},"messaging":{"sessions":[],"total":0},"errors":[],"storage":[]}"#,
        )
        .unwrap();
        assert_eq!(sidebar.recents.sessions.len(), 2);
        assert_eq!(
            sidebar.recents.sessions[0].profile.as_deref(),
            Some("Hermes")
        );
        assert_eq!(
            sidebar.recents.sessions[1].profile.as_deref(),
            Some("claudey")
        );
    }
}
