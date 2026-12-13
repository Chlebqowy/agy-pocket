//! Native visual, preview, hex and terminal editors, with file browsing in the Files tab.
//!
//! The Files tab renders its own browser view in `file_manager.rs`.
//! - Visual mode: Close, `Vis | View | Hex | Term` toggle, dirty dot, Find bar (prev/next + match count),
//!   Undo/Redo history, Wrap, Highlight preview (via `syntect`), Reload, Save (`file:write`), status bar.
//! - Preview mode: rendered preview for supported files (currently Markdown via [`crate::markdown`]).
//! - Terminal mode: opens the same file in [`crate::terminal::TerminalSession`] (`cmd=editor`), and
//!   reloads content when switching back to Visual mode.
//! - Hex mode: the visual editor over the file's bytes written as hex text; Save parses it back.

use crate::OrbitApp;
use crate::chat_select::{ChatSelection, MessageKey};
use crate::connection::Status;
use crate::fonts::{Family, TextStyle, Weight};
use crate::fx::{self, Fx};
#[path = "file_manager.rs"]
mod file_manager;
#[path = "hex_editor.rs"]
mod hex_editor;
use crate::markdown;
use crate::settings_ui::SettingsTab;
use crate::style::{self, ButtonKind, Icon, Palette, button, field_box};
use crate::terminal::{self, KeyLook, TerminalAction, TerminalSession, TuiKey};
use crate::text_field::{FieldKind, TextFieldOptions, text_field};
use crate::theme::{self, TEXT_SM, TEXT_XS, Tone, fade};
use hex_editor::HexEditorState;
use egui::{Color32, CornerRadius, FontId, Rect, RichText, Sense, Shape, Stroke, TextFormat, pos2, vec2};
use orbit_proto::pty::{decode_base64, encode_base64};
use orbit_proto::{ClientEvent, PtyKind, ServerEvent, request};
use serde_json::Value;
use std::sync::OnceLock;
use syntect::easy::HighlightLines;
use syntect::highlighting::ThemeSet;
use syntect::parsing::SyntaxSet;

const MAX_HISTORY: usize = 100;
/// Matches the bridge's 2 MB read limit; virtualized row rendering keeps large files smooth.
const MAX_HEX_BYTES: usize = 2 * 1024 * 1024;
const MAX_HIGHLIGHT_LINES: usize = 4000;
pub const DEFAULT_FONT_SIZE: f32 = 13.0;
const MIN_FONT_SIZE: f32 = 8.0;
const MAX_FONT_SIZE: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorMode {
    #[default]
    Visual,
    Preview,
    Terminal,
    Hex,
}

/// Supported rich-preview formats (currently Markdown; extensible for `.svg`, etc.).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    Markdown,
}

/// Returns the preview kind if the editor can render a rich preview for `path`.
pub(crate) fn preview_kind(path: &str) -> Option<PreviewKind> {
    let clean = path.split('#').next().unwrap_or(path);
    let ext = clean.rsplit_once('.')?.1.to_ascii_lowercase();
    match ext.as_str() {
        "md" | "markdown" | "mdx" | "mkd" => Some(PreviewKind::Markdown),
        _ => None,
    }
}

/// Whether `path` supports the editor's Preview mode.
pub(crate) fn is_previewable(path: &str) -> bool {
    preview_kind(path).is_some()
}

/// The compact `Vis | [View |] Hex | Term` control of every editor toolbar; returns a newly picked mode.
pub(crate) fn mode_switch(ui: &mut egui::Ui, pal: &Palette, active: EditorMode, can_preview: bool) -> Option<EditorMode> {
    if can_preview {
        const MODES: [EditorMode; 4] = [EditorMode::Visual, EditorMode::Preview, EditorMode::Hex, EditorMode::Terminal];
        let index = MODES.iter().position(|m| *m == active).unwrap_or(0);
        terminal::segmented(ui, pal, &["Vis", "View", "Hex", "Term"], index).map(|i| MODES[i])
    } else {
        const MODES: [EditorMode; 3] = [EditorMode::Visual, EditorMode::Hex, EditorMode::Terminal];
        let index = MODES.iter().position(|m| *m == active).unwrap_or(0);
        terminal::segmented(ui, pal, &["Vis", "Hex", "Term"], index).map(|i| MODES[i])
    }
}

/// Hex mode's file type label: the extension as written, or "Binary" without one.
fn hex_filetype(path: &str) -> String {
    std::path::Path::new(leaf_name(path)).extension().map_or_else(|| "Binary".into(), |e| e.to_string_lossy().into_owned())
}

/// Whether a read failed because the file is not text, so hex mode can open it.
fn is_not_text_error(message: &str) -> bool {
    message.contains("UTF-8") || message.starts_with("Not a text file")
}

/// Whether a read failed because the file exceeds the editor's size limit.
fn is_too_large_error(message: &str) -> bool {
    message.to_ascii_lowercase().contains("too large")
}

/// Orbit `.banner` error/warning card matching the bridge connection-lost banner (`offline_banner`).
fn error_banner(ui: &mut egui::Ui, pal: &Palette, err: &str, connected: bool, extra: impl FnOnce(&mut egui::Ui)) -> bool {
    let mut retry = false;
    let is_notice = is_not_text_error(err) || is_too_large_error(err);
    let (accent, tint, title) = if is_notice {
        (pal.warning, pal.warning_tint, "Cannot open in this mode")
    } else {
        (pal.danger, pal.danger_tint, "Could not load/save file")
    };
    let banner_bg = theme::mix(accent, 0.14, pal.glass);
    let banner_border = theme::mix(accent, 0.40, pal.border);
    let inner_w = (ui.available_width() - 32.0).max(140.0);
    egui::Frame::new()
        .fill(banner_bg)
        .stroke(Stroke::new(1.0, banner_border))
        .corner_radius(CornerRadius::same(pal.corners.card as u8))
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let (ir, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                ui.painter().rect_filled(ir, pal.corners.control, tint);
                style::paint_icon(ui.painter(), Icon::Alert, ir.center(), 16.0, accent);

                let copy_w = (inner_w - 44.0).max(100.0);
                ui.vertical(|ui| {
                    ui.set_width(copy_w);
                    ui.set_max_width(copy_w);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(
                        TextStyle::web(Family::Display, Weight::W700, TEXT_SM)
                            .rich(title)
                            .color(pal.text),
                    );
                    ui.add(
                        egui::Label::new(
                            TextStyle::web(Family::Sans, Weight::W400, TEXT_XS)
                                .line_height(1.45)
                                .rich(err)
                                .color(pal.text_secondary),
                        )
                        .wrap(),
                    );
                });
            });
            ui.horizontal_wrapped(|ui| {
                retry = button(ui, ButtonKind::Secondary, None, "Retry", pal, connected).clicked();
                extra(ui);
            });
        });
    retry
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

pub struct EditorState {
    // File Manager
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
    pub(crate) confirm_trash: Option<String>,
    trash_req: Option<(u64, String)>,
    initialized_browser: bool,

    // Open file
    pub open_path: Option<String>,
    selected_file: Option<String>,
    pub mode: EditorMode,
    pub saved_content: String,
    pub draft: String,
    pub loading_file: bool,
    pub saving: bool,
    pub file_error: Option<String>,
    /// The last read failed: there is no text to show or edit.
    unreadable: bool,
    read_req: Option<u64>,
    write_req: Option<u64>,

    // Visual editor helpers
    history: Vec<String>,
    history_idx: usize,
    pub find_open: bool,
    /// The keyboard asks for the text, or the find field, to take the focus.
    pub(crate) focus_text: bool,
    pub(crate) focus_find: bool,
    pub find_query: String,
    pub match_idx: usize,
    pub active_line: usize,
    pub wrap: bool,
    pub preview_highlight: bool,
    /// Visual editor font size in points (default 13.0, zoomable 8.0..=24.0).
    pub font_size: f32,

    // Rich preview (Markdown, etc.)
    md_cache: Option<PreviewCache>,
    preview_selection: ChatSelection,

    // Virtualized hex + ASCII editor
    hex: HexEditorState,

    // Terminal editor PTY
    pub term: TerminalSession,
}

struct PreviewCache {
    text: String,
    theme_key: (bool, Color32, Color32, Color32),
    blocks: Vec<markdown::Block>,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            cwd: String::new(),
            path_input: String::new(),
            parent: None,
            home: None,
            dirs: Vec::new(),
            files: Vec::new(),
            loading_dir: false,
            dir_error: String::new(),
            creating: None,
            new_name: String::new(),
            browse_req: None,
            create_req: None,
            confirm_trash: None,
            trash_req: None,
            initialized_browser: false,
            open_path: None,
            selected_file: None,
            mode: EditorMode::default(),
            saved_content: String::new(),
            draft: String::new(),
            loading_file: false,
            saving: false,
            file_error: None,
            unreadable: false,
            read_req: None,
            write_req: None,
            history: Vec::new(),
            history_idx: 0,
            find_open: false,
            focus_text: false,
            focus_find: false,
            find_query: String::new(),
            match_idx: 0,
            active_line: 1,
            wrap: false,
            preview_highlight: false,
            font_size: DEFAULT_FONT_SIZE,
            md_cache: None,
            preview_selection: ChatSelection::default(),
            hex: HexEditorState::default(),
            term: TerminalSession::default(),
        }
    }
}

pub enum EditorEvent {
    CreatedFile(String),
    CreatedDir(String),
    Trashed(String),
    Saved(String),
}

impl EditorState {
    /// Adjust visual editor font size by `delta` points, clamped to `8.0..=24.0`.
    pub fn zoom_by(&mut self, delta: f32) {
        self.font_size = (self.font_size + delta).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
    }

    /// Scale visual editor font size multiplicatively (pinch / Ctrl+scroll).
    pub fn zoom_scale(&mut self, factor: f32) {
        self.font_size = (self.font_size * factor).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
    }

    /// Reset visual editor font size to the default `13.0` pt.
    pub fn reset_zoom(&mut self) {
        self.font_size = DEFAULT_FONT_SIZE;
    }

    pub fn is_dirty(&self) -> bool {
        self.open_path.is_some()
            && if self.mode == EditorMode::Hex {
                self.hex.is_dirty()
            } else {
                self.draft != self.saved_content
            }
    }

    pub fn close_file(&mut self) {
        self.open_path = None;
        self.clear_document();
        self.term.disconnect();
    }

    /// Drop the loaded content and any request in flight, keeping the open path.
    fn clear_document(&mut self) {
        self.read_req = None;
        self.write_req = None;
        self.saved_content.clear();
        self.draft.clear();
        self.history.clear();
        self.history_idx = 0;
        self.file_error = None;
        self.unreadable = false;
        self.loading_file = false;
        self.saving = false;
        self.find_open = false;
        self.preview_highlight = false;
        self.md_cache = None;
        self.preview_selection.clear();
        self.hex.clear();
    }

    pub(crate) fn clear_preview_selection(&mut self) {
        self.preview_selection.clear();
    }

    /// demo: an open file without asking a bridge.
    pub(crate) fn demo_open(&mut self, path: &str, mode: EditorMode, content: &str) {
        self.initialized_browser = true;
        self.open_path = Some(path.to_owned());
        self.selected_file = Some(path.to_owned());
        self.mode = mode;
        self.saved_content = content.to_owned();
        self.draft = content.to_owned();
        self.hex.load(content.as_bytes().to_vec());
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

    pub(crate) fn cancel_trash_confirmation(&mut self) {
        self.confirm_trash = None;
    }

    pub fn reset_for_connection(&mut self) {
        self.initialized_browser = false;
        self.confirm_trash = None;
        self.trash_req = None;
        self.cwd.clear();
        self.path_input.clear();
        self.parent = None;
        self.home = None;
        self.dirs.clear();
        self.files.clear();
        self.loading_dir = false;
        self.dir_error.clear();
        self.creating = None;
        self.new_name.clear();
        self.browse_req = None;
        self.create_req = None;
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
        if self.mode == EditorMode::Hex { self.hex.can_undo() } else { self.history_idx > 0 }
    }

    pub fn can_redo(&self) -> bool {
        if self.mode == EditorMode::Hex { self.hex.can_redo() } else { self.history_idx + 1 < self.history.len() }
    }

    pub fn undo(&mut self) {
        if self.mode == EditorMode::Hex {
            self.hex.undo();
        } else if self.history_idx > 0 {
            self.history_idx -= 1;
            self.draft = self.history[self.history_idx].clone();
        }
    }

    pub fn redo(&mut self) {
        if self.mode == EditorMode::Hex {
            self.hex.redo();
        } else if self.history_idx + 1 < self.history.len() {
            self.history_idx += 1;
            self.draft = self.history[self.history_idx].clone();
        }
    }

    pub fn ingest(&mut self, events: &[ClientEvent]) -> Vec<EditorEvent> {
        let mut out = Vec::new();
        for ev in events {
            match ev {
                ClientEvent::Event { event, req_id } => {
                    if self.trash_req.as_ref().is_some_and(|(id, _)| Some(*id) == *req_id)
                        && let Some((_, path)) = self.trash_req.take()
                    {
                        match event {
                            ServerEvent::Other { kind, .. } if kind == "file:trashed" => out.push(EditorEvent::Trashed(path)),
                            ServerEvent::Error { message } => self.dir_error = message.clone(),
                            _ => self.dir_error = "Could not move file to Trash".into(),
                        }
                    }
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
                                    if self.files.iter().any(|file| file.path == p) {
                                        self.selected_file = Some(p.to_owned());
                                    }
                                }
                                let (content, refused) = if self.mode == EditorMode::Hex {
                                    let bytes = decode_base64(value.get("contentBase64").and_then(Value::as_str).unwrap_or(""));
                                    if bytes.len() > MAX_HEX_BYTES {
                                        self.hex.clear();
                                        (String::new(), Some(format!("Too large for hex editor (max {} MB).", MAX_HEX_BYTES / (1024 * 1024))))
                                    } else {
                                        self.hex.load(bytes);
                                        (String::new(), None)
                                    }
                                } else {
                                    let content = value.get("content").and_then(Value::as_str).unwrap_or("");
                                    // Older bridges send binary files as text; a NUL crashes the native text field.
                                    if content.contains('\0') {
                                        (String::new(), Some("Not a text file, so the editor cannot open it.".into()))
                                    } else {
                                        (content.to_owned(), None)
                                    }
                                };
                                self.saved_content = content.clone();
                                self.draft = content;
                                self.reset_history(&self.saved_content.clone());
                                self.unreadable = refused.is_some();
                                self.file_error = refused;
                            }
                            ServerEvent::Error { message } => {
                                self.unreadable = true;
                                self.file_error = Some(if message.is_empty() {
                                    "Could not read file".into()
                                } else if message.starts_with("Unknown message type") {
                                    "Update the bridge to use hex mode.".into()
                                } else {
                                    message.clone()
                                });
                            }
                            _ => {}
                        }
                    }
                    if self.write_req.is_some() && *req_id == self.write_req {
                        self.write_req = None;
                        self.saving = false;
                        match event {
                            ServerEvent::Other { value, .. } => {
                                if self.mode == EditorMode::Hex {
                                    self.hex.mark_saved();
                                } else {
                                    self.saved_content = self.draft.clone();
                                }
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
                    if self.trash_req.as_ref().is_some_and(|(id, _)| id == req_id) {
                        self.trash_req = None;
                        self.dir_error = "Could not reach the bridge".into();
                    }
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

/// Whether the editor has syntax highlighting for this file (plain text doesn't count).
pub(crate) fn has_syntax_highlighting(path: &str) -> bool {
    detect_filetype(path) != "Plain Text"
}

pub fn detect_filetype(path: &str) -> String {
    let ss = syntax_set();
    let ext = path.rsplit('.').next().unwrap_or("");
    ss.find_syntax_by_extension(ext)
        .or_else(|| ss.find_syntax_by_token(leaf_name(path)))
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "Plain Text".into())
}

fn build_highlighted_code(path: &str, text: &str, is_light: bool, query: &str, font_size: f32) -> egui::text::LayoutJob {
    let ss = syntax_set();
    let ts = theme_set();
    let theme_name = if is_light { "InspiredGitHub" } else { "base16-ocean.dark" };
    let theme = ts.themes.get(theme_name).or_else(|| ts.themes.values().next()).unwrap();
    let ext = path.rsplit('.').next().unwrap_or("");
    let syntax = ss.find_syntax_by_extension(ext).unwrap_or_else(|| ss.find_syntax_plain_text());
    let mut hl = HighlightLines::new(syntax, theme);

    let font = FontId::monospace(font_size);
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
        }
    }

    pub(crate) fn open_editor_file(&mut self, path: &str, mode: EditorMode) {
        let clean = path.trim();
        if clean.is_empty() {
            return;
        }
        if self.editor.trash_req.as_ref().is_some_and(|(_, path)| path == clean) {
            self.toast("This file is being moved to Trash");
            return;
        }
        if self.editor.open_path.as_deref() == Some(clean) && self.editor.mode == mode {
            return;
        }
        if self.editor.is_dirty() || self.editor.saving {
            self.toast("Save the current file before opening another one");
            return;
        }
        self.close_editor();
        self.editor.open_path = Some(clean.to_owned());
        self.editor.selected_file = Some(clean.to_owned());
        self.editor.mode = mode;
        self.editor.file_error = None;
        self.record_recent_file(clean);
        self.set_editor_mode(mode);
    }

    /// Switch how the open file is edited, loading it afresh. Callers check for unsaved changes.
    fn set_editor_mode(&mut self, mode: EditorMode) {
        self.editor.clear_document();
        self.editor.mode = mode;
        if mode != EditorMode::Terminal {
            // Nothing to edit (or save over the file) until the read succeeds.
            self.editor.unreadable = true;
            self.reload_editor_file();
        }
    }

    /// A pick in the mode control: switching between Visual and Preview preserves the live draft;
    /// switching to/from Hex or Terminal is refused while there are unsaved changes.
    pub(crate) fn request_editor_mode(&mut self, mode: EditorMode) {
        let live_toggle = matches!(
            (self.editor.mode, mode),
            (EditorMode::Visual, EditorMode::Preview) | (EditorMode::Preview, EditorMode::Visual)
        );
        if live_toggle && !self.editor.unreadable && !self.editor.loading_file {
            self.editor.mode = mode;
            if mode != EditorMode::Preview {
                self.editor.preview_selection.clear();
            }
            return;
        }
        if self.editor.is_dirty() || self.editor.saving {
            self.toast("Save the current file before switching editors");
        } else {
            self.set_editor_mode(mode);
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
        let cwd = (!cwd.is_empty()).then_some(cwd.as_str());
        let read = if self.editor.mode == EditorMode::Hex { request::file_read_bytes } else { request::file_read };
        self.editor.read_req = self.conn.send(read(&path, cwd));
    }

    pub(crate) fn save_editor_file(&mut self) {
        let Some(path) = self.editor.open_path.clone() else { return };
        if self.conn.status() != Status::Connected || self.editor.saving {
            return;
        }
        let cwd = self.current_cwd();
        let cwd = (!cwd.is_empty()).then_some(cwd.as_str());
        let write = if self.editor.mode == EditorMode::Hex {
            request::file_write_bytes(&path, cwd, &encode_base64(&self.editor.hex.bytes))
        } else {
            request::file_write(&path, cwd, &self.editor.draft)
        };
        self.editor.saving = true;
        self.editor.file_error = None;
        self.editor.write_req = self.conn.send(write);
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
                    let dir = self.editor.cwd.clone();
                    self.browse_editor_dir((!dir.is_empty()).then_some(dir.as_str()));
                    if self.active_tab == crate::ViewTab::Files {
                        self.open_editor_tab(&p, EditorMode::Visual);
                    }
                }
                EditorEvent::CreatedDir(p) => {
                    self.toast(format!("Created folder {}", leaf_name(&p)));
                    self.browse_editor_dir(Some(&p));
                }
                EditorEvent::Trashed(p) => {
                    if self.editor.open_path.as_deref() == Some(&p) {
                        self.close_editor();
                    }
                    self.editor.files.retain(|entry| entry.path != p);
                    if self.editor.selected_file.as_deref() == Some(&p) {
                        self.editor.selected_file = None;
                    }
                    self.settings.recent_files.retain(|path| path != &p);
                    self.mark_dirty();
                    let dir = self.editor.cwd.clone();
                    if !self.editor.loading_dir {
                        self.browse_editor_dir((!dir.is_empty()).then_some(dir.as_str()));
                    }
                    self.toast(format!("Moved {} to .orbit-trash", leaf_name(&p)));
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
                EditorMode::Visual | EditorMode::Preview | EditorMode::Hex => {
                    self.editor_visual_view(ui, pal, &open_path, connected, show_native_fields);
                }
                EditorMode::Terminal => {
                    self.editor.preview_selection.clear();
                    self.editor_terminal_view(ui, pal, &open_path, connected, show_native_fields);
                }
            }
        } else {
            ui.add_space(terminal::KEY_H + terminal::toolbar_gap(ui.ctx()));
            let area = ui.available_rect_before_wrap();
            fx::work_surface(ui.painter(), area, pal, self.backdrop.frost(), Fx::of(ui.ctx()));
            terminal::empty_hint(ui, area, "No file open");
        }
    }

    fn editor_terminal_view(&mut self, ui: &mut egui::Ui, pal: &Palette, file_path: &str, connected: bool, show_native_fields: bool) {
        let cwd = self.current_cwd();
        let target = self.settings.active().ws_target();
        let editor = (self.settings.editor_pref != "auto").then(|| self.settings.editor_pref.clone());
        let kind = PtyKind::Editor { file: file_path.to_owned(), editor };
        self.editor.term.editor_pref.clone_from(&self.settings.editor_pref);
        self.editor.term.frost = self.backdrop.frost();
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
            |_| (),
        );
        if restart && connected {
            self.editor.term.restart(
                self.conn.origin,
                &target,
                kind,
                self.settings.agent,
                &cwd,
                ui.ctx(),
            );
        }
        match act {
            Some(TerminalAction::CloseEditor) => self.close_editor(),
            Some(TerminalAction::SwitchEditor(mode)) => self.set_editor_mode(mode),
            Some(TerminalAction::OpenEditorSettings) => self.open_settings(SettingsTab::Editor),
            _ => {}
        }
    }

    fn editor_visual_view(
        &mut self,
        ui: &mut egui::Ui,
        pal: &Palette,
        file_path: &str,
        connected: bool,
        show_native_fields: bool,
    ) {
        let file_name = leaf_name(file_path).to_owned();
        let hex = self.editor.mode == EditorMode::Hex;
        let preview = self.editor.mode == EditorMode::Preview;
        let can_preview = is_previewable(file_path);
        let dirty = self.editor.is_dirty();
        let loading = self.editor.loading_file;
        // Nothing to edit, and typing then saving would overwrite the file.
        let locked = loading || self.editor.unreadable;
        let saving = self.editor.saving;

        let mut want_close = false;
        let mut want_mode = None;
        let mut want_reload = false;
        let mut want_save = false;

        // Desktop shortcuts (Ctrl+S, Ctrl+Z, Ctrl+Y, Ctrl+F, Ctrl+D duplicate line)
        let total_lines = self.editor.draft.split('\n').count().max(1);
        if self.editor.active_line == 0 || self.editor.active_line > total_lines {
            self.editor.active_line = 1;
        }
        if !locked && !preview {
            ui.input(|i| {
                let z = i.zoom_delta();
                if (z - 1.0).abs() > 0.01 {
                    self.editor.zoom_scale(z);
                }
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
                    } else if i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals) {
                        self.editor.zoom_by(1.0);
                    } else if i.key_pressed(egui::Key::Minus) {
                        self.editor.zoom_by(-1.0);
                    } else if i.key_pressed(egui::Key::Num0) {
                        self.editor.reset_zoom();
                    }
                }
            });
        }

        // `.tui-toolbar` in VisualEditorView.tsx shares the terminal controls.
        let save_label = if saving {
            "Saving…"
        } else if dirty {
            "Save"
        } else {
            "Saved"
        };
        let save = TuiKey::new(save_label, KeyLook::Agent)
            .enabled(connected && !loading && !saving && dirty);
        want_save |= terminal::toolbar(
            ui,
            "visual-editor",
            terminal::SEG_H,
            0.0,
            |ui| {
                if TuiKey::new("Close", KeyLook::Agent)
                    .icon(Icon::Close, 13.0)
                    .show(ui, pal)
                    .clicked()
                {
                    want_close = true;
                }
                want_mode = mode_switch(ui, pal, self.editor.mode, can_preview);
                let badge = if dirty {
                    format!("{file_name} ●")
                } else {
                    file_name.clone()
                };
                TuiKey::new(&badge, KeyLook::Tone(Tone::Edit))
                    .static_label()
                    .max_width(190.0)
                    .show(ui, pal)
                    .on_hover_text(file_path);
                let toggle = |active| {
                    if active {
                        KeyLook::Agent
                    } else {
                        KeyLook::Tone(Tone::Read)
                    }
                };
                if !preview {
                    if !hex
                        && TuiKey::new("Find", toggle(self.editor.find_open))
                            .show(ui, pal)
                            .clicked()
                    {
                        self.editor.find_open = !self.editor.find_open;
                    }
                    if TuiKey::new("Undo", KeyLook::Tone(Tone::Web))
                        .enabled(!locked && self.editor.can_undo())
                        .show(ui, pal)
                        .clicked()
                    {
                        self.editor.undo();
                    }
                    if TuiKey::new("Redo", KeyLook::Tone(Tone::Web))
                        .enabled(!locked && self.editor.can_redo())
                        .show(ui, pal)
                        .clicked()
                    {
                        self.editor.redo();
                    }
                    if !hex {
                        if TuiKey::new("Indent", KeyLook::Tone(Tone::Other))
                            .enabled(!locked)
                            .show(ui, pal)
                            .on_hover_text("Indent active line (2 spaces)")
                            .clicked()
                        {
                            self.editor.indent_line(self.editor.active_line, false);
                        }
                        if TuiKey::new("Dedent", KeyLook::Tone(Tone::Other))
                            .enabled(!locked)
                            .show(ui, pal)
                            .on_hover_text("Dedent active line")
                            .clicked()
                        {
                            self.editor.indent_line(self.editor.active_line, true);
                        }
                        if TuiKey::new("Dup", KeyLook::Tone(Tone::Other))
                            .enabled(!locked)
                            .show(ui, pal)
                            .on_hover_text("Duplicate active line (Ctrl+D)")
                            .clicked()
                        {
                            self.editor.duplicate_line(self.editor.active_line);
                        }
                        if TuiKey::new("Wrap", toggle(self.editor.wrap))
                            .show(ui, pal)
                            .clicked()
                        {
                            self.editor.wrap = !self.editor.wrap;
                        }
                        if TuiKey::new(
                            if self.editor.preview_highlight {
                                "Edit"
                            } else {
                                "Highlight"
                            },
                            toggle(self.editor.preview_highlight),
                        )
                        .show(ui, pal)
                            .on_hover_text("Toggle syntax-highlighted code preview / native editor")
                            .clicked()
                        {
                            self.editor.preview_highlight = !self.editor.preview_highlight;
                        }
                    }
                    // Editor font zoom controls (A− / size% / A+)
                    if TuiKey::new("A−", KeyLook::Tone(Tone::Read))
                        .show(ui, pal)
                        .on_hover_text("Zoom out editor text")
                        .clicked()
                    {
                        self.editor.zoom_by(-1.0);
                    }
                    if (self.editor.font_size - DEFAULT_FONT_SIZE).abs() > 0.25 {
                        let pct = format!(
                            "{}%",
                            ((self.editor.font_size / DEFAULT_FONT_SIZE) * 100.0).round() as i32
                        );
                        if TuiKey::new(&pct, KeyLook::Agent)
                            .show(ui, pal)
                            .on_hover_text("Reset editor zoom to 100%")
                            .clicked()
                        {
                            self.editor.reset_zoom();
                        }
                    }
                    if TuiKey::new("A+", KeyLook::Tone(Tone::Read))
                        .show(ui, pal)
                        .on_hover_text("Zoom in editor text")
                        .clicked()
                    {
                        self.editor.zoom_by(1.0);
                    }
                }
                if TuiKey::new("Reload", KeyLook::Tone(Tone::Edit))
                    .enabled(!loading && connected)
                    .show(ui, pal)
                    .clicked()
                {
                    want_reload = true;
                }
                if save.show(ui, pal).clicked() {
                    want_save = true;
                }
            },
            |_| false,
        );

        let landscape = terminal::is_landscape(ui.ctx());
        let gap = terminal::toolbar_gap(ui.ctx());
        ui.add_space(gap);

        // 2. Find & Go-to-line bar (.ve-findbar)
        let goto_line = if !preview && self.editor.find_open {
            parse_goto_line(&self.editor.find_query, total_lines)
        } else {
            None
        };
        let matches = if !preview && self.editor.find_open && goto_line.is_none() && !self.editor.find_query.trim().is_empty() {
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
        if !preview && self.editor.find_open {
            egui::Frame::new()
                .fill(pal.glass_strong)
                .stroke(Stroke::new(1.0, pal.border_strong))
                .corner_radius(CornerRadius::same(pal.corners.control as u8))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    let count = if let Some(ln) = goto_line {
                        format!("Ln {ln}")
                    } else if self.editor.find_query.trim().is_empty() {
                        String::new()
                    } else if matches.is_empty() {
                        "0/0".into()
                    } else {
                        format!("{}/{}", self.editor.match_idx + 1, matches.len())
                    };
                    let has_matches = !matches.is_empty();
                    let prev = TuiKey::new("↑", KeyLook::Tone(Tone::Read)).enabled(has_matches);
                    let next = TuiKey::new("↓", KeyLook::Tone(Tone::Read)).enabled(has_matches);
                    let close = TuiKey::new("", KeyLook::Tone(Tone::Other)).icon(Icon::Close, 13.0);
                    let count_w = if count.is_empty() { 0.0 } else { ui.fonts_mut(|f| f.layout_no_wrap(count.clone(), FontId::monospace(11.0), pal.text_secondary)).size().x + 6.0 };
                    let controls_w = prev.width(ui) + next.width(ui) + close.width(ui) + 3.0 * 6.0 + count_w;
                    ui.horizontal(|ui| {
                        let (sr, _) = ui.allocate_exact_size(vec2(16.0, 30.0), Sense::hover());
                        style::paint_icon(ui.painter(), Icon::Search, sr.center(), 13.0, pal.text_muted);
                        let avail = (ui.available_width() - controls_w - 6.0).max(80.0);
                        if show_native_fields {
                            let opts = TextFieldOptions {
                                hint: "Find or :line",
                                request_focus: std::mem::take(&mut self.editor.focus_find),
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
                        if !count.is_empty() {
                            ui.label(RichText::new(count).size(11.0).monospace().color(pal.text_secondary));
                        }
                        if prev.show(ui, pal).on_hover_text("Previous match").clicked() {
                            self.editor.match_idx = if self.editor.match_idx == 0 { matches.len() - 1 } else { self.editor.match_idx - 1 };
                        }
                        if next.show(ui, pal).on_hover_text("Next match").clicked() {
                            self.editor.match_idx = (self.editor.match_idx + 1) % matches.len();
                        }
                        if close.show(ui, pal).on_hover_text("Close find").clicked() {
                            self.editor.find_open = false;
                        }
                    });
                    if let Some((ln, col, snippet)) = matches.get(self.editor.match_idx) {
                        ui.add(egui::Label::new(RichText::new(format!("Ln {ln}, Col {col}: {snippet}")).size(11.0).monospace().color(pal.ink)).truncate());
                    }
                });
            ui.add_space(gap);
        }

        // 3. Error / warning banner (styled like the bridge connection-lost banner)
        if let Some(err) = self.editor.file_error.clone() {
            let retry = error_banner(ui, pal, &err, connected, |ui| {
                let free = connected && !dirty && !saving;
                if !hex && is_not_text_error(&err) && button(ui, ButtonKind::Primary, None, "Open in hex editor", pal, free).clicked() {
                    want_mode = Some(EditorMode::Hex);
                }
                if button(ui, ButtonKind::Ghost, None, "Open in terminal editor", pal, free).clicked() {
                    want_mode = Some(EditorMode::Terminal);
                }
            });
            want_reload |= retry;
            ui.add_space(gap);
        }

        // 4. Main editor surface (.visual-editor-surface with line numbers + focused-line orbital prompt aura)
        let footer_h = if landscape { 28.0 } else { 38.0 };
        let footer_gap = if landscape { 4.0 } else { 8.0 };
        let surface_h = (ui.available_height() - footer_h - footer_gap - 2.0).max(12.0);
        let is_light = pal.light;
        let gutter_bg = pal.surface;
        let text_col = pal.text;
        let active_line = self.editor.active_line;
        let font_size = self.editor.font_size;

        let surface = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), surface_h));
        fx::work_surface(
            ui.painter(),
            surface,
            pal,
            self.backdrop.frost(),
            Fx::of(ui.ctx()),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(surface.shrink(1.0)), |ui| {
                let inner_h = surface_h - 2.0;
            ui.set_clip_rect(surface.shrink(1.0));
                if loading {
                egui::Frame::new()
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.allocate_ui(
                            vec2(ui.available_width(), (inner_h - 20.0).max(0.0)),
                            |ui| {
                                ui.label(
                                    RichText::new(format!("Loading {file_name}…"))
                                        .size(13.0)
                                        .color(pal.text_muted),
                                );
                            },
                        );
                    });
                } else if preview && !self.editor.unreadable {
                    let theme_key = (pal.light, pal.text, pal.agent[0], pal.agent[1]);
                let stale = self
                    .editor
                    .md_cache
                    .as_ref()
                    .is_none_or(|c| c.text != self.editor.draft || c.theme_key != theme_key);
                    if stale {
                        self.editor.md_cache = Some(PreviewCache {
                            text: self.editor.draft.clone(),
                            theme_key,
                            blocks: markdown::parse(&self.editor.draft, true, pal),
                        });
                    }
                    self.editor.preview_selection.begin_frame(surface);
                    let avail_w = ui.available_width();
                    let col_w = avail_w.min(780.0);
                    let side_pad = ((avail_w - col_w) / 2.0).max(0.0);
                    egui::ScrollArea::vertical()
                        .id_salt("editor-preview-scroll")
                        .max_height(inner_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::Frame::new()
                                .inner_margin(egui::Margin {
                                    left: (side_pad + 14.0).round() as i8,
                                    right: (side_pad + 14.0).round() as i8,
                                    top: if landscape { 6 } else { 12 },
                                    bottom: if landscape { 8 } else { 16 },
                                })
                                .show(ui, |ui| {
                                    ui.set_width((col_w - 28.0).max(120.0));
                                    if let Some(cache) = &self.editor.md_cache {
                                        if cache.blocks.is_empty() {
                                            ui.label(RichText::new("Empty document").size(13.0).color(pal.text_muted));
                                        } else {
                                            markdown::show(ui, pal, &cache.blocks, MessageKey::Sent(0), &mut self.editor.preview_selection);
                                        }
                                    }
                                });
                        });
                    let sel_out = self.editor.preview_selection.finish_frame(ui.ctx(), pal, show_native_fields);
                    if sel_out.copied {
                        self.toast("Copied");
                    }
                } else if hex && !self.editor.unreadable {
                    self.editor.hex.show(ui, pal, inner_h, font_size, show_native_fields, locked);
                } else if self.editor.preview_highlight {
                    let query = if self.editor.find_open && goto_line.is_none() { self.editor.find_query.as_str() } else { "" };
                    let job = build_highlighted_code(file_path, &self.editor.draft, is_light, query, font_size);
                    let mut scroll = egui::ScrollArea::both().id_salt("editor-highlight-scroll").max_height(inner_h).auto_shrink([false, false]);
                    if self.editor.wrap {
                        scroll = egui::ScrollArea::vertical().id_salt("editor-highlight-scroll").max_height(inner_h).auto_shrink([false, false]);
                    }
                    scroll.show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            if let Some(ln) = paint_gutter(ui, pal, total_lines, active_line, font_size, gutter_bg) {
                                self.editor.active_line = ln;
                            }
                            egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
                                paint_focused_line_effect(ui, pal, active_line, font_size);
                                let mut label = egui::Label::new(job).selectable(true);
                                if !self.editor.wrap {
                                    label = label.extend();
                                }
                                ui.add(label);
                            });
                        });
                    });
                } else if show_native_fields && !self.editor.unreadable {
                    let opts = TextFieldOptions {
                        hint: "Empty file",
                        request_focus: std::mem::take(&mut self.editor.focus_text),
                        kind: FieldKind::Code,
                        multiline: true,
                        min_rows: 8,
                        max_rows: 200,
                        fixed_height: Some((inner_h - 4.0).max(1.0)),
                        font_size,
                        text_colour: text_col,
                        hint_colour: pal.text_muted,
                        accent: pal.agent[1],
                        ..Default::default()
                    };
                    // On Android, OrbitCodeEditText draws its own scroll-locked gutter & orbital focused-line effect flush on the left.
                    #[cfg(target_os = "android")]
                    let out = egui::Frame::new()
                        .inner_margin(egui::Margin { left: 0, right: 4, top: 2, bottom: 2 })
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
                                if let Some(ln) = paint_gutter(ui, pal, total_lines, active_line, font_size, gutter_bg) {
                                    self.editor.active_line = ln;
                                }
                                egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
                                    paint_focused_line_effect(ui, pal, active_line, font_size);
                                    text_field(ui, "editor-code-body", &mut self.editor.draft, &opts)
                                }).inner
                            }).inner
                        })
                        .inner;
                    if let Some(ln) = out.cursor_line {
                        self.editor.active_line = ln.clamp(1, total_lines);
                    }
                    if out.changed {
                        let snapshot = self.editor.draft.clone();
                        self.editor.record_edit(&snapshot);
                    }
                } else {
                    let _ = ui.allocate_exact_size(vec2(ui.available_width(), inner_h), Sense::hover());
                }
            });

        // 5. Floating glass status bar footer (reuses Orbit's glass + ribbons + sheen + edge_ring effect)
        ui.add_space(footer_gap);
        let filetype = if hex { hex_filetype(file_path) } else { detect_filetype(file_path) };
        let bracket_info = matching_bracket_line(&self.editor.draft, self.editor.active_line);
        let zoomed = (self.editor.font_size - DEFAULT_FONT_SIZE).abs() > 0.25;
        let zoom_pct = ((self.editor.font_size / DEFAULT_FONT_SIZE) * 100.0).round() as i32;
        let (bar_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), footer_h), Sense::hover());
        let tokens = fx::Tokens::from_palette(pal);
        let env = fx::Env {
            t: &tokens, frost: self.backdrop.frost(), busy: saving || loading,
            launching: false, fx: Fx::of(ui.ctx()),
        };
        let painter = ui.painter().with_clip_rect(ui.ctx().content_rect());
        fx::composer(&painter, bar_rect, &env, (dirty || saving).then_some(pal.agent_line));

        let inner_bar = bar_rect.shrink2(vec2(10.0, if landscape { 2.0 } else { 4.0 }));
        let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner_bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
        egui::ScrollArea::horizontal()
            .id_salt("editor-statusbar-scroll")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut bar_ui, |ui| {
                ui.set_min_height(inner_bar.height());
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);

                    // Filetype pill (agent-tinted soft badge)
                    status_pill(ui, &filetype, pal.soft(), pal.ink, Some(fade(pal.agent[1], 0.32)), false);

                    if preview {
                        let pv_col = pal.tone(Tone::Read);
                        status_pill(ui, "Preview", fade(pv_col, 0.16), pv_col, Some(fade(pv_col, 0.36)), false);
                    } else if hex {
                        let len_text = format!("{} B", self.editor.hex.bytes.len());
                        status_pill(ui, &len_text, fade(pal.surface, 0.72), pal.text_secondary, Some(pal.border), true);
                        if !self.editor.hex.bytes.is_empty() {
                            let off_text = format!("Offset 0x{:04X}", self.editor.hex.cursor);
                            status_pill(ui, &off_text, fade(pal.surface, 0.72), pal.text_secondary, Some(pal.border), true);
                        }
                        if zoomed
                            && status_pill_button(
                                ui,
                                &format!("{zoom_pct}%"),
                                pal.soft(),
                                pal.ink,
                                Some(fade(pal.agent[0], 0.42)),
                                true,
                                "Reset editor zoom to 100%",
                            )
                            .clicked()
                        {
                            self.editor.reset_zoom();
                        }
                    } else {
                        // Line counter pill
                        let ln_text = format!("Ln {}/{}", self.editor.active_line, total_lines);
                        status_pill(ui, &ln_text, fade(pal.surface, 0.72), pal.text_secondary, Some(pal.border), true);

                        // Matching bracket pill
                        if let Some((ch, match_ln)) = bracket_info {
                            let br_col = pal.tone(Tone::Search);
                            status_pill(ui, &format!("{ch}→L{match_ln}"), fade(br_col, 0.14), br_col, Some(fade(br_col, 0.34)), true);
                        }

                        // Interactive Wrap pill
                        let wrap_col = pal.tone(Tone::Read);
                        let (wrap_bg, wrap_fg, wrap_bd) = if self.editor.wrap {
                            (fade(wrap_col, 0.18), wrap_col, Some(fade(wrap_col, 0.40)))
                        } else {
                            (fade(pal.surface, 0.55), pal.text_muted, Some(pal.border))
                        };
                        if status_pill_button(ui, "Wrap", wrap_bg, wrap_fg, wrap_bd, true, "Toggle line wrap").clicked() {
                            self.editor.wrap = !self.editor.wrap;
                        }

                        // Interactive Zoom pill when zoomed (tap to reset to 100%)
                        if zoomed
                            && status_pill_button(
                                ui,
                                &format!("{zoom_pct}%"),
                                pal.soft(),
                                pal.ink,
                                Some(fade(pal.agent[0], 0.42)),
                                true,
                                "Reset editor zoom to 100%",
                            )
                            .clicked()
                        {
                            self.editor.reset_zoom();
                        }
                    }

                    // Live status dot + Saved/Modified/Saving pill
                    let (status_label, status_col, status_bg) = if saving {
                        ("Saving…", pal.agent[0], fade(pal.agent[0], 0.16))
                    } else if dirty {
                        ("● Modified", pal.agent[0], fade(pal.agent[0], 0.14))
                    } else {
                        ("Saved", pal.text_muted, fade(pal.surface, 0.55))
                    };
                    status_pill(
                        ui,
                        status_label,
                        status_bg,
                        status_col,
                        Some(if dirty || saving {
                            fade(pal.agent[0], 0.36)
                        } else {
                            pal.border
                        }),
                        false,
                    );

                    // Path label on the right
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(file_path)
                                .size(11.0)
                                .monospace()
                                .color(pal.text_muted),
                        )
                        .truncate(),
                    )
                        .on_hover_text(file_path);
                });
            });

        if want_close {
            self.close_editor();
        } else if let Some(mode) = want_mode {
            self.request_editor_mode(mode);
        } else if want_reload {
            self.reload_editor_file();
        } else if want_save && dirty {
            self.save_editor_file();
        }
    }
}

/// Paints the same orbital prompt aura used in the terminal behind the editor's focused line.
fn paint_focused_line_effect(ui: &egui::Ui, pal: &Palette, active_line: usize, font_size: f32) {
    let area = ui.available_rect_before_wrap();
    if area.width() <= 8.0 {
        return;
    }
    let font = FontId::monospace(font_size);
    let row_h = ui.fonts_mut(|f| f.row_height(&font)).max(12.0);
    let y0 = ui.cursor().top() + (active_line.saturating_sub(1) as f32) * row_h;
    let band = Rect::from_min_max(
        pos2(area.left() - 4.0, y0 - 1.5),
        pos2(area.right() + 4.0, y0 + row_h + 1.5),
    );
    let clip_rect = ui.clip_rect();
    let visible = band.intersect(clip_rect);
    if visible.height() > 2.0 && visible.width() > 4.0 {
        let fx = Fx::of(ui.ctx());
        let painter = ui.painter().with_clip_rect(clip_rect);
        fx::selected_line::paint_selected_line(&painter, band, pal, fx, None);
        fx.animate(ui.ctx());
    }
}

fn status_pill(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32, border: Option<Color32>, mono: bool) {
    let style = TextStyle::new(if mono { Family::Mono } else { Family::Sans }, Weight::W600, 11.0);
    let g = style.galley(ui, text, fg);
    let (rect, _) = ui.allocate_exact_size(vec2(g.size().x + 14.0, 22.0), Sense::hover());
    let radius = rect.height() / 2.0;
    ui.painter().rect_filled(rect, radius, bg);
    if let Some(bc) = border {
        ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, bc), egui::StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - g.size() / 2.0, g, fg);
}

fn status_pill_button(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32, border: Option<Color32>, mono: bool, tip: &str) -> egui::Response {
    let style = TextStyle::new(if mono { Family::Mono } else { Family::Sans }, Weight::W600, 11.0);
    let g = style.galley(ui, text, fg);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 14.0, 22.0), Sense::click());
    let radius = rect.height() / 2.0;
    let fill = if resp.hovered() { theme::lerp(bg, fg, 0.14) } else { bg };
    ui.painter().rect_filled(rect, radius, fill);
    if let Some(bc) = border {
        ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, bc), egui::StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - g.size() / 2.0, g, fg);
    resp.on_hover_text(tip)
}

/// `.ve-gutter`: right-aligned line number column with `.is-current` bold `--agent-ink` highlight.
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
    let min_w = (font_size * 2.65).max(34.0);
    let slot = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(egui::Margin { left: 4, right: 6, top: 8, bottom: 8 }).show(ui, |ui| {
        ui.set_min_width(min_w);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_filetype_and_error_helpers() {
        assert_eq!(hex_filetype("/a.b/photo.png"), "png");
        assert_eq!(hex_filetype("/a.b/.profile"), "Binary");
        assert!(is_too_large_error("File too large for hex editor (3000 KB, max 2 MB)"));
        assert!(is_not_text_error("Not a UTF-8 text file, so the editor cannot open it."));
    }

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
        assert!(has_syntax_highlighting("/tmp/main.rs"));
        assert!(!has_syntax_highlighting("/tmp/photo.png"));
        assert!(!has_syntax_highlighting("/tmp/notes.txt"));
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

    #[test]
    fn editor_zoom_clamps_and_resets() {
        let mut ed = EditorState::default();
        assert_eq!(ed.font_size, DEFAULT_FONT_SIZE);
        ed.zoom_by(20.0);
        assert_eq!(ed.font_size, MAX_FONT_SIZE);
        ed.zoom_by(-50.0);
        assert_eq!(ed.font_size, MIN_FONT_SIZE);
        ed.zoom_scale(1.5);
        assert!((ed.font_size - 12.0).abs() < 0.01);
        ed.reset_zoom();
        assert_eq!(ed.font_size, DEFAULT_FONT_SIZE);
    }

    #[test]
    fn markdown_files_are_previewable_and_others_are_not() {
        assert_eq!(preview_kind("README.md"), Some(PreviewKind::Markdown));
        assert_eq!(preview_kind("/tmp/docs/GUIDE.MD#section"), Some(PreviewKind::Markdown));
        assert_eq!(preview_kind("notes.markdown"), Some(PreviewKind::Markdown));
        assert!(is_previewable("PLAN.md"));
        assert!(!is_previewable("src/main.rs"));
        assert!(!is_previewable("notes.txt"));
        assert!(!is_previewable("README"));
    }
}
