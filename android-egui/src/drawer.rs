//! Left navigation for bridge targets, agents and sessions.

use crate::settings::TargetKind;
use crate::style::{self, ButtonKind, Icon, Palette, button, pill};
use crate::{OrbitApp, agent_of, agent_short, backdrop};
use egui::{Color32, Rect, RichText, Ui, vec2};
use orbit_proto::{Backend, SessionMeta};

impl OrbitApp {
    pub(crate) fn sessions_drawer(&mut self, ctx: &egui::Context, screen: Rect, safe: Rect, pal: &Palette) {
        let width = (screen.width() * 0.86).min(304.0);
        let id = egui::Id::unique("navigation-drawer");
        let area = egui::Area::new(id)
            .kind(egui::UiKind::Modal)
            .order(egui::Order::Foreground)
            .sense(egui::Sense::hover())
            .fixed_pos(screen.min)
            .constrain(false)
            .default_size(vec2(width, screen.height()));
        let fill = style::lerp(pal.bg[0], Color32::from_rgb(0x0b, 0x0d, 0x1c), 0.35);
        let modal = egui::Modal::new(id).area(area).frame(egui::Frame::new().fill(fill)).show(ctx, |ui| {
            ui.set_width(width);
            ui.set_height(screen.height());
            let mut close = false;
            let inset = egui::Margin::symmetric(16, 0);
            ui.add_space((safe.top() - screen.top()).max(8.0));
            egui::Frame::new().inner_margin(inset).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (mark, _) = ui.allocate_exact_size(vec2(32.0, 40.0), egui::Sense::hover());
                    style::paint_orbit_mark(ui.painter(), mark.center(), 32.0, pal);
                    ui.label(RichText::new("Orbit").size(20.0).strong().color(pal.agent[1]));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (rect, response) = ui.allocate_exact_size(vec2(44.0, 44.0), egui::Sense::click());
                        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close navigation"));
                        style::paint_icon(ui.painter(), Icon::Close, rect.center(), 18.0, style::TEXT_SECONDARY);
                        close = response.clicked();
                    });
                });
            });
            ui.add_space(8.0);
            let footer_height = 56.0 + (screen.bottom() - safe.bottom()).max(0.0);
            egui::ScrollArea::vertical()
                .max_height((ui.available_height() - footer_height).max(0.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::new().inner_margin(inset).show(ui, |ui| {
                        self.drawer_switches(ui, pal);
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);
                        self.drawer_sessions(ui, pal);
                    });
                });
            egui::Frame::new().inner_margin(inset).show(ui, |ui| {
                ui.separator();
                let bridges = button(ui, ButtonKind::Secondary, None, "Bridges", pal, true);
                bridges.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Bridges"));
                if bridges.clicked() {
                    self.open_sheet();
                }
            });
            close
        });
        if modal.inner || modal.should_close() {
            self.drawer_open = false;
        }
    }

    fn drawer_switches(&mut self, ui: &mut Ui, pal: &Palette) {
        self.blob_panel(ui, |app, ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let mut next_target = None;
                for target in &app.settings.targets {
                    let icon = if target.kind == TargetKind::Phone { Icon::Phone } else { Icon::Laptop };
                    let selected = target.id == app.settings.active_target;
                    if pill(ui, &target.label, Some(icon), selected, pal).clicked() && !selected {
                        next_target = Some(target.clone());
                    }
                }
                if let Some(target) = next_target {
                    app.settings.active_target = target.id.clone();
                    app.active_session = None;
                    if target.kind == TargetKind::Phone && app.settings.agent == Backend::Local {
                        app.settings.agent = Backend::Agy;
                    }
                    app.conn.connect(&target, ui.ctx());
                    app.mark_dirty();
                }
            });
            ui.add_space(8.0);
            for agents in Backend::ALL.chunks(2) {
                ui.horizontal_wrapped(|ui| {
                    for &agent in agents {
                        if agent == Backend::Local && app.settings.active().kind == TargetKind::Phone {
                            continue;
                        }
                        let selected = app.settings.agent == agent;
                        if pill(ui, agent_short(agent), None, selected, pal).clicked() && !selected {
                            app.settings.agent = agent;
                            app.active_session = None;
                            app.mark_dirty();
                        }
                    }
                });
            }
        });
    }

    fn drawer_sessions(&mut self, ui: &mut Ui, pal: &Palette) {
        let mut sessions: Vec<_> = self.conn.sessions.iter().collect();
        sessions.sort_by(|a, b| b.updated_at.total_cmp(&a.updated_at));
        ui.label(RichText::new(format!("Sessions ({})", sessions.len())).strong().color(style::TEXT_SECONDARY));
        ui.add_space(4.0);
        if sessions.is_empty() {
            ui.label(RichText::new("No sessions on this bridge yet.").size(13.0).color(style::TEXT_MUTED));
        }
        for session in sessions {
            let selected = self.active_session.as_deref() == Some(session.id.as_str());
            if session_row(ui, session, selected, pal).clicked() {
                self.active_session = Some(session.id.clone());
                self.settings.agent = session.backend();
                self.drawer_open = false;
                self.mark_dirty();
                break;
            }
        }
    }
}

pub(crate) fn session_title(session: &SessionMeta) -> &str {
    let title = session.title.trim();
    if title.is_empty() { "Untitled session" } else { title }
}

fn session_row(ui: &mut Ui, session: &SessionMeta, selected: bool, pal: &Palette) -> egui::Response {
    let title = session_title(session);
    let agent = session.backend();
    let colour = Color32::from_hex(backdrop::agent_tokens(agent_of(agent))[1]).unwrap_or(style::TEXT_MUTED);
    let fill = if selected { pal.soft() } else { style::SURFACE };
    let frame = egui::Frame::new().fill(fill).corner_radius(10).inner_margin(egui::Margin::symmetric(10, 8));
    let row = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (avatar, _) = ui.allocate_exact_size(vec2(28.0, 28.0), egui::Sense::hover());
            ui.painter().rect_filled(avatar, 8.0, style::alpha(colour, 0.18));
            let initials: String = title.split_whitespace().take(2).filter_map(|word| word.chars().next()).flat_map(char::to_uppercase).collect();
            ui.painter().text(avatar.center(), egui::Align2::CENTER_CENTER, initials, egui::FontId::proportional(11.0), colour);
            ui.vertical(|ui| {
                ui.add(egui::Label::new(RichText::new(title).size(14.0).color(style::TEXT)).truncate());
                if !session.cwd.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&session.cwd).size(11.0).monospace().color(style::TEXT_MUTED)).truncate());
                }
            });
        });
    });
    let response = ui.interact(row.response.rect, ui.scope_id().with(&session.id), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, title));
    response
}
