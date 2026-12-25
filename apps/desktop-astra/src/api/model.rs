//! Typed request/response models for the Hermes backend REST API.
//!
//! Ported from `apps/desktop/src/types/hermes.ts`. Only the fields the native UI consumes are
//! modeled; unknown fields are ignored on deserialize (serde default) so a newer or older backend
//! does not break parsing. Optional fields mirror the TS `?:` optionals — absent on older backends.

use serde::{Deserialize, Serialize};

/// `GET /api/status` — backend liveness and environment summary.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StatusResponse {
    pub active_sessions: u32,
    pub version: String,
    pub release_date: String,
    pub config_path: String,
    pub config_version: u32,
    pub latest_config_version: u32,
    pub hermes_home: String,
    pub gateway_running: bool,
    #[serde(default)]
    pub gateway_pid: Option<u64>,
    #[serde(default)]
    pub gateway_state: Option<String>,
}

impl StatusResponse {
    /// Whether the running backend is on the newest config schema it knows about.
    /// Consumed by the status/update banner (upcoming increment); tested now.
    #[allow(dead_code)]
    #[must_use]
    pub fn config_up_to_date(&self) -> bool {
        self.config_version >= self.latest_config_version
    }
}

/// Per-model load progress reported by the managed local runtime while a model loads into memory.
/// Consumed by the Local Models loading UI (upcoming increment); modeled now so the status type is
/// complete.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct LocalModelLoadProgress {
    pub stage: String,
    pub value: f32,
    pub percent: f32,
}

/// `GET` local-models status — the managed local inference runtime's live state.
/// Mirrors `LocalModelsStatus` in the TS types; this is the data the Local Models pane renders.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct LocalModelsStatus {
    pub enabled: bool,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub runtime_installed: bool,
    #[serde(default)]
    pub runtime_backend: Option<String>,
    #[serde(default)]
    pub server_running: bool,
    #[serde(default)]
    pub server_base_url: Option<String>,
    #[serde(default)]
    pub active_model_id: Option<String>,
    #[serde(default)]
    pub update_available: bool,
}

impl LocalModelsStatus {
    /// A short, human-facing summary of runtime readiness for the pane header.
    #[must_use]
    pub fn readiness_label(&self) -> &'static str {
        if !self.enabled {
            "Disabled"
        } else if !self.runtime_installed {
            "Runtime not installed"
        } else if self.server_running {
            "Running"
        } else {
            "Stopped"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_parses_and_ignores_unknown_fields() {
        // A real backend sends many more fields; parsing must tolerate them.
        let json = r#"{
            "active_sessions": 2,
            "version": "1.2.3",
            "release_date": "2026-01-01",
            "config_path": "/home/u/.hermes/config.yaml",
            "config_version": 7,
            "latest_config_version": 7,
            "hermes_home": "/home/u/.hermes",
            "gateway_running": true,
            "gateway_pid": 4242,
            "gateway_state": "ready",
            "some_future_field": {"nested": [1,2,3]},
            "fs_rename": true
        }"#;
        let status: StatusResponse = serde_json::from_str(json).expect("status should parse");
        assert_eq!(status.active_sessions, 2);
        assert_eq!(status.version, "1.2.3");
        assert!(status.gateway_running);
        assert_eq!(status.gateway_pid, Some(4242));
        assert!(status.config_up_to_date());
    }

    #[test]
    fn status_from_older_backend_without_optionals_parses() {
        let json = r#"{
            "active_sessions": 0,
            "version": "0.9.0",
            "release_date": "2025-06-01",
            "config_path": "/c.yaml",
            "config_version": 3,
            "latest_config_version": 5,
            "hermes_home": "/h",
            "gateway_running": false
        }"#;
        let status: StatusResponse = serde_json::from_str(json).expect("older status should parse");
        assert_eq!(status.gateway_pid, None);
        assert_eq!(status.gateway_state, None);
        assert!(
            !status.config_up_to_date(),
            "older config version is out of date"
        );
    }

    #[test]
    fn local_models_readiness_label_covers_each_state() {
        let mut s = LocalModelsStatus {
            enabled: false,
            tag: String::new(),
            runtime_installed: false,
            runtime_backend: None,
            server_running: false,
            server_base_url: None,
            active_model_id: None,
            update_available: false,
        };
        assert_eq!(s.readiness_label(), "Disabled");
        s.enabled = true;
        assert_eq!(s.readiness_label(), "Runtime not installed");
        s.runtime_installed = true;
        assert_eq!(s.readiness_label(), "Stopped");
        s.server_running = true;
        assert_eq!(s.readiness_label(), "Running");
    }
}
