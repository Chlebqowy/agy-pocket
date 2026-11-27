//! CSS colour parsing and OKLab / OKLCH conversion (Björn Ottosson's matrices).

/// Gamma-encoded sRGB, 0..1 per channel
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb(pub f32, pub f32, pub f32);

/// OKLCH: lightness 0..1, chroma ~0..0.4, hue in degrees (not wrapped)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lch(pub f32, pub f32, pub f32);

/// Parses `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, `rgb(...)` / `rgba(...)` (comma or space
/// syntax, alpha ignored). Other forms return `None` and are passed through untouched.
pub fn parse_css(s: &str) -> Option<Rgb> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let v: Vec<u8> = hex.bytes().map(|b| (b as char).to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
        let (r, g, b) = match v.len() {
            3 | 4 => (v[0] * 17, v[1] * 17, v[2] * 17),
            6 | 8 => (v[0] * 16 + v[1], v[2] * 16 + v[3], v[4] * 16 + v[5]),
            _ => return None,
        };
        return Some(Rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0));
    }
    let lower = s.to_ascii_lowercase();
    let inner = lower.strip_prefix("rgba(").or_else(|| lower.strip_prefix("rgb("))?.strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(|c: char| c == ',' || c == '/' || c.is_whitespace()).filter(|p| !p.is_empty()).collect();
    if parts.len() < 3 {
        return None;
    }
    let ch = |p: &str| -> Option<f32> {
        if let Some(pct) = p.strip_suffix('%') {
            Some(pct.parse::<f32>().ok()? / 100.0)
        } else {
            Some(p.parse::<f32>().ok()? / 255.0)
        }
    };
    Some(Rgb(ch(parts[0])?, ch(parts[1])?, ch(parts[2])?))
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
fn to_gamma(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

pub fn rgb_to_lch(c: Rgb) -> Lch {
    let (r, g, b) = (to_linear(c.0), to_linear(c.1), to_linear(c.2));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let ll = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let aa = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    Lch(ll, (aa * aa + bb * bb).sqrt(), bb.atan2(aa).to_degrees())
}

pub fn lch_to_rgb(c: Lch) -> Rgb {
    let h = c.2.to_radians();
    let (aa, bb) = (c.1.max(0.0) * h.cos(), c.1.max(0.0) * h.sin());
    let l = (c.0 + 0.396_337_78 * aa + 0.215_803_76 * bb).powi(3);
    let m = (c.0 - 0.105_561_346 * aa - 0.063_854_17 * bb).powi(3);
    let s = (c.0 - 0.089_484_18 * aa - 1.291_485_5 * bb).powi(3);
    let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s;
    let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;
    let clamp = |v: f32| to_gamma(v.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    Rgb(clamp(r), clamp(g), clamp(b))
}

pub fn to_hex(c: Rgb) -> String {
    let b = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", b(c.0), b(c.1), b(c.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_round_trip() {
        assert_eq!(parse_css("#fff"), Some(Rgb(1.0, 1.0, 1.0)));
        assert_eq!(to_hex(parse_css("rgb(54, 189, 216)").unwrap()), "#36bdd8");
        assert_eq!(to_hex(parse_css("rgb(54 189 216 / 0.5)").unwrap()), "#36bdd8");
        assert!(parse_css("color-mix(in srgb, red, blue)").is_none());
        for hex in ["#36bdd8", "#f0a35e", "#0b0d1c", "#d946ef", "#ffffff", "#000000"] {
            let c = parse_css(hex).unwrap();
            assert_eq!(to_hex(lch_to_rgb(rgb_to_lch(c))), hex);
        }
    }
}
