//! Standalone Direct API session storage and live streaming bridge into `ChatModel`.
//!
//! Sessions created in Direct API mode have IDs starting with `direct-` and are persisted locally
//! in `direct_sessions.json` inside the app's private data directory.

use crate::settings::DirectApiEntry;
use orbit_proto::direct_api::{ApiEvent, ApiMessage, ApiProvider, ApiRequest, DirectApiStream};
use orbit_proto::types::Usage;
use orbit_proto::{AcpUpdate, Backend, ClientEvent, ServerEvent, SessionMeta};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DIRECT_PREFIX: &str = "direct-";

pub fn is_direct_session(id: &str) -> bool {
    id.starts_with(DIRECT_PREFIX)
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
}

impl DirectSession {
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
    session_id: String,
    stream: DirectApiStream,
    reply_text: String,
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
        ctx: &egui::Context,
    ) {
        self.stop();
        let provider = ApiProvider::from_backend(backend);
        let model = entry.effective_model(provider);
        let Some(session) = self.sessions.iter_mut().find(|s| s.id == session_id) else {
            return;
        };
        if !session.custom_title && session.messages.is_empty() {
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
        let req = ApiRequest {
            provider,
            api_key: entry.api_key.clone(),
            base_url: entry.effective_base_url(provider),
            model,
            messages: session.messages.clone(),
        };
        self.save();

        let wake = ctx.clone();
        let stream = DirectApiStream::start(req, move || wake.request_repaint());
        self.active = Some(ActiveStream {
            session_id: session_id.to_owned(),
            stream,
            reply_text: String::new(),
        });
    }

    pub fn stop(&mut self) {
        if let Some(mut active) = self.active.take() {
            active.stream.cancel();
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
        let mut usage_update: Option<Usage> = None;

        for ev in raw {
            match ev {
                ApiEvent::AgentChunk(text) => {
                    active.reply_text.push_str(&text);
                    out.push(wrap(ServerEvent::Update {
                        session_id: sid.clone(),
                        update: AcpUpdate::AgentChunk { text },
                    }));
                }
                ApiEvent::ThoughtChunk(text) => {
                    out.push(wrap(ServerEvent::Update {
                        session_id: sid.clone(),
                        update: AcpUpdate::ThoughtChunk { text },
                    }));
                }
                ApiEvent::Usage(u) => {
                    usage_update = Some(u);
                }
                ApiEvent::Done => {
                    finished = true;
                    completed_text = Some(std::mem::take(&mut active.reply_text));
                    out.push(wrap(ServerEvent::PromptFinished {
                        session_id: sid.clone(),
                        stop_reason: "end_turn".into(),
                    }));
                }
                ApiEvent::Error(message) => {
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
        if let Some(text) = completed_text
            && !text.is_empty()
        {
            self.append_assistant(&sid, text);
        }
        if let Some(mut u) = usage_update {
            if let Some(s) = self.sessions.iter_mut().find(|s| s.id == sid) {
                s.total_input_tokens += u.input_tokens;
                s.total_output_tokens += u.output_tokens;
                s.turns += 1;
                u.total_input_tokens = s.total_input_tokens;
                u.total_output_tokens = s.total_output_tokens;
                u.turns = s.turns;
                self.save();
            }
            out.push(wrap(ServerEvent::SessionUsage {
                session_id: sid,
                usage: u,
            }));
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
