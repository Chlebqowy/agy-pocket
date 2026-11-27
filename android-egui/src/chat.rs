//! Selected session history, live updates and transcript rendering.

use crate::{
    agent_short,
    connection::{Connection, Status},
    markdown, style,
};
use egui::{RichText, Ui};
use orbit_proto::{ChatMessage, ChatModel, ClientEvent, ConnState, Role, ServerEvent, SessionMeta, ToolCallItem, ToolStatus, request, types::Usage};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

const HISTORY_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Default)]
enum HistoryState {
    #[default]
    Needed,
    Requested {
        id: u64,
        started: Instant,
    },
    Failed(String),
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileOpenMode {
    Default,
    Visual,
    Tui,
}

#[derive(Debug, Clone)]
pub struct FileOpenRequest {
    pub path: String,
    pub mode: FileOpenMode,
}

#[derive(Default)]
pub(crate) struct Chat {
    origin: u64,
    model: Option<ChatModel>,
    history: HistoryState,
    markdown: Vec<Option<RenderedMessage>>,
}

struct RenderedMessage {
    bytes: usize,
    highlight: bool,
    blocks: Vec<markdown::Block>,
}

impl Chat {
    pub(crate) fn sync(&mut self, conn: &Connection, selected: Option<&SessionMeta>, events: &[ClientEvent], ctx: &egui::Context) {
        let id = selected.map(|session| session.id.as_str());
        let scratch = id.is_none() && self.origin == conn.origin && self.model.as_ref().is_some_and(|m| m.session_id.is_empty());
        if !scratch && (self.origin != conn.origin || self.model.as_ref().map(|model| model.session_id.as_str()) != id) {
            self.origin = conn.origin;
            self.model = selected.map(|session| {
                let mut model = ChatModel::new(&session.id);
                model.backend = session.backend();
                model.usage = session.usage.clone();
                if let Some(hello) = &conn.hello {
                    model.permissions = hello.pending_permissions.iter().filter(|p| p.session_id == session.id).cloned().collect();
                }
                model
            });
            self.history = HistoryState::Needed;
            self.markdown.clear();
        }

        let Some(model) = self.model.as_mut() else { return };
        // A single ordered drain per frame. The bridge appends updates before broadcasting;
        // a snapshot replaces preceding updates and the events after it extend that snapshot.
        for event in events {
            match event {
                ClientEvent::State(ConnState::Connecting | ConnState::Disconnected { .. }) => {
                    self.history = HistoryState::Needed;
                    model.finish_stream();
                }
                ClientEvent::Event { event: history @ ServerEvent::History { session_id, .. }, req_id }
                    if self.history.matches(*req_id) && session_id == &model.session_id =>
                {
                    model.apply(history);
                    self.history = HistoryState::Ready;
                    self.markdown.clear();
                }
                ClientEvent::Event { event: ServerEvent::History { .. }, .. } => {}
                ClientEvent::Event { event: ServerEvent::Error { message }, req_id } if self.history.matches(*req_id) => {
                    self.history =
                        HistoryState::Failed(if message.is_empty() { "The bridge couldn’t load chat history".into() } else { message.clone() });
                }
                ClientEvent::SendFailed { req_id } if self.history.matches(Some(*req_id)) => {
                    self.history = HistoryState::Failed("Couldn’t request chat history".into());
                }
                ClientEvent::Event { event, .. } => {
                    if let ServerEvent::Hello(hello) = event {
                        self.history = HistoryState::Needed;
                        if let Some(session) = hello.sessions.iter().find(|s| s.id == model.session_id) {
                            model.usage = session.usage.clone();
                        }
                    }
                    model.apply(event);
                }
                _ => {}
            }
        }

        if let HistoryState::Requested { started, .. } = self.history {
            let remaining = HISTORY_TIMEOUT.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                self.history = HistoryState::Failed("The bridge didn’t respond with chat history".into());
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
        if matches!(self.history, HistoryState::Needed)
            && conn.status() == Status::Connected
            && conn.hello.is_some()
            && let Some(id) = conn.send(request::history(&model.session_id))
        {
            self.history = HistoryState::Requested { id, started: Instant::now() };
            ctx.request_repaint_after(HISTORY_TIMEOUT);
        }
    }

    /// demo: the chat of `session_id` as if these events had come from a bridge.
    pub(crate) fn demo_load(&mut self, origin: u64, session_id: &str, backend: orbit_proto::Backend, usage: Option<Usage>, events: &[ServerEvent]) {
        let mut model = ChatModel::new(session_id);
        model.backend = backend;
        model.usage = usage;
        for ev in events {
            model.apply(ev);
        }
        self.origin = origin;
        self.model = Some(model);
        self.history = HistoryState::Ready;
        self.markdown.clear();
    }

    pub(crate) fn has_messages(&self) -> bool {
        self.model.as_ref().is_some_and(|model| !model.messages.is_empty())
    }

    pub(crate) fn needs_feedback(&self) -> bool {
        self.model.is_some() && !matches!(self.history, HistoryState::Ready)
    }

    pub(crate) fn is_streaming(&self) -> bool {
        self.model.as_ref().is_some_and(|m| m.streaming)
    }

    pub(crate) fn usage(&self) -> Option<&Usage> {
        self.model.as_ref().and_then(|m| m.usage.as_ref())
    }

    pub(crate) fn active_permission(&self) -> Option<&orbit_proto::Permission> {
        self.model.as_ref().and_then(|m| m.permissions.first())
    }

    pub(crate) fn resolve_permission(&mut self, rpc_id: &serde_json::Value) {
        if let Some(model) = self.model.as_mut() {
            model.permissions.retain(|p| &p.rpc_id != rpc_id);
        }
    }

    pub(crate) fn attach_new_session(&mut self, origin: u64, session_id: &str, backend: orbit_proto::Backend) {
        self.origin = origin;
        let mut model = ChatModel::new(session_id);
        model.backend = backend;
        self.model = Some(model);
        self.history = HistoryState::Ready;
        self.markdown.clear();
    }

    pub(crate) fn send_optimistic(&mut self, origin: u64, session_id: &str, backend: orbit_proto::Backend, text: &str) {
        if self.origin != origin || self.model.as_ref().map(|m| m.session_id.as_str()) != Some(session_id) {
            self.attach_new_session(origin, session_id, backend);
        }
        if let Some(model) = self.model.as_mut() {
            model.send(text);
        }
    }

    pub(crate) fn fail_prompt(&mut self, message: &str) {
        if let Some(model) = self.model.as_mut() {
            model.fail(message);
        }
    }

    pub(crate) fn finish_stream(&mut self) {
        if let Some(model) = self.model.as_mut() {
            model.finish_stream();
        }
    }

    pub(crate) fn clear(&mut self) {
        if let Some(model) = self.model.as_mut() {
            model.clear();
        }
        self.markdown.clear();
    }

    pub(crate) fn push_local_command(&mut self, origin: u64, backend: orbit_proto::Backend, label: &str) -> usize {
        if self.model.is_none() {
            self.origin = origin;
            let mut model = ChatModel::new("");
            model.backend = backend;
            self.model = Some(model);
            self.history = HistoryState::Ready;
        }
        self.model.as_mut().expect("ensured").push_local_command(label)
    }

    pub(crate) fn finish_local_command(&mut self, index: usize, text: String, error: Option<String>) {
        if let Some(model) = self.model.as_mut() {
            model.finish_local_command(index, text, error);
            if let Some(slot) = self.markdown.get_mut(index) {
                *slot = None;
            }
        }
    }

    pub(crate) fn show(&mut self, ui: &mut Ui, connected: bool) -> Option<FileOpenRequest> {
        let Some(model) = &self.model else { return None };
        let mut open_file = None;
        if connected {
            match &self.history {
                HistoryState::Needed | HistoryState::Requested { .. } => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Loading conversation…");
                    });
                }
                HistoryState::Failed(error) => {
                    ui.label(RichText::new(error).color(style::DANGER));
                    if ui.button("Retry history").clicked() {
                        self.history = HistoryState::Needed;
                        ui.ctx().request_repaint();
                    }
                }
                HistoryState::Ready => {}
            }
        }
        if let Some(usage) = &model.usage {
            usage_pill(ui, usage);
        }
        if !model.steps.is_empty() {
            egui::CollapsingHeader::new(format!("Plan ({})", model.steps.len())).show(ui, |ui| {
                for step in &model.steps {
                    ui.label(format!("{} · {}", step.content, status_label(ToolStatus::parse(&step.status))));
                }
            });
        }
        let id = ("transcript", self.origin, &model.session_id);
        let scroll_position = ui.make_persistent_id(id);
        let near_end = ui.ctx().data(|data| data.get_temp::<bool>(scroll_position)).unwrap_or(true);
        let jump = !near_end && ui.small_button("Jump to latest").clicked();
        let output = egui::ScrollArea::vertical().id_salt(id).stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            self.markdown.resize_with(model.messages.len(), || None);
            for (index, message) in model.messages.iter().enumerate() {
                ui.push_id(index, |ui| {
                    if let Some(req) = message_view(ui, message, model, connected, &mut self.markdown[index]) {
                        open_file = Some(req);
                    }
                });
            }
            if jump {
                ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
            }
        });
        let near_end = output.content_size.y - output.state.clamped_offset().y - output.inner_rect.height() <= 24.0;
        ui.ctx().data_mut(|data| data.insert_temp(scroll_position, near_end));
        open_file
    }
}

impl HistoryState {
    fn matches(&self, request: Option<u64>) -> bool {
        matches!(self, Self::Requested { id, .. } if request == Some(*id))
    }
}

fn message_view(ui: &mut Ui, message: &ChatMessage, model: &ChatModel, connected: bool, cache: &mut Option<RenderedMessage>) -> Option<FileOpenRequest> {
    let mut open_file = None;
    let role = match message.role {
        Role::User => "You",
        Role::Assistant => agent_short(model.backend),
        Role::System => "System",
    };
    let background = if message.role == Role::User { style::SURFACE_RAISED } else { style::SURFACE };
    egui::Frame::new().fill(background).corner_radius(10).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(role).small().strong().color(style::TEXT_SECONDARY));
        if !message.thinking.is_empty() {
            let title = if connected && message.streaming && message.text.is_empty() { "Thinking…" } else { "Thinking" };
            egui::CollapsingHeader::new(title).id_salt("thinking").show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(&message.thinking).color(style::TEXT_SECONDARY)).wrap());
            });
        }
        if !message.tool_calls.is_empty() {
            let tree = tool_tree(&message.tool_calls);
            for &index in &tree[message.tool_calls.len()] {
                show_tool(ui, &message.tool_calls, &tree, index);
            }
        }
        if !message.text.is_empty() {
            if message.role == Role::Assistant {
                let highlight = !message.streaming;
                if cache.as_ref().is_none_or(|c| c.bytes != message.text.len() || c.highlight != highlight) {
                    *cache = Some(RenderedMessage { bytes: message.text.len(), highlight, blocks: markdown::parse(&message.text, highlight) });
                }
                if let Some(cache) = cache {
                    markdown::show(ui, &cache.blocks);
                }
            } else {
                ui.add(egui::Label::new(&message.text).wrap());
            }
        }
        if message.role == Role::Assistant {
            let calls: Vec<orbit_core::files::ToolCall<'_>> = message
                .tool_calls
                .iter()
                .map(|tc| orbit_core::files::ToolCall {
                    title: &tc.title,
                    input: tc.input.as_deref().unwrap_or(""),
                    output: tc.output.as_deref().unwrap_or(""),
                })
                .collect();
            let touched = orbit_core::files::extract(&calls, &message.text);
            if !touched.is_empty() {
                ui.add_space(6.0);
                for f in touched {
                    egui::Frame::new()
                        .fill(style::SURFACE_RAISED)
                        .stroke(egui::Stroke::new(1.0, style::BORDER))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                let badge_col = match f.action {
                                    "Written" | "Edited" => style::SUCCESS,
                                    "Read" => style::INFO,
                                    _ => style::TEXT_SECONDARY,
                                };
                                ui.label(RichText::new(f.action).size(10.5).strong().color(badge_col));
                                if ui.link(RichText::new(&f.name).size(12.5).strong()).on_hover_text(format!("Open {} in default app", f.path)).clicked() {
                                    open_file = Some(FileOpenRequest { path: f.path.clone(), mode: FileOpenMode::Default });
                                }
                                if f.added > 0 {
                                    ui.label(RichText::new(format!("+{}", f.added)).size(11.0).monospace().color(style::SUCCESS));
                                }
                                if f.removed > 0 {
                                    ui.label(RichText::new(format!("-{}", f.removed)).size(11.0).monospace().color(style::DANGER));
                                }
                                if ui.small_button("Visual").on_hover_text(format!("Open {} in Visual editor", f.name)).clicked() {
                                    open_file = Some(FileOpenRequest { path: f.path.clone(), mode: FileOpenMode::Visual });
                                }
                                if ui.small_button("TUI").on_hover_text(format!("Open {} in TUI editor", f.name)).clicked() {
                                    open_file = Some(FileOpenRequest { path: f.path.clone(), mode: FileOpenMode::Tui });
                                }
                            });
                            ui.add(egui::Label::new(RichText::new(&f.path).size(10.5).monospace().color(style::TEXT_MUTED)).truncate());
                        });
                }
            }
        }
        if connected && message.streaming {
            ui.horizontal(|ui| {
                ui.spinner();
                let status = if message.phase.as_deref() == Some("launching") && message.text.is_empty() {
                    "Launching…"
                } else if message.text.is_empty() && message.tool_calls.is_empty() {
                    "Thinking…"
                } else {
                    "Responding…"
                };
                ui.label(RichText::new(status).small().color(style::TEXT_MUTED));
            });
        }
        if let Some(error) = &message.error {
            ui.label(RichText::new(error).color(style::DANGER));
        }
    });
    open_file
}

fn tool_tree(calls: &[ToolCallItem]) -> Vec<Vec<usize>> {
    let by_id: HashMap<_, _> = calls.iter().enumerate().map(|(i, tool)| (tool.id.as_str(), i)).collect();
    let parents: Vec<_> = calls.iter().map(|tool| tool.parent_id.as_deref().and_then(|id| by_id.get(id).copied())).collect();
    let root = calls.len();
    let mut tree = vec![Vec::new(); root + 1];
    for (index, &parent) in parents.iter().enumerate() {
        // Missing parents and malformed cycles remain visible. Cap indentation on narrow screens.
        let mut next = parent;
        for _ in 0..8 {
            match next {
                Some(i) if i != index => next = parents[i],
                _ => break,
            }
        }
        let parent = if next.is_none() { parent.unwrap_or(root) } else { root };
        tree[parent].push(index);
    }
    tree
}

fn show_tool(ui: &mut Ui, calls: &[ToolCallItem], tree: &[Vec<usize>], index: usize) {
    let tool = &calls[index];
    let display_title = if tool.title.is_empty() { "Tool call" } else { &tool.title };
    let colour = match tool.status {
        ToolStatus::Pending => style::TEXT_MUTED,
        ToolStatus::InProgress => style::INFO,
        ToolStatus::Completed => style::SUCCESS,
        ToolStatus::Failed => style::DANGER,
    };
    let title = RichText::new(format!("{} · {}", display_title, status_label(tool.status))).color(colour);
    let children = &tree[index];
    if tool.input.is_none() && tool.output.is_none() && tool.agent_text.is_none() && children.is_empty() {
        ui.label(title);
        return;
    }
    egui::CollapsingHeader::new(title).id_salt(("tool", index)).default_open(!children.is_empty()).show(ui, |ui| {
        if let Some(text) = &tool.agent_text {
            ui.add(egui::Label::new(text).wrap());
        }
        for (name, value) in [("Input", &tool.input), ("Output", &tool.output)] {
            if let Some(value) = value {
                egui::CollapsingHeader::new(name).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(value).monospace()).wrap());
                });
            }
        }
        for &child in children {
            show_tool(ui, calls, tree, child);
        }
    });
}

fn status_label(status: ToolStatus) -> &'static str {
    match status {
        ToolStatus::Pending => "Pending",
        ToolStatus::InProgress => "Running",
        ToolStatus::Completed => "Done",
        ToolStatus::Failed => "Failed",
    }
}

fn usage_pill(ui: &mut Ui, usage: &Usage) {
    let input = usage.input_tokens;
    let output = usage.output_tokens;
    let label = format!("Usage · {input} in / {output} out");
    ui.menu_button(RichText::new(label).small(), |ui| {
        ui.label(format!("Input tokens: {input}"));
        ui.label(format!("Output tokens: {output}"));
        if let Some(cached) = usage.cache_read_tokens {
            ui.label(format!("Cached input: {cached}"));
        }
        if let Some(context) = usage.context_window {
            ui.label(format!("Context window: {context}"));
        }
        if let Some(speed) = usage.tokens_per_sec.filter(|v| v.is_finite()) {
            ui.label(format!("{speed:.1} tokens/s"));
        }
        if usage.turns > 0 {
            ui.label(format!("Session total: {} in / {} out", usage.total_input_tokens, usage.total_output_tokens));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbit_proto::AcpUpdate;

    #[test]
    fn history_replaces_overlapping_deltas_and_resumes_the_same_reply() {
        let session = SessionMeta { id: "claude-current".into(), ..Default::default() };
        let mut chat = Chat {
            model: Some(ChatModel::new(&session.id)),
            history: HistoryState::Requested { id: 2, started: Instant::now() },
            ..Default::default()
        };
        let history = |id, text: &str| ClientEvent::Event {
            req_id: Some(id),
            event: ServerEvent::History {
                session_id: session.id.clone(),
                streaming: Some(true),
                updates: vec![AcpUpdate::UserMessage { text: "question".into() }, AcpUpdate::AgentChunk { text: text.into() }],
            },
        };
        let delta = |id: &str, text: &str| ClientEvent::Event {
            req_id: None,
            event: ServerEvent::Update { session_id: id.into(), update: AcpUpdate::AgentChunk { text: text.into() } },
        };
        let ctx = egui::Context::default();
        let connection = Connection::default();
        chat.sync(&connection, Some(&session), &[history(1, "stale")], &ctx);
        assert!(!chat.has_messages());
        chat.sync(
            &connection,
            Some(&session),
            &[delta(&session.id, "before "), history(2, "before "), delta("claude-other", "foreign"), delta(&session.id, "after")],
            &ctx,
        );
        let model = chat.model.as_ref().unwrap();
        assert!(model.streaming);
        assert_eq!(model.messages.len(), 2);
        assert_eq!(model.messages[1].text, "before after");
        chat.sync(&connection, None, &[], &ctx);
        assert!(!chat.has_messages());
    }
}
