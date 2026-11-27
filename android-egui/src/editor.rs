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
use crate::style::{self, ButtonKind, Icon, Palette, button, card, field_box, pill};
use crate::terminal::{TerminalAction, TerminalSession};
use crate::text_field::{FieldKind, TextFieldOptions, text_field};
use egui::{Color32, FontId, RichText, Stroke, TextFormat, vec2};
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

    /// demo: the Open-a-file card without listing a directory.
    pub(crate) fn initialized_browser_demo(&mut self) {
        self.initialized_browser = true;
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

        card(ui, pal, None, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(18.0, 20.0), egui::Sense::hover());
                style::paint_icon(ui.painter(), Icon::Code, r.center(), 15.0, pal.agent[0]);
                ui.label(RichText::new("Open a file").size(16.0).strong());
            });

            if !connected {
                ui.label(RichText::new("Connect to a bridge to browse its files.").size(13.0).color(style::TEXT_MUTED));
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
                    let _ = ui.allocate_exact_size(vec2(avail, 34.0), egui::Sense::hover());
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
                    ui.label(RichText::new("Recent:").size(11.5).color(style::TEXT_MUTED));
                    for p in recent.iter().take(5) {
                        if pill(ui, leaf_name(p), None, false, pal).on_hover_text(p).clicked() {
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
                        let _ = ui.allocate_exact_size(vec2(avail, 34.0), egui::Sense::hover());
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
                ui.label(RichText::new(&self.editor.dir_error).size(12.0).color(style::DANGER));
            }

            // Scrollable folders & files list
            let list_h = (ui.available_height() - 12.0).max(140.0);
            egui::ScrollArea::vertical()
                .id_salt("editor-home-entries")
                .max_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if self.editor.loading_dir && self.editor.dirs.is_empty() && self.editor.files.is_empty() {
                        ui.label(RichText::new("Loading…").size(12.5).color(style::TEXT_MUTED));
                        return;
                    }
                    if self.editor.dirs.is_empty() && self.editor.files.is_empty() {
                        ui.label(RichText::new("Empty folder.").size(12.5).color(style::TEXT_MUTED));
                        return;
                    }
                    for d in self.editor.dirs.iter().take(120) {
                        let resp = entry_row(ui, &d.path, &d.name, Icon::Folder, pal.agent[0]);
                        if resp.clicked() {
                            go_dir = Some(d.path.clone());
                        }
                    }
                    for f in self.editor.files.iter().take(200) {
                        let resp = entry_row(ui, &f.path, &f.name, Icon::Code, style::TEXT_SECONDARY);
                        if resp.clicked() {
                            open_file = Some(f.path.clone());
                        }
                    }
                });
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
        let kind = PtyKind::Editor { file: file_path.to_owned(), editor: None };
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

        // Desktop shortcuts (Ctrl+S, Ctrl+Z, Ctrl+Y, Ctrl+F)
        if !self.editor.loading_file {
            ui.input(|i| {
                if i.modifiers.command {
                    if i.key_pressed(egui::Key::S) {
                        want_save = true;
                    } else if i.key_pressed(egui::Key::F) {
                        self.editor.find_open = !self.editor.find_open;
                    } else if i.key_pressed(egui::Key::Z) && !i.modifiers.shift {
                        self.editor.undo();
                    } else if i.key_pressed(egui::Key::Y) || (i.key_pressed(egui::Key::Z) && i.modifiers.shift) {
                        self.editor.redo();
                    }
                }
            });
        }

        // 1. Editor toolbar (matches VisualEditorView.tsx)
        egui::ScrollArea::horizontal().id_salt("visual-editor-toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
                if button(ui, ButtonKind::Secondary, Some(Icon::Close), "Close", pal, true).clicked() {
                    want_close = true;
                }
                let _ = pill(ui, "Visual", None, true, pal);
                if pill(ui, "Terminal", None, false, pal)
                    .on_hover_text("Open in terminal editor (micro / $EDITOR)")
                    .clicked()
                {
                    want_terminal = true;
                }
                let badge = if dirty { format!("{file_name} ●") } else { file_name.clone() };
                ui.label(RichText::new(badge).size(12.5).monospace().strong().color(pal.ink));

                if pill(ui, "Find", None, self.editor.find_open, pal).clicked() {
                    self.editor.find_open = !self.editor.find_open;
                }
                if ui.add_enabled(!loading && self.editor.can_undo(), egui::Button::new("Undo").small()).clicked() {
                    self.editor.undo();
                }
                if ui.add_enabled(!loading && self.editor.can_redo(), egui::Button::new("Redo").small()).clicked() {
                    self.editor.redo();
                }
                if pill(ui, "Wrap", None, self.editor.wrap, pal).clicked() {
                    self.editor.wrap = !self.editor.wrap;
                }
                if pill(ui, if self.editor.preview_highlight { "Edit" } else { "Highlight" }, None, self.editor.preview_highlight, pal)
                    .on_hover_text("Toggle syntax-highlighted code preview / native editor")
                    .clicked()
                {
                    self.editor.preview_highlight = !self.editor.preview_highlight;
                }
                if ui.add_enabled(!loading && connected, egui::Button::new("Reload").small()).clicked() {
                    want_reload = true;
                }
                let save_label = if saving { "Saving…" } else if dirty { "Save" } else { "Saved" };
                if button(ui, ButtonKind::Primary, None, save_label, pal, connected && !loading && !saving && dirty).clicked() {
                    want_save = true;
                }
            });
        });

        // 2. Find bar
        let matches = if self.editor.find_open && !self.editor.find_query.trim().is_empty() {
            find_matches(&self.editor.draft, &self.editor.find_query)
        } else {
            Vec::new()
        };
        if !matches.is_empty() && self.editor.match_idx >= matches.len() {
            self.editor.match_idx = 0;
        }
        if self.editor.find_open {
            ui.horizontal(|ui| {
                let avail = (ui.available_width() - 125.0).max(80.0);
                if show_native_fields {
                    let opts = TextFieldOptions {
                        hint: "Find in file",
                        kind: FieldKind::Url,
                        accent: pal.agent[1],
                        font_size: 13.0,
                        ..Default::default()
                    };
                    let out = ui
                        .allocate_ui_with_layout(vec2(avail, 32.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            field_box(ui, false, pal, |ui| text_field(ui, "editor-find", &mut self.editor.find_query, &opts))
                        })
                        .inner;
                    if out.submitted && !matches.is_empty() {
                        self.editor.match_idx = (self.editor.match_idx + 1) % matches.len();
                    }
                } else {
                    let _ = ui.allocate_exact_size(vec2(avail, 32.0), egui::Sense::hover());
                }
                let count = if self.editor.find_query.trim().is_empty() {
                    String::new()
                } else if matches.is_empty() {
                    "none".into()
                } else {
                    format!("{}/{}", self.editor.match_idx + 1, matches.len())
                };
                ui.label(RichText::new(count).size(11.5).monospace().color(style::TEXT_SECONDARY));
                if ui.add_enabled(!matches.is_empty(), egui::Button::new("↑").small()).clicked() {
                    self.editor.match_idx = if self.editor.match_idx == 0 { matches.len() - 1 } else { self.editor.match_idx - 1 };
                }
                if ui.add_enabled(!matches.is_empty(), egui::Button::new("↓").small()).clicked() {
                    self.editor.match_idx = (self.editor.match_idx + 1) % matches.len();
                }
            });
            if let Some((ln, col, snippet)) = matches.get(self.editor.match_idx) {
                ui.label(RichText::new(format!("Ln {ln}, Col {col}: {snippet}")).size(11.5).monospace().color(pal.ink));
            }
        }

        // 3. Error banner
        if let Some(err) = self.editor.file_error.clone() {
            card(ui, pal, Some(style::DANGER), |ui| {
                ui.label(RichText::new("Could not load/save file").size(13.0).strong().color(style::DANGER));
                ui.label(RichText::new(err).size(12.0).color(style::TEXT_SECONDARY));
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

        // 4. Main editor surface
        let footer_h = 24.0;
        let surface_h = (ui.available_height() - footer_h - 8.0).max(140.0);
        let is_light = !ui.visuals().dark_mode;
        let surface_bg = if is_light {
            style::lerp(pal.bg[0], Color32::WHITE, 0.55)
        } else {
            style::lerp(pal.bg[0], Color32::from_rgb(0x08, 0x0a, 0x14), 0.55)
        };
        let text_col = if is_light { Color32::from_rgb(0x16, 0x1a, 0x33) } else { style::TEXT };

        egui::Frame::new()
            .fill(surface_bg)
            .stroke(Stroke::new(1.0, pal.line()))
            .corner_radius(10)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                let inner_h = (surface_h - 18.0).max(100.0);
                if loading {
                    ui.allocate_ui(vec2(ui.available_width(), inner_h), |ui| {
                        ui.label(RichText::new(format!("Loading {file_name}…")).size(13.0).color(style::TEXT_MUTED));
                    });
                } else if self.editor.preview_highlight {
                    let query = if self.editor.find_open { self.editor.find_query.as_str() } else { "" };
                    let job = build_highlighted_code(file_path, &self.editor.draft, is_light, query);
                    let mut scroll = egui::ScrollArea::both().id_salt("editor-highlight-scroll").max_height(inner_h).auto_shrink([false, false]);
                    if self.editor.wrap {
                        scroll = egui::ScrollArea::vertical().id_salt("editor-highlight-scroll").max_height(inner_h).auto_shrink([false, false]);
                    }
                    scroll.show(ui, |ui| {
                        let mut label = egui::Label::new(job).selectable(true);
                        if !self.editor.wrap {
                            label = label.extend();
                        }
                        ui.add(label);
                    });
                } else if show_native_fields {
                    let opts = TextFieldOptions {
                        hint: "Empty file",
                        kind: FieldKind::Code,
                        multiline: true,
                        min_rows: 8,
                        max_rows: 200,
                        fixed_height: Some(inner_h),
                        font_size: 13.0,
                        text_colour: text_col,
                        hint_colour: style::TEXT_MUTED,
                        accent: pal.agent[1],
                        ..Default::default()
                    };
                    #[cfg(target_os = "android")]
                    let out = text_field(ui, "editor-code-body", &mut self.editor.draft, &opts);
                    #[cfg(not(target_os = "android"))]
                    let out = egui::ScrollArea::vertical()
                        .id_salt("editor-code-scroll")
                        .max_height(inner_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| text_field(ui, "editor-code-body", &mut self.editor.draft, &opts))
                        .inner;
                    if out.changed {
                        let snapshot = self.editor.draft.clone();
                        self.editor.record_edit(&snapshot);
                    }
                } else {
                    let _ = ui.allocate_exact_size(vec2(ui.available_width(), inner_h), egui::Sense::hover());
                }
            });

        // 5. Status bar footer (matches VisualEditorView.tsx)
        let lines = self.editor.draft.split('\n').count();
        let filetype = detect_filetype(file_path);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(10.0, 2.0);
            ui.label(RichText::new(filetype).size(11.5).strong().color(pal.ink));
            ui.label(RichText::new(format!("{lines} lines")).size(11.5).monospace().color(style::TEXT_MUTED));
            ui.label(RichText::new(if dirty { "Modified" } else { "Saved" }).size(11.5).color(if dirty { pal.agent[0] } else { style::TEXT_MUTED }));
            ui.add(egui::Label::new(RichText::new(file_path).size(11.0).monospace().color(style::TEXT_MUTED)).truncate());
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

fn entry_row(ui: &mut egui::Ui, id: &str, name: &str, icon: Icon, tint: Color32) -> egui::Response {
    ui.push_id(id, |ui| {
        egui::Frame::new()
            .fill(style::SURFACE)
            .stroke(Stroke::new(1.0, style::BORDER))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(14.0, 16.0), egui::Sense::hover());
                    style::paint_icon(ui.painter(), icon, r.center(), 12.0, tint);
                    ui.add(egui::Label::new(RichText::new(name).size(13.0)).truncate());
                });
            })
            .response
            .interact(egui::Sense::click())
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
}
