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
    fn set(&self, state: ImeState);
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
        if *text != self.last_text || (cursor.is_some() && cursor != self.last_cursor) {
            // egui or the app changed the text (hardware key, send clears it) or the user moved
            // the cursor with a tap: tell the IME (this ends any composition).
            self.push(host, text, cursor.unwrap_or((char_len(text), char_len(text))));
        }
        false
    }

    fn push(&mut self, host: &dyn ImeHost, text: &str, sel: (usize, usize)) {
        host.set(ImeState { text: text.to_owned(), selection: (char_to_utf16(text, sel.0), char_to_utf16(text, sel.1)), compose: None });
        self.last_text = text.to_owned();
        self.last_cursor = Some(sel);
    }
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
    fn unfocused_field_is_left_alone() {
        let ctx = egui::Context::default();
        let ime = FakeIme::default();
        let mut text = String::from("x");
        assert!(!ImeBridge::default().sync(&ctx, egui::Id::unique("f"), &mut text, &ime));
        assert_eq!(*ime.1.borrow(), 0);
    }
}
