//! Orbit's mobile backdrop, ported from the web UI (not Sol's desktop sky):
//! - nebula: `orbit_core::fx::render_nebula` into a small texture (one texel per 8 points, like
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
//! `orbit_core::fx::Transition`: agent and Phone/PC link changes spring in OKLCH, retargetable
//! mid-flight with no cooldown. The nebula texture is re-rendered only while the springs move.

use crate::fx as efx;
use crate::settings::{CustomPalette, ThemeMode};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureOptions, pos2, vec2};
use orbit_core::color::Rgb;
use orbit_core::fx::{self, NebulaPalette, Transition};

/// Which agent's colours are shown (`<html data-agent>` in the web UI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Agy,
    Claude,
    Codex,
    Local,
}

/// What the app is connected to (`<html data-link>`): shifts every agent hue except Local's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Phone,
    Pc,
    PeerPhone,
}

/// The ten `fx::TOKENS` for an agent in the Orbit (dark) theme, from `web/src/theme.css`.
pub fn agent_tokens(agent: Agent) -> [&'static str; 10] {
    match agent {
        //            agent-1    agent-2    agent-3    agent-ink  fill-1     fill-2     fill-3     bg-1       bg-2       bg-3
        Agent::Agy => ["#36bdd8", "#2887ed", "#6b5cff", "#7fd6ee", "#17739f", "#1f5fcc", "#5240d6", "#0c1a3e", "#07303f", "#221358"],
        Agent::Claude => ["#f0a35e", "#ed7665", "#d179ca", "#f6a98f", "#ad5326", "#b63d4e", "#943d96", "#2c0f33", "#3d1024", "#1d1346"],
        Agent::Codex => ["#c084fc", "#d946ef", "#f43f5e", "#e879f9", "#7e22ce", "#a21caf", "#be123c", "#261044", "#3e0f35", "#1b1036"],
        Agent::Local => ["#5eead4", "#10b981", "#0ea5e9", "#6ee7b7", "#0f766e", "#0d8a61", "#0369a1", "#062c2a", "#08263f", "#10204a"],
    }
}

/// Theme-aware 10 `fx::TOKENS` for an agent, matching `web/src/theme.css`.
pub fn theme_tokens(theme: ThemeMode, agent: Agent, custom: &CustomPalette) -> [String; 10] {
    let mut t: [String; 10] = agent_tokens(agent).map(str::to_owned);
    match theme {
        ThemeMode::Dark => {}
        ThemeMode::BlackHole => {
            t[7] = "#000000".into();
            t[8] = "#000000".into();
            t[9] = "#000000".into();
        }
        ThemeMode::Light => {
            t[3] = match agent {
                Agent::Agy => "#14639e",
                Agent::Claude => "#a8402c",
                Agent::Codex => "#86198f",
                Agent::Local => "#0c6e52",
            }
            .into();
            let bgs = match agent {
                Agent::Agy => ["#ddf1fb", "#e6e7ff", "#f1e3fb"],
                Agent::Claude => ["#ffeedd", "#ffe3ea", "#f1e4fb"],
                Agent::Local => ["#dcf6ec", "#def0fb", "#e8e9ff"],
                Agent::Codex => ["#f1e3ff", "#ffe3f2", "#ffe6e8"],
            };
            t[7] = bgs[0].into();
            t[8] = bgs[1].into();
            t[9] = bgs[2].into();
        }
        ThemeMode::LightColor => {
            t[3] = match agent {
                Agent::Agy => "#0c5d99",
                Agent::Claude => "#9e3522",
                Agent::Codex => "#7d158a",
                Agent::Local => "#08684d",
            }
            .into();
            let bgs = match agent {
                Agent::Agy => ["#b9e6ff", "#c9d4ff", "#e3c9ff"],
                Agent::Claude => ["#ffd8b8", "#ffc7dc", "#e5c9ff"],
                Agent::Local => ["#b8f2dc", "#bde6ff", "#cfd6ff"],
                Agent::Codex => ["#e4c4ff", "#ffc4e4", "#ffd0d6"],
            };
            t[7] = bgs[0].into();
            t[8] = bgs[1].into();
            t[9] = bgs[2].into();
        }
        ThemeMode::Slate => {
            let bgs = match agent {
                Agent::Agy => ["#1c2026", "#20242c", "#242832"],
                Agent::Claude => ["#261f22", "#292125", "#27222b"],
                Agent::Local => ["#1c2423", "#1f2726", "#20262b"],
                Agent::Codex => ["#231e28", "#28202b", "#26202a"],
            };
            t[7] = bgs[0].into();
            t[8] = bgs[1].into();
            t[9] = bgs[2].into();
        }
        ThemeMode::Custom => {
            // `:root[data-theme='custom']` (+ `[data-agent='agy']`) in theme.css
            let pick = |v: &str, d: &str| if orbit_core::color::parse_css(v).is_some() { v.to_owned() } else { d.to_owned() };
            let bg = pick(&custom.bg, "#32303c");
            let surface = pick(&custom.surface, "#423f50");
            let accent = pick(&custom.accent, "#a855f7");
            t[7] = bg.clone();
            t[8] = mix_hex(&bg, 0.84, &accent);
            t[9] = mix_hex(&bg, 0.76, &surface);
            if agent == Agent::Agy {
                t[0] = mix_hex(&accent, 0.78, "#ffffff");
                t[1] = accent.clone();
                t[2] = mix_hex(&accent, 0.64, "#6366f1");
                t[3] = mix_hex(&accent, 0.68, "#ffffff");
                t[4] = mix_hex(&accent, 0.72, "#1e1b2e");
                t[5] = mix_hex(&accent, 0.60, "#312e81");
                t[6] = mix_hex(&accent, 0.52, "#4c1d95");
            }
        }
    }
    t
}

/// `color-mix(in srgb, a p, b)` of two opaque CSS colours, as hex.
fn mix_hex(a: &str, p: f32, b: &str) -> String {
    let (Some(x), Some(y)) = (orbit_core::color::parse_css(a), orbit_core::color::parse_css(b)) else { return a.to_owned() };
    let m = |u: f32, v: f32| u * p + v * (1.0 - p);
    orbit_core::color::to_hex(Rgb(m(x.0, y.0), m(x.1, y.1), m(x.2, y.2)))
}

fn theme_glow(theme: ThemeMode) -> [f32; 3] {
    match theme {
        ThemeMode::Dark => [0.44, 0.34, 0.24],
        ThemeMode::BlackHole => [0.0, 0.0, 0.0],
        ThemeMode::Light => [0.30, 0.22, 0.16],
        ThemeMode::LightColor => [0.48, 0.38, 0.28],
        ThemeMode::Slate => [0.16, 0.11, 0.08],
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
        ThemeMode::Light => 0.0,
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
    /// Colours follow the active agent (user setting; off = the theme's base palette for all).
    follow_agent: bool,
    /// The theme's base palette, shown when colours don't follow the agent (Orbit: agy's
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

    fn retarget(&mut self, snap: bool) {
        let agent = self.colour_agent();
        // the link shift is by the agent shown, so Local's "never shifted" stays true
        let (h, s) = link_shift(agent, self.link);
        let owned = theme_tokens(self.theme, agent, &self.custom);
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
        let size = [((rect.width() / SCALE).ceil() as usize).max(1), ((rect.height() / SCALE).ceil() as usize).max(1)];
        if self.dirty || size != self.tex_size || self.texture.is_none() {
            self.render_nebula(ctx, size);
        }
        if let Some(tex) = &self.texture {
            painter.image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        self.painted = rect;
        self.paint_stars(painter, rect);
        self.paint_orbit(painter, rect);
    }

    /// The nebula as a `backdrop-filter` source for `crate::fx::glass` (after the first [`Self::paint`]).
    pub fn frost(&self) -> Option<efx::Frost> {
        let tex = self.texture.as_ref()?;
        self.painted.is_positive().then(|| efx::Frost { texture: tex.id(), screen: self.painted, tint: None })
    }

    fn render_nebula(&mut self, ctx: &egui::Context, size: [usize; 2]) {
        let pick = |idx: [usize; 3]| idx.map(|i| self.tr.rgb(i).unwrap_or(Rgb(0.0, 0.0, 0.0)));
        let pal = NebulaPalette { agent: pick(fx::NEBULA_AGENT), bg: pick(fx::NEBULA_BG), glow: theme_glow(self.theme) };
        fx::render_nebula(size[0] as u32, size[1] as u32, &pal, &mut self.buf);
        let image = egui::ColorImage::from_rgba_unmultiplied(size, &self.buf);
        match &mut self.texture {
            Some(t) => t.set(image, TextureOptions::LINEAR),
            None => self.texture = Some(ctx.load_texture("orbit-nebula", image, TextureOptions::LINEAR)),
        }
        self.tex_size = size;
        self.dirty = false;
    }

    fn paint_stars(&self, painter: &Painter, rect: Rect) {
        let opacity = star_opacity(self.theme);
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

    fn paint_orbit(&self, painter: &Painter, rect: Rect) {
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
        let strength = if self.theme == ThemeMode::BlackHole { 0.18 } else { 0.26 };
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
    fn colours_can_ignore_the_agent() {
        let mut b = Backdrop::new(Agent::Agy, Link::Phone);
        let agy = b.token(1);
        b.set_follow_agent(false, true);
        b.set(Agent::Claude, Link::Phone, true);
        assert!(!b.step(1.0 / 60.0), "nothing to animate");
        assert_eq!(b.token(1), agy, "still Orbit's default palette");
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
