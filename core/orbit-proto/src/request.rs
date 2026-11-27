//! Client -> server messages (without `reqId`; [`crate::client::BridgeClient`] adds it).

use crate::types::Backend;
use serde_json::{Map, Value, json};

/// Options for a new session (absent = the bridge's default).
#[derive(Debug, Clone, Default)]
pub struct NewSession {
    pub backend: Backend,
    pub cwd: Option<String>,
    pub title: Option<String>,
    pub mode: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
}

fn obj(kind: &str, fields: Value) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), kind.into());
    if let Value::Object(f) = fields {
        for (k, v) in f {
            if !v.is_null() {
                m.insert(k, v);
            }
        }
    }
    Value::Object(m)
}

pub fn new_session(o: &NewSession) -> Value {
    obj(
        "session:new",
        json!({"backend": o.backend.as_str(), "cwd": o.cwd, "title": o.title, "mode": o.mode, "model": o.model, "effort": o.effort}),
    )
}

/// The reply (`session:prompt_result`) only comes when the turn ends: drive the UI from events.
pub fn prompt(session_id: &str, text: &str, backend: Backend) -> Value {
    obj("session:prompt", json!({"sessionId": session_id, "text": text, "backend": backend.as_str()}))
}

pub fn cancel(session_id: &str) -> Value {
    obj("session:cancel", json!({"sessionId": session_id}))
}

pub fn history(session_id: &str) -> Value {
    obj("session:history", json!({"sessionId": session_id}))
}

pub fn rename(session_id: &str, title: &str) -> Value {
    obj("session:rename", json!({"sessionId": session_id, "title": title.chars().take(80).collect::<String>()}))
}

pub fn delete(session_ids: &[String]) -> Value {
    obj("session:delete", json!({"sessionIds": session_ids}))
}

pub fn set_mode(session_id: &str, mode_id: &str, backend: Backend) -> Value {
    obj("session:set_mode", json!({"sessionId": session_id, "modeId": mode_id, "backend": backend.as_str()}))
}

pub fn set_model(session_id: &str, model_id: &str, backend: Backend) -> Value {
    obj("session:set_model", json!({"sessionId": session_id, "modelId": model_id, "backend": backend.as_str()}))
}

pub fn set_effort(session_id: &str, effort: &str) -> Value {
    obj("session:set_effort", json!({"sessionId": session_id, "effort": effort}))
}

pub fn set_cwd(session_id: Option<&str>, cwd: &str, create_new: bool, backend: Backend) -> Value {
    obj("session:set_cwd", json!({"sessionId": session_id, "cwd": cwd, "createNew": create_new, "backend": backend.as_str()}))
}

pub fn list_dirs(path: Option<&str>, base_cwd: Option<&str>, include_files: bool) -> Value {
    obj("fs:list_dirs", json!({"path": path, "baseCwd": base_cwd, "includeFiles": include_files}))
}

pub fn fs_create(dir: &str, name: &str, kind: &str, base_cwd: Option<&str>) -> Value {
    obj("fs:create", json!({"dir": dir, "name": name, "kind": kind, "baseCwd": base_cwd}))
}

pub fn file_open(path: &str, cwd: Option<&str>) -> Value {
    obj("file:open", json!({"path": path, "cwd": cwd}))
}

pub fn file_read(path: &str, cwd: Option<&str>) -> Value {
    obj("file:read", json!({"path": path, "cwd": cwd}))
}

pub fn file_write(path: &str, cwd: Option<&str>, content: &str) -> Value {
    obj("file:write", json!({"path": path, "cwd": cwd, "content": content}))
}

/// Answer a permission request. `rpc_id` exactly as received.
pub fn permission(rpc_id: &Value, option_id: &str) -> Value {
    obj("permission:respond", json!({"rpcId": rpc_id, "optionId": option_id}))
}

pub fn permission_cancelled(rpc_id: &Value, option_id: &str) -> Value {
    obj("permission:respond", json!({"rpcId": rpc_id, "optionId": option_id, "cancelled": true}))
}

/// Answer an AskUserQuestion card: question text -> chosen label(s), comma-joined for multi-select.
pub fn answer_questions(rpc_id: &Value, answers: &[(String, Vec<String>)]) -> Value {
    let answers: Map<String, Value> = answers.iter().map(|(q, labels)| (q.clone(), Value::String(labels.join(", ")))).collect();
    obj("permission:respond", json!({"rpcId": rpc_id, "optionId": "answer", "answers": answers}))
}

pub fn skip_questions(rpc_id: &Value) -> Value {
    obj("permission:respond", json!({"rpcId": rpc_id, "optionId": "reject_once", "cancelled": true}))
}

pub fn usage_refresh() -> Value {
    obj("usage:refresh", json!({}))
}

pub fn cmd_exec(kind: &str, command: Option<&str>, args: Option<&[String]>, cwd: Option<&str>) -> Value {
    obj("cmd:exec", json!({"kind": kind, "command": command, "args": args, "cwd": cwd}))
}

pub fn bridge_restart() -> Value {
    obj("bridge:restart", json!({}))
}

pub fn bridge_run_setup() -> Value {
    obj("bridge:run_setup", json!({}))
}

pub fn setup_install(backend: Backend) -> Value {
    obj(&format!("setup:install_{}", backend.as_str()), json!({}))
}

pub fn setup_update(backend: Backend) -> Value {
    obj("setup:update", json!({"target": backend.as_str()}))
}

pub fn auth_start(backend: Backend) -> Value {
    obj("auth:start", json!({"backend": backend.as_str()}))
}

pub fn auth_input(backend: Backend, text: &str) -> Value {
    obj("auth:input", json!({"backend": backend.as_str(), "text": text}))
}

pub fn auth_cancel(backend: Backend) -> Value {
    obj("auth:cancel", json!({"backend": backend.as_str()}))
}

pub fn logs_read() -> Value {
    obj("logs:read", json!({}))
}

pub fn logs_set_terminal(enabled: bool) -> Value {
    obj("logs:set_terminal", json!({"enabled": enabled}))
}

pub fn versions_refresh() -> Value {
    obj("versions:refresh", json!({}))
}

pub fn termux_appearance_status() -> Value {
    obj("termux:appearance_status", json!({}))
}

pub fn termux_appearance_apply(theme: &str, agent: &str, palette: Option<Value>, sync_only: bool) -> Value {
    obj(
        "termux:appearance_apply",
        json!({"theme": theme, "agent": agent, "palette": palette, "syncOnly": sync_only}),
    )
}

pub fn termux_appearance_restore() -> Value {
    obj("termux:appearance_restore", json!({}))
}

pub fn bridge_enable_lan() -> Value {
    obj("bridge:enable_lan", json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_match_the_bridge() {
        assert_eq!(prompt("claude-1", "hi", Backend::Claude), json!({"type": "session:prompt", "sessionId": "claude-1", "text": "hi", "backend": "claude"}));
        assert_eq!(new_session(&NewSession { backend: Backend::Codex, ..Default::default() }), json!({"type": "session:new", "backend": "codex"}));
        assert_eq!(permission(&json!(5), "allow_once"), json!({"type": "permission:respond", "rpcId": 5, "optionId": "allow_once"}));
        let a = answer_questions(&json!("r"), &[("Which?".into(), vec!["A".into(), "B".into()])]);
        assert_eq!(a["answers"]["Which?"], "A, B");
        assert_eq!(rename("s", &"x".repeat(100))["title"].as_str().unwrap().len(), 80);
    }
}
