//! Soft-keyboard (IME) text for egui `TextEdit`s on Android.
//!
//! winit 0.30 shows/hides the keyboard for egui but drops GameActivity's text-input events, so
//! typing never reaches egui. GameActivity keeps the IME's whole editing state (text, selection,
//! compose region) in GameTextInput; [`ImeBridge::sync`] mirrors the focused field into it
//! when focus arrives or the app/egui changes the text, and copies the IME's edits back into
//! the field every frame. Autocorrect, suggestions, emoji, paste, IME composition and
//! backspace therefore all work, because they are edits of that state.
//!
//! GameTextInput spans are Java (UTF-16) indices; egui cursors count chars.

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;

/// The IME's editing state. `selection`/`compose` are UTF-16 indices into `text`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImeState {
    pub text: String,
    pub selection: (usize, usize),
    pub compose: Option<(usize, usize)>,
}

/// Where the IME state lives (Android: GameTextInput via `AndroidApp`; tests: a fake).
pub trait ImeHost {
    /// Current state, or `None` when there is no IME (desktop).
    fn get(&self) -> Option<ImeState>;
    /// Replace the whole state. On Android this restarts the input connection (the keyboard
    /// drops key repeat and composition), so only for focus changes and app-side text edits.
    fn set(&self, state: ImeState);
    /// Move the IME's selection (UTF-16 indices) without restarting it: cursor moves.
    fn set_selection(&self, start: usize, end: usize);
}

/// Mirrors one focused `TextEdit` at a time into the IME.
#[derive(Default)]
pub struct ImeBridge {
    focused: Option<egui::Id>,
    /// Text both sides agreed on after the last sync.
    last_text: String,
    /// egui cursor (char indices) after the last sync, to notice taps that move it.
    last_cursor: Option<(usize, usize)>,
}

impl ImeBridge {
    /// Call right after adding the `TextEdit` with id `id` that edits `text`.
    /// Returns `true` if the IME changed `text`.
    pub fn sync(&mut self, ctx: &egui::Context, id: egui::Id, text: &mut String, host: &dyn ImeHost) -> bool {
        if !ctx.memory(|m| m.has_focus(id)) {
            if self.focused == Some(id) {
                self.focused = None;
            }
            return false;
        }
        let Some(ime) = host.get() else { return false };
        let cursor = egui_cursor(ctx, id);
        if self.focused != Some(id) {
            // Focus arrived: hand the field to the IME.
            self.focused = Some(id);
            log::info!("ime: focus, push text");
            self.push(host, text, cursor.unwrap_or((char_len(text), char_len(text))));
            return false;
        }
        if ime.text != self.last_text {
            // The IME edited: take its text and cursor.
            *text = ime.text.clone();
            let sel = (utf16_to_char(text, ime.selection.0), utf16_to_char(text, ime.selection.1));
            set_egui_cursor(ctx, id, sel);
            self.last_text = ime.text;
            self.last_cursor = Some(sel);
            ctx.request_repaint();
            return true;
        }
        if *text != self.last_text {
            // egui or the app changed the text (hardware key, send clears it): replace the
            // IME's state (this ends any composition).
            log::info!("ime: app/egui edit, push text");
            self.push(host, text, cursor.unwrap_or((char_len(text), char_len(text))));
        } else if let Some(sel) = cursor.filter(|c| Some(*c) != self.last_cursor) {
            // The user moved the cursor or selected (tap, drag, long-press): move the IME's
            // selection only, so the keyboard isn't restarted.
            log::info!("ime: cursor moved to {sel:?}");
            host.set_selection(char_to_utf16(text, sel.0), char_to_utf16(text, sel.1));
            self.last_cursor = Some(sel);
        }
        false
    }

    fn push(&mut self, host: &dyn ImeHost, text: &str, sel: (usize, usize)) {
        host.set(ImeState { text: text.to_owned(), selection: (char_to_utf16(text, sel.0), char_to_utf16(text, sel.1)), compose: None });
        self.last_text = text.to_owned();
        self.last_cursor = Some(sel);
    }
}

/// Long-press on a touch screen selects the word under the finger (the Android convention;
/// egui itself only selects a word on double-tap). Call right after adding the `TextEdit`,
/// before [`ImeBridge::sync`], which then hands the selection to the keyboard.
pub fn long_press_selects_word(response: &egui::Response, text: &str) {
    if !response.long_touched() {
        return;
    }
    // egui already put the cursor where the finger went down
    let Some((at, _)) = egui_cursor(&response.ctx, response.id) else { return };
    set_egui_cursor(&response.ctx, response.id, word_at(text, at));
}

/// The word (letters, digits, `_`) touching char index `at`, as a char range; an empty range
/// at `at` when there is none.
pub fn word_at(text: &str, at: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let at = at.min(chars.len());
    let mut start = at;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    let mut end = at;
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    (start, end)
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// UTF-16 index -> char index (clamped; an index inside a surrogate pair rounds down).
pub fn utf16_to_char(s: &str, u16_idx: usize) -> usize {
    let mut units = 0;
    for (i, c) in s.chars().enumerate() {
        if units + c.len_utf16() > u16_idx {
            return i;
        }
        units += c.len_utf16();
    }
    char_len(s)
}

/// char index -> UTF-16 index (clamped).
pub fn char_to_utf16(s: &str, char_idx: usize) -> usize {
    s.chars().take(char_idx).map(char::len_utf16).sum()
}

fn egui_cursor(ctx: &egui::Context, id: egui::Id) -> Option<(usize, usize)> {
    let r = TextEditState::load(ctx, id)?.cursor.char_range()?;
    let (a, b) = (r.secondary.index.0, r.primary.index.0);
    Some((a.min(b), a.max(b)))
}

fn set_egui_cursor(ctx: &egui::Context, id: egui::Id, (a, b): (usize, usize)) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
    state.store(ctx, id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeIme(RefCell<ImeState>, RefCell<usize>);
    impl ImeHost for FakeIme {
        fn get(&self) -> Option<ImeState> {
            Some(self.0.borrow().clone())
        }
        fn set(&self, state: ImeState) {
            *self.0.borrow_mut() = state;
            *self.1.borrow_mut() += 1;
        }
        fn set_selection(&self, start: usize, end: usize) {
            self.0.borrow_mut().selection = (start, end);
        }
    }

    #[test]
    fn utf16_conversions() {
        let s = "a😀b"; // 😀 is two UTF-16 units
        assert_eq!(char_to_utf16(s, 2), 3);
        assert_eq!(utf16_to_char(s, 3), 2);
        assert_eq!(utf16_to_char(s, 2), 1, "inside the surrogate pair rounds down");
        assert_eq!(utf16_to_char(s, 99), 3);
    }

    #[test]
    fn focus_pushes_then_ime_edits_flow_back_and_app_edits_flow_out() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("field");
        let ime = FakeIme::default();
        let mut bridge = ImeBridge::default();
        let mut text = String::from("hi");
        ctx.memory_mut(|m| m.request_focus(id));

        // focus arrives: the IME gets the field with the cursor at the end
        assert!(!bridge.sync(&ctx, id, &mut text, &ime));
        assert_eq!(ime.0.borrow().text, "hi");
        assert_eq!(ime.0.borrow().selection, (2, 2));

        // the IME types (autocorrect replaced the word, emoji appended)
        *ime.0.borrow_mut() = ImeState { text: "Hi 😀".into(), selection: (5, 5), compose: None };
        assert!(bridge.sync(&ctx, id, &mut text, &ime));
        assert_eq!(text, "Hi 😀");
        assert_eq!(egui_cursor(&ctx, id), Some((4, 4)));

        // nothing changed: no push
        let pushes = *ime.1.borrow();
        assert!(!bridge.sync(&ctx, id, &mut text, &ime));
        assert_eq!(*ime.1.borrow(), pushes);

        // the app clears the field (send): the IME is told
        text.clear();
        bridge.sync(&ctx, id, &mut text, &ime);
        assert_eq!(ime.0.borrow().text, "");
    }

    #[test]
    fn word_at_finds_the_touched_word() {
        assert_eq!(word_at("alpha beta gamma", 7), (6, 10));
        assert_eq!(word_at("alpha beta gamma", 6), (6, 10), "at the word's start");
        assert_eq!(word_at("alpha beta gamma", 10), (6, 10), "at the word's end");
        assert_eq!(word_at("zażółć gęślą", 2), (0, 6), "non-ASCII letters");
        assert_eq!(word_at("a  b", 2), (2, 2), "between spaces: nothing");
        assert_eq!(word_at("", 5), (0, 0));
    }

    #[test]
    fn cursor_moves_only_move_the_selection() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("field");
        let ime = FakeIme::default();
        let mut bridge = ImeBridge::default();
        let mut text = String::from("a😀bc");
        ctx.memory_mut(|m| m.request_focus(id));
        bridge.sync(&ctx, id, &mut text, &ime);
        let pushes = *ime.1.borrow();
        set_egui_cursor(&ctx, id, (2, 2)); // after the emoji (UTF-16 index 3)
        bridge.sync(&ctx, id, &mut text, &ime);
        assert_eq!(*ime.1.borrow(), pushes, "no full state update (no IME restart)");
        assert_eq!(ime.0.borrow().selection, (3, 3));
    }

    #[test]
    fn unfocused_field_is_left_alone() {
        let ctx = egui::Context::default();
        let ime = FakeIme::default();
        let mut text = String::from("x");
        assert!(!ImeBridge::default().sync(&ctx, egui::Id::unique("f"), &mut text, &ime));
        assert_eq!(*ime.1.borrow(), 0);
    }
}
