//! Selection treatments shared by file rows, source lines and terminal cells.

use crate::{fx::Fx, style::Palette, theme::{self, Gradient, fade}};
use egui::{Color32, Rect, Stroke, StrokeKind, pos2, vec2};

/// Paints the active row, with a shimmer and focus halo in Full effects mode.
/// Uses active theme + agent colours; Full mode animates a subtle orbital shimmer + cursor halo,
/// Fast mode draws a crisp static tinted band with left accent rail.
pub(crate) fn paint_selected_line(painter: &egui::Painter, rect: Rect, cursor_x: f32, pal: &Palette, fx: Fx) {
    let radius = 6.0;
    let a0 = pal.agent[0];
    let a1 = pal.agent[1];
    let a2 = pal.agent[2];

    if fx.full() {
        // 1. Base agent-tinted horizontal aura band
        let base_grad = Gradient::new(90.0, &[(0.0, fade(a0, 0.16)), (0.45, fade(a1, 0.08)), (1.0, fade(a2, 0.03))]);
        theme::gradient_rect(painter, rect, radius, &base_grad);

        // 2. Animated orbital shimmer sweep gliding across the prompt band (5.5s cycle)
        let phase = ((fx.time as f32) / 5.5).fract();
        let sweep_w = (rect.width() * 0.42).clamp(64.0, 220.0);
        let sweep_cx = rect.left() - sweep_w * 0.3 + phase * (rect.width() + sweep_w * 0.6);
        let sweep = Rect::from_center_size(pos2(sweep_cx, rect.center().y), vec2(sweep_w, rect.height())).intersect(rect);
        if sweep.width() > 2.0 {
            let shimmer = Gradient::new(
                90.0,
                &[(0.0, Color32::TRANSPARENT), (0.5, fade(a2, 0.13)), (1.0, Color32::TRANSPARENT)],
            );
            theme::gradient_rect(painter, sweep, radius, &shimmer);
        }

        // 3. Soft cursor-tracking halo centered under the editable cursor position
        let halo_w = 56.0;
        let halo_cx = rect.center().x + (cursor_x.clamp(rect.left(), rect.right()) - rect.center().x) * 0.72;
        let halo = Rect::from_center_size(pos2(halo_cx, rect.center().y), vec2(halo_w, rect.height())).intersect(rect);
        if halo.width() > 2.0 {
            let halo_grad = Gradient::new(
                90.0,
                &[(0.0, Color32::TRANSPARENT), (0.5, fade(a0, 0.18)), (1.0, Color32::TRANSPARENT)],
            );
            theme::gradient_rect(painter, halo, radius, &halo_grad);
        }

        // 4. Subtle top & bottom luminous hairline
        let pulse = 0.72 + 0.28 * ((fx.time as f32) * 2.1).sin();
        let top_line = Rect::from_min_size(pos2(rect.left() + 6.0, rect.top()), vec2((rect.width() - 12.0).max(0.0), 1.0));
        let bot_line = Rect::from_min_size(pos2(rect.left() + 6.0, rect.bottom() - 1.0), vec2((rect.width() - 12.0).max(0.0), 1.0));
        let edge_grad = Gradient::new(
            90.0,
            &[(0.0, fade(a0, 0.34 * pulse)), (0.55, fade(a1, 0.20 * pulse)), (1.0, Color32::TRANSPARENT)],
        );
        theme::gradient_rect(painter, top_line, 0.0, &edge_grad);
        theme::gradient_rect(painter, bot_line, 0.0, &edge_grad);
    } else {
        // Fast mode: crisp static tinted band + hairline border, zero animation cost.
        painter.rect(rect, radius, fade(a0, 0.11), Stroke::new(1.0, fade(a1, 0.22)), StrokeKind::Inside);
    }

    // Left accent rail marks the selected row in both effects modes.
    let rail = Rect::from_min_size(pos2(rect.left() + 1.0, rect.top() + 3.0), vec2(2.5, (rect.height() - 6.0).max(4.0)));
    let rail_grad = Gradient::new(180.0, &[(0.0, a0), (1.0, a1)]);
    theme::gradient_rect(painter, rail, 1.25, &rail_grad);
}

/// Subtle static tint for previously active rows.
pub(crate) fn paint_inactive_line(painter: &egui::Painter, rect: Rect, pal: &Palette) {
    let a0 = pal.agent[0];
    let a1 = pal.agent[1];
    painter.rect(rect, 6.0, fade(a0, 0.10), Stroke::new(1.0, fade(a1, 0.19)), StrokeKind::Inside);
    let rail = Rect::from_min_size(pos2(rect.left() + 1.0, rect.top() + 3.0), vec2(2.0, (rect.height() - 6.0).max(4.0)));
    painter.rect_filled(rail, 1.0, fade(a0, 0.55));
}

/// A short, thin slice of the circle centred on the leading accent rail.
pub(crate) fn paint_leading_arc(painter: &egui::Painter, rect: Rect, color: Color32) {
    let center = pos2(rect.left() + 2.25, rect.center().y);
    let radius = (rect.height() * 0.5 + 3.0).clamp(12.0, 24.0);
    let points = (0..=8)
        .map(|step| {
            let angle = (-82.0_f32 + step as f32 * 3.5).to_radians();
            center + radius * vec2(angle.cos(), angle.sin())
        })
        .collect();
    painter.add(egui::Shape::line(points, Stroke::new(1.0, color)));
}
