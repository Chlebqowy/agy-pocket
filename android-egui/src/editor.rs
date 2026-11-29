//! Native Editor tab (PLAN Z2): file browser (`EditorHome`) + Visual editor + Terminal editor toggle.
//!
//! Matches `web/src/components/EditorHome.tsx` and `web/src/components/VisualEditorView.tsx`:
//! - Browse folders & files (`fs:list_dirs` with `includeFiles: true`), recent files, `+ File`, `+ Folder`.
//! - Visual mode: Close, `Visual | Terminal` toggle, dirty dot, Find bar (prev/next + match count),
//!   Undo/Redo history, Wrap, Highlight preview (via `syntect`), Reload, Save (`file:write`), status bar.
//! - Terminal mode: opens the same file in [`crate::terminal::TerminalSession`] (`cmd=editor`), and
//!   reloads content when switching back to Visual mode.

use crate::OrbitApp;
use crate::connection::Status;
use crate::fonts::{Family, TextStyle, Weight};
use crate::fx::{self, Floating, Fx};
use crate::settings_ui::SettingsTab;
use crate::style::{self, ButtonKind, Icon, Palette, button, card, field_box, pill};
use crate::terminal::{self, KeyLook, TerminalAction, TerminalSession, TuiKey};
use crate::text_field::{FieldKind, TextFieldOptions, text_field};
use crate::theme::{self, RADIUS_SM, Tone};
use egui::{Color32, CornerRadius, FontId, RichText, Sense, Shape, Stroke, TextFormat, pos2, vec2};
use orbit_proto::{ClientEvent, PtyKind, ServerEvent, request};
use serde_json::Value;
use std::sync::OnceLock;
use syntect::easy::HighlightLines;
use syntect::highlighting::ThemeSet;
use syntect::parsing::SyntaxSet;

const MAX_HISTORY: usize = 100;
const MAX_HIGHLIGHT_LINES: usize = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorMode {
    #[default]
    Visual,
    Terminal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateKind {
    File,
    Dir,
}

#[derive(Debug, Clone)]
pub struct FsEntry {
    pub name: String,
    pub path: String,
}

#[derive(Default)]
pub struct EditorState {
    // Home file browser
    pub cwd: String,
    pub path_input: String,
    pub parent: Option<String>,
    pub home: Option<String>,
    pub dirs: Vec<FsEntry>,
    pub files: Vec<FsEntry>,
    pub loading_dir: bool,
    pub dir_error: String,
    pub creating: Option<CreateKind>,
    pub new_name: String,
    browse_req: Option<u64>,
    create_req: Option<u64>,
    initialized_browser: bool,

    // Open file
    pub open_path: Option<String>,
    pub mode: EditorMode,
    pub saved_content: String,
    pub draft: String,
    pub loading_file: bool,
    pub saving: bool,
    pub file_error: Option<String>,
    read_req: Option<u64>,
    write_req: Option<u64>,

    // Visual editor helpers
    history: Vec<String>,
    history_idx: usize,
    pub find_open: bool,
    pub find_query: String,
    pub match_idx: usize,
    pub active_line: usize,
    pub wrap: bool,
    pub preview_highlight: bool,

    // Terminal editor PTY
    pub term: TerminalSession,
}

pub enum EditorEvent {
    CreatedFile(String),
    CreatedDir(String),
    Saved(String),
}

impl EditorState {
    pub fn is_dirty(&self) -> bool {
        self.open_path.is_some() && self.draft != self.saved_content
    }

    pub fn close_file(&mut self) {
        self.open_path = None;
        self.saved_content.clear();
        self.draft.clear();
        self.history.clear();
        self.history_idx = 0;
        self.file_error = None;
        self.loading_file = false;
        self.saving = false;
        self.find_open = false;
        self.preview_highlight = false;
        self.term.disconnect();
    }

    /// demo: an open file without asking a bridge.
    pub(crate) fn demo_open(&mut self, path: &str, mode: EditorMode, content: &str) {
        self.initialized_browser = true;
        self.open_path = Some(path.to_owned());
        self.mode = mode;
        self.saved_content = content.to_owned();
        self.draft = content.to_owned();
        self.loading_file = false;
        self.reset_history(content);
    }

    /// demo: the Open-a-file card with realistic sample bridge entries.
    pub(crate) fn initialized_browser_demo(&mut self) {
        self.initialized_browser = true;
        if self.cwd.is_empty() {
            self.cwd = "~/projects/metrics-collector".into();
            self.path_input = self.cwd.clone();
            self.parent = Some("~/projects".into());
            self.home = Some("~".into());
        }
        if self.dirs.is_empty() && self.files.is_empty() {
            self.dirs = vec![
                FsEntry { name: "src".into(), path: "~/projects/metrics-collector/src".into() },
                FsEntry { name: "tests".into(), path: "~/projects/metrics-collector/tests".into() },
                FsEntry { name: "docs".into(), path: "~/projects/metrics-collector/docs".into() },
            ];
            self.files = vec![
                FsEntry { name: "Cargo.toml".into(), path: "~/projects/metrics-collector/Cargo.toml".into() },
                FsEntry { name: "README.md".into(), path: "~/projects/metrics-collector/README.md".into() },
                FsEntry { name: "writer.rs".into(), path: "~/projects/metrics-collector/src/db/writer.rs".into() },
                FsEntry { name: "schema.sql".into(), path: "~/projects/metrics-collector/src/db/schema.sql".into() },
            ];
        }
    }

    /// Micro-style indent / dedent on a 1-based line (2 spaces).
    pub fn indent_line(&mut self, line_1based: usize, dedent: bool) {
        let mut lines: Vec<String> = self.draft.split('\n').map(str::to_owned).collect();
        let idx = line_1based.saturating_sub(1).min(lines.len().saturating_sub(1));
        if let Some(line) = lines.get_mut(idx) {
            if dedent {
                if let Some(rest) = line.strip_prefix("  ") {
                    *line = rest.to_owned();
                } else if let Some(rest) = line.strip_prefix('\t') {
                    *line = rest.to_owned();
                }
            } else {
                line.insert_str(0, "  ");
            }
            self.draft = lines.join("\n");
            let snap = self.draft.clone();
            self.record_edit(&snap);
        }
    }

    /// Micro-style duplicate line (`Ctrl+D`) on a 1-based line.
    pub fn duplicate_line(&mut self, line_1based: usize) {
        let mut lines: Vec<String> = self.draft.split('\n').map(str::to_owned).collect();
        let idx = line_1based.saturating_sub(1).min(lines.len().saturating_sub(1));
        if let Some(copy) = lines.get(idx).cloned() {
            lines.insert(idx + 1, copy);
            self.draft = lines.join("\n");
            self.active_line = idx + 2;
            let snap = self.draft.clone();
            self.record_edit(&snap);
        }
    }

    pub fn reset_for_connection(&mut self) {
        self.initialized_browser = false;
        self.term.disconnect();
    }

    fn reset_history(&mut self, text: &str) {
        self.history.clear();
        self.history.push(text.to_owned());
        self.history_idx = 0;
    }

    pub fn record_edit(&mut self, next: &str) {
        if self.history.get(self.history_idx).map(String::as_str) == Some(next) {
            return;
        }
        self.history.truncate(self.history_idx + 1);
        self.history.push(next.to_owned());
        if self.history.len() > MAX_HISTORY {
            self.history.remove(0);
        }
        self.history_idx = self.history.len().saturating_sub(1);
    }

    pub fn can_undo(&self) -> bool {
        self.history_idx > 0
    }

    pub fn can_redo(&self) -> bool {
        self.history_idx + 1 < self.history.len()
    }

    pub fn undo(&mut self) {
        if self.history_idx > 0 {
            self.history_idx -= 1;
            self.draft = self.history[self.history_idx].clone();
        }
    }

    pub fn redo(&mut self) {
        if self.history_idx + 1 < self.history.len() {
            self.history_idx += 1;
            self.draft = self.history[self.history_idx].clone();
        }
    }

    pub fn ingest(&mut self, events: &[ClientEvent]) -> Vec<EditorEvent> {
        let mut out = Vec::new();
        for ev in events {
            match ev {
                ClientEvent::Event { event, req_id } => {
                    if self.browse_req.is_some() && *req_id == self.browse_req {
                        self.browse_req = None;
                        self.loading_dir = false;
                        match event {
                            ServerEvent::Other { value, .. } => {
                                let cwd = value.get("cwd").or_else(|| value.get("path")).and_then(Value::as_str).unwrap_or("").to_owned();
                                if !cwd.is_empty() {
                                    self.cwd = cwd.clone();
                                    self.path_input = cwd;
                                }
                                self.parent = value.get("parent").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
                                self.home = value.get("home").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
                                self.dirs = parse_entries(value.get("dirs"));
                                self.files = parse_entries(value.get("files"));
                                self.dir_error = value.get("error").and_then(Value::as_str).unwrap_or("").to_owned();
                            }
                            ServerEvent::Error { message } => {
                                self.dir_error = if message.is_empty() { "Could not list files".into() } else { message.clone() };
                            }
                            _ => {}
                        }
                    }
                    if self.create_req.is_some() && *req_id == self.create_req {
                        self.create_req = None;
                        let kind = self.creating.take();
                        match event {
                            ServerEvent::Other { value, .. } => {
                                self.new_name.clear();
                                self.dir_error.clear();
                                if let Some(p) = value.get("path").and_then(Value::as_str) {
                                    match kind {
                                        Some(CreateKind::File) => out.push(EditorEvent::CreatedFile(p.to_owned())),
                                        _ => out.push(EditorEvent::CreatedDir(p.to_owned())),
                                    }
                                }
                            }
                            ServerEvent::Error { message } => {
                                self.dir_error = if message.is_empty() { "Could not create item".into() } else { message.clone() };
                            }
                            _ => {}
                        }
                    }
                    if self.read_req.is_some() && *req_id == self.read_req {
                        self.read_req = None;
                        self.loading_file = false;
                        match event {
                            ServerEvent::Other { value, .. } => {
                                if let Some(p) = value.get("path").and_then(Value::as_str)
                                    && !p.is_empty()
                                {
                                    self.open_path = Some(p.to_owned());
                                }
                                let content = value.get("content").and_then(Value::as_str).unwrap_or("").to_owned();
                                self.saved_content = content.clone();
                                self.draft = content;
                                self.reset_history(&self.saved_content.clone());
                                self.file_error = None;
                            }
                            ServerEvent::Error { message } => {
                                self.file_error = Some(if message.is_empty() { "Could not read file".into() } else { message.clone() });
                            }
                            _ => {}
                        }
                    }
                    if self.write_req.is_some() && *req_id == self.write_req {
                        self.write_req = None;
                        self.saving = false;
                        match event {
                            ServerEvent::Other { value, .. } => {
                                self.saved_content = self.draft.clone();
                                self.file_error = None;
                                let p = value
                                    .get("path")
                                    .and_then(Value::as_str)
                                    .map(str::to_owned)
                                    .or_else(|| self.open_path.clone())
                                    .unwrap_or_default();
                                out.push(EditorEvent::Saved(p));
                            }
                            ServerEvent::Error { message } => {
                                self.file_error = Some(if message.is_empty() { "Could not save file".into() } else { message.clone() });
                            }
                            _ => {}
                        }
                    }
                }
                ClientEvent::SendFailed { req_id } => {
                    if self.browse_req == Some(*req_id) {
                        self.browse_req = None;
                        self.loading_dir = false;
                        self.dir_error = "Could not reach bridge".into();
                    }
                    if self.create_req == Some(*req_id) {
                        self.create_req = None;
                        self.dir_error = "Could not reach bridge".into();
                    }
                    if self.read_req == Some(*req_id) {
                        self.read_req = None;
                        self.loading_file = false;
                        self.file_error = Some("Could not reach bridge".into());
                    }
                    if self.write_req == Some(*req_id) {
                        self.write_req = None;
                        self.saving = false;
                        self.file_error = Some("Could not save file: bridge disconnected".into());
                    }
                }
                _ => {}
            }
        }
        out
    }
}

fn parse_entries(v: Option<&Value>) -> Vec<FsEntry> {
    v.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let path = item.get("path").and_then(Value::as_str)?.to_owned();
                    let name = item.get("name").and_then(Value::as_str).unwrap_or(&path).to_owned();
                    Some(FsEntry { name, path })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn leaf_name(p: &str) -> &str {
    p.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(p)
}

/// Case-insensitive substring search returning `(1-based line, 1-based col, line_preview)` matches.
pub fn find_matches(text: &str, query: &str) -> Vec<(usize, usize, String)> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let q_low = q.to_lowercase();
    let mut hits = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let low = line.to_lowercase();
        let mut offset = 0;
        while let Some(pos) = low[offset..].find(&q_low) {
            let byte_col = offset + pos;
            let char_col = low[..byte_col].chars().count() + 1;
            hits.push((idx + 1, char_col, line.trim().chars().take(60).collect()));
            offset = byte_col + q_low.len().max(1);
            if hits.len() >= 500 {
                return hits;
            }
        }
    }
    hits
}

fn syntax_set() -> &'static SyntaxSet {
    static SS: OnceLock<SyntaxSet> = OnceLock::new();
    SS.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn theme_set() -> &'static ThemeSet {
    static TS: OnceLock<ThemeSet> = OnceLock::new();
    TS.get_or_init(ThemeSet::load_defaults)
}

pub fn detect_filetype(path: &str) -> String {
    let ss = syntax_set();
    let ext = path.rsplit('.').next().unwrap_or("");
    ss.find_syntax_by_extension(ext)
        .or_else(|| ss.find_syntax_by_token(leaf_name(path)))
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "Plain Text".into())
}

fn build_highlighted_code(path: &str, text: &str, is_light: bool, query: &str) -> egui::text::LayoutJob {
    let ss = syntax_set();
    let ts = theme_set();
    let theme_name = if is_light { "InspiredGitHub" } else { "base16-ocean.dark" };
    let theme = ts.themes.get(theme_name).or_else(|| ts.themes.values().next()).unwrap();
    let ext = path.rsplit('.').next().unwrap_or("");
    let syntax = ss.find_syntax_by_extension(ext).unwrap_or_else(|| ss.find_syntax_plain_text());
    let mut hl = HighlightLines::new(syntax, theme);

    let font = FontId::monospace(12.5);
    let gutter_col = style::TEXT_MUTED;
    let q_low = query.trim().to_lowercase();
    let mut job = egui::text::LayoutJob::default();

    for (idx, raw_line) in text.split('\n').enumerate() {
        let line_no = format!("{:>4} ", idx + 1);
        job.append(
            &line_no,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: gutter_col,
                ..Default::default()
            },
        );
        let line_with_nl = format!("{raw_line}\n");
        let is_match_line = !q_low.is_empty() && raw_line.to_lowercase().contains(&q_low);
        let line_bg = if is_match_line {
            Color32::from_rgba_unmultiplied(0xf0, 0xb5, 0x4a, 42)
        } else {
            Color32::TRANSPARENT
        };
        if idx < MAX_HIGHLIGHT_LINES
            && let Ok(ranges) = hl.highlight_line(&line_with_nl, ss)
        {
            for (st, piece) in ranges {
                let fg = Color32::from_rgb(st.foreground.r, st.foreground.g, st.foreground.b);
                job.append(
                    piece,
                    0.0,
                    TextFormat {
                        font_id: font.clone(),
                        color: fg,
                        background: line_bg,
                        ..Default::default()
                    },
                );
            }
        } else {
            job.append(
                &line_with_nl,
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color: if is_light { Color32::from_rgb(0x1b, 0x20, 0x33) } else { style::TEXT },
                    background: line_bg,
                    ..Default::default()
                },
            );
        }
    }
    job
}

impl OrbitApp {
    pub(crate) fn open_editor_tab(&mut self, file_path: &str, mode: EditorMode) {
        self.active_tab = crate::ViewTab::Editor;
        let clean = file_path.trim();
        if !clean.is_empty() {
            self.open_editor_file(clean, mode);
        } else if !self.editor.initialized_browser {
            self.editor.initialized_browser = true;
            let cwd = self.current_cwd();
            self.browse_editor_dir(if cwd.is_empty() { None } else { Some(cwd.as_str()) });
        }
    }

    pub(crate) fn browse_editor_dir(&mut self, target: Option<&str>) {
        if self.conn.status() != Status::Connected {
            return;
        }
        if self.conn.is_demo() {
            return; // demo
        }
        let base = self.current_cwd();
        self.editor.loading_dir = true;
        self.editor.dir_error.clear();
        self.editor.browse_req = self.conn.send(request::list_dirs(target, (!base.is_empty()).then_some(base.as_str()), true));
    }

    pub(crate) fn open_editor_file(&mut self, path: &str, mode: EditorMode) {
        let clean = path.trim();
        if clean.is_empty() {
            return;
        }
        self.editor.open_path = Some(clean.to_owned());
        self.editor.mode = mode;
        self.editor.file_error = None;
        self.record_recent_file(clean);
        if mode == EditorMode::Visual {
            self.reload_editor_file();
        }
    }

    pub(crate) fn reload_editor_file(&mut self) {
        let Some(path) = self.editor.open_path.clone() else { return };
        if self.conn.status() != Status::Connected {
            self.editor.file_error = Some("Connect to a bridge to load this file.".into());
            return;
        }
        if self.conn.is_demo() {
            return; // demo
        }
        let cwd = self.current_cwd();
        self.editor.loading_file = true;
        self.editor.file_error = None;
        self.editor.read_req = self.conn.send(request::file_read(&path, (!cwd.is_empty()).then_some(cwd.as_str())));
    }

    pub(crate) fn save_editor_file(&mut self) {
        let Some(path) = self.editor.open_path.clone() else { return };
        if self.conn.status() != Status::Connected || self.editor.saving {
            return;
        }
        let cwd = self.current_cwd();
        self.editor.saving = true;
        self.editor.file_error = None;
        self.editor.write_req = self.conn.send(request::file_write(
            &path,
            (!cwd.is_empty()).then_some(cwd.as_str()),
            &self.editor.draft,
        ));
    }

    pub(crate) fn record_recent_file(&mut self, path: &str) {
        let clean = path.trim();
        if clean.is_empty() {
            return;
        }
        self.settings.recent_files.retain(|p| p != clean);
        self.settings.recent_files.insert(0, clean.to_owned());
        self.settings.recent_files.truncate(8);
        self.mark_dirty();
    }

    pub(crate) fn handle_editor_events(&mut self, events: &[ClientEvent]) {
        for ev in self.editor.ingest(events) {
            match ev {
                EditorEvent::CreatedFile(p) => {
                    self.toast(format!("Created {}", leaf_name(&p)));
                    self.open_editor_file(&p, EditorMode::Visual);
                }
                EditorEvent::CreatedDir(p) => {
                    self.toast(format!("Created folder {}", leaf_name(&p)));
                    self.browse_editor_dir(Some(&p));
                }
                EditorEvent::Saved(p) => {
                    self.toast(format!("Saved {}", leaf_name(&p)));
                }
            }
        }
    }

    pub(crate) fn editor_view(&mut self, ui: &mut egui::Ui, pal: &Palette, show_native_fields: bool) {
        let connected = self.conn.status() == Status::Connected;
        if let Some(open_path) = self.editor.open_path.clone() {
            match self.editor.mode {
                EditorMode::Visual => self.editor_visual_view(ui, pal, &open_path, connected, show_native_fields),
                EditorMode::Terminal => self.editor_terminal_view(ui, pal, &open_path, connected, show_native_fields),
            }
        } else {
            if connected && !self.editor.initialized_browser {
                self.editor.initialized_browser = true;
                let cwd = self.current_cwd();
                self.browse_editor_dir(if cwd.is_empty() { None } else { Some(cwd.as_str()) });
            }
            self.editor_home_view(ui, pal, connected, show_native_fields);
        }
    }

    fn editor_home_view(&mut self, ui: &mut egui::Ui, pal: &Palette, connected: bool, show_native_fields: bool) {
        let mut go_dir: Option<String> = None;
        let mut open_file: Option<String> = None;
        let mut create_req: Option<(CreateKind, String)> = None;

        // .editor-home-card: centered up to 640px, glass-strong + border-strong + decor blobs
        let avail_w = ui.available_width();
        let card_w = avail_w.clamp(160.0, 640.0);
        let side_pad = ((avail_w - card_w) * 0.5).max(0.0);
        let fx_clock = Fx::of(ui.ctx());
        let fx_tokens = fx::Tokens::resolve(self.settings.theme, pal, None);
        let env = fx::Env { t: &fx_tokens, frost: self.backdrop.frost(), busy: false, launching: false, fx: fx_clock };
        let h_id = egui::Id::unique("orbit-editor-home-h");
        let prev_h = ui.ctx().data(|d| d.get_temp::<f32>(h_id)).unwrap_or(0.0);

        egui::Frame::new()
            .inner_margin(egui::Margin { left: side_pad.round() as i8, right: side_pad.round() as i8, top: 8, bottom: 8 })
            .show(ui, |ui| {
                ui.set_width(card_w);
                let start = ui.cursor().min;
                let slot = ui.painter().add(Shape::Noop);
                if prev_h > 0.5 {
                    fx::floating(ui.painter(), egui::Rect::from_min_size(start, vec2(card_w, prev_h)), Floating::EditorHomeCard, &env);
                }

                let inner = egui::Frame::new().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
                    ui.set_width((card_w - 32.0).max(120.0));
                    ui.spacing_mut().item_spacing = vec2(8.0, 10.0);

                    // .editor-home-head: 28x28 .tool-icon.tone-edit + Display title
                    ui.horizontal(|ui| {
                        let edit_col = pal.tone(Tone::Edit);
                        let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                        ui.painter().rect_filled(r, RADIUS_SM, theme::fade(edit_col, 0.18));
                        style::paint_icon(ui.painter(), Icon::Code, r.center(), 15.0, edit_col);
                        let tg = TextStyle::web(Family::Display, Weight::W700, 16.0).galley(ui, "Open a file", pal.text);
                        let (tr, _) = ui.allocate_exact_size(tg.size(), Sense::hover());
                        ui.painter().galley(tr.min, tg, pal.text);
                    });

                    if !connected {
                        let g = TextStyle::web(Family::Sans, Weight::W400, 12.0).galley(ui, "Connect to a bridge to browse its files.", pal.text_muted);
                        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                        ui.painter().galley(r.min, g, pal.text_muted);
                        return;
                    }

                    // Path bar + Go
                    ui.horizontal(|ui| {
                        let avail = (ui.available_width() - 56.0).max(80.0);
                        if show_native_fields {
                            let opts = TextFieldOptions {
                                hint: "~/projects",
                                kind: FieldKind::Url,
                                accent: pal.agent[1],
                                font_size: 13.0,
                                ..Default::default()
                            };
                            let out = ui
                                .allocate_ui_with_layout(vec2(avail, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    field_box(ui, false, pal, |ui| text_field(ui, "editor-path", &mut self.editor.path_input, &opts))
                                })
                                .inner;
                            if out.submitted {
                                go_dir = Some(self.editor.path_input.trim().to_owned());
                            }
                        } else {
                            let _ = ui.allocate_exact_size(vec2(avail, 34.0), Sense::hover());
                        }
                        if button(ui, ButtonKind::Secondary, None, "Go", pal, !self.editor.loading_dir).clicked() {
                            go_dir = Some(self.editor.path_input.trim().to_owned());
                        }
                    });

                    // Quick chips: ~ Home, .. Up, + File, + Folder
                    ui.horizontal_wrapped(|ui| {
                        if pill(ui, "~ Home", None, false, pal).clicked() {
                            go_dir = Some(self.editor.home.clone().unwrap_or_else(|| "~".into()));
                        }
                        if let Some(parent) = self.editor.parent.clone()
                            && pill(ui, ".. Up", None, false, pal).clicked()
                        {
                            go_dir = Some(parent);
                        }
                        if pill(ui, "File", Some(Icon::Plus), self.editor.creating == Some(CreateKind::File), pal).clicked() {
                            self.editor.creating = if self.editor.creating == Some(CreateKind::File) { None } else { Some(CreateKind::File) };
                            self.editor.new_name.clear();
                        }
                        if pill(ui, "Folder", Some(Icon::Plus), self.editor.creating == Some(CreateKind::Dir), pal).clicked() {
                            self.editor.creating = if self.editor.creating == Some(CreateKind::Dir) { None } else { Some(CreateKind::Dir) };
                            self.editor.new_name.clear();
                        }
                    });

                    // Recent files
                    let recent = self.settings.recent_files.clone();
                    if !recent.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            let rg = TextStyle::web(Family::Sans, Weight::W600, 12.0).galley(ui, "Recent:", pal.text_muted);
                            let (rr, _) = ui.allocate_exact_size(vec2(rg.size().x, 28.0), Sense::hover());
                            ui.painter().galley(pos2(rr.left(), rr.center().y - rg.size().y / 2.0), rg, pal.text_muted);
                            for p in recent.iter().take(5) {
                                if pill(ui, leaf_name(p), Some(Icon::File), false, pal).on_hover_text(p).clicked() {
                                    open_file = Some(p.clone());
                                }
                            }
                        });
                    }

                    // Inline new file / folder creator
                    if let Some(kind) = self.editor.creating {
                        ui.horizontal(|ui| {
                            let avail = (ui.available_width() - 134.0).max(80.0);
                            let hint = if kind == CreateKind::File { "New file name" } else { "New folder name" };
                            let mut submit = false;
                            if show_native_fields {
                                let opts = TextFieldOptions {
                                    hint,
                                    kind: FieldKind::Url,
                                    accent: pal.agent[1],
                                    font_size: 13.0,
                                    ..Default::default()
                                };
                                let out = ui
                                    .allocate_ui_with_layout(vec2(avail, 34.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                        field_box(ui, false, pal, |ui| text_field(ui, "editor-new-item", &mut self.editor.new_name, &opts))
                                    })
                                    .inner;
                                submit = out.submitted;
                            } else {
                                let _ = ui.allocate_exact_size(vec2(avail, 34.0), Sense::hover());
                            }
                            let can_create = !self.editor.new_name.trim().is_empty();
                            if (button(ui, ButtonKind::Primary, None, "Create", pal, can_create).clicked() || submit) && can_create {
                                create_req = Some((kind, self.editor.new_name.trim().to_owned()));
                            }
                            if button(ui, ButtonKind::Ghost, None, "Cancel", pal, true).clicked() {
                                self.editor.creating = None;
                            }
                        });
                    }

                    if !self.editor.dir_error.is_empty() {
                        ui.label(RichText::new(&self.editor.dir_error).size(12.0).color(pal.danger));
                    }

                    // Scrollable folders & files list inside a single clean `.dir-list` container
                    let list_h = (ui.available_height() - 12.0).max(160.0);
                    egui::Frame::new()
                        .fill(pal.surface)
                        .stroke(Stroke::new(1.0, pal.border))
                        .corner_radius(CornerRadius::same(RADIUS_SM as u8))
                        .inner_margin(egui::Margin::same(4))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("editor-home-entries")
                                .max_height(list_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    if self.editor.loading_dir && self.editor.dirs.is_empty() && self.editor.files.is_empty() {
                                        let g = TextStyle::web(Family::Sans, Weight::W400, 12.0).galley(ui, "Loading…", pal.text_muted);
                                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
                                        ui.painter().galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, pal.text_muted);
                                        return;
                                    }
                                    if self.editor.dirs.is_empty() && self.editor.files.is_empty() {
                                        let g = TextStyle::web(Family::Sans, Weight::W400, 12.0).galley(ui, "Empty folder.", pal.text_muted);
                                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
                                        ui.painter().galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, pal.text_muted);
                                        return;
                                    }
                                    for d in self.editor.dirs.iter().take(120) {
                                        let resp = entry_row(ui, pal, &d.path, &d.name, Icon::Folder, pal.agent[0], None, true);
                                        if resp.clicked() {
                                            go_dir = Some(d.path.clone());
                                        }
                                    }
                                    for f in self.editor.files.iter().take(200) {
                                        let ft = detect_filetype(&f.name);
                                        let badge = (ft != "Plain text").then_some(ft);
                                        let resp = entry_row(ui, pal, &f.path, &f.name, Icon::File, pal.tone(Tone::Edit), badge.as_deref(), false);
                                        if resp.clicked() {
                                            open_file = Some(f.path.clone());
                                        }
                                    }
                                });
                        });
                });

                let rect = inner.response.rect;
                if (rect.height() - prev_h).abs() > 0.5 {
                    ui.ctx().data_mut(|d| d.insert_temp(h_id, rect.height()));
                    ui.ctx().request_repaint();
                }
                if prev_h <= 0.5 {
                    ui.painter().set(
                        slot,
                        Shape::Vec(vec![
                            Shape::rect_filled(rect, CornerRadius::same(14), pal.glass_strong),
                            Shape::rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0, pal.border_strong), egui::StrokeKind::Inside),
                        ]),
                    );
                }
            });

        if let Some(p) = open_file {
            self.open_editor_file(&p, EditorMode::Visual);
        } else if let Some((kind, name)) = create_req {
            let dir = if self.editor.cwd.is_empty() { self.editor.path_input.clone() } else { self.editor.cwd.clone() };
            let base = self.current_cwd();
            let k = if kind == CreateKind::File { "file" } else { "dir" };
            self.editor.create_req = self.conn.send(request::fs_create(&dir, &name, k, (!base.is_empty()).then_some(base.as_str())));
        } else if let Some(dir) = go_dir {
            self.browse_editor_dir(if dir.is_empty() { None } else { Some(dir.as_str()) });
        }
    }

    fn editor_terminal_view(&mut self, ui: &mut egui::Ui, pal: &Palette, file_path: &str, connected: bool, show_native_fields: bool) {
        let cwd = self.current_cwd();
        let target = self.settings.active().ws_target();
        let editor = (self.settings.editor_pref != "auto").then(|| self.settings.editor_pref.clone());
        let kind = PtyKind::Editor { file: file_path.to_owned(), editor };
        self.editor.term.editor_pref.clone_from(&self.settings.editor_pref);
        self.editor.term.set_env(self.backdrop.frost(), self.chat.is_streaming());
        if connected {
            self.editor.term.ensure(self.conn.origin, &target, kind.clone(), self.settings.agent, &cwd, ui.ctx());
        }
        let (act, restart) = self.editor.term.show(
            ui,
            pal,
            &kind,
            self.settings.agent,
            connected,
            show_native_fields,
            "editor-term",
        );
        if restart && connected {
            self.editor.term.restart(self.conn.origin, &target, kind, self.settings.agent, &cwd, ui.ctx());
        }
        match act {
            Some(TerminalAction::CloseEditor) => self.editor.close_file(),
            Some(TerminalAction::SwitchToVisual) => {
                self.editor.mode = EditorMode::Visual;
                self.reload_editor_file();
            }
            Some(TerminalAction::OpenEditorSettings) => self.open_settings(SettingsTab::Editor),
            _ => {}
        }
    }

    fn editor_visual_view(&mut self, ui: &mut egui::Ui, pal: &Palette, file_path: &str, connected: bool, show_native_fields: bool) {
        let file_name = leaf_name(file_path).to_owned();
        let dirty = self.editor.is_dirty();
        let loading = self.editor.loading_file;
        let saving = self.editor.saving;

        let mut want_close = false;
        let mut want_terminal = false;
        let mut want_reload = false;
        let mut want_save = false;

        // Desktop shortcuts (Ctrl+S, Ctrl+Z, Ctrl+Y, Ctrl+F, Ctrl+D duplicate line)
        let total_lines = self.editor.draft.split('\n').count().max(1);
        if self.editor.active_line == 0 || self.editor.active_line > total_lines {
            self.editor.active_line = 1;
        }
        if !self.editor.loading_file {
            ui.input(|i| {
                if i.modifiers.command {
                    if i.key_pressed(egui::Key::S) {
                        want_save = true;
                    } else if i.key_pressed(egui::Key::F) {
                        self.editor.find_open = !self.editor.find_open;
                    } else if i.key_pressed(egui::Key::D) {
                        self.editor.duplicate_line(self.editor.active_line);
                    } else if i.key_pressed(egui::Key::Z) && !i.modifiers.shift {
                        self.editor.undo();
                    } else if i.key_pressed(egui::Key::Y) || (i.key_pressed(egui::Key::Z) && i.modifiers.shift) {
                        self.editor.redo();
                    }
                }
            });
        }

        // `.tui-toolbar` in VisualEditorView.tsx shares the terminal controls.
        let save_label = if saving { "Saving…" } else if dirty { "Save" } else { "Saved" };
        let save = TuiKey::new(save_label, KeyLook::Agent).enabled(connected && !loading && !saving && dirty);
        let save_width = save.width(ui);
        want_save |= terminal::toolbar(
            ui, "visual-editor", terminal::SEG_H, save_width,
            |ui| {
                if TuiKey::new("Close", KeyLook::Agent).icon(Icon::Close, 13.0).show(ui, pal).clicked() {
                    want_close = true;
                }
                if terminal::segmented(ui, pal, &["Visual", "Terminal"], 0) == Some(1) {
                    want_terminal = true;
                }
                let badge = if dirty { format!("{file_name} ●") } else { file_name.clone() };
                TuiKey::new(&badge, KeyLook::Tone(Tone::Edit)).static_label().max_width(190.0).show(ui, pal).on_hover_text(file_path);
                let toggle = |active| if active { KeyLook::Agent } else { KeyLook::Tone(Tone::Read) };
                if TuiKey::new("Find", toggle(self.editor.find_open)).show(ui, pal).clicked() {
                    self.editor.find_open = !self.editor.find_open;
                }
                if TuiKey::new("Undo", KeyLook::Tone(Tone::Web)).enabled(!loading && self.editor.can_undo()).show(ui, pal).clicked() {
                    self.editor.undo();
                }
                if TuiKey::new("Redo", KeyLook::Tone(Tone::Web)).enabled(!loading && self.editor.can_redo()).show(ui, pal).clicked() {
                    self.editor.redo();
                }
                if TuiKey::new("Indent", KeyLook::Tone(Tone::Other)).enabled(!loading).show(ui, pal).on_hover_text("Indent active line (2 spaces)").clicked() {
                    self.editor.indent_line(self.editor.active_line, false);
                }
                if TuiKey::new("Dedent", KeyLook::Tone(Tone::Other)).enabled(!loading).show(ui, pal).on_hover_text("Dedent active line").clicked() {
                    self.editor.indent_line(self.editor.active_line, true);
                }
                if TuiKey::new("Dup", KeyLook::Tone(Tone::Other)).enabled(!loading).show(ui, pal).on_hover_text("Duplicate active line (Ctrl+D)").clicked() {
                    self.editor.duplicate_line(self.editor.active_line);
                }
                if TuiKey::new("Wrap", toggle(self.editor.wrap)).show(ui, pal).clicked() {
                    self.editor.wrap = !self.editor.wrap;
                }
                if TuiKey::new(if self.editor.preview_highlight { "Edit" } else { "Highlight" }, toggle(self.editor.preview_highlight)).show(ui, pal)
                    .on_hover_text("Toggle syntax-highlighted code preview / native editor")
                    .clicked()
                {
                    self.editor.preview_highlight = !self.editor.preview_highlight;
                }
                if TuiKey::new("Reload", KeyLook::Tone(Tone::Edit)).enabled(!loading && connected).show(ui, pal).clicked() {
                    want_reload = true;
                }
            },
            |ui| save.show(ui, pal).clicked(),
        );

        // 2. Find & Go-to-line bar (.ve-findbar)
        let goto_line = if self.editor.find_open {
            parse_goto_line(&self.editor.find_query, total_lines)
        } else {
            None
        };
        let matches = if self.editor.find_open && goto_line.is_none() && !self.editor.find_query.trim().is_empty() {
            find_matches(&self.editor.draft, &self.editor.find_query)
        } else {
            Vec::new()
        };
        if !matches.is_empty() && self.editor.match_idx >= matches.len() {
            self.editor.match_idx = 0;
        }
        if let Some(ln) = goto_line {
            self.editor.active_line = ln;
        } else if let Some(&(ln, _, _)) = matches.get(self.editor.match_idx) {
            self.editor.active_line = ln;
        }
        if self.editor.find_open {
            egui::Frame::new()
                .fill(pal.glass_strong)
                .stroke(Stroke::new(1.0, pal.border_strong))
                .corner_radius(CornerRadius::same(RADIUS_SM as u8))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (sr, _) = ui.allocate_exact_size(vec2(16.0, 24.0), Sense::hover());
                        style::paint_icon(ui.painter(), Icon::Search, sr.center(), 13.0, pal.text_muted);
                        let avail = (ui.available_width() - 160.0).max(80.0);
                        if show_native_fields {
                            let opts = TextFieldOptions {
                                hint: "Find or :line",
                                kind: FieldKind::Url,
                                accent: pal.agent[1],
                                font_size: 13.0,
                                ..Default::default()
                            };
                            let out = ui
                                .allocate_ui_with_layout(vec2(avail, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    field_box(ui, false, pal, |ui| text_field(ui, "editor-find", &mut self.editor.find_query, &opts))
                                })
                                .inner;
                            if out.submitted && !matches.is_empty() {
                                self.editor.match_idx = (self.editor.match_idx + 1) % matches.len();
                            }
                        } else {
                            let _ = ui.allocate_exact_size(vec2(avail, 30.0), Sense::hover());
                        }
                        let count = if let Some(ln) = goto_line {
                            format!("Ln {ln}")
                        } else if self.editor.find_query.trim().is_empty() {
                            String::new()
                        } else if matches.is_empty() {
                            "0/0".into()
                        } else {
                            format!("{}/{}", self.editor.match_idx + 1, matches.len())
                        };
                        ui.label(RichText::new(count).size(11.0).monospace().color(pal.text_secondary));
                        if ui.add_enabled(!matches.is_empty(), egui::Button::new("↑").small()).clicked() {
                            self.editor.match_idx = if self.editor.match_idx == 0 { matches.len() - 1 } else { self.editor.match_idx - 1 };
                        }
                        if ui.add_enabled(!matches.is_empty(), egui::Button::new("↓").small()).clicked() {
                            self.editor.match_idx = (self.editor.match_idx + 1) % matches.len();
                        }
                        if ui.small_button("✕").clicked() {
                            self.editor.find_open = false;
                        }
                    });
                    if let Some((ln, col, snippet)) = matches.get(self.editor.match_idx) {
                        ui.label(RichText::new(format!("Ln {ln}, Col {col}: {snippet}")).size(11.0).monospace().color(pal.ink));
                    }
                });
        }

        // 3. Error banner
        if let Some(err) = self.editor.file_error.clone() {
            card(ui, pal, Some(pal.danger), |ui| {
                ui.label(RichText::new("Could not load/save file").size(13.0).strong().color(pal.danger));
                ui.label(RichText::new(err).size(12.0).color(pal.text_secondary));
                ui.horizontal(|ui| {
                    if button(ui, ButtonKind::Secondary, None, "Retry", pal, connected).clicked() {
                        want_reload = true;
                    }
                    if button(ui, ButtonKind::Ghost, None, "Open in terminal editor", pal, connected).clicked() {
                        want_terminal = true;
                    }
                });
            });
        }

        // 4. Main editor surface (.visual-editor-surface with 44px .ve-gutter line numbers)
        let footer_h = 28.0;
        let surface_h = (ui.available_height() - footer_h - 8.0).max(140.0);
        let is_light = pal.light;
        let surface_bg = pal.code_bg;
        let gutter_bg = pal.surface;
        let text_col = pal.text;
        let active_line = self.editor.active_line;

        egui::Frame::new()
            .fill(surface_bg)
            .stroke(Stroke::new(1.0, pal.line()))
            .corner_radius(10)
            .inner_margin(egui::Margin::same(1))
            .show(ui, |ui| {
                let inner_h = (surface_h - 4.0).max(100.0);
                if loading {
                    egui::Frame::new().inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                        ui.allocate_ui(vec2(ui.available_width(), inner_h - 20.0), |ui| {
                            ui.label(RichText::new(format!("Loading {file_name}…")).size(13.0).color(pal.text_muted));
                        });
                    });
                } else if self.editor.preview_highlight {
                    let query = if self.editor.find_open && goto_line.is_none() { self.editor.find_query.as_str() } else { "" };
                    let job = build_highlighted_code(file_path, &self.editor.draft, is_light, query);
                    let mut scroll = egui::ScrollArea::both().id_salt("editor-highlight-scroll").max_height(inner_h).auto_shrink([false, false]);
                    if self.editor.wrap {
                        scroll = egui::ScrollArea::vertical().id_salt("editor-highlight-scroll").max_height(inner_h).auto_shrink([false, false]);
                    }
                    scroll.show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            if let Some(ln) = paint_gutter(ui, pal, total_lines, active_line, 12.5, gutter_bg) {
                                self.editor.active_line = ln;
                            }
                            egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                                let mut label = egui::Label::new(job).selectable(true);
                                if !self.editor.wrap {
                                    label = label.extend();
                                }
                                ui.add(label);
                            });
                        });
                    });
                } else if show_native_fields {
                    let opts = TextFieldOptions {
                        hint: "Empty file",
                        kind: FieldKind::Code,
                        multiline: true,
                        min_rows: 8,
                        max_rows: 200,
                        fixed_height: Some((inner_h - 16.0).max(80.0)),
                        font_size: 13.0,
                        text_colour: text_col,
                        hint_colour: pal.text_muted,
                        accent: pal.agent[1],
                        ..Default::default()
                    };
                    // On Android, the native EditText scrolls internally; omit the disconnected
                    // static gutter here (Highlight mode has the 1:1 synced scrollable gutter).
                    #[cfg(target_os = "android")]
                    let out = egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .show(ui, |ui| text_field(ui, "editor-code-body", &mut self.editor.draft, &opts))
                        .inner;
                    #[cfg(not(target_os = "android"))]
                    let out = egui::ScrollArea::vertical()
                        .id_salt("editor-code-scroll")
                        .max_height(inner_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                paint_gutter(ui, pal, total_lines, active_line, 13.0, gutter_bg);
                                egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
                                    text_field(ui, "editor-code-body", &mut self.editor.draft, &opts)
                                }).inner
                            }).inner
                        })
                        .inner;
                    if out.changed {
                        let snapshot = self.editor.draft.clone();
                        self.editor.record_edit(&snapshot);
                    }
                } else {
                    let _ = ui.allocate_exact_size(vec2(ui.available_width(), inner_h), Sense::hover());
                }
            });

        // 5. Status bar footer (.ve-statusbar: micro badge, filetype, Ln, bracket match, lines, Wrap, Saved/Modified, path)
        let filetype = detect_filetype(file_path);
        let bracket_info = matching_bracket_line(&self.editor.draft, self.editor.active_line);
        let bar_top = ui.cursor().top();
        ui.painter().hline(ui.available_rect_before_wrap().x_range(), bar_top, Stroke::new(1.0, pal.border));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 2.0);
            // .ve-engine-badge
            let eng = TextStyle::new(Family::Mono, Weight::W700, 10.5).galley(ui, "micro", pal.ink);
            let (er, _) = ui.allocate_exact_size(vec2(eng.size().x + 12.0, 18.0), Sense::hover());
            ui.painter().rect_filled(er, 4.0, pal.soft());
            ui.painter().galley(er.center() - eng.size() / 2.0, eng, pal.ink);

            ui.label(RichText::new(filetype).size(11.0).strong().color(pal.ink));
            ui.label(RichText::new(format!("Ln {}/{}", self.editor.active_line, total_lines)).size(11.0).monospace().color(pal.text_muted));
            if let Some((ch, match_ln)) = bracket_info {
                ui.label(RichText::new(format!("{ch}→L{match_ln}")).size(11.0).monospace().color(pal.tone(Tone::Search)));
            }
            if self.editor.wrap {
                ui.label(RichText::new("Wrap").size(11.0).monospace().color(pal.tone(Tone::Read)));
            }
            ui.label(RichText::new(if dirty { "Modified" } else { "Saved" }).size(11.0).color(if dirty { pal.agent[0] } else { pal.text_muted }));
            ui.add(egui::Label::new(RichText::new(file_path).size(11.0).monospace().color(pal.text_muted)).truncate());
        });

        if want_close {
            self.editor.close_file();
        } else if want_terminal {
            self.editor.mode = EditorMode::Terminal;
        } else if want_reload {
            self.reload_editor_file();
        } else if want_save && dirty {
            self.save_editor_file();
        }
    }
}

/// `.ve-gutter`: 44px right-aligned line number column with `.is-current` bold `--agent-ink` highlight.
fn paint_gutter(ui: &mut egui::Ui, pal: &Palette, lines: usize, active_line: usize, font_size: f32, bg: Color32) -> Option<usize> {
    let shown = lines.clamp(1, MAX_HIGHLIGHT_LINES);
    let mut job = egui::text::LayoutJob::default();
    let normal = TextFormat { font_id: FontId::monospace(font_size), color: pal.text_muted, ..Default::default() };
    let current = TextFormat { font_id: crate::fonts::mono(Weight::W700, font_size), color: pal.ink, ..Default::default() };
    for n in 1..=shown {
        let fmt = if n == active_line { current.clone() } else { normal.clone() };
        let s = if n < shown { format!("{n:>4}\n") } else { format!("{n:>4}") };
        job.append(&s, 0.0, fmt);
    }
    let slot = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(egui::Margin { left: 4, right: 6, top: 8, bottom: 8 }).show(ui, |ui| {
        ui.set_min_width(34.0);
        ui.add(egui::Label::new(job).selectable(false))
    });
    let rect = inner.response.rect;
    ui.painter().set(
        slot,
        Shape::Vec(vec![
            Shape::rect_filled(rect, 0.0, bg),
            Shape::line_segment([pos2(rect.right(), rect.top()), pos2(rect.right(), rect.bottom())], Stroke::new(1.0, pal.border)),
        ]),
    );
    let resp = ui.interact(rect, ui.scope_id().with("ve-gutter"), Sense::click());
    if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let content_top = rect.top() + 8.0;
        let content_h = (rect.height() - 16.0).max(1.0);
        let row_h = content_h / (shown as f32);
        let idx = ((pos.y - content_top) / row_h).floor().max(0.0) as usize;
        return Some((idx + 1).clamp(1, shown));
    }
    None
}

/// Micro-style `:42` go-to-line parser.
pub fn parse_goto_line(query: &str, max_lines: usize) -> Option<usize> {
    let n: usize = query.trim().strip_prefix(':')?.trim().parse().ok()?;
    (n >= 1).then_some(n.min(max_lines.max(1)))
}

/// Finds the matching closing/opening bracket line for the first bracket on `line_1based`.
pub fn matching_bracket_line(text: &str, line_1based: usize) -> Option<(char, usize)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let idx = line_1based.checked_sub(1)?;
    let line = *lines.get(idx)?;
    let (open, close, forward) = line.chars().rev().find_map(|c| match c {
        '{' => Some(('{', '}', true)),
        '(' => Some(('(', ')', true)),
        '[' => Some(('[', ']', true)),
        '}' => Some(('}', '{', false)),
        ')' => Some((')', '(', false)),
        ']' => Some((']', '[', false)),
        _ => None,
    })?;
    let mut depth = 0i32;
    if forward {
        for (i, l) in lines.iter().enumerate().skip(idx) {
            for c in l.chars() {
                if c == open {
                    depth += 1;
                } else if c == close {
                    depth -= 1;
                    if depth == 0 {
                        return (i != idx).then_some((close, i + 1));
                    }
                }
            }
        }
    } else {
        for i in (0..=idx).rev() {
            for c in lines[i].chars().rev() {
                if c == open {
                    depth += 1;
                } else if c == close {
                    depth -= 1;
                    if depth == 0 {
                        return (i != idx).then_some((close, i + 1));
                    }
                }
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn entry_row(
    ui: &mut egui::Ui,
    pal: &Palette,
    id: &str,
    name: &str,
    icon: Icon,
    tint: Color32,
    badge: Option<&str>,
    is_dir: bool,
) -> egui::Response {
    ui.push_id(id, |ui| {
        let w = ui.available_width().max(80.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
        if resp.hovered() || resp.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, CornerRadius::same(RADIUS_SM as u8), pal.surface_hover);
        }
        // Left icon
        let icon_c = pos2(rect.left() + 17.0, rect.center().y);
        style::paint_icon(ui.painter(), icon, icon_c, 14.0, tint);

        // Right trailing chevron (dir) or filetype badge (file)
        let mut right_edge = rect.right() - 10.0;
        if is_dir {
            style::paint_icon(ui.painter(), Icon::ChevronRight, pos2(right_edge - 6.0, rect.center().y), 12.0, pal.text_muted);
            right_edge -= 18.0;
        } else if let Some(b) = badge {
            let bg = TextStyle::web(Family::Mono, Weight::W400, 11.0).galley(ui, b, pal.text_muted);
            let bw = bg.size().x;
            ui.painter().galley(pos2(right_edge - bw, rect.center().y - bg.size().y / 2.0), bg, pal.text_muted);
            right_edge -= bw + 10.0;
        }

        // Entry name (`.dir-item` = pal.text for dirs, `.dir-item-file` = pal.text_secondary for files)
        let fg = if is_dir { pal.text } else { pal.text_secondary };
        let text_left = rect.left() + 32.0;
        let text_max = (right_edge - text_left).max(24.0);
        let st = TextStyle::web(Family::Mono, Weight::W400, 13.0);
        let mut job = st.job(name, fg, text_max);
        job.wrap = egui::text::TextWrapping::truncate_at_width(text_max);
        let ng = ui.fonts_mut(|f| f.layout_job(job));
        ui.painter().galley(pos2(text_left, rect.center().y - ng.size().y / 2.0), ng, fg);
        resp
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_tracks_edits_cleanly() {
        let mut ed = EditorState {
            open_path: Some("a.rs".into()),
            saved_content: "v0".into(),
            draft: "v0".into(),
            ..Default::default()
        };
        ed.reset_history("v0");
        ed.draft = "v1".into();
        ed.record_edit("v1");
        ed.draft = "v2".into();
        ed.record_edit("v2");
        assert!(ed.is_dirty());
        ed.undo();
        assert_eq!(ed.draft, "v1");
        ed.undo();
        assert_eq!(ed.draft, "v0");
        assert!(!ed.is_dirty());
        ed.redo();
        assert_eq!(ed.draft, "v1");
    }

    #[test]
    fn find_matches_returns_line_and_col() {
        let hits = find_matches("alpha beta\ngamma BETA\n", "beta");
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[0].0, hits[0].1), (1, 7));
        assert_eq!((hits[1].0, hits[1].1), (2, 7));
        assert_eq!(detect_filetype("/tmp/main.rs"), "Rust");
    }

    #[test]
    fn micro_features_goto_indent_duplicate_and_brackets() {
        assert_eq!(parse_goto_line(":12", 50), Some(12));
        assert_eq!(parse_goto_line(":999", 50), Some(50));
        assert_eq!(parse_goto_line("foo", 50), None);

        let src = "fn main() {\n    let x = 1;\n}";
        assert_eq!(matching_bracket_line(src, 1), Some(('}', 3)));
        assert_eq!(matching_bracket_line(src, 3), Some(('{', 1)));

        let mut ed = EditorState { draft: "a\nb".into(), saved_content: "a\nb".into(), open_path: Some("x.rs".into()), ..Default::default() };
        ed.reset_history("a\nb");
        ed.indent_line(2, false);
        assert_eq!(ed.draft, "a\n  b");
        ed.indent_line(2, true);
        assert_eq!(ed.draft, "a\nb");
        ed.duplicate_line(1);
        assert_eq!(ed.draft, "a\na\nb");
        assert_eq!(ed.active_line, 2);
    }
}
