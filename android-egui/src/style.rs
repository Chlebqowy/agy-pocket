//! The web UI's look in egui: Orbit (dark) theme tokens from `web/src/theme.css` and the few
//! widgets the native screens share (chips, buttons, pills, cards, painted icons), styled
//! like `web/src/styles.css`. Agent colours come from the [`Palette`] taken off the backdrop
//! each frame, so everything follows the colour springs.
//!
//! Moves into `core/orbit-ui` with P2.

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};

// --- theme.css (Orbit / dark) ---
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xeb, 0xff);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xbc, 0xc4, 0xe4);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x90, 0x99, 0xc0);
pub const SUCCESS: Color32 = Color32::from_rgb(0x5a, 0xd0, 0x8a);
pub const INFO: Color32 = Color32::from_rgb(0x36, 0xbd, 0xd8);
pub const DANGER: Color32 = Color32::from_rgb(0xef, 0x7b, 0x6b);
pub const ON_FILL: Color32 = Color32::WHITE;

/// `rgba(150, 165, 255, a)`: the bluish glass whites of `--surface*` and `--border`.
const fn haze(a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied_const(150, 165, 255, (a * 255.0) as u8)
}
pub const SURFACE: Color32 = haze(0.055);
pub const SURFACE_RAISED: Color32 = haze(0.1);
pub const BORDER: Color32 = haze(0.14);
pub const BORDER_STRONG: Color32 = haze(0.24);

/// `color-mix(in srgb, c p%, transparent)`.
pub fn alpha(c: Color32, a: f32) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The agent-dependent tokens for this frame (`--agent-*`, `--fill-*`, `--bg-*`).
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub agent: [Color32; 3],
    pub ink: Color32,
    pub fill: [Color32; 3],
    pub bg: [Color32; 3],
}

impl Palette {
    /// From the ten `fx::TOKENS` values in order.
    pub fn from_tokens(t: impl Fn(usize) -> Color32) -> Self {
        Self { agent: [t(0), t(1), t(2)], ink: t(3), fill: [t(4), t(5), t(6)], bg: [t(7), t(8), t(9)] }
    }
    /// `--glass`: bg-1 at 70 %.
    pub fn glass(&self) -> Color32 {
        alpha(self.bg[0], 0.7)
    }
    /// `--agent-soft`.
    pub fn soft(&self) -> Color32 {
        alpha(self.agent[1], 0.16)
    }
    /// `--agent-line`.
    pub fn line(&self) -> Color32 {
        alpha(self.agent[1], 0.45)
    }
}

/// A convex rounded rectangle filled with a left-to-right gradient (`linear-gradient(120deg,
/// a, b)` is close enough at control sizes). The solid underlay gives the anti-aliased edge.
pub fn gradient_rect(painter: &egui::Painter, rect: Rect, radius: f32, a: Color32, b: Color32) {
    painter.rect_filled(rect, radius, lerp(a, b, 0.5));
    let inner = rect.shrink(0.6);
    let r = radius.min(inner.height() / 2.0).min(inner.width() / 2.0).max(0.0);
    let pts = rounded_points(inner, r);
    let mut mesh = egui::Mesh::default();
    let colour = |p: Pos2| lerp(a, b, ((p.x - inner.left()) / inner.width().max(1.0)).clamp(0.0, 1.0));
    mesh.colored_vertex(inner.center(), colour(inner.center()));
    for p in &pts {
        mesh.colored_vertex(*p, colour(*p));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

fn rounded_points(rect: Rect, r: f32) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(40);
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    for (c, start) in corners {
        for k in 0..=8 {
            let a = (start + k as f32 * 90.0 / 8.0).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    pts
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let (a, b) = (a.to_srgba_unmultiplied(), b.to_srgba_unmultiplied());
    let m = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(m(0), m(1), m(2), m(3))
}

/// Text laid out on one line, for custom widgets.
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

/// Paints a galley; `strong` draws it twice, 0.35 pt apart (faux bold: egui's default font has
/// no bold face, the web uses Inter / Space Grotesk at 600-700).
pub fn paint_text(painter: &egui::Painter, pos: Pos2, g: std::sync::Arc<egui::Galley>, colour: Color32, strong: bool) {
    if strong {
        painter.galley(pos + vec2(0.35, 0.0), g.clone(), colour);
    }
    painter.galley(pos, g, colour);
}

/// Small painted icons (the web's SVG icons, 24-unit grid scaled to `size`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Phone,
    Laptop,
    Menu,
    Alert,
    Refresh,
    Plus,
    Close,
    Pencil,
    Trash,
    Check,
    Folder,
    Code,
    Terminal,
    Settings,
    Eye,
    EyeOff,
    Send,
    Stop,
    Slash,
    Bolt,
    Shield,
    Spark,
}

pub fn paint_icon(painter: &egui::Painter, icon: Icon, center: Pos2, size: f32, colour: Color32) {
    let u = size / 24.0;
    let p = |x: f32, y: f32| center + vec2((x - 12.0) * u, (y - 12.0) * u);
    let stroke = Stroke::new((1.9 * u).max(1.0), colour);
    match icon {
        Icon::Phone => {
            painter.rect_stroke(Rect::from_min_max(p(7.0, 2.5), p(17.0, 21.5)), 2.5 * u, stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(11.0, 18.0), p(13.0, 18.0)], stroke);
        }
        Icon::Laptop => {
            painter.rect_stroke(Rect::from_min_max(p(4.5, 5.0), p(19.5, 15.5)), 1.5 * u, stroke, egui::StrokeKind::Middle);
            painter.line_segment([p(2.5, 19.0), p(21.5, 19.0)], stroke);
        }
        Icon::Menu => {
            for y in [6.0, 12.0, 18.0] {
                painter.line_segment([p(4.0, y), p(20.0, y)], stroke);
            }
        }
        Icon::Alert => {
            painter.circle_stroke(p(12.0, 12.0), 9.0 * u, stroke);
            painter.line_segment([p(12.0, 7.5), p(12.0, 13.0)], stroke);
            painter.circle_filled(p(12.0, 16.5), 1.2 * u, colour);
        }
        Icon::Refresh => {
            let pts: Vec<Pos2> = (0..=20)
                .map(|k| {
                    let a = (-60.0 + k as f32 * 290.0 / 20.0).to_radians();
                    p(12.0 + 7.5 * a.cos(), 12.0 + 7.5 * a.sin())
                })
                .collect();
            let end = pts[0];
            painter.add(Shape::line(pts, stroke));
            painter.line_segment([end, end + vec2(0.0, -4.0 * u)], stroke);
            painter.line_segment([end, end + vec2(-4.0 * u, 0.0)], stroke);
        }
        Icon::Plus => {
            painter.line_segment([p(12.0, 5.0), p(12.0, 19.0)], stroke);
            painter.line_segment([p(5.0, 12.0), p(19.0, 12.0)], stroke);
        }
        Icon::Close => {
            painter.line_segment([p(6.0, 6.0), p(18.0, 18.0)], stroke);
            painter.line_segment([p(18.0, 6.0), p(6.0, 18.0)], stroke);
        }
        Icon::Pencil => {
            painter.add(Shape::closed_line(vec![p(4.0, 20.0), p(5.0, 15.0), p(16.0, 4.0), p(20.0, 8.0), p(9.0, 19.0)], stroke));
            painter.line_segment([p(13.0, 7.0), p(17.0, 11.0)], stroke);
        }
        Icon::Trash => {
            painter.line_segment([p(4.0, 6.0), p(20.0, 6.0)], stroke);
            painter.add(Shape::line(vec![p(9.0, 6.0), p(9.0, 3.0), p(15.0, 3.0), p(15.0, 6.0)], stroke));
            painter.add(Shape::line(vec![p(6.0, 6.0), p(7.0, 21.0), p(17.0, 21.0), p(18.0, 6.0)], stroke));
            for x in [10.0, 14.0] {
                painter.line_segment([p(x, 10.0), p(x, 17.0)], stroke);
            }
        }
        Icon::Check => {
            painter.add(Shape::line(vec![p(4.0, 12.0), p(9.0, 17.0), p(20.0, 6.0)], stroke));
        }
        Icon::Folder => {
            painter.add(Shape::closed_line(vec![p(3.0, 5.0), p(9.0, 5.0), p(11.0, 8.0), p(21.0, 8.0), p(21.0, 19.0), p(3.0, 19.0)], stroke));
        }
        Icon::Code => {
            painter.add(Shape::line(vec![p(9.0, 7.0), p(4.0, 12.0), p(9.0, 17.0)], stroke));
            painter.add(Shape::line(vec![p(15.0, 7.0), p(20.0, 12.0), p(15.0, 17.0)], stroke));
        }
        Icon::Terminal => {
            painter.add(Shape::line(vec![p(4.0, 6.0), p(11.0, 12.0), p(4.0, 18.0)], stroke));
            painter.line_segment([p(14.0, 18.0), p(21.0, 18.0)], stroke);
        }
        Icon::Settings => {
            let teeth = (0..32).map(|i| {
                let angle = i as f32 * std::f32::consts::TAU / 32.0;
                let r = if matches!(i % 4, 1 | 2) { 10.0 } else { 8.0 };
                p(12.0 + r * angle.cos(), 12.0 + r * angle.sin())
            }).collect();
            painter.add(Shape::closed_line(teeth, stroke));
            painter.circle_stroke(center, 3.5 * u, stroke);
        }
        Icon::Eye | Icon::EyeOff => {
            painter.add(Shape::closed_line(vec![p(2.0, 12.0), p(7.0, 7.0), p(12.0, 5.5), p(17.0, 7.0), p(22.0, 12.0), p(17.0, 17.0), p(12.0, 18.5), p(7.0, 17.0)], stroke));
            painter.circle_stroke(center, 3.0 * u, stroke);
            if icon == Icon::EyeOff {
                painter.line_segment([p(3.0, 3.0), p(21.0, 21.0)], stroke);
            }
        }
        Icon::Send => {
            painter.add(Shape::closed_line(vec![p(3.0, 11.0), p(21.0, 3.0), p(13.0, 21.0), p(11.0, 13.0)], stroke));
            painter.line_segment([p(11.0, 13.0), p(21.0, 3.0)], stroke);
        }
        Icon::Stop => {
            painter.rect_filled(Rect::from_min_max(p(6.0, 6.0), p(18.0, 18.0)), 2.5 * u, colour);
        }
        Icon::Slash => {
            painter.line_segment([p(16.0, 4.0), p(8.0, 20.0)], stroke);
        }
        Icon::Bolt => {
            painter.add(Shape::closed_line(vec![p(13.0, 2.5), p(5.0, 13.5), p(11.5, 13.5), p(10.5, 21.5), p(19.0, 10.5), p(12.5, 10.5)], stroke));
        }
        Icon::Shield => {
            painter.add(Shape::closed_line(vec![p(12.0, 3.0), p(20.0, 6.0), p(19.0, 14.0), p(12.0, 21.0), p(5.0, 14.0), p(4.0, 6.0)], stroke));
        }
        Icon::Spark => {
            painter.add(Shape::closed_line(vec![p(12.0, 2.5), p(14.5, 9.5), p(21.5, 12.0), p(14.5, 14.5), p(12.0, 21.5), p(9.5, 14.5), p(2.5, 12.0), p(9.5, 9.5)], stroke));
        }
    }
}

/// The Orbit mark (`OrbitMark` in `Icons.tsx`): gradient planet, tilted ring, a moon.
pub fn paint_orbit_mark(painter: &egui::Painter, center: Pos2, size: f32, pal: &Palette) {
    let u = size / 32.0;
    let at = |x: f32, y: f32| center + vec2((x - 16.0) * u, (y - 16.0) * u);
    // planet: radial-ish gradient fan from agent-1 (top left) to agent-3 (bottom right)
    let r = 7.5 * u;
    let c = at(16.0, 16.0);
    painter.circle_filled(c + vec2(0.0, 2.0 * u), r * 1.6, alpha(pal.agent[1], 0.16)); // drop-shadow glow
    painter.circle_filled(c, r, lerp(pal.agent[0], pal.agent[2], 0.5));
    let mut mesh = egui::Mesh::default();
    let col = |p: Pos2| lerp(pal.agent[0], pal.agent[2], (((p.x - c.x) + (p.y - c.y)) / (4.0 * r) + 0.5).clamp(0.0, 1.0));
    mesh.colored_vertex(c, col(c));
    let n = 32u32;
    for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        let q = c + vec2(a.cos(), a.sin()) * (r - 0.5);
        mesh.colored_vertex(q, col(q));
    }
    for k in 0..n {
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
    // ring: ellipse rx 14 ry 5 rotated -24 degrees, gradient along x
    let rot = (-24.0f32).to_radians();
    let pts: Vec<(Pos2, Color32)> = (0..=48)
        .map(|k| {
            let a = k as f32 / 48.0 * std::f32::consts::TAU;
            let (x, y) = (14.0 * a.cos(), 5.0 * a.sin());
            let q = vec2(x * rot.cos() - y * rot.sin(), x * rot.sin() + y * rot.cos());
            let t = (x + 14.0) / 28.0;
            let colour = if t < 0.5 { lerp(alpha(pal.agent[0], 0.2), pal.agent[1], t * 2.0) } else { lerp(pal.agent[1], alpha(pal.agent[2], 0.9), (t - 0.5) * 2.0) };
            (c + q * u, colour)
        })
        .collect();
    for w in pts.windows(2) {
        painter.line_segment([w[0].0, w[1].0], Stroke::new(2.0 * u, w[0].1));
    }
    painter.circle_filled(at(27.2, 9.8), 1.8 * u, TEXT);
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
        let (size, pad, gap) = (12.0, 8.0, 4.0);
        let lead = if self.icon.is_some() { 11.0 + gap } else if self.dot.is_some() { 8.0 + gap } else { 0.0 };
        let g = galley(ui, self.text, size, self.fg);
        let width = (pad * 2.0 + lead + g.size().x).min(self.max_width);
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 22.0), Sense::click());
        let painter = ui.painter_at(rect.expand(1.0));
        let tint = if resp.is_pointer_button_down_on() { 1.15 } else { 1.0 };
        painter.rect(rect, 11.0, self.bg.gamma_multiply(tint), Stroke::new(1.0, self.border), egui::StrokeKind::Inside);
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
        let clip = Rect::from_min_max(pos2(x, rect.top()), pos2(rect.right() - pad, rect.bottom()));
        paint_text(&painter.with_clip_rect(clip), pos2(x, rect.center().y - g.size().y / 2.0), g, self.fg, true);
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
        ButtonKind::Primary => ON_FILL,
        ButtonKind::Secondary => TEXT,
        ButtonKind::Ghost => TEXT_SECONDARY,
        ButtonKind::Danger => DANGER,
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
            gradient_rect(painter, rect_draw, r, pal.fill[0].gamma_multiply(opacity), pal.fill[1].gamma_multiply(opacity));
        }
        ButtonKind::Secondary => {
            painter.rect(rect_draw, r, SURFACE_RAISED.gamma_multiply(opacity), Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
        }
        ButtonKind::Ghost => {
            if pressed {
                painter.rect_filled(rect_draw, r, SURFACE_RAISED);
            }
        }
        ButtonKind::Danger => {
            painter.rect(rect_draw, r, alpha(DANGER, 0.15), Stroke::new(1.0, alpha(DANGER, 0.4)), egui::StrokeKind::Inside);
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
    let fg = if selected { ON_FILL } else { TEXT_SECONDARY };
    let g = galley(ui, text, 12.0, fg);
    let lead = if icon.is_some() { 12.0 + 6.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(24.0 + lead + g.size().x, 34.0), Sense::click());
    let painter = ui.painter();
    if selected {
        painter.rect_filled(rect.translate(vec2(0.0, 2.0)).expand(1.5), 18.0, alpha(pal.agent[1], 0.2));
        gradient_rect(painter, rect, 17.0, pal.fill[0], pal.fill[1]);
    } else {
        painter.rect(rect, 17.0, SURFACE, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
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
    let border = tint.map_or(BORDER, |t| alpha(t, 0.4));
    let mut shapes = vec![Shape::rect_filled(rect, CornerRadius::same(14), pal.glass())];
    if let Some(t) = tint {
        // linear-gradient(120deg, tint 20%, transparent 70%)
        let mut mesh = egui::Mesh::default();
        let (a, b) = (alpha(t, 0.2), Color32::TRANSPARENT);
        let inner_r = rect.shrink(1.0);
        mesh.colored_vertex(inner_r.left_top(), a);
        mesh.colored_vertex(pos2(inner_r.left() + inner_r.width() * 0.7, inner_r.top()), b);
        mesh.colored_vertex(pos2(inner_r.left() + inner_r.width() * 0.45, inner_r.bottom()), b);
        mesh.colored_vertex(inner_r.left_bottom(), lerp(a, b, 0.5));
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        shapes.push(Shape::mesh(mesh));
    }
    shapes.push(Shape::rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0, border), egui::StrokeKind::Inside));
    ui.painter().set(slot, Shape::Vec(shapes));
    inner.inner
}

/// The dark rounded box a native text field sits in (`.text-input`; the field is transparent).
pub fn field_box<R>(ui: &mut Ui, focused: bool, pal: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    let slot = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let rect = inner.response.rect;
    let mut shapes = Vec::new();
    if focused {
        shapes.push(Shape::rect_filled(rect.expand(3.0), CornerRadius::same(11), pal.soft()));
    }
    shapes.push(Shape::rect_filled(rect, CornerRadius::same(8), Color32::from_black_alpha(90)));
    shapes.push(Shape::rect_filled(rect, CornerRadius::same(8), SURFACE));
    shapes.push(Shape::rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, if focused { pal.agent[1] } else { BORDER }), egui::StrokeKind::Inside));
    ui.painter().set(slot, Shape::Vec(shapes));
    inner.inner
}

/// `.field-label`.
pub fn field_label(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(12.0).color(TEXT_SECONDARY).strong());
}

/// Installs bundled fallback fonts, including Noto Emoji (SIL OFL 1.1) so emojis typed in
/// native Android text fields render inline across every egui label and chat message (PLAN E1).
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "noto_emoji".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/NotoEmoji.ttf")).into(),
    );
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        family.push("noto_emoji".to_owned());
    }
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        family.push("noto_emoji".to_owned());
    }
    ctx.set_fonts(fonts);
}

/// Applies the frame's animated [`Palette`] to `egui::Visuals` so standard widgets
/// (collapsing headers, scrollbars, buttons, hyperlinks, selection) follow agent/link/theme
/// transitions smoothly every frame.
pub fn apply_visuals(ctx: &egui::Context, pal: &Palette, light: bool) {
    let mut v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.override_text_color = Some(if light { Color32::from_rgb(0x16, 0x1a, 0x33) } else { TEXT });
    v.hyperlink_color = pal.ink;
    v.selection.bg_fill = alpha(pal.agent[1], if light { 0.24 } else { 0.32 });
    v.selection.stroke = Stroke::new(1.0, pal.agent[0]);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, if light { Color32::from_rgba_unmultiplied(40, 50, 110, 34) } else { BORDER });
    v.widgets.inactive.bg_fill = if light { Color32::from_rgba_unmultiplied(255, 255, 255, 170) } else { SURFACE_RAISED };
    v.widgets.inactive.weak_bg_fill = if light { Color32::from_rgba_unmultiplied(255, 255, 255, 140) } else { SURFACE };
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, if light { Color32::from_rgba_unmultiplied(40, 50, 110, 42) } else { BORDER });
    v.widgets.hovered.bg_fill = pal.soft();
    v.widgets.hovered.weak_bg_fill = pal.soft();
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.line());
    v.widgets.active.bg_fill = pal.fill[1];
    v.widgets.active.weak_bg_fill = pal.fill[0];
    v.widgets.active.bg_stroke = Stroke::new(1.0, pal.agent[0]);
    v.window_fill = pal.glass();
    v.panel_fill = Color32::TRANSPARENT;
    v.popup_shadow = egui::Shadow::NONE;
    ctx.set_visuals(v);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_visuals_tracks_animated_palette() {
        let ctx = egui::Context::default();
        let pal = Palette {
            agent: [Color32::from_rgb(0xf0, 0xa3, 0x5e), Color32::from_rgb(0xed, 0x76, 0x65), Color32::from_rgb(0xd1, 0x79, 0xca)],
            ink: Color32::from_rgb(0xf6, 0xa9, 0x8f),
            fill: [Color32::from_rgb(0xad, 0x53, 0x26), Color32::from_rgb(0xb6, 0x3d, 0x4e), Color32::from_rgb(0x94, 0x3d, 0x96)],
            bg: [Color32::from_rgb(0x2c, 0x0f, 0x33), Color32::from_rgb(0x3d, 0x10, 0x24), Color32::from_rgb(0x1d, 0x13, 0x46)],
        };
        apply_visuals(&ctx, &pal, false);
        let dark = ctx.global_style().visuals.clone();
        assert_eq!(dark.hyperlink_color, pal.ink);
        assert_eq!(dark.widgets.active.bg_fill, pal.fill[1]);
        apply_visuals(&ctx, &pal, true);
        let light = ctx.global_style().visuals.clone();
        assert!(!light.dark_mode);
        assert_eq!(light.hyperlink_color, pal.ink);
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
