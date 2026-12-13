use egui::{Id, Rect, RichText, vec2};

use crate::changes::ChangeSummary;
use crate::chat::{FileOpenRequest, files::file_row};
use crate::fx::{self, Floating, Fx, Motion};
use crate::style::{self, ButtonKind, Palette, button, card};
use crate::{NaronApp, platform};

impl NaronApp {
    pub(crate) fn open_changes(&mut self) {
        self.dismiss_drawer();
        self.composer.close_popups();
        self.changes.open = true;
        self.changes.whole = true;
        platform::hide_keyboard();
    }

    pub(crate) fn changes_modal(&mut self, ctx: &egui::Context, screen: Rect, safe: Rect, pal: &Palette) -> bool {
        let open = self.changes.open;
        let scrim = fx::presence(ctx, Id::unique("changes-scrim-presence"), open, Motion::Scrim);
        let pres = fx::presence(ctx, Id::unique("changes-popover-presence"), open, Motion::Float);
        if !pres.mounted && !scrim.mounted {
            return false;
        }
        let fx_tokens = fx::Tokens::resolve(self.settings.theme, pal, None);
        let env = fx::Env {
            t: &fx_tokens,
            frost: self.backdrop.frost(),
            busy: self.chat.is_streaming(),
            launching: false,
            fx: Fx::of(ctx),
        };
        let top = safe.top() + (safe.height() * 0.10).clamp(8.0, 48.0);
        let modal_rect = Rect::from_min_max(
            egui::pos2((screen.center().x - 240.0).max(screen.left() + 12.0), top),
            egui::pos2(
                (screen.center().x + 240.0).min(screen.right() - 12.0),
                (safe.bottom() - 12.0).min(top + 560.0),
            ),
        );
        if scrim.mounted {
            let dim = egui::Area::new(Id::unique("changes-dim"))
                .order(egui::Order::Middle)
                .fade_in(false)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let (rect, response) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                    ui.painter().rect_filled(rect, 0.0, pal.scrim.gamma_multiply(scrim.opacity));
                    response
                });
            if open && dim.inner.clicked() {
                self.changes.open = false;
                ctx.request_repaint();
                return true;
            }
        }
        if !pres.mounted {
            return true;
        }

        let summary = ChangeSummary::from_messages(self.chat.messages(), self.changes.whole, &skill_names(self));
        let mut close = false;
        let mut whole = self.changes.whole;
        let mut open_file: Option<FileOpenRequest> = None;
        egui::Area::new(Id::unique("changes-modal"))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .fixed_pos(modal_rect.min)
            .constrain(false)
            .show(ctx, |ui| {
                ctx.set_transform_layer(ui.layer_id(), pres.transform(modal_rect));
                ui.set_opacity(pres.opacity);
                if pres.exiting {
                    ui.disable();
                }
                ui.set_clip_rect(modal_rect.expand(60.0));
                fx::floating(ui.painter(), modal_rect, Floating::WorkspacePopover, &env);
                let inner = modal_rect.shrink(14.0);
                ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Changes").size(16.0).strong().color(pal.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (rect, response) = ui.allocate_exact_size(vec2(32.0, 32.0), egui::Sense::click());
                            style::paint_icon(ui.painter(), style::Icon::Close, rect.center(), 15.0, pal.text_secondary);
                            close = response.on_hover_text("Close").clicked();
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (selected, label) in [(whole, "Conversation"), (!whole, "This turn")] {
                            if button(ui, if selected { ButtonKind::Primary } else { ButtonKind::Secondary }, None, label, pal, true).clicked() {
                                whole = label == "Conversation";
                            }
                        }
                    });

                    egui::ScrollArea::vertical()
                        .id_salt("changes-content")
                        .max_height((inner.height() - 50.0).max(100.0))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            section(ui, &format!("Skills used ({})", summary.skills.len()), pal);
                            if summary.skills.is_empty() {
                                empty(ui, "No skills used in this scope", pal);
                            } else {
                                card(ui, pal, None, |ui| {
                                    ui.label(RichText::new(summary.skills.join(" · ")).size(12.5).color(pal.agent[0]));
                                });
                            }

                            section(ui, &format!("Tools used ({})", summary.tools.iter().map(|tool| tool.count).sum::<usize>()), pal);
                            if summary.tools.is_empty() {
                                empty(ui, "No tools used in this scope", pal);
                            } else {
                                card(ui, pal, None, |ui| {
                                    for tool in &summary.tools {
                                        let suffix = if tool.failed > 0 {
                                            format!(" · {} failed", tool.failed)
                                        } else {
                                            String::new()
                                        };
                                        ui.label(
                                            RichText::new(format!("{} × {}{}", tool.name, tool.count, suffix))
                                                .size(12.0)
                                                .color(if tool.failed > 0 { pal.warning } else { pal.text }),
                                        );
                                    }
                                });
                            }

                            section(ui, &format!("Files modified ({})", summary.files.len()), pal);
                            if summary.files.is_empty() {
                                empty(ui, "No files modified in this scope", pal);
                            } else {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                for file in &summary.files {
                                    if let Some(request) = file_row(ui, pal, file) {
                                        open_file = Some(request);
                                    }
                                }
                            }
                        });
                });
            });
        self.changes.whole = whole;
        if close {
            self.changes.open = false;
        }
        if let Some(request) = open_file {
            self.changes.open = false;
            self.handle_open_file(request, ctx);
        }
        true
    }
}

fn skill_names(app: &NaronApp) -> Vec<String> {
    app.composer.skills.iter().map(|skill| skill.name.clone()).collect()
}

fn section(ui: &mut egui::Ui, title: &str, pal: &Palette) {
    ui.add_space(4.0);
    ui.label(RichText::new(title).size(11.0).strong().color(pal.text_secondary));
}

fn empty(ui: &mut egui::Ui, text: &str, pal: &Palette) {
    ui.label(RichText::new(text).size(12.0).color(pal.text_muted));
}
