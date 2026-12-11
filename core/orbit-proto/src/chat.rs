//! The chat model of one session, folded from bridge events exactly like the web client
//! (`web/src/App.tsx`: `applyAcpUpdate`, `foldChunks`, prompt started/finished), but filtered
//! to its own session (the bridge broadcasts every session to every client).

use crate::event::{AcpUpdate, ServerEvent};
use crate::types::{Backend, Permission, PlanEntry, Usage, display_value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
}

impl ToolStatus {
    pub fn parse(s: &str) -> ToolStatus {
        match s {
            "pending" | "idle" | "waiting" => ToolStatus::Pending,
            "completed" | "done" | "success" => ToolStatus::Completed,
            "failed" | "error" | "cancelled" => ToolStatus::Failed,
            _ => ToolStatus::InProgress,
        }
    }

    /// Canonical wire string for persistence (matches [`Self::parse`]).
    pub fn as_str(self) -> &'static str {
        match self {
            ToolStatus::Pending => "pending",
            ToolStatus::InProgress => "in_progress",
            ToolStatus::Completed => "completed",
            ToolStatus::Failed => "failed",
        }
    }

    /// Whether the tool call or sub-agent is still running or queued to run.
    pub fn is_active(self) -> bool {
        matches!(self, ToolStatus::Pending | ToolStatus::InProgress)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCallItem {
    pub id: String,
    pub title: String,
    pub kind: Option<String>,
    pub status: ToolStatus,
    pub input: Option<String>,
    pub output: Option<String>,
    /// Sub-agent tool calls point at their Task/Agent call; the UI nests them.
    pub parent_id: Option<String>,
    /// Text a sub-agent wrote (on its Task/Agent call).
    pub agent_text: Option<String>,
}

impl ToolCallItem {
    /// Whether this call represents a sub-agent (Claude Task/Agent, normalized agy sub-agent,
    /// or a legacy unnormalized `invoke_subagent` call).
    pub fn is_sub_agent(&self) -> bool {
        if self.kind.as_deref() == Some("agent") {
            return true;
        }
        let lower = self.title.to_ascii_lowercase();
        lower.starts_with("sub-agent") || lower == "run invoke_subagent" || lower == "invoke_subagent"
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatMessage {
    pub role: Role,
    pub text: String,
    pub thinking: String,
    pub tool_calls: Vec<ToolCallItem>,
    /// Files that shell commands changed during this reply.
    pub changed_files: Vec<String>,
    pub streaming: bool,
    /// `launching` / `thinking` while an assistant message has no output yet.
    pub phase: Option<String>,
    pub error: Option<String>,
}

impl ChatMessage {
    fn new(role: Role, text: &str) -> Self {
        Self { role, text: text.to_owned(), thinking: String::new(), tool_calls: Vec::new(), changed_files: Vec::new(), streaming: false, phase: None, error: None }
    }
    fn assistant_streaming(phase: Option<&str>) -> Self {
        Self { streaming: true, phase: phase.map(str::to_owned), ..Self::new(Role::Assistant, "") }
    }
}

/// One session's chat.
#[derive(Debug, Clone, Default)]
pub struct ChatModel {
    pub session_id: String,
    pub backend: Backend,
    pub messages: Vec<ChatMessage>,
    /// The plan / step checklist (replaced by each `plan` update).
    pub steps: Vec<PlanEntry>,
    pub streaming: bool,
    /// Messages sent during the turn that the agent hasn't taken in yet.
    pub queued: Vec<ChatMessage>,
    /// Optional edit IDs aligned with `queued`. Older hosts send only text.
    pub queue_edit_ids: Vec<Option<String>>,
    /// Open permission requests for this session, oldest first.
    pub permissions: Vec<Permission>,
    pub usage: Option<Usage>,
    /// Text we just sent, to recognise our own `acp:prompt_started` echo.
    pending_echo: Option<String>,
}

impl ChatModel {
    pub fn new(session_id: &str) -> Self {
        Self { session_id: session_id.to_owned(), backend: Backend::from_session_id(session_id), ..Default::default() }
    }

    fn launch_phase(&self) -> &'static str {
        if self.backend == Backend::Local { "launching" } else { "thinking" }
    }

    /// The user sends `text`: optimistic user message + an empty streaming reply (call before
    /// sending `session:prompt`).
    pub fn send(&mut self, text: &str) {
        self.close_last();
        self.messages.push(ChatMessage::new(Role::User, text));
        self.messages.push(ChatMessage::assistant_streaming(Some(self.launch_phase())));
        self.streaming = true;
        self.pending_echo = Some(text.to_owned());
    }

    /// The prompt failed (a `bridge:error` for its request).
    pub fn fail(&mut self, message: &str) {
        self.finish_stream();
        if !self.messages.last().is_some_and(|m| m.role == Role::Assistant) {
            self.messages.push(ChatMessage::new(Role::Assistant, ""));
        }
        self.messages.last_mut().expect("assistant reply").error = Some(message.to_owned());
    }

    /// Clear live state while retaining the text received so far.
    pub fn finish_stream(&mut self) {
        self.streaming = false;
        self.pending_echo = None;
        self.close_last();
    }

    /// Clears the transcript and plan steps (`/clear`).
    pub fn clear(&mut self) {
        self.messages.clear();
        self.steps.clear();
        self.queued.clear();
        self.queue_edit_ids.clear();
        self.pending_echo = None;
        self.streaming = false;
    }

    /// Appends a local command prompt and a pending assistant output message; returns the
    /// assistant message index so [`Self::finish_local_command`] can fill it in.
    pub fn push_local_command(&mut self, label: &str) -> usize {
        self.close_last();
        self.messages.push(ChatMessage::new(Role::User, label));
        let mut reply = ChatMessage::new(Role::Assistant, "Running…");
        reply.streaming = true;
        self.messages.push(reply);
        self.messages.len() - 1
    }

    /// Completes a local command message previously created by [`Self::push_local_command`].
    pub fn finish_local_command(&mut self, index: usize, text: String, error: Option<String>) {
        if let Some(m) = self.messages.get_mut(index) {
            m.text = text;
            m.streaming = false;
            m.phase = None;
            m.error = error;
        }
    }

    /// Replays `session:history` (clears first).
    pub fn load_history(&mut self, updates: &[AcpUpdate]) {
        self.messages.clear();
        self.steps.clear();
        self.queued.clear();
        self.queue_edit_ids.clear();
        self.pending_echo = None;
        for u in updates {
            self.apply_update(u);
        }
        for m in &mut self.messages {
            m.streaming = false;
            m.phase = None;
        }
        self.streaming = false;
    }

    /// Feeds one event; ignores events of other sessions. Returns whether anything changed.
    pub fn apply(&mut self, ev: &ServerEvent) -> bool {
        match ev {
            ServerEvent::Update { session_id, update } if *session_id == self.session_id => {
                if !self.streaming && matches!(update, AcpUpdate::AgentChunk { .. } | AcpUpdate::ThoughtChunk { .. } | AcpUpdate::ToolCall { .. }) {
                    // Legacy bridges lack the history's live flag. An update without a prompt
                    // start continues the last reply in the snapshot.
                    self.streaming = true;
                    if let Some(m) = self.messages.last_mut().filter(|m| m.role == Role::Assistant) {
                        m.streaming = true;
                    }
                }
                self.apply_update(update);
                true
            }
            ServerEvent::PromptStarted { session_id, text } if *session_id == self.session_id => {
                self.streaming = true;
                if self.pending_echo.as_deref() == Some(text.as_str()) {
                    self.pending_echo = None; // our own message, already shown
                } else {
                    self.close_last();
                    self.messages.push(ChatMessage::new(Role::User, text));
                    self.messages.push(ChatMessage::assistant_streaming(Some(self.launch_phase())));
                }
                true
            }
            ServerEvent::Queue { session_id, queued, edit_ids } if *session_id == self.session_id => {
                self.queued = queued.iter().map(|text| ChatMessage::new(Role::User, text)).collect();
                self.queue_edit_ids = if edit_ids.len() == queued.len() { edit_ids.clone() } else { Vec::new() };
                true
            }
            ServerEvent::Phase { session_id, phase } if *session_id == self.session_id => {
                if let Some(m) = self.messages.last_mut().filter(|m| m.role == Role::Assistant && m.streaming) {
                    m.phase = Some(phase.clone());
                }
                true
            }
            ServerEvent::PromptFinished { session_id, stop_reason } if *session_id == self.session_id => {
                self.finish_stream();
                if stop_reason == "error" {
                    self.fail("The agent stopped with an error");
                }
                true
            }
            ServerEvent::History { session_id, updates, streaming } if *session_id == self.session_id => {
                let resume = streaming.unwrap_or(self.streaming);
                self.load_history(updates);
                if resume {
                    let phase = self.launch_phase();
                    if let Some(last) = self.messages.last_mut().filter(|m| m.role == Role::Assistant) {
                        last.streaming = true;
                        last.phase = Some(phase.into());
                    } else {
                        self.messages.push(ChatMessage::assistant_streaming(Some(phase)));
                    }
                    self.streaming = true;
                }
                true
            }
            ServerEvent::PermissionRequest(p) if p.session_id == self.session_id => {
                if !self.permissions.iter().any(|q| q.rpc_id == p.rpc_id) {
                    self.permissions.push((**p).clone());
                }
                true
            }
            ServerEvent::PermissionResolved { rpc_id } => {
                let before = self.permissions.len();
                self.permissions.retain(|p| p.rpc_id != *rpc_id);
                before != self.permissions.len()
            }
            ServerEvent::SessionUsage { session_id, usage } if *session_id == self.session_id => {
                self.usage = Some(usage.clone());
                true
            }
            ServerEvent::Hello(h) => {
                self.permissions = h.pending_permissions.iter().filter(|p| p.session_id == self.session_id).cloned().collect();
                false
            }
            _ => false,
        }
    }

    fn close_last(&mut self) {
        if let Some(m) = self.messages.last_mut() {
            m.streaming = false;
            m.phase = None;
        }
    }

    /// The last message if it's a streaming assistant message, else a new one.
    fn streaming_assistant(&mut self) -> &mut ChatMessage {
        let reuse = self.messages.last().is_some_and(|m| m.role == Role::Assistant && m.streaming);
        if !reuse {
            self.messages.push(ChatMessage::assistant_streaming(None));
        }
        self.messages.last_mut().expect("just ensured")
    }

    fn apply_update(&mut self, u: &AcpUpdate) {
        match u {
            AcpUpdate::FilesChanged { files } => {
                if let Some(m) = self.messages.last_mut().filter(|m| m.role == Role::Assistant) {
                    m.changed_files.extend(files.iter().cloned());
                }
            }
            AcpUpdate::UserMessage { text } => {
                self.close_last();
                self.messages.push(ChatMessage::new(Role::User, text));
            }
            AcpUpdate::AgentChunk { text } => {
                let m = self.streaming_assistant();
                m.text.push_str(text);
                m.phase = Some("thinking".into());
            }
            AcpUpdate::ThoughtChunk { text } => {
                let m = self.streaming_assistant();
                m.thinking.push_str(text);
                m.phase = Some("thinking".into());
            }
            AcpUpdate::ToolCall { id, title, kind, status, raw_input, raw_output, parent_id, .. } => {
                let m = self.streaming_assistant();
                let mut resolved_parent = parent_id.clone();
                let mut synthetic_parent_id: Option<String> = None;
                if let Some(sub_uuid) = resolved_parent.is_none().then(|| uuid_colon_prefix(id)).flatten() {
                    let syn_id = format!("subagent:{}", sub_uuid.to_ascii_lowercase());
                    if !m.tool_calls.iter().any(|t| t.id == syn_id) {
                        m.tool_calls.push(ToolCallItem {
                            id: syn_id.clone(),
                            title: format!("Sub-agent ({})", &sub_uuid[..8]),
                            kind: Some("agent".into()),
                            status: ToolStatus::InProgress,
                            input: None,
                            output: None,
                            parent_id: None,
                            agent_text: None,
                        });
                    }
                    synthetic_parent_id = Some(syn_id.clone());
                    resolved_parent = Some(syn_id);
                }
                let existing = m.tool_calls.iter().position(|t| t.id == *id);
                let item = match existing {
                    Some(i) => &mut m.tool_calls[i],
                    None => {
                        m.tool_calls.push(ToolCallItem {
                            id: id.clone(),
                            title: "Tool call".into(),
                            kind: None,
                            status: ToolStatus::InProgress,
                            input: None,
                            output: None,
                            parent_id: None,
                            agent_text: None,
                        });
                        m.tool_calls.last_mut().expect("just pushed")
                    }
                };
                if let Some(t) = title {
                    item.title = t.clone();
                }
                if let Some(k) = kind {
                    item.kind = Some(k.clone());
                }
                if let Some(parent) = resolved_parent {
                    item.parent_id = Some(parent);
                }
                if let Some(s) = status {
                    item.status = ToolStatus::parse(s);
                }
                if let Some(v) = raw_input {
                    item.input = Some(display_value(v));
                }
                if let Some(v) = raw_output {
                    item.output = Some(display_value(v));
                }
                if let Some(syn_id) = synthetic_parent_id {
                    let any_active = m.tool_calls.iter().any(|t| t.parent_id.as_deref() == Some(syn_id.as_str()) && t.status.is_active());
                    if let Some(parent) = m.tool_calls.iter_mut().find(|t| t.id == syn_id) {
                        parent.status = if any_active { ToolStatus::InProgress } else { ToolStatus::Completed };
                    }
                }
            }
            AcpUpdate::SubagentMessage { parent_id, text } => {
                let n = self.messages.len();
                let found = self.messages[n.saturating_sub(4)..]
                    .iter_mut()
                    .rev()
                    .flat_map(|m| m.tool_calls.iter_mut())
                    .find(|t| t.id == *parent_id);
                if let Some(t) = found {
                    t.agent_text = Some(match t.agent_text.take() {
                        Some(prev) if !prev.is_empty() => format!("{prev}\n\n{text}"),
                        _ => text.clone(),
                    });
                }
            }
            AcpUpdate::Plan { entries } => self.steps = entries.clone(),
            AcpUpdate::Other { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(v: serde_json::Value) -> ServerEvent {
        ServerEvent::parse(&v).unwrap()
    }
    fn upd(session: &str, u: serde_json::Value) -> ServerEvent {
        ev(json!({"type": "acp:update", "sessionId": session, "update": u}))
    }

    #[test]
    fn restored_queue_after_history_replays_into_transcript() {
        let id = || "claude-1".to_owned();
        let mut c = ChatModel::new("claude-1");
        c.apply(&ServerEvent::History {
            session_id: id(),
            updates: vec![AcpUpdate::UserMessage { text: "before close".into() }],
            streaming: Some(false),
        });
        c.apply(&ServerEvent::Queue { session_id: id(), queued: vec!["one".into(), "two".into()], edit_ids: vec![None, Some("q2".into())] });
        assert_eq!(c.queue_edit_ids, [None, Some("q2".into())]);
        assert!(!c.streaming);
        assert_eq!(c.queued.len(), 2);
        assert_eq!(c.queued[0].text, "one");
        c.apply(&ServerEvent::Queue { session_id: id(), queued: vec!["two".into()], edit_ids: vec![Some("q2".into())] });
        assert_eq!(c.queue_edit_ids, [Some("q2".into())]);
        c.apply(&ServerEvent::PromptStarted { session_id: id(), text: "one".into() });
        assert!(c.streaming);
        assert_eq!(c.queued.len(), 1);
        assert_eq!(c.messages[1].text, "one");
    }

    #[test]
    fn queued_messages_wait_then_join_the_transcript() {
        let id = || "claude-1".to_owned();
        let mut c = ChatModel::new("claude-1");
        c.send("first");
        c.apply(&ServerEvent::Queue { session_id: id(), queued: vec!["next".into()], edit_ids: vec![] });
        assert_eq!((c.queued.len(), c.messages.len()), (1, 2));
        c.apply(&ServerEvent::Queue { session_id: id(), queued: vec![], edit_ids: vec![] });
        c.apply(&ServerEvent::PromptStarted { session_id: id(), text: "next".into() });
        assert!(c.queued.is_empty() && c.streaming);
        assert_eq!(c.messages[2].text, "next");
        assert!(!c.messages[1].streaming && c.messages[3].streaming);
        c.apply(&ServerEvent::Update { session_id: id(), update: AcpUpdate::FilesChanged { files: vec!["/p/a".into()] } });
        assert_eq!(c.messages[3].changed_files, ["/p/a"]);
    }

    #[test]
    fn a_turn_streams_into_one_assistant_message() {
        let mut c = ChatModel::new("claude-1");
        c.send("hello");
        assert!(c.apply(&ev(json!({"type": "acp:prompt_started", "sessionId": "claude-1", "text": "hello"}))));
        assert_eq!(c.messages.len(), 2, "our own echo is not duplicated");
        c.apply(&upd("claude-1", json!({"sessionUpdate": "agent_thought_chunk", "content": {"text": "hmm"}})));
        c.apply(&upd("claude-1", json!({"sessionUpdate": "agent_message_chunk", "content": {"text": "Hi "}})));
        c.apply(&upd("claude-1", json!({"sessionUpdate": "agent_message_chunk", "content": {"text": "there"}})));
        c.apply(&ev(json!({"type": "acp:prompt_finished", "sessionId": "claude-1", "stopReason": "end_turn"})));
        let m = &c.messages[1];
        assert_eq!((m.text.as_str(), m.thinking.as_str(), m.streaming), ("Hi there", "hmm", false));
        assert!(!c.streaming);
    }

    #[test]
    fn other_sessions_are_ignored() {
        let mut c = ChatModel::new("claude-1");
        assert!(!c.apply(&upd("codex-9", json!({"sessionUpdate": "agent_message_chunk", "content": {"text": "x"}}))));
        assert!(c.messages.is_empty());
    }

    #[test]
    fn tool_calls_upsert_and_nest_subagents() {
        let mut c = ChatModel::new("claude-1");
        c.apply(&upd("claude-1", json!({"sessionUpdate": "tool_call", "toolCallId": "task", "title": "Task: explore", "kind": "agent", "status": "in_progress", "rawInput": {"prompt": "go"}})));
        c.apply(&upd("claude-1", json!({"sessionUpdate": "tool_call", "toolCallId": "t2", "title": "Read a.rs", "status": "in_progress", "parentToolCallId": "task"})));
        c.apply(&upd("claude-1", json!({"sessionUpdate": "subagent_message", "parentToolCallId": "task", "content": {"text": "found it"}})));
        c.apply(&upd("claude-1", json!({"sessionUpdate": "tool_call_update", "toolCallId": "task", "status": "completed", "rawOutput": "done"})));
        let calls = &c.messages[0].tool_calls;
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].title, "Task: explore", "update without title keeps it");
        assert_eq!(calls[0].status, ToolStatus::Completed);
        assert_eq!(calls[0].agent_text.as_deref(), Some("found it"));
        assert!(calls[0].input.as_deref().unwrap().contains("\"prompt\""));
        assert_eq!(calls[1].parent_id.as_deref(), Some("task"));
    }

    #[test]
    fn history_replay_and_prompt_from_another_client() {
        let mut c = ChatModel::new("claude-1");
        c.apply(&ev(json!({"type": "session:history", "sessionId": "claude-1", "events": [
            {"ts": 1, "update": {"sessionUpdate": "user_message", "content": {"text": "q1"}}},
            {"ts": 2, "update": {"sessionUpdate": "agent_message_chunk", "content": {"text": "a1"}}}
        ]})));
        assert_eq!(c.messages.len(), 2);
        assert!(!c.messages[1].streaming);
        // someone else (the PC) prompts the same session
        c.apply(&ev(json!({"type": "acp:prompt_started", "sessionId": "claude-1", "text": "q2"})));
        assert_eq!(c.messages.len(), 4);
        assert_eq!(c.messages[2].text, "q2");
        assert!(c.messages[3].streaming);
    }

    #[test]
    fn permissions_come_and_go() {
        let mut c = ChatModel::new("claude-1");
        c.apply(&ev(json!({"type": "acp:permission_request", "permission": {"rpcId": "r1", "sessionId": "claude-1", "toolCall": {"title": "Bash: ls"}, "options": []}})));
        c.apply(&ev(json!({"type": "acp:permission_request", "permission": {"rpcId": "r9", "sessionId": "other", "options": []}})));
        assert_eq!(c.permissions.len(), 1);
        c.apply(&ev(json!({"type": "acp:permission_resolved", "rpcId": "r1", "outcome": "allowed"})));
        assert!(c.permissions.is_empty());
    }

    #[test]
    fn failure_marks_the_reply() {
        let mut c = ChatModel::new("local-1");
        c.send("hi");
        assert_eq!(c.messages[1].phase.as_deref(), Some("launching"));
        c.fail("Usage limit reached");
        assert_eq!(c.messages[1].error.as_deref(), Some("Usage limit reached"));
        assert!(!c.streaming);
    }

    #[test]
    fn legacy_agy_uuid_prefixed_calls_group_under_synthetic_subagent() {
        let mut c = ChatModel::new("agy-1");
        let uuid = "3edddb05-f4f9-460e-89e1-13d4487c8dd6";
        c.apply(&upd("agy-1", json!({"sessionUpdate": "tool_call", "toolCallId": format!("{uuid}:call_1"), "title": "Write logo.svg", "status": "in_progress"})));
        let calls = &c.messages[0].tool_calls;
        assert_eq!(calls.len(), 2);
        assert!(calls[0].is_sub_agent());
        assert_eq!(calls[0].id, format!("subagent:{uuid}"));
        assert!(calls[0].status.is_active());
        assert_eq!(calls[1].parent_id.as_deref(), Some(calls[0].id.as_str()));

        c.apply(&upd("agy-1", json!({"sessionUpdate": "tool_call_update", "toolCallId": format!("{uuid}:call_1"), "status": "completed"})));
        let calls = &c.messages[0].tool_calls;
        assert_eq!(calls[0].status, ToolStatus::Completed);
        assert!(!calls[0].status.is_active());
    }
}

/// Extracts a leading 36-character UUID prefix from legacy agy subagent tool call IDs
/// (`<uuid>:call_<digits>`).
fn uuid_colon_prefix(id: &str) -> Option<&str> {
    let bytes = id.as_bytes();
    if bytes.len() <= 37 || bytes[36] != b':' {
        return None;
    }
    let prefix = &id[..36];
    let valid = prefix.bytes().enumerate().all(|(i, b)| match i {
        8 | 13 | 18 | 23 => b == b'-',
        _ => b.is_ascii_hexdigit(),
    });
    valid.then_some(prefix)
}
