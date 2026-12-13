//! The command (`>`) and shell (`$`) bars, their message line and output panel; drawn under the
//! find bar, in its style.

use egui::{CornerRadius, RichText, Sense, Stroke, vec2};

use super::EditorMode;
use super::commands::{complete, completions};
use super::tools::BarKind;
use crate::NaronApp;
use crate::style::{Icon, Palette, field_box};
use crate::terminal::{KeyLook, TuiKey};
use crate::text_field::{FieldKind, TextFieldOptions, text_field};
use crate::theme::Tone;

/// The card the find bar and these share.
pub(super) fn bar_card(ui: &mut egui::Ui, pal: &Palette, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(pal.glass_strong)
        .stroke(Stroke::new(1.0, pal.border_strong))
        .corner_radius(CornerRadius::same(pal.corners.control as u8))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            add(ui);
        });
}

fn close_key() -> TuiKey<'static> {
    TuiKey::new("", KeyLook::Tone(Tone::Other)).icon(Icon::Close, 13.0)
}

impl NaronApp {
    /// Esc, Tab, Up, Down and Enter from a hardware keyboard while the bar has it.
    pub(crate) fn bar_key(&mut self, ctx: &egui::Context, key: egui::Key) -> bool {
        if !self.editor.tools.bar.as_ref().is_some_and(|bar| bar.focused) {
            return false;
        }
        match key {
            egui::Key::ArrowUp => self.editor.tools.recall(true),
            egui::Key::ArrowDown => self.editor.tools.recall(false),
            egui::Key::Tab => {
                let hex = self.editor.mode == EditorMode::Hex;
                if let Some(bar) = self.editor.tools.bar.as_mut()
                    && bar.kind == BarKind::Command
                    && let Some(full) = complete(&bar.input, hex)
                {
                    bar.input = full;
                }
            }
            egui::Key::Enter => {
                self.submit_bar(ctx);
                crate::platform::hide_keyboard();
            }
            _ => return false,
        }
        ctx.request_repaint();
        true
    }

    /// One card for the input line, the last message and the output, so short screens keep the
    /// file and the status bar.
    pub(super) fn editor_bars(&mut self, ui: &mut egui::Ui, pal: &Palette, show_native_fields: bool, gap: f32) {
        let tools = &self.editor.tools;
        if tools.bar.is_none() && tools.message.is_empty() && tools.panel.is_none() {
            return;
        }
        // What the card's other rows, a little of the file and the status bar need.
        let output_height = (ui.available_height() - 180.0).clamp(18.0, 200.0);
        let (mut run, mut close) = (false, false);
        bar_card(ui, pal, |ui| {
            if self.editor.tools.bar.is_some() {
                self.editor_input_bar(ui, pal, show_native_fields, &mut run, &mut close);
            }
            self.editor_message(ui, pal);
            self.editor_output(ui, pal, output_height);
        });
        ui.add_space(gap);
        if close {
            self.editor.tools.bar = None;
            crate::platform::hide_keyboard();
        } else if run {
            self.submit_bar(&ui.ctx().clone());
            crate::platform::hide_keyboard();
        }
    }

    fn editor_message(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let message = &self.editor.tools.message;
        if message.is_empty() {
            return;
        }
        let colour = if Self::is_error_message(message) { pal.danger } else { pal.text_secondary };
        let label = egui::Label::new(RichText::new(message).size(11.0).monospace().color(colour)).wrap().sense(Sense::click());
        if ui.add(label).on_hover_text("Dismiss").clicked() {
            self.editor.tools.message.clear();
        }
    }

    fn editor_output(&mut self, ui: &mut egui::Ui, pal: &Palette, height: f32) {
        let Some(panel) = &self.editor.tools.panel else { return };
        let mut shut = false;
        ui.horizontal(|ui| {
            let close = close_key();
            let width = (ui.available_width() - close.width(ui) - 6.0).max(40.0);
            ui.allocate_ui_with_layout(vec2(width, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(width);
                ui.add(egui::Label::new(RichText::new(&panel.title).size(11.0).monospace().color(pal.ink)).truncate());
            });
            shut = close.show(ui, pal).on_hover_text("Close output").clicked();
        });
        egui::ScrollArea::both().id_salt("editor-output").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(&panel.text).size(11.0).monospace().color(pal.text_secondary)).extend());
        });
        if shut {
            self.editor.tools.panel = None;
        }
    }

    fn editor_input_bar(&mut self, ui: &mut egui::Ui, pal: &Palette, show_native_fields: bool, run: &mut bool, close: &mut bool) {
        let hex = self.editor.mode == EditorMode::Hex;
        let has_history = self.editor.tools.has_history();
        let mut older = false;
        let Some(bar) = self.editor.tools.bar.as_mut() else { return };
        let kind = bar.kind;
        ui.horizontal(|ui| {
            let (prompt, _) = ui.allocate_exact_size(vec2(16.0, 30.0), Sense::hover());
            ui.painter().text(prompt.center(), egui::Align2::CENTER_CENTER, kind.prompt(), egui::FontId::monospace(14.0), pal.ink);
            let back = TuiKey::new("↑", KeyLook::Tone(Tone::Read)).enabled(has_history);
            let go = TuiKey::new("Run", KeyLook::Agent).enabled(!bar.input.trim().is_empty());
            let shut = close_key();
            let controls = back.width(ui) + go.width(ui) + shut.width(ui) + 3.0 * 6.0;
            let width = (ui.available_width() - controls).max(80.0);
            if show_native_fields {
                let opts = TextFieldOptions {
                    hint: match kind {
                        BarKind::Command => "Command",
                        BarKind::Shell => "Shell command",
                    },
                    request_focus: std::mem::take(&mut bar.focus),
                    kind: FieldKind::Url,
                    accent: pal.agent[1],
                    text_colour: pal.text,
                    hint_colour: pal.text_muted,
                    font_size: 13.0,
                    ..Default::default()
                };
                let out = ui
                    .allocate_ui_with_layout(vec2(width, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        field_box(ui, bar.focused, pal, |ui| text_field(ui, "editor-bar", &mut bar.input, &opts))
                    })
                    .inner;
                bar.focused = out.focused;
                *run |= out.submitted;
            } else {
                let _ = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
            }
            older = back.show(ui, pal).on_hover_text("Earlier lines").clicked();
            *run |= go.show(ui, pal).clicked();
            *close = shut.show(ui, pal).on_hover_text("Close").clicked();
        });
        // Touch has no Tab: tap a command instead.
        if kind == BarKind::Command {
            let names = completions(bar.input.trim_start(), hex);
            if !names.is_empty() {
                egui::ScrollArea::horizontal()
                    .id_salt("editor-completions")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for name in names {
                                if TuiKey::new(name, KeyLook::Tone(Tone::Other)).show(ui, pal).clicked() {
                                    bar.input = format!("{name} ");
                                    bar.focus = true;
                                }
                            }
                        });
                    });
            }
        }
        if older {
            // Past the oldest line it stays there, so a tap on the newest starts the walk.
            self.editor.tools.recall(true);
        }
    }
}
