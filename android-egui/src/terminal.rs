//! Native VT100 PTY terminal surface for Shell, Agent TUI, and Terminal Editor tabs (PLAN Z2).
//!
//! Matches `web/src/components/TuiView.tsx` UX: mode badge (Shell / CLI switcher / Editor controls),
//! touch shortcut keys, `Kbd` toggle for the native Android input bar, `Restart` (`fresh=1`),
//! ANSI 16/256/RGB color rendering, cursor, scrollback, and desktop keyboard forwarding.

use crate::style::{self, ButtonKind, Icon, Palette, alpha, button, field_box, pill};
use crate::text_field::{FieldKind, TextFieldOptions, text_field};
use egui::{Color32, FontId, RichText, Stroke, TextFormat, pos2, vec2};
use orbit_proto::{Backend, PtyClient, PtyEvent, PtyKind, PtySpec, Target};

const SCROLLBACK_LINES: usize = 1500;
const FONT_SIZE: f32 = 12.5;

struct TouchKey {
    label: &'static str,
    seq: &'static str,
}

const TOUCH_KEYS: &[TouchKey] = &[
    TouchKey { label: "Ctrl+C", seq: "\x03" },
    TouchKey { label: "Esc", seq: "\x1b" },
    TouchKey { label: "Tab", seq: "\t" },
    TouchKey { label: "↑", seq: "\x1b[A" },
    TouchKey { label: "↓", seq: "\x1b[B" },
    TouchKey { label: "←", seq: "\x1b[D" },
    TouchKey { label: "→", seq: "\x1b[C" },
    TouchKey { label: "Enter", seq: "\r" },
    TouchKey { label: "/model", seq: "/model\r" },
    TouchKey { label: "/usage", seq: "/usage\r" },
    TouchKey { label: "Ctrl+L", seq: "\x0c" },
];

const SHELL_KEYS: &[TouchKey] = &[
    TouchKey { label: "Ctrl+C", seq: "\x03" },
    TouchKey { label: "Ctrl+D", seq: "\x04" },
    TouchKey { label: "Ctrl+L", seq: "\x0c" },
    TouchKey { label: "Ctrl+R", seq: "\x12" },
    TouchKey { label: "Tab", seq: "\t" },
    TouchKey { label: "↑", seq: "\x1b[A" },
    TouchKey { label: "↓", seq: "\x1b[B" },
    TouchKey { label: "←", seq: "\x1b[D" },
    TouchKey { label: "→", seq: "\x1b[C" },
    TouchKey { label: "Enter", seq: "\r" },
    TouchKey { label: "Esc", seq: "\x1b" },
];

const EDITOR_KEYS: &[TouchKey] = &[
    TouchKey { label: "Save", seq: "\x13" },
    TouchKey { label: "Quit", seq: "\x11" },
    TouchKey { label: "Find", seq: "\x06" },
    TouchKey { label: "Undo", seq: "\x1a" },
    TouchKey { label: "Redo", seq: "\x19" },
    TouchKey { label: "Ctrl+C", seq: "\x03" },
    TouchKey { label: "Ctrl+K", seq: "\x0b" },
    TouchKey { label: "Esc", seq: "\x1b" },
    TouchKey { label: "↑", seq: "\x1b[A" },
    TouchKey { label: "↓", seq: "\x1b[B" },
    TouchKey { label: "←", seq: "\x1b[D" },
    TouchKey { label: "→", seq: "\x1b[C" },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalStatus {
    Idle,
    Connecting,
    Connected,
    Exited(Option<i32>),
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BindKey {
    origin: u64,
    kind: PtyKind,
    backend: Backend,
    cwd: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalAction {
    CycleBackend(Backend),
    SwitchToVisual,
    CloseEditor,
}

pub struct TerminalSession {
    parser: vt100::Parser,
    client: Option<PtyClient>,
    bound: Option<BindKey>,
    status: TerminalStatus,
    cols: u16,
    rows: u16,
    scrollback: usize,
    meta_editor: String,
    input: String,
    pub kbd_open: bool,
    /// demo: fed from `demo.rs`, never connects
    demo: bool,
}

impl Default for TerminalSession {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalSession {
    pub fn new() -> Self {
        Self {
            parser: vt100::Parser::new(28, 80, SCROLLBACK_LINES),
            client: None,
            bound: None,
            status: TerminalStatus::Idle,
            cols: 80,
            rows: 28,
            scrollback: 0,
            meta_editor: String::new(),
            input: String::new(),
            kbd_open: true,
            demo: false,
        }
    }

    pub fn disconnect(&mut self) {
        self.client = None;
        self.bound = None;
        self.status = TerminalStatus::Idle;
    }

    /// Ensures a live PTY session for this `(origin, kind, backend, cwd)` when bridge is connected.
    pub fn ensure(
        &mut self,
        origin: u64,
        target: &Target,
        kind: PtyKind,
        backend: Backend,
        cwd: &str,
        ctx: &egui::Context,
    ) {
        if self.demo {
            return; // demo
        }
        let key = BindKey {
            origin,
            kind: kind.clone(),
            backend: if matches!(kind, PtyKind::Agent) { backend } else { Backend::Agy },
            cwd: if matches!(kind, PtyKind::Agent) { cwd.to_owned() } else { String::new() },
        };
        if self.bound.as_ref() != Some(&key) {
            self.connect_internal(key, target.clone(), kind, backend, cwd, false, ctx);
        }
    }

    pub fn restart(
        &mut self,
        origin: u64,
        target: &Target,
        kind: PtyKind,
        backend: Backend,
        cwd: &str,
        ctx: &egui::Context,
    ) {
        if self.demo {
            return; // demo
        }
        let key = BindKey {
            origin,
            kind: kind.clone(),
            backend: if matches!(kind, PtyKind::Agent) { backend } else { Backend::Agy },
            cwd: if matches!(kind, PtyKind::Agent) { cwd.to_owned() } else { String::new() },
        };
        self.connect_internal(key, target.clone(), kind, backend, cwd, true, ctx);
    }

    #[allow(clippy::too_many_arguments)]
    fn connect_internal(
        &mut self,
        key: BindKey,
        target: Target,
        kind: PtyKind,
        backend: Backend,
        cwd: &str,
        fresh: bool,
        ctx: &egui::Context,
    ) {
        self.client = None;
        self.parser = vt100::Parser::new(self.rows, self.cols, SCROLLBACK_LINES);
        self.scrollback = 0;
        self.meta_editor.clear();
        self.status = TerminalStatus::Connecting;
        let spec = PtySpec {
            target,
            cols: self.cols,
            rows: self.rows,
            backend,
            kind,
            cwd: (!cwd.is_empty()).then(|| cwd.to_owned()),
            fresh,
        };
        let wake = ctx.clone();
        self.client = Some(PtyClient::connect(spec, move || wake.request_repaint()));
        self.bound = Some(key);
    }

    /// demo: shows `bytes` as the session output, status Connected.
    pub(crate) fn demo_feed(&mut self, bytes: &[u8]) {
        self.demo = true;
        self.status = TerminalStatus::Connected;
        self.parser.process(bytes);
    }

    pub fn poll(&mut self) {
        let Some(client) = &self.client else { return };
        let events = client.poll();
        for ev in events {
            match ev {
                PtyEvent::Connected => {
                    self.status = TerminalStatus::Connected;
                }
                PtyEvent::Meta { editor, .. } => {
                    if !editor.is_empty() {
                        self.meta_editor = editor;
                    }
                }
                PtyEvent::Output(bytes) => {
                    self.parser.process(&bytes);
                }
                PtyEvent::Exit { code } => {
                    self.status = TerminalStatus::Exited(code);
                    let msg = format!("\r\n[Process exited with code {}]\r\n", code.unwrap_or(0));
                    self.parser.process(msg.as_bytes());
                }
                PtyEvent::Closed { error } => {
                    if !matches!(self.status, TerminalStatus::Exited(_)) {
                        self.status = match error {
                            Some(e) if !e.is_empty() => TerminalStatus::Error(e),
                            _ => TerminalStatus::Exited(None),
                        };
                    }
                }
            }
        }
    }

    pub fn send(&mut self, data: &str) {
        if self.scrollback > 0 {
            self.scrollback = 0;
            self.parser.set_scrollback(0);
        }
        if let Some(c) = &self.client {
            c.send_input(data);
        }
    }

    fn update_size(&mut self, cols: u16, rows: u16) {
        let cols = cols.clamp(24, 240);
        let rows = rows.clamp(6, 120);
        if cols != self.cols || rows != self.rows {
            self.cols = cols;
            self.rows = rows;
            self.parser.set_size(rows, cols);
            if let Some(c) = &self.client {
                c.resize(cols, rows);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        pal: &Palette,
        kind: &PtyKind,
        backend: Backend,
        connected: bool,
        show_native_fields: bool,
        id_prefix: &str,
    ) -> (Option<TerminalAction>, bool) {
        self.poll();
        let mut action: Option<TerminalAction> = None;
        let mut want_restart = false;

        // 1. Toolbar (matches TuiView.tsx)
        egui::ScrollArea::horizontal()
            .id_salt((id_prefix, "toolbar"))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
                    match kind {
                        PtyKind::Shell => {
                            let _ = pill(ui, "Shell", Some(Icon::Terminal), true, pal);
                        }
                        PtyKind::Agent => {
                            let label = format!("CLI: {}", cli_label(backend));
                            if pill(ui, &label, Some(Icon::Terminal), true, pal)
                                .on_hover_text("Tap to switch agent CLI (agy → claude → codex)")
                                .clicked()
                            {
                                action = Some(TerminalAction::CycleBackend(next_cli_backend(backend)));
                            }
                        }
                        PtyKind::Editor { file, .. } => {
                            if button(ui, ButtonKind::Secondary, Some(Icon::Close), "Close", pal, true).clicked() {
                                action = Some(TerminalAction::CloseEditor);
                            }
                            if pill(ui, "Visual", None, false, pal).clicked() {
                                action = Some(TerminalAction::SwitchToVisual);
                            }
                            let _ = pill(ui, "Terminal", None, true, pal);
                            let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
                            let badge = if self.meta_editor.is_empty() {
                                name.to_owned()
                            } else {
                                format!("{name} ({})", self.meta_editor)
                            };
                            ui.label(RichText::new(badge).size(12.0).monospace().color(pal.ink));
                        }
                    }

                    if pill(ui, "Kbd", None, self.kbd_open, pal)
                        .on_hover_text("Toggle keyboard input bar")
                        .clicked()
                    {
                        self.kbd_open = !self.kbd_open;
                    }

                    let keys = match kind {
                        PtyKind::Shell => SHELL_KEYS,
                        PtyKind::Agent => TOUCH_KEYS,
                        PtyKind::Editor { .. } => EDITOR_KEYS,
                    };
                    for k in keys {
                        if ui.small_button(k.label).clicked() {
                            self.send(k.seq);
                        }
                    }

                    if button(ui, ButtonKind::Ghost, Some(Icon::Refresh), "Restart", pal, connected).clicked() {
                        want_restart = true;
                    }
                });
            });

        // 2. Status strip when connecting / offline / exited / error
        match &self.status {
            _ if !connected => {
                ui.label(RichText::new("Connect to a bridge to use the terminal.").size(12.5).color(style::TEXT_MUTED));
            }
            TerminalStatus::Connecting => {
                ui.label(RichText::new("Starting terminal…").size(12.0).color(style::INFO));
            }
            TerminalStatus::Exited(code) => {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Session ended (exit {}).", code.unwrap_or(0)))
                            .size(12.0)
                            .color(style::TEXT_SECONDARY),
                    );
                    if ui.small_button("Restart").clicked() {
                        want_restart = true;
                    }
                });
            }
            TerminalStatus::Error(err) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("Terminal error: {err}")).size(12.0).color(style::DANGER));
                    if ui.small_button("Retry").clicked() {
                        want_restart = true;
                    }
                });
            }
            TerminalStatus::Idle | TerminalStatus::Connected => {}
        }

        // 3. Bottom native input bar (when Kbd is open and no modal covers the screen)
        let input_h = if self.kbd_open { 46.0 } else { 0.0 };

        // 4. VT100 terminal screen viewport (synced to current Orbit theme + active agent palette)
        let avail = ui.available_size();
        let term_h = (avail.y - input_h - 6.0).max(120.0);
        let is_light = ui.visuals().dark_mode.eq(&false);
        let term_bg = if is_light {
            style::lerp(pal.bg[0], Color32::WHITE, 0.45)
        } else {
            style::lerp(pal.bg[0], Color32::from_rgb(0x07, 0x09, 0x10), 0.55)
        };
        let default_fg = if is_light {
            Color32::from_rgb(0x18, 0x1b, 0x26)
        } else {
            Color32::from_rgb(0xe6, 0xe8, 0xf2)
        };

        egui::Frame::new()
            .fill(term_bg)
            .stroke(Stroke::new(1.0, pal.line()))
            .corner_radius(10)
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                let inner_w = (ui.available_width()).max(120.0);
                let inner_h = (term_h - 14.0).max(80.0);
                let font = FontId::monospace(FONT_SIZE);
                let (cell_w, cell_h) = ui.fonts_mut(|f| {
                    let w = f.glyph_width(&font, 'W').max(6.0);
                    let h = f.row_height(&font).max(13.0);
                    (w, h)
                });
                let cols = ((inner_w / cell_w).floor() as u16).max(24);
                let rows = ((inner_h / cell_h).floor() as u16).max(6);
                self.update_size(cols, rows);

                let (rect, resp) = ui.allocate_exact_size(vec2(inner_w, inner_h), egui::Sense::click_and_drag());
                if resp.clicked() {
                    resp.request_focus();
                }

                // Vertical scrollback via wheel or touch drag
                if resp.hovered() {
                    let dy = ui.input(|i| i.smooth_scroll_delta.y);
                    if dy.abs() > 1.0 {
                        let lines = (dy / cell_h).round() as isize;
                        self.adjust_scrollback(lines);
                    }
                }
                if resp.dragged() {
                    let dy = resp.drag_delta().y;
                    if dy.abs() >= cell_h * 0.5 {
                        let lines = (dy / cell_h).round() as isize;
                        self.adjust_scrollback(lines);
                    }
                }

                // Desktop keyboard forwarding when terminal canvas has focus
                if resp.has_focus() {
                    let seqs = collect_keyboard_input(ui);
                    for s in seqs {
                        self.send(&s);
                    }
                }

                let painter = ui.painter().with_clip_rect(rect);
                let screen = self.parser.screen();
                let (s_rows, s_cols) = screen.size();
                let (cur_r, cur_c) = screen.cursor_position();
                let show_cursor = !screen.hide_cursor() && screen.scrollback() == 0 && self.status == TerminalStatus::Connected;

                for r in 0..s_rows {
                    let y = rect.top() + f32::from(r) * cell_h;
                    if y > rect.bottom() {
                        break;
                    }
                    let job = build_row_layout(screen, r, s_cols, font.clone(), default_fg, term_bg, show_cursor && r == cur_r, cur_c, pal, is_light);
                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                    painter.galley(pos2(rect.left(), y), galley, default_fg);
                }

                if self.scrollback > 0 {
                    let badge_text = format!("↑ {} lines", self.scrollback);
                    let galley = style::galley(ui, &badge_text, 11.0, pal.ink);
                    let bw = galley.size().x + 14.0;
                    let br = egui::Rect::from_min_size(pos2(rect.right() - bw - 6.0, rect.top() + 6.0), vec2(bw, 22.0));
                    painter.rect_filled(br, 8.0, alpha(pal.agent[0], 0.85));
                    painter.galley(br.center() - galley.size() / 2.0, galley, Color32::WHITE);
                }
            });

        // 5. Native input bar at the bottom
        if self.kbd_open {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                let avail_w = (ui.available_width() - 68.0).max(80.0);
                let mut send_now = false;
                if show_native_fields {
                    let opts = TextFieldOptions {
                        hint: "Type command or text…",
                        kind: FieldKind::Url,
                        accent: pal.agent[1],
                        font_size: 13.5,
                        ..Default::default()
                    };
                    let out = ui
                        .allocate_ui_with_layout(vec2(avail_w, 36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            field_box(ui, false, pal, |ui| text_field(ui, (id_prefix, "pty-input"), &mut self.input, &opts))
                        })
                        .inner;
                    if out.submitted {
                        send_now = true;
                    }
                } else {
                    let _ = ui.allocate_exact_size(vec2(avail_w, 36.0), egui::Sense::hover());
                }
                if button(ui, ButtonKind::Primary, None, "Send", pal, connected).clicked() {
                    send_now = true;
                }
                if send_now && connected {
                    let mut payload = std::mem::take(&mut self.input);
                    payload.push('\r');
                    self.send(&payload);
                }
            });
        }

        (action, want_restart)
    }

    fn adjust_scrollback(&mut self, delta_lines: isize) {
        let next = if delta_lines >= 0 {
            self.scrollback.saturating_add(delta_lines as usize)
        } else {
            self.scrollback.saturating_sub((-delta_lines) as usize)
        };
        self.parser.set_scrollback(next);
        self.scrollback = self.parser.screen().scrollback();
    }
}

fn cli_label(b: Backend) -> &'static str {
    match b {
        Backend::Agy => "agy",
        Backend::Claude => "claude",
        Backend::Codex => "codex",
        Backend::Local => "agy",
    }
}

fn next_cli_backend(b: Backend) -> Backend {
    match b {
        Backend::Agy => Backend::Claude,
        Backend::Claude => Backend::Codex,
        Backend::Codex | Backend::Local => Backend::Agy,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_row_layout(
    screen: &vt100::Screen,
    row: u16,
    cols: u16,
    font: FontId,
    default_fg: Color32,
    default_bg: Color32,
    cursor_on_row: bool,
    cursor_col: u16,
    pal: &Palette,
    is_light: bool,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let mut run_text = String::new();
    let mut run_style: Option<(Color32, Color32, bool, bool)> = None;

    let flush = |job: &mut egui::text::LayoutJob, text: &mut String, style: Option<(Color32, Color32, bool, bool)>| {
        if text.is_empty() {
            return;
        }
        let (fg, bg, underline, italics) = style.unwrap_or((default_fg, Color32::TRANSPARENT, false, false));
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: fg,
                background: bg,
                underline: if underline { Stroke::new(1.0, fg) } else { Stroke::NONE },
                italics,
                ..Default::default()
            },
        );
        text.clear();
    };

    for c in 0..cols {
        let Some(cell) = screen.cell(row, c) else { continue };
        if cell.is_wide_continuation() {
            continue;
        }
        let mut fg = ansi_color(cell.fgcolor(), default_fg, pal, is_light);
        let mut bg = ansi_color(cell.bgcolor(), default_bg, pal, is_light);
        if cell.inverse() {
            std::mem::swap(&mut fg, &mut bg);
        }
        if cell.bold() && matches!(cell.fgcolor(), vt100::Color::Default) {
            fg = if is_light { Color32::BLACK } else { Color32::WHITE };
        }
        let is_cursor = cursor_on_row && c == cursor_col;
        if is_cursor {
            fg = term_bg_contrast(pal.agent[0]);
            bg = pal.agent[0];
        }
        let bg_draw = if bg == default_bg { Color32::TRANSPARENT } else { bg };
        let style = (fg, bg_draw, cell.underline(), cell.italic());
        if run_style != Some(style) {
            flush(&mut job, &mut run_text, run_style);
            run_style = Some(style);
        }
        let ch = cell.contents();
        if ch.is_empty() {
            run_text.push(' ');
        } else {
            run_text.push_str(&ch);
        }
    }
    flush(&mut job, &mut run_text, run_style);
    job
}

fn term_bg_contrast(c: Color32) -> Color32 {
    let luma = 0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b());
    if luma > 140.0 {
        Color32::from_rgb(0x0b, 0x0d, 0x15)
    } else {
        Color32::WHITE
    }
}

fn ansi_color(c: vt100::Color, fallback: Color32, pal: &Palette, is_light: bool) -> Color32 {
    match c {
        vt100::Color::Default => fallback,
        vt100::Color::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        vt100::Color::Idx(idx) => xterm_256(idx, pal, is_light),
    }
}

fn xterm_256(idx: u8, pal: &Palette, is_light: bool) -> Color32 {
    const ANSI16_DARK: [(u8, u8, u8); 16] = [
        (0x16, 0x19, 0x26), // black
        (0xf7, 0x76, 0x8e), // red
        (0x9e, 0xce, 0x6a), // green
        (0xe0, 0xaf, 0x68), // yellow
        (0x7a, 0xa2, 0xf7), // blue
        (0xbb, 0x9a, 0xf7), // magenta
        (0x7d, 0xcf, 0xff), // cyan
        (0xc0, 0xca, 0xf5), // white
        (0x56, 0x5f, 0x89), // bright black
        (0xff, 0x89, 0x9d), // bright red
        (0xb9, 0xf2, 0x7c), // bright green
        (0xff, 0xc7, 0x77), // bright yellow
        (0x8d, 0xb0, 0xff), // bright blue
        (0xd0, 0xb4, 0xff), // bright magenta
        (0xa4, 0xda, 0xff), // bright cyan
        (0xf4, 0xf6, 0xff), // bright white
    ];
    const ANSI16_LIGHT: [(u8, u8, u8); 16] = [
        (0x1c, 0x20, 0x30),
        (0xc6, 0x28, 0x4b),
        (0x2e, 0x7d, 0x32),
        (0x9c, 0x65, 0x00),
        (0x1e, 0x5c, 0xc7),
        (0x7c, 0x3a, 0xed),
        (0x0b, 0x72, 0x85),
        (0x4b, 0x55, 0x63),
        (0x6b, 0x72, 0x80),
        (0xdc, 0x26, 0x26),
        (0x16, 0xa3, 0x4a),
        (0xb4, 0x53, 0x09),
        (0x25, 0x63, 0xeb),
        (0x93, 0x33, 0xea),
        (0x08, 0x91, 0xb2),
        (0x11, 0x18, 0x27),
    ];
    // Tint primary ANSI accent slots (blue/magenta/cyan) with the active Orbit agent palette.
    match idx {
        4 => return style::lerp(pal.agent[0], Color32::from_rgb(0x7a, 0xa2, 0xf7), 0.25),
        5 => return style::lerp(pal.agent[1], Color32::from_rgb(0xbb, 0x9a, 0xf7), 0.25),
        6 => return style::lerp(pal.agent[2], Color32::from_rgb(0x7d, 0xcf, 0xff), 0.25),
        12 => return pal.agent[0],
        13 => return pal.agent[1],
        14 => return pal.agent[2],
        _ => {}
    }
    if idx < 16 {
        let table = if is_light { &ANSI16_LIGHT } else { &ANSI16_DARK };
        let (r, g, b) = table[idx as usize];
        return Color32::from_rgb(r, g, b);
    }
    if idx < 232 {
        let n = idx - 16;
        let to_c = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
        return Color32::from_rgb(to_c(n / 36), to_c((n / 6) % 6), to_c(n % 6));
    }
    let gray = 8 + (idx - 232) * 10;
    Color32::from_rgb(gray, gray, gray)
}

fn collect_keyboard_input(ui: &egui::Ui) -> Vec<String> {
    let mut out = Vec::new();
    ui.input(|i| {
        for ev in &i.events {
            match ev {
                egui::Event::Text(t) if !t.is_empty() => out.push(t.clone()),
                egui::Event::Key { key, pressed: true, modifiers, .. } => {
                    if modifiers.ctrl
                        && let Some(byte) = ctrl_key_byte(*key)
                    {
                        out.push(String::from(byte as char));
                        continue;
                    }
                    let seq = match key {
                        egui::Key::Enter => Some("\r"),
                        egui::Key::Backspace => Some("\x7f"),
                        egui::Key::Tab => Some("\t"),
                        egui::Key::Escape => Some("\x1b"),
                        egui::Key::ArrowUp => Some("\x1b[A"),
                        egui::Key::ArrowDown => Some("\x1b[B"),
                        egui::Key::ArrowRight => Some("\x1b[C"),
                        egui::Key::ArrowLeft => Some("\x1b[D"),
                        egui::Key::Home => Some("\x1b[H"),
                        egui::Key::End => Some("\x1b[F"),
                        egui::Key::Delete => Some("\x1b[3~"),
                        _ => None,
                    };
                    if let Some(s) = seq {
                        out.push(s.to_owned());
                    }
                }
                _ => {}
            }
        }
    });
    out
}

fn ctrl_key_byte(key: egui::Key) -> Option<u8> {
    Some(match key {
        egui::Key::A => 1,
        egui::Key::B => 2,
        egui::Key::C => 3,
        egui::Key::D => 4,
        egui::Key::E => 5,
        egui::Key::F => 6,
        egui::Key::K => 11,
        egui::Key::L => 12,
        egui::Key::N => 14,
        egui::Key::P => 16,
        egui::Key::Q => 17,
        egui::Key::R => 18,
        egui::Key::S => 19,
        egui::Key::U => 21,
        egui::Key::W => 23,
        egui::Key::X => 24,
        egui::Key::Y => 25,
        egui::Key::Z => 26,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vt100_parses_ansi_text_and_colors() {
        let mut sess = TerminalSession::new();
        sess.parser.process(b"\x1b[32mhello\x1b[0m world");
        let screen = sess.parser.screen();
        assert_eq!(screen.cell(0, 0).unwrap().contents(), "h");
        assert_eq!(screen.cell(0, 0).unwrap().fgcolor(), vt100::Color::Idx(2));
        assert_eq!(screen.cell(0, 6).unwrap().contents(), "w");
        assert_eq!(screen.cell(0, 6).unwrap().fgcolor(), vt100::Color::Default);
    }

    #[test]
    fn cli_backend_cycles_agent_clis() {
        assert_eq!(next_cli_backend(Backend::Agy), Backend::Claude);
        assert_eq!(next_cli_backend(Backend::Claude), Backend::Codex);
        assert_eq!(next_cli_backend(Backend::Codex), Backend::Agy);
    }
}
