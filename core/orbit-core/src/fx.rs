//! Visual effects shared by every Orbit front end.
//!
//! [`Transition`] moves a palette of colour tokens towards a target palette with one critically
//! damped spring per OKLCH channel. Hue travels the short way round the colour wheel (a real hue
//! transition, not a fade through grey). A new target mid-flight keeps the current colour *and*
//! velocity, so switching agents again just bends the motion: there is no cooldown and no
//! restart. A link shift (Phone <-> PC) is a hue rotation + chroma scale of the targets, so it
//! rides the same springs.
//!
//! [`render_nebula`] draws the backdrop (four soft agent-coloured glows over a three-stop
//! background gradient) into a small RGBA buffer that the front end scales up.

use crate::color::{lch_to_rgb, parse_css, rgb_to_lch, to_hex, Lch, Rgb};

/// Tokens the web UI animates, in the order [`Transition`] channels use. Derived tokens
/// (`--agent-grad`, `--agent-soft`, ...) are built from these in CSS and follow for free.
pub const TOKENS: [&str; 10] = [
    "--agent-1", "--agent-2", "--agent-3", "--agent-ink", "--fill-1", "--fill-2", "--fill-3", "--bg-1", "--bg-2", "--bg-3",
];
/// Channels of [`TOKENS`] the nebula uses: agent-1..3, bg-1..3
pub const NEBULA_AGENT: [usize; 3] = [0, 1, 2];
pub const NEBULA_BG: [usize; 3] = [7, 8, 9];

/// Below this chroma a colour's hue is meaningless: borrow the other end's hue so near-greys
/// never spin round the wheel.
const GREY: f32 = 0.02;
/// Spring angular frequency (1/s). Critically damped: ~99% there after 6.6/OMEGA s (~0.55 s).
pub const DEFAULT_OMEGA: f32 = 12.0;

#[derive(Debug, Clone)]
struct Channel {
    cur: [f32; 3],
    vel: [f32; 3],
    target: [f32; 3],
    /// A value the parser didn't understand: shown as-is, never animated
    raw: Option<String>,
    init: bool,
}

#[derive(Debug, Clone)]
pub struct Transition {
    ch: Vec<Channel>,
    pub omega: f32,
}

fn wrap180(d: f32) -> f32 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}

impl Transition {
    pub fn new(n: usize) -> Self {
        let blank = Channel { cur: [0.0; 3], vel: [0.0; 3], target: [0.0; 3], raw: None, init: false };
        Self { ch: vec![blank; n], omega: DEFAULT_OMEGA }
    }

    pub fn len(&self) -> usize {
        self.ch.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ch.is_empty()
    }

    /// New target palette (CSS colours, one per channel). `link_hue_deg`/`link_sat` rotate the
    /// hue and scale the chroma of every target. `snap` jumps there (first paint, theme change,
    /// reduced motion).
    pub fn set_targets(&mut self, css: &[&str], link_hue_deg: f32, link_sat: f32, snap: bool) {
        for (c, s) in self.ch.iter_mut().zip(css) {
            let Some(rgb) = parse_css(s) else {
                c.raw = Some(s.to_string());
                c.init = false;
                continue;
            };
            let Lch(l, ch, h) = rgb_to_lch(rgb);
            let mut t = [l, ch * link_sat, h + link_hue_deg];
            if snap || !c.init || c.raw.is_some() {
                c.cur = t;
                c.vel = [0.0; 3];
            } else if t[1] < GREY {
                t[2] = c.cur[2];
            } else if c.cur[1] < GREY {
                c.cur[2] = t[2];
                c.vel[2] = 0.0;
            } else {
                t[2] = c.cur[2] + wrap180(t[2] - c.cur[2]);
            }
            c.target = t;
            c.raw = None;
            c.init = true;
        }
    }

    /// Advances the springs; `false` once every channel has settled on its target.
    pub fn step(&mut self, dt_s: f32) -> bool {
        // a long frame (tab in background) shouldn't overshoot or teleport
        let dt = dt_s.clamp(0.0, 0.05);
        let w = self.omega;
        let decay = (-w * dt).exp();
        let mut moving = false;
        for c in self.ch.iter_mut().filter(|c| c.init && c.raw.is_none()) {
            for k in 0..3 {
                let y = c.cur[k] - c.target[k];
                let v = c.vel[k];
                let tmp = (v + w * y) * dt;
                let ny = (y + tmp) * decay;
                let nv = (v - w * tmp) * decay;
                let eps = if k == 2 { 0.05 } else { 1e-4 };
                if ny.abs() < eps && nv.abs() < eps * 10.0 {
                    c.cur[k] = c.target[k];
                    c.vel[k] = 0.0;
                } else {
                    c.cur[k] = c.target[k] + ny;
                    c.vel[k] = nv;
                    moving = true;
                }
            }
        }
        moving
    }

    pub fn rgb(&self, i: usize) -> Option<Rgb> {
        let c = self.ch.get(i)?;
        if c.raw.is_some() || !c.init {
            return None;
        }
        Some(lch_to_rgb(Lch(c.cur[0], c.cur[1], c.cur[2])))
    }

    /// Final CSS value of channel `i` (where the spring is heading)
    pub fn target_css(&self, i: usize) -> String {
        let c = &self.ch[i];
        match &c.raw {
            Some(raw) => raw.clone(),
            None if c.init => to_hex(lch_to_rgb(Lch(c.target[0], c.target[1], c.target[2]))),
            None => String::new(),
        }
    }

    /// Current CSS value of channel `i` (hex, or the unparsed original)
    pub fn css(&self, i: usize) -> String {
        match (&self.ch[i].raw, self.rgb(i)) {
            (Some(raw), _) => raw.clone(),
            (None, Some(rgb)) => to_hex(rgb),
            _ => String::new(),
        }
    }
}

/// Nebula colours: the three agent glows, the background gradient stops, and the glow
/// strengths (0..1, the theme's `--glow-1..3`).
#[derive(Debug, Clone, Copy)]
pub struct NebulaPalette {
    pub agent: [Rgb; 3],
    pub bg: [Rgb; 3],
    pub glow: [f32; 3],
}

/// One `radial-gradient(rx ry at cx cy, colour a, transparent 72%)`, sizes as box fractions
struct Glow {
    rx: f32,
    ry: f32,
    cx: f32,
    cy: f32,
    agent: usize,
    glow: usize,
}
// Same layers as the CSS backdrop it replaced (top layer first)
const GLOWS: [Glow; 4] = [
    Glow { rx: 0.80, ry: 0.50, cx: 1.0, cy: 0.0, agent: 2, glow: 0 },
    Glow { rx: 0.75, ry: 0.50, cx: 0.0, cy: 1.0, agent: 0, glow: 1 },
    Glow { rx: 0.60, ry: 0.40, cx: 0.0, cy: 0.3, agent: 1, glow: 2 },
    Glow { rx: 0.55, ry: 0.35, cx: 1.0, cy: 0.7, agent: 1, glow: 2 },
];
const BAYER4: [f32; 16] = [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0];

/// Renders the nebula into `out` (RGBA8, `w * h * 4` bytes, row-major). Interpolates in
/// gamma-encoded sRGB like CSS gradients do, with 4x4 ordered dithering against banding when
/// the buffer is scaled up.
pub fn render_nebula(w: u32, h: u32, p: &NebulaPalette, out: &mut Vec<u8>) {
    let (wf, hf) = (w.max(1) as f32, h.max(1) as f32);
    out.clear();
    out.reserve((w * h * 4) as usize);
    // linear-gradient(160deg, bg-1 0%, bg-2 52%, bg-3 100%)
    let a = 160f32.to_radians();
    let (dx, dy) = (a.sin(), -a.cos());
    let len = (wf * dx).abs() + (hf * dy).abs();
    let lerp = |x: Rgb, y: Rgb, t: f32| Rgb(x.0 + (y.0 - x.0) * t, x.1 + (y.1 - x.1) * t, x.2 + (y.2 - x.2) * t);
    for j in 0..h {
        let py = j as f32 + 0.5;
        for i in 0..w {
            let px = i as f32 + 0.5;
            let t = (((px - wf / 2.0) * dx + (py - hf / 2.0) * dy) / len + 0.5).clamp(0.0, 1.0);
            let mut c = if t < 0.52 { lerp(p.bg[0], p.bg[1], t / 0.52) } else { lerp(p.bg[1], p.bg[2], (t - 0.52) / 0.48) };
            for g in GLOWS.iter().rev() {
                let ex = (px / wf - g.cx) / g.rx;
                let ey = (py / hf - g.cy) / g.ry;
                let r = (ex * ex + ey * ey).sqrt();
                let alpha = p.glow[g.glow] * (1.0 - r / 0.72);
                if alpha > 0.0 {
                    let gc = p.agent[g.agent];
                    c = lerp(c, gc, alpha);
                }
            }
            let d = (BAYER4[((j & 3) * 4 + (i & 3)) as usize] / 16.0 - 0.47) / 255.0;
            let q = |v: f32| ((v + d) * 255.0).round().clamp(0.0, 255.0) as u8;
            out.extend_from_slice(&[q(c.0), q(c.1), q(c.2), 255]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_and_retargets_without_restart() {
        let mut t = Transition::new(1);
        t.set_targets(&["#36bdd8"], 0.0, 1.0, true);
        assert_eq!(t.css(0), "#36bdd8");
        t.set_targets(&["#f0a35e"], 0.0, 1.0, false);
        let mut frames = 0;
        for _ in 0..6 {
            t.step(1.0 / 60.0);
            frames += 1;
        }
        let mid = t.rgb(0).unwrap();
        // retarget mid-flight: the very next frame must stay close to where we were
        t.set_targets(&["#d946ef"], 0.0, 1.0, false);
        t.step(1.0 / 60.0);
        let next = t.rgb(0).unwrap();
        let jump = (mid.0 - next.0).abs() + (mid.1 - next.1).abs() + (mid.2 - next.2).abs();
        assert!(jump < 0.15, "jumped {jump}");
        while t.step(1.0 / 60.0) {
            frames += 1;
            assert!(frames < 240, "never settled");
        }
        assert_eq!(t.css(0), "#d946ef");
    }

    #[test]
    fn link_shift_and_passthrough() {
        let mut t = Transition::new(2);
        t.set_targets(&["#36bdd8", "color-mix(in srgb, red, blue)"], 36.0, 1.0, true);
        assert_ne!(t.css(0), "#36bdd8");
        assert_eq!(t.css(1), "color-mix(in srgb, red, blue)");
    }

    #[test]
    fn nebula_fills_buffer() {
        let c = Rgb(0.2, 0.4, 0.8);
        let p = NebulaPalette { agent: [c; 3], bg: [Rgb(0.0, 0.0, 0.0); 3], glow: [0.44, 0.34, 0.24] };
        let mut out = Vec::new();
        render_nebula(40, 90, &p, &mut out);
        assert_eq!(out.len(), 40 * 90 * 4);
        // top-right corner glows, the middle-left edge less so
        let px = |x: usize, y: usize| out[(y * 40 + x) * 4 + 2];
        assert!(px(39, 0) > px(20, 45));
    }
}
