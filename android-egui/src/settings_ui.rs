//! Tabbed Settings modal sheet (PLAN A7): Accounts (install/update/sign-in), Bridges
//! (targets, pairing, Termux), Look (themes with per-theme base palette, custom hex colours,
//! font, effects, agent colours, optional Termux appearance backup/apply/restore), and
//! Diagnostics (event/terminal logs, system & agent CLI versions, fps).

use crate::connection::Status;
use crate::settings::{self, FontMode, TargetKind, ThemeMode};
use crate::style::{self, ButtonKind, Icon, Palette, button, card, field_box, field_label, pill};
use crate::text_field::{FieldKind, TextFieldOptions, text_field};
use crate::{Effects, OrbitApp, platform};
use egui::{Color32, Rect, RichText, Ui, pos2, vec2};
use orbit_proto::{Backend, ClientEvent, ServerEvent, request};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    Accounts,
    Bridges,
    Look,
    Diagnostics,
}

impl SettingsTab {
    const ALL: [SettingsTab; 4] = [
        SettingsTab::Accounts,
        SettingsTab::Bridges,
        SettingsTab::Look,
        SettingsTab::Diagnostics,
    ];

    fn label(self) -> &'static str {
        match self {
            SettingsTab::Accounts => "Accounts",
            SettingsTab::Bridges => "Bridges",
            SettingsTab::Look => "Look",
            SettingsTab::Diagnostics => "Diagnostics",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LogView {
    Events,
    Terminal,
}

pub struct SettingsSheet {
    pub tab: SettingsTab,
    /// Which target the Bridges fields edit (not necessarily the active one).
    pub editing: String,
    pub pair: String,
    pub error: String,
    pub auth_reply: String,
    pub log_view: Option<LogView>,
}

/// Bridge-backed settings state that persists across sheet open/close.
#[derive(Default)]
pub struct SettingsLive {
    pub auth_status: HashMap<Backend, bool>,
    pub version_info: Option<Value>,
    pub setup_running: bool,
    pub setup_logs: String,
    pub auth_running: bool,
    pub auth_backend: Option<Backend>,
    pub auth_url: String,
    pub auth_url_auto: Option<String>,
    pub auth_url_manual: Option<String>,
    pub auth_prompt: Option<String>,
    pub auth_logs: String,
    pub logs_events: String,
    pub logs_terminal: String,
    pub terminal_log_enabled: bool,
    pub logs_loading: bool,
    pub termux_supported: bool,
    pub termux_applied: bool,
    pub termux_has_backup: bool,
    pub termux_theme: Option<String>,
    pub termux_busy: bool,
    pub termux_log: String,
    pub pairing_uri: Option<String>,
    pub pairing_is_lan: bool,
    pub pairing_primary_url: Option<String>,
}

impl SettingsLive {
    pub fn reset_for_target(&mut self) {
        *self = Self::default();
    }

    fn ingest_pairing(&mut self, p: &Value) {
        self.pairing_is_lan = p.get("isLan").and_then(Value::as_bool).unwrap_or(false);
        self.pairing_primary_url = p.get("primaryUrl").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
        self.pairing_uri = p.get("pairingUri").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    }

    pub fn ingest(&mut self, events: &[ClientEvent]) {
        for ev in events {
            let ClientEvent::Event { event, .. } = ev else { continue };
            match event {
                ServerEvent::Hello(h) => {
                    self.auth_status = h.auth_status.clone();
                    if h.version_info.is_some() {
                        self.version_info = h.version_info.clone();
                    }
                    self.termux_supported = h.platform != "win32";
                    if let Some(p) = &h.pairing {
                        self.ingest_pairing(p);
                    }
                }
                ServerEvent::Other { kind, value } => match kind.as_str() {
                    "bridge:versions" => {
                        if let Some(v) = value.get("versionInfo") {
                            self.version_info = Some(v.clone());
                        }
                    }
                    "setup:started" => {
                        self.setup_running = true;
                    }
                    "setup:log" => {
                        if let Some(t) = value.get("text").and_then(Value::as_str) {
                            self.setup_logs.push_str(t);
                            if self.setup_logs.len() > 8000 {
                                let cut = self.setup_logs.len() - 6000;
                                self.setup_logs = self.setup_logs[cut..].to_owned();
                            }
                        }
                    }
                    "setup:done" => {
                        self.setup_running = false;
                    }
                    "auth:status" => {
                        if let Some(obj) = value.get("authStatus").and_then(Value::as_object) {
                            for (k, v) in obj {
                                if let (Some(b), Some(ok)) = (Backend::parse(k), v.as_bool()) {
                                    self.auth_status.insert(b, ok);
                                }
                            }
                        }
                    }
                    "auth:url" => {
                        if let Some(url) = value.get("url").and_then(Value::as_str) {
                            self.auth_url = url.to_owned();
                            match value.get("kind").and_then(Value::as_str) {
                                Some("auto") => self.auth_url_auto = Some(url.to_owned()),
                                Some("manual") => self.auth_url_manual = Some(url.to_owned()),
                                _ => {}
                            }
                        }
                    }
                    "auth:prompt" => {
                        self.auth_prompt = value.get("prompt").and_then(Value::as_str).map(str::to_owned);
                    }
                    "auth:log" => {
                        if let Some(t) = value.get("text").and_then(Value::as_str) {
                            self.auth_logs.push_str(t);
                            if self.auth_logs.len() > 8000 {
                                let cut = self.auth_logs.len() - 6000;
                                self.auth_logs = self.auth_logs[cut..].to_owned();
                            }
                        }
                    }
                    "auth:done" | "auth:cancelled" => {
                        self.auth_running = false;
                        self.auth_prompt = None;
                        if let Some(obj) = value.get("authStatus").and_then(Value::as_object) {
                            for (k, v) in obj {
                                if let (Some(b), Some(ok)) = (Backend::parse(k), v.as_bool()) {
                                    self.auth_status.insert(b, ok);
                                }
                            }
                        }
                    }
                    "logs:content" => {
                        self.logs_loading = false;
                        self.logs_events = value.get("text").and_then(Value::as_str).unwrap_or("").to_owned();
                        self.logs_terminal = value.get("terminal").and_then(Value::as_str).unwrap_or("").to_owned();
                        self.terminal_log_enabled = value.get("terminalLogEnabled").and_then(Value::as_bool).unwrap_or(false);
                        if let Some(v) = value.get("versionInfo").filter(|x| !x.is_null()) {
                            self.version_info = Some(v.clone());
                        }
                    }
                    "logs:terminal_state" => {
                        self.terminal_log_enabled = value.get("terminalLogEnabled").and_then(Value::as_bool).unwrap_or(false);
                    }
                    "bridge:pairing_info" | "bridge:lan_enabling" => {
                        if let Some(p) = value.get("pairing") {
                            self.ingest_pairing(p);
                        }
                    }
                    "termux:appearance_status" | "termux:appearance_result" => {
                        self.termux_busy = false;
                        if let Some(v) = value.get("supported").and_then(Value::as_bool) {
                            self.termux_supported = v;
                        }
                        self.termux_applied = value.get("applied").and_then(Value::as_bool).unwrap_or(self.termux_applied);
                        self.termux_has_backup = value.get("hasBackup").and_then(Value::as_bool).unwrap_or(self.termux_has_backup);
                        self.termux_theme = value.get("theme").and_then(Value::as_str).map(str::to_owned);
                        if let Some(log) = value.get("log").and_then(Value::as_str) {
                            self.termux_log = log.to_owned();
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
}

impl OrbitApp {
    pub(crate) fn open_settings(&mut self, tab: SettingsTab) {
        self.dismiss_drawer();
        self.composer.close_popups();
        if self.conn.status() == Status::Connected && tab == SettingsTab::Look {
            self.conn.send(request::termux_appearance_status());
        }
        self.sheet = Some(SettingsSheet {
            tab,
            editing: self.settings.active_target.clone(),
            pair: String::new(),
            error: String::new(),
            auth_reply: String::new(),
            log_view: None,
        });
    }

    pub(crate) fn close_sheet(&mut self, ctx: &egui::Context) {
        self.sheet = None;
        self.save_if_due(ctx, true);
    }

    pub(crate) fn start_auth(&mut self, backend: Backend) {
        if backend == Backend::Local {
            self.toast("Local LLM needs no login");
            return;
        }
        self.settings_live.auth_running = true;
        self.settings_live.auth_backend = Some(backend);
        self.settings_live.auth_url.clear();
        self.settings_live.auth_url_auto = None;
        self.settings_live.auth_url_manual = None;
        self.settings_live.auth_prompt = None;
        self.settings_live.auth_logs = format!("Starting {} sign-in…\n", backend.as_str());
        self.conn.send(request::auth_start(backend));
    }

    pub(crate) fn settings_sheet(&mut self, ctx: &egui::Context, screen: Rect, safe: Rect, pal: &Palette) {
        let top = safe.top() + (screen.height() * 0.06).max(8.0);
        let sheet_rect = Rect::from_min_max(
            pos2((screen.center().x - 260.0).max(screen.left()), top),
            pos2((screen.center().x + 260.0).min(screen.right()), safe.bottom()),
        );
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
        egui::Area::new(egui::Id::unique("settings-sheet")).order(egui::Order::Foreground).fixed_pos(sheet_rect.min).show(ctx, |ui| {
            ui.set_clip_rect(sheet_rect.expand(2.0));
            let painter = ui.painter().clone();
            let r = egui::CornerRadius { nw: 22, ne: 22, sw: 0, se: 0 };
            let bg = if self.settings.theme.is_light() {
                style::lerp(pal.bg[0], Color32::WHITE, 0.55)
            } else {
                style::lerp(pal.bg[0], Color32::from_rgb(0x0b, 0x0d, 0x1c), 0.35)
            };
            painter.rect_filled(sheet_rect, r, bg);
            painter.rect_stroke(sheet_rect, r, egui::Stroke::new(1.0, style::BORDER), egui::StrokeKind::Inside);
            style::gradient_rect(&painter, Rect::from_min_size(sheet_rect.min + vec2(18.0, 0.0), vec2(sheet_rect.width() - 36.0, 2.0)), 1.0, pal.agent[0], pal.agent[2]);
            let inner = sheet_rect.shrink2(vec2(16.0, 0.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.add_space(10.0);
                let (h, _) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0), egui::Sense::hover());
                ui.painter().rect_filled(Rect::from_center_size(h.center(), vec2(40.0, 4.0)), 2.0, style::BORDER_STRONG);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Settings").size(21.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), egui::Sense::click());
                        style::paint_icon(ui.painter(), Icon::Close, r.center(), 16.0, style::TEXT_SECONDARY);
                        close = resp.on_hover_text("Close").clicked();
                    });
                });
                ui.add_space(4.0);
                let mut active_tab = self.sheet.as_ref().map(|s| s.tab).unwrap_or(SettingsTab::Bridges);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for tab in SettingsTab::ALL {
                        if pill(ui, tab.label(), None, active_tab == tab, pal).clicked() {
                            active_tab = tab;
                            if let Some(s) = self.sheet.as_mut() {
                                s.tab = tab;
                            }
                            if tab == SettingsTab::Look && self.conn.status() == Status::Connected {
                                self.conn.send(request::termux_appearance_status());
                            }
                        }
                    }
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical().id_salt(("settings-scroll", active_tab)).auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    match active_tab {
                        SettingsTab::Accounts => self.accounts_tab(ui, pal),
                        SettingsTab::Bridges => self.bridges_tab(ui, pal),
                        SettingsTab::Look => self.look_tab(ui, pal),
                        SettingsTab::Diagnostics => self.diagnostics_tab(ui, pal),
                    }
                    ui.add_space(24.0);
                });
            });
        });
        if close {
            self.close_sheet(ctx);
        }
    }

    fn accounts_tab(&mut self, ui: &mut Ui, pal: &Palette) {
        let connected = self.conn.status() == Status::Connected;
        let ctx = ui.ctx().clone();
        card(ui, pal, None, |ui| {
            ui.label(RichText::new("Agent accounts (Sign in)").size(14.0).strong());
            let agents = [
                (Backend::Agy, "Antigravity (agy)"),
                (Backend::Claude, "Claude Code"),
                (Backend::Codex, "OpenAI Codex"),
            ];
            for (b, label) in agents {
                let signed_in = self.settings_live.auth_status.get(&b).copied().unwrap_or(false);
                let installed = self
                    .settings_live
                    .version_info
                    .as_ref()
                    .and_then(|v| v.get("agents"))
                    .and_then(|a| a.get(b.as_str()))
                    .and_then(|info| info.get("installed"))
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| self.conn.hello.as_ref().and_then(|h| h.available.get(&b).copied()).unwrap_or(false));
                let cli_ver = self
                    .settings_live
                    .version_info
                    .as_ref()
                    .and_then(|v| v.get("agents"))
                    .and_then(|a| a.get(b.as_str()))
                    .and_then(|info| info.get("version"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let is_running = self.settings_live.auth_running && self.settings_live.auth_backend == Some(b);

                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(style::SURFACE)
                    .stroke(egui::Stroke::new(1.0, style::BORDER))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(label).size(13.5).strong());
                        let auth_text = if is_running {
                            "Signing in…"
                        } else if signed_in {
                            "Signed in"
                        } else {
                            "Not signed in"
                        };
                        let inst_text = if installed {
                            match cli_ver.as_deref() {
                                Some(v) if !v.is_empty() => format!("Installed · v{v}"),
                                _ => "Installed".into(),
                            }
                        } else {
                            "Not installed".into()
                        };
                        ui.label(RichText::new(format!("{auth_text} · {inst_text}")).size(12.0).color(style::TEXT_SECONDARY));
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            let setup_label = if installed { "Update" } else { "Install" };
                            let setup_kind = if installed { ButtonKind::Secondary } else { ButtonKind::Primary };
                            if button(ui, setup_kind, None, setup_label, pal, connected && !self.settings_live.setup_running).clicked() {
                                self.settings_live.setup_running = true;
                                self.settings_live.setup_logs = format!("{} {label}…\n", if installed { "Updating" } else { "Installing" });
                                let msg = if installed { request::setup_update(b) } else { request::setup_install(b) };
                                self.conn.send(msg);
                            }
                            let auth_btn = if signed_in { "Re-auth" } else { "Sign in" };
                            if button(ui, ButtonKind::Primary, None, auth_btn, pal, connected && !self.settings_live.auth_running).clicked() {
                                self.start_auth(b);
                            }
                        });
                    });
            }
        });

        if self.settings_live.setup_running || !self.settings_live.setup_logs.is_empty() {
            card(ui, pal, None, |ui| {
                ui.label(RichText::new(if self.settings_live.setup_running { "Installing / updating…" } else { "Last install / update" }).size(13.0).strong());
                egui::ScrollArea::vertical().id_salt("setup-logs").max_height(140.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&self.settings_live.setup_logs).size(11.0).monospace().color(style::TEXT_SECONDARY)).wrap());
                });
            });
        }

        if self.settings_live.auth_running || !self.settings_live.auth_url.is_empty() || !self.settings_live.auth_logs.is_empty() {
            card(ui, pal, Some(style::INFO), |ui| {
                ui.label(RichText::new("Sign-in session").size(13.5).strong());
                if !self.settings_live.auth_url.is_empty() {
                    let prefer_auto = self.settings.active().is_this_phone();
                    let primary = if prefer_auto {
                        self.settings_live.auth_url_auto.as_deref().or(self.settings_live.auth_url_manual.as_deref())
                    } else {
                        self.settings_live.auth_url_manual.as_deref().or(self.settings_live.auth_url_auto.as_deref())
                    }
                    .unwrap_or(&self.settings_live.auth_url)
                    .to_owned();
                    let secondary = if Some(primary.as_str()) == self.settings_live.auth_url_auto.as_deref() {
                        self.settings_live.auth_url_manual.clone()
                    } else {
                        self.settings_live.auth_url_auto.clone()
                    };
                    ui.horizontal_wrapped(|ui| {
                        if button(ui, ButtonKind::Primary, None, "Open sign-in page", pal, true).clicked() {
                            platform::open_url(&ctx, &primary);
                        }
                        if button(ui, ButtonKind::Secondary, None, "Copy link", pal, true).clicked() {
                            platform::copy_to_clipboard(&ctx, &primary);
                            self.toast("Copied sign-in link");
                        }
                        if let Some(sec) = secondary {
                            let label = if Some(sec.as_str()) == self.settings_live.auth_url_manual.as_deref() {
                                "Use a code instead"
                            } else {
                                "Auto sign-in link"
                            };
                            if button(ui, ButtonKind::Ghost, None, label, pal, true).clicked() {
                                platform::open_url(&ctx, &sec);
                            }
                        }
                    });
                }
                if !self.settings_live.auth_logs.is_empty() {
                    egui::ScrollArea::vertical().id_salt("auth-logs").max_height(130.0).auto_shrink([false, true]).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(&self.settings_live.auth_logs).size(11.0).monospace().color(style::TEXT_SECONDARY)).wrap());
                    });
                }
                if self.settings_live.auth_running
                    && let Some(b) = self.settings_live.auth_backend
                {
                    if b == Backend::Claude
                        && let Some(prompt) = self.settings_live.auth_prompt.as_deref()
                        && prompt != "code"
                    {
                        let label = match prompt {
                            "theme" => "Use default theme",
                            "method" => "Use Claude subscription",
                            _ => "Retry Claude sign-in",
                        };
                        if button(ui, ButtonKind::Secondary, None, label, pal, true).clicked() {
                            self.settings_live.auth_prompt = None;
                            self.conn.send(request::auth_input(Backend::Claude, ""));
                        }
                    }
                    let show_code = b != Backend::Claude || self.settings_live.auth_prompt.as_deref() == Some("code");
                    if show_code
                        && let Some(sheet) = self.sheet.as_mut()
                    {
                        let opts = TextFieldOptions {
                            hint: "Paste auth code (if prompted)…",
                            kind: FieldKind::Secret,
                            accent: pal.agent[1],
                            font_size: 13.5,
                            ..Default::default()
                        };
                        let out = field_box(ui, false, pal, |ui| text_field(ui, "auth-code", &mut sheet.auth_reply, &opts));
                        let can_send = !sheet.auth_reply.trim().is_empty();
                        let send_clicked = button(ui, ButtonKind::Secondary, None, "Send", pal, can_send).clicked() || out.submitted;
                        if send_clicked && can_send {
                            let code = sheet.auth_reply.trim().to_owned();
                            sheet.auth_reply.clear();
                            self.settings_live.auth_prompt = None;
                            self.conn.send(request::auth_input(b, &code));
                        }
                    }
                    if button(ui, ButtonKind::Ghost, None, "Stop", pal, true).clicked() {
                        self.settings_live.auth_running = false;
                        self.settings_live.auth_prompt = None;
                        self.conn.send(request::auth_cancel(b));
                    }
                }
            });
        }
    }

    fn bridges_tab(&mut self, ui: &mut Ui, pal: &Palette) {
        let ctx = ui.ctx().clone();
        let Some(sheet) = self.sheet.as_mut() else { return };
        if self.settings.target(&sheet.editing).is_none() {
            sheet.editing = self.settings.active_target.clone();
        }
        let editing = sheet.editing.clone();
        let mut changed = false;

        card(ui, pal, None, |ui| {
            ui.label(RichText::new("Bridge peers & pairing auth").size(14.0).strong());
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
                    self.settings_live.reset_for_target();
                    self.conn.connect(&target, &ctx);
                    changed = true;
                }
                if is_active && button(ui, ButtonKind::Secondary, Some(Icon::Refresh), "Reconnect", pal, true).clicked() {
                    self.conn.connect(&target, &ctx);
                }
            });
        });

        card(ui, pal, None, |ui| {
            ui.label(RichText::new("Pair another device (QR code)").size(14.0).strong());
            let live_uri = (is_active && self.conn.status() == Status::Connected)
                .then_some(self.settings_live.pairing_uri.as_deref())
                .flatten();
            let pairing_uri = live_uri.map(str::to_owned).unwrap_or_else(|| target.pairing_link());
            if target.is_localhost() && live_uri.is_none() {
                ui.add(
                    egui::Label::new(
                        RichText::new("This target uses localhost. Enable LAN hosting or set a LAN/Tailscale URL so another device can reach it.")
                            .size(11.5)
                            .color(style::TEXT_MUTED),
                    )
                    .wrap(),
                );
            }
            paint_qr_code(ui, &pairing_uri);
            ui.add(egui::Label::new(RichText::new(&pairing_uri).size(10.5).monospace().color(style::TEXT_MUTED)).wrap());
            ui.horizontal_wrapped(|ui| {
                if button(ui, ButtonKind::Secondary, None, "Copy pairing link", pal, true).clicked() {
                    platform::copy_to_clipboard(&ctx, &pairing_uri);
                    self.toast("Copied pairing link");
                }
                if is_active
                    && self.conn.status() == Status::Connected
                    && !self.settings_live.pairing_is_lan
                    && button(ui, ButtonKind::Primary, None, "Enable LAN hosting", pal, true).clicked()
                {
                    self.conn.send(request::bridge_enable_lan());
                    self.toast("Enabling LAN hosting…");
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
            let field = |ui: &mut Ui, salt: &str, label: &str, hint: &str, kind: FieldKind, value: &mut String| {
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
                ui.label(RichText::new("Termux").size(14.0).strong());
                ui.label(RichText::new("The Phone bridge runs in Termux. Orbit starts it when it connects.").size(12.5).color(style::TEXT_SECONDARY));
                ui.horizontal_wrapped(|ui| {
                    if button(ui, ButtonKind::Secondary, Some(Icon::Refresh), "Restart bridge", pal, true).clicked() {
                        let ok = target.id == settings::PHONE_ID && self.conn.start_termux(&target, &ctx, true);
                        let ok = ok || platform::start_termux_bridge(true);
                        self.toast(if ok { "Sent restart command to Termux" } else { "Could not reach Termux" });
                    }
                    if button(ui, ButtonKind::Secondary, None, "Set up Termux", pal, true).clicked() {
                        let ok = platform::bootstrap_termux();
                        self.toast(if ok { "Setting up Termux: watch it in Termux" } else { "Could not start the Termux setup" });
                    }
                    if button(ui, ButtonKind::Ghost, None, "Open Termux", pal, true).clicked() {
                        platform::open_termux();
                    }
                });
            });
        }

        if changed {
            self.mark_dirty();
        }
    }

    fn look_tab(&mut self, ui: &mut Ui, pal: &Palette) {
        let mut changed = false;
        card(ui, pal, None, |ui| {
            ui.label(RichText::new("Appearance & Typography").size(14.0).strong());
            field_label(ui, "Color theme");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for t in ThemeMode::ALL {
                    if pill(ui, t.label(), None, self.settings.theme == t, pal).clicked() {
                        self.settings.theme = t;
                        changed = true;
                    }
                }
            });

            if self.settings.theme == ThemeMode::Custom {
                ui.add_space(4.0);
                let field = |ui: &mut Ui, id: &str, label: &str, val: &mut String| {
                    field_label(ui, label);
                    let opts = TextFieldOptions { hint: "#32303c", kind: FieldKind::Url, accent: pal.agent[1], font_size: 13.0, ..Default::default() };
                    field_box(ui, false, pal, |ui| text_field(ui, id, val, &opts)).changed
                };
                changed |= field(ui, "custom-bg", "Background hex", &mut self.settings.custom_palette.bg);
                changed |= field(ui, "custom-surface", "Surface hex", &mut self.settings.custom_palette.surface);
                changed |= field(ui, "custom-accent", "Accent hex", &mut self.settings.custom_palette.accent);
                changed |= field(ui, "custom-text", "Text hex", &mut self.settings.custom_palette.text);
            }

            ui.add_space(6.0);
            field_label(ui, "Font");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (f, name) in [(FontMode::Default, "Orbit (Default)"), (FontMode::System, "System font")] {
                    if pill(ui, name, None, self.settings.font == f, pal).clicked() {
                        self.settings.font = f;
                        changed = true;
                    }
                }
            });

            ui.add_space(6.0);
            field_label(ui, "Effects");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (e, name) in [(Effects::Full, "Full"), (Effects::Fast, "Fast")] {
                    if pill(ui, name, None, self.settings.effects() == e, pal).clicked() {
                        self.settings.set_effects(e);
                        changed = true;
                    }
                }
            });
            let fx_hint = if self.settings.effects() == Effects::Full {
                "Smooth OKLCH colour springs and moving decorations."
            } else {
                "Instant colour switches and static decoration, for smoother scrolling."
            };
            ui.label(RichText::new(fx_hint).size(11.5).color(style::TEXT_MUTED));

            ui.add_space(6.0);
            field_label(ui, "Agent colours");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (on, name) in [(true, "On"), (false, "Off")] {
                    if pill(ui, name, None, self.settings.follow_agent == on, pal).clicked() {
                        self.settings.follow_agent = on;
                        changed = true;
                    }
                }
            });
            let base_name = if self.settings.theme == ThemeMode::LightColor { "Local (Aurora default)" } else { "Orbit blue (agy)" };
            ui.label(RichText::new(format!("When off, every agent uses this theme's base palette: {base_name}.")).size(11.5).color(style::TEXT_MUTED));
        });

        // Optional Termux appearance setup (installs Starship, ble.sh, eza/bat/fzf/fastfetch + Orbit palette with backup/restore)
        let connected = self.conn.status() == Status::Connected;
        if self.settings_live.termux_supported || self.settings.active().kind == TargetKind::Phone {
            card(ui, pal, None, |ui| {
                ui.label(RichText::new("Termux appearance (optional)").size(14.0).strong());
                ui.add(egui::Label::new(
                    RichText::new("Installs Starship, ble.sh, and shell rice packages (eza, bat, fzf, fastfetch), sets up ~/.bashrc and ~/.bash_profile, and syncs Termux + prompt colors to your theme and active agent. Backs up existing configs before changing them.")
                        .size(12.0)
                        .color(style::TEXT_SECONDARY),
                ).wrap());
                let status_line = if self.settings_live.termux_applied {
                    format!("Applied ({}) · original backup preserved", self.settings_live.termux_theme.as_deref().unwrap_or("orbit"))
                } else if self.settings_live.termux_has_backup {
                    "Backup available".into()
                } else {
                    "Not applied".into()
                };
                ui.label(RichText::new(status_line).size(11.5).color(style::TEXT_MUTED));
                ui.horizontal_wrapped(|ui| {
                    let apply_label = if self.settings_live.termux_busy {
                        "Installing & applying…"
                    } else if self.settings_live.termux_applied {
                        "Reinstall / reapply rice"
                    } else {
                        "Install & apply rice"
                    };
                    if button(ui, ButtonKind::Primary, None, apply_label, pal, connected && !self.settings_live.termux_busy).clicked() {
                        self.send_termux_appearance(pal, false);
                    }
                    if button(ui, ButtonKind::Secondary, None, "Restore backup", pal, connected && self.settings_live.termux_has_backup && !self.settings_live.termux_busy).clicked() {
                        self.settings_live.termux_busy = true;
                        self.conn.send(request::termux_appearance_restore());
                    }
                });
                if !self.settings_live.termux_log.is_empty() {
                    egui::ScrollArea::vertical().id_salt("termux-appearance-log").max_height(110.0).auto_shrink([false, true]).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(&self.settings_live.termux_log).size(11.0).monospace().color(style::TEXT_SECONDARY)).wrap());
                    });
                }
            });
        }

        if changed {
            self.mark_dirty();
            if connected && self.settings_live.termux_applied && !self.settings_live.termux_busy {
                self.send_termux_appearance(pal, true);
            }
        }
    }

    pub(crate) fn send_termux_appearance(&mut self, pal: &Palette, sync_only: bool) {
        self.settings_live.termux_busy = !sync_only;
        let hex = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
        let is_light = self.settings.theme.is_light();
        let bg = if is_light {
            style::lerp(pal.bg[0], Color32::WHITE, 0.45)
        } else {
            style::lerp(pal.bg[0], Color32::from_rgb(0x07, 0x09, 0x10), 0.55)
        };
        let fg = if is_light {
            Color32::from_rgb(0x16, 0x1a, 0x33)
        } else {
            Color32::from_rgb(0xe6, 0xeb, 0xff)
        };
        let pal_json = serde_json::json!({
            "bg": hex(bg),
            "fg": hex(fg),
            "accent": hex(pal.agent[0]),
            "accent2": hex(pal.agent[1]),
            "accent3": hex(pal.agent[2]),
        });
        self.conn.send(request::termux_appearance_apply(
            self.settings.theme.id(),
            self.settings.agent.as_str(),
            Some(pal_json),
            sync_only,
        ));
    }

    fn diagnostics_tab(&mut self, ui: &mut Ui, pal: &Palette) {
        let connected = self.conn.status() == Status::Connected;
        let ctx = ui.ctx().clone();
        card(ui, pal, None, |ui| {
            ui.label(RichText::new("Diagnostics").size(14.0).strong());
            ui.add(egui::Label::new(
                RichText::new("The event log records agent CLI checks, installs, sign-ins and crashes. The terminal log records TUI, editor and shell tab output.")
                    .size(12.0)
                    .color(style::TEXT_SECONDARY),
            ).wrap());
            let mut rec = self.settings_live.terminal_log_enabled;
            if ui.add_enabled(connected, egui::Checkbox::new(&mut rec, "Record terminal sessions to a separate log")).changed() {
                self.settings_live.terminal_log_enabled = rec;
                self.conn.send(request::logs_set_terminal(rec));
            }
            let current_view = self.sheet.as_ref().and_then(|s| s.log_view);
            ui.horizontal_wrapped(|ui| {
                let ev_kind = if current_view == Some(LogView::Events) { ButtonKind::Primary } else { ButtonKind::Secondary };
                if button(ui, ev_kind, None, "Event log", pal, connected && !self.settings_live.logs_loading).clicked()
                    && let Some(s) = self.sheet.as_mut()
                {
                    if s.log_view == Some(LogView::Events) {
                        s.log_view = None;
                    } else {
                        s.log_view = Some(LogView::Events);
                        self.settings_live.logs_loading = true;
                        self.conn.send(request::logs_read());
                    }
                }
                let term_kind = if current_view == Some(LogView::Terminal) { ButtonKind::Primary } else { ButtonKind::Secondary };
                if button(ui, term_kind, None, "Terminal log", pal, connected && !self.settings_live.logs_loading).clicked()
                    && let Some(s) = self.sheet.as_mut()
                {
                    if s.log_view == Some(LogView::Terminal) {
                        s.log_view = None;
                    } else {
                        s.log_view = Some(LogView::Terminal);
                        self.settings_live.logs_loading = true;
                        self.conn.send(request::logs_read());
                    }
                }
                if let Some(view) = current_view
                    && button(ui, ButtonKind::Ghost, None, "Copy", pal, true).clicked()
                {
                    let text = match view {
                        LogView::Events => self.settings_live.logs_events.clone(),
                        LogView::Terminal => self.settings_live.logs_terminal.clone(),
                    };
                    platform::copy_to_clipboard(&ctx, &text);
                    self.toast("Copied log");
                }
            });
            if let Some(view) = self.sheet.as_ref().and_then(|s| s.log_view) {
                let text = match view {
                    LogView::Events => {
                        if self.settings_live.logs_events.is_empty() { "(empty)" } else { &self.settings_live.logs_events }
                    }
                    LogView::Terminal => {
                        if !self.settings_live.logs_terminal.is_empty() {
                            &self.settings_live.logs_terminal
                        } else if !self.settings_live.terminal_log_enabled {
                            "Terminal logging is off. Turn it on above, then use a terminal tab."
                        } else {
                            "(empty)"
                        }
                    }
                };
                egui::ScrollArea::vertical().id_salt(("diag-log", view)).max_height(180.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(text).size(11.0).monospace().color(style::TEXT_SECONDARY)).wrap());
                });
            }
        });

        card(ui, pal, None, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("System & versions").size(14.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, ButtonKind::Ghost, Some(Icon::Refresh), "Refresh", pal, connected).clicked() {
                        self.conn.send(request::versions_refresh());
                        self.toast("Refreshing versions…");
                    }
                });
            });
            ui.label(RichText::new("Orbit Native: v1.2.0").size(12.0).monospace());
            if let Some(h) = &self.conn.hello {
                ui.label(RichText::new(format!("Bridge: v{} · {} ({})", h.version, h.host, h.platform)).size(12.0).monospace());
            } else {
                ui.label(RichText::new("Bridge: Offline").size(12.0).monospace().color(style::TEXT_MUTED));
            }
            if let Some(v) = &self.settings_live.version_info {
                if let Some(tv) = v.get("termuxVersion").and_then(Value::as_str) {
                    ui.label(RichText::new(format!("Termux: {tv}")).size(12.0).monospace());
                }
                if let Some(agents) = v.get("agents").and_then(Value::as_object) {
                    for (b, name) in [(Backend::Agy, "agy"), (Backend::Claude, "Claude"), (Backend::Codex, "Codex"), (Backend::Local, "Local")] {
                        if let Some(info) = agents.get(b.as_str()) {
                            let inst = info.get("installed").and_then(Value::as_bool).unwrap_or(false);
                            let ver = info.get("version").and_then(Value::as_str).unwrap_or(if inst { "Installed" } else { "Not installed" });
                            ui.label(RichText::new(format!("  {name}: {ver}")).size(11.5).monospace().color(if inst { style::SUCCESS } else { style::TEXT_MUTED }));
                        }
                    }
                }
            }
            let (fps, worst) = self.frame_stats();
            ui.label(RichText::new(format!("Renderer: {fps:.0} fps · worst frame {worst:.0} ms")).size(11.5).monospace().color(style::TEXT_MUTED));
        });
    }
}

/// Draws a crisp, scanner-friendly QR code (dark modules on a white quiet zone) for `data`.
fn paint_qr_code(ui: &mut Ui, data: &str) {
    let Ok(code) = qrcode::QrCode::new(data.as_bytes()) else {
        ui.label(RichText::new("Could not encode QR code").size(12.0).color(style::DANGER));
        return;
    };
    let n = code.width();
    let quiet = 4usize;
    let total = n + quiet * 2;
    let side = ui.available_width().clamp(140.0, 210.0);
    let cell = (side / total as f32).floor().max(2.0);
    let exact = cell * total as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(exact, exact), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, Color32::WHITE);
    for y in 0..n {
        for x in 0..n {
            if code[(x, y)] == qrcode::Color::Dark {
                let min = pos2(rect.left() + (x + quiet) as f32 * cell, rect.top() + (y + quiet) as f32 * cell);
                painter.rect_filled(Rect::from_min_size(min, vec2(cell, cell)), 0.0, Color32::BLACK);
            }
        }
    }
}
