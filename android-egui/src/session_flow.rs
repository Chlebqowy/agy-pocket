//! Pause and unpause of all work (`/pause`, `/unpause`, Alt+Z), the app side of
//! `bridge/session-flow.mjs`. The work happens on the host, so it also holds with the app closed.
//! A host that doesn't list the `flow` feature in its hello (an older bridge, Acrux) gets a plain toast.

use naron_proto::{ClientEvent, ServerEvent, request};

use super::NaronApp;

/// What the toast says when the host lacks the `flow` feature.
const UNSUPPORTED: &str = "This host doesn't support it; update the bridge";

impl NaronApp {
    /// The host runs `bridge/session-flow.mjs`.
    pub(crate) fn flow_supported(&self) -> bool {
        self.conn.hello.as_ref().is_some_and(|hello| hello.features.iter().any(|f| f == "flow"))
    }

    /// Sends `message` to a host that supports the flow, else toasts why it can't.
    pub(crate) fn flow_send(&mut self, message: serde_json::Value) -> bool {
        if !self.flow_supported() {
            self.toast(UNSUPPORTED);
            return false;
        }
        if self.conn.send(message).is_none() {
            self.toast("Could not reach the bridge");
            return false;
        }
        true
    }

    /// `/pause`: halts every session's work on the host and saves a handoff for each.
    pub(crate) fn flow_pause(&mut self) {
        let active = self.active_session.clone();
        self.flow_send(request::flow_pause(active.as_deref()));
    }

    /// `/unpause`: sends each paused session its pickup prompt.
    pub(crate) fn flow_unpause(&mut self) {
        self.flow_send(request::flow_unpause());
    }

    /// Alt+Z: resumes when work is paused, else pauses.
    pub(crate) fn flow_toggle_pause(&mut self) {
        if self.conn.hello.as_ref().is_some_and(|hello| hello.flow_paused) {
            self.flow_unpause();
        } else {
            self.flow_pause();
        }
    }

    /// `/continue`: opens the agent's latest session, in the current folder when it has one there
    /// (Acrux: continues the most recent session of the backend).
    pub(crate) fn flow_continue(&mut self) {
        let agent = self.settings.agent;
        let cwd = self.current_cwd();
        let latest = |here: bool| {
            self.conn
                .sessions
                .iter()
                .filter(|s| s.backend() == agent && (!here || s.cwd == cwd))
                .max_by(|a, b| a.updated_at.total_cmp(&b.updated_at))
                .map(|s| (s.id.clone(), crate::drawer::session_title(s).to_owned()))
        };
        match latest(true).or_else(|| latest(false)) {
            Some((id, _)) if self.active_session.as_deref() == Some(id.as_str()) => self.toast("Already on the latest session"),
            Some((id, title)) => {
                self.select_session(&id);
                self.toast(format!("Continued session: {title}"));
            }
            None => self.toast("No earlier session to continue"),
        }
    }

    /// `/resend` (Alt+Enter): the messages the agent never saw go out again, as one prompt.
    pub(crate) fn flow_resend(&mut self) {
        match self.active_session.clone() {
            Some(id) => {
                self.flow_send(request::flow_resend(&id));
            }
            None => self.toast("No unseen messages to send"),
        }
    }

    /// `/rollover`: a handoff, a fresh session, and its pickup, all on the host.
    pub(crate) fn flow_rollover(&mut self) {
        let Some(id) = self.active_session.clone() else {
            self.toast("Select a session first");
            return;
        };
        if self.flow_send(request::flow_rollover(&id)) {
            self.toast("Rollover: writing the handoff…");
        }
    }

    /// Settings > Conversation UI > Autoresume: the host keeps it. Quietly nothing on a host without the flow.
    pub(crate) fn flow_set_autoresume(&mut self, on: bool) {
        if self.flow_supported() {
            self.conn.send(request::flow_options(on));
        }
    }

    /// Each frame: the session on screen is read. Its unread mark goes, and a host that keeps the marks
    /// (`flow` feature) is told, so the mark is gone from other clients and when the app opens again.
    pub(crate) fn flow_mark_viewed(&mut self) {
        if !crate::platform::is_foreground() {
            return;
        }
        let Some(id) = self.active_session.clone() else { return };
        if crate::notify::clear_unread(&id) && self.flow_supported() {
            self.conn.send(request::session_seen(&id));
        }
    }

    /// Folds the host's flow messages: the result toast of a request and the paused state.
    pub(crate) fn flow_ingest(&mut self, events: &[ClientEvent]) {
        for event in events {
            // On connecting, the host is told the app's setting when it differs.
            if let ClientEvent::Event { event: ServerEvent::Hello(hello), .. } = event
                && hello.features.iter().any(|f| f == "flow")
                && hello.flow_autoresume != self.settings.autoresume
            {
                self.conn.send(request::flow_options(self.settings.autoresume));
            }
            if let ClientEvent::Event { event: ServerEvent::Other { kind, .. }, .. } = event
                && kind == "flow:resumed"
            {
                self.toast("Continuing the turn an interruption cut off");
            }
            let ClientEvent::Event { event: ServerEvent::Other { kind, value }, .. } = event else { continue };
            if kind != "flow:result" {
                continue;
            }
            let message = value.get("message").and_then(|m| m.as_str()).unwrap_or_default();
            if !message.is_empty() {
                self.toast(message.to_owned());
            }
            // A rollover moves the user on only if they are still looking at the session it left.
            let id = |key: &str| value.get(key).and_then(|v| v.as_str()).map(str::to_owned);
            if let (Some(from), Some(to)) = (id("sessionId"), id("newSessionId"))
                && self.active_session.as_deref() == Some(from.as_str())
            {
                self.select_session(&to);
            }
        }
    }
}
