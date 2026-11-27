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
mod demo;
mod drawer;
mod editor;
pub mod fonts;
pub mod icons;
mod markdown;
mod permissions;
pub mod platform;
pub mod settings;
mod settings_ui;
pub mod style;
mod terminal;
pub mod theme;
pub mod text_field;
mod workspace;

pub use demo::DemoOptions;
use backdrop::{Agent, Backdrop};
use composer::{ComposerAction, ComposerProps, ComposerState};
use connection::{Connection, Status};
use egui::{Color32, Rect, RichText, TextureHandle, TextureOptions, pos2, vec2};
use orbit_core::{color::Rgb, decor};
use orbit_proto::{Backend, ClientEvent, ServerEvent, request};
use settings::{Settings, TargetKind};
use settings_ui::{SettingsLive, SettingsSheet, SettingsTab};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use style::{ButtonKind, Chip, Icon, Palette, alpha, button, card};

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

/// Active main view tab (PLAN Z2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewTab {
    #[default]
    Chat,
    Tui,
    Editor,
    Shell,
}

/// A short message at the bottom (web `showToast`).
struct Toast {
    text: String,
    until: Instant,
}

pub struct OrbitApp {
    started: Instant,
    /// demo: fixed animation clock (seconds) for reproducible screenshots
    demo_clock: Option<f32>,
    settings: Settings,
    /// Where settings are saved; `None` = not persisted (screenshots, tests).
    store: Option<PathBuf>,
    dirty_since: Option<Instant>,
    conn: Connection,
    active_tab: ViewTab,
    active_session: Option<String>,
    chat: chat::Chat,
    composer: ComposerState,
    permissions: permissions::PermissionState,
    tui_term: terminal::TerminalSession,
    shell_term: terminal::TerminalSession,
    editor: editor::EditorState,
    pending_prompt: Option<(Backend, String)>,
    pending_prompt_req: Option<u64>,
    pending_cmd: Option<(u64, usize)>,
    drawer_open: bool,
    drawer: drawer::DrawerState,
    backdrop: Backdrop,
    /// Menu-blob tile (`orbit_core::decor::render_blobs`) and the agent-1 colour it was drawn for.
    blobs: Option<(TextureHandle, Color32)>,
    blob_buf: Vec<u8>,
    sheet: Option<SettingsSheet>,
    settings_live: SettingsLive,
    last_termux_sync: Option<(settings::ThemeMode, Backend)>,
    workspace: workspace::WorkspacePicker,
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
        style::install_fonts(&cc.egui_ctx);
        let mut backdrop = Backdrop::new(agent_of(settings.agent), settings.active().link());
        backdrop.set_theme(settings.theme, &settings.custom_palette, true);
        backdrop.set_follow_agent(settings.follow_agent, true);
        Self {
            started: Instant::now(),
            demo_clock: None,
            settings,
            store,
            dirty_since: None,
            conn: Connection::default(),
            active_tab: ViewTab::Chat,
            active_session: None,
            chat: chat::Chat::default(),
            composer: ComposerState::default(),
            permissions: permissions::PermissionState::default(),
            tui_term: terminal::TerminalSession::new(),
            shell_term: terminal::TerminalSession::new(),
            editor: editor::EditorState::default(),
            pending_prompt: None,
            pending_prompt_req: None,
            pending_cmd: None,
            drawer_open: false,
            drawer: drawer::DrawerState::default(),
            backdrop,
            blobs: None,
            blob_buf: Vec::new(),
            sheet: None,
            settings_live: SettingsLive::default(),
            last_termux_sync: None,
            workspace: workspace::WorkspacePicker::default(),
            toast: None,
            termux_permission: None,
            frame_dts: VecDeque::new(),
            last_frame: None,
            frames_since_log: 0,
        }
    }

    /// Animation clock in seconds (fixed in demo mode with `--time`).
    fn clock(&self) -> f32 {
        self.demo_clock.unwrap_or_else(|| self.started.elapsed().as_secs_f32())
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
        if self.demo_clock.is_some() {
            return 0.1; // demo
        }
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
            Effects::Full => self.clock(),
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
        self.handle_editor_events(&events);
        self.settings_live.ingest(&events);
        if let Some(created) = self.workspace.ingest(&events) {
            self.toast("Created folder");
            self.browse_workspace(Some(&created));
        }
        let selected = self.active_session.as_ref().and_then(|id| self.conn.sessions.iter().find(|session| &session.id == id));
        if selected.is_none() {
            self.active_session = None;
        }
        self.chat.sync(&self.conn, selected, &events, &ctx);

        // Colours follow the theme, agent and target (theme switches snap; Fast mode snaps all).
        let snap = self.effects() == Effects::Fast;
        self.backdrop.set_theme(self.settings.theme, &self.settings.custom_palette, true);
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
        let pal = Palette::resolve(self.settings.theme, &self.settings.custom_palette, |i| self.backdrop.token(i));
        style::apply_visuals(&ctx, &pal, self.settings.theme.is_light());
        fonts::set_mode(&ctx, self.settings.font);
        if self.conn.status() == Status::Connected
            && self.settings_live.termux_applied
            && !self.settings_live.termux_busy
        {
            let cur = (self.settings.theme, self.settings.agent);
            if self.last_termux_sync != Some(cur) {
                self.last_termux_sync = Some(cur);
                self.send_termux_appearance(&pal, true);
            }
        }
        let safe = safe_area(&ctx, screen);

        // Back dismisses the topmost overlay or keyboard first, else leaves the app (PLAN E2).
        let (browser_back, escape) = ctx.input(|i| (i.key_pressed(egui::Key::BrowserBack), i.key_pressed(egui::Key::Escape)));
        if browser_back || escape {
            if self.composer.has_popup() {
                self.composer.close_popups();
            } else if self.workspace.open {
                self.workspace.close();
            } else if self.sheet.is_some() {
                self.close_sheet(&ctx);
            } else if self.drawer_open {
                if !self.drawer.cancel_rename() {
                    self.dismiss_drawer();
                }
            } else if self.active_tab == ViewTab::Editor && self.editor.open_path.is_some() {
                self.editor.close_file();
            } else if self.active_tab != ViewTab::Chat {
                self.active_tab = ViewTab::Chat;
            } else if !platform::hide_keyboard() && browser_back {
                platform::move_task_to_back();
            }
        }

        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            let bar = self.top_bar(ui, screen, safe, &pal);
            let body = Rect::from_min_max(pos2(safe.left() + 12.0, bar.bottom() + 8.0), pos2(safe.right() - 12.0, safe.bottom() - 8.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| self.body(ui, &pal));
        });
        if self.sheet.is_some() {
            self.settings_sheet(&ctx, screen, safe, &pal);
        } else if self.workspace.open {
            self.workspace_modal(&ctx, screen, safe, &pal);
        } else if self.drawer_open {
            self.sessions_drawer(&ctx, screen, safe, &pal);
        }
        self.paint_toast(&ctx, safe, &pal);
        text_field::end_frame(&ctx);
        self.save_if_due(&ctx, false);
    }
}

impl OrbitApp {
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
            let phase = (self.clock() * 1.4).sin() * 0.5 + 0.5;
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
            self.open_settings(SettingsTab::Bridges);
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
        let show_native_fields = self.sheet.is_none() && !self.drawer_open && !self.workspace.open;
        let mut composer_actions = Vec::new();
        let mut perm_action = None;
        let mut open_file = None;

        if self.active_tab == ViewTab::Chat {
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
        }

        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            let mut open_editor_clicked = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                if style::pill(ui, "Chat", None, self.active_tab == ViewTab::Chat, pal).clicked() {
                    self.active_tab = ViewTab::Chat;
                }
                if style::pill(ui, "TUI", None, self.active_tab == ViewTab::Tui, pal)
                    .on_hover_text("Native agent TUI terminal")
                    .clicked()
                {
                    self.active_tab = ViewTab::Tui;
                }
                if style::pill(ui, "Editor", None, self.active_tab == ViewTab::Editor, pal)
                    .on_hover_text("Native file browser and editor")
                    .clicked()
                {
                    open_editor_clicked = true;
                }
                if style::pill(ui, "Shell", None, self.active_tab == ViewTab::Shell, pal)
                    .on_hover_text("Native interactive shell")
                    .clicked()
                {
                    self.active_tab = ViewTab::Shell;
                }
            });
            if open_editor_clicked {
                self.open_editor_tab("", editor::EditorMode::Visual);
            }
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            match self.active_tab {
                ViewTab::Chat => match self.conn.status() {
                    Status::Connected => {
                        self.workspace_bar(ui, pal);
                        if self.chat.has_messages() || self.chat.needs_feedback() {
                            open_file = self.chat.show(ui, true);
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
                            open_file = self.chat.show(ui, false);
                        }
                    }
                },
                ViewTab::Tui => {
                    let cwd = self.current_cwd();
                    let target = self.settings.active().ws_target();
                    let backend = match self.settings.agent {
                        Backend::Local => Backend::Agy,
                        other => other,
                    };
                    if connected {
                        self.tui_term.ensure(self.conn.origin, &target, orbit_proto::PtyKind::Agent, backend, &cwd, ui.ctx());
                    }
                    let (act, restart) = self.tui_term.show(
                        ui,
                        pal,
                        &orbit_proto::PtyKind::Agent,
                        backend,
                        connected,
                        show_native_fields,
                        "tui",
                    );
                    if restart && connected {
                        self.tui_term.restart(self.conn.origin, &target, orbit_proto::PtyKind::Agent, backend, &cwd, ui.ctx());
                    }
                    if let Some(terminal::TerminalAction::CycleBackend(next)) = act {
                        self.switch_backend(next);
                    }
                }
                ViewTab::Shell => {
                    let cwd = self.current_cwd();
                    let target = self.settings.active().ws_target();
                    if connected {
                        self.shell_term.ensure(self.conn.origin, &target, orbit_proto::PtyKind::Shell, self.settings.agent, &cwd, ui.ctx());
                    }
                    let (_act, restart) = self.shell_term.show(
                        ui,
                        pal,
                        &orbit_proto::PtyKind::Shell,
                        self.settings.agent,
                        connected,
                        show_native_fields,
                        "shell",
                    );
                    if restart && connected {
                        self.shell_term.restart(self.conn.origin, &target, orbit_proto::PtyKind::Shell, self.settings.agent, &cwd, ui.ctx());
                    }
                }
                ViewTab::Editor => {
                    self.editor_view(ui, pal, show_native_fields);
                }
            }
        });

        let ctx = ui.ctx().clone();
        if let Some(req) = open_file {
            self.handle_open_file(req, &ctx);
        }
        if let Some(action) = perm_action {
            self.handle_permission_action(action);
        }
        for action in composer_actions {
            self.handle_composer_action(action, &ctx);
        }
    }

    fn handle_open_file(&mut self, req: chat::FileOpenRequest, ctx: &egui::Context) {
        let cwd = self.current_cwd();
        match req.mode {
            chat::FileOpenMode::Default => {
                let target = self.settings.active();
                let base = target.url.trim_end_matches('/');
                let mut url = format!("{base}/api/file?path={}&cwd={}", pct_encode(&req.path), pct_encode(&cwd));
                if !target.token.trim().is_empty() {
                    url.push_str(&format!("&token={}", pct_encode(target.token.trim())));
                }
                let name = req.path.split('#').next().unwrap_or(&req.path).rsplit(['/', '\\']).next().unwrap_or("file.txt");
                if platform::open_remote_file(&url, name, target.token.trim()) {
                    self.toast(format!("Opening {name}…"));
                } else if self.conn.status() == Status::Connected {
                    self.conn.send(request::file_open(&req.path, (!cwd.is_empty()).then_some(cwd.as_str())));
                    self.toast(format!("Opening {name}…"));
                } else {
                    platform::open_url(ctx, &url);
                }
            }
            chat::FileOpenMode::Visual => self.open_editor_tab(&req.path, editor::EditorMode::Visual),
            chat::FileOpenMode::Tui => self.open_editor_tab(&req.path, editor::EditorMode::Terminal),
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
                    self.tui_term.disconnect();
                    self.shell_term.disconnect();
                    self.editor.reset_for_connection();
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
                    self.open_workspace_picker();
                } else {
                    self.change_directory(rest_text);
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
            "/theme" => {
                self.settings.theme = self.settings.theme.next();
                self.mark_dirty();
                self.toast(format!("Theme: {}", self.settings.theme.label()));
            }
            "/login" => {
                let b = self.settings.agent;
                self.open_settings(SettingsTab::Accounts);
                self.start_auth(b);
            }
            "/cloud" | "/sync" | "/rc" => {
                self.open_settings(SettingsTab::Bridges);
            }
            "/tui" => self.active_tab = ViewTab::Tui,
            "/shell" => self.active_tab = ViewTab::Shell,
            "/edit" | "/open" => self.open_editor_tab(rest_text, editor::EditorMode::Visual),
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

    fn workspace_bar(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let workspace = self.current_cwd();
        let display = if workspace.is_empty() { "~" } else { workspace.as_str() };
        let mut open = false;
        egui::Frame::new()
            .fill(pal.glass())
            .stroke(egui::Stroke::new(1.0, style::BORDER))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (icon, _) = ui.allocate_exact_size(vec2(14.0, 20.0), egui::Sense::hover());
                    style::paint_icon(ui.painter(), Icon::Folder, icon.center(), 13.0, pal.agent[0]);
                    ui.label(RichText::new("Workspace").size(12.0).color(style::TEXT_MUTED));
                    ui.add(egui::Label::new(RichText::new(display).size(11.0).monospace()).truncate());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(if self.workspace.open { "Close" } else { "Change" }).clicked() {
                            open = true;
                        }
                    });
                });
            });
        if open {
            if self.workspace.open {
                self.workspace.close();
            } else {
                self.open_workspace_picker();
            }
        }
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

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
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
