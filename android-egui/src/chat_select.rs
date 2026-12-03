//! Inline text selection for chat bubbles and transcript messages.
//!
//! On Android 9+ a long-press or double-tap puts a **native `TextView` over the text block**
//! (`native_text_overlay.rs`; its font must match egui's exactly). The egui selection below is
//! for the desktop and older Android.
//!
//! Works on both Android touchscreens and desktop mouse/keyboard:
//! - Touch (Android): long-press (380 ms, 16 pt slop) or double-tap selects a word without
//!   interfering with `ScrollArea` touch scrolling, then shows draggable teardrop selection
//!   handles and a floating Orbit glass Copy / Select all bar wired to Android's clipboard.
//! - Desktop: click-and-drag, double-click (word), triple-click (block), Shift+click, Ctrl/Cmd+C,
//!   Escape, plus the floating Copy / Select all bar.

use crate::fonts::{Family, TextStyle, Weight};
use crate::fx::{self, Corners};
use crate::icons::{Icon, paint_icon};
use crate::style::Palette;
use crate::theme::{self, TEXT_XS};
use crate::{native_text_overlay, native_text_overlay::OverlaySpec, platform, text_field};
use egui::epaint::PathShape;
use egui::text::{CCursor, LayoutJob};
use egui::{Color32, CornerRadius, CursorIcon, Event, Galley, Id, Key, Order, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

const LONG_PRESS_SECS: f64 = 0.38;
const TOUCH_SLOP: f32 = 16.0;
const DOUBLE_TAP_SECS: f64 = 0.35;
const DOUBLE_TAP_SLOP: f32 = 22.0;
const DESKTOP_DRAG_SLOP: f32 = 4.0;
const HANDLE_LIFT_Y: f32 = 20.0;
const HANDLE_RADIUS: f32 = 8.5;
const HANDLE_HIT_SIZE: f32 = 42.0;

/// Identifies which message a selectable text region belongs to (for Select all scoping).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageKey {
    Sent(usize),
    Queued(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TextPos {
    region: Id,
    char_idx: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HandleRole {
    Start,
    End,
}

#[derive(Debug, Clone, Copy)]
struct PressCandidate {
    region: Id,
    origin: Pos2,
    started_at: f64,
    moved_too_far: bool,
    triggered: bool,
}

#[derive(Debug, Clone, Copy)]
struct LastTap {
    region: Id,
    pos: Pos2,
    at: f64,
}

#[derive(Debug, Clone, Copy)]
struct DesktopDrag {
    origin: TextPos,
    origin_pos: Pos2,
    active: bool,
}

#[derive(Debug, Clone, Copy)]
struct OutsidePress {
    origin: Pos2,
    moved: bool,
}

/// The text block currently covered by the native `TextView`.
struct NativeOverlay {
    region: Id,
    press: Pos2,
    sent: Option<OverlaySpec>,
    /// Painted this frame.
    seen: bool,
}

struct RegionSnapshot {
    id: Id,
    message: MessageKey,
    galley_pos: Pos2,
    rect: Rect,
    galley: Arc<Galley>,
    on_accent_bg: bool,
}

/// Output returned by [`ChatSelection::finish_frame`].
#[derive(Debug, Default, Clone, Copy)]
pub struct SelectionOutput {
    pub copied: bool,
}

/// Options when registering a selectable text galley.
#[derive(Debug, Clone, Copy, Default)]
pub struct SelectableOptions {
    /// True on saturated accent backgrounds (e.g. user message bubbles) so the selection
    /// highlight uses a crisp translucent white instead of blending into the accent fill.
    pub on_accent_bg: bool,
    /// Suppress double-tap / single-tap selection start at a point (e.g. over a clickable link).
    pub suppress_tap_select: bool,
}

/// Per-chat text selection state spanning all bubbles and blocks in the transcript.
pub struct ChatSelection {
    anchor: Option<TextPos>,
    head: Option<TextPos>,
    /// Region paint-order map from the previous frame (id -> sequential order).
    region_order: HashMap<Id, usize>,
    /// Regions painted during the current frame, in reading order.
    regions: Vec<RegionSnapshot>,
    /// Touch long-press tracker.
    press: Option<PressCandidate>,
    /// Recent tap for touch double-tap detection.
    last_tap: Option<LastTap>,
    /// Desktop mouse drag tracker.
    desktop_drag: Option<DesktopDrag>,
    /// Which handle is currently being dragged (if any).
    dragging_handle: Option<HandleRole>,
    /// Tracks a pointer press outside handles/toolbar so taps dismiss selection while scrolls don't.
    outside_press: Option<OutsidePress>,
    /// True if a region or handle handled the current press.
    press_claimed: bool,
    /// Bounding rect of the floating action bar from the last frame (for outside-tap checks).
    last_toolbar_rect: Option<Rect>,
    /// Bounding rects of the handles from the last frame (for outside-tap checks).
    last_handle_rects: [Option<Rect>; 2],
    /// Keeps the current frame's scroll viewport rect.
    viewport_rect: Rect,
    /// Android only: the block shown by the native overlay.
    native: Option<NativeOverlay>,
}

impl Default for ChatSelection {
    fn default() -> Self {
        Self {
            anchor: None,
            head: None,
            region_order: HashMap::new(),
            regions: Vec::new(),
            press: None,
            last_tap: None,
            desktop_drag: None,
            dragging_handle: None,
            outside_press: None,
            press_claimed: false,
            last_toolbar_rect: None,
            last_handle_rects: [None, None],
            viewport_rect: Rect::NOTHING,
            native: None,
        }
    }
}

impl ChatSelection {
    pub fn clear(&mut self) {
        if self.native.take().is_some() {
            platform::remove_text_overlay();
        }
        self.anchor = None;
        self.head = None;
        self.press = None;
        self.desktop_drag = None;
        self.dragging_handle = None;
        self.outside_press = None;
        self.last_toolbar_rect = None;
        self.last_handle_rects = [None, None];
    }

    pub fn has_selection(&self) -> bool {
        self.native.is_some() || (self.anchor.is_some() && self.head.is_some())
    }

    /// Call once per frame before rendering transcript messages.
    pub fn begin_frame(&mut self, viewport_rect: Rect) {
        self.regions.clear();
        self.press_claimed = false;
        self.viewport_rect = viewport_rect;
        if let Some(native) = &mut self.native {
            native.seen = false;
        }
    }

    /// Lays out `job` wrapped to `ui.available_width()`, allocates it, paints selection highlights
    /// + text, and returns the interaction response and laid-out galley position/arc.
    #[allow(clippy::too_many_arguments)]
    pub fn show_job(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        message: MessageKey,
        id_salt: impl egui::AsIdSalt,
        mut job: LayoutJob,
        fallback_color: Color32,
        opts: SelectableOptions,
    ) -> (Pos2, Arc<Galley>, Response) {
        job.wrap.max_width = ui.available_width().max(24.0);
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let sense = self.region_sense(ui);
        let (rect, response) = ui.allocate_exact_size(galley.size(), sense);
        self.paint_and_handle(ui, pal, message, ui.make_persistent_id(id_salt), rect, rect.min, galley.clone(), fallback_color, &response, opts);
        (rect.min, galley, response)
    }

    /// Paints an already-laid-out galley at `galley_pos` inside a caller-allocated rect/response
    /// (for custom containers like user bubbles where the bubble frame wraps the text).
    #[allow(clippy::too_many_arguments)]
    pub fn show_galley_at(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        message: MessageKey,
        id: Id,
        hit_rect: Rect,
        galley_pos: Pos2,
        galley: Arc<Galley>,
        fallback_color: Color32,
        opts: SelectableOptions,
    ) -> Response {
        let response = ui.interact(hit_rect, id, self.region_sense(ui));
        self.paint_and_handle(ui, pal, message, id, hit_rect, galley_pos, galley, fallback_color, &response, opts);
        response
    }

    fn region_sense(&self, ui: &Ui) -> Sense {
        if is_touch_mode(ui) {
            // Never capture drag on touch: let `ScrollArea` scroll smoothly.
            Sense::click()
        } else {
            Sense::click_and_drag()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_and_handle(
        &mut self,
        ui: &mut Ui,
        pal: &Palette,
        message: MessageKey,
        id: Id,
        hit_rect: Rect,
        galley_pos: Pos2,
        galley: Arc<Galley>,
        fallback_color: Color32,
        response: &Response,
        opts: SelectableOptions,
    ) {
        let text = galley.text();
        let char_len = text.chars().count();
        let rect = Rect::from_min_size(galley_pos, galley.size());
        let has_touch = is_touch_mode(ui);

        // Handle pointer input on this region when no handle drag is in progress.
        if self.dragging_handle.is_none() && char_len > 0 {
            let now = ui.input(|i| i.time);
            let pointer_pos = ui.ctx().pointer_interact_pos();
            let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
            let primary_down = ui.input(|i| i.pointer.primary_down());
            let shift = ui.input(|i| i.modifiers.shift);

            // Don't start a region gesture if the press is inside an active handle or floating bar.
            let over_overlay = pointer_pos.is_some_and(|p| self.point_in_overlay(p));

            if has_touch {
                // 1. Long-press detection (16 pt slop, 380 ms hold).
                if primary_pressed && !over_overlay && let Some(pos) = pointer_pos && hit_rect.contains(pos) {
                    self.press = Some(PressCandidate {
                        region: id,
                        origin: pos,
                        started_at: now,
                        moved_too_far: false,
                        triggered: false,
                    });
                }
                if let Some(cand) = &mut self.press
                    && cand.region == id
                {
                    if !primary_down {
                        // Released before triggering -> check for double-tap.
                        let was_tap = !cand.moved_too_far && !cand.triggered;
                        let was_triggered = cand.triggered;
                        let tap_pos = cand.origin;
                        self.press = None;
                        if was_triggered {
                            self.press_claimed = true;
                        } else if was_tap && !opts.suppress_tap_select {
                            if let Some(prev) = self.last_tap
                                && prev.region == id
                                && (now - prev.at) <= DOUBLE_TAP_SECS
                                && prev.pos.distance(tap_pos) <= DOUBLE_TAP_SLOP
                            {
                                self.select_word_in(id, &galley, galley_pos, tap_pos);
                                self.last_tap = None;
                                self.press_claimed = true;
                            } else {
                                self.last_tap = Some(LastTap { region: id, pos: tap_pos, at: now });
                            }
                        }
                    } else {
                        if let Some(pos) = pointer_pos
                            && pos.distance(cand.origin) > TOUCH_SLOP
                        {
                            cand.moved_too_far = true;
                        }
                        if !cand.moved_too_far && !cand.triggered {
                            let elapsed = now - cand.started_at;
                            if elapsed >= LONG_PRESS_SECS {
                                cand.triggered = true;
                                let origin = cand.origin;
                                self.select_word_in(id, &galley, galley_pos, origin);
                                self.press_claimed = true;
                                self.outside_press = None;
                                ui.ctx().request_repaint();
                            } else {
                                let rem = (LONG_PRESS_SECS - elapsed).max(0.016);
                                ui.ctx().request_repaint_after(Duration::from_secs_f64(rem));
                            }
                        }
                    }
                }
            } else {
                // Desktop mouse interaction: hover I-beam, double/triple click, Shift+click, drag.
                if response.hovered() && !over_overlay {
                    ui.ctx().set_cursor_icon(CursorIcon::Text);
                }

                if response.triple_clicked() && !over_overlay {
                    self.anchor = Some(TextPos { region: id, char_idx: 0 });
                    self.head = Some(TextPos { region: id, char_idx: char_len });
                    self.desktop_drag = None;
                    self.press_claimed = true;
                } else if response.double_clicked() && !over_overlay && !opts.suppress_tap_select
                    && let Some(pos) = pointer_pos
                {
                    self.select_word_in(id, &galley, galley_pos, pos);
                    self.desktop_drag = None;
                    self.press_claimed = true;
                } else if primary_pressed && !over_overlay && let Some(pos) = pointer_pos && hit_rect.contains(pos) {
                    let c = galley.cursor_from_pos(pos - galley_pos).index.0.min(char_len);
                    let tp = TextPos { region: id, char_idx: c };
                    if shift && self.anchor.is_some() {
                        self.head = Some(tp);
                        self.press_claimed = true;
                    } else {
                        self.desktop_drag = Some(DesktopDrag { origin: tp, origin_pos: pos, active: false });
                    }
                }
            }
        }

        // Register this region before painting so newly created selections on this region render immediately.
        let this_order = self.regions.len();
        self.regions.push(RegionSnapshot {
            id,
            message,
            galley_pos,
            rect,
            galley: galley.clone(),
            on_accent_bg: opts.on_accent_bg,
        });

        // Under the native overlay egui must not paint the text as well.
        if let Some(native) = &mut self.native
            && native.region == id
        {
            native.seen = true;
            let ppp = ui.ctx().pixels_per_point();
            let spec = native_text_overlay::spec(&galley, galley_pos, self.viewport_rect, native.press, fallback_color, pal.agent[0], ppp, text_field::system_font());
            if native.sent.as_ref() != Some(&spec) {
                platform::update_text_overlay(&spec);
                native.sent = Some(spec);
            }
            return;
        }

        // Paint selection highlight behind the galley if this region intersects the active selection.
        if let Some((start_idx, end_idx)) = self.selected_range_for(id, this_order, char_len) {
            paint_selection_highlight(ui.painter(), pal, galley_pos, &galley, start_idx, end_idx, opts.on_accent_bg);
        }

        ui.painter().galley(galley_pos, galley, fallback_color);
    }

    fn select_word_in(&mut self, id: Id, galley: &Galley, galley_pos: Pos2, pointer_pos: Pos2) {
        if platform::has_text_overlay() {
            self.clear();
            self.native = Some(NativeOverlay { region: id, press: pointer_pos, sent: None, seen: false });
            return;
        }
        let text = galley.text();
        let char_len = text.chars().count();
        if char_len == 0 {
            return;
        }
        let cursor = galley.cursor_from_pos(pointer_pos - galley_pos).index.0.min(char_len);
        let (start, end) = word_bounds_at(text, cursor);
        self.anchor = Some(TextPos { region: id, char_idx: start });
        self.head = Some(TextPos { region: id, char_idx: end });
    }

    fn point_in_overlay(&self, p: Pos2) -> bool {
        if self.last_toolbar_rect.is_some_and(|r| r.contains(p)) {
            return true;
        }
        self.last_handle_rects.iter().any(|r| r.is_some_and(|r| r.contains(p)))
    }

    /// Returns `(start_char, end_char)` within region `id` if it overlaps the current selection.
    fn selected_range_for(&self, id: Id, current_order: usize, char_len: usize) -> Option<(usize, usize)> {
        let (anchor, head) = (self.anchor?, self.head?);
        if char_len == 0 {
            return None;
        }
        // Fast path when both endpoints are in this exact region (including freshly started selections).
        if anchor.region == id && head.region == id {
            let lo = anchor.char_idx.min(head.char_idx).min(char_len);
            let hi = anchor.char_idx.max(head.char_idx).min(char_len);
            return (lo < hi).then_some((lo, hi));
        }

        let order_of = |rid: Id| -> Option<usize> {
            if rid == id {
                Some(current_order)
            } else {
                self.region_order.get(&rid).copied()
            }
        };
        let a_ord = order_of(anchor.region)?;
        let h_ord = order_of(head.region)?;
        let ((start_ord, start_pos), (end_ord, end_pos)) = if (a_ord, anchor.char_idx) <= (h_ord, head.char_idx) {
            ((a_ord, anchor), (h_ord, head))
        } else {
            ((h_ord, head), (a_ord, anchor))
        };

        if current_order < start_ord || current_order > end_ord {
            return None;
        }
        let lo = if current_order == start_ord { start_pos.char_idx.min(char_len) } else { 0 };
        let hi = if current_order == end_ord { end_pos.char_idx.min(char_len) } else { char_len };
        (lo < hi).then_some((lo, hi))
    }

    /// Call once per frame right after the chat `ScrollArea` finishes.
    /// Handles desktop drag extension, Ctrl+C / Escape, outside-tap dismissal, draggable handles,
    /// and the floating Copy / Select all bar.
    pub fn finish_frame(&mut self, ctx: &egui::Context, pal: &Palette, allow_overlay: bool) -> SelectionOutput {
        let mut out = SelectionOutput::default();

        // Update paint-order lookup from this frame's rendered regions.
        let prev_len = self.region_order.len();
        self.region_order.clear();
        for (idx, r) in self.regions.iter().enumerate() {
            self.region_order.insert(r.id, idx);
        }
        if self.has_selection() && prev_len != self.region_order.len() {
            ctx.request_repaint();
        }

        // Native overlay: Android handles the selection; we only decide when it goes away.
        if let Some(native) = &self.native {
            // `sent` is empty on the frame that created it, before the block was repainted.
            let gone = !allow_overlay || (native.sent.is_some() && !native.seen);
            let (pressed, released, pos) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released(), i.pointer.interact_pos()));
            // Touches on the TextView never reach egui, so any tap seen here is outside it.
            if pressed && !self.press_claimed && let Some(pos) = pos {
                self.outside_press = Some(OutsidePress { origin: pos, moved: false });
            }
            if let (Some(press), Some(pos)) = (&mut self.outside_press, pos) {
                press.moved |= pos.distance(press.origin) > TOUCH_SLOP;
            }
            let tapped = released && self.outside_press.take().is_some_and(|p| !p.moved);
            if gone || tapped {
                self.clear();
                ctx.request_repaint();
            } else if native.sent.is_none() {
                ctx.request_repaint();
            }
            return out;
        }

        // Desktop mouse drag-to-select continuation.
        if let Some(mut drag) = self.desktop_drag {
            let primary_down = ctx.input(|i| i.pointer.primary_down());
            if !primary_down {
                self.desktop_drag = None;
            } else {
                if let Some(pos) = ctx.pointer_interact_pos() {
                    if !drag.active && pos.distance(drag.origin_pos) >= DESKTOP_DRAG_SLOP {
                        drag.active = true;
                        self.anchor = Some(drag.origin);
                    }
                    if drag.active
                        && let Some(target) = nearest_text_pos(&self.regions, pos)
                    {
                        self.head = Some(target);
                        self.press_claimed = true;
                    }
                }
                self.desktop_drag = Some(drag);
            }
        }

        // Clean up touch long-press if finger was released outside the originating region.
        if let Some(cand) = self.press
            && !ctx.input(|i| i.pointer.primary_down())
        {
            if cand.triggered {
                self.press_claimed = true;
            }
            self.press = None;
        }

        // Drop stale selection if neither endpoint exists in the current transcript.
        if let (Some(a), Some(h)) = (self.anchor, self.head) {
            if !self.region_order.contains_key(&a.region) || !self.region_order.contains_key(&h.region) {
                self.clear();
                return out;
            }
        } else {
            self.last_toolbar_rect = None;
            self.last_handle_rects = [None, None];
            return out;
        }

        // Keyboard shortcuts: Escape clears, Copy copies to OS clipboard.
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.clear();
            return out;
        }
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy))) {
            let text = self.selected_text();
            if !text.is_empty() {
                platform::copy_to_clipboard(ctx, &text);
                out.copied = true;
            }
        }

        if !allow_overlay {
            self.last_toolbar_rect = None;
            self.last_handle_rects = [None, None];
            self.dragging_handle = None;
            return out;
        }

        // Compute ordered endpoints and caret screen positions.
        let Some((start_idx, start_pos, end_idx, end_pos)) = self.ordered_endpoints() else {
            self.clear();
            return out;
        };
        if start_idx == end_idx && start_pos.char_idx >= end_pos.char_idx {
            // Collapsed to empty.
            if self.desktop_drag.is_none() && self.dragging_handle.is_none() {
                self.clear();
            }
            return out;
        }

        let start_caret = caret_screen_rect(&self.regions[start_idx], start_pos.char_idx);
        let end_caret = caret_screen_rect(&self.regions[end_idx], end_pos.char_idx);

        // Draw draggable teardrop handles. While dragging a handle, keep that handle's area glued
        // to `head` so crossing over `anchor` stays visually and interactively seamless.
        let mut handle_rects = [None, None];
        let mut handle_interacted = false;
        let viewport = self.viewport_rect;

        let handle_specs = if let Some(active_role) = self.dragging_handle
            && let (Some(a), Some(h)) = (self.anchor, self.head)
            && let (Some(&a_i), Some(&h_i)) = (self.region_order.get(&a.region), self.region_order.get(&h.region))
        {
            let head_is_start = (h_i, h.char_idx) <= (a_i, a.char_idx);
            let a_caret = caret_screen_rect(&self.regions[a_i], a.char_idx);
            let h_caret = caret_screen_rect(&self.regions[h_i], h.char_idx);
            match active_role {
                HandleRole::Start => [
                    (HandleRole::Start, if head_is_start { HandleRole::Start } else { HandleRole::End }, h_caret, h_i),
                    (HandleRole::End, if head_is_start { HandleRole::End } else { HandleRole::Start }, a_caret, a_i),
                ],
                HandleRole::End => [
                    (HandleRole::Start, if head_is_start { HandleRole::End } else { HandleRole::Start }, a_caret, a_i),
                    (HandleRole::End, if head_is_start { HandleRole::Start } else { HandleRole::End }, h_caret, h_i),
                ],
            }
        } else {
            [
                (HandleRole::Start, HandleRole::Start, start_caret, start_idx),
                (HandleRole::End, HandleRole::End, end_caret, end_idx),
            ]
        };

        let mut dragged_role: Option<HandleRole> = None;
        for (slot, (role, visual_side, caret, region_i)) in handle_specs.into_iter().enumerate() {
            // Only show handle while its caret is inside (or touching) the visible transcript area.
            if !viewport.expand(12.0).intersects(caret) {
                continue;
            }
            let tip = pos2(caret.left(), caret.bottom());
            let hit_center = match visual_side {
                HandleRole::Start => pos2(tip.x - HANDLE_RADIUS * 0.55, tip.y + HANDLE_RADIUS + 4.0),
                HandleRole::End => pos2(tip.x + HANDLE_RADIUS * 0.55, tip.y + HANDLE_RADIUS + 4.0),
            };
            let hit_rect = Rect::from_center_size(hit_center, vec2(HANDLE_HIT_SIZE, HANDLE_HIT_SIZE));
            handle_rects[slot] = Some(hit_rect);

            let area_id = Id::unique(("orbit-chat-sel-handle", role as u8));
            egui::Area::new(area_id)
                .order(Order::Foreground)
                .fixed_pos(hit_rect.min)
                .interactable(true)
                .show(ctx, |ui| {
                    ui.set_clip_rect(viewport.expand2(vec2(32.0, 48.0)));
                    let (_, resp) = ui.allocate_exact_size(hit_rect.size(), Sense::click_and_drag());
                    let active = self.dragging_handle == Some(role) || resp.is_pointer_button_down_on();
                    let on_accent = self.regions[region_i].on_accent_bg;
                    paint_handle(ui.painter(), caret, visual_side, pal, on_accent, active);

                    if resp.drag_started() {
                        // Lock the opposite end as anchor and this end as head so crossover stays smooth.
                        let (fixed, moving) = match role {
                            HandleRole::Start => (end_pos, start_pos),
                            HandleRole::End => (start_pos, end_pos),
                        };
                        self.anchor = Some(fixed);
                        self.head = Some(moving);
                        self.dragging_handle = Some(role);
                        handle_interacted = true;
                        dragged_role = Some(role);
                    } else if resp.dragged() || (self.dragging_handle == Some(role) && ui.input(|i| i.pointer.primary_down())) {
                        self.dragging_handle = Some(role);
                        handle_interacted = true;
                        dragged_role = Some(role);
                    } else if resp.is_pointer_button_down_on() || resp.clicked() {
                        handle_interacted = true;
                    }
                });
        }

        if let Some(_role) = dragged_role {
            if let Some(pointer_pos) = ctx.pointer_interact_pos() {
                let target_pt = pos2(pointer_pos.x, pointer_pos.y - HANDLE_LIFT_Y);
                if let Some(new_pos) = nearest_text_pos(&self.regions, target_pt)
                    && self.anchor.is_some_and(|a| a != new_pos)
                {
                    self.head = Some(new_pos);
                }
                ctx.request_repaint();
            }
        } else if self.dragging_handle.is_some() && !ctx.input(|i| i.pointer.primary_down()) {
            self.dragging_handle = None;
        }

        self.last_handle_rects = handle_rects;

        // Show floating Copy / Select all / Close bar when not actively dragging.
        let mut toolbar_rect: Option<Rect> = None;
        let mut toolbar_clicked = false;
        let is_dragging_now = self.dragging_handle.is_some()
            || self.desktop_drag.is_some_and(|d| d.active);

        if !is_dragging_now && let Some(sel_bbox) = self.selection_visible_bbox(start_idx, start_pos, end_idx, end_pos) {
            let message_scope = self.regions[start_idx].message;
            let all_selected = self.is_entire_message_selected(message_scope, start_idx, start_pos, end_idx, end_pos);
            let mut do_copy = false;
            let mut do_select_all = false;
            let mut do_close = false;

            let bar_id = Id::unique("orbit-chat-sel-toolbar");
            let prev_bar_w = ctx.data(|d| d.get_temp::<f32>(bar_id.with("w"))).unwrap_or(176.0);
            let bar_h = 36.0;
            let pos = compute_toolbar_pos(sel_bbox, viewport, prev_bar_w, bar_h);

            let area_resp = egui::Area::new(bar_id)
                .order(Order::Foreground)
                .fixed_pos(pos)
                .show(ctx, |ui| {
                    let slot = ui.painter().add(egui::Shape::Noop);
                    let inner = egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(6, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                                if toolbar_button(ui, pal, Some(Icon::Copy), Some("Copy"), true).clicked() {
                                    do_copy = true;
                                    toolbar_clicked = true;
                                }
                                if !all_selected {
                                    toolbar_divider(ui, pal);
                                    if toolbar_button(ui, pal, None, Some("Select all"), false).clicked() {
                                        do_select_all = true;
                                        toolbar_clicked = true;
                                    }
                                }
                                toolbar_divider(ui, pal);
                                if toolbar_button(ui, pal, Some(Icon::Close), None, false).clicked() {
                                    do_close = true;
                                    toolbar_clicked = true;
                                }
                            });
                        });
                    let rect = inner.response.rect;
                    let radius = rect.height() * 0.5;
                    let corners = Corners { nw: radius, ne: radius, se: radius, sw: radius };
                    let p = ui.painter();
                    let bg_shapes = vec![
                        pal.shadow_card
                            .to_egui()
                            .as_shape(rect, CornerRadius::same(radius.round() as u8))
                            .into(),
                        egui::Shape::rect_filled(
                            rect,
                            CornerRadius::same(radius.round() as u8),
                            pal.glass_strong,
                        ),
                        egui::Shape::rect_stroke(
                            rect,
                            CornerRadius::same(radius.round() as u8),
                            Stroke::new(1.0, pal.border_strong),
                            egui::StrokeKind::Inside,
                        ),
                    ];
                    p.set(slot, egui::Shape::Vec(bg_shapes));
                    fx::inset_highlight(p, rect, corners, 1.0, Color32::from_white_alpha(if pal.light { 90 } else { 32 }));
                    ctx.data_mut(|d| d.insert_temp(bar_id.with("w"), rect.width()));
                    rect
                });
            toolbar_rect = Some(area_resp.inner);

            if do_copy {
                let text = self.selected_text();
                if !text.is_empty() {
                    platform::copy_to_clipboard(ctx, &text);
                    out.copied = true;
                }
                self.clear();
                return out;
            }
            if do_select_all {
                self.select_all_in_message(message_scope);
                ctx.request_repaint();
            }
            if do_close {
                self.clear();
                return out;
            }
        }
        self.last_toolbar_rect = toolbar_rect;

        // Outside-tap dismissal (tapping outside clears selection; scrolling keeps selection alive).
        let primary_pressed = ctx.input(|i| i.pointer.primary_pressed());
        let primary_down = ctx.input(|i| i.pointer.primary_down());
        let primary_released = ctx.input(|i| i.pointer.primary_released());
        let pointer_pos = ctx.pointer_interact_pos();

        if handle_interacted || toolbar_clicked || self.press_claimed {
            self.outside_press = None;
        } else if primary_pressed && let Some(pos) = pointer_pos {
            let in_bar = toolbar_rect.is_some_and(|r| r.contains(pos));
            let in_handle = handle_rects.iter().any(|r| r.is_some_and(|r| r.contains(pos)));
            if !in_bar && !in_handle {
                self.outside_press = Some(OutsidePress { origin: pos, moved: false });
            }
        } else if let Some(mut op) = self.outside_press {
            if primary_down && let Some(pos) = pointer_pos && pos.distance(op.origin) > 12.0 {
                op.moved = true;
            }
            if primary_released {
                let should_clear = !op.moved && !self.press_claimed;
                self.outside_press = None;
                if should_clear {
                    self.clear();
                }
            } else {
                self.outside_press = Some(op);
            }
        }

        out
    }

    fn ordered_endpoints(&self) -> Option<(usize, TextPos, usize, TextPos)> {
        let (a, h) = (self.anchor?, self.head?);
        let a_idx = *self.region_order.get(&a.region)?;
        let h_idx = *self.region_order.get(&h.region)?;
        let a_len = self.regions[a_idx].galley.text().chars().count();
        let h_len = self.regions[h_idx].galley.text().chars().count();
        let a = TextPos { region: a.region, char_idx: a.char_idx.min(a_len) };
        let h = TextPos { region: h.region, char_idx: h.char_idx.min(h_len) };
        if (a_idx, a.char_idx) <= (h_idx, h.char_idx) {
            Some((a_idx, a, h_idx, h))
        } else {
            Some((h_idx, h, a_idx, a))
        }
    }

    fn selection_visible_bbox(&self, start_idx: usize, start_pos: TextPos, end_idx: usize, end_pos: TextPos) -> Option<Rect> {
        let mut bbox = Rect::NOTHING;
        for (i, region) in self.regions.iter().enumerate().take(end_idx + 1).skip(start_idx) {
            let char_len = region.galley.text().chars().count();
            let lo = if i == start_idx { start_pos.char_idx.min(char_len) } else { 0 };
            let hi = if i == end_idx { end_pos.char_idx.min(char_len) } else { char_len };
            if lo < hi {
                for r in selection_row_rects(region.galley_pos, &region.galley, lo, hi) {
                    let clipped = r.intersect(self.viewport_rect);
                    if clipped.is_positive() {
                        bbox = bbox.union(clipped);
                    }
                }
            }
        }
        bbox.is_positive().then_some(bbox)
    }

    fn is_entire_message_selected(&self, message: MessageKey, start_idx: usize, start_pos: TextPos, end_idx: usize, end_pos: TextPos) -> bool {
        let Some((first_i, last_i)) = self.message_region_bounds(message) else {
            return false;
        };
        let last_len = self.regions[last_i].galley.text().chars().count();
        start_idx <= first_i && start_pos.char_idx == 0 && end_idx >= last_i && end_pos.char_idx >= last_len
    }

    fn select_all_in_message(&mut self, message: MessageKey) {
        if let Some((first_i, last_i)) = self.message_region_bounds(message) {
            let last_len = self.regions[last_i].galley.text().chars().count();
            self.anchor = Some(TextPos { region: self.regions[first_i].id, char_idx: 0 });
            self.head = Some(TextPos { region: self.regions[last_i].id, char_idx: last_len });
        }
    }

    fn message_region_bounds(&self, message: MessageKey) -> Option<(usize, usize)> {
        let mut first = None;
        let mut last = None;
        for (i, r) in self.regions.iter().enumerate() {
            if r.message == message && !r.galley.text().is_empty() {
                first.get_or_insert(i);
                last = Some(i);
            }
        }
        Some((first?, last?))
    }

    /// Extracts the plain text currently covered by the selection across all spanned regions.
    pub fn selected_text(&self) -> String {
        let Some((start_idx, start_pos, end_idx, end_pos)) = self.ordered_endpoints() else {
            return String::new();
        };
        let mut out = String::new();
        for (i, region) in self.regions.iter().enumerate().take(end_idx + 1).skip(start_idx) {
            let text = region.galley.text();
            let char_len = text.chars().count();
            let lo = if i == start_idx { start_pos.char_idx.min(char_len) } else { 0 };
            let hi = if i == end_idx { end_pos.char_idx.min(char_len) } else { char_len };
            if lo < hi {
                let slice = slice_chars(text, lo, hi);
                if !slice.is_empty() {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str(slice);
                }
            }
        }
        out
    }
}

fn is_touch_mode(ui: &Ui) -> bool {
    cfg!(target_os = "android") || ui.input(|i| i.has_touch_screen())
}

/// Computes the start and end character indices of the word/token at `char_idx`.
pub fn word_bounds_at(text: &str, char_idx: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return (0, 0);
    }
    let idx = char_idx.min(chars.len() - 1);
    let kind = char_class(chars[idx]);
    // If tapped on whitespace, try adjacent non-whitespace word first.
    let anchor = if kind == 0 {
        if idx > 0 && char_class(chars[idx - 1]) != 0 {
            idx - 1
        } else if idx + 1 < chars.len() && char_class(chars[idx + 1]) != 0 {
            idx + 1
        } else {
            idx
        }
    } else {
        idx
    };
    let anchor_kind = char_class(chars[anchor]);
    let mut start = anchor;
    while start > 0 && char_class(chars[start - 1]) == anchor_kind {
        start -= 1;
    }
    let mut end = anchor + 1;
    while end < chars.len() && char_class(chars[end]) == anchor_kind {
        end += 1;
    }
    (start, end)
}

fn char_class(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_alphanumeric() || matches!(c, '_' | '-' | '\'' | '/' | '.') {
        1
    } else {
        2
    }
}

/// Returns the UTF-8 substring covering character range `[start..end]`.
pub fn slice_chars(text: &str, start: usize, end: usize) -> &str {
    if start >= end {
        return "";
    }
    let mut byte_start = text.len();
    let mut byte_end = text.len();
    for (ci, (bi, _)) in text.char_indices().enumerate() {
        if ci == start {
            byte_start = bi;
        }
        if ci == end {
            byte_end = bi;
            break;
        }
    }
    if byte_start > byte_end { "" } else { &text[byte_start..byte_end] }
}

fn nearest_text_pos(regions: &[RegionSnapshot], pos: Pos2) -> Option<TextPos> {
    if regions.is_empty() {
        return None;
    }
    // Prefer exact hit; otherwise pick the region closest vertically, breaking ties horizontally.
    let mut best_idx = 0;
    let mut best_score = (f32::INFINITY, f32::INFINITY);
    for (i, r) in regions.iter().enumerate() {
        if r.galley.text().is_empty() {
            continue;
        }
        let dy = if pos.y < r.rect.top() {
            r.rect.top() - pos.y
        } else if pos.y > r.rect.bottom() {
            pos.y - r.rect.bottom()
        } else {
            0.0
        };
        let dx = if pos.x < r.rect.left() {
            r.rect.left() - pos.x
        } else if pos.x > r.rect.right() {
            pos.x - r.rect.right()
        } else {
            0.0
        };
        let score = (dy, dx);
        if score < best_score {
            best_score = score;
            best_idx = i;
        }
    }
    let region = &regions[best_idx];
    let char_len = region.galley.text().chars().count();
    let c = region.galley.cursor_from_pos(pos - region.galley_pos).index.0.min(char_len);
    Some(TextPos { region: region.id, char_idx: c })
}

fn caret_screen_rect(region: &RegionSnapshot, char_idx: usize) -> Rect {
    let char_len = region.galley.text().chars().count();
    let r = region.galley.pos_from_cursor(CCursor::new(char_idx.min(char_len)));
    r.translate(region.galley_pos.to_vec2())
}

fn selection_row_rects(galley_pos: Pos2, galley: &Galley, start_idx: usize, end_idx: usize) -> Vec<Rect> {
    if start_idx >= end_idx || galley.rows.is_empty() {
        return Vec::new();
    }
    let min = galley.layout_from_cursor(CCursor::new(start_idx));
    let max = galley.layout_from_cursor(CCursor::new(end_idx));
    let mut rects = Vec::with_capacity(max.row.saturating_sub(min.row) + 1);
    for ri in min.row..=max.row {
        let Some(placed) = galley.rows.get(ri) else { break };
        let left = if ri == min.row { placed.x_offset(min.column) } else { 0.0 };
        let right = if ri == max.row {
            placed.x_offset(max.column)
        } else {
            placed.size.x + if placed.ends_with_newline { 5.0 } else { 0.0 }
        };
        if right > left {
            let r = Rect::from_min_max(
                pos2(galley_pos.x + placed.pos.x + left, galley_pos.y + placed.pos.y),
                pos2(galley_pos.x + placed.pos.x + right, galley_pos.y + placed.pos.y + placed.size.y),
            );
            rects.push(r);
        }
    }
    rects
}

fn paint_selection_highlight(
    painter: &egui::Painter,
    pal: &Palette,
    galley_pos: Pos2,
    galley: &Galley,
    start_idx: usize,
    end_idx: usize,
    on_accent_bg: bool,
) {
    let fill = if on_accent_bg {
        // High-contrast frost tint on saturated gradient user bubbles.
        Color32::from_white_alpha(86)
    } else if pal.light {
        theme::fade(pal.agent[1], 0.28)
    } else {
        theme::fade(pal.agent[1], 0.36)
    };
    for rect in selection_row_rects(galley_pos, galley, start_idx, end_idx) {
        painter.rect_filled(rect.expand2(vec2(1.0, 0.5)), 4.0, fill);
    }
}

/// Paints a caret stem + Android-style teardrop selection handle below `caret`.
fn paint_handle(painter: &egui::Painter, caret: Rect, role: HandleRole, pal: &Palette, on_accent: bool, active: bool) {
    let fill = if on_accent { Color32::WHITE } else { pal.agent[0] };
    let border = if on_accent {
        theme::fade(pal.agent[2], 0.75)
    } else if pal.light {
        Color32::WHITE
    } else {
        Color32::from_white_alpha(200)
    };
    let stem_w = if active { 2.5 } else { 2.0 };
    let stem = Rect::from_min_max(
        pos2(caret.left() - stem_w * 0.5, caret.top()),
        pos2(caret.left() + stem_w * 0.5, caret.bottom() + 2.0),
    );
    painter.rect_filled(stem, 1.0, fill);

    // Teardrop: circle centered below & slightly outward from the caret tip, with a pointed corner touching `tip`.
    let tip = pos2(caret.left(), caret.bottom() + 1.0);
    let r = if active { HANDLE_RADIUS * 1.12 } else { HANDLE_RADIUS };
    let sign = match role {
        HandleRole::Start => -1.0,
        HandleRole::End => 1.0,
    };
    let center = pos2(tip.x + sign * r * 0.72, tip.y + r * 0.92);
    // Subtle drop shadow
    painter.circle_filled(center + vec2(0.0, 2.0), r + 1.0, Color32::from_black_alpha(70));

    // Build teardrop polygon (tip + circular arc around the bulb).
    let mut pts = Vec::with_capacity(22);
    pts.push(tip);
    // Angle from center to tip.
    let to_tip = (tip - center).angle();
    let start_ang = to_tip + 0.65;
    let sweep = std::f32::consts::TAU - 1.30;
    let steps = 18;
    for i in 0..=steps {
        let a = start_ang + sweep * (i as f32 / steps as f32);
        pts.push(pos2(center.x + a.cos() * r, center.y + a.sin() * r));
    }
    painter.add(PathShape::convex_polygon(pts, fill, Stroke::new(1.5, border)));
}

fn compute_toolbar_pos(sel_bbox: Rect, viewport: Rect, bar_w: f32, bar_h: f32) -> Pos2 {
    let margin = 8.0;
    let x = (sel_bbox.center().x - bar_w * 0.5)
        .clamp(viewport.left() + margin, (viewport.right() - bar_w - margin).max(viewport.left() + margin));
    let above_y = sel_bbox.top() - bar_h - 10.0;
    let below_y = sel_bbox.bottom() + 34.0;
    let y = if above_y >= viewport.top() + margin {
        above_y
    } else if below_y + bar_h <= viewport.bottom() - margin {
        below_y
    } else {
        viewport.top() + margin
    };
    pos2(x, y)
}

fn toolbar_divider(ui: &mut Ui, pal: &Palette) {
    let (r, _) = ui.allocate_exact_size(vec2(1.0, 18.0), Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, pal.border));
}

fn toolbar_button(ui: &mut Ui, pal: &Palette, icon: Option<Icon>, label: Option<&str>, primary: bool) -> Response {
    let fg = if primary { pal.ink } else if label.is_some() { pal.text } else { pal.text_muted };
    let galley = label.map(|t| TextStyle::web(Family::Sans, Weight::W600, TEXT_XS).galley(ui, t, fg));
    let icon_w = if icon.is_some() { 14.0 } else { 0.0 };
    let gap = if icon.is_some() && galley.is_some() { 5.0 } else { 0.0 };
    let text_w = galley.as_ref().map_or(0.0, |g| g.size().x);
    let pad_x = if label.is_some() { 10.0 } else { 7.0 };
    let w = pad_x * 2.0 + icon_w + gap + text_w;
    let h = 28.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if resp.hovered() || resp.is_pointer_button_down_on() {
        let bg = if primary { pal.soft() } else { pal.surface_hover };
        ui.painter().rect_filled(rect, h * 0.5, bg);
    }
    let mut x = rect.left() + pad_x;
    if let Some(ic) = icon {
        paint_icon(ui.painter(), ic, pos2(x + icon_w * 0.5, rect.center().y), 14.0, fg);
        x += icon_w + gap;
    }
    if let Some(g) = galley {
        ui.painter().galley(pos2(x, rect.center().y - g.size().y * 0.5), g, fg);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_bounds_selects_word_or_adjacent_word_from_space() {
        let s = "hello world! foo_bar/baz.rs";
        assert_eq!(slice_chars(s, word_bounds_at(s, 1).0, word_bounds_at(s, 1).1), "hello");
        // Space at index 5 falls back to adjacent word "hello".
        assert_eq!(slice_chars(s, word_bounds_at(s, 5).0, word_bounds_at(s, 5).1), "hello");
        // Path/identifier stays together.
        let (a, b) = word_bounds_at(s, 16);
        assert_eq!(slice_chars(s, a, b), "foo_bar/baz.rs");
    }

    #[test]
    fn slice_chars_handles_unicode_and_bounds() {
        let s = "héllo 🌍 world";
        assert_eq!(slice_chars(s, 0, 5), "héllo");
        assert_eq!(slice_chars(s, 6, 7), "🌍");
        assert_eq!(slice_chars(s, 8, 99), "world");
        assert_eq!(slice_chars(s, 5, 5), "");
    }

    #[test]
    fn toolbar_positions_above_or_falls_back_below_or_clamps() {
        let vp = Rect::from_min_max(pos2(0.0, 50.0), pos2(400.0, 700.0));
        // Plenty of room above -> placed above selection.
        let p = compute_toolbar_pos(Rect::from_min_max(pos2(120.0, 200.0), pos2(260.0, 230.0)), vp, 160.0, 36.0);
        assert_eq!(p.y, 200.0 - 36.0 - 10.0);
        // Too close to top -> falls back below handles.
        let p2 = compute_toolbar_pos(Rect::from_min_max(pos2(120.0, 60.0), pos2(260.0, 90.0)), vp, 160.0, 36.0);
        assert_eq!(p2.y, 90.0 + 34.0);
        // Clamped horizontally inside viewport.
        let p3 = compute_toolbar_pos(Rect::from_min_max(pos2(360.0, 200.0), pos2(395.0, 230.0)), vp, 160.0, 36.0);
        assert!(p3.x <= 400.0 - 160.0 - 8.0 + 0.01);
    }

    #[test]
    fn multi_region_selection_extracts_ordered_text_and_select_all_scopes_message() {
        let ctx = egui::Context::default();
        let mut sel = ChatSelection::default();
        let vp = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 600.0));
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            sel.begin_frame(vp);
            let job = |t: &str| LayoutJob::simple(t.to_owned(), egui::FontId::proportional(14.0), Color32::WHITE, 300.0);
            let g1 = ui.fonts_mut(|f| f.layout_job(job("First paragraph")));
            let g2 = ui.fonts_mut(|f| f.layout_job(job("Second paragraph")));
            let g3 = ui.fonts_mut(|f| f.layout_job(job("Other bubble")));
            sel.regions.push(RegionSnapshot {
                id: Id::unique("r1"),
                message: MessageKey::Sent(0),
                galley_pos: pos2(10.0, 10.0),
                rect: Rect::from_min_size(pos2(10.0, 10.0), g1.size()),
                galley: g1,
                on_accent_bg: false,
            });
            sel.regions.push(RegionSnapshot {
                id: Id::unique("r2"),
                message: MessageKey::Sent(0),
                galley_pos: pos2(10.0, 40.0),
                rect: Rect::from_min_size(pos2(10.0, 40.0), g2.size()),
                galley: g2,
                on_accent_bg: false,
            });
            sel.regions.push(RegionSnapshot {
                id: Id::unique("r3"),
                message: MessageKey::Sent(1),
                galley_pos: pos2(10.0, 80.0),
                rect: Rect::from_min_size(pos2(10.0, 80.0), g3.size()),
                galley: g3,
                on_accent_bg: true,
            });
            for (i, r) in sel.regions.iter().enumerate() {
                sel.region_order.insert(r.id, i);
            }
            // Reverse endpoints (anchor after head) still extract in reading order.
            sel.anchor = Some(TextPos { region: Id::unique("r2"), char_idx: 6 });
            sel.head = Some(TextPos { region: Id::unique("r1"), char_idx: 6 });
            assert_eq!(sel.selected_text(), "paragraph\nSecond");

            // Select all scopes to Sent(0) only, not Sent(1).
            sel.select_all_in_message(MessageKey::Sent(0));
            assert_eq!(sel.selected_text(), "First paragraph\nSecond paragraph");
        });
        out.textures_delta.clear();
    }
}
