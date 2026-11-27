//! Orbit Native: Orbit's Rust-drawn Android UI (egui), replacing the WebView app screen by
//! screen (`PLAN-egui-android.md`). So far (A1): the backdrop, the top bar with the bridge
//! status chip and agent chip, the connection to the active bridge (Termux auto-start on this
//! phone), the sessions drawer, and the Bridges sheet (targets, tokens, pairing, Termux).
//!
//! Android: `EguiActivity` (GameActivity) loads `liborbit_egui.so` and calls [`android_main`].
//! Desktop: `cargo run` opens the same UI in a window (quick checks without a phone).

pub mod backdrop;
mod chat;
mod composer;
pub mod connection;
mod drawer;
mod markdown;
mod permissions;
pub mod platform;
pub mod settings;
pub mod style;
pub mod text_field;

use backdrop::{Agent, Backdrop};
use composer::{ComposerAction, ComposerProps, ComposerState};
use connection::{Connection, Status};
use egui::{Color32, Rect, RichText, TextureHandle, TextureOptions, pos2, vec2};
use orbit_core::{color::Rgb, decor};
use orbit_proto::{Backend, ClientEvent, ServerEvent, request};
use settings::{Settings, TargetKind};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use style::{ButtonKind, Chip, Icon, Palette, alpha, button, card, field_box, field_label, pill};
use text_field::{FieldKind, TextFieldOptions, text_field};

/// Full = decorations move (blobs drift); Fast = everything parked, repaint only on input or
/// while a colour transition runs. Same meaning as `<html data-effects>` in the web UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effects {
    Full,
    Fast,
}

/// The command that lets other apps run Termux commands (web `TERMUX_ALLOW_CMD`).
const TERMUX_ALLOW_CMD: &str = "mkdir -p ~/.termux && echo 'allow-external-apps = true' >> ~/.termux/termux.properties && termux-reload-settings";

fn agent_of(b: Backend) -> Agent {
    match b {
        Backend::Agy => Agent::Agy,
        Backend::Claude => Agent::Claude,
        Backend::Codex => Agent::Codex,
        Backend::Local => Agent::Local,
    }
}

/// Short name on the agent chip (`agents.tsx` `short`).
fn agent_short(b: Backend) -> &'static str {
    match b {
        Backend::Agy => "agy",
        Backend::Claude => "Claude",
        Backend::Codex => "Codex",
        Backend::Local => "Local",
    }
}

/// The next agent on the chip (web `nextAgent`): Local only on PC bridges.
fn next_agent(b: Backend, kind: TargetKind) -> Backend {
    let list: &[Backend] = if kind == TargetKind::Pc { &Backend::ALL } else { &Backend::ALL[..3] };
    let i = list.iter().position(|x| *x == b).map_or(0, |i| i + 1);
    list[i % list.len()]
}

/// The Bridges sheet (web Settings → Bridges, opened from the status chip).
struct Sheet {
    /// Which target the fields edit (not necessarily the active one).
    editing: String,
    pair: String,
    error: String,
}

/// A short message at the bottom (web `showToast`).
struct Toast {
    text: String,
    until: Instant,
}

pub struct OrbitApp {
    started: Instant,
    settings: Settings,
    /// Where settings are saved; `None` = not persisted (screenshots, tests).
    store: Option<PathBuf>,
    dirty_since: Option<Instant>,
    conn: Connection,
    active_session: Option<String>,
    chat: chat::Chat,
    composer: ComposerState,
    permissions: permissions::PermissionState,
    pending_prompt: Option<(Backend, String)>,
    pending_prompt_req: Option<u64>,
    pending_cmd: Option<(u64, usize)>,
    drawer_open: bool,
    drawer: drawer::DrawerState,
    backdrop: Backdrop,
    /// Menu-blob tile (`orbit_core::decor::render_blobs`) and the agent-1 colour it was drawn for.
    blobs: Option<(TextureHandle, Color32)>,
    blob_buf: Vec<u8>,
    sheet: Option<Sheet>,
    toast: Option<Toast>,
    /// Termux RUN_COMMAND permission, re-checked every few seconds while it matters.
    termux_permission: Option<(bool, Instant)>,
    /// Frame-to-frame intervals (seconds) for the fps log.
    frame_dts: VecDeque<f32>,
    last_frame: Option<Instant>,
    frames_since_log: u32,
}

/// The safe content area in points: the screen minus the host's insets (system bars, cutout,
/// soft keyboard; see `platform`). The backdrop still fills the whole screen. Not an
/// `egui::Margin`: its fields are `i8` and a keyboard inset is taller than 127 pt.
fn safe_area(ctx: &egui::Context, screen: Rect) -> Rect {
    let ppp = ctx.pixels_per_point();
    let [l, t, r, b] = platform::insets_px().map(|v| v / ppp);
    let safe = Rect::from_min_max(pos2(screen.min.x + l, screen.min.y + t), pos2(screen.max.x - r, screen.max.y - b));
    if safe.width() < 100.0 || safe.height() < 100.0 { screen } else { safe }
}

impl OrbitApp {
    /// The app with the user's saved settings.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let store = platform::data_dir();
        let settings = store.as_deref().map(Settings::load).unwrap_or_default();
        Self::with_settings(cc, settings, store)
    }

    /// The app with given settings, saved to `store` when it changes (`None`: never saved).
    pub fn with_settings(cc: &eframe::CreationContext<'_>, settings: Settings, store: Option<PathBuf>) -> Self {
        platform::attach(&cc.egui_ctx);
        let mut backdrop = Backdrop::new(agent_of(settings.agent), settings.active().link());
        backdrop.set_follow_agent(settings.follow_agent, true);
        Self {
            started: Instant::now(),
            settings,
            store,
            dirty_since: None,
            conn: Connection::default(),
            active_session: None,
            chat: chat::Chat::default(),
            composer: ComposerState::default(),
            permissions: permissions::PermissionState::default(),
            pending_prompt: None,
            pending_prompt_req: None,
            pending_cmd: None,
            drawer_open: false,
            drawer: drawer::DrawerState::default(),
            backdrop,
            blobs: None,
            blob_buf: Vec::new(),
            sheet: None,
            toast: None,
            termux_permission: None,
            frame_dts: VecDeque::new(),
            last_frame: None,
            frames_since_log: 0,
        }
    }

    fn effects(&self) -> Effects {
        self.settings.effects()
    }

    fn mark_dirty(&mut self) {
        self.dirty_since.get_or_insert_with(Instant::now);
    }

    /// Saves settings ~0.4 s after the last change (text fields change on every key).
    fn save_if_due(&mut self, ctx: &egui::Context, force: bool) {
        let Some(since) = self.dirty_since else { return };
        let wait = Duration::from_millis(400);
        if force || since.elapsed() >= wait {
            self.dirty_since = None;
            if let Some(dir) = &self.store
                && let Err(e) = self.settings.save(dir)
            {
                log::warn!("saving settings: {e}");
            }
        } else {
            ctx.request_repaint_after(wait - since.elapsed());
        }
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), until: Instant::now() + Duration::from_millis(2600) });
    }

    fn termux_permission(&mut self) -> bool {
        match self.termux_permission {
            Some((ok, at)) if at.elapsed() < Duration::from_secs(3) => ok,
            _ => {
                let ok = platform::has_termux_permission();
                self.termux_permission = Some((ok, Instant::now()));
                ok
            }
        }
    }

    /// Records the frame interval; returns it (seconds) for the springs.
    fn note_frame(&mut self) -> f32 {
        let now = Instant::now();
        let dt = self.last_frame.map(|p| (now - p).as_secs_f32()).unwrap_or(0.0);
        if self.last_frame.is_some() {
            self.frame_dts.push_back(dt);
            while self.frame_dts.len() > 120 {
                self.frame_dts.pop_front();
            }
            // fps log for measurements (`adb logcat -s orbit-egui`), about every 2 s when animating
            self.frames_since_log += 1;
            if self.frames_since_log >= 120 {
                self.frames_since_log = 0;
                let (fps, worst) = self.frame_stats();
                log::info!("fps {fps:.1} worst {worst:.1} ms effects {:?}", self.effects());
            }
        }
        self.last_frame = Some(now);
        dt
    }

    /// (average fps, worst frame in ms) over the last ~120 frames.
    fn frame_stats(&self) -> (f32, f32) {
        if self.frame_dts.is_empty() {
            return (0.0, 0.0);
        }
        let sum: f32 = self.frame_dts.iter().sum();
        let worst = self.frame_dts.iter().copied().fold(0.0, f32::max);
        (self.frame_dts.len() as f32 / sum, worst * 1000.0)
    }

    /// The blob tile in the current (animated) agent colours; redrawn only when they change.
    fn blob_texture(&mut self, ctx: &egui::Context) -> egui::TextureId {
        let key = self.backdrop.token(0);
        if let Some((tex, k)) = &self.blobs
            && *k == key
        {
            return tex.id();
        }
        let rgb = |c: Color32| Rgb(c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
        let agent = [0, 1, 2].map(|i| rgb(self.backdrop.token(i)));
        decor::render_blobs(96, 96, agent, [0.50, 0.42, 0.28], &mut self.blob_buf);
        let image = egui::ColorImage::from_rgba_unmultiplied([96, 96], &self.blob_buf);
        match &mut self.blobs {
            Some((tex, k)) => {
                tex.set(image, TextureOptions::LINEAR);
                *k = key;
            }
            None => self.blobs = Some((ctx.load_texture("orbit-blobs", image, TextureOptions::LINEAR), key)),
        }
        self.blobs.as_ref().map(|(t, _)| t.id()).unwrap_or_default()
    }

    /// A glass panel with the menu blobs drifting under its content (`fx-drift`, 13 s
    /// alternate) in Full mode, parked in Fast mode.
    fn draw_sidebar_blobs(&mut self, ui: &egui::Ui, r: Rect) {
        let tex = self.blob_texture(ui.ctx());
        let t = match self.effects() {
            Effects::Full => self.started.elapsed().as_secs_f32(),
            Effects::Fast => 0.0,
        };
        // ease-in-out alternate over 13 s through three keyframes (as fx-drift)
        let phase = (t / 13.0) % 2.0;
        let p = if phase < 1.0 { phase } else { 2.0 - phase };
        let p = p * p * (3.0 - 2.0 * p);
        let (dx, dy, s) = if p < 0.5 {
            let k = p * 2.0;
            (0.08 + (-0.06 - 0.08) * k, 0.06 + (0.02 - 0.06) * k, 1.0 + 0.06 * k)
        } else {
            let k = (p - 0.5) * 2.0;
            (-0.06 + (0.02 + 0.06) * k, 0.02 + (-0.08 - 0.02) * k, 1.06 - 0.06 * k)
        };
        // Oversized tile (170%) centred on the panel, then the drift transform. Instead of
        // clipping, show only the part of the tile under the panel (UV crop).
        let tile = Rect::from_center_size(r.center() + vec2(dx * r.width() * 1.7, dy * r.height() * 1.7), r.size() * 1.7 * s);
        let uv = |p: egui::Pos2| pos2((p.x - tile.min.x) / tile.width(), (p.y - tile.min.y) / tile.height());
        let mut mesh = egui::Mesh::with_texture(tex);
        mesh.add_rect_with_uv(r, Rect::from_min_max(uv(r.min), uv(r.max)), Color32::WHITE);
        ui.painter().add(egui::Shape::mesh(mesh));
    }
}

impl eframe::App for OrbitApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dt = self.note_frame();

        // Connection: events in, and (re)connect unless the user is editing targets.
        if self.sheet.is_none() {
            self.conn.ensure(self.settings.active(), &ctx);
        }
        let events = self.conn.poll(&ctx);
        self.handle_session_result();
        self.handle_composer_events(&events);
        let selected = self.active_session.as_ref().and_then(|id| self.conn.sessions.iter().find(|session| &session.id == id));
        if selected.is_none() {
            self.active_session = None;
        }
        self.chat.sync(&self.conn, selected, &events, &ctx);

        // Colours follow the agent and the target (Fast: snap).
        let snap = self.effects() == Effects::Fast;
        self.backdrop.set(agent_of(self.settings.agent), self.settings.active().link(), snap);
        if self.backdrop.follow_agent() != self.settings.follow_agent {
            self.backdrop.set_follow_agent(self.settings.follow_agent, snap);
        }
        let moving = self.backdrop.step(dt);
        let screen = ctx.content_rect();
        self.backdrop.paint(&ctx, &ctx.layer_painter(egui::LayerId::background()), screen);
        if moving || self.effects() == Effects::Full {
            ctx.request_repaint();
        }
        let pal = Palette::from_tokens(|i| self.backdrop.token(i));
        style::apply_visuals(&ctx, &pal, false);
        let safe = safe_area(&ctx, screen);

        // Back dismisses the open overlay (E2 finishes Back for the rest of the app).
        if ctx.input(|i| i.key_pressed(egui::Key::BrowserBack) || i.key_pressed(egui::Key::Escape)) {
            if self.composer.has_popup() {
                self.composer.close_popups();
            } else if self.sheet.is_some() {
                self.close_sheet(&ctx);
            } else {
                self.dismiss_drawer();
            }
        }

        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            let bar = self.top_bar(ui, screen, safe, &pal);
            let body = Rect::from_min_max(pos2(safe.left() + 12.0, bar.bottom() + 8.0), pos2(safe.right() - 12.0, safe.bottom() - 8.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| self.body(ui, &pal));
        });
        if self.sheet.is_some() {
            self.bridges_sheet(&ctx, screen, safe, &pal);
        } else if self.drawer_open {
            self.sessions_drawer(&ctx, screen, safe, &pal);
        }
        self.paint_toast(&ctx, safe, &pal);
        text_field::end_frame(&ctx);
        self.save_if_due(&ctx, false);
    }
}

impl OrbitApp {
    fn open_sheet(&mut self) {
        self.dismiss_drawer();
        self.sheet = Some(Sheet { editing: self.settings.active_target.clone(), pair: String::new(), error: String::new() });
    }

    fn close_sheet(&mut self, ctx: &egui::Context) {
        self.sheet = None;
        self.save_if_due(ctx, true);
        // a changed URL/token of the active target reconnects in the next frame (`ensure`)
    }

    /// The top bar (`.topbar`): glass, gradient hairline, menu, Orbit mark, title, chips.
    /// Returns its rectangle.
    fn top_bar(&mut self, ui: &mut egui::Ui, screen: Rect, safe: Rect, pal: &Palette) -> Rect {
        let height = 64.0;
        let bar = Rect::from_min_max(screen.min, pos2(screen.right(), safe.top() + height));
        let painter = ui.painter().clone();
        painter.rect_filled(bar, 0.0, pal.glass());
        // gradient hairline under the bar (--agent-grad at 70 %; flows while streaming in Full mode)
        let busy = self.chat.is_streaming() && self.effects() == Effects::Full;
        let line_h = if busy { 2.0 } else { 1.0 };
        let line = Rect::from_min_max(pos2(bar.left(), bar.bottom() - line_h), bar.right_bottom());
        let mut mesh = egui::Mesh::default();
        let (a, b) = if busy {
            let phase = (self.started.elapsed().as_secs_f32() * 1.4).sin() * 0.5 + 0.5;
            (style::lerp(pal.agent[0], pal.agent[2], phase), style::lerp(pal.agent[1], pal.agent[0], phase))
        } else {
            (alpha(pal.agent[0], 0.7), alpha(pal.agent[1], 0.7))
        };
        mesh.colored_vertex(line.left_top(), a);
        mesh.colored_vertex(line.right_top(), b);
        mesh.colored_vertex(line.right_bottom(), b);
        mesh.colored_vertex(line.left_bottom(), a);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(mesh));

        let inner = Rect::from_min_max(pos2(safe.left() + 12.0, safe.top() + 8.0), pos2(safe.right() - 12.0, bar.bottom() - 8.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
            let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), egui::Sense::click());
            if resp.is_pointer_button_down_on() {
                ui.painter().rect_filled(r, 10.0, style::SURFACE_RAISED);
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Open navigation"));
            style::paint_icon(ui.painter(), Icon::Menu, r.center(), 18.0, style::TEXT_SECONDARY);
            if resp.on_hover_text("Open navigation").clicked() {
                self.drawer_open = true;
            }
            let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), egui::Sense::hover());
            style::paint_orbit_mark(ui.painter(), r.center(), 30.0, pal);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                let title = self.active_session.as_ref().and_then(|id| self.conn.sessions.iter().find(|session| &session.id == id));
                let title = title.map_or("New session", drawer::session_title);
                ui.add(egui::Label::new(RichText::new(title).size(16.0).strong().color(style::TEXT)).truncate());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                    self.status_chip(ui, pal);
                    self.agent_chip(ui, pal);
                });
            });
        });
        bar
    }

    fn status_chip(&mut self, ui: &mut egui::Ui, _pal: &Palette) {
        let target = self.settings.active();
        let (state, label, fg) = match self.conn.status() {
            Status::Connected => ("Connected", target.label.as_str(), style::SUCCESS),
            Status::StartingTermux => ("Starting", "Termux", style::INFO),
            Status::Connecting => ("Connecting", target.label.as_str(), style::INFO),
            Status::Offline => ("Offline", target.label.as_str(), style::DANGER),
        };
        let text = format!("{state} · {label}");
        let icon = if target.kind == TargetKind::Phone { Icon::Phone } else { Icon::Laptop };
        let max_width = (ui.available_width() - 76.0).clamp(80.0, 200.0);
        let chip = Chip { icon: Some(icon), dot: None, text: &text, fg, bg: alpha(fg, 0.14), border: alpha(fg, 0.3), max_width };
        if chip.show(ui).on_hover_text(format!("{state} · {label} (tap for Bridges)")).clicked() {
            self.open_sheet();
        }
    }

    fn agent_chip(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let b = self.settings.agent;
        let unavailable =
            self.conn.status() == Status::Connected && self.conn.hello.as_ref().is_some_and(|h| h.available.get(&b) == Some(&false));
        let fade = if unavailable { 0.55 } else { 1.0 };
        let chip = Chip {
            icon: None,
            dot: Some((pal.agent[0], pal.agent[1])),
            text: agent_short(b),
            fg: pal.ink.gamma_multiply(fade),
            bg: pal.soft(),
            border: pal.line(),
            max_width: 190.0,
        };
        let hint = if unavailable { format!("Agent: {} (unavailable here; tap to switch)", agent_short(b)) } else { format!("Agent: {} (tap to switch)", agent_short(b)) };
        if chip.show(ui).on_hover_text(hint).clicked() {
            self.settings.agent = next_agent(b, self.settings.active().kind);
            self.active_session = None;
            self.mark_dirty();
        }
    }

    /// Active conversation, empty chat, or connection status below the top bar, with the
    /// composer pinned to the bottom of the safe area.
    fn body(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let connected = self.conn.status() == Status::Connected;
        let show_native_fields = self.sheet.is_none() && !self.drawer_open;
        let mut composer_actions = Vec::new();
        let mut perm_action = None;

        egui::Panel::bottom("composer-panel")
            .frame(egui::Frame::NONE)
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.add_space(4.0);
                if connected
                    && let Some(perm) = self.chat.active_permission().cloned()
                {
                    perm_action = self.permissions.show(ui, pal, &perm);
                    ui.add_space(6.0);
                }
                let active = self.active_session.as_ref().and_then(|id| self.conn.sessions.iter().find(|s| &s.id == id));
                let agent = self.settings.agent;
                let unavailable = self.agent_unavailable(agent);
                let disabled_reason = match self.conn.status() {
                    Status::Connected if unavailable => Some("Agent needs setup on this bridge"),
                    Status::Connected => None,
                    Status::StartingTermux => Some("Starting Termux bridge…"),
                    Status::Connecting => Some("Connecting to bridge…"),
                    Status::Offline => Some("Connect to send a prompt…"),
                };
                let available_models = self.conn.models_for(agent, active);
                let props = ComposerProps {
                    disabled: !connected || unavailable,
                    disabled_reason,
                    is_streaming: self.chat.is_streaming(),
                    backend: agent,
                    agent_unavailable: unavailable,
                    session_mode: active.and_then(|s| s.mode.as_deref()),
                    session_effort: active.and_then(|s| s.effort.as_deref()),
                    session_model: active.and_then(|s| s.model.as_deref()),
                    available_models: &available_models,
                    usage: self.chat.usage(),
                    limits: self.conn.limits_for(agent),
                    show_native_fields,
                };
                composer_actions = self.composer.show(ui, pal, &props);
            });

        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            match self.conn.status() {
                Status::Connected => {
                    self.workspace_bar(ui, pal);
                    if self.chat.has_messages() || self.chat.needs_feedback() {
                        self.chat.show(ui, true);
                    } else {
                        self.empty_chat(ui, pal);
                    }
                }
                Status::StartingTermux => {
                    card(ui, pal, Some(style::INFO), |ui| {
                        banner_head(ui, Icon::Refresh, style::INFO, "Starting the Termux bridge…");
                        ui.label(RichText::new("Orbit asked Termux to start the bridge. The first start after a reboot takes a few seconds.").size(13.0).color(style::TEXT_SECONDARY));
                    });
                }
                Status::Connecting => {
                    let label = self.settings.active().label.clone();
                    card(ui, pal, Some(style::INFO), |ui| {
                        banner_head(ui, Icon::Refresh, style::INFO, &format!("Connecting to {label}…"));
                    });
                }
                Status::Offline => {
                    self.offline_banner(ui, pal);
                    if self.chat.has_messages() {
                        self.chat.show(ui, false);
                    }
                }
            }
        });

        let ctx = ui.ctx().clone();
        if let Some(action) = perm_action {
            self.handle_permission_action(action);
        }
        for action in composer_actions {
            self.handle_composer_action(action, &ctx);
        }
    }

    fn handle_permission_action(&mut self, action: permissions::PermissionAction) {
        match action {
            permissions::PermissionAction::Option { rpc_id, option_id, cancelled } => {
                self.chat.resolve_permission(&rpc_id);
                let msg = if cancelled {
                    request::permission_cancelled(&rpc_id, &option_id)
                } else {
                    request::permission(&rpc_id, &option_id)
                };
                self.conn.send(msg);
                self.toast(if cancelled || option_id.starts_with("reject") {
                    "Denied tool call".into()
                } else {
                    format!("Approved ({option_id})")
                });
            }
            permissions::PermissionAction::Answers { rpc_id, answers } => {
                self.chat.resolve_permission(&rpc_id);
                self.conn.send(request::answer_questions(&rpc_id, &answers));
                self.toast("Sent answers");
            }
            permissions::PermissionAction::Skip { rpc_id } => {
                self.chat.resolve_permission(&rpc_id);
                self.conn.send(request::skip_questions(&rpc_id));
                self.toast("Skipped question");
            }
        }
    }

    fn handle_composer_events(&mut self, events: &[ClientEvent]) {
        for ev in events {
            match ev {
                ClientEvent::Event { event, req_id } => {
                    if self.pending_prompt_req.is_some() && *req_id == self.pending_prompt_req {
                        match event {
                            ServerEvent::Error { message } => {
                                self.pending_prompt_req = None;
                                self.chat.fail_prompt(if message.is_empty() { "Prompt failed" } else { message });
                            }
                            ServerEvent::Other { kind, .. } if kind == "session:prompt_result" => {
                                self.pending_prompt_req = None;
                            }
                            _ => {}
                        }
                    }
                    if let Some((cmd_req, msg_idx)) = self.pending_cmd
                        && *req_id == Some(cmd_req)
                    {
                        self.pending_cmd = None;
                        match event {
                            ServerEvent::Other { value, .. } => {
                                let r = value.get("result").unwrap_or(value);
                                let stdout = r.get("stdout").and_then(|v| v.as_str()).unwrap_or("").trim();
                                let stderr = r.get("stderr").and_then(|v| v.as_str()).unwrap_or("").trim();
                                let exit = r.get("exitCode").and_then(|v| v.as_i64()).unwrap_or(0);
                                let ms = r.get("durationMs").and_then(|v| v.as_u64()).unwrap_or(0);
                                let out = [stdout, stderr].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
                                let body = if out.is_empty() {
                                    format!("*Completed with exit {exit} (no output) · {ms}ms*")
                                } else {
                                    format!("```text\n{out}\n```\n\n*Exit {exit} · {ms}ms*")
                                };
                                let err = (exit != 0).then(|| format!("Exit code {exit}"));
                                self.chat.finish_local_command(msg_idx, body, err);
                            }
                            ServerEvent::Error { message } => {
                                self.chat.finish_local_command(msg_idx, String::new(), Some(if message.is_empty() { "Command failed".into() } else { message.clone() }));
                            }
                            _ => {}
                        }
                    }
                    if let ServerEvent::Other { kind, value } = event
                        && kind == "session:cwd_updated"
                    {
                        if let Some(id) = value.get("session").and_then(|s| s.get("id")).and_then(|v| v.as_str()) {
                            self.active_session = Some(id.to_owned());
                        }
                        if let Some(cwd) = value.get("cwd").and_then(|v| v.as_str()) {
                            self.toast(format!("Changed directory to {cwd}"));
                        }
                    }
                }
                ClientEvent::SendFailed { req_id } => {
                    if self.pending_prompt_req == Some(*req_id) {
                        self.pending_prompt_req = None;
                        self.chat.fail_prompt("Could not send prompt to the bridge");
                    }
                    if let Some((cmd_req, msg_idx)) = self.pending_cmd
                        && cmd_req == *req_id
                    {
                        self.pending_cmd = None;
                        self.chat.finish_local_command(msg_idx, String::new(), Some("Could not send command".into()));
                    }
                }
                ClientEvent::State(orbit_proto::ConnState::Disconnected { .. }) => {
                    self.pending_prompt_req = None;
                    self.pending_prompt = None;
                }
                _ => {}
            }
        }
    }

    fn handle_composer_action(&mut self, action: ComposerAction, ctx: &egui::Context) {
        match action {
            ComposerAction::Send(text) => self.send_prompt(text, None),
            ComposerAction::RunCommand(cmd) => self.execute_command(&cmd, ctx),
            ComposerAction::Stop => self.stop_turn(),
            ComposerAction::ChangeMode(mode) => self.change_mode(&mode),
            ComposerAction::ChangeEffort(effort) => self.change_effort(&effort),
            ComposerAction::ChangeModel(model) => self.change_model(&model),
            ComposerAction::RefreshUsage => {
                self.conn.send(request::usage_refresh());
                self.toast("Refreshing usage…");
            }
        }
    }

    pub(crate) fn send_prompt_to_session(&mut self, session_id: &str, backend: Backend, text: &str) {
        self.chat.send_optimistic(self.conn.origin, session_id, backend, text);
        self.pending_prompt_req = self.conn.send(request::prompt(session_id, text, backend));
    }

    fn send_prompt(&mut self, text: String, override_backend: Option<Backend>) {
        let backend = override_backend.unwrap_or(self.settings.agent);
        if self.conn.status() != Status::Connected {
            self.toast("Connect to a bridge first");
            return;
        }
        let matching_session = self
            .active_session
            .as_ref()
            .and_then(|id| self.conn.sessions.iter().find(|s| &s.id == id))
            .filter(|s| s.backend() == backend)
            .map(|s| s.id.clone());
        if let Some(sid) = matching_session {
            self.send_prompt_to_session(&sid, backend, &text);
        } else {
            self.pending_prompt = Some((backend, text));
            self.new_session_for(backend);
        }
    }

    fn stop_turn(&mut self) {
        if let Some(sid) = &self.active_session {
            self.conn.send(request::cancel(sid));
        }
        self.pending_prompt = None;
        self.pending_prompt_req = None;
        self.chat.finish_stream();
    }

    fn change_mode(&mut self, mode: &str) {
        self.composer.mode_pref = mode.to_owned();
        if let Some(sid) = self.active_session.clone()
            && self.conn.status() == Status::Connected
        {
            self.conn.send(request::set_mode(&sid, mode, self.settings.agent));
            self.toast(format!("Switched mode to {mode}"));
        } else {
            self.toast(format!("Mode: {mode}"));
        }
    }

    fn change_effort(&mut self, effort: &str) {
        self.composer.effort_pref = effort.to_owned();
        if let Some(sid) = self.active_session.clone()
            && self.conn.status() == Status::Connected
        {
            self.conn.send(request::set_effort(&sid, effort));
            self.toast(format!("Effort set to {effort}"));
        } else {
            self.toast(format!("Effort: {effort}"));
        }
    }

    fn change_model(&mut self, model: &str) {
        let backend = self.settings.agent;
        self.composer.set_model_pref(backend, model);
        if let Some(sid) = self.active_session.clone()
            && self.conn.status() == Status::Connected
        {
            self.conn.send(request::set_model(&sid, model, backend));
            self.toast(format!("Model set to {model}"));
        } else {
            self.toast(format!("Model: {model}"));
        }
    }

    fn switch_backend(&mut self, next: Backend) {
        if next == Backend::Local && self.settings.active().kind != TargetKind::Pc {
            self.toast("Local LLM is only available when connected to a PC bridge");
            return;
        }
        self.settings.agent = next;
        self.mark_dirty();
        self.toast(format!("Switched agent to {}", composer::agent_full_name(next)));
    }

    fn run_bridge_cmd(&mut self, label: &str, kind: &str, command: Option<&str>, args: Option<&[String]>) {
        if self.conn.status() != Status::Connected {
            self.toast("Connect to a bridge first");
            return;
        }
        let cwd = self.current_cwd();
        let idx = self.chat.push_local_command(self.conn.origin, self.settings.agent, label);
        let req = self.conn.send(request::cmd_exec(kind, command, args, (!cwd.is_empty()).then_some(cwd.as_str())));
        if let Some(id) = req {
            self.pending_cmd = Some((id, idx));
        } else {
            self.chat.finish_local_command(idx, String::new(), Some("Not connected".into()));
        }
    }

    fn current_cwd(&self) -> String {
        self.active_session
            .as_ref()
            .and_then(|id| self.conn.sessions.iter().find(|s| &s.id == id))
            .map(|s| s.cwd.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.settings.active().default_workspace.clone())
    }

    fn execute_command(&mut self, raw: &str, ctx: &egui::Context) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(shell_cmd) = trimmed.strip_prefix('!') {
            let shell_cmd = shell_cmd.trim();
            if !shell_cmd.is_empty() {
                self.run_bridge_cmd(&format!("!{shell_cmd}"), "shell", Some(shell_cmd), None);
            }
            return;
        }
        let mut iter = trimmed.split_whitespace();
        let Some(head_raw) = iter.next() else { return };
        let head = head_raw.to_ascii_lowercase();
        let rest: Vec<String> = iter.map(str::to_owned).collect();
        let rest_text = trimmed[head_raw.len()..].trim();

        match head.as_str() {
            "/run" | "/sh" => {
                if rest_text.is_empty() {
                    self.toast("Usage: /run <command> or !<command>");
                } else {
                    self.run_bridge_cmd(trimmed, "shell", Some(rest_text), None);
                }
            }
            "/agy" => {
                if rest.is_empty() {
                    if self.settings.agent != Backend::Agy {
                        self.switch_backend(Backend::Agy);
                    } else {
                        self.run_bridge_cmd("/agy help", "agy", None, Some(&["help".into()]));
                    }
                } else {
                    self.run_bridge_cmd(trimmed, "agy", None, Some(&rest));
                }
            }
            "/models" => self.run_bridge_cmd("/models", "agy", None, Some(&["models".into()])),
            "/agents" => self.run_bridge_cmd("/agents", "agy", None, Some(&["agents".into()])),
            "/mcp" => {
                let mut args = vec!["mcp".into()];
                if rest.is_empty() {
                    args.push("list".into());
                } else {
                    args.extend(rest);
                }
                self.run_bridge_cmd(trimmed, "agy", None, Some(&args));
            }
            "/plugins" => {
                let mut args = vec!["plugins".into()];
                if rest.is_empty() {
                    args.push("list".into());
                } else {
                    args.extend(rest);
                }
                self.run_bridge_cmd(trimmed, "agy", None, Some(&args));
            }
            "/new" => self.new_session(),
            "/rename" => {
                if rest_text.is_empty() {
                    self.toast("Usage: /rename <new session title>");
                } else if let Some(sid) = self.active_session.clone() {
                    self.conn.change_session(request::rename(&sid, rest_text));
                } else {
                    self.toast("Start or select a session first");
                }
            }
            "/cd" | "/workspace" => {
                if rest_text.is_empty() {
                    self.toast("Usage: /cd <path>");
                } else {
                    self.conn.send(request::set_cwd(self.active_session.as_deref(), rest_text, false, self.settings.agent));
                }
            }
            "/pwd" => {
                let cwd = self.current_cwd();
                self.toast(if cwd.is_empty() { "(default workspace)".into() } else { cwd });
            }
            "/clear" => {
                self.chat.clear();
                self.toast("Cleared stream");
            }
            "/halt" | "/stop" => {
                self.stop_turn();
                self.toast("Stopped active turn");
            }
            "/backend" => {
                if let Some(arg) = rest.first().and_then(|s| Backend::parse(&s.to_ascii_lowercase())) {
                    self.switch_backend(arg);
                } else {
                    let next = next_agent(self.settings.agent, self.settings.active().kind);
                    self.switch_backend(next);
                }
            }
            "/claude" => {
                if self.settings.agent != Backend::Claude {
                    self.switch_backend(Backend::Claude);
                }
                if !rest_text.is_empty() {
                    self.send_prompt(rest_text.to_owned(), Some(Backend::Claude));
                }
            }
            "/codex" => {
                if self.settings.agent != Backend::Codex {
                    self.switch_backend(Backend::Codex);
                }
                if !rest_text.is_empty() {
                    self.send_prompt(rest_text.to_owned(), Some(Backend::Codex));
                }
            }
            "/local" => {
                if self.settings.active().kind != TargetKind::Pc {
                    self.toast("Local LLM is only available when connected to a PC bridge");
                    return;
                }
                if self.settings.agent != Backend::Local {
                    self.switch_backend(Backend::Local);
                }
                if !rest_text.is_empty() {
                    self.send_prompt(rest_text.to_owned(), Some(Backend::Local));
                }
            }
            "/model" => {
                if rest_text.is_empty() {
                    self.toast("Usage: /model <id> (or tap the model pill)");
                } else {
                    self.change_model(rest_text);
                }
            }
            "/mode" => {
                if let Some(m) = rest.first() {
                    self.change_mode(m);
                } else {
                    self.toast("Usage: /mode auto|manual|accept-edits|plan");
                }
            }
            "/auto" => self.change_mode("auto"),
            "/accept-edits" => self.change_mode("accept-edits"),
            "/manual" => self.change_mode("manual"),
            "/effort" => {
                if let Some(e) = rest.first() {
                    self.change_effort(e);
                } else {
                    self.toast("Usage: /effort low|medium|high|max");
                }
            }
            "/reconnect" => {
                let target = self.settings.active().clone();
                if self.conn.status() == Status::Connected {
                    self.conn.send(request::bridge_restart());
                    self.toast("Restarting Orbit bridge…");
                } else if target.is_this_phone() && platform::can_start_termux() {
                    self.conn.start_termux(&target, ctx, true);
                    self.toast("Sent start command to Termux");
                } else {
                    self.conn.connect(&target, ctx);
                    self.toast("Reconnecting…");
                }
            }
            "/update-bridge" | "/termux-setup" => {
                if self.conn.status() == Status::Connected {
                    self.conn.send(request::bridge_run_setup());
                    self.toast("Running termux-setup.sh & restarting bridge…");
                } else {
                    self.toast("Connect to the Phone bridge first");
                }
            }
            "/theme" | "/login" | "/cloud" | "/sync" | "/rc" => {
                self.open_sheet();
            }
            "/tui" | "/shell" | "/edit" | "/open" => {
                self.toast("Opening terminal/editor tabs arrives in A9");
            }
            _ => self.send_prompt(trimmed.to_owned(), None),
        }
    }

    fn empty_chat(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let agent = self.settings.agent;
        let name = match agent {
            Backend::Agy => "Antigravity",
            Backend::Claude => "Claude Code",
            Backend::Codex => "Codex",
            Backend::Local => "Local LLM",
        };
        let chosen = self.active_session.as_ref().and_then(|id| self.conn.sessions.iter().find(|s| &s.id == id));
        let model = self.model_caption(agent, chosen.and_then(|s| s.model.as_deref()));
        let unavailable = self.agent_unavailable(agent);
        let size = ui.available_height().mul_add(0.50, -20.0).clamp(72.0, 168.0);
        let group_height = size + 108.0;
        ui.add_space(((ui.available_height() - group_height) * 0.31).max(8.0));
        ui.vertical_centered(|ui| {
            let (scene, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
            style::paint_agent_scene(ui.painter(), scene.center(), size, pal, agent);
            ui.label(RichText::new(name).size(24.0).strong().color(pal.agent[0]));
            let caption = style::galley(ui, &model, 12.0, pal.ink);
            let width = (caption.size().x + 24.0).min(ui.available_width());
            let (chip, _) = ui.allocate_exact_size(vec2(width, 24.0), egui::Sense::hover());
            ui.painter().rect(chip, 12.0, pal.soft(), egui::Stroke::new(1.0, pal.line()), egui::StrokeKind::Inside);
            ui.painter().with_clip_rect(chip.shrink2(vec2(8.0, 0.0)))
                .galley(chip.center() - caption.size() / 2.0, caption, pal.ink);
            if unavailable {
                ui.label(RichText::new(format!("{name} needs setup on {}", self.settings.active().label)).size(13.0).color(style::TEXT_SECONDARY));
            } else if button(ui, ButtonKind::Secondary, Some(Icon::Plus), "New session", pal, self.conn.can_change_session()).clicked() {
                self.new_session();
            }
        });
    }

    fn workspace_bar(&self, ui: &mut egui::Ui, pal: &Palette) {
        let chosen = self.active_session.as_ref().and_then(|id| self.conn.sessions.iter().find(|s| &s.id == id));
        let workspace = chosen.map_or(self.settings.active().default_workspace.as_str(), |s| s.cwd.as_str());
        if workspace.is_empty() {
            return;
        }
        egui::Frame::new().fill(pal.glass()).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(vec2(14.0, 20.0), egui::Sense::hover());
                style::paint_icon(ui.painter(), Icon::Folder, icon.center(), 13.0, pal.agent[0]);
                ui.label(RichText::new("Workspace").size(12.0).color(style::TEXT_MUTED));
                ui.add(egui::Label::new(RichText::new(workspace).size(11.0).monospace().color(style::TEXT)).truncate());
            });
        });
    }

    /// Web `ChatView` "Connection lost" banner, with the Termux steps on the phone.
    fn offline_banner(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let target = self.settings.active().clone();
        let this_phone = target.is_this_phone() && platform::can_start_termux();
        let permission = !this_phone || self.termux_permission();
        let (text, raw) = self.conn.error_text().unwrap_or_else(|| ("Could not reach the Orbit bridge.".into(), String::new()));
        let mut retry = false;
        let mut setup = false;
        let mut start = false;
        let mut copy = false;
        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            card(ui, pal, Some(style::DANGER), |ui| {
                banner_head(ui, Icon::Alert, style::DANGER, "Connection lost");
                ui.label(RichText::new(&text).size(13.0).color(style::TEXT_SECONDARY));
                if !raw.is_empty() {
                    ui.label(RichText::new(&raw).size(11.0).monospace().color(style::TEXT_MUTED));
                }
                if this_phone && !permission {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("Orbit Native may not run Termux commands yet: allow it when Android asks, or in App info → Permissions → Additional permissions.")
                            .size(13.0)
                            .color(style::DANGER),
                    );
                }
                if target.kind == TargetKind::Phone && this_phone {
                    egui::Frame::new()
                        .fill(Color32::from_black_alpha(60))
                        .stroke(egui::Stroke::new(1.0, style::BORDER))
                        .corner_radius(10)
                        .inner_margin(egui::Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("First time on this phone? Set up Termux once:").size(13.0).strong().color(style::TEXT));
                            let step = |ui: &mut egui::Ui, n: u32, text: &str| {
                                ui.horizontal_top(|ui| {
                                    ui.label(RichText::new(format!("{n}.")).size(13.0).color(style::TEXT_MUTED));
                                    ui.label(RichText::new(text).size(13.0).color(style::TEXT_SECONDARY));
                                });
                            };
                            step(ui, 1, "Install Termux from F-Droid or its GitHub releases (not Google Play) and open it once.");
                            step(ui, 2, "In Termux, paste this to let Orbit run its setup there:");
                            ui.label(RichText::new(TERMUX_ALLOW_CMD).size(11.5).monospace().color(style::TEXT));
                            copy = button(ui, ButtonKind::Secondary, None, "Copy", pal, true).clicked();
                            step(ui, 3, "Tap Set up Termux. Termux opens and installs the bridge (a few minutes), then come back and tap Retry.");
                            step(ui, 4, "The setup also asks once for access to your files, so agents can reach them (you can deny).");
                        });
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    retry = button(ui, ButtonKind::Secondary, Some(Icon::Refresh), "Retry", pal, true).clicked();
                    if this_phone {
                        setup = button(ui, ButtonKind::Primary, None, "Set up Termux", pal, true).clicked();
                        start = button(ui, ButtonKind::Ghost, None, "Start Termux bridge", pal, true).clicked();
                    }
                });
            });
        });
        let ctx = ui.ctx().clone();
        if retry {
            self.conn.connect(&target, &ctx);
        }
        if copy {
            platform::copy_to_clipboard(&ctx, TERMUX_ALLOW_CMD);
            self.toast("Copied Termux command");
        }
        if setup {
            let ok = platform::bootstrap_termux();
            self.toast(if ok { "Setting up Termux: watch it in Termux, then come back and tap Retry" } else { "Could not start the Termux setup" });
        }
        if start {
            if self.conn.start_termux(&target, &ctx, true) {
                self.toast("Sent start command to Termux");
            } else {
                platform::copy_to_clipboard(&ctx, "~/.agy-pocket/start-bridge.sh --restart");
                platform::open_termux();
                self.toast("Copied start command & opened Termux");
            }
        }
    }

    /// The Bridges sheet: targets, pairing, URL/token, Termux, effects.
    fn bridges_sheet(&mut self, ctx: &egui::Context, screen: Rect, safe: Rect, pal: &Palette) {
        // dim the app; a tap outside the sheet closes it
        let top = safe.top() + (screen.height() * 0.08).max(8.0);
        let sheet_rect = Rect::from_min_max(pos2((screen.center().x - 260.0).max(screen.left()), top), pos2((screen.center().x + 260.0).min(screen.right()), safe.bottom()));
        let dim = egui::Area::new(egui::Id::unique("sheet-dim")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(120));
            resp
        });
        if dim.inner.clicked() {
            self.close_sheet(ctx);
            return;
        }
        let mut close = false;
        egui::Area::new(egui::Id::unique("bridges-sheet")).order(egui::Order::Foreground).fixed_pos(sheet_rect.min).show(ctx, |ui| {
            ui.set_clip_rect(sheet_rect.expand(2.0));
            let painter = ui.painter().clone();
            let r = egui::CornerRadius { nw: 22, ne: 22, sw: 0, se: 0 };
            painter.rect_filled(sheet_rect, r, style::lerp(pal.bg[0], Color32::from_rgb(0x0b, 0x0d, 0x1c), 0.35));
            painter.rect_stroke(sheet_rect, r, egui::Stroke::new(1.0, style::BORDER), egui::StrokeKind::Inside);
            // prism line along the top edge (`.modal-sheet::before`)
            style::gradient_rect(&painter, Rect::from_min_size(sheet_rect.min + vec2(18.0, 0.0), vec2(sheet_rect.width() - 36.0, 2.0)), 1.0, pal.agent[0], pal.agent[2]);
            let inner = sheet_rect.shrink2(vec2(16.0, 0.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.add_space(10.0);
                let (h, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), egui::Sense::hover());
                ui.painter().rect_filled(Rect::from_center_size(h.center(), vec2(40.0, 4.0)), 2.0, style::BORDER_STRONG);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Bridges").size(21.0).strong().color(style::TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), egui::Sense::click());
                        style::paint_icon(ui.painter(), Icon::Close, r.center(), 16.0, style::TEXT_SECONDARY);
                        close = resp.on_hover_text("Close").clicked();
                    });
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    self.bridges_body(ui, pal);
                    ui.add_space(24.0);
                });
            });
        });
        if close {
            self.close_sheet(ctx);
        }
    }

    fn bridges_body(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let ctx = ui.ctx().clone();
        let Some(sheet) = self.sheet.as_mut() else { return };
        if self.settings.target(&sheet.editing).is_none() {
            sheet.editing = self.settings.active_target.clone();
        }
        let editing = sheet.editing.clone();
        let mut changed = false;

        card(ui, pal, None, |ui| {
            ui.label(RichText::new("Bridge peers & pairing auth").size(14.0).strong().color(style::TEXT));
            // targets as pills, + PC / + Phone
            let mut pick = None;
            let mut add = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for t in &self.settings.targets {
                    let icon = if t.kind == TargetKind::Phone { Icon::Phone } else { Icon::Laptop };
                    if pill(ui, &t.label, Some(icon), t.id == editing, pal).clicked() {
                        pick = Some(t.id.clone());
                    }
                }
                if pill(ui, "PC", Some(Icon::Plus), false, pal).on_hover_text("Add another PC bridge").clicked() {
                    add = Some(TargetKind::Pc);
                }
                if pill(ui, "Phone", Some(Icon::Plus), false, pal).on_hover_text("Add another Phone bridge (Phone↔Phone via --lan)").clicked() {
                    add = Some(TargetKind::Phone);
                }
            });
            let sheet = self.sheet.as_mut().expect("sheet open");
            if let Some(id) = pick {
                sheet.editing = id;
                sheet.error.clear();
            }
            if let Some(kind) = add {
                sheet.editing = self.settings.add_peer(kind, None);
                changed = true;
            }
        });
        let editing = self.sheet.as_ref().map(|s| s.editing.clone()).unwrap_or_default();
        let Some(target) = self.settings.target(&editing).cloned() else { return };
        let is_active = target.id == self.settings.active_target;

        // which bridge Orbit uses
        card(ui, pal, None, |ui| {
            ui.horizontal_wrapped(|ui| {
                if is_active {
                    let (state, colour) = match self.conn.status() {
                        Status::Connected => ("Connected", style::SUCCESS),
                        Status::StartingTermux => ("Starting Termux…", style::INFO),
                        Status::Connecting => ("Connecting…", style::INFO),
                        Status::Offline => ("Offline", style::DANGER),
                    };
                    ui.label(RichText::new(format!("In use · {state}")).size(13.0).strong().color(colour));
                    if self.conn.status() == Status::Connected
                        && let Some(h) = &self.conn.hello
                    {
                        let what = [h.host.as_str(), h.platform.as_str(), h.version.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ");
                        ui.label(RichText::new(what).size(12.0).color(style::TEXT_MUTED));
                    }
                } else {
                    ui.label(RichText::new("Not in use").size(13.0).color(style::TEXT_MUTED));
                }
            });
            ui.horizontal_wrapped(|ui| {
                if !is_active && button(ui, ButtonKind::Primary, None, &format!("Use {}", target.label), pal, true).clicked() {
                    self.settings.active_target = target.id.clone();
                    self.conn.connect(&target, &ctx);
                    changed = true;
                }
                if is_active && button(ui, ButtonKind::Secondary, Some(Icon::Refresh), "Reconnect", pal, true).clicked() {
                    self.conn.connect(&target, &ctx);
                }
            });
        });

        card(ui, pal, None, |ui| {
            let sheet = self.sheet.as_mut().expect("sheet open");
            field_label(ui, "Quick pair (paste a pairing link from another Phone or PC)");
            let opts = TextFieldOptions { hint: "orbit://pair?url=http://...&token=...", kind: FieldKind::Url, accent: pal.agent[1], font_size: 14.0, ..Default::default() };
            let out = field_box(ui, false, pal, |ui| text_field(ui, "pair", &mut sheet.pair, &opts));
            let apply = button(ui, ButtonKind::Secondary, None, "Apply", pal, !sheet.pair.trim().is_empty()).clicked() || out.submitted;
            if apply {
                match settings::parse_pairing(&sheet.pair) {
                    Some(p) if p.url.is_some() => {
                        sheet.editing = self.settings.apply_pairing(&editing, p);
                        sheet.pair.clear();
                        sheet.error.clear();
                        changed = true;
                    }
                    _ => sheet.error = "Paste an orbit://pair?... link or a \"<url> <token>\" line.".into(),
                }
            }
            if !sheet.error.is_empty() {
                ui.label(RichText::new(&sheet.error).size(12.0).color(style::DANGER));
            }
        });

        let editing = self.sheet.as_ref().map(|s| s.editing.clone()).unwrap_or_default();
        card(ui, pal, None, |ui| {
            let Some(t) = self.settings.target_mut(&editing) else { return };
            let builtin = t.is_builtin();
            let phone = t.id == settings::PHONE_ID;
            let field = |ui: &mut egui::Ui, salt: &str, label: &str, hint: &str, kind: FieldKind, value: &mut String| {
                field_label(ui, label);
                let opts = TextFieldOptions { hint, kind, accent: pal.agent[1], font_size: 14.0, ..Default::default() };
                let id = format!("{salt}-{editing}");
                field_box(ui, false, pal, |ui| text_field(ui, id, value, &opts)).changed
            };
            if !builtin {
                changed |= field(ui, "label", "Peer name", "Work PC / Second Phone", FieldKind::Text, &mut t.label);
            }
            let url_hint = if phone { "http://127.0.0.1:8787" } else { "http://100.64.0.12:8787" };
            changed |= field(ui, "url", "Bridge URL", url_hint, FieldKind::Url, &mut t.url);
            let token_label = if phone { "Auth token (optional on localhost; filled in by a pairing link)" } else { "Auth token (printed by start-pc.ps1 or in the pairing link)" };
            changed |= field(ui, "token", token_label, "Paste bearer token", FieldKind::Secret, &mut t.token);
            changed |= field(ui, "cwd", "Default workspace path (optional: the bridge's default if blank)", "/home/you/project", FieldKind::Url, &mut t.default_workspace);
            if !builtin && button(ui, ButtonKind::Danger, None, "Remove this peer", pal, true).clicked() {
                let id = t.id.clone();
                self.settings.remove(&id);
                if let Some(s) = self.sheet.as_mut() {
                    s.editing = self.settings.active_target.clone();
                }
                changed = true;
            }
        });

        if editing == settings::PHONE_ID && platform::can_start_termux() {
            let target = self.settings.active().clone();
            card(ui, pal, None, |ui| {
                ui.label(RichText::new("Termux").size(14.0).strong().color(style::TEXT));
                ui.label(RichText::new("The Phone bridge runs in Termux. Orbit starts it when it connects.").size(12.5).color(style::TEXT_SECONDARY));
                ui.horizontal_wrapped(|ui| {
                    if button(ui, ButtonKind::Secondary, Some(Icon::Refresh), "Restart bridge", pal, true).clicked() {
                        let ok = target.id == settings::PHONE_ID && self.conn.start_termux(&target, &ctx, true);
                        let ok = ok || platform::start_termux_bridge(true);
                        self.toast = Some(Toast { text: if ok { "Sent restart command to Termux".into() } else { "Could not reach Termux".into() }, until: Instant::now() + Duration::from_millis(2600) });
                    }
                    if button(ui, ButtonKind::Secondary, None, "Set up Termux", pal, true).clicked() {
                        let ok = platform::bootstrap_termux();
                        self.toast = Some(Toast { text: if ok { "Setting up Termux: watch it in Termux".into() } else { "Could not start the Termux setup".into() }, until: Instant::now() + Duration::from_millis(2600) });
                    }
                    if button(ui, ButtonKind::Ghost, None, "Open Termux", pal, true).clicked() {
                        platform::open_termux();
                    }
                });
            });
        }

        // Look (moves to Settings → Look with A6/A7)
        card(ui, pal, None, |ui| {
            ui.label(RichText::new("Look").size(14.0).strong().color(style::TEXT));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                ui.label(RichText::new("Effects").size(12.5).color(style::TEXT_SECONDARY));
                for (e, name) in [(Effects::Full, "Full"), (Effects::Fast, "Fast")] {
                    if pill(ui, name, None, self.settings.effects() == e, pal).clicked() {
                        self.settings.set_effects(e);
                        changed = true;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                ui.label(RichText::new("Agent colours").size(12.5).color(style::TEXT_SECONDARY));
                for (on, name) in [(true, "On"), (false, "Off")] {
                    if pill(ui, name, None, self.settings.follow_agent == on, pal).clicked() {
                        self.settings.follow_agent = on;
                        changed = true;
                    }
                }
            });
            let (fps, worst) = self.frame_stats();
            ui.label(RichText::new(format!("{fps:.0} fps · worst frame {worst:.0} ms")).size(11.5).monospace().color(style::TEXT_MUTED));
        });

        if changed {
            self.mark_dirty();
        }
    }

    fn paint_toast(&mut self, ctx: &egui::Context, safe: Rect, pal: &Palette) {
        let Some(t) = &self.toast else { return };
        let left = t.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(left);
        let text = t.text.clone();
        egui::Area::new(egui::Id::unique("toast")).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -(ctx.content_rect().bottom() - safe.bottom()) - 24.0)).show(ctx, |ui| {
            egui::Frame::new()
                .fill(style::lerp(pal.bg[0], Color32::BLACK, 0.3))
                .stroke(egui::Stroke::new(1.0, pal.line()))
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_max_width(safe.width() - 48.0);
                    ui.label(RichText::new(text).size(13.0).color(style::TEXT));
                });
        });
    }
}

fn banner_head(ui: &mut egui::Ui, icon: Icon, colour: Color32, title: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), egui::Sense::hover());
        ui.painter().rect_filled(r, 9.0, alpha(colour, 0.15));
        style::paint_icon(ui.painter(), icon, r.center(), 16.0, colour);
        ui.label(RichText::new(title).size(15.0).strong().color(style::TEXT));
    });
}

/// Window title / app id used by both entry points.
pub const APP_NAME: &str = "Orbit Native";

/// Android entry point, called by android-activity on the GameActivity's native thread.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("orbit-egui"));
    platform::set_android_app(&app);
    let options = eframe::NativeOptions {
        android_app: Some(app),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(APP_NAME, options, Box::new(|cc| Ok(Box::new(OrbitApp::new(cc))))) {
        log::error!("eframe failed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_chip_skips_local_on_phones() {
        assert_eq!(next_agent(Backend::Codex, TargetKind::Phone), Backend::Agy);
        assert_eq!(next_agent(Backend::Codex, TargetKind::Pc), Backend::Local);
        assert_eq!(next_agent(Backend::Local, TargetKind::Phone), Backend::Agy);
    }
}
