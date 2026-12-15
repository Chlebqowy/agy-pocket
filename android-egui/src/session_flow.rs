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

    /// Folds the host's flow messages: the result toast of a request and the paused state.
    pub(crate) fn flow_ingest(&mut self, events: &[ClientEvent]) {
        for event in events {
            let ClientEvent::Event { event: ServerEvent::Other { kind, value }, .. } = event else { continue };
            if kind != "flow:result" {
                continue;
            }
            let message = value.get("message").and_then(|m| m.as_str()).unwrap_or_default();
            if !message.is_empty() {
                self.toast(message.to_owned());
            }
        }
    }
}
