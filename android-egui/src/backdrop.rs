//! Naron's mobile backdrop, ported from the web UI (not Sol's desktop sky):
//! - nebula: `naron_core::fx::render_nebula` into a small texture (one texel per 8 points, like
//!   `web/src/fx.ts`), scaled up by the GPU with linear filtering;
//! - starfield: the eight dots of `.app-shell::before` (`web/src/styles.css`), tiled 340x420,
//!   each a `radial-gradient(Npx Npx, white a, transparent 60%)` cone; opacity .8, .22 in Black
//!   Hole, hidden in Starlight (`[data-theme='light'] .app-shell::before`);
//! - orbit arc: the faint ellipse of `.app-shell::after`, rotated -24 degrees (agent-2 26%, 18% in
//!   Black Hole).
//!
//! [`Backdrop::frost`] hands the nebula texture to `crate::fx::glass` for its `backdrop-filter` look.
//!
//! Colours come from the agent palette (`theme.css` tokens) through one
//! `naron_core::fx::Transition`: agent and Phone/PC link changes spring in OKLCH, retargetable
//! mid-flight with no cooldown. The nebula texture is re-rendered only while the springs move.

use crate::Effects;
use crate::fx as efx;
use crate::look::{AccentPreset, SkyStyle};
use crate::settings::{CustomPalette, ThemeMode};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureOptions, pos2, vec2};
use naron_core::color::Rgb;
use naron_core::fx::{self, NebulaPalette, Transition};

/// Which agent's colours are shown (`<html data-agent>` in the web UI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Agy,
    Claude,
    Codex,
    Kimi,
    Local,
}

/// What the app is connected to (`<html data-link>`): shifts every agent hue except Local's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Phone,
    Pc,
    PeerPhone,
}

/// The ten `fx::TOKENS` for an agent in the Naron (dark) theme, from `web/src/theme.css`.
pub fn agent_tokens(agent: Agent) -> [&'static str; 10] {
    match agent {
        //            agent-1    agent-2    agent-3    agent-ink  fill-1     fill-2     fill-3     bg-1       bg-2       bg-3
        Agent::Agy => [
            "#36bdd8", "#2887ed", "#6b5cff", "#7fd6ee", "#17739f", "#1f5fcc", "#5240d6", "#0c1a3e",
            "#07303f", "#221358",
        ],
        Agent::Claude => [
            "#f0a35e", "#ed7665", "#d179ca", "#f6a98f", "#ad5326", "#b63d4e", "#943d96", "#2c0f33",
            "#3d1024", "#1d1346",
        ],
        Agent::Codex => [
            "#c084fc", "#d946ef", "#f43f5e", "#e879f9", "#7e22ce", "#a21caf", "#be123c", "#261044",
            "#3e0f35", "#1b1036",
        ],
        Agent::Kimi => [
            "#fde047", "#eab308", "#f97316", "#fef3c7", "#a16207", "#ca8a04", "#c2410c", "#292005",
            "#352507", "#3b1f0a",
        ],
        Agent::Local => [
            "#5eead4", "#10b981", "#0ea5e9", "#6ee7b7", "#0f766e", "#0d8a61", "#0369a1", "#062c2a",
            "#08263f", "#10204a",
        ],
    }
}

/// Theme-aware 10 `fx::TOKENS` for an agent, matching `web/src/theme.css`.
pub fn theme_tokens(theme: ThemeMode, agent: Agent, custom: &CustomPalette) -> [String; 10] {
    theme_tokens_with_accent(theme, agent, custom, AccentPreset::Theme)
}

pub fn theme_tokens_with_accent(
    theme: ThemeMode,
    agent: Agent,
    custom: &CustomPalette,
    accent: AccentPreset,
) -> [String; 10] {
    // one source of truth: theme.rs resolves theme.css (incl. Custom mixes and quick accent presets)
    crate::theme::base_tokens_with_accent(theme, agent, custom, accent)
        .map(|c| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()))
}

fn theme_glow(theme: ThemeMode) -> [f32; 3] {
    match theme {
        ThemeMode::Dark => [0.44, 0.34, 0.24],
        ThemeMode::BlackHole => [0.0, 0.0, 0.0],
        ThemeMode::Light => [0.30, 0.22, 0.16],
        ThemeMode::LightColor => [0.48, 0.38, 0.28],
        ThemeMode::Slate => [0.16, 0.11, 0.08],
        ThemeMode::Laptop => [0.0; 3],
        ThemeMode::Custom => [0.24, 0.18, 0.12],
    }
}

/// `--link-hue` / `--link-sat` (`styles.css`): Local is never shifted.
pub fn link_shift(agent: Agent, link: Link) -> (f32, f32) {
    match (agent, link) {
        (Agent::Local, _) | (_, Link::Phone) => (0.0, 1.0),
        (_, Link::Pc) => (36.0, 1.14),
        (_, Link::PeerPhone) => (-34.0, 1.14),
    }
}

// Let bridge changes read as a distinct color transition in the drawer.
const LINK_OMEGA: f32 = 7.0;

/// One nebula texel per this many points (the nebula is all soft gradients).
const SCALE: f32 = 8.0;
/// Starfield dots: (x %, y %, size px, alpha) inside one 340x420 tile.
const STARS: [(f32, f32, f32, f32); 8] = [
    (0.12, 0.18, 1.0, 0.7),
    (0.68, 0.09, 1.0, 0.55),
    (0.84, 0.34, 1.5, 0.6),
    (0.31, 0.47, 1.0, 0.4),
    (0.52, 0.73, 1.0, 0.5),
    (0.07, 0.82, 1.5, 0.45),
    (0.91, 0.88, 1.0, 0.5),
    (0.44, 0.26, 1.0, 0.35),
];
const STAR_TILE: egui::Vec2 = vec2(340.0, 420.0);

/// `.app-shell::before` opacity per theme (0 = hidden).
fn star_opacity(theme: ThemeMode) -> f32 {
    match theme {
        ThemeMode::Light | ThemeMode::Laptop => 0.0,
        ThemeMode::BlackHole => 0.22,
        _ => 0.8,
    }
}

pub struct Backdrop {
    tr: Transition,
    agent: Agent,
    link: Link,
    theme: ThemeMode,
    custom: CustomPalette,
    accent: AccentPreset,
    sky: SkyStyle,
    flat: bool,
    /// Colours follow the active agent (user setting; off = the theme's base palette for all).
    follow_agent: bool,
    /// The theme's base palette, shown when colours don't follow the agent (Naron: agy's
    /// blues; Aurora: Local's greens; see PLAN A7).
    base_agent: Agent,
    texture: Option<TextureHandle>,
    /// The screen rect the nebula was last painted over (for [`Self::frost`]).
    painted: Rect,
    /// Texture size in texels the last render used, and whether the palette changed since.
    tex_size: [usize; 2],
    dirty: bool,
    buf: Vec<u8>,
}

impl Backdrop {
    pub fn new(agent: Agent, link: Link) -> Self {
        let mut tr = Transition::new(fx::TOKENS.len());
        let (h, s) = link_shift(agent, link);
        tr.set_targets(&agent_tokens(agent), h, s, true);
        Self {
            tr,
            agent,
            link,
            theme: ThemeMode::Dark,
            custom: CustomPalette::default(),
            accent: AccentPreset::Theme,
            sky: SkyStyle::Theme,
            flat: false,
            follow_agent: true,
            base_agent: Agent::Agy,
            texture: None,
            painted: Rect::NOTHING,
            tex_size: [0, 0],
            dirty: true,
            buf: Vec::new(),
        }
    }

    /// The agent whose palette is shown: the active one, or the theme's base when the colours
    /// don't follow the agent.
    fn colour_agent(&self) -> Agent {
        if self.follow_agent { self.agent } else { self.base_agent }
    }

    /// Updates the theme and custom palette (and switches the base agent for themes like Aurora
    /// Light whose base is Local). Theme switches snap cleanly like `web/src/App.tsx`.
    pub fn set_theme(&mut self, theme: ThemeMode, custom: &CustomPalette, snap: bool) {
        let base = theme.base_agent();
        if theme != self.theme || *custom != self.custom || base != self.base_agent {
            self.theme = theme;
            self.custom = custom.clone();
            self.base_agent = base;
            self.retarget(snap);
        }
    }

    /// The theme's base palette (used while colours don't follow the agent).
    pub fn set_base_agent(&mut self, base: Agent, snap: bool) {
        if base != self.base_agent {
            let before = self.colour_agent();
            self.base_agent = base;
            if self.colour_agent() != before {
                self.retarget(snap);
            }
        }
    }

    /// Updates the quick accent override (`AccentPreset::Theme` restores normal agent/theme colours).
    pub fn set_accent_preset(&mut self, accent: AccentPreset, snap: bool) {
        if accent != self.accent {
            self.accent = accent;
            self.retarget(snap);
        }
    }

    fn retarget(&mut self, snap: bool) {
        let agent = self.colour_agent();
        // the link shift is by the agent shown, so Local's "never shifted" stays true
        let (h, s) = link_shift(agent, self.link);
        let owned = theme_tokens_with_accent(self.theme, agent, &self.custom, self.accent);
        let refs: [&str; 10] = std::array::from_fn(|i| owned[i].as_str());
        self.tr.set_targets(&refs, h, s, snap);
        self.dirty = true;
    }

    pub fn follow_agent(&self) -> bool {
        self.follow_agent
    }

    /// Whether colours change with the active agent (user setting). `snap` as in [`Self::set`].
    pub fn set_follow_agent(&mut self, follow: bool, snap: bool) {
        if follow != self.follow_agent {
            self.follow_agent = follow;
            self.retarget(snap);
        }
    }

    pub fn agent(&self) -> Agent {
        self.agent
    }
    pub fn link(&self) -> Link {
        self.link
    }

    /// Switch to another agent / link. `snap = false` springs there (Full effects; safe to call
    /// mid-flight, keeps velocity); `snap = true` jumps there instantly (Fast effects: the user
    /// asked for no fade in Fast mode).
    pub fn set(&mut self, agent: Agent, link: Link, snap: bool) {
        if (agent, link) == (self.agent, self.link) {
            return;
        }
        let palette_before = (self.colour_agent(), self.link);
        self.tr.omega = if self.link == link { fx::DEFAULT_OMEGA } else { LINK_OMEGA };
        self.agent = agent;
        self.link = link;
        if (self.colour_agent(), self.link) != palette_before {
            self.retarget(snap);
        }
    }

    /// Current (animated) value of token `i` of `fx::TOKENS`.
    pub fn token(&self, i: usize) -> Color32 {
        self.tr.rgb(i).map(to_color).unwrap_or(Color32::GRAY)
    }

    /// Advances the springs by `dt` seconds; `true` while colours are still moving (the
    /// caller keeps repainting).
    pub fn step(&mut self, dt: f32) -> bool {
        let moving = self.tr.step(dt);
        if moving {
            self.dirty = true;
        }
        moving
    }

    /// Paints nebula, stars and the orbit arc behind everything in `rect`.
    pub fn paint(&mut self, ctx: &egui::Context, painter: &Painter, rect: Rect) {
        self.paint_with_style(ctx, painter, rect, SkyStyle::Theme, Effects::Full, self.token(7));
    }

    /// Paints the backdrop honouring [`SkyStyle`] and [`Effects`].
    pub fn paint_with_style(
        &mut self,
        ctx: &egui::Context,
        painter: &Painter,
        rect: Rect,
        sky: SkyStyle,
        effects: Effects,
        flat_bg: Color32,
    ) {
        if sky != self.sky {
            self.sky = sky;
            self.dirty = true;
        }
        let flat = effects == Effects::None || sky == SkyStyle::Solid;
        self.flat = flat;
        if flat {
            painter.rect_filled(rect, 0.0, flat_bg);
            self.painted = rect;
            return;
        }
        let size = [((rect.width() / SCALE).ceil() as usize).max(1), ((rect.height() / SCALE).ceil() as usize).max(1)];
        if self.dirty || size != self.tex_size || self.texture.is_none() {
            self.render_nebula(ctx, size);
        }
        if let Some(tex) = &self.texture {
            painter.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        self.painted = rect;
        if sky != SkyStyle::Minimal {
            let star_scale = match sky {
                SkyStyle::Vivid => 1.25,
                SkyStyle::Subtle => 0.45,
                _ => 1.0,
            };
            self.paint_stars(painter, rect, star_scale);
            if self.theme != ThemeMode::Laptop || sky == SkyStyle::Vivid {
                let arc_scale = match sky {
                    SkyStyle::Vivid => 1.35,
                    SkyStyle::Subtle => 0.45,
                    _ => 1.0,
                };
                self.paint_orbit(painter, rect, arc_scale);
            }
        }
    }

    /// The nebula as a `backdrop-filter` source for `crate::fx::glass` (after the first [`Self::paint`]).
    pub fn frost(&self) -> Option<efx::Frost> {
        if self.flat {
            return None;
        }
        let tex = self.texture.as_ref()?;
        self.painted.is_positive().then(|| efx::Frost { texture: tex.id(), screen: self.painted, tint: None })
    }

    fn render_nebula(&mut self, ctx: &egui::Context, size: [usize; 2]) {
        let pick = |idx: [usize; 3]| idx.map(|i| self.tr.rgb(i).unwrap_or(Rgb(0.0, 0.0, 0.0)));
        let mult = match self.sky {
            SkyStyle::Vivid => 1.45,
            SkyStyle::Subtle => 0.55,
            SkyStyle::Minimal => 0.35,
            _ => 1.0,
        };
        let glow = theme_glow(self.theme).map(|g| (g * mult).clamp(0.0, 1.0));
        let pal = NebulaPalette { agent: pick(fx::NEBULA_AGENT), bg: pick(fx::NEBULA_BG), glow };
        fx::render_nebula(size[0] as u32, size[1] as u32, &pal, &mut self.buf);
        let image = egui::ColorImage::from_rgba_unmultiplied(size, &self.buf);
        match &mut self.texture {
            Some(t) => t.set(image, TextureOptions::LINEAR),
            None => self.texture = Some(ctx.load_texture("naron-nebula", image, TextureOptions::LINEAR)),
        }
        self.tex_size = size;
        self.dirty = false;
    }

    fn paint_stars(&self, painter: &Painter, rect: Rect, scale: f32) {
        let opacity = (star_opacity(self.theme) * scale).clamp(0.0, 1.0);
        if opacity <= 0.0 {
            return;
        }
        let mut cones = Vec::new();
        let (nx, ny) = ((rect.width() / STAR_TILE.x).ceil() as i32, (rect.height() / STAR_TILE.y).ceil() as i32);
        for ty in 0..ny {
            for tx in 0..nx {
                let origin = rect.min + vec2(tx as f32 * STAR_TILE.x, ty as f32 * STAR_TILE.y);
                for &(x, y, px, a) in &STARS {
                    // radial-gradient(px px at x y, white a, transparent 60%)
                    let centre = origin + vec2(x * STAR_TILE.x, y * STAR_TILE.y);
                    let colour = Color32::from_white_alpha((a * opacity * 255.0).round() as u8);
                    cones.push(efx::Cone { centre, radii: egui::Vec2::splat(px * 0.6), colour });
                }
            }
        }
        efx::fill_cones(painter, &efx::rrect_path(rect, 0.0), &cones);
    }

    fn paint_orbit(&self, painter: &Painter, rect: Rect, scale: f32) {
        // 140vmax x 46vmax ellipse, right edge at -62vmax, top at -14vmax, rotated -24deg
        let vmax = rect.width().max(rect.height()) / 100.0;
        let (rx, ry) = (70.0 * vmax, 23.0 * vmax);
        let centre = pos2(rect.max.x + 62.0 * vmax - rx, rect.min.y - 14.0 * vmax + ry);
        let (s, c) = (-24f32).to_radians().sin_cos();
        let n = 160;
        let pts: Vec<Pos2> = (0..=n)
            .map(|k| {
                let t = k as f32 / n as f32 * std::f32::consts::TAU;
                let (x, y) = (rx * t.cos(), ry * t.sin());
                centre + vec2(x * c - y * s, x * s + y * c)
            })
            .collect();
        let a2 = self.token(1);
        let base_strength = if self.theme == ThemeMode::BlackHole { 0.18 } else { 0.26 };
        let strength = (base_strength * scale).clamp(0.0, 1.0);
        let col = Color32::from_rgba_unmultiplied(a2.r(), a2.g(), a2.b(), (strength * 255.0f32).round() as u8);
        painter.add(Shape::line(pts, Stroke::new(1.0, col)));
    }
}

fn to_color(c: Rgb) -> Color32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(q(c.0), q(c.1), q(c.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_springs_and_settles() {
        let mut b = Backdrop::new(Agent::Agy, Link::Phone);
        let before = b.token(1);
        b.set(Agent::Claude, Link::Pc, false);
        assert!(b.step(1.0 / 60.0), "moving after a switch");
        assert_ne!(b.token(1), before);
        // retarget mid-flight, then it must settle within a few seconds
        b.set(Agent::Codex, Link::Pc, false);
        let mut frames = 0;
        while b.step(1.0 / 60.0) {
            frames += 1;
            assert!(frames < 300, "never settled");
        }
    }

    #[test]
    fn snap_switches_instantly() {
        let mut b = Backdrop::new(Agent::Agy, Link::Phone);
        b.set(Agent::Codex, Link::Phone, true);
        assert!(!b.step(1.0 / 60.0), "nothing left to animate");
        let target = Backdrop::new(Agent::Codex, Link::Phone);
        assert_eq!(b.token(1), target.token(1));
    }

    #[test]
    fn bridge_change_keeps_intermediate_hues_visible() {
        let mut backdrop = Backdrop::new(Agent::Agy, Link::Phone);
        let phone = backdrop.token(1);
        let pc = Backdrop::new(Agent::Agy, Link::Pc).token(1);
        backdrop.set(Agent::Agy, Link::Pc, false);
        for _ in 0..30 {
            backdrop.step(1.0 / 60.0);
        }
        assert_ne!(backdrop.token(1), phone);
        assert_ne!(backdrop.token(1), pc);
    }

    #[test]
    fn colours_can_ignore_the_agent() {
        let mut b = Backdrop::new(Agent::Agy, Link::Phone);
        let agy = b.token(1);
        b.set_follow_agent(false, true);
        b.set(Agent::Claude, Link::Phone, true);
        assert!(!b.step(1.0 / 60.0), "nothing to animate");
        assert_eq!(b.token(1), agy, "still Naron's default palette");
        assert_eq!(b.agent(), Agent::Claude);
        b.set_base_agent(Agent::Local, true); // e.g. the Aurora theme
        assert_eq!(b.token(1), Backdrop::new(Agent::Local, Link::Phone).token(1));
        b.set_follow_agent(true, true);
        assert_eq!(b.token(1), Backdrop::new(Agent::Claude, Link::Phone).token(1));
    }

    #[test]
    fn aurora_light_uses_local_as_base_palette() {
        let mut b = Backdrop::new(Agent::Claude, Link::Phone);
        b.set_follow_agent(false, true);
        b.set_theme(ThemeMode::LightColor, &CustomPalette::default(), true);
        let mut expected = Backdrop::new(Agent::Local, Link::Phone);
        expected.set_theme(ThemeMode::LightColor, &CustomPalette::default(), true);
        assert_eq!(b.token(1), expected.token(1));
    }

    #[test]
    fn custom_theme_mixes_like_theme_css() {
        let t = theme_tokens(ThemeMode::Custom, Agent::Agy, &CustomPalette::default());
        // --bg-2: color-mix(#32303c 84%, #a855f7); --agent-1: color-mix(#a855f7 78%, white)
        assert_eq!(t[8], "#45365a");
        assert_eq!(t[0], "#bb7af9");
        assert_eq!(t[1], "#a855f7");
        // other agents keep their own ramp, but take the custom backdrop
        let c = theme_tokens(ThemeMode::Custom, Agent::Claude, &CustomPalette::default());
        assert_eq!(c[0], "#f0a35e");
        assert_eq!(c[7], "#32303c");
    }

    #[test]
    fn stars_follow_the_theme() {
        assert_eq!(star_opacity(ThemeMode::Light), 0.0);
        assert_eq!(star_opacity(ThemeMode::LightColor), 0.8);
        assert_eq!(star_opacity(ThemeMode::BlackHole), 0.22);
    }

    #[test]
    fn local_is_never_link_shifted() {
        assert_eq!(link_shift(Agent::Local, Link::Pc), (0.0, 1.0));
        assert_ne!(link_shift(Agent::Claude, Link::Pc), (0.0, 1.0));
    }

    #[test]
    fn paints_without_panicking() {
        let mut b = Backdrop::new(Agent::Claude, Link::Phone);
        let ctx = egui::Context::default();
        let mut out = ctx.run_pass(egui::RawInput::default(), |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            b.paint(ctx, &p, Rect::from_min_size(Pos2::ZERO, vec2(412.0, 915.0)));
        });
        out.textures_delta.clear();
        assert_eq!(b.tex_size, [52, 115]);
        assert!(b.frost().is_some());
    }
}
