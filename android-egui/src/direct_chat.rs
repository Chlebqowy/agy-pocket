//! Standalone Direct API session storage and live streaming bridge into `ChatModel`.
//!
//! Sessions created in Direct API mode have IDs starting with `direct-` and are persisted locally
//! in `direct_sessions.json` inside the app's private data directory.

use crate::settings::DirectApiEntry;
use naron_core::title::{TitleFilter, build_instruction, clean_title};
use naron_proto::direct_api::{ApiEvent, ApiMessage, ApiProvider, ApiRequest, DirectApiStream};
use naron_proto::types::Usage;
use naron_proto::{AcpUpdate, Backend, ClientEvent, ServerEvent, SessionMeta};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DIRECT_PREFIX: &str = "direct-";

pub fn is_direct_session(id: &str) -> bool {
    id.starts_with(DIRECT_PREFIX)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectUsageRecord {
    pub timestamp: i64,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub cache_read_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectSession {
    pub id: String,
    pub backend: Backend,
    pub title: String,
    #[serde(default)]
    pub custom_title: bool,
    #[serde(default)]
    pub model: String,
    pub created_at: f64,
    pub updated_at: f64,
    #[serde(default)]
    pub messages: Vec<ApiMessage>,
    #[serde(default)]
    pub total_input_tokens: u64,
    #[serde(default)]
    pub total_output_tokens: u64,
    #[serde(default)]
    pub turns: u64,
    #[serde(default)]
    pub usage_log: Vec<DirectUsageRecord>,
}

impl DirectSession {
    /// A model switch during streaming applies to the next request.
    fn record_usage(&mut self, model: String, u: &mut Usage) {
        self.total_input_tokens += u.input_tokens;
        self.total_output_tokens += u.output_tokens;
        self.turns += 1;
        self.usage_log.push(DirectUsageRecord {
            timestamp: (now_ms() / 1000.0) as i64,
            model,
            input_tokens: u.input_tokens,
            cache_read_tokens: u.cache_read_tokens.unwrap_or(0),
            output_tokens: u.output_tokens,
        });
        u.total_input_tokens = self.total_input_tokens;
        u.total_output_tokens = self.total_output_tokens;
        u.turns = self.turns;
    }

    pub fn to_meta(&self) -> SessionMeta {
        let usage = (self.turns > 0).then(|| Usage {
            total_input_tokens: self.total_input_tokens,
            total_output_tokens: self.total_output_tokens,
            turns: self.turns,
            ..Default::default()
        });
        SessionMeta {
            id: self.id.clone(),
            backend: Some(self.backend),
            title: self.title.clone(),
            custom_title: self.custom_title,
            cwd: String::new(),
            mode: None,
            effort: None,
            model: (!self.model.is_empty()).then(|| self.model.clone()),
            available_modes: Vec::new(),
            available_models: Vec::new(),
            usage,
            created_at: self.created_at,
            updated_at: self.updated_at,
            event_count: self.messages.len() as u64,
            unread: false,
        }
    }

    pub fn history_event(&self, streaming: bool) -> ServerEvent {
        let updates = self
            .messages
            .iter()
            .map(|m| {
                if m.role == "user" {
                    AcpUpdate::UserMessage { text: m.text.clone() }
                } else {
                    AcpUpdate::AgentChunk { text: m.text.clone() }
                }
            })
            .collect();
        ServerEvent::History {
            session_id: self.id.clone(),
            updates,
            streaming: Some(streaming),
        }
    }
}

struct ActiveStream {
    request_model: String,
    session_id: String,
    stream: DirectApiStream,
    reply_text: String,
    title_filter: Option<TitleFilter>,
}

#[derive(Default)]
pub struct DirectChatManager {
    pub sessions: Vec<DirectSession>,
    store: Option<PathBuf>,
    active: Option<ActiveStream>,
    seq: u64,
}

impl DirectChatManager {
    const FILE: &'static str = "direct_sessions.json";

    pub fn load(dir: Option<PathBuf>) -> Self {
        let sessions = dir
            .as_ref()
            .and_then(|d| std::fs::read_to_string(d.join(Self::FILE)).ok())
            .and_then(|s| serde_json::from_str::<Vec<DirectSession>>(&s).ok())
            .unwrap_or_default();
        Self {
            sessions,
            store: dir,
            active: None,
            seq: 0,
        }
    }

    fn save(&self) {
        let Some(dir) = &self.store else { return };
        let _ = save_sessions(dir, &self.sessions);
    }

    pub fn session_metas(&self) -> Vec<SessionMeta> {
        self.sessions.iter().map(DirectSession::to_meta).collect()
    }

    pub fn find_meta(&self, id: &str) -> Option<SessionMeta> {
        self.sessions.iter().find(|s| s.id == id).map(DirectSession::to_meta)
    }

    pub fn history_for(&self, id: &str) -> Option<ServerEvent> {
        let streaming = self.active.as_ref().is_some_and(|a| a.session_id == id);
        self.sessions.iter().find(|s| s.id == id).map(|s| s.history_event(streaming))
    }

    pub fn is_streaming(&self, id: &str) -> bool {
        self.active.as_ref().is_some_and(|a| a.session_id == id)
    }

    pub fn create_session(&mut self, backend: Backend, model: &str) -> String {
        let now = now_ms();
        self.seq += 1;
        let id = format!("{DIRECT_PREFIX}{}-{}-{}", backend.as_str(), now as u64, self.seq);
        self.sessions.push(DirectSession {
            id: id.clone(),
            backend,
            title: "New chat".into(),
            custom_title: false,
            model: model.to_owned(),
            created_at: now,
            updated_at: now,
            messages: Vec::new(),
            total_input_tokens: 0,
            total_output_tokens: 0,
            turns: 0,
            usage_log: Vec::new(),
        });
        self.save();
        id
    }

    pub fn rename(&mut self, id: &str, title: &str) -> bool {
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
            s.title = title.to_owned();
            s.custom_title = true;
            s.updated_at = now_ms();
            self.save();
            true
        } else {
            false
        }
    }

    pub fn delete(&mut self, id: &str) -> bool {
        if self.active.as_ref().is_some_and(|a| a.session_id == id) {
            self.stop();
        }
        let before = self.sessions.len();
        self.sessions.retain(|s| s.id != id);
        let removed = self.sessions.len() != before;
        if removed {
            self.save();
        }
        removed
    }

    pub fn set_model(&mut self, id: &str, model: &str) {
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) {
            s.model = model.to_owned();
            self.save();
        }
    }

    pub fn send(
        &mut self,
        session_id: &str,
        backend: Backend,
        entry: &DirectApiEntry,
        text: &str,
        (title_prompt, custom): (Option<&str>, &str),
        ctx: &egui::Context,
    ) {
        self.stop();
        let provider = ApiProvider::from_backend(backend);
        let model = entry.effective_model(provider);
        let Some(session) = self.sessions.iter_mut().find(|s| s.id == session_id) else {
            return;
        };
        let is_first_turn = session.messages.is_empty();
        let title_instruction = title_prompt
            .filter(|_| !session.custom_title && is_first_turn)
            .map(build_instruction);
        if !session.custom_title && is_first_turn {
            let short: String = text.trim().chars().take(48).collect();
            if !short.is_empty() {
                session.title = short;
            }
        }
        session.model = model.clone();
        session.updated_at = now_ms();
        session.messages.push(ApiMessage {
            role: "user".into(),
            text: text.to_owned(),
        });
        let mut wire_messages = session.messages.clone();
        if is_first_turn && !custom.trim().is_empty() && let Some(first) = wire_messages.last_mut() {
            first.text = format!("{}\n\n{}", custom.trim(), first.text);
        }
        if let Some(instruction) = &title_instruction
            && let Some(first) = wire_messages.last_mut()
        {
            first.text = format!("{instruction}\n\n{}", first.text);
        }
        let req = ApiRequest {
            provider,
            api_key: entry.api_key.clone(),
            base_url: entry.effective_base_url(provider),
            model,
            messages: wire_messages,
        };
        self.save();

        let wake = ctx.clone();
        let request_model = req.model.clone();
        let stream = DirectApiStream::start(req, move || wake.request_repaint());
        self.active = Some(ActiveStream {
            request_model,
            session_id: session_id.to_owned(),
            stream,
            reply_text: String::new(),
            title_filter: title_instruction.is_some().then(TitleFilter::new),
        });
    }

    pub fn stop(&mut self) {
        if let Some(mut active) = self.active.take() {
            active.stream.cancel();
            if let Some(filter) = active.title_filter.as_mut() {
                active.reply_text.push_str(&filter.finish());
            }
            if !active.reply_text.is_empty() {
                self.append_assistant(&active.session_id, active.reply_text);
            }
        }
    }

    pub fn poll(&mut self) -> Vec<ClientEvent> {
        let Some(active) = self.active.as_mut() else {
            return Vec::new();
        };
        let sid = active.session_id.clone();
        let raw = active.stream.poll();
        let mut out = Vec::new();
        let mut finished = false;
        let mut completed_text: Option<String> = None;
        let mut usage_update = None;
        let mut generated_title: Option<String> = None;

        for ev in raw {
            match ev {
                ApiEvent::AgentChunk(text) => {
                    let clean = if let Some(filter) = active.title_filter.as_mut() {
                        let res = filter.push(&text);
                        if res.title.is_some() {
                            generated_title = res.title;
                        }
                        res.text
                    } else {
                        text
                    };
                    if !clean.is_empty() {
                        active.reply_text.push_str(&clean);
                        out.push(wrap(ServerEvent::Update {
                            session_id: sid.clone(),
                            update: AcpUpdate::AgentChunk { text: clean },
                        }));
                    }
                }
                ApiEvent::ThoughtChunk(text) => {
                    out.push(wrap(ServerEvent::Update {
                        session_id: sid.clone(),
                        update: AcpUpdate::ThoughtChunk { text },
                    }));
                }
                ApiEvent::Usage(u) => {
                    usage_update = Some((active.request_model.clone(), u));
                }
                ApiEvent::Done => {
                    if let Some(filter) = active.title_filter.as_mut() {
                        let tail = filter.finish();
                        if !tail.is_empty() {
                            active.reply_text.push_str(&tail);
                            out.push(wrap(ServerEvent::Update {
                                session_id: sid.clone(),
                                update: AcpUpdate::AgentChunk { text: tail },
                            }));
                        }
                    }
                    finished = true;
                    completed_text = Some(std::mem::take(&mut active.reply_text));
                    out.push(wrap(ServerEvent::PromptFinished {
                        session_id: sid.clone(),
                        stop_reason: "end_turn".into(),
                    }));
                }
                ApiEvent::Error(message) => {
                    if let Some(filter) = active.title_filter.as_mut() {
                        let tail = filter.finish();
                        if !tail.is_empty() {
                            active.reply_text.push_str(&tail);
                            out.push(wrap(ServerEvent::Update {
                                session_id: sid.clone(),
                                update: AcpUpdate::AgentChunk { text: tail },
                            }));
                        }
                    }
                    finished = true;
                    if !active.reply_text.is_empty() {
                        completed_text = Some(std::mem::take(&mut active.reply_text));
                    }
                    out.push(wrap(ServerEvent::Error { message }));
                    out.push(wrap(ServerEvent::PromptFinished {
                        session_id: sid.clone(),
                        stop_reason: "error".into(),
                    }));
                }
            }
        }

        if finished {
            self.active = None;
        }
        if let Some(raw_title) = generated_title {
            let clean = clean_title(&raw_title);
            if !clean.is_empty()
                && let Some(s) = self.sessions.iter_mut().find(|s| s.id == sid)
                && !s.custom_title
            {
                s.title = clean;
                s.updated_at = now_ms();
                self.save();
            }
        }
        if let Some(text) = completed_text
            && !text.is_empty()
        {
            self.append_assistant(&sid, text);
        }
        if let Some((model, mut u)) = usage_update {
            if let Some(s) = self.sessions.iter_mut().find(|s| s.id == sid) {
                s.record_usage(model, &mut u);
                self.save();
            }
            out.push(wrap(ServerEvent::SessionUsage {
                session_id: sid,
                usage: u,
            }));
        }
        out
    }

    pub(crate) fn telemetry_calls(&self) -> Vec<crate::analytics::TelemetryCall> {
        let mut out = Vec::new();
        for s in &self.sessions {
            let title = if s.title.is_empty() { s.id.clone() } else { s.title.clone() };
            if !s.usage_log.is_empty() {
                for rec in &s.usage_log {
                    out.push(crate::analytics::TelemetryCall {
                        timestamp: rec.timestamp,
                        provider: crate::analytics::Provider::DirectApi,
                        project: "Direct API".into(),
                        session_id: s.id.clone(),
                        title: title.clone(),
                        model: if rec.model.is_empty() { s.model.clone() } else { rec.model.clone() },
                        input_tokens: rec.input_tokens,
                        cache_read_tokens: rec.cache_read_tokens,
                        output_tokens: rec.output_tokens,
                        ..Default::default()
                    });
                }
            } else if s.total_input_tokens > 0 || s.total_output_tokens > 0 {
                out.push(crate::analytics::TelemetryCall {
                    timestamp: (s.updated_at / 1000.0) as i64,
                    provider: crate::analytics::Provider::DirectApi,
                    project: "Direct API".into(),
                    session_id: s.id.clone(),
                    title,
                    model: s.model.clone(),
                    input_tokens: s.total_input_tokens,
                    output_tokens: s.total_output_tokens,
                    ..Default::default()
                });
            }
        }
        out
    }

    fn append_assistant(&mut self, session_id: &str, text: String) {
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id == session_id) {
            s.messages.push(ApiMessage { role: "assistant".into(), text });
            s.updated_at = now_ms();
            self.save();
        }
    }
}

fn wrap(event: ServerEvent) -> ClientEvent {
    ClientEvent::Event { event, req_id: None }
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        * 1000.0
}

fn save_sessions(dir: &Path, sessions: &[DirectSession]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{}.tmp", DirectChatManager::FILE));
    let json = serde_json::to_string_pretty(sessions).map_err(std::io::Error::other)?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, dir.join(DirectChatManager::FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_selection_does_not_relabel_in_flight_usage() {
        let mut manager = DirectChatManager::default();
        let id = manager.create_session(Backend::Claude, "original");
        let request_model = manager.sessions[0].model.clone();
        manager.set_model(&id, "next");
        let mut usage = Usage { input_tokens: 40, output_tokens: 7, ..Default::default() };
        manager.sessions[0].record_usage(request_model, &mut usage);
        assert_eq!(manager.sessions[0].model, "next");
        assert_eq!(manager.telemetry_calls()[0].model, "original");
        assert_eq!((usage.total_input_tokens, usage.total_output_tokens, usage.turns), (40, 7, 1));
    }
}
