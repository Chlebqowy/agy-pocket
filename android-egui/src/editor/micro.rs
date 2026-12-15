//! micro's `settings.json` and `bindings.json`, as the host has them in `~/.config/micro`.
//! Adapted from Acrux's `ui/editor/config.rs`, down to what Naron's editor can honour.

use std::collections::BTreeMap;
use std::sync::RwLock;

use egui::{Key, Modifiers};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct FtSettings {
    tabsize: Option<usize>,
    tabstospaces: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MicroSettings {
    pub tabsize: usize,
    pub tabstospaces: bool,
    pub autoindent: bool,
    /// `None` leaves the editor's own Wrap toggle alone.
    pub softwrap: Option<bool>,
    pub diffgutter: bool,
    ft: BTreeMap<String, FtSettings>,
}

impl Default for MicroSettings {
    fn default() -> Self {
        Self { tabsize: 4, tabstospaces: false, autoindent: true, softwrap: None, diffgutter: true, ft: BTreeMap::new() }
    }
}

fn tabsize_of(map: &Map<String, Value>) -> Option<usize> {
    map.get("tabsize").and_then(Value::as_u64).map(|n| (n as usize).clamp(1, 16))
}

fn bool_of(map: &Map<String, Value>, key: &str) -> Option<bool> {
    map.get(key).and_then(Value::as_bool)
}

fn object(name: &str, raw: &str) -> Result<Map<String, Value>, String> {
    match serde_json::from_str(&strip_jsonc(raw)) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(format!("{name}: the top level must be an object")),
        Err(error) => Err(format!("{name}: {error}")),
    }
}

impl MicroSettings {
    /// The defaults with a `settings.json` on top.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let map = object("settings.json", raw)?;
        let mut out = Self::default();
        out.tabsize = tabsize_of(&map).unwrap_or(out.tabsize);
        out.tabstospaces = bool_of(&map, "tabstospaces").unwrap_or(out.tabstospaces);
        out.autoindent = bool_of(&map, "autoindent").unwrap_or(out.autoindent);
        out.softwrap = bool_of(&map, "softwrap");
        out.diffgutter = bool_of(&map, "diffgutter").unwrap_or(out.diffgutter);
        for (key, value) in &map {
            if let (Some(filetype), Some(ft)) = (key.strip_prefix("ft:"), value.as_object()) {
                let entry = FtSettings { tabsize: tabsize_of(ft), tabstospaces: bool_of(ft, "tabstospaces") };
                out.ft.insert(filetype.to_ascii_lowercase(), entry);
            }
        }
        Ok(out)
    }

    fn ft(&self, filetype: &str) -> Option<&FtSettings> {
        self.ft.get(&filetype.to_ascii_lowercase())
    }

    pub fn tabsize_for(&self, filetype: &str) -> usize {
        self.ft(filetype).and_then(|ft| ft.tabsize).unwrap_or(self.tabsize)
    }

    /// One indent level: a tab, or `tabsize` spaces.
    pub fn indent_unit(&self, filetype: &str) -> String {
        if self.ft(filetype).and_then(|ft| ft.tabstospaces).unwrap_or(self.tabstospaces) {
            " ".repeat(self.tabsize_for(filetype))
        } else {
            "\t".into()
        }
    }

    /// `set <option> <value>` in the command bar; lasts until the config is read again.
    pub fn set_option(&mut self, key: &str, value: &str) -> Result<String, String> {
        let flag = || match value.to_ascii_lowercase().as_str() {
            "true" | "on" | "1" => Ok(true),
            "false" | "off" | "0" => Ok(false),
            _ => Err(format!("Usage: set {key} true|false")),
        };
        match key.to_ascii_lowercase().as_str() {
            "tabsize" => {
                self.tabsize = value.parse::<usize>().map_err(|_| "Usage: set tabsize <number>".to_owned())?.clamp(1, 16);
                // The option wins over a filetype's own width.
                self.ft.values_mut().for_each(|ft| ft.tabsize = None);
            }
            "tabstospaces" => {
                self.tabstospaces = flag()?;
                self.ft.values_mut().for_each(|ft| ft.tabstospaces = None);
            }
            "autoindent" => self.autoindent = flag()?,
            "softwrap" => self.softwrap = Some(flag()?),
            "diffgutter" => self.diffgutter = flag()?,
            _ => return Err(format!("Unknown option: {key}")),
        }
        Ok(format!("{key} = {value}"))
    }
}

/// The micro actions Naron's editor carries out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MicroAction {
    Save,
    Quit,
    OpenFile,
    Reload,
    Undo,
    Redo,
    CutLine,
    DuplicateLine,
    DeleteLine,
    MoveLinesUp,
    MoveLinesDown,
    IndentLine,
    OutdentLine,
    ToggleComment,
    Find,
    FindNext,
    FindPrevious,
    JumpLine,
    JumpToMatchingBrace,
    CommandMode,
    ShellMode,
    ToggleHelp,
    LinkLines,
    ToggleSoftWrap,
    ZoomIn,
    ZoomOut,
    ResetZoom,
}

use MicroAction as A;

/// micro's name, what it does, and its aliases.
const ACTIONS: &[(MicroAction, &str, &[&str])] = &[
    (A::Save, "Save", &["save"]),
    (A::Quit, "Close file", &["quit", "quitall", "forcequit"]),
    (A::OpenFile, "Open file", &["openfile"]),
    (A::Reload, "Reload", &["reload"]),
    (A::Undo, "Undo", &["undo"]),
    (A::Redo, "Redo", &["redo"]),
    (A::CutLine, "Cut line", &["cutline"]),
    (A::DuplicateLine, "Duplicate line", &["duplicateline"]),
    (A::DeleteLine, "Delete line", &["deleteline"]),
    (A::MoveLinesUp, "Move line up", &["movelinesup"]),
    (A::MoveLinesDown, "Move line down", &["movelinesdown"]),
    (A::IndentLine, "Indent line", &["indentline", "indentselection"]),
    (A::OutdentLine, "Dedent line", &["outdentline", "outdentselection"]),
    (A::ToggleComment, "Toggle comment", &["togglecomment", "comment"]),
    (A::Find, "Find", &["find", "findliteral"]),
    (A::FindNext, "Next match", &["findnext"]),
    (A::FindPrevious, "Previous match", &["findprevious"]),
    (A::JumpLine, "Go to line", &["jumpline"]),
    (A::JumpToMatchingBrace, "Matching bracket", &["jumptomatchingbrace"]),
    (A::CommandMode, "Command bar", &["commandmode"]),
    (A::ShellMode, "Shell command", &["shellmode"]),
    (A::ToggleHelp, "Help", &["togglehelp"]),
    (A::LinkLines, "Link lines to chat", &["linklines", "link"]),
    (A::ToggleSoftWrap, "Line wrap", &["togglesoftwrap"]),
    (A::ZoomIn, "Zoom in", &["zoomin"]),
    (A::ZoomOut, "Zoom out", &["zoomout"]),
    (A::ResetZoom, "Reset zoom", &["resetzoom"]),
];

impl MicroAction {
    pub fn parse(name: &str) -> Option<Self> {
        // micro allows chains like "Save,Quit"; the first action is taken.
        let first = name.split(',').next().unwrap_or(name).to_ascii_lowercase();
        let first: String = first.chars().filter(char::is_ascii_alphanumeric).collect();
        ACTIONS.iter().find(|(_, _, names)| names.contains(&first.as_str())).map(|(action, ..)| *action)
    }

    pub fn description(self) -> &'static str {
        ACTIONS.iter().find(|(action, ..)| *action == self).map_or("", |(_, text, _)| text)
    }
}

/// micro's key spec (`Ctrl-s`, `Alt-Up`, `Ctrl--`) and what it does; `None` is a key bound to
/// something Naron lacks (splits, multiple cursors), which then stays with the text field.
#[derive(Debug, Clone)]
pub struct MicroBindings {
    entries: Vec<(Key, [bool; 3], String, Option<MicroAction>)>,
}

/// micro's defaults, then the bindings Acrux mirrors from the owner's `bindings.json`.
const DEFAULT_BINDINGS: &[(&str, &str)] = &[
    ("Ctrl-s", "Save"),
    ("Ctrl-q", "Quit"),
    ("Ctrl-o", "OpenFile"),
    ("Ctrl-r", "Reload"),
    ("Ctrl-z", "Undo"),
    ("Ctrl-y", "Redo"),
    ("Ctrl-Shift-z", "Redo"),
    ("Ctrl-k", "CutLine"),
    ("Ctrl-f", "Find"),
    ("Ctrl-n", "FindNext"),
    ("Ctrl-p", "FindPrevious"),
    ("Ctrl-l", "JumpLine"),
    ("Ctrl-e", "CommandMode"),
    ("Ctrl-g", "ToggleHelp"),
    ("Alt-Up", "MoveLinesUp"),
    ("Alt-Down", "MoveLinesDown"),
    ("Alt-/", "ToggleComment"),
    ("Ctrl-/", "ToggleComment"),
    ("Alt-}", "JumpToMatchingBrace"),
    ("Alt-z", "ToggleSoftWrap"),
    ("Alt-e", "ShellMode"),
    ("Ctrl-=", "ZoomIn"),
    ("Ctrl-+", "ZoomIn"),
    ("Ctrl--", "ZoomOut"),
    ("Ctrl-0", "ResetZoom"),
    ("Shift-Tab", "OutdentLine"),
    ("Ctrl-d", "DuplicateLine"),
];

impl Default for MicroBindings {
    fn default() -> Self {
        let mut bindings = Self { entries: Vec::new() };
        for (spec, action) in DEFAULT_BINDINGS {
            bindings.set(spec, action);
        }
        bindings
    }
}

impl MicroBindings {
    fn set(&mut self, spec: &str, action: &str) {
        let Some((key, mods)) = parse_key(spec) else { return };
        self.entries.retain(|e| (e.0, e.1) != (key, mods));
        if !action.eq_ignore_ascii_case("UnbindKey") {
            self.entries.push((key, mods, spec.to_owned(), MicroAction::parse(action)));
        }
    }

    /// The defaults with a `bindings.json` on top.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let mut bindings = Self::default();
        for (spec, action) in object("bindings.json", raw)? {
            if let Some(action) = action.as_str() {
                bindings.set(&spec, action);
            }
        }
        Ok(bindings)
    }

    pub fn lookup(&self, key: Key, m: Modifiers) -> Option<MicroAction> {
        let pressed = [m.ctrl || m.command, m.alt, m.shift];
        self.entries.iter().find(|e| e.0 == key && e.1 == pressed).and_then(|e| e.3)
    }

    /// `(key spec, description)` of every working binding, for the help panel.
    pub fn help(&self) -> impl Iterator<Item = (&str, &'static str)> {
        self.entries.iter().filter_map(|e| Some((e.2.as_str(), e.3?.description())))
    }
}

/// The table in force. Global because `keyboard::shortcut` also answers Android's UI thread.
static BINDINGS: RwLock<Option<MicroBindings>> = RwLock::new(None);

pub fn set_bindings(bindings: Option<MicroBindings>) {
    if let Ok(mut table) = BINDINGS.write() {
        *table = bindings;
    }
}

pub fn with_bindings<T>(f: impl FnOnce(&MicroBindings) -> T) -> T {
    match BINDINGS.read().ok().as_deref() {
        Some(Some(bindings)) => f(bindings),
        _ => f(&MicroBindings::default()),
    }
}

/// `"Ctrl-a"`, `"Alt-s"`, `"Ctrl-Shift-z"`, `"Alt-Up"`, `"Ctrl--"` as a key and `[ctrl, alt, shift]`.
fn parse_key(spec: &str) -> Option<(Key, [bool; 3])> {
    let spec = spec.trim();
    let (prefix, name) = match spec.strip_suffix("--") {
        Some(rest) => (rest, "-"),
        None if spec == "-" => ("", "-"),
        None => spec.rsplit_once('-').unwrap_or(("", spec)),
    };
    let mut mods = [false; 3];
    for part in prefix.split('-').filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods[0] = true,
            "alt" | "meta" => mods[1] = true,
            "shift" => mods[2] = true,
            _ => return None,
        }
    }
    // A capital letter alone means Shift, as in micro.
    if name.len() == 1 && name.chars().all(|c| c.is_ascii_uppercase()) {
        mods[2] = true;
    }
    let key = match name {
        "}" => {
            // Shift+] on the keyboards Android reports.
            mods[2] = true;
            Key::CloseBracket
        }
        "-" => Key::Minus,
        "=" => Key::Equals,
        "+" => Key::Plus,
        "/" => Key::Slash,
        _ => match name.to_ascii_lowercase().as_str() {
            "up" => Key::ArrowUp,
            "down" => Key::ArrowDown,
            "left" => Key::ArrowLeft,
            "right" => Key::ArrowRight,
            "esc" | "escape" => Key::Escape,
            other => Key::from_name(other)
                .or_else(|| Key::from_name(&other.to_ascii_uppercase()))
                .or_else(|| {
                    let mut chars = other.chars();
                    let capital = chars.next()?.to_ascii_uppercase();
                    Key::from_name(&format!("{capital}{}", chars.as_str()))
                })?,
        },
    };
    Some((key, mods))
}

/// JSON with `//` and `/* */` comments and trailing commas, as micro accepts it.
fn strip_jsonc(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut in_string = false;
    // Where a comma sits in `out` while only blanks and comments have followed it.
    let mut comma = None;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '/' if chars.peek() == Some(&'/') => while chars.next_if(|&c| c != '\n').is_some() {},
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            _ => {
                if matches!(c, '}' | ']')
                    && let Some(at) = comma
                {
                    out.remove(at);
                }
                if !c.is_whitespace() {
                    comma = (c == ',').then_some(out.len());
                }
                in_string = c == '"';
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Modifiers = Modifiers::CTRL;

    #[test]
    fn settings_read_jsonc_with_filetype_overrides() {
        let s = MicroSettings::parse(
            "{ // mine\n \"tabsize\": 2, \"tabstospaces\": true, /* b */ \"ft:python\": {\"tabsize\": 4,}, \"x\": \"a,}//\", }",
        )
        .unwrap();
        assert_eq!(s.indent_unit("rust"), "  ");
        assert_eq!(s.indent_unit("Python"), "    ");
        assert_eq!(s.softwrap, None);
        assert!(MicroSettings::parse("[1]").is_err());
    }

    #[test]
    fn set_overrides_every_filetype() {
        let mut s = MicroSettings::parse("{\"ft:python\": {\"tabsize\": 8}}").unwrap();
        s.set_option("tabsize", "3").unwrap();
        assert_eq!(s.tabsize_for("python"), 3);
        assert!(s.set_option("diffgutter", "maybe").is_err());
        assert!(s.set_option("nope", "1").is_err());
    }

    #[test]
    fn bindings_overlay_unbind_and_ignore_what_naron_lacks() {
        let b = MicroBindings::parse("{\"Ctrl-d\": \"NextSplit\", \"Ctrl-s\": \"UnbindKey\", \"Alt-s\": \"Save,Quit\",}").unwrap();
        assert_eq!(b.lookup(Key::D, CTRL), None);
        assert_eq!(b.lookup(Key::S, CTRL), None);
        assert_eq!(b.lookup(Key::S, Modifiers::ALT), Some(A::Save));
        assert_eq!(b.lookup(Key::Minus, CTRL), Some(A::ZoomOut));
        assert_eq!(b.lookup(Key::ArrowUp, Modifiers::ALT), Some(A::MoveLinesUp));
        assert_eq!(b.lookup(Key::Tab, Modifiers::SHIFT), Some(A::OutdentLine));
    }

    #[test]
    fn every_default_binding_parses() {
        assert_eq!(MicroBindings::default().help().count(), DEFAULT_BINDINGS.len());
    }
}
