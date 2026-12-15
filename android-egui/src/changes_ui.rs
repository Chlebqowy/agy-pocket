use egui::{Rect, RichText};

use crate::changes::ChangeSummary;
use crate::chat::{FileOpenRequest, files::file_row};
use crate::style::{ButtonKind, Palette, button, card};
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
        let mut open = self.changes.open;
        let mut whole = self.changes.whole;
        let mut open_file: Option<FileOpenRequest> = None;
        let mounted = self.popover(ctx, [screen, safe], pal, "changes", "Changes", &mut open, |ui, _| {
            let summary = ChangeSummary::from_messages(self.chat.messages(), whole, &skill_names(self));
            ui.horizontal_wrapped(|ui| {
                for (selected, label) in [(whole, "Conversation"), (!whole, "This turn")] {
                    if button(ui, if selected { ButtonKind::Primary } else { ButtonKind::Secondary }, None, label, pal, true).clicked() {
                        whole = label == "Conversation";
                    }
                }
            });

            egui::ScrollArea::vertical()
                .id_salt("changes-content")
                .max_height(ui.available_height().max(100.0))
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
        self.changes.open = open;
        self.changes.whole = whole;
        if let Some(request) = open_file {
            self.changes.open = false;
            self.handle_open_file(request, ctx);
        }
        mounted
    }
}

fn skill_names(app: &NaronApp) -> Vec<String> {
    app.composer.skills.iter().map(|skill| skill.name.clone()).collect()
}

pub(crate) fn section(ui: &mut egui::Ui, title: &str, pal: &Palette) {
    ui.add_space(4.0);
    ui.label(RichText::new(title).size(11.0).strong().color(pal.text_secondary));
}

pub(crate) fn empty(ui: &mut egui::Ui, text: &str, pal: &Palette) {
    ui.label(RichText::new(text).size(12.0).color(pal.text_muted));
}
