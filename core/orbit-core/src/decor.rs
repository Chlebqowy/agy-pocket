//! Decoration tiles: drawn once (and again only while the palette moves), then animated by
//! the front end with GPU transforms only. That replaces CSS `background-position` loops,
//! which re-rasterised large layers every frame (Full mode ran at ~15-25 fps while streaming).
//!
//! All buffers are RGBA8, row-major, *unpremultiplied* (canvas `ImageData` order).
//! `edge` holds exactly two periods, so sliding it by half its width loops without a seam;
//! `ribbons` is one non-repeating strip the front end sways back and forth.

use crate::color::Rgb;

fn put(out: &mut Vec<u8>, c: Rgb, a: f32) {
    let q = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    out.extend_from_slice(&[q(c.0), q(c.1), q(c.2), q(a)]);
}

fn lerp(x: Rgb, y: Rgb, t: f32) -> Rgb {
    Rgb(x.0 + (y.0 - x.0) * t, x.1 + (y.1 - x.1) * t, x.2 + (y.2 - x.2) * t)
}

/// Unpremultiplied "over": `(c, a)` drawn over `(dc, da)`
fn over(dc: Rgb, da: f32, c: Rgb, a: f32) -> (Rgb, f32) {
    let oa = a + da * (1.0 - a);
    if oa <= 0.0 {
        return (dc, 0.0);
    }
    let k = da * (1.0 - a);
    (Rgb((c.0 * a + dc.0 * k) / oa, (c.1 * a + dc.1 * k) / oa, (c.2 * a + dc.2 * k) / oa), oa)
}

/// The flowing edge: agent-1 -> 2 -> 3 -> 2 -> 1, twice across `w` pixels (1 row, opaque).
pub fn render_edge(w: u32, agent: [Rgb; 3], out: &mut Vec<u8>) {
    out.clear();
    let stops = [agent[0], agent[1], agent[2], agent[1], agent[0]];
    let w = w.max(2);
    for i in 0..w {
        // two periods over the tile
        let t = ((i as f32 + 0.5) / w as f32 * 2.0).fract() * 4.0;
        let k = (t.floor() as usize).min(3);
        put(out, lerp(stops[k], stops[k + 1], t - k as f32), 1.0);
    }
}

/// Three soft diagonal ribbons exactly like the CSS sheen they replace: one
/// `linear-gradient(115deg, ...)` across the whole tile with bands at 20%, 54% and 84% of the
/// gradient line (+-14%), colours agent-1, agent-3, agent-2 with strengths `alpha`. Each band
/// appears once (no repetition); the front end shows ~45% of the tile and sways it.
pub fn render_ribbons(w: u32, h: u32, agent: [Rgb; 3], alpha: [f32; 3], out: &mut Vec<u8>) {
    out.clear();
    let (wf, hf) = (w.max(1) as f32, h.max(1) as f32);
    let bands = [(0.20, agent[0], alpha[0]), (0.54, agent[2], alpha[1]), (0.84, agent[1], alpha[2])];
    // CSS gradient line for an angle: direction (sin, -cos), length |w sin| + |h cos|
    let ang = 115f32.to_radians();
    let (dx, dy) = (ang.sin(), -ang.cos());
    let len = (wf * dx).abs() + (hf * dy).abs();
    for j in 0..h.max(1) {
        let y = j as f32 + 0.5 - hf / 2.0;
        for i in 0..w.max(1) {
            let x = i as f32 + 0.5 - wf / 2.0;
            let t = (x * dx + y * dy) / len + 0.5;
            let (mut c, mut a) = (agent[0], 0.0f32);
            for &(centre, col, s) in &bands {
                let ba = s * (1.0 - (t - centre).abs() / 0.14).max(0.0);
                if ba > 0.0 {
                    (c, a) = over(c, a, col, ba);
                }
            }
            put(out, c, a);
        }
    }
}

/// Menu blobs: three soft radial glows (agent-1 top-left, agent-3 bottom-right, agent-2
/// centre) with strengths `alpha`, for panels that drift them with a transform.
pub fn render_blobs(w: u32, h: u32, agent: [Rgb; 3], alpha: [f32; 3], out: &mut Vec<u8>) {
    out.clear();
    let (wf, hf) = (w.max(1) as f32, h.max(1) as f32);
    // (rx, ry, cx, cy, colour, strength, transparent stop), like --menu-blobs; bottom first
    let blobs = [
        (0.46, 0.42, 0.54, 0.46, agent[1], alpha[2], 0.68),
        (0.52, 0.58, 0.84, 0.82, agent[2], alpha[1], 0.70),
        (0.56, 0.48, 0.18, 0.18, agent[0], alpha[0], 0.68),
    ];
    for j in 0..h.max(1) {
        for i in 0..w.max(1) {
            let (px, py) = ((i as f32 + 0.5) / wf, (j as f32 + 0.5) / hf);
            let (mut c, mut a) = (agent[0], 0.0f32);
            for &(rx, ry, cx, cy, col, s, stop) in &blobs {
                let (ex, ey) = ((px - cx) / rx, (py - cy) / ry);
                let ba = s * (1.0 - (ex * ex + ey * ey).sqrt() / stop).max(0.0);
                if ba > 0.0 {
                    (c, a) = over(c, a, col, ba);
                }
            }
            put(out, c, a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: [Rgb; 3] = [Rgb(1.0, 0.0, 0.0), Rgb(0.0, 1.0, 0.0), Rgb(0.0, 0.0, 1.0)];

    #[test]
    fn edge_is_seamless_and_two_periods() {
        let mut o = Vec::new();
        render_edge(64, A, &mut o);
        assert_eq!(o.len(), 64 * 4);
        // first and second half identical (loops when translated by half)
        assert_eq!(o[..128], o[128..]);
        // wraps: last pixel close to the first
        let d: i32 = (0..3).map(|k| (o[k] as i32 - o[252 + k] as i32).abs()).sum();
        assert!(d < 60, "seam {d}");
    }

    #[test]
    fn ribbons_each_band_once() {
        let mut o = Vec::new();
        render_ribbons(220, 1, A, [0.5, 0.5, 0.5], &mut o);
        assert_eq!(o.len(), 220 * 4);
        // along one row: three separate peaks, nothing past the last band
        let alpha: Vec<u8> = o.chunks(4).map(|p| p[3]).collect();
        let peaks = (1..219).filter(|&i| alpha[i] > 100 && alpha[i] >= alpha[i - 1] && alpha[i] > alpha[i + 1]).count();
        assert_eq!(peaks, 3, "{alpha:?}");
        assert_eq!(alpha[2], 0, "before the first band");
        assert_eq!(alpha[217], 0, "after the last band");
    }

    #[test]
    fn blobs_glow_where_placed() {
        let mut o = Vec::new();
        render_blobs(50, 50, A, [0.2, 0.2, 0.2], &mut o);
        let a = |x: usize, y: usize| o[(y * 50 + x) * 4 + 3];
        assert!(a(9, 9) > a(30, 2));
        assert_eq!(o[(9 * 50 + 9) * 4], 255, "top-left blob is agent-1 (red)");
    }
}
