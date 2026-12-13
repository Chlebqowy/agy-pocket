//! Virtualized hex + ASCII byte editor for [`crate::editor::EditorMode::Hex`].
//!
//! Renders an offset gutter, raw hex bytes (no syntax highlighting), and a matching ASCII column on
//! the right (`0x00` and other non-printable bytes render as `.`). The selected byte is highlighted
//! simultaneously in both the hex and ASCII columns.

use crate::fonts::{Family, TextStyle, Weight};
use crate::style::Palette;
use crate::terminal::{KeyLook, TuiKey};
use crate::text_field::{FieldKind, TextFieldOptions, TextFieldOutput, text_field};
use crate::theme::{Tone, fade};
use egui::{CornerRadius, Key, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

#[path = "hex_editor/commands.rs"]
mod commands;
use commands::Command;

pub(crate) const MAX_HEX_BYTES: usize = 2 * 1024 * 1024;
const MAX_HEX_HISTORY: usize = 100;

/// The selected-byte bar with its frame, and each further row of it.
const EDIT_BAR_H: f32 = 38.0;
const BAR_ROW_H: f32 = 32.0;
/// Narrower than this, the command input gets a row above its buttons.
const ONE_ROW_COMMANDS_W: f32 = 480.0;
const HEX_PAD_L: f32 = 6.0;
const MID_GAP: f32 = 6.0;
const DIV_GAP: f32 = 8.0;
const HEX_PAD_R: f32 = 6.0;

/// Column widths of the byte table for one character width.
struct Columns {
    /// Bytes per row.
    cols: usize,
    offset_w: f32,
    byte_w: f32,
    ascii_w: f32,
}

impl Columns {
    /// 16 bytes per row where they fit, else 8, else 4, so the ASCII preview is never cut off.
    fn fit(avail_w: f32, char_w: f32, offset_chars: usize) -> Self {
        let at = |cols| Self {
            cols,
            offset_w: offset_chars as f32 * char_w + 8.0,
            byte_w: (char_w * 2.0 + 5.0).ceil(),
            ascii_w: (char_w + 1.5).ceil(),
        };
        [16, 8].into_iter().map(at).find(|c| c.width() <= avail_w).unwrap_or_else(|| at(4))
    }

    fn hex_w(&self) -> f32 {
        self.cols as f32 * self.byte_w + MID_GAP
    }

    fn width(&self) -> f32 {
        HEX_PAD_L + self.offset_w + self.hex_w() + DIV_GAP + self.cols as f32 * self.ascii_w + HEX_PAD_R
    }
}

/// A one-line field of the edit bar.
pub(super) fn bar_field(
    ui: &mut Ui,
    pal: &Palette,
    id: &str,
    value: &mut String,
    hint: &str,
    focused: bool,
    width: f32,
) -> TextFieldOutput {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
    let radius = CornerRadius::same(pal.corners.control.min(8.0) as u8);
    ui.painter().rect_filled(rect, radius, pal.surface);
    let line = if focused { pal.agent[1] } else { pal.border };
    ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, line), StrokeKind::Inside);
    let opts = TextFieldOptions {
        hint,
        kind: FieldKind::Code,
        accent: pal.agent[1],
        font_size: 12.0,
        ..Default::default()
    };
    let inner = egui::Rect::from_center_size(rect.center(), vec2(width - 10.0, 18.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).id_salt(id));
    text_field(&mut child, id, value, &opts)
}

/// One row of the edit bar.
fn bar_row<R>(ui: &mut Ui, width: f32, layout: egui::Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(width, 30.0), layout, |ui| {
        ui.set_width(width);
        add(ui)
    })
    .inner
}

/// The command buttons, laid out from the right.
fn command_buttons(ui: &mut Ui, pal: &Palette, locked: bool) -> Option<Command> {
    let mut chosen = None;
    for command in Command::ALL.into_iter().rev() {
        let tone = if command.changes_bytes() { Tone::Other } else { Tone::Read };
        if TuiKey::new(command.label(), KeyLook::Tone(tone))
            .enabled(!(locked && command.changes_bytes()))
            .show(ui, pal)
            .clicked()
        {
            chosen = Some(command);
        }
    }
    chosen
}

/// Printable ASCII byte -> character; `0x00` and all non-printable bytes render as `.`.
pub(crate) fn byte_to_ascii(byte: u8) -> char {
    if (0x20..=0x7E).contains(&byte) {
        byte as char
    } else {
        '.'
    }
}

/// Parse a single hex digit (`0-9`, `a-f`, `A-F`) into `0..=15`.
fn parse_hex_nibble(ch: char) -> Option<u8> {
    ch.to_digit(16).map(|v| v as u8)
}

/// Parse a 2-digit hex string (ignoring surrounding whitespace) into a byte.
pub(crate) fn parse_hex_byte(text: &str) -> Option<u8> {
    let trimmed = text.trim();
    if trimmed.len() == 2 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        u8::from_str_radix(trimmed, 16).ok()
    } else {
        None
    }
}

/// Pure-byte state for the hex editor (undo/redo, selection, inline edit inputs).
#[derive(Default)]
pub(crate) struct HexEditorState {
    pub saved: Vec<u8>,
    pub bytes: Vec<u8>,
    history: Vec<Vec<u8>>,
    history_idx: usize,
    /// Selected byte index (`0..bytes.len()`).
    pub cursor: usize,
    /// Pending high nibble when typing a hex byte directly on the grid.
    pending_nibble: Option<u8>,
    /// Whether the ASCII side (right column) currently owns focus; both sides still highlight.
    pub focus_ascii: bool,
    /// Inline byte-editor input strings (for reliable touch/IME editing on Android).
    hex_input: String,
    ascii_input: String,
    synced_cursor: Option<(usize, u8)>,
    command_input: String,
    command_focused: bool,
    /// What the keyboard's action key repeats.
    last_command: Command,
    /// The last command's result, shown beside the selected byte.
    notice: Option<String>,
}

impl HexEditorState {
    pub fn load(&mut self, bytes: Vec<u8>) {
        self.saved = bytes.clone();
        self.bytes = bytes.clone();
        self.history = vec![bytes];
        self.history_idx = 0;
        self.cursor = 0;
        self.pending_nibble = None;
        self.focus_ascii = false;
        self.synced_cursor = None;
        self.notice = None;
        self.sync_inputs();
    }

    pub fn clear(&mut self) {
        self.notice = None;
        self.saved.clear();
        self.bytes.clear();
        self.history.clear();
        self.history_idx = 0;
        self.cursor = 0;
        self.pending_nibble = None;
        self.focus_ascii = false;
        self.hex_input.clear();
        self.ascii_input.clear();
        self.synced_cursor = None;
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.bytes.clone();
    }

    pub fn is_dirty(&self) -> bool {
        self.bytes != self.saved
    }

    pub fn can_undo(&self) -> bool {
        self.history_idx > 0
    }

    pub fn can_redo(&self) -> bool {
        self.history_idx + 1 < self.history.len()
    }

    pub fn undo(&mut self) {
        if self.can_undo() {
            self.history_idx -= 1;
            self.bytes = self.history[self.history_idx].clone();
            self.clamp_cursor();
            self.pending_nibble = None;
            self.synced_cursor = None;
            self.sync_inputs();
        }
    }

    pub fn redo(&mut self) {
        if self.can_redo() {
            self.history_idx += 1;
            self.bytes = self.history[self.history_idx].clone();
            self.clamp_cursor();
            self.pending_nibble = None;
            self.synced_cursor = None;
            self.sync_inputs();
        }
    }

    fn record_history(&mut self) {
        if self.history.get(self.history_idx) == Some(&self.bytes) {
            return;
        }
        self.history.truncate(self.history_idx + 1);
        self.history.push(self.bytes.clone());
        if self.history.len() > MAX_HEX_HISTORY {
            self.history.remove(0);
        }
        self.history_idx = self.history.len().saturating_sub(1);
    }

    fn clamp_cursor(&mut self) {
        if self.bytes.is_empty() {
            self.cursor = 0;
        } else {
            self.cursor = self.cursor.min(self.bytes.len() - 1);
        }
    }

    pub fn set_byte(&mut self, index: usize, value: u8) {
        if index < self.bytes.len() && self.bytes[index] != value {
            self.bytes[index] = value;
            self.record_history();
            self.synced_cursor = None;
            self.sync_inputs();
        }
    }

    pub fn append_byte(&mut self, value: u8) {
        self.bytes.push(value);
        self.cursor = self.bytes.len() - 1;
        self.commit();
    }

    pub fn delete_selected(&mut self) {
        if self.cursor < self.bytes.len() {
            self.bytes.remove(self.cursor);
            self.commit();
        }
    }

    /// After the file's length or a range of it changed.
    fn commit(&mut self) {
        self.clamp_cursor();
        self.pending_nibble = None;
        self.record_history();
        self.synced_cursor = None;
        self.sync_inputs();
    }

    fn select(&mut self, index: usize, ascii_side: bool) {
        if self.bytes.is_empty() {
            self.cursor = 0;
        } else {
            self.cursor = index.min(self.bytes.len() - 1);
        }
        self.focus_ascii = ascii_side;
        self.pending_nibble = None;
        self.sync_inputs();
    }

    fn sync_inputs(&mut self) {
        if let Some(&b) = self.bytes.get(self.cursor) {
            if self.synced_cursor != Some((self.cursor, b)) {
                self.hex_input = format!("{b:02X}");
                self.ascii_input = if (0x20..=0x7E).contains(&b) {
                    (b as char).to_string()
                } else {
                    String::new()
                };
                self.synced_cursor = Some((self.cursor, b));
            }
        } else {
            self.hex_input.clear();
            self.ascii_input.clear();
            self.synced_cursor = None;
        }
    }

    /// Renders the virtualized hex + ASCII table and the compact selected-byte edit bar.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        inner_h: f32,
        font_size: f32,
        show_native_fields: bool,
        locked: bool,
    ) {
        self.clamp_cursor();
        self.sync_inputs();

        let avail_w = ui.available_width().max(120.0);
        let bar_gap = 6.0;
        let split_commands = avail_w < ONE_ROW_COMMANDS_W;
        let command_rows = if split_commands { 2.0 } else { 1.0 };
        let grid_h = (inner_h - EDIT_BAR_H - command_rows * BAR_ROW_H - bar_gap).max(40.0);
        let hex_font = font_size.clamp(9.0, 20.0);
        let char_w = TextStyle::web(Family::Mono, Weight::W400, hex_font)
            .galley(ui, "0", pal.text)
            .size()
            .x
            .max(5.0);
        let row_h = (hex_font * 1.65).max(20.0);

        let offset_chars = if self.bytes.len() > 0xFFFF { 8 } else { 6 };
        let columns = Columns::fit(avail_w, char_w, offset_chars);
        let cols = columns.cols;
        let mid_col = cols / 2;

        // Keyboard navigation & direct typing when the grid has focus (desktop / hardware keyboard).
        let grid_id = ui.make_persistent_id("hex-editor-grid");
        let grid_focused = ui.memory(|m| m.has_focus(grid_id));
        if !locked && grid_focused && !self.bytes.is_empty() {
            let events = ui.input(|i| i.events.clone());
            for ev in events {
                match ev {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } if !modifiers.command && !modifiers.ctrl => match key {
                        Key::ArrowLeft => {
                            self.select(self.cursor.saturating_sub(1), self.focus_ascii)
                        }
                        Key::ArrowRight => self.select(
                            (self.cursor + 1).min(self.bytes.len() - 1),
                            self.focus_ascii,
                        ),
                        Key::ArrowUp => {
                            self.select(self.cursor.saturating_sub(cols), self.focus_ascii)
                        }
                        Key::ArrowDown => self.select(
                            (self.cursor + cols).min(self.bytes.len() - 1),
                            self.focus_ascii,
                        ),
                            Key::Tab => {
                                self.focus_ascii = !self.focus_ascii;
                                self.pending_nibble = None;
                            }
                            Key::Backspace => {
                                if self.pending_nibble.take().is_none() {
                                    self.select(self.cursor.saturating_sub(1), self.focus_ascii);
                                }
                            }
                            _ => {}
                    },
                    egui::Event::Text(text) => {
                        for ch in text.chars() {
                            if self.focus_ascii {
                                if ch.is_ascii() && (0x20..=0x7E).contains(&(ch as u8)) {
                                    let idx = self.cursor;
                                    self.set_byte(idx, ch as u8);
                                    if self.cursor + 1 < self.bytes.len() {
                                        self.select(self.cursor + 1, true);
                                    }
                                }
                            } else if let Some(nib) = parse_hex_nibble(ch) {
                                if let Some(hi) = self.pending_nibble.take() {
                                    let idx = self.cursor;
                                    self.set_byte(idx, (hi << 4) | nib);
                                    if self.cursor + 1 < self.bytes.len() {
                                        self.select(self.cursor + 1, false);
                                    }
                                } else {
                                    self.pending_nibble = Some(nib);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        // Virtualized row table (no syntax highlighting).
        let total_rows = if self.bytes.is_empty() {
            1
        } else {
            self.bytes.len().div_ceil(cols)
        };
        let content_w = columns.width().max(avail_w);

        let mut clicked: Option<(usize, bool)> = None;

        egui::ScrollArea::both()
            .id_salt("editor-hex-scroll")
            .max_height(grid_h)
            .auto_shrink([false, false])
            .show_rows(ui, row_h, total_rows, |ui, row_range| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                if self.bytes.is_empty() {
                    let (r, _) = ui.allocate_exact_size(vec2(content_w, row_h), Sense::hover());
                    let g = TextStyle::web(Family::Mono, Weight::W400, hex_font).galley(
                        ui,
                        "Empty file (0 bytes) — tap +00 below to add a byte",
                        pal.text_muted,
                    );
                    ui.painter().galley(
                        pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0),
                        g,
                        pal.text_muted,
                    );
                    return;
                }

                let selected_row = self.cursor / cols;
                for row in row_range {
                    let base = row * cols;
                    let (rect, _) = ui.allocate_exact_size(vec2(content_w, row_h), Sense::hover());
                    let p = ui.painter();

                    // Subtle row highlight on the selected byte's row.
                    if row == selected_row {
                        p.rect_filled(rect, 0.0, fade(pal.agent[1], 0.07));
                    }

                    // Offset column (e.g. 000010)
                    let off_str = if offset_chars == 8 {
                        format!("{base:08X}")
                    } else {
                        format!("{base:06X}")
                    };
                    let off_col = if row == selected_row {
                        pal.ink
                    } else {
                        pal.text_muted
                    };
                    let off_g = TextStyle::web(Family::Mono, Weight::W400, hex_font)
                        .galley(ui, &off_str, off_col);
                    p.galley(
                        pos2(
                            rect.left() + HEX_PAD_L,
                            rect.center().y - off_g.size().y / 2.0,
                        ),
                        off_g,
                        off_col,
                    );

                    let hex_x0 = rect.left() + HEX_PAD_L + columns.offset_w;
                    let div_x = hex_x0 + columns.hex_w() + DIV_GAP * 0.5;
                    let ascii_x0 = hex_x0 + columns.hex_w() + DIV_GAP;

                    // Vertical separator between hex bytes and ASCII letters.
                    p.vline(
                        div_x,
                        rect.y_range(),
                        Stroke::new(1.0, fade(pal.border, 0.7)),
                    );

                    for col in 0..cols {
                        let idx = base + col;
                        if idx >= self.bytes.len() {
                            break;
                        }
                        let byte = self.bytes[idx];
                        let is_selected = idx == self.cursor;
                        let extra_mid = if col >= mid_col { MID_GAP } else { 0.0 };

                        // Hex cell rect
                        let hx = hex_x0 + col as f32 * columns.byte_w + extra_mid;
                        let hrect = egui::Rect::from_min_size(
                            pos2(hx, rect.top() + 1.0),
                            vec2(columns.byte_w - 1.0, row_h - 2.0),
                        );
                        let hresp = ui.interact(hrect, grid_id.with(("h", idx)), Sense::click());
                        if hresp.clicked() {
                            clicked = Some((idx, false));
                        }

                        // ASCII cell rect
                        let ax = ascii_x0 + col as f32 * columns.ascii_w;
                        let arect = egui::Rect::from_min_size(
                            pos2(ax, rect.top() + 1.0),
                            vec2(columns.ascii_w, row_h - 2.0),
                        );
                        let aresp = ui.interact(arect, grid_id.with(("a", idx)), Sense::click());
                        if aresp.clicked() {
                            clicked = Some((idx, true));
                        }

                        // Paint focused highlight on BOTH the hex cell and the ASCII letter cell.
                        if is_selected {
                            let (h_fill, h_stroke) = if !self.focus_ascii {
                                (fade(pal.agent[1], 0.28), pal.agent[0])
                            } else {
                                (fade(pal.agent[1], 0.16), pal.agent_line)
                            };
                            let (a_fill, a_stroke) = if self.focus_ascii {
                                (fade(pal.agent[1], 0.28), pal.agent[0])
                            } else {
                                (fade(pal.agent[1], 0.16), pal.agent_line)
                            };
                            p.rect_filled(hrect, CornerRadius::same(4), h_fill);
                            p.rect_stroke(
                                hrect,
                                CornerRadius::same(4),
                                Stroke::new(1.0, h_stroke),
                                StrokeKind::Inside,
                            );
                            p.rect_filled(arect, CornerRadius::same(4), a_fill);
                            p.rect_stroke(
                                arect,
                                CornerRadius::same(4),
                                Stroke::new(1.0, a_stroke),
                                StrokeKind::Inside,
                            );
                        } else if hresp.hovered() || aresp.hovered() {
                            p.rect_filled(
                                hrect,
                                CornerRadius::same(4),
                                fade(pal.surface_hover, 0.7),
                            );
                            p.rect_filled(
                                arect,
                                CornerRadius::same(4),
                                fade(pal.surface_hover, 0.7),
                            );
                        }

                        // Hex text (no syntax highlighting: plain pal.text, dim 00, ink when selected).
                        let hex_str = if is_selected && let Some(hi) = self.pending_nibble {
                            format!("{hi:X}_")
                        } else {
                            format!("{byte:02X}")
                        };
                        let (h_weight, h_col) = if is_selected {
                            (Weight::W700, pal.ink)
                        } else if byte == 0 {
                            (Weight::W400, pal.text_muted)
                        } else {
                            (Weight::W400, pal.text)
                        };
                        let hg = TextStyle::web(Family::Mono, h_weight, hex_font)
                            .galley(ui, &hex_str, h_col);
                        p.galley(hrect.center() - hg.size() / 2.0, hg, h_col);

                        // ASCII letter (0x00 and non-printable -> '.').
                        let ch = byte_to_ascii(byte);
                        let is_printable = (0x20..=0x7E).contains(&byte);
                        let (a_weight, a_col) = if is_selected {
                            (Weight::W700, pal.ink)
                        } else if is_printable {
                            (Weight::W400, pal.text)
                        } else {
                            (Weight::W400, pal.text_muted)
                        };
                        let mut buf = [0u8; 4];
                        let s = ch.encode_utf8(&mut buf);
                        let ag =
                            TextStyle::web(Family::Mono, a_weight, hex_font).galley(ui, s, a_col);
                        p.galley(arect.center() - ag.size() / 2.0, ag, a_col);
                    }
                }
            });

        if let Some((idx, ascii_side)) = clicked {
            self.select(idx, ascii_side);
            ui.memory_mut(|m| m.request_focus(grid_id));
        }

        // Compact command and selected-byte bar (works with touch/Android IME & desktop).
        ui.add_space(bar_gap);
        egui::Frame::new()
            .fill(fade(pal.surface, 0.85))
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(CornerRadius::same(pal.corners.control as u8))
            .outer_margin(egui::Margin { left: 4, right: 4, top: 0, bottom: 4 })
            .inner_margin(egui::Margin::symmetric(8, 2))
            .show(ui, |ui| {
                // margins and the 1 pt stroke on both sides
                let w = (avail_w - 26.0).max(120.0);
                ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
                let chosen = if split_commands {
                    let typed = bar_row(ui, w, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        self.command_line(ui, pal, show_native_fields, locked)
                    });
                    let tapped = bar_row(ui, w, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        command_buttons(ui, pal, locked)
                    });
                    tapped.or(typed)
                } else {
                    bar_row(ui, w, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let tapped = command_buttons(ui, pal, locked);
                        let typed = self.command_line(ui, pal, show_native_fields, locked);
                        tapped.or(typed)
                    })
                };
                if let Some(command) = chosen {
                    self.notice = Some(self.run(command));
                }
                bar_row(ui, w, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    self.byte_controls(ui, pal, show_native_fields, locked);
                });
            });
    }

    /// The input line, filling what is left of its row; the command its action key asks for.
    fn command_line(&mut self, ui: &mut Ui, pal: &Palette, show_native_fields: bool, locked: bool) -> Option<Command> {
        if !show_native_fields {
            return None;
        }
        let width = ui.available_width().max(40.0);
        let hint = "0x1F, DE AD, \"text\"";
        let field = bar_field(ui, pal, "hex-command", &mut self.command_input, hint, self.command_focused, width);
        self.command_focused = field.focused;
        (field.submitted && !(locked && self.last_command.changes_bytes())).then_some(self.last_command)
    }

    fn byte_controls(&mut self, ui: &mut Ui, pal: &Palette, show_native_fields: bool, locked: bool) {
        let mono = |text: String, colour| egui::RichText::new(text).size(11.0).monospace().color(colour);
        let selected = self.bytes.get(self.cursor).copied();
        if let Some(b) = selected {
            ui.label(mono(format!("0x{:04X}", self.cursor), pal.ink));
            if show_native_fields && !locked {
                let hex = bar_field(ui, pal, "hex-byte-edit", &mut self.hex_input, "00", !self.focus_ascii, 34.0);
                if hex.changed {
                    self.focus_ascii = false;
                    if let Some(val) = parse_hex_byte(&self.hex_input) {
                        self.set_byte(self.cursor, val);
                    }
                }
                if hex.submitted && self.cursor + 1 < self.bytes.len() {
                    self.select(self.cursor + 1, false);
                }

                let ascii = bar_field(ui, pal, "hex-ascii-edit", &mut self.ascii_input, ".", self.focus_ascii, 26.0);
                if ascii.changed {
                    self.focus_ascii = true;
                    if let Some(ch) = self.ascii_input.chars().last()
                        && ch.is_ascii()
                    {
                        self.set_byte(self.cursor, ch as u8);
                        self.ascii_input = ch.to_string();
                    }
                }
                if ascii.submitted && self.cursor + 1 < self.bytes.len() {
                    self.select(self.cursor + 1, true);
                }
            } else {
                ui.label(mono(format!("{b:02X} '{}' dec {b}", byte_to_ascii(b)), pal.text_secondary));
            }
        } else {
            ui.label(mono("0 bytes".into(), pal.text_muted));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            if !locked
                && !self.bytes.is_empty()
                && TuiKey::new("Del", KeyLook::Tone(Tone::Other)).show(ui, pal).clicked()
            {
                self.delete_selected();
            }
            if !locked && TuiKey::new("+00", KeyLook::Tone(Tone::Read)).show(ui, pal).clicked() {
                self.append_byte(0);
            }
            // What is left of the row: the last command's result, else the byte in decimal.
            let text = self.notice.clone().or_else(|| {
                (show_native_fields && !locked).then(|| self.bytes.get(self.cursor).map(|b| format!("dec {b}")))?
            });
            if let Some(text) = text {
                ui.add(egui::Label::new(mono(text, pal.text_muted)).truncate());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_never_exceed_the_surface() {
        for width in [296.0, 336.0, 388.0, 800.0] {
            for char_w in [6.0, 7.8, 9.0, 12.0] {
                let c = Columns::fit(width, char_w, 6);
                assert!(c.cols == 4 || c.width() <= width, "{width} {char_w}");
            }
        }
        assert_eq!(Columns::fit(336.0, 7.8, 6).cols, 8);
        assert_eq!(Columns::fit(800.0, 7.8, 6).cols, 16);
    }

    #[test]
    fn byte_to_ascii_renders_nul_and_non_printable_as_dot() {
        assert_eq!(byte_to_ascii(0x00), '.');
        assert_eq!(byte_to_ascii(0x0A), '.');
        assert_eq!(byte_to_ascii(0x1F), '.');
        assert_eq!(byte_to_ascii(0x7F), '.');
        assert_eq!(byte_to_ascii(0xFF), '.');
        assert_eq!(byte_to_ascii(b' '), ' ');
        assert_eq!(byte_to_ascii(b'A'), 'A');
        assert_eq!(byte_to_ascii(b'~'), '~');
    }

    #[test]
    fn hex_editor_state_edits_and_undoes_bytes() {
        let mut h = HexEditorState::default();
        h.load(vec![0x48, 0x00, 0x69]);
        assert!(!h.is_dirty());
        h.set_byte(1, b'!');
        assert!(h.is_dirty());
        assert_eq!(h.bytes, vec![0x48, b'!', 0x69]);
        h.undo();
        assert!(!h.is_dirty());
        assert_eq!(h.bytes, vec![0x48, 0x00, 0x69]);
        h.redo();
        assert_eq!(h.bytes, vec![0x48, b'!', 0x69]);
        h.append_byte(0x00);
        assert_eq!(h.bytes.len(), 4);
        assert_eq!(h.cursor, 3);
        h.delete_selected();
        assert_eq!(h.bytes.len(), 3);
        assert_eq!(h.cursor, 2);
    }
}
