//! State behind the editor's micro features: the host's config, the diff gutter's baseline,
//! the command (`>`) and shell (`$`) bars and their output.

use egui::Color32;
use naron_proto::{ClientEvent, ServerEvent, request};
use serde_json::Value;

use super::lines::diff_marks;
#[cfg(any(not(target_os = "android"), test))]
use super::lines::mark;
use super::micro::{self, MicroBindings, MicroSettings};
use crate::NaronApp;
use crate::style::Palette;

const MAX_BAR_HISTORY: usize = 50;
pub(super) const HELP_TITLE: &str = "Help";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarKind {
    Command,
    Shell,
}

impl BarKind {
    pub fn prompt(self) -> &'static str {
        match self {
            Self::Command => ">",
            Self::Shell => "$",
        }
    }
}

/// The open `>` or `$` input line.
#[derive(Debug, Clone)]
pub struct Bar {
    pub kind: BarKind,
    pub input: String,
    /// Take the keyboard on the next frame.
    pub focus: bool,
    pub focused: bool,
    /// Position in the history while walking it.
    recall: Option<usize>,
}

/// Text shown under the bars: a shell command's output, or the help.
#[derive(Debug, Clone)]
pub struct Panel {
    pub title: String,
    pub text: String,
}

#[derive(Default)]
pub struct Tools {
    pub settings: MicroSettings,
    config_req: Option<u64>,
    config_requested: bool,
    /// The file as git's HEAD has it; without one the gutter compares with the saved text.
    pub(super) baseline: Option<String>,
    baseline_req: Option<u64>,
    /// The texts the marks were last computed from, and the marks.
    marks: (String, String, Vec<u8>),
    pub bar: Option<Bar>,
    history: [Vec<String>; 2],
    /// Outcome of the last command.
    pub message: String,
    pub panel: Option<Panel>,
    shell_req: Option<u64>,
    /// Line and column (1-based) the text field should put the caret on.
    pub reveal: Option<(usize, usize)>,
}

impl Tools {
    pub fn open_bar(&mut self, kind: BarKind) {
        self.bar = Some(Bar { kind, input: String::new(), focus: true, focused: false, recall: None });
        self.message.clear();
    }

    /// The toolbar buttons: close the bar of this kind, or open it.
    pub fn toggle_bar(&mut self, kind: BarKind) {
        if self.bar.as_ref().is_some_and(|bar| bar.kind == kind) {
            self.bar = None;
        } else {
            self.open_bar(kind);
        }
    }

    pub fn is_open(&self, kind: BarKind) -> bool {
        self.bar.as_ref().is_some_and(|bar| bar.kind == kind)
    }

    /// Whether the panel shows the help rather than a command's output.
    pub fn help_open(&self) -> bool {
        self.panel.as_ref().is_some_and(|panel| panel.title == HELP_TITLE)
    }

    /// Closes the topmost thing Esc dismisses. False when there was none.
    pub fn dismiss(&mut self) -> bool {
        let had_message = !std::mem::take(&mut self.message).is_empty();
        self.bar.take().is_some() || self.panel.take().is_some() || had_message
    }

    /// Takes the bar's line, remembering it.
    pub fn submit(&mut self) -> Option<(BarKind, String)> {
        let bar = self.bar.as_mut()?;
        let line = bar.input.trim().to_owned();
        if line.is_empty() {
            return None;
        }
        bar.input.clear();
        bar.recall = None;
        let kind = bar.kind;
        let history = &mut self.history[kind as usize];
        history.retain(|l| *l != line);
        history.push(line.clone());
        if history.len() > MAX_BAR_HISTORY {
            history.remove(0);
        }
        Some((kind, line))
    }

    /// Up (`older`) / Down through the bar's earlier lines.
    pub fn recall(&mut self, older: bool) {
        let Some(bar) = self.bar.as_mut() else { return };
        let history = &self.history[bar.kind as usize];
        bar.recall = match (bar.recall, older) {
            _ if history.is_empty() => None,
            (None, true) => Some(history.len() - 1),
            (None, false) => return,
            (Some(at), true) => Some(at.saturating_sub(1)),
            (Some(at), false) => (at + 1 < history.len()).then_some(at + 1),
        };
        bar.input = bar.recall.map(|at| history[at].clone()).unwrap_or_default();
    }

    pub fn has_history(&self) -> bool {
        self.bar.as_ref().is_some_and(|bar| !self.history[bar.kind as usize].is_empty())
    }

    /// The gutter's marks for `current`, or none with `diffgutter` off.
    pub fn marks(&mut self, saved: &str, current: &str) -> &[u8] {
        if !self.settings.diffgutter {
            return &[];
        }
        let baseline = self.baseline.as_deref().unwrap_or(saved);
        if self.marks.0 != baseline || self.marks.1 != current || self.marks.2.is_empty() {
            self.marks = (baseline.to_owned(), current.to_owned(), diff_marks(baseline, current));
        }
        &self.marks.2
    }

    /// Forgets what belongs to the open file.
    pub fn clear_document(&mut self) {
        self.baseline = None;
        self.baseline_req = None;
        self.marks = Default::default();
        self.bar = None;
        self.message.clear();
        self.panel = None;
        self.shell_req = None;
        self.reveal = None;
    }

    /// Forgets what belongs to the host.
    pub fn reset_for_connection(&mut self) {
        self.clear_document();
        self.settings = MicroSettings::default();
        self.config_req = None;
        self.config_requested = false;
        micro::set_bindings(None);
    }

    /// Takes the replies to this module's requests. Returns the `softwrap` a config set.
    pub(super) fn ingest(&mut self, event: &ClientEvent) -> Option<bool> {
        let failed = match event {
            ClientEvent::SendFailed { req_id } => self.shell_req == Some(*req_id),
            ClientEvent::State(naron_proto::ConnState::Disconnected { .. }) => self.shell_running(),
            _ => false,
        };
        if failed {
            self.shell_req = None;
            if let Some(panel) = self.panel.as_mut() {
                panel.text = "Could not reach the bridge".into();
            }
            return None;
        }
        let ClientEvent::Event { event, req_id: Some(id) } = event else { return None };
        let value = match event {
            ServerEvent::Other { value, .. } => Some(value),
            _ => None,
        };
        let text = |key: &str| value.and_then(|v| v.get(key)).and_then(Value::as_str);
        if self.config_req == Some(*id) {
            self.config_req = None;
            // A bridge without the message leaves the defaults.
            let mut problem = None;
            self.settings = text("settings")
                .and_then(|raw| MicroSettings::parse(raw).map_err(|e| problem = Some(e)).ok())
                .unwrap_or_default();
            micro::set_bindings(text("bindings").and_then(|raw| MicroBindings::parse(raw).map_err(|e| problem = Some(e)).ok()));
            if let Some(problem) = problem {
                self.message = format!("Invalid {problem}");
            }
            return self.settings.softwrap;
        }
        if self.baseline_req == Some(*id) {
            self.baseline_req = None;
            self.baseline = text("content").map(str::to_owned);
        } else if self.shell_req == Some(*id) {
            self.shell_req = None;
            if let Some(panel) = self.panel.as_mut() {
                panel.text = match (event, value) {
                    (ServerEvent::Error { message }, _) => message.clone(),
                    (_, Some(value)) => shell_output(value.get("result").unwrap_or(value)),
                    _ => "Command failed".into(),
                };
            }
        }
        None
    }

    pub(super) fn shell_running(&self) -> bool {
        self.shell_req.is_some()
    }
}

/// `cmd:result` as the panel shows it.
fn shell_output(result: &Value) -> String {
    let part = |key: &str| result.get(key).and_then(Value::as_str).unwrap_or("").trim_end();
    let out: Vec<&str> = [part("stdout"), part("stderr")].into_iter().filter(|s| !s.is_empty()).collect();
    let mut out = out.join("\n");
    match result.get("exitCode").and_then(Value::as_i64).unwrap_or(0) {
        0 if out.is_empty() => out.push_str("(no output)"),
        0 => {}
        code => out = format!("{out}\nExit {code}").trim_start().to_owned(),
    }
    out
}

/// Gutter colours for added, modified and deleted lines.
pub fn mark_colours(pal: &Palette) -> [Color32; 3] {
    [pal.success, pal.warning, pal.danger]
}

#[cfg(not(target_os = "android"))]
pub fn mark_colour(pal: &Palette, kind: u8) -> Option<Color32> {
    (kind != mark::NONE).then(|| mark_colours(pal)[usize::from(kind.min(mark::DELETED_BELOW)) - 1])
}

impl super::EditorState {
    /// demo: a diff gutter against a slightly older text, and one of the bars.
    pub(crate) fn demo_tools(&mut self, bar: &str) {
        let older: Vec<&str> = self.draft.split('\n').enumerate().filter(|(i, _)| *i != 1).map(|(_, l)| l).collect();
        self.tools.baseline = Some(older.join("\n").replacen("fn ", "pub fn ", 1));
        match bar {
            "cmd" => self.tools.open_bar(BarKind::Command),
            "shell" => {
                self.tools.open_bar(BarKind::Shell);
                self.tools.panel = Some(Panel { title: "$ git status --short".into(), text: " M src/db/writer.rs\n?? notes.md".into() });
                self.tools.message = "Unknown command: frobnicate".into();
            }
            _ => {}
        }
    }
}

impl NaronApp {
    /// Reads the host's micro config, once per connection.
    pub(super) fn load_micro_config(&mut self) {
        let tools = &mut self.editor.tools;
        if !tools.config_requested {
            tools.config_requested = true;
            tools.config_req = self.conn.send(request::editor_config());
        }
    }

    /// The config is read again after saving one of its files.
    pub(super) fn reload_micro_config_after(&mut self, saved: &str) {
        let mut parts = saved.rsplit(['/', '\\']);
        let file = parts.next().unwrap_or("");
        if matches!(file, "settings.json" | "bindings.json") && parts.next() == Some("micro") {
            self.editor.tools.config_requested = false;
            self.load_micro_config();
        }
    }

    /// Asks for the open file as committed, for the diff gutter.
    pub(super) fn load_baseline(&mut self) {
        let Some(path) = self.editor.open_path.clone() else { return };
        let cwd = self.current_cwd();
        self.editor.tools.baseline_req = self.conn.send(request::file_baseline(&path, (!cwd.is_empty()).then_some(cwd.as_str())));
    }

    /// Runs `command` in the open file's folder and shows what it prints.
    pub(super) fn run_in_shell(&mut self, command: &str) {
        if !self.require_editor_host() {
            return;
        }
        if self.editor.tools.shell_running() {
            self.editor.tools.message = "Only one command at a time".into();
            return;
        }
        let folder = match self.editor.open_path.as_deref().and_then(|p| p.rsplit_once(['/', '\\'])) {
            Some(("", _)) => "/".to_owned(),
            Some((folder, _)) => folder.to_owned(),
            None => self.current_cwd(),
        };
        let request = request::cmd_exec("shell", Some(command), None, (!folder.is_empty()).then_some(folder.as_str()));
        match self.conn.send(request) {
            Some(id) => {
                self.editor.tools.shell_req = Some(id);
                self.editor.tools.panel = Some(Panel { title: format!("$ {command}"), text: "Running…".into() });
            }
            None => self.editor.tools.message = "Not connected to a bridge".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn history_walks_back_and_forward() {
        let mut tools = Tools::default();
        tools.open_bar(BarKind::Command);
        for line in ["save", "goto 3", "save"] {
            tools.bar.as_mut().unwrap().input = line.into();
            tools.submit();
        }
        let input = |t: &Tools| t.bar.as_ref().unwrap().input.clone();
        tools.recall(true);
        assert_eq!(input(&tools), "save");
        tools.recall(true);
        tools.recall(true);
        assert_eq!(input(&tools), "goto 3");
        tools.recall(false);
        tools.recall(false);
        assert_eq!(input(&tools), "");
    }

    #[test]
    fn failed_shell_submission_releases_the_next_command() {
        let mut tools = Tools {
            shell_req: Some(5),
            panel: Some(Panel { title: "$ test".into(), text: "Running…".into() }),
            ..Default::default()
        };
        tools.ingest(&ClientEvent::SendFailed { req_id: 4 });
        assert!(tools.shell_running());
        tools.ingest(&ClientEvent::SendFailed { req_id: 5 });
        assert!(!tools.shell_running());
        assert_eq!(tools.panel.as_ref().unwrap().text, "Could not reach the bridge");
        tools.shell_req = Some(6);
        tools.ingest(&ClientEvent::State(naron_proto::ConnState::Disconnected { error: "lost".into() }));
        assert!(!tools.shell_running());
    }

    #[test]
    fn shell_results_read_as_a_terminal_would_show_them() {
        assert_eq!(shell_output(&json!({"stdout": "a\n", "stderr": "", "exitCode": 0})), "a");
        assert_eq!(shell_output(&json!({"stdout": "", "exitCode": 0})), "(no output)");
        assert_eq!(shell_output(&json!({"stderr": "no\n", "exitCode": 2})), "no\nExit 2");
        assert_eq!(shell_output(&json!({"exitCode": 1})), "Exit 1");
    }

    #[test]
    fn the_gutter_compares_with_head_else_the_saved_text() {
        let mut tools = Tools::default();
        assert_eq!(tools.marks("a", "b"), [mark::MODIFIED]);
        tools.baseline = Some("b".into());
        assert_eq!(tools.marks("a", "b"), [mark::NONE]);
        tools.settings.diffgutter = false;
        assert!(tools.marks("a", "b").is_empty());
    }
}
