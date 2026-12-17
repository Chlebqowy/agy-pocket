//! How much vertical room the window has. Every screen asks here instead of checking the
//! orientation itself, so a short split-screen or desktop window gets the same tight layout as a
//! phone in landscape, whatever its width.

use egui::Context;

/// Below this height (points) the window is short: half a split screen, a small desktop window or
/// a phone on its side. Phones held upright are 568 points and taller.
const SHORT_H: f32 = 520.0;
/// With a docked keyboard, less room than this above it only fits the text being written.
const SQUEEZED_H: f32 = 300.0;

/// The window is wider than tall. On Android `content_rect()` is edge to edge (the keyboard is
/// tracked separately), so this and the checks below don't change when the keyboard opens.
pub(crate) fn is_landscape(ctx: &Context) -> bool {
    let r = ctx.content_rect();
    r.width() > r.height()
}

/// Height is scarce: leave out or fold what isn't needed right now.
pub(crate) fn is_short(ctx: &Context) -> bool {
    ctx.content_rect().height() < SHORT_H
}

/// Use single rows, smaller controls and tighter gaps.
pub(crate) fn is_compact(ctx: &Context) -> bool {
    is_landscape(ctx) || is_short(ctx)
}

/// A docked keyboard covers most of a short window.
pub(crate) fn is_squeezed(ctx: &Context) -> bool {
    squeezed(ctx.content_rect().height(), crate::platform::ime_bottom_px() / ctx.pixels_per_point())
}

fn squeezed(window_h: f32, keyboard_h: f32) -> bool {
    window_h < SHORT_H && keyboard_h > 0.0 && keyboard_h < window_h && window_h - keyboard_h < SQUEEZED_H
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Rect, pos2, vec2};

    #[test]
    fn short_windows_are_compact_at_any_width() {
        let classify = |w, h| {
            let ctx = Context::default();
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(w, h))), ..Default::default() };
            let mut classes = (false, false);
            let mut output = ctx.run_ui(raw, |ui| classes = (is_short(ui.ctx()), is_compact(ui.ctx())));
            output.textures_delta.clear();
            classes
        };
        assert_eq!(classify(412.0, 915.0), (false, false), "phone upright");
        assert_eq!(classify(320.0, 568.0), (false, false), "small phone upright");
        assert_eq!(classify(412.0, 430.0), (true, true), "split screen, taller than wide");
        assert_eq!(classify(844.0, 390.0), (true, true), "phone on its side");
        assert_eq!(classify(1280.0, 800.0), (false, true), "desktop window");
    }

    #[test]
    fn only_a_docked_keyboard_squeezes() {
        assert!(!squeezed(430.0, 0.0), "no keyboard");
        assert!(squeezed(430.0, 260.0));
        assert!(!squeezed(915.0, 300.0), "a full-height phone keeps its layout");
        assert!(!squeezed(568.0, 280.0), "so does a small phone upright");
        assert!(!squeezed(200.0, 260.0), "`safe_area` ignores a keyboard taller than the window");
    }
}
