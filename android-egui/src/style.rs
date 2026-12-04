//! The web UI's look in egui: shared widgets (chips, buttons, pills, cards, field boxes) styled
//! like `web/src/styles.css`, on top of the shared foundation:
//! - [`crate::theme`]: every `theme.css` token for the current theme ([`Palette`] = `Theme`,
//!   resolved each frame from the backdrop's animated tokens), gradients + painters;
//! - [`crate::fonts`]: Inter / Space Grotesk / JetBrains Mono by CSS family + weight;
//! - [`crate::icons`]: the web's SVG icons ([`Icon`], [`paint_icon`], [`paint_orbit_mark`]).
//!
//! The `TEXT`, `SURFACE`, ... constants are the Orbit (dark) values, kept for older call sites;
//! new code reads the [`Palette`] fields (`pal.text`, `pal.surface`, ...) so light themes work.
//!
//! Moves into `core/orbit-ui` with P2.

use crate::theme::Gradient;
use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};

pub use crate::icons::{Icon, paint_icon, paint_orbit_mark};
pub use crate::theme::lerp;

/// The full resolved token set (`theme.css`) for this frame. See [`crate::theme::Theme`].
pub type Palette = crate::theme::Theme;

// --- theme.css (Orbit / dark) constants, for code not yet reading the Palette ---
/// `--text` (dark)
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xeb, 0xff);
/// `--text-secondary` (dark)
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xbc, 0xc4, 0xe4);
/// `--text-muted` (dark)
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x90, 0x99, 0xc0);
/// `--success` (dark)
pub const SUCCESS: Color32 = Color32::from_rgb(0x5a, 0xd0, 0x8a);
/// `--info` (dark)
pub const INFO: Color32 = Color32::from_rgb(0x36, 0xbd, 0xd8);
/// `--danger` (dark)
pub const DANGER: Color32 = Color32::from_rgb(0xef, 0x7b, 0x6b);
/// `--warning` (dark)
pub const WARNING: Color32 = Color32::from_rgb(0xf0, 0xb5, 0x4a);
/// `--on-fill`
pub const ON_FILL: Color32 = Color32::WHITE;

/// `rgba(150, 165, 255, a)`: the bluish glass whites of `--surface*` and `--border`.
const fn haze(a: f32) -> Color32 {
    crate::theme::rgba(150, 165, 255, a)
}
/// `--surface` (dark)
pub const SURFACE: Color32 = haze(0.055);
/// `--surface-raised` (dark)
pub const SURFACE_RAISED: Color32 = haze(0.1);
/// `--border` (dark)
pub const BORDER: Color32 = haze(0.14);
/// `--border-strong` (dark)
pub const BORDER_STRONG: Color32 = haze(0.28);

/// `color-mix(in srgb, c p%, transparent)`.
pub fn alpha(c: Color32, a: f32) -> Color32 {
    crate::theme::fade(c, a)
}

impl crate::theme::Theme {
    /// `--glass` (older method name).
    pub fn glass(&self) -> Color32 {
        self.glass
    }
}

/// A rounded rectangle filled with `linear-gradient(120deg, a, b)` (`--fill-grad`,
/// `--agent-grad`), exact and anti-aliased. For other angles/stops use
/// [`crate::theme::gradient_rect`] with a [`Gradient`].
pub fn gradient_rect(painter: &egui::Painter, rect: Rect, radius: f32, a: Color32, b: Color32) {
    crate::theme::gradient_rect(painter, rect, radius, &Gradient::even(120.0, &[a, b]));
}

/// Text laid out on one line, for custom widgets (Inter 400; see [`crate::fonts::TextStyle`]
/// for other families, weights and letter-spacing).
pub fn galley(ui: &Ui, text: &str, size: f32, colour: Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat { font_id: FontId::proportional(size), color: colour, ..Default::default() },
    );
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.max_width = f32::INFINITY;
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Paints a galley; `strong` draws it twice, 0.35 pt apart (faux bold for galleys laid out in a
/// regular face; prefer a real weight via [`crate::fonts`]).
pub fn paint_text(painter: &egui::Painter, pos: Pos2, g: std::sync::Arc<egui::Galley>, colour: Color32, strong: bool) {
    if strong {
        painter.galley(pos + vec2(0.35, 0.0), g.clone(), colour);
    }
    painter.galley(pos, g, colour);
}

/// The empty chat's larger planet scene, based on the web OrbitScene colours and tracks.
pub fn paint_agent_scene(painter: &egui::Painter, center: Pos2, size: f32, pal: &Palette, agent: orbit_proto::Backend) {
    let claude = agent == orbit_proto::Backend::Claude;
    let codex = agent == orbit_proto::Backend::Codex;
    let (light, mid, dark) = if claude {
        (Color32::from_rgb(255, 224, 154), Color32::from_rgb(240, 149, 82), Color32::from_rgb(94, 29, 82))
    } else {
        (lerp(pal.agent[0], Color32::WHITE, 0.46), pal.agent[1], lerp(pal.agent[2], Color32::BLACK, 0.55))
    };
    let ellipse = |rx: f32, ry: f32, angle: f32, start: f32, length: f32| -> Vec<Pos2> {
        let (s, c) = angle.to_radians().sin_cos();
        (0..=64).map(|i| {
            let (y, x) = (start + length * i as f32 / 64.0).to_radians().sin_cos();
            center + size * vec2(c * x * rx - s * y * ry, s * x * rx + c * y * ry)
        }).collect()
    };
    for i in 0..12 {
        painter.circle_filled(center, size * (0.32 - i as f32 * 0.010), alpha(mid, 0.012));
    }
    painter.add(Shape::line(ellipse(0.48, 0.16, 16.0, 0.0, 360.0), Stroke::new(1.0, alpha(mid, 0.30))));
    painter.add(Shape::line(ellipse(0.37, 0.13, -25.0, 0.0, 360.0), Stroke::new(1.0, alpha(light, 0.36))));
    if claude || codex {
        painter.add(Shape::line(ellipse(0.33, 0.14, 27.0, 0.0, 360.0), Stroke::new(1.0, alpha(pal.agent[2], 0.30))));
    }
    let sphere = size * 0.20;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(center, lerp(light, mid, 0.46));
    const STEPS: u32 = 48;
    for ring in 1..=12 {
        let r = ring as f32 / 12.0;
        for i in 0..STEPS {
            let angle = i as f32 * std::f32::consts::TAU / STEPS as f32;
            let (y, x) = angle.sin_cos();
            let q = vec2(x, y) * r;
            let depth = (1.0 - r * r).max(0.0).sqrt();
            let illumination = (-q.x * 0.50 - q.y * 0.62 + depth * 0.60).clamp(0.0, 1.0);
            let stripe = (q.y * 23.0 - q.x * 10.0).sin() * 0.11;
            let colour = lerp(lerp(dark, mid, illumination), light, (illumination * illumination + stripe).clamp(0.0, 1.0));
            mesh.colored_vertex(center + q * sphere, colour);
            let outer = 1 + (ring - 1) * STEPS;
            let next = (i + 1) % STEPS;
            if ring == 1 {
                mesh.add_triangle(0, outer + i, outer + next);
            } else {
                mesh.add_triangle(outer - STEPS + i, outer + i, outer + next);
                mesh.add_triangle(outer - STEPS + i, outer + next, outer - STEPS + next);
            }
        }
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(ellipse(0.37, 0.13, -25.0, 0.0, 180.0), Stroke::new(1.0, alpha(light, 0.62))));
    for (offset, radius, colour) in [(vec2(0.05, 0.23), 0.041, light), (vec2(-0.16, 0.22), 0.032, pal.agent[2])] {
        let moon = center + size * offset;
        painter.circle_filled(moon, size * radius * 1.45, alpha(colour, 0.22));
        painter.circle_filled(moon, size * radius, lerp(colour, dark, 0.30));
        painter.circle_filled(moon - size * vec2(0.007, 0.008), size * radius * 0.52, lerp(colour, Color32::WHITE, 0.38));
    }
}

/// A pill chip (`.chip`): optional icon or dot, text, tinted background and border.
pub struct Chip<'a> {
    pub icon: Option<Icon>,
    pub dot: Option<(Color32, Color32)>,
    pub text: &'a str,
    pub fg: Color32,
    pub bg: Color32,
    pub border: Color32,
    pub max_width: f32,
}

impl Chip<'_> {
    pub fn show(self, ui: &mut Ui) -> Response {
        let (pad, gap) = (8.0, 4.0);
        let lead = if self.icon.is_some() { 11.0 + gap } else if self.dot.is_some() { 8.0 + gap } else { 0.0 };
        let g = crate::fonts::TextStyle::web(crate::fonts::Family::Sans, crate::fonts::Weight::W600, crate::theme::TEXT_XS)
            .galley(ui, self.text, self.fg);
        let h = (g.size().y + 6.0).max(22.0);
        let width = (pad * 2.0 + lead + g.size().x).min(self.max_width).max(24.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(width, h), Sense::click());
        let painter = ui.painter_at(rect.expand(1.0));
        let tint = if resp.is_pointer_button_down_on() { 1.15 } else { 1.0 };
        painter.rect(rect, h / 2.0, self.bg.gamma_multiply(tint), Stroke::new(1.0, self.border), egui::StrokeKind::Inside);
        let mut x = rect.left() + pad;
        if let Some(icon) = self.icon {
            paint_icon(&painter, icon, pos2(x + 5.5, rect.center().y), 11.0, self.fg);
            x += lead;
        } else if let Some((a, b)) = self.dot {
            let c = pos2(x + 4.0, rect.center().y);
            painter.circle_filled(c, 5.5, alpha(b, 0.25));
            gradient_rect(&painter, Rect::from_center_size(c, Vec2::splat(8.0)), 4.0, a, b);
            x += lead;
        }
        let clip = Rect::from_min_max(pos2(x, rect.top()), pos2((rect.right() - pad).max(x), rect.bottom()));
        painter.with_clip_rect(clip).galley(pos2(x, rect.center().y - g.size().y / 2.0), g, self.fg);
        resp
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// `.btn-primary`: fill gradient, white text.
    Primary,
    /// `.btn-secondary`: raised surface, border.
    Secondary,
    /// `.btn-ghost`: text only.
    Ghost,
    /// `.btn-danger`.
    Danger,
}

/// A button like the web's `.btn-* .btn-sm` (36 pt tall, 12 pt text). `None` width = fit.
pub fn button(ui: &mut Ui, kind: ButtonKind, icon: Option<Icon>, text: &str, pal: &Palette, enabled: bool) -> Response {
    let fg = match kind {
        ButtonKind::Primary => pal.on_fill,
        ButtonKind::Secondary => pal.text,
        ButtonKind::Ghost => pal.text_secondary,
        ButtonKind::Danger => pal.danger,
    };
    let g = galley(ui, text, 12.5, fg);
    let lead = if icon.is_some() { 14.0 + 6.0 } else { 0.0 };
    let size = vec2(24.0 + lead + g.size().x, 36.0);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let pressed = enabled && resp.is_pointer_button_down_on();
    let rect_draw = if pressed { rect.shrink2(rect.size() * 0.02) } else { rect };
    let painter = ui.painter();
    let opacity = if enabled { 1.0 } else { 0.42 };
    let r = 10.0;
    match kind {
        ButtonKind::Primary => {
            if enabled {
                painter.rect_filled(rect_draw.translate(vec2(0.0, 3.0)).expand(2.0), r + 2.0, alpha(pal.agent[1], 0.18));
            }
            crate::theme::gradient_rect(painter, rect_draw, r, &pal.fill_grad.gamma_multiply(opacity));
        }
        ButtonKind::Secondary => {
            painter.rect(rect_draw, r, pal.surface_raised.gamma_multiply(opacity), Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
        }
        ButtonKind::Ghost => {
            if pressed {
                painter.rect_filled(rect_draw, r, pal.surface_raised);
            }
        }
        ButtonKind::Danger => {
            painter.rect(rect_draw, r, alpha(pal.danger, 0.15), Stroke::new(1.0, alpha(pal.danger, 0.4)), egui::StrokeKind::Inside);
        }
    }
    let mut x = rect.left() + 12.0;
    let fg = fg.gamma_multiply(opacity);
    if let Some(icon) = icon {
        paint_icon(painter, icon, pos2(x + 7.0, rect.center().y), 14.0, fg);
        x += lead;
    }
    paint_text(painter, pos2(x, rect.center().y - g.size().y / 2.0), g, fg, kind != ButtonKind::Ghost);
    resp
}

/// A selectable pill (`.peer-pill-btn`, `.seg-active` when selected).
pub fn pill(ui: &mut Ui, text: &str, icon: Option<Icon>, selected: bool, pal: &Palette) -> Response {
    let fg = if selected { pal.on_fill } else { pal.text_secondary };
    let g = galley(ui, text, 12.0, fg);
    let lead = if icon.is_some() { 12.0 + 6.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(24.0 + lead + g.size().x, 34.0), Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect.translate(vec2(0.0, 2.0)).expand(1.5), 18.0, alpha(pal.agent[1], 0.2));
        crate::theme::gradient_rect(painter, rect, 17.0, &pal.fill_grad);
    } else {
        painter.rect(rect, 17.0, pal.surface, Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    }
    let mut x = rect.left() + 12.0;
    if let Some(icon) = icon {
        paint_icon(painter, icon, pos2(x + 6.0, rect.center().y), 12.0, fg);
        x += lead;
    }
    paint_text(painter, pos2(x, rect.center().y - g.size().y / 2.0), g, fg, true);
    resp
}

/// A card (`.sync-section` / `.banner`): glass, border, 14 pt corners. `tint` adds the
/// web's coloured wash (danger for errors).
pub fn card<R>(ui: &mut Ui, pal: &Palette, tint: Option<Color32>, add: impl FnOnce(&mut Ui) -> R) -> R {
    let slot = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let rect = inner.response.rect;
    let border = tint.map_or(pal.border, |t| alpha(t, 0.4));
    let mut shapes = vec![Shape::rect_filled(rect, CornerRadius::same(14), pal.glass)];
    if let Some(t) = tint {
        // linear-gradient(120deg, tint at 20 %, transparent 70%)
        let wash = Gradient::new(120.0, &[(0.0, alpha(t, 0.2)), (0.7, Color32::TRANSPARENT), (1.0, Color32::TRANSPARENT)]);
        shapes.push(crate::theme::gradient_rect_shape(ui.painter(), rect, 14.0, &wash));
    }
    shapes.push(Shape::rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0, border), egui::StrokeKind::Inside));
    ui.painter().set(slot, Shape::Vec(shapes));
    inner.inner
}

/// The rounded box a native text field sits in (`.text-input`: `--surface`, 1 px `--border`,
/// 8 pt corners; focused: `--agent-2` border + 3 px `--agent-soft` ring). The field itself is
/// transparent.
pub fn field_box<R>(ui: &mut Ui, focused: bool, pal: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    let slot = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let rect = inner.response.rect;
    let mut shapes = Vec::new();
    if focused {
        // box-shadow: 0 0 0 3px var(--agent-soft) (outside the box only)
        let ring = egui::Shadow { offset: [0, 0], blur: 0, spread: 3, color: pal.agent_soft };
        shapes.push(ring.as_shape(rect, CornerRadius::same(8)).into());
    }
    shapes.push(Shape::rect_filled(rect, CornerRadius::same(8), pal.surface));
    shapes.push(Shape::rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, if focused { pal.agent[1] } else { pal.border }), egui::StrokeKind::Inside));
    ui.painter().set(slot, Shape::Vec(shapes));
    inner.inner
}

/// `.field-label` (12 pt, 600, `--text-secondary` of the palette installed by
/// [`apply_visuals`]).
pub fn field_label(ui: &mut Ui, text: &str) {
    let colour = current(ui.ctx()).map_or(TEXT_SECONDARY, |p| p.text_secondary);
    ui.label(egui::RichText::new(text).font(crate::fonts::sans(crate::fonts::Weight::W600, 12.0)).color(colour));
}

/// Installs the web fonts (Inter / Space Grotesk / JetBrains Mono, Noto Emoji fallback) in the
/// default (Orbit) font mode; `fonts::set_mode` switches to System later.
pub fn install_fonts(ctx: &egui::Context) {
    crate::fonts::install(ctx, crate::settings::FontMode::Default);
}

fn palette_id() -> egui::Id {
    egui::Id::unique("orbit-palette")
}

/// The palette [`apply_visuals`] installed this frame (for helpers that get no `&Palette`).
pub fn current(ctx: &egui::Context) -> Option<Palette> {
    ctx.data(|d| d.get_temp::<Palette>(palette_id()))
}

/// Applies the frame's resolved [`Palette`] to `egui::Visuals` so standard widgets
/// (collapsing headers, scrollbars, buttons, hyperlinks, selection, text edits) follow
/// agent/link/theme transitions every frame, and stores it for [`current`]. `light` picks
/// egui's light base visuals (pass `settings.theme.is_light()`, = `pal.light`).
pub fn apply_visuals(ctx: &egui::Context, pal: &Palette, light: bool) {
    let mut v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.override_text_color = Some(pal.text);
    v.weak_text_color = Some(pal.text_muted);
    v.hyperlink_color = pal.ink;
    v.selection.bg_fill = alpha(pal.agent[1], if light { 0.24 } else { 0.32 });
    v.selection.stroke = Stroke::new(1.0, pal.agent[0]);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text);
    v.widgets.inactive.bg_fill = pal.surface_raised;
    v.widgets.inactive.weak_bg_fill = pal.surface;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text_secondary);
    v.widgets.hovered.bg_fill = pal.agent_soft;
    v.widgets.hovered.weak_bg_fill = pal.agent_soft;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.agent_line);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.text);
    v.widgets.active.bg_fill = pal.fill[1];
    v.widgets.active.weak_bg_fill = pal.fill[0];
    v.widgets.active.bg_stroke = Stroke::new(1.0, pal.agent[0]);
    v.widgets.active.fg_stroke = Stroke::new(1.0, pal.on_fill);
    v.faint_bg_color = pal.surface;
    v.extreme_bg_color = pal.surface;
    v.code_bg_color = pal.code_bg;
    v.warn_fg_color = pal.warning;
    v.error_fg_color = pal.danger;
    v.window_fill = pal.glass;
    v.window_stroke = Stroke::new(1.0, pal.border);
    v.panel_fill = Color32::TRANSPARENT;
    v.popup_shadow = egui::Shadow::NONE;
    ctx.set_visuals(v);
    ctx.data_mut(|d| d.insert_temp(palette_id(), *pal));
}

/// Warning-tinted glass notice card displayed above the main tabs (keep-running & compat notices).
pub(crate) fn warning_notice_card(
    ui: &mut Ui,
    pal: &Palette,
    title: &str,
    body: &str,
    actions: impl FnOnce(&mut Ui),
) {
    let width = (ui.available_width() - 24.0).clamp(180.0, 820.0);
    let side = ((ui.available_width() - width) * 0.5).max(12.0).round() as i8;
    egui::Frame::new()
        .inner_margin(egui::Margin { left: side, right: side, top: 8, bottom: 0 })
        .show(ui, |ui| {
            egui::Frame::new()
                .fill(crate::theme::mix(pal.warning, 0.14, pal.glass))
                .stroke(Stroke::new(1.0, crate::theme::mix(pal.warning, 0.40, pal.border)))
                .corner_radius(crate::theme::RADIUS_MD as u8)
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width((width - 32.0).max(140.0));
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    ui.horizontal(|ui| {
                        let (icon, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        paint_icon(ui.painter(), Icon::Alert, icon.center(), 16.0, pal.warning);
                        ui.label(
                            crate::fonts::TextStyle::web(
                                crate::fonts::Family::Display,
                                crate::fonts::Weight::W700,
                                crate::theme::TEXT_SM,
                            )
                            .rich(title)
                            .color(pal.text),
                        );
                    });
                    ui.label(
                        crate::fonts::TextStyle::web(
                            crate::fonts::Family::Sans,
                            crate::fonts::Weight::W400,
                            crate::theme::TEXT_XS,
                        )
                        .line_height(1.45)
                        .rich(body)
                        .color(pal.text_secondary),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        actions(ui);
                    });
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backdrop::Agent;
    use crate::settings::{CustomPalette, ThemeMode};

    #[test]
    fn apply_visuals_tracks_animated_palette() {
        let ctx = egui::Context::default();
        let pal = Palette::of(ThemeMode::Dark, Agent::Claude, &CustomPalette::default());
        apply_visuals(&ctx, &pal, false);
        let dark = ctx.global_style().visuals.clone();
        assert_eq!(dark.hyperlink_color, pal.ink);
        assert_eq!(dark.widgets.active.bg_fill, pal.fill[1]);
        assert_eq!(current(&ctx), Some(pal));
        let light_pal = Palette::of(ThemeMode::Light, Agent::Claude, &CustomPalette::default());
        apply_visuals(&ctx, &light_pal, true);
        let light = ctx.global_style().visuals.clone();
        assert!(!light.dark_mode);
        assert_eq!(light.hyperlink_color, light_pal.ink);
        assert_eq!(light.override_text_color, Some(crate::theme::hex(0x161a33)));
    }

    #[test]
    fn noto_emoji_font_resolves_emoji_glyphs() {
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        let mut out = ctx.run_pass(egui::RawInput::default(), |ctx| {
            let galley = ctx.fonts_mut(|f| f.layout_no_wrap("🚀 🔥 😀".into(), FontId::proportional(16.0), TEXT));
            assert!(galley.size().x > 30.0, "emoji glyphs should have non-zero width");
            let glyphs = galley.rows.first().map(|r| r.glyphs.len()).unwrap_or(0);
            assert!(glyphs >= 3);
            for g in &galley.rows[0].glyphs {
                if g.chr != ' ' {
                    assert!(g.uv_rect.size.x > 0.0 && g.uv_rect.size.y > 0.0, "missing glyph for {:?}", g.chr);
                }
            }
        });
        out.textures_delta.clear();
    }
}
