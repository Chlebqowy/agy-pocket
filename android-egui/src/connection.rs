//! The connection to the active bridge target (PLAN A1): an [`orbit_proto::BridgeClient`]
//! plus what the UI needs to show about it (status chip, error text, the `bridge:hello`
//! snapshot, the session list).
//!
//! Like the web client (`web/src/api/bridgeClient.ts`): connecting to this phone's own bridge
//! first asks Termux to start it (`start-bridge.sh --keep-alive`; harmless when it already
//! runs), and the chip says "Starting · Termux" until it answers. The client reconnects by
//! itself every few seconds.

use crate::platform;
use crate::settings::{BridgeTarget, TargetKind};
use orbit_proto::event::Hello;
use orbit_proto::{BridgeClient, ClientEvent, ConnState, ServerEvent, SessionMeta, Target};
use std::time::{Duration, Instant};

/// What the status chip shows (web `statusChip`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    StartingTermux,
    Connecting,
    Connected,
    Offline,
}

/// How long "Starting · Termux" may show before it counts as offline.
const TERMUX_START_GRACE: Duration = Duration::from_secs(15);

#[derive(Default)]
pub struct Connection {
    client: Option<BridgeClient>,
    /// The target the client was made for (id, where, how to describe it in errors).
    key: Option<(String, Target)>,
    url: String,
    kind: Option<TargetKind>,
    state: Option<ConnState>,
    pub hello: Option<Hello>,
    pub sessions: Vec<SessionMeta>,
    termux_sent: Option<Instant>,
    /// Why the last attempt failed; cleared on connect. Kept while the client retries.
    last_error: Option<String>,
}

impl Connection {
    /// Connects to `target` unless already connected (or connecting) to exactly that.
    pub fn ensure(&mut self, target: &BridgeTarget, ctx: &egui::Context) {
        let key = (target.id.clone(), target.ws_target());
        if self.key.as_ref() != Some(&key) {
            self.connect(target, ctx);
        }
    }

    /// Drops any connection and connects to `target` now (Retry, target switch).
    pub fn connect(&mut self, target: &BridgeTarget, ctx: &egui::Context) {
        let termux_sent = target.is_this_phone() && platform::can_start_termux() && platform::start_termux_bridge(false);
        self.connect_socket(target, ctx, termux_sent);
    }

    fn connect_socket(&mut self, target: &BridgeTarget, ctx: &egui::Context, termux_sent: bool) {
        let key = (target.id.clone(), target.ws_target());
        let target_changed = self.key.as_ref() != Some(&key);
        self.client = None; // closes the old socket
        if target_changed {
            self.hello = None;
            self.sessions.clear();
        }
        self.state = Some(ConnState::Connecting);
        self.last_error = None;
        self.termux_sent = termux_sent.then(Instant::now);
        let wake_ctx = ctx.clone();
        self.client = Some(BridgeClient::connect(key.1.clone(), move || wake_ctx.request_repaint()));
        self.key = Some(key);
        self.url = target.url.clone();
        self.kind = Some(target.kind);
    }

    /// Starts (or restarts) the Termux bridge and reconnects shortly after.
    pub fn start_termux(&mut self, target: &BridgeTarget, ctx: &egui::Context, restart: bool) -> bool {
        let sent = platform::start_termux_bridge(restart);
        if sent {
            self.connect_socket(target, ctx, true);
        }
        sent
    }

    /// Takes what arrived: updates the state, hello and sessions; returns the server events
    /// for the rest of the app.
    pub fn poll(&mut self, ctx: &egui::Context) -> Vec<ServerEvent> {
        let Some(client) = &self.client else { return Vec::new() };
        let mut out = Vec::new();
        for ev in client.poll() {
            match ev {
                ClientEvent::State(s) => {
                    match &s {
                        ConnState::Connected => {
                            self.last_error = None;
                            self.termux_sent = None;
                        }
                        ConnState::Disconnected { error } => self.last_error = Some(error.clone()),
                        ConnState::Connecting => {}
                    }
                    self.state = Some(s);
                }
                ClientEvent::Event { event, .. } => {
                    match &event {
                        ServerEvent::Hello(h) => {
                            self.sessions = h.sessions.clone();
                            self.hello = Some((**h).clone());
                        }
                        ServerEvent::Sessions(list) => self.sessions = list.clone(),
                        ServerEvent::SessionCreated(s) if !self.sessions.iter().any(|x| x.id == s.id) => self.sessions.push(s.clone()),
                        _ => {}
                    }
                    out.push(event);
                }
                ClientEvent::SendFailed { .. } => {}
            }
        }
        // "Starting · Termux" ends on its own: repaint when the grace period runs out.
        if let Some(t) = self.termux_sent
            && self.status() == Status::StartingTermux
        {
            ctx.request_repaint_after(TERMUX_START_GRACE.saturating_sub(t.elapsed()) + Duration::from_millis(50));
        }
        out
    }

    pub fn status(&self) -> Status {
        match &self.state {
            Some(ConnState::Connected) => Status::Connected,
            None => Status::Offline,
            Some(s) => {
                if self.termux_sent.is_some_and(|t| t.elapsed() < TERMUX_START_GRACE) {
                    Status::StartingTermux
                } else if matches!(s, ConnState::Connecting) && self.last_error.is_none() {
                    Status::Connecting
                } else {
                    Status::Offline
                }
            }
        }
    }

    /// Why the connection is down, in words (web `bridgeClient` `onclose`), plus the raw error.
    pub fn error_text(&self) -> Option<(String, String)> {
        if self.status() == Status::Connected {
            return None;
        }
        let raw = self.last_error.clone()?;
        let text = if raw.contains("401") || raw.contains("403") {
            format!("The bridge at {} refused the auth token. Check the token in Bridges.", self.url)
        } else {
            let which = if self.kind == Some(TargetKind::Phone) { "the Termux bridge" } else { "the PC bridge (start-pc.ps1)" };
            format!("Could not reach the bridge at {}. Check that {which} is running.", self.url)
        };
        Some((text, raw))
    }

    pub fn send(&self, msg: serde_json::Value) -> Option<u64> {
        self.client.as_ref().map(|c| c.send(msg))
    }
}
