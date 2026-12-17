//! Data the bridge sends. Parsing is lenient (`#[serde(default)]` everywhere, unknown fields
//! ignored) because the bridge adds fields freely and agents differ.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An agent backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    #[default]
    Agy,
    Claude,
    Codex,
    Kimi,
    Local,
}

impl Backend {
    pub const ALL: [Backend; 5] = [
        Backend::Agy,
        Backend::Claude,
        Backend::Codex,
        Backend::Kimi,
        Backend::Local,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Backend::Agy => "agy",
            Backend::Claude => "claude",
            Backend::Codex => "codex",
            Backend::Kimi => "kimi",
            Backend::Local => "local",
        }
    }

    pub fn parse(s: &str) -> Option<Backend> {
        Backend::ALL.into_iter().find(|b| b.as_str() == s)
    }

    /// The backend a session id belongs to (`claude-…`, `codex-…`, `local-…`, else agy).
    pub fn from_session_id(id: &str) -> Backend {
        for b in [Backend::Claude, Backend::Codex, Backend::Local] {
            if id.starts_with(b.as_str()) && id[b.as_str().len()..].starts_with('-') {
                return b;
            }
        }
        Backend::Agy
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ModeInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

/// A model entry (`{modelId|id, name}`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ModelInfo {
    #[serde(alias = "modelId")]
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub efforts: Vec<String>,
    pub restricted: bool,
    /// Whether the model takes images; absent when the host doesn't know.
    pub images: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SessionMeta {
    pub id: String,
    pub backend: Option<Backend>,
    pub title: String,
    pub custom_title: bool,
    pub cwd: String,
    pub mode: Option<String>,
    pub effort: Option<String>,
    pub model: Option<String>,
    pub available_modes: Vec<ModeInfo>,
    pub available_models: Vec<ModelInfo>,
    pub usage: Option<Usage>,
    pub created_at: f64,
    pub updated_at: f64,
    pub event_count: u64,
    /// Finished a turn or needs an answer, and no client has shown it since (`unread`; only hosts with
    /// the `flow` feature set it).
    pub unread: bool,
}

impl SessionMeta {
    /// `backend`, else derived from the id.
    pub fn backend(&self) -> Backend {
        self.backend.unwrap_or_else(|| Backend::from_session_id(&self.id))
    }
}

/// Token usage of the last turn plus session totals.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: Option<u64>,
    pub cost_usd: Option<f64>,
    pub context_window: Option<u64>,
    /// Tokens in the context window after the last turn (the last API call's prompt).
    pub context_tokens: Option<u64>,
    pub duration_ms: Option<f64>,
    pub tokens_per_sec: Option<f64>,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_cache_read_tokens: u64,
    pub turns: u64,
}

/// Rate-limit windows for one backend (`pct*` are 0..1, times are epoch ms).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Limits {
    pub pct5h: Option<f64>,
    pub pct7d: Option<f64>,
    pub tokens5h: Option<u64>,
    pub tokens7d: Option<u64>,
    pub exact: bool,
    pub exact5h: Option<bool>,
    pub exact7d: Option<bool>,
    pub calibrated: bool,
    pub resets5h_at: Option<f64>,
    pub resets7d_at: Option<f64>,
    pub limit_hit: bool,
    pub limit_resets_at: Option<f64>,
    pub limit_message: Option<String>,
    pub no_limits: bool,
}

impl Limits {
    /// Whether the 5-hour window figure is an exact CLI/API reading (falls back to `exact` for older bridges).
    pub fn is_5h_exact(&self) -> bool {
        self.exact5h.unwrap_or(self.exact)
    }

    /// Whether the 7-day window figure is an exact CLI/API reading (falls back to `exact` for older bridges).
    pub fn is_7d_exact(&self) -> bool {
        self.exact7d.unwrap_or(self.exact)
    }

    /// Whether any displayed percentage is an approximate (`~`) estimate.
    pub fn has_approx(&self) -> bool {
        if self.no_limits {
            return false;
        }
        (self.pct5h.is_some() && !self.is_5h_exact()) || (self.pct7d.is_some() && !self.is_7d_exact())
    }

    /// Whether any known reset timestamp has passed so the snapshot is stale and needs a refresh.
    pub fn has_expired_reset(&self, now_ms: f64) -> bool {
        let expired = |t: Option<f64>| t.is_some_and(|at| at > 0.0 && at <= now_ms);
        expired(self.resets5h_at) || expired(self.resets7d_at) || (self.limit_hit && expired(self.limit_resets_at))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PermissionOption {
    pub option_id: String,
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct QuestionOption {
    pub label: String,
    pub description: Option<String>,
}

/// One AskUserQuestion question.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Question {
    pub question: String,
    pub header: Option<String>,
    pub multi_select: bool,
    pub options: Vec<QuestionOption>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PermissionToolCall {
    pub tool_call_id: String,
    pub title: String,
    pub kind: Option<String>,
    pub raw_input: Option<Value>,
}

/// A permission request (tool approval or an AskUserQuestion card).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Permission {
    /// Echo back exactly: a number for agy, a string for Claude.
    pub rpc_id: Value,
    pub session_id: String,
    pub backend: Option<Backend>,
    /// `tool` or `question`.
    pub kind: Option<String>,
    pub tool_call: PermissionToolCall,
    pub options: Vec<PermissionOption>,
    pub questions: Vec<Question>,
    pub created_at: f64,
}

impl Permission {
    pub fn is_question(&self) -> bool {
        self.kind.as_deref() == Some("question")
    }
}

/// A plan / step-checklist entry.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct PlanEntry {
    pub content: String,
    pub status: String,
}

/// Text for display: strings as they are, anything else as pretty JSON (like the web client).
pub fn display_value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn backend_from_id_prefix() {
        assert_eq!(Backend::from_session_id("claude-1234"), Backend::Claude);
        assert_eq!(Backend::from_session_id("codex-x"), Backend::Codex);
        assert_eq!(Backend::from_session_id("local-x"), Backend::Local);
        assert_eq!(Backend::from_session_id("claudette"), Backend::Agy);
        assert_eq!(Backend::from_session_id("5f1e-agy-raw"), Backend::Agy);
    }

    #[test]
    fn session_meta_is_lenient() {
        let s: SessionMeta = serde_json::from_value(json!({
            "id": "claude-1", "title": "Hi", "cwd": "/home", "updatedAt": 5,
            "availableModels": [{"modelId": "claude-sonnet-5-5", "name": "Sonnet"}],
            "claudeSessionId": "leaked", "events": []
        }))
        .unwrap();
        assert_eq!(s.backend(), Backend::Claude);
        assert_eq!(s.available_models[0].id, "claude-sonnet-5-5");
    }

    #[test]
    fn permission_keeps_rpc_id_type() {
        let p: Permission = serde_json::from_value(json!({"rpcId": 7, "sessionId": "s", "options": [{"optionId": "allow_once", "name": "Allow", "kind": "allow_once"}]})).unwrap();
        assert_eq!(p.rpc_id, json!(7));
        let q: Permission = serde_json::from_value(json!({"rpcId": "abc", "kind": "question", "questions": [{"question": "Which?", "multiSelect": true, "options": [{"label": "A"}]}]})).unwrap();
        assert!(q.is_question() && q.questions[0].multi_select);
    }

    #[test]
    fn limits_exactness_and_expiry() {
        let partial: Limits = serde_json::from_value(json!({
            "pct5h": 0.42, "pct7d": null, "exact": true, "exact5h": true, "exact7d": false,
            "resets5hAt": 5000.0
        }))
        .unwrap();
        assert!(partial.is_5h_exact());
        assert!(!partial.is_7d_exact());
        assert!(!partial.has_approx());
        assert!(!partial.has_expired_reset(4000.0));
        assert!(partial.has_expired_reset(5000.0));

        let approx: Limits = serde_json::from_value(json!({
            "pct5h": 0.2, "pct7d": 0.1, "exact": false, "calibrated": true
        }))
        .unwrap();
        assert!(approx.has_approx());
        assert!(approx.calibrated);
    }
}
