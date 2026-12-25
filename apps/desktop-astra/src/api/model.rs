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
    /// The inference engine the managed runtime is using (`llamacpp`, `uzu`, …). `None` on a
    /// backend that predates the pluggable-engine support. Mirrors the `engine` config field the
    /// `hermes_cli/local_runtime/engines` registry resolves.
    #[serde(default)]
    pub engine: Option<String>,
    /// Engines this backend can run, for the pane's engine selector. Empty on an older backend.
    #[serde(default)]
    pub available_engines: Vec<EngineInfo>,
}

/// One selectable inference engine reported by the backend's engine registry.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct EngineInfo {
    /// Canonical engine name (`llamacpp`, `uzu`, …) — the id used for selection.
    pub name: String,
    /// Whether this engine is installed/available to run on this machine.
    #[serde(default)]
    pub available: bool,
}

impl EngineInfo {
    /// A human-facing label for the engine name (title-cased, known names spelled out).
    #[must_use]
    pub fn display_name(&self) -> String {
        match self.name.as_str() {
            "llamacpp" => "llama.cpp".to_owned(),
            "uzu" => "Mirai Uzu".to_owned(),
            other => other.to_owned(),
        }
    }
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

/// One row in the conversation sidebar. Ported from `SessionInfo`; only the fields the list
/// renders are modeled. `title`/`preview` are nullable on the wire, so a missing title falls back
/// to the preview or a generic label (see [`Self::display_title`]).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SessionSummary {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub preview: Option<String>,
    #[serde(default)]
    pub message_count: u32,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub unread: bool,
    /// Last-activity timestamp (unix epoch ms), used for recency ordering.
    #[serde(default)]
    pub last_active: i64,
}

impl SessionSummary {
    /// The label to show for this session: its title, else a trimmed preview, else a fallback.
    #[must_use]
    pub fn display_title(&self) -> String {
        if let Some(t) = self
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return t.to_owned();
        }
        if let Some(p) = self
            .preview
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let truncated: String = p.chars().take(60).collect();
            return truncated;
        }
        "Untitled conversation".to_owned()
    }
}

/// `GET /api/sessions` — a page of conversation summaries.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct SessionsResponse {
    #[serde(default)]
    pub sessions: Vec<SessionSummary>,
}

/// A selectable model in the Models picker: a `provider`/`model` pair with optional metadata.
/// Modeled from the `model`/`provider`/`effective_context_length` fields the backend reports.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ModelOption {
    pub provider: String,
    pub model: String,
    #[serde(default)]
    pub effective_context_length: Option<u32>,
    /// Whether this model is configured/available (vs listed-but-unconfigured).
    #[serde(default)]
    pub configured: bool,
}

impl ModelOption {
    /// `provider/model` — the stable id used for selection and display.
    #[must_use]
    pub fn qualified_id(&self) -> String {
        format!("{}/{}", self.provider, self.model)
    }

    /// A human context-window label ("128K ctx") when known, else empty.
    #[must_use]
    pub fn context_label(&self) -> String {
        match self.effective_context_length {
            Some(n) if n >= 1000 => format!("{}K ctx", n / 1000),
            Some(n) => format!("{n} ctx"),
            None => String::new(),
        }
    }
}

/// `GET /api/model/options` — the model picker catalog.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ModelOptionsResponse {
    #[serde(default)]
    pub models: Vec<ModelOption>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_display_title_prefers_title_then_preview_then_fallback() {
        let titled = SessionSummary {
            id: "1".into(),
            title: Some("Deploy plan".into()),
            preview: Some("let's ship".into()),
            message_count: 3,
            pinned: false,
            unread: false,
            last_active: 0,
        };
        assert_eq!(titled.display_title(), "Deploy plan");

        let preview_only = SessionSummary {
            title: Some("   ".into()),
            ..titled.clone()
        };
        assert_eq!(preview_only.display_title(), "let's ship");

        let empty = SessionSummary {
            title: None,
            preview: None,
            ..titled
        };
        assert_eq!(empty.display_title(), "Untitled conversation");
    }

    #[test]
    fn sessions_response_parses_a_page() {
        let json = r#"{"sessions":[
            {"id":"a","title":"First","message_count":2,"last_active":1700000000000,"pinned":true},
            {"id":"b","preview":"hello there","message_count":1}
        ]}"#;
        let resp: SessionsResponse = serde_json::from_str(json).expect("sessions page parses");
        assert_eq!(resp.sessions.len(), 2);
        assert!(resp.sessions[0].pinned);
        assert_eq!(resp.sessions[1].display_title(), "hello there");
    }

    #[test]
    fn model_option_qualified_id_and_context_label() {
        let m = ModelOption {
            provider: "openai".into(),
            model: "gpt-4o".into(),
            effective_context_length: Some(128_000),
            configured: true,
        };
        assert_eq!(m.qualified_id(), "openai/gpt-4o");
        assert_eq!(m.context_label(), "128K ctx");

        let unknown_ctx = ModelOption {
            effective_context_length: None,
            ..m
        };
        assert_eq!(unknown_ctx.context_label(), "");
    }

    #[test]
    fn model_options_response_parses() {
        let json = r#"{"models":[
            {"provider":"openai","model":"gpt-4o","effective_context_length":128000,"configured":true},
            {"provider":"anthropic","model":"claude"}
        ]}"#;
        let resp: ModelOptionsResponse = serde_json::from_str(json).expect("model options parse");
        assert_eq!(resp.models.len(), 2);
        assert!(resp.models[0].configured);
        assert!(
            !resp.models[1].configured,
            "missing configured defaults to false"
        );
    }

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
            engine: None,
            available_engines: Vec::new(),
        };
        assert_eq!(s.readiness_label(), "Disabled");
        s.enabled = true;
        assert_eq!(s.readiness_label(), "Runtime not installed");
        s.runtime_installed = true;
        assert_eq!(s.readiness_label(), "Stopped");
        s.server_running = true;
        assert_eq!(s.readiness_label(), "Running");
    }

    #[test]
    fn engine_fields_parse_and_default_on_older_backends() {
        // New backend: reports active engine + a catalog.
        let json = r#"{
            "enabled": true, "runtime_installed": true, "server_running": true,
            "engine": "llamacpp",
            "available_engines": [
                {"name": "llamacpp", "available": true},
                {"name": "uzu", "available": false}
            ]
        }"#;
        let s: LocalModelsStatus = serde_json::from_str(json).expect("parses");
        assert_eq!(s.engine.as_deref(), Some("llamacpp"));
        assert_eq!(s.available_engines.len(), 2);
        assert_eq!(s.available_engines[0].display_name(), "llama.cpp");
        assert_eq!(s.available_engines[1].display_name(), "Mirai Uzu");
        assert!(!s.available_engines[1].available);

        // Older backend: no engine fields → defaults, still parses.
        let old = r#"{"enabled": true, "runtime_installed": true, "server_running": true}"#;
        let s: LocalModelsStatus = serde_json::from_str(old).expect("older parses");
        assert_eq!(s.engine, None);
        assert!(s.available_engines.is_empty());
    }
}
