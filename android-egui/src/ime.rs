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
//!
//! [`ImeBridge::show`] is the one entry point for a text field: it adds the `TextEdit`, then
//! long-press word selection, the keyboard sync and Android's floating selection toolbar
//! (Cut / Copy / Paste / Select all, drawn by the system in `EguiActivity`).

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
    /// Show (or move) the system selection toolbar above `rect_px` (physical pixels, surface
    /// coordinates). `has_selection` = offer Cut/Copy, else only Paste/Select all.
    fn show_menu(&self, _rect_px: [i32; 4], _has_selection: bool) {}
    fn hide_menu(&self) {}
    /// `true` once after the system closed the toolbar itself (an item was used, or Back).
    fn take_menu_closed(&self) -> bool {
        false
    }
}

/// Mirrors one focused `TextEdit` at a time into the IME.
#[derive(Default)]
pub struct ImeBridge {
    focused: Option<egui::Id>,
    /// Text both sides agreed on after the last sync.
    last_text: String,
    /// egui cursor (char indices) after the last sync, to notice taps that move it.
    last_cursor: Option<(usize, usize)>,
    /// Word selected by a long-press whose finger is still down: (field, char range).
    long_press: Option<(egui::Id, (usize, usize))>,
    /// IME selection (UTF-16) seen last frame, to notice the IME moving it (Select all).
    last_ime_sel: (usize, usize),
    /// A selection we sent that the IME hasn't reported back yet (it updates asynchronously),
    /// with the time it was sent; until then a different IME selection is just stale.
    pending_sel: Option<((usize, usize), f64)>,
    /// Toolbar: which field it is shown for and where (physical px).
    menu: Option<(egui::Id, [i32; 4], bool)>,
    /// Selection the user dismissed the toolbar for (don't reopen it for the same one).
    menu_dismissed: Option<(usize, usize)>,
    /// A long-press on empty space asked for the toolbar without a selection (Paste).
    paste_menu: bool,
    /// When the lone cursor handle appeared (after a tap), if shown.
    cursor_handle_since: Option<f64>,
    /// While a handle is dragged: finger position minus the grabbed line's centre.
    handle_grab: Option<egui::Vec2>,
}

/// How long an unconfirmed selection we sent may stay unreported before we trust the IME again.
const PENDING_SEL_S: f64 = 0.5;
/// Selection handle radius (points); Android's teardrop is about 22 dp across.
const HANDLE_R: f32 = 11.0;
/// Extra touch area around a handle (points).
const HANDLE_SLOP: f32 = 8.0;
/// How long the single cursor handle stays after a tap (Android: ~4 s).
const CURSOR_HANDLE_S: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handle {
    /// Selection start: the pointed corner at its top right touches the text.
    Start,
    /// Selection end: pointed corner at the top left.
    End,
    /// Lone cursor: pointed tip at the top centre.
    Cursor,
}

/// One draggable handle hanging below `anchor` (the bottom of the text line at that end).
/// Returns the pointer position while it is being dragged.
fn handle_widget(ctx: &egui::Context, id: egui::Id, anchor: egui::Pos2, kind: Handle, colour: egui::Color32) -> Option<egui::Pos2> {
    use egui::{Shape, pos2, vec2};
    let r = HANDLE_R;
    let centre = match kind {
        Handle::Start => anchor + vec2(-r, r),
        Handle::End => anchor + vec2(r, r),
        Handle::Cursor => anchor + vec2(0.0, std::f32::consts::SQRT_2 * r),
    };
    let bounds = egui::Rect::from_center_size(centre, vec2(2.0 * r, 2.0 * r)).union(egui::Rect::from_two_pos(anchor, centre)).expand(HANDLE_SLOP);
    let area = egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(bounds.min).interactable(true).constrain(false);
    let resp = area.show(ctx, |ui| {
        let (rect, resp) = ui.allocate_exact_size(bounds.size(), egui::Sense::drag());
        let shift = rect.min - bounds.min;
        let (c, tip) = (centre + shift, anchor + shift);
        let painter = ui.painter();
        painter.circle_filled(c, r, colour);
        let corner = match kind {
            Handle::Start => Shape::rect_filled(egui::Rect::from_two_pos(pos2(c.x, tip.y), pos2(tip.x, c.y)), 0.0, colour),
            Handle::End => Shape::rect_filled(egui::Rect::from_two_pos(tip, c), 0.0, colour),
            Handle::Cursor => {
                let m = tip + (c - tip) * 0.5;
                let h = std::f32::consts::FRAC_1_SQRT_2 * r;
                Shape::convex_polygon(vec![tip, m + vec2(h, 0.0), c, m - vec2(h, 0.0)], colour, egui::Stroke::NONE)
            }
        };
        painter.add(corner);
        resp
    });
    let resp = resp.inner;
    (resp.dragged() || resp.drag_started()).then(|| resp.interact_pointer_pos()).flatten()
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
        let now = ctx.input(|i| i.time);
        if self.focused != Some(id) {
            // Focus arrived: hand the field to the IME.
            self.focused = Some(id);
            log::info!("ime: focus, push text");
            self.push(host, text, cursor.unwrap_or((char_len(text), char_len(text))), now);
            return false;
        }
        if let Some((sent, at)) = self.pending_sel
            && (ime.selection == sent || now - at > PENDING_SEL_S)
        {
            self.pending_sel = None;
        }
        if ime.text != self.last_text {
            // The IME edited: take its text and cursor.
            *text = ime.text.clone();
            let sel = (utf16_to_char(text, ime.selection.0), utf16_to_char(text, ime.selection.1));
            set_egui_cursor(ctx, id, sel);
            self.last_text = ime.text;
            self.last_cursor = Some(sel);
            self.last_ime_sel = ime.selection;
            self.pending_sel = None;
            self.paste_menu = false;
            ctx.request_repaint();
            return true;
        }
        if *text != self.last_text {
            // egui or the app changed the text (hardware key, send clears it): replace the
            // IME's state (this ends any composition).
            log::info!("ime: app/egui edit, push text");
            self.push(host, text, cursor.unwrap_or((char_len(text), char_len(text))), now);
        } else if let Some(sel) = cursor.filter(|c| Some(*c) != self.last_cursor) {
            // The user moved the cursor or selected (tap, drag, long-press): move the IME's
            // selection only, so the keyboard isn't restarted.
            log::info!("ime: cursor moved to {sel:?}");
            let utf16 = (char_to_utf16(text, sel.0), char_to_utf16(text, sel.1));
            host.set_selection(utf16.0, utf16.1);
            self.last_cursor = Some(sel);
            self.pending_sel = Some((utf16, now));
        } else if let Some(sel) = Some((utf16_to_char(text, ime.selection.0), utf16_to_char(text, ime.selection.1)))
            .filter(|s| self.pending_sel.is_none() && ime.selection != self.last_ime_sel && Some(*s) != self.last_cursor)
        {
            // The IME moved the selection (toolbar Select all, keyboard cursor keys): follow.
            log::info!("ime: IME selection {sel:?}");
            set_egui_cursor(ctx, id, sel);
            self.last_cursor = Some(sel);
            ctx.request_repaint();
        }
        self.last_ime_sel = ime.selection;
        false
    }

    fn push(&mut self, host: &dyn ImeHost, text: &str, sel: (usize, usize), now: f64) {
        let utf16 = (char_to_utf16(text, sel.0), char_to_utf16(text, sel.1));
        host.set(ImeState { text: text.to_owned(), selection: utf16, compose: None });
        self.last_text = text.to_owned();
        self.last_cursor = Some(sel);
        self.pending_sel = Some((utf16, now));
    }

    /// Adds the `TextEdit` that `build` makes for `text`, wired to the soft keyboard: long-press
    /// selects a word, the IME's edits flow in, and the system selection toolbar follows the
    /// selection. Returns the edit's output and whether the IME changed `text`.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        text: &mut String,
        build: impl FnOnce(&mut String) -> egui::TextEdit<'_>,
        host: &dyn ImeHost,
    ) -> (egui::text_edit::TextEditOutput, bool) {
        let out = build(text).show(ui);
        let id = out.response.id;
        self.long_press(&out.response, text);
        let changed = self.sync(ui.ctx(), id, text, host);
        if out.response.clicked() {
            self.cursor_handle_since = Some(ui.input(|i| i.time));
        }
        if changed {
            self.cursor_handle_since = None; // Android hides the cursor handle while typing
        }
        self.handles(ui, id, &out);
        self.menu(ui.ctx(), id, &out, host);
        (out, changed)
    }

    /// Android's selection handles: a teardrop under each end of a selection, or one under the
    /// cursor for a few seconds after a tap. Dragging one moves that end (or the cursor). They
    /// live on a foreground layer so the drag goes to them, not to the text field below.
    fn handles(&mut self, ui: &egui::Ui, id: egui::Id, out: &egui::text_edit::TextEditOutput) {
        let ctx = ui.ctx();
        let now = ui.input(|i| i.time);
        let Some(range) = out.cursor_range.filter(|_| ctx.memory(|m| m.has_focus(id))) else {
            self.cursor_handle_since = None;
            return;
        };
        let [a, b] = range.sorted_cursors();
        let (a, b) = (a.index.0, b.index.0);
        let caret = |i: usize| out.galley.pos_from_cursor(CCursor::new(i)).translate(out.galley_pos.to_vec2());
        let colour = ui.visuals().selection.bg_fill.to_opaque();
        let clip = out.text_clip_rect.expand(HANDLE_R);
        let drag_to = |handle: Handle, at: usize, me: &mut Self| -> Option<usize> {
            let line = caret(at);
            if !clip.contains(line.center_bottom()) {
                return None; // end scrolled out of view
            }
            let hid = id.with(("orbit-handle", handle as u8));
            let pointer = handle_widget(ctx, hid, line.center_bottom(), handle, colour)?;
            // keep the finger's offset from the line centre it grabbed, like Android
            let offset = *me.handle_grab.get_or_insert(pointer - line.center());
            Some(out.galley.cursor_from_pos(pointer - offset - out.galley_pos).index.0)
        };
        let mut dragged = false;
        if a != b {
            self.cursor_handle_since = None;
            if let Some(n) = drag_to(Handle::Start, a, self) {
                set_egui_cursor(ctx, id, (n.min(b.saturating_sub(1)), b));
                dragged = true;
            } else if let Some(n) = drag_to(Handle::End, b, self) {
                set_egui_cursor(ctx, id, (a, n.max(a + 1)));
                dragged = true;
            }
        } else if self.cursor_handle_since.is_some_and(|t| now - t < CURSOR_HANDLE_S || self.handle_grab.is_some()) {
            if let Some(n) = drag_to(Handle::Cursor, a, self) {
                set_egui_cursor(ctx, id, (n, n));
                self.cursor_handle_since = Some(now);
                dragged = true;
            }
            if let Some(t) = self.cursor_handle_since {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64((CURSOR_HANDLE_S - (now - t)).max(0.0)));
            }
        }
        if !dragged {
            self.handle_grab = None;
        } else {
            ctx.request_repaint();
        }
    }

    /// Shows Android's floating selection toolbar over the selection once the finger is up,
    /// hides it while dragging, when the selection collapses or the field loses focus.
    fn menu(&mut self, ctx: &egui::Context, id: egui::Id, out: &egui::text_edit::TextEditOutput, host: &dyn ImeHost) {
        let sel = egui_cursor(ctx, id);
        if host.take_menu_closed() {
            self.menu = None;
            self.menu_dismissed = sel;
            self.paste_menu = false;
        }
        let focused = ctx.memory(|m| m.has_focus(id));
        if !focused {
            if self.menu.is_some_and(|(owner, ..)| owner == id) {
                host.hide_menu();
                self.menu = None;
            }
            return;
        }
        let has_sel = sel.is_some_and(|(a, b)| a != b);
        let finger_down = ctx.input(|i| i.pointer.any_down());
        let want = !finger_down && (has_sel || self.paste_menu) && sel != self.menu_dismissed;
        if !want {
            if !has_sel {
                self.menu_dismissed = None;
            }
            if self.menu.is_some() {
                host.hide_menu();
                self.menu = None;
            }
            return;
        }
        let Some(range) = out.cursor_range else { return };
        let [a, b] = range.sorted_cursors();
        let rect = out.galley.pos_from_cursor(a).union(out.galley.pos_from_cursor(b)).translate(out.galley_pos.to_vec2());
        let rect = rect.intersect(out.text_clip_rect.expand(2.0));
        let ppp = ctx.pixels_per_point();
        let px = [rect.left(), rect.top(), rect.right(), rect.bottom()].map(|v| (v * ppp).round() as i32);
        if self.menu != Some((id, px, has_sel)) {
            host.show_menu(px, has_sel);
            self.menu = Some((id, px, has_sel));
        }
    }
}

/// How long a finger must rest to count as a long-press (Android's default is 400-500 ms).
const LONG_PRESS_S: f64 = 0.45;
/// How far a resting finger may drift (points). egui's own long-touch allows ~6 pt, too little
/// for a real finger, and its drag-select then overwrites the selection while the finger is down.
const LONG_PRESS_SLOP: f32 = 16.0;

impl ImeBridge {
    /// Long-press on a touch screen selects the word under the finger (the Android convention;
    /// egui itself only selects a word on double-tap). Call right after adding the `TextEdit`,
    /// before [`ImeBridge::sync`], which then hands the selection to the keyboard.
    pub fn long_press(&mut self, response: &egui::Response, text: &str) {
        let (ctx, id) = (&response.ctx, response.id);
        let (down, pos, origin, start, now) =
            ctx.input(|i| (i.pointer.primary_down(), i.pointer.interact_pos(), i.pointer.press_origin(), i.pointer.press_start_time(), i.time));
        let (Some(origin), Some(start), true) = (origin, start, down) else {
            // Finger lifted: leave the word selected (egui's drag may have moved it this frame).
            if let Some((owner, sel)) = self.long_press.take()
                && owner == id
            {
                set_egui_cursor(ctx, id, sel);
            }
            return;
        };
        if !response.rect.contains(origin) {
            return;
        }
        if let Some((owner, sel)) = self.long_press {
            if owner == id {
                set_egui_cursor(ctx, id, sel); // hold the word against egui's drag-select
            }
            return;
        }
        if pos.is_none_or(|p| p.distance(origin) > LONG_PRESS_SLOP) {
            return; // a drag (scroll or drag-select), not a long-press
        }
        let held = now - start;
        if held < LONG_PRESS_S {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(LONG_PRESS_S - held));
            return;
        }
        // egui anchored the cursor (`secondary`) where the finger went down
        let Some(at) = TextEditState::load(ctx, id).and_then(|s| s.cursor.char_range()).map(|r| r.secondary.index.0) else { return };
        let sel = word_at(text, at);
        set_egui_cursor(ctx, id, sel);
        self.long_press = Some((id, sel));
        // no word under the finger: offer Paste / Select all, like Android does
        self.paste_menu = sel.0 == sel.1;
        ctx.request_repaint();
    }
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
    fn long_press_with_a_drifting_finger_selects_the_word() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("lp");
        let mut text = String::from("alpha beta gamma");
        let mut bridge = ImeBridge::default();
        let frame = |events: Vec<egui::Event>, t: f64, bridge: &mut ImeBridge, text: &mut String| {
            let input = egui::RawInput { events, time: Some(t), ..Default::default() };
            let mut rect = egui::Rect::NOTHING;
            let mut out = ctx.run_ui(input, |ui| {
                let r = ui.add(egui::TextEdit::singleline(text).id(id).desired_width(400.0));
                rect = r.rect;
                bridge.long_press(&r, text);
            });
            out.textures_delta.clear();
            rect
        };
        let field_rect = frame(vec![], 0.0, &mut bridge, &mut text);
        // press on "beta" (~char 7), drift 8 pt while holding, then lift
        let galley_x = |chars: f32| field_rect.left() + 4.0 + chars * 7.0;
        let at = egui::pos2(galley_x(7.0), field_rect.center().y);
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![egui::Event::PointerMoved(at), press(true)], 1.0, &mut bridge, &mut text);
        frame(vec![egui::Event::PointerMoved(at + egui::vec2(8.0, 2.0))], 1.3, &mut bridge, &mut text);
        frame(vec![], 1.6, &mut bridge, &mut text);
        frame(vec![egui::Event::PointerMoved(at + egui::vec2(10.0, 3.0))], 1.7, &mut bridge, &mut text);
        frame(vec![press(false)], 1.8, &mut bridge, &mut text);
        assert_eq!(egui_cursor(&ctx, id), Some((6, 10)), "\"beta\" selected");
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
