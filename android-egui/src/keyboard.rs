//! Hardware-keyboard modes and shortcuts, ported from Acrux (`acrux/src/ui/commands.rs`).
//! Naron has one chat, file manager, editor and terminal view, so there is no tab mode and
//! nothing cycles; there are no key guide cards either.
//!
//! This file is the pure part: modes, the shortcut table and the queue Android fills. On
//! Android only keys from a physical keyboard get here (`EguiActivity.dispatchKeyEvent`), so
//! without one nothing changes. `keyboard/actions.rs` applies them to the app.

mod actions;
mod cursor;

pub(crate) use actions::KeyState;
pub(crate) use cursor::{cursor_row, fold_request, menu_row, scroll_here, set_fold_request};

use egui::{Key, Modifiers};

/// Where the keyboard is, read from the app's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Composer,
    Conversation,
    Sidebar,
    Files,
    Editor,
    Terminal,
    Settings,
    /// A modal is open: only Esc (the app's Back handling).
    Overlay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    ComposerMode,
    ConversationMode,
    SidebarMode,
    FilesMode,
    TerminalMode,
    EditorMode,
    Settings,
    Workspace,
    Theme(i32),
    Fold,
    Zoom(i8),
    Agent(usize),
    Model,
    Mode,
    Effort,
    Commands,
    Skills,
    NewSession,
    Resume,
    CloudSave,
    CloudSync,
    Stop,
    Allow,
    Always,
    Deny,
    Thought,
    Page(i32),
    ShellOrTui,
    SettingsTab(i32),
    Save,
    Find,
    Match(i32),
    Duplicate,
    Undo,
    Redo,
    CloseFile,
}

/// The shortcut for a key chord in `mode`. Plain keys of a mode are read in `actions.rs`.
pub fn shortcut(mode: Mode, key: Key, m: Modifiers) -> Option<Cmd> {
    use Mode as In;
    let ctrl = m.ctrl || m.command;
    let (cs, c) = (ctrl && m.shift && !m.alt, ctrl && !m.shift && !m.alt);
    let (alt, als) = (m.alt && !ctrl && !m.shift, m.alt && m.shift && !ctrl);
    if mode == In::Overlay {
        return None;
    }
    // Mode switches work everywhere, a terminal included.
    let switch = match key {
        Key::Space if cs => Some(Cmd::ComposerMode),
        Key::M if cs => Some(Cmd::ConversationMode),
        Key::B if c => Some(Cmd::SidebarMode),
        Key::F if cs => Some(Cmd::FilesMode),
        Key::J if cs => Some(Cmd::TerminalMode),
        Key::E if cs => Some(Cmd::EditorMode),
        Key::Comma if c => Some(Cmd::Settings),
        Key::O if cs => Some(Cmd::Workspace),
        Key::Equals | Key::Plus if als => Some(Cmd::Zoom(1)),
        Key::Minus if als => Some(Cmd::Zoom(-1)),
        Key::Num0 if als => Some(Cmd::Zoom(0)),
        _ => None,
    };
    if switch.is_some() {
        return switch;
    }
    if mode == In::Terminal {
        return (key == Key::J && als).then_some(Cmd::ShellOrTui);
    }
    let global = match key {
        Key::T if c => Some(Cmd::Theme(1)),
        Key::T if cs => Some(Cmd::Theme(-1)),
        Key::B if cs => Some(Cmd::SidebarMode),
        Key::Period if c => Some(Cmd::Fold),
        Key::F4 => Some(Cmd::EditorMode),
        Key::F5 if !m.shift => Some(Cmd::TerminalMode),
        Key::F if alt => Some(Cmd::FilesMode),
        _ => None,
    };
    if global.is_some() {
        return global;
    }
    let chat = matches!(mode, In::Composer | In::Conversation | In::Sidebar);
    let reading = matches!(mode, In::Composer | In::Conversation);
    match mode {
        In::Editor => match key {
            Key::S if c => Some(Cmd::Save),
            Key::F if c => Some(Cmd::Find),
            Key::N if c => Some(Cmd::Match(1)),
            Key::P if c => Some(Cmd::Match(-1)),
            Key::D if c => Some(Cmd::Duplicate),
            Key::Z if c => Some(Cmd::Undo),
            Key::Y if c => Some(Cmd::Redo),
            Key::Z if cs => Some(Cmd::Redo),
            Key::Q if c => Some(Cmd::CloseFile),
            _ => None,
        },
        In::Settings => match key {
            Key::Tab if c => Some(Cmd::SettingsTab(1)),
            Key::Tab if cs => Some(Cmd::SettingsTab(-1)),
            _ => None,
        },
        _ if chat => match key {
            Key::L | Key::D if c && mode != In::Sidebar => Some(if key == Key::L { Cmd::ComposerMode } else { Cmd::Workspace }),
            Key::Num1 if alt => Some(Cmd::Agent(0)),
            Key::Num2 if alt => Some(Cmd::Agent(1)),
            Key::Num3 if alt => Some(Cmd::Agent(2)),
            Key::Num4 if alt => Some(Cmd::Agent(3)),
            Key::M if c => Some(Cmd::Model),
            Key::O if c => Some(Cmd::Mode),
            Key::E if c => Some(Cmd::Effort),
            Key::P if cs => Some(Cmd::Commands),
            Key::S if cs => Some(Cmd::Skills),
            Key::N if c => Some(Cmd::NewSession),
            Key::S if c => Some(Cmd::Resume),
            Key::S if alt => Some(Cmd::CloudSave),
            Key::G if cs => Some(Cmd::CloudSync),
            Key::X if alt => Some(Cmd::Stop),
            Key::Y if alt && reading => Some(Cmd::Allow),
            Key::A if alt && reading => Some(Cmd::Always),
            Key::N if alt && reading => Some(Cmd::Deny),
            Key::R if c && reading => Some(Cmd::Thought),
            Key::PageUp if reading && !alt => Some(Cmd::Page(-1)),
            Key::PageDown if reading && !alt => Some(Cmd::Page(1)),
            Key::PageUp if reading => Some(Cmd::Page(-1000)),
            Key::PageDown if reading => Some(Cmd::Page(1000)),
            _ => None,
        },
        _ => None,
    }
}

/// What Android needs to know to decide, on its UI thread, who gets a key that was pressed in
/// a native text field.
#[derive(Debug, Clone, Copy, Default)]
pub struct FieldContext {
    pub mode: Mode,
    pub composer_focused: bool,
    /// Up / Down walk the prompt history (the draft is empty or a recalled prompt).
    pub history: bool,
    /// A composer menu is open: it takes Up, Down and Enter.
    pub menu: bool,
}

/// Whether the app takes this key from a focused text field. Everything else stays with the
/// field, so typing and Android's own editing shortcuts are untouched.
pub fn takes_from_field(c: FieldContext, key: Key, m: Modifiers) -> bool {
    let plain = !(m.ctrl || m.alt || m.command);
    if key == Key::Escape || shortcut(c.mode, key, m).is_some() {
        return true;
    }
    plain
        && !m.shift
        && c.composer_focused
        && (key == Key::Enter
            || (c.menu && matches!(key, Key::ArrowUp | Key::ArrowDown))
            || (c.history && matches!(key, Key::ArrowUp | Key::ArrowDown)))
}

/// A hardware key Android handed over.
#[derive(Debug, Clone, PartialEq)]
pub struct HardKey {
    pub key: Option<Key>,
    pub modifiers: Modifiers,
    /// What the key types (empty for chords); the clipboard for Ctrl+Shift+V.
    pub text: String,
}

impl HardKey {
    /// The egui events this key stands for.
    pub fn events(self) -> impl Iterator<Item = egui::Event> {
        let key = self.key.map(|key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: self.modifiers,
        });
        let text = (!self.text.is_empty()).then_some(egui::Event::Text(self.text));
        key.into_iter().chain(text)
    }
}

/// `android.view.KeyEvent` codes.
pub fn android_key(code: i32) -> Option<Key> {
    const LETTERS: [Key; 26] = [
        Key::A, Key::B, Key::C, Key::D, Key::E, Key::F, Key::G, Key::H, Key::I, Key::J, Key::K, Key::L, Key::M,
        Key::N, Key::O, Key::P, Key::Q, Key::R, Key::S, Key::T, Key::U, Key::V, Key::W, Key::X, Key::Y, Key::Z,
    ];
    const DIGITS: [Key; 10] = [
        Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9,
    ];
    const FUNCTION: [Key; 12] =
        [Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12];
    Some(match code {
        7..=16 => DIGITS[(code - 7) as usize],
        29..=54 => LETTERS[(code - 29) as usize],
        131..=142 => FUNCTION[(code - 131) as usize],
        19 => Key::ArrowUp,
        20 => Key::ArrowDown,
        21 => Key::ArrowLeft,
        22 => Key::ArrowRight,
        55 => Key::Comma,
        56 => Key::Period,
        61 => Key::Tab,
        62 => Key::Space,
        66 | 160 => Key::Enter,
        67 => Key::Backspace,
        69 => Key::Minus,
        70 => Key::Equals,
        71 => Key::OpenBracket,
        72 => Key::CloseBracket,
        76 => Key::Slash,
        92 => Key::PageUp,
        93 => Key::PageDown,
        111 => Key::Escape,
        112 => Key::Delete,
        122 => Key::Home,
        123 => Key::End,
        _ => return None,
    })
}

/// `android.view.KeyEvent` meta state. Right Alt is AltGr (it types letters), not Alt.
pub fn android_modifiers(meta: i32) -> Modifiers {
    const SHIFT: i32 = 0x1;
    const ALT_LEFT: i32 = 0x10;
    const CTRL: i32 = 0x1000;
    let ctrl = meta & CTRL != 0;
    Modifiers { alt: meta & ALT_LEFT != 0, ctrl, shift: meta & SHIFT != 0, mac_cmd: false, command: ctrl }
}

static CONTEXT: std::sync::Mutex<Option<FieldContext>> = std::sync::Mutex::new(None);
static QUEUE: std::sync::Mutex<Vec<(HardKey, bool)>> = std::sync::Mutex::new(Vec::new());

fn publish(context: FieldContext) {
    if let Ok(mut c) = CONTEXT.lock() {
        *c = Some(context);
    }
}

/// Android's key press: queues it and returns true if the app takes it.
pub fn offer(code: i32, meta: i32, text: String, in_field: bool) -> bool {
    let (key, modifiers) = (android_key(code), android_modifiers(meta));
    let chord = modifiers.ctrl || modifiers.alt;
    if in_field {
        let context = CONTEXT.lock().ok().and_then(|c| *c).unwrap_or_default();
        if !key.is_some_and(|k| takes_from_field(context, k, modifiers)) {
            return false;
        }
    } else if key.is_none() && text.is_empty() {
        return false;
    }
    let paste = modifiers.ctrl && modifiers.shift && key == Some(Key::V);
    let text = if chord && !paste { String::new() } else { text.chars().filter(|c| !c.is_control() || paste).collect() };
    if let Ok(mut q) = QUEUE.lock() {
        q.push((HardKey { key, modifiers, text }, in_field));
    }
    true
}

fn take_queued() -> Vec<(HardKey, bool)> {
    QUEUE.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };

    #[test]
    fn a_terminal_only_gives_up_the_mode_switches() {
        assert_eq!(shortcut(Mode::Terminal, Key::B, CTRL), Some(Cmd::SidebarMode));
        assert_eq!(shortcut(Mode::Terminal, Key::T, CTRL), None);
        assert_eq!(shortcut(Mode::Terminal, Key::L, CTRL), None);
        assert_eq!(shortcut(Mode::Composer, Key::L, CTRL), Some(Cmd::ComposerMode));
        assert_eq!(shortcut(Mode::Editor, Key::S, CTRL), Some(Cmd::Save));
        assert_eq!(shortcut(Mode::Composer, Key::S, CTRL), Some(Cmd::Resume));
    }

    #[test]
    fn text_fields_keep_typing_and_editing_keys() {
        let c = FieldContext { composer_focused: true, ..Default::default() };
        for key in [Key::A, Key::C, Key::V, Key::X, Key::Z] {
            assert!(!takes_from_field(c, key, CTRL), "{key:?}");
        }
        assert!(takes_from_field(c, Key::Enter, Modifiers::NONE));
        assert!(!takes_from_field(c, Key::Enter, Modifiers::SHIFT));
        assert!(!takes_from_field(c, Key::ArrowUp, Modifiers::NONE));
        assert!(!takes_from_field(FieldContext::default(), Key::Enter, Modifiers::NONE));
    }

    #[test]
    fn android_codes_and_altgr() {
        assert_eq!(android_key(29), Some(Key::A));
        assert_eq!(android_key(111), Some(Key::Escape));
        assert!(!android_modifiers(0x20 | 0x02).alt);
        assert!(android_modifiers(0x10 | 0x02).alt);
    }
}
