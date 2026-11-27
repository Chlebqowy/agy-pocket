//! Orbit's left navigation. Layout follows the drawer in web/src/styles.css.

use crate::connection::{SessionChange, Status};
use crate::settings::{BridgeTarget, TargetKind};
use crate::style::{self, Icon, Palette};
use crate::text_field::{TextFieldOptions, text_field};
use crate::{OrbitApp, agent_of, agent_short, backdrop, platform};
use egui::{Align2, Color32, FontId, Pos2, Rect, Response, Stroke, Ui, Vec2, pos2, vec2};
use orbit_proto::{Backend, SessionMeta, request};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PAD: f32 = 16.0;
const GAP: f32 = 8.0;
const TIGHT: f32 = 4.0;
const SMALL_RADIUS: f32 = 8.0;
const ROW_RADIUS: f32 = 14.0;
const FOOT_HEIGHT: f32 = 56.0;
const DELETE_WINDOW: Duration = Duration::from_millis(3500);

#[derive(Default)]
pub(crate) struct DrawerState {
    rename: Option<Rename>,
    armed_delete: Option<(String, Instant)>,
}

impl DrawerState {
    pub(crate) fn cancel_rename(&mut self) -> bool {
        self.rename.take().is_some()
    }
}

struct Rename {
    id: String,
    title: String,
    focus: bool,
}

impl OrbitApp {
    pub(crate) fn dismiss_drawer(&mut self) {
        self.drawer_open = false;
        self.drawer = DrawerState::default();
    }

    pub(crate) fn handle_session_result(&mut self) {
        match self.conn.session_result.take() {
            Some(Ok(SessionChange::Created(id))) => {
                self.select_session(&id);
                self.dismiss_drawer();
                if let Some((backend, text)) = self.pending_prompt.take() {
                    self.chat.attach_new_session(self.conn.origin, &id, backend);
                    self.send_prompt_to_session(&id, backend, &text);
                } else {
                    self.chat.attach_new_session(self.conn.origin, &id, self.settings.agent);
                }
            }
            Some(Ok(SessionChange::Renamed)) => {
                self.drawer.rename = None;
                self.toast("Session renamed");
            }
            Some(Ok(SessionChange::Deleted)) => self.toast("Session deleted"),
            Some(Err(error)) => {
                if self.pending_prompt.take().is_some() {
                    self.chat.fail_prompt(&error);
                }
                self.toast(error);
            }
            None => {}
        }
    }

    pub(crate) fn new_session(&mut self) {
        self.new_session_for(self.settings.agent);
    }

    pub(crate) fn new_session_for(&mut self, backend: Backend) {
        let cwd = self.settings.active().default_workspace.trim();
        let mode = crate::composer::agent_mode(backend, &self.composer.mode_pref).id.to_owned();
        let model = self.composer.selected_model(backend, None).to_owned();
        let effort = crate::composer::default_efforts_for(backend).map(|_| self.composer.effort_pref.clone());
        self.conn.change_session(request::new_session(&request::NewSession {
            backend,
            cwd: (!cwd.is_empty()).then(|| cwd.to_owned()),
            mode: Some(mode),
            model: Some(model),
            effort,
            ..Default::default()
        }));
    }

    fn select_session(&mut self, id: &str) {
        if let Some(session) = self.conn.sessions.iter().find(|s| s.id == id) {
            self.active_session = Some(id.to_owned());
            self.settings.agent = session.backend();
            self.mark_dirty();
        }
    }

    pub(crate) fn sessions_drawer(&mut self, ctx: &egui::Context, screen: Rect, safe: Rect, pal: &Palette) {
        let width = (screen.width() * 0.86).min(304.0);
        let panel = Rect::from_min_size(screen.min, vec2(width, screen.height()));
        let id = egui::Id::unique("navigation-drawer");
        let area = egui::Area::new(id)
            .kind(egui::UiKind::Modal)
            .order(egui::Order::Foreground)
            .sense(egui::Sense::hover())
            .fixed_pos(panel.min)
            .constrain(false)
            .default_size(panel.size());
        let modal = egui::Modal::new(id).area(area).frame(egui::Frame::NONE).show(ctx, |ui| {
            ui.set_min_size(panel.size());
            ui.set_clip_rect(panel);
            ui.spacing_mut().item_spacing = vec2(GAP, 0.0);
            self.drawer_background(ui, panel, pal);

            let left = safe.left().max(panel.left()) + PAD;
            let right = panel.right() - PAD;
            let top = safe.top().max(panel.top() + 12.0);
            let footer = panel.bottom().min(safe.bottom()) - FOOT_HEIGHT;
            let content = Rect::from_min_max(pos2(left, top), pos2(right, footer.max(top)));
            let close = ui
                .scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
                    let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), egui::Sense::hover());
                    style::paint_orbit_mark(ui.painter(), header.left_center() + vec2(16.0, 0.0), 32.0, pal);
                    line(ui, Rect::from_min_max(header.min + vec2(44.0, 0.0), header.max), "Orbit", 20.0, pal.agent[0], true, false);
                    let close_rect = Rect::from_center_size(header.right_center() - vec2(18.0, 0.0), Vec2::splat(36.0));
                    let close = icon_button(ui, close_rect, "Close navigation", Icon::Close, true, style::TEXT_SECONDARY).clicked();
                    ui.add_space(PAD);
                    egui::ScrollArea::vertical().max_height(ui.available_height()).auto_shrink([false, false]).show(ui, |ui| {
                        self.drawer_switches(ui, pal);
                        ui.add_space(PAD);
                        divider(ui, panel);
                        ui.add_space(12.0);
                        self.drawer_sessions(ui, pal);
                    });
                    close
                })
                .inner;

            let footer_rect = Rect::from_min_max(pos2(left, footer), pos2(right, safe.bottom()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(footer_rect), |ui| self.drawer_footer(ui, panel, pal));
            close
        });
        if modal.inner || modal.should_close() {
            self.dismiss_drawer();
        }
    }

    fn drawer_background(&mut self, ui: &Ui, panel: Rect, pal: &Palette) {
        let tint = |base, colour, amount| style::lerp(base, colour, amount);
        let base = Color32::from_rgb(19, 15, 30);
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(panel.left_top(), tint(pal.bg[0], pal.agent[0], 0.24));
        mesh.colored_vertex(panel.right_top(), tint(base, pal.bg[0], 0.75));
        mesh.colored_vertex(panel.left_bottom(), tint(base, pal.bg[0], 0.70));
        mesh.colored_vertex(panel.right_bottom(), tint(pal.bg[0], pal.agent[2], 0.22));
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 3, 2);
        ui.painter().add(egui::Shape::mesh(mesh));
        self.draw_sidebar_blobs(ui, panel);
        let edge = Rect::from_min_max(panel.right_top() - vec2(1.0, 0.0), panel.right_bottom());
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(edge.left_top(), pal.agent[0]);
        mesh.colored_vertex(edge.right_top(), pal.agent[0]);
        mesh.colored_vertex(edge.left_bottom(), pal.agent[1]);
        mesh.colored_vertex(edge.right_bottom(), pal.agent[1]);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 3, 2);
        ui.painter().add(egui::Shape::mesh(mesh));
    }

    fn drawer_switches(&mut self, ui: &mut Ui, pal: &Palette) {
        let targets = &self.settings.targets;
        let mut switch_to = None;
        let mut link = false;
        if targets.len() <= 2 {
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), egui::Sense::hover());
            paint_panel(ui, bar, ROW_RADIUS, style::SURFACE_RAISED, style::BORDER);
            let inner = bar.shrink(TIGHT);
            let width = inner.width() / (targets.len() + 1) as f32;
            for (index, target) in targets.iter().enumerate() {
                let rect = Rect::from_min_size(inner.min + vec2(index as f32 * width, 0.0), vec2(width, inner.height()));
                let selected = target.id == self.settings.active_target;
                if toggle(ui, rect, &target.label, target_icon(target), selected, pal).clicked() && !selected {
                    switch_to = Some(target.clone());
                }
            }
            let rect = Rect::from_min_size(inner.right_top() - vec2(width, 0.0), vec2(width, inner.height()));
            link = toggle(ui, rect, "Link", Icon::Phone, false, pal).clicked();
        } else {
            ui.horizontal_wrapped(|ui| {
                for target in targets {
                    let selected = target.id == self.settings.active_target;
                    let label = &target.label;
                    if style::pill(ui, label, Some(target_icon(target)), selected, pal).clicked() && !selected {
                        switch_to = Some(target.clone());
                    }
                }
            });
        }
        if let Some(target) = switch_to {
            self.settings.active_target = target.id.clone();
            self.active_session = None;
            self.drawer = DrawerState::default();
            if target.kind == TargetKind::Phone && self.settings.agent == Backend::Local {
                self.settings.agent = Backend::Agy;
            }
            self.conn.connect(&target, ui.ctx());
            self.mark_dirty();
        }
        if link {
            self.open_settings(crate::settings_ui::SettingsTab::Bridges);
        }

        ui.add_space(GAP);
        let count = if self.settings.active().kind == TargetKind::Pc { 4 } else { 3 };
        for agents in Backend::ALL[..count].chunks(2) {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), egui::Sense::hover());
            let width = (row.width() - GAP) / 2.0;
            for (column, &agent) in agents.iter().enumerate() {
                let tile = Rect::from_min_size(row.min + vec2(column as f32 * (width + GAP), 0.0), vec2(width, row.height()));
                let selected = self.settings.agent == agent;
                if self.agent_tile(ui, tile, agent, selected).clicked() && !selected {
                    self.settings.agent = agent;
                    self.active_session = None;
                    self.mark_dirty();
                }
            }
            ui.add_space(GAP);
        }
        let target = self.settings.active();
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), egui::Sense::hover());
        let eye = Rect::from_min_max(row.right_top() - vec2(28.0, 0.0), row.right_bottom());
        let address = if target.hide_url { "Address hidden" } else { &target.url };
        line(ui, Rect::from_min_max(row.min, eye.left_bottom() - vec2(TIGHT, 0.0)), address, 11.0, style::TEXT_MUTED, false, true);
        let (label, icon) = if target.hide_url { ("Show bridge address", Icon::Eye) } else { ("Hide bridge address", Icon::EyeOff) };
        if icon_button(ui, eye, label, icon, true, style::TEXT_MUTED).clicked() {
            let id = target.id.clone();
            if let Some(target) = self.settings.target_mut(&id) {
                target.hide_url = !target.hide_url;
                self.mark_dirty();
            }
        }
    }

    fn agent_tile(&self, ui: &mut Ui, rect: Rect, agent: Backend, selected: bool) -> Response {
        let colours = agent_palette(agent);
        let resp = choice(ui, rect, agent_short(agent), selected);
        if selected {
            style::gradient_rect(ui.painter(), rect, SMALL_RADIUS, colours.fill[0], colours.fill[1]);
        } else {
            style::gradient_rect(ui.painter(), rect, SMALL_RADIUS, style::alpha(colours.agent[0], 0.1), style::alpha(colours.agent[1], 0.06));
            ui.painter().rect_stroke(rect, SMALL_RADIUS, Stroke::new(1.0, style::BORDER), egui::StrokeKind::Inside);
        }
        let inner = rect.shrink2(vec2(GAP, TIGHT));
        let top = Rect::from_min_max(inner.min, pos2(inner.right(), inner.center().y));
        let fg = if selected { style::ON_FILL } else { colours.ink };
        ui.painter().circle_filled(top.left_center() + vec2(4.0, 0.0), 3.0, fg);
        line(ui, Rect::from_min_max(top.min + vec2(13.0, 0.0), top.max), agent_short(agent), 12.0, fg, true, false);
        let caption = if self.agent_unavailable(agent) { "Needs setup".into() } else { self.model_caption(agent, None) };
        let bottom = Rect::from_min_max(pos2(inner.left(), inner.center().y), inner.max);
        line(ui, bottom, &caption, 10.5, if selected { fg } else { style::TEXT_MUTED }, false, false);
        resp
    }

    pub(crate) fn agent_unavailable(&self, agent: Backend) -> bool {
        self.conn.status() == Status::Connected && self.conn.hello.as_ref().is_some_and(|h| h.available.get(&agent) == Some(&false))
    }

    pub(crate) fn model_caption(&self, agent: Backend, chosen: Option<&str>) -> String {
        let models = self.conn.hello.as_ref().and_then(|h| h.models.get(&agent));
        if let Some(id) = chosen {
            return models
                .and_then(|m| m.iter().find(|entry| entry.id == id))
                .map(|entry| entry.name.as_str())
                .filter(|name| !name.is_empty())
                .unwrap_or(id)
                .to_owned();
        }
        let default = match agent {
            Backend::Agy => "Gemini 4 Neon",
            Backend::Claude => "Sonnet",
            Backend::Codex => "Codex default",
            Backend::Local => "Local model",
        };
        if agent == Backend::Local
            && let Some(first) = models.and_then(|m| m.first())
        {
            return if first.name.is_empty() { first.id.clone() } else { first.name.clone() };
        }
        default.into()
    }

    fn drawer_sessions(&mut self, ui: &mut Ui, pal: &Palette) {
        let can_change = self.conn.can_change_session();
        let (heading, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), egui::Sense::hover());
        let new = Rect::from_min_max(heading.right_top() - vec2(68.0, 0.0), heading.right_bottom());
        line(
            ui,
            Rect::from_min_max(heading.min, new.left_bottom()),
            &format!("SESSIONS ({})", self.conn.sessions.len()),
            11.0,
            style::TEXT_MUTED,
            true,
            false,
        );
        if compact_button(ui, new, "New", Some(Icon::Plus), can_change).clicked() {
            self.new_session();
        }

        let mut sessions: Vec<_> = self.conn.sessions.iter().collect();
        sessions.sort_by(|a, b| b.updated_at.total_cmp(&a.updated_at));
        if sessions.is_empty() {
            ui.add_space(GAP);
            ui.label(egui::RichText::new("No sessions yet.").size(12.0).color(style::TEXT_MUTED));
            return;
        }
        if let Some((_, armed)) = self.drawer.armed_delete.as_ref() {
            let left = DELETE_WINDOW.saturating_sub(armed.elapsed());
            if left.is_zero() {
                self.drawer.armed_delete = None;
            } else {
                ui.ctx().request_repaint_after(left);
            }
        }
        if self.drawer.rename.as_ref().is_some_and(|rename| !sessions.iter().any(|s| s.id == rename.id)) {
            self.drawer.rename = None;
        }
        for session in sessions {
            ui.add_space(TIGHT);
            let selected = self.active_session.as_deref() == Some(session.id.as_str());
            let armed = self.drawer.armed_delete.as_ref().is_some_and(|(id, _)| id == &session.id);
            let action = ui
                .push_id(&session.id, |ui| {
                    if let Some(rename) = self.drawer.rename.as_mut().filter(|rename| rename.id == session.id) {
                        rename_row(ui, rename, can_change, pal)
                    } else {
                        session_row(ui, session, selected, armed, can_change, pal)
                    }
                })
                .inner;
            match action {
                RowAction::None => {}
                RowAction::Select => {
                    let id = session.id.clone();
                    self.select_session(&id);
                    self.dismiss_drawer();
                    ui.ctx().request_repaint();
                    return;
                }
                RowAction::Rename => {
                    self.drawer.armed_delete = None;
                    self.drawer.rename = Some(Rename { id: session.id.clone(), title: session.title.clone(), focus: true });
                }
                RowAction::Cancel => self.drawer.rename = None,
                RowAction::Save(title) => {
                    self.conn.change_session(request::rename(&session.id, &title));
                    break;
                }
                RowAction::Delete if armed => {
                    self.conn.change_session(request::delete(std::slice::from_ref(&session.id)));
                    self.drawer.armed_delete = None;
                    break;
                }
                RowAction::Delete => self.drawer.armed_delete = Some((session.id.clone(), Instant::now())),
            }
        }
    }

    fn drawer_footer(&mut self, ui: &mut Ui, panel: Rect, _pal: &Palette) {
        divider(ui, panel);
        ui.add_space(GAP);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), egui::Sense::hover());
        let settings = Rect::from_min_max(row.right_top() - vec2(36.0, 0.0), row.right_bottom());
        if icon_button(ui, settings, "Settings", Icon::Settings, true, style::TEXT_SECONDARY).clicked() {
            self.open_settings(crate::settings_ui::SettingsTab::Accounts);
            return;
        }
        let target = self.settings.active().clone();
        let connected = self.conn.status() == Status::Connected;
        let local = target.is_this_phone() && platform::can_start_termux();
        let mut right = settings.left() - GAP;
        if local && connected {
            let setup = Rect::from_min_max(pos2(right - 36.0, row.top()), pos2(right, row.bottom()));
            right = setup.left() - GAP;
            if icon_button(ui, setup, "Set up Termux", Icon::Refresh, true, style::TEXT_SECONDARY).clicked() {
                let ok = platform::bootstrap_termux();
                self.toast(if ok { "Setting up the bridge in Termux" } else { "Could not start Termux setup" });
                self.dismiss_drawer();
                return;
            }
        }
        if local || connected {
            let bridge = Rect::from_min_max(row.min, pos2(right, row.bottom()));
            let label = if connected { "Restart bridge" } else { "Start bridge" };
            if compact_button(ui, bridge, label, Some(Icon::Terminal), true).clicked() {
                if local {
                    let ok = self.conn.start_termux(&target, ui.ctx(), connected);
                    self.toast(if ok { "Sent command to Termux" } else { "Could not reach Termux" });
                } else {
                    self.conn.send(serde_json::json!({"type": "bridge:restart"}));
                }
                self.dismiss_drawer();
            }
        }
    }
}

enum RowAction {
    None,
    Select,
    Rename,
    Cancel,
    Save(String),
    Delete,
}

pub(crate) fn session_title(session: &SessionMeta) -> &str {
    let title = session.title.trim();
    if title.is_empty() { "Untitled session" } else { title }
}

fn session_row(ui: &mut Ui, session: &SessionMeta, selected: bool, armed: bool, can_change: bool, pal: &Palette) -> RowAction {
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), egui::Sense::hover());
    let title = session_title(session);
    if selected {
        paint_panel(ui, row, ROW_RADIUS, pal.soft(), pal.line());
    } else if ui.rect_contains_pointer(row) {
        ui.painter().rect_filled(row, ROW_RADIUS, style::SURFACE);
    }

    let delete_width = if armed { 56.0 } else { 30.0 };
    let delete = Rect::from_center_size(row.right_center() - vec2(TIGHT + delete_width * 0.5, 0.0), vec2(delete_width, 36.0));
    let rename = Rect::from_center_size(delete.left_center() - vec2(15.0, 0.0), vec2(30.0, 36.0));
    let right = if armed { delete.left() } else { rename.left() };
    let select = Rect::from_min_max(row.min, pos2(right, row.bottom()));
    let select_response = choice(ui, select, &format!("Open session {title}"), selected);
    let avatar = Rect::from_center_size(select.left_center() + vec2(GAP + 18.0, 0.0), Vec2::splat(36.0));
    let hue = session.id.encode_utf16().fold(0u32, |h, c| (h * 31 + u32::from(c)) % 360) as f32 / 360.0;
    let hsv = |h, s, v| Color32::from(egui::ecolor::HsvaGamma { h, s, v, a: 1.0 });
    style::gradient_rect(ui.painter(), avatar, 11.0, hsv(hue, 0.76, 0.75), hsv((hue + 40.0 / 360.0) % 1.0, 0.69, 0.60));
    let initials: String = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .take(2)
        .filter_map(|s| s.chars().next())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    ui.painter().text(
        avatar.center(),
        Align2::CENTER_CENTER,
        if initials.is_empty() { "?" } else { &initials },
        FontId::proportional(12.0),
        Color32::WHITE,
    );
    let text_left = avatar.right() + GAP;
    let agent = session.backend();
    let colours = agent_palette(agent);
    let agent_name = agent_short(agent);
    let detail = session_age(session.updated_at);
    let tag_width = style::galley(ui, agent_name, 10.5, colours.ink).size().x + 12.0;
    let tag = Rect::from_min_size(pos2(right - GAP - tag_width, row.top() + 11.0), vec2(tag_width, 14.0));
    if tag.left() - text_left > 35.0 {
        ui.painter().rect_filled(tag, 7.0, colours.soft());
        centred_text(ui, tag, agent_name, 10.5, colours.ink);
        ui.painter().text(tag.right_bottom() + vec2(0.0, TIGHT), Align2::RIGHT_TOP, detail, FontId::proportional(10.0), style::TEXT_MUTED);
    }
    let text_right = if tag.left() - text_left > 35.0 { tag.left() - TIGHT } else { right - TIGHT };
    if text_right > text_left {
        line(ui, Rect::from_min_max(pos2(text_left, row.top() + 8.0), pos2(text_right, row.top() + 30.0)), title, 14.0, style::TEXT, false, false);
        if !session.cwd.is_empty() {
            style::paint_icon(ui.painter(), Icon::Folder, pos2(text_left + 5.0, row.top() + 38.0), 10.0, style::TEXT_MUTED);
            line(
                ui,
                Rect::from_min_max(pos2(text_left + 14.0, row.top() + 29.0), pos2(text_right, row.bottom() - TIGHT)),
                &session.cwd,
                10.5,
                style::TEXT_MUTED,
                false,
                true,
            );
        }
    }

    if select_response.clicked() {
        return RowAction::Select;
    }
    if armed {
        if compact_button(ui, delete, "Delete", None, can_change).clicked() {
            return RowAction::Delete;
        }
    } else {
        if icon_button(ui, rename, &format!("Rename {title}"), Icon::Pencil, can_change, style::TEXT_MUTED).clicked() {
            return RowAction::Rename;
        }
        if icon_button(ui, delete, &format!("Delete {title}"), Icon::Trash, can_change, style::TEXT_MUTED).clicked() {
            return RowAction::Delete;
        }
    }
    RowAction::None
}

fn rename_row(ui: &mut Ui, rename: &mut Rename, can_change: bool, pal: &Palette) -> RowAction {
    let (row, response) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), egui::Sense::hover());
    let inner = row.shrink(GAP);
    let cancel = Rect::from_center_size(inner.right_center() - vec2(16.0, 0.0), Vec2::splat(32.0));
    let save = cancel.translate(vec2(-36.0, 0.0));
    let field = Rect::from_min_max(inner.left_top(), pos2(save.left() - TIGHT, inner.bottom()));
    paint_panel(ui, field, SMALL_RADIUS, style::SURFACE_RAISED, pal.line());
    let focus = std::mem::take(&mut rename.focus);
    if focus {
        response.scroll_to_me(None);
    }
    let opts = TextFieldOptions { hint: "Session name", font_size: 13.0, accent: pal.agent[1], request_focus: focus, ..Default::default() };
    let text_rect = field.shrink2(vec2(GAP, 0.0)).translate(vec2(0.0, GAP));
    let edited = ui.scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| text_field(ui, "rename-field", &mut rename.title, &opts)).inner;
    let title = rename.title.trim();
    let can_save = can_change && !title.is_empty();
    let save_clicked = icon_button(ui, save, "Save session name", Icon::Check, can_save, pal.ink).clicked();
    if icon_button(ui, cancel, "Cancel rename", Icon::Close, true, style::TEXT_SECONDARY).clicked() {
        RowAction::Cancel
    } else if can_save && (save_clicked || edited.submitted) {
        RowAction::Save(title.to_owned())
    } else {
        RowAction::None
    }
}

fn agent_palette(agent: Backend) -> Palette {
    let tokens = backdrop::agent_tokens(agent_of(agent));
    Palette::from_tokens(|i| Color32::from_hex(tokens[i]).unwrap_or(style::TEXT))
}

fn target_icon(target: &BridgeTarget) -> Icon {
    if target.kind == TargetKind::Phone { Icon::Phone } else { Icon::Laptop }
}

fn session_age(ts: f64) -> String {
    if ts <= 0.0 {
        return String::new();
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
    let minutes = ((now - ts / 1000.0).max(0.0) / 60.0).round() as u64;
    match minutes {
        0 => "now".into(),
        1..=59 => format!("{minutes} min"),
        60..=1439 => format!("{} h", (minutes + 30) / 60),
        _ => format!("{} d", (minutes + 720) / 1440),
    }
}

fn divider(ui: &mut Ui, panel: Rect) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(panel.left()..=panel.right() - 1.0, r.center().y, Stroke::new(1.0, style::BORDER));
}

fn paint_panel(ui: &Ui, rect: Rect, radius: f32, fill: Color32, border: Color32) {
    ui.painter().rect(rect, radius, fill, Stroke::new(1.0, border), egui::StrokeKind::Inside);
}

fn choice(ui: &mut Ui, rect: Rect, label: &str, selected: bool) -> Response {
    let r = ui.interact(rect, ui.next_auto_id().with(label), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    r
}

fn button_response(ui: &mut Ui, rect: Rect, label: &str, enabled: bool) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let r = ui.interact(rect, ui.next_auto_id().with(label), egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        r
    })
    .inner
}

fn icon_button(ui: &mut Ui, rect: Rect, label: &str, icon: Icon, enabled: bool, colour: Color32) -> Response {
    let r = button_response(ui, rect, label, enabled);
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(rect, SMALL_RADIUS, style::SURFACE_RAISED);
    }
    let fg = if enabled { colour } else { style::alpha(colour, 0.35) };
    style::paint_icon(ui.painter(), icon, rect.center(), 14.0, fg);
    r.on_hover_text(label)
}

fn compact_button(ui: &mut Ui, rect: Rect, label: &str, icon: Option<Icon>, enabled: bool) -> Response {
    let r = button_response(ui, rect, label, enabled);
    let fill = if r.hovered() { style::SURFACE_RAISED } else { style::SURFACE };
    paint_panel(ui, rect, rect.height() * 0.28, fill, style::BORDER);
    let fg = if enabled { style::TEXT } else { style::TEXT_MUTED };
    icon_label(ui, rect, label, icon, fg);
    r
}

fn toggle(ui: &mut Ui, rect: Rect, label: &str, icon: Icon, selected: bool, pal: &Palette) -> Response {
    let r = choice(ui, rect, label, selected);
    if selected {
        style::gradient_rect(ui.painter(), rect, ROW_RADIUS, pal.fill[0], pal.fill[1]);
    } else if r.hovered() {
        ui.painter().rect_filled(rect, ROW_RADIUS, style::SURFACE_RAISED);
    }
    icon_label(ui, rect, label, Some(icon), if selected { style::ON_FILL } else { style::TEXT_MUTED });
    r
}

fn icon_label(ui: &Ui, rect: Rect, label: &str, icon: Option<Icon>, colour: Color32) {
    let icon_width = if icon.is_some() { 16.0 } else { 0.0 };
    let text_width = style::galley(ui, label, 12.0, colour).size().x;
    let left = rect.center().x - (icon_width + text_width).min(rect.width()) / 2.0;
    if let Some(icon) = icon {
        style::paint_icon(ui.painter(), icon, pos2(left + 6.0, rect.center().y), 12.0, colour);
    }
    line(ui, Rect::from_min_max(pos2(left + icon_width, rect.top()), rect.max), label, 12.0, colour, true, false);
}

fn centred_text(ui: &Ui, rect: Rect, label: &str, size: f32, colour: Color32) {
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(size), colour);
}

fn line(ui: &Ui, rect: Rect, value: &str, size: f32, colour: Color32, strong: bool, mono: bool) {
    let font = if mono { FontId::monospace(size) } else { FontId::proportional(size) };
    let mut job = egui::text::LayoutJob::simple(value.into(), font, colour, rect.width().max(0.0));
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let origin = Pos2::new(rect.left(), rect.center().y - galley.size().y * 0.5);
    style::paint_text(&ui.painter().with_clip_rect(rect), origin, galley, colour, strong);
}
