//! Headless gallery of the shared foundation (icons, fonts, tokens, gradients) for one theme,
//! and the same layout as a JS snippet for the web app, so both can be compared side by side.
//!
//! cargo run --example gallery -- --out shots/gallery-dark.png [--theme dark] [--agent agy]
//!     [--font default|system] [--size 412x915] [--scale 1]
//! cargo run --example gallery -- --emit-web-js shots/gallery.js
//!     then: node tools/webshot.mjs shots/web "gallery-dark=state=empty&theme=dark&agent=agy@$(cat shots/gallery.js)"
//!
//! Layout (both sides, CSS px = points): 39 icons at 20 px (8 x 48 px grid), again at 14 px
//! (12 x 32 px grid), OrbitMark at 30 and 32, font lines, 24 colour swatches, 8 gradient bars.

use egui::{Color32, Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use orbit_egui::backdrop::Agent;
use orbit_egui::fonts::{Family, TextStyle, Weight};
use orbit_egui::icons::{Icon, paint_icon, paint_orbit_mark};
use orbit_egui::settings::{CustomPalette, FontMode, ThemeMode};
use orbit_egui::style;
use orbit_egui::theme::{Gradient, Theme, gradient_rect};
use std::path::PathBuf;

const FONT_LINES: [(Family, Weight, f32, f32, f32, &str); 9] = [
    (Family::Sans, Weight::W400, 14.0, 0.0, 410.0, "Inter 400 The quick brown fox 0123"),
    (Family::Sans, Weight::W500, 14.0, 0.0, 434.0, "Inter 500 The quick brown fox 0123"),
    (Family::Sans, Weight::W600, 14.0, 0.0, 458.0, "Inter 600 The quick brown fox 0123"),
    (Family::Sans, Weight::W700, 14.0, 0.0, 482.0, "Inter 700 The quick brown fox 0123"),
    (Family::Display, Weight::W500, 20.0, 0.0, 506.0, "Space Grotesk 500 Orbit"),
    (Family::Display, Weight::W700, 20.0, -0.02, 536.0, "Space Grotesk 700 Orbit -0.02em"),
    (Family::Display, Weight::W700, 12.0, 0.06, 568.0, "SECTION LABEL 700 +0.06EM"),
    (Family::Mono, Weight::W400, 13.0, 0.0, 590.0, "JetBrains Mono 400 fn main() {}"),
    (Family::Mono, Weight::W700, 13.0, 0.0, 612.0, "JetBrains Mono 700 fn main() {}"),
];

/// (CSS var, value) for the swatch rows.
fn swatches(t: &Theme) -> Vec<(&'static str, Color32)> {
    vec![
        ("--text", t.text),
        ("--text-secondary", t.text_secondary),
        ("--text-muted", t.text_muted),
        ("--agent-ink", t.ink),
        ("--info", t.info),
        ("--success", t.success),
        ("--warning", t.warning),
        ("--danger", t.danger),
        ("--surface", t.surface),
        ("--surface-raised", t.surface_raised),
        ("--surface-hover", t.surface_hover),
        ("--border", t.border),
        ("--border-strong", t.border_strong),
        ("--glass", t.glass),
        ("--code-bg", t.code_bg),
        ("--scrim", t.scrim),
        ("--tone-read", t.tones[0]),
        ("--tone-edit", t.tones[1]),
        ("--tone-exec", t.tones[2]),
        ("--tone-search", t.tones[3]),
        ("--tone-web", t.tones[4]),
        ("--tone-other", t.tones[5]),
        ("--agent-soft", t.agent_soft),
        ("--agent-line", t.agent_line),
    ]
}

fn gradients(t: &Theme) -> Vec<(&'static str, Gradient)> {
    vec![
        ("--agent-grad", t.agent_grad),
        ("--fill-grad", t.fill_grad),
        ("--glass-grad", t.glass_grad),
        ("--glass-strong-grad", t.glass_strong_grad),
        ("--user-grad", t.user_grad),
        ("--agent-ramp", t.agent_ramp),
        ("--agent-soft-grad", t.agent_soft_grad),
        ("--ve-grad", t.editor.grad),
    ]
}

fn icon_cell(i: usize, small: bool) -> (Pos2, f32) {
    if small {
        (pos2(16.0 + (i % 12) as f32 * 32.0 + 16.0, 252.0 + (i / 12) as f32 * 26.0 + 13.0), 14.0)
    } else {
        (pos2(16.0 + (i % 8) as f32 * 48.0 + 24.0, 44.0 + (i / 8) as f32 * 40.0 + 20.0), 20.0)
    }
}
const MARKS: [(f32, f32); 2] = [(30.0, 31.0), (32.0, 80.0)];
const MARK_Y: f32 = 382.0;
fn swatch_rect(i: usize) -> Rect {
    Rect::from_min_size(pos2(16.0 + (i % 8) as f32 * 48.0, 640.0 + (i / 8) as f32 * 32.0), vec2(40.0, 24.0))
}
fn grad_rect(i: usize) -> Rect {
    Rect::from_min_size(pos2(16.0 + (i % 2) as f32 * 196.0, 740.0 + (i / 2) as f32 * 36.0), vec2(184.0, 28.0))
}

fn paint(ui: &mut egui::Ui, t: &Theme, title: &str) {
    let painter = ui.painter().clone();
    painter.rect_filled(ui.ctx().content_rect(), 0.0, t.bg_base);
    let text = |s: TextStyle, pos: Pos2, txt: &str, c: Color32| {
        let g = s.galley(ui, txt, c);
        painter.galley(pos, g, c);
    };
    text(TextStyle::new(Family::Display, Weight::W700, 16.0).tracking(-0.01), pos2(16.0, 12.0), title, t.text);
    for small in [false, true] {
        for (i, &icon) in Icon::ALL.iter().enumerate() {
            let (c, s) = icon_cell(i, small);
            paint_icon(&painter, icon, c, s, t.text);
        }
    }
    for (size, x) in MARKS {
        paint_orbit_mark(&painter, pos2(x, MARK_Y), size, t);
    }
    for (family, weight, size, track, y, s) in FONT_LINES {
        text(TextStyle::new(family, weight, size).tracking(track), pos2(16.0, y), s, t.text);
    }
    for (i, (_, c)) in swatches(t).into_iter().enumerate() {
        painter.rect_filled(swatch_rect(i), 0.0, c);
    }
    for (i, (_, g)) in gradients(t).into_iter().enumerate() {
        gradient_rect(&painter, grad_rect(i), 8.0, &g);
    }
}

/// The same layout as a JS snippet (single quotes only, one line) for `tools/webshot.mjs`.
fn web_js() -> String {
    let t = Theme::of(ThemeMode::Dark, Agent::Agy, &CustomPalette::default());
    let mut js = String::from(
        "(()=>{const r=document.createElement('div');r.style.cssText='position:fixed;inset:0;z-index:99999;background:var(--bg);color:var(--text);overflow:hidden';\
         const el=(css,html)=>{const d=document.createElement('div');d.style.cssText='position:absolute;'+css;d.innerHTML=html||'';r.appendChild(d);return d;};",
    );
    let fam = |f: Family| match f {
        Family::Sans => "var(--font-sans)",
        Family::Display => "var(--font-display)",
        Family::Mono => "var(--font-mono)",
    };
    let text = |js: &mut String, f: Family, w: Weight, size: f32, track: f32, x: f32, y: f32, s: &str| {
        js.push_str(&format!(
            "el('left:{x}px;top:{y}px;white-space:nowrap;line-height:normal;font-family:{};font-weight:{};font-size:{size}px;letter-spacing:{track}em','{s}');",
            fam(f),
            w.css()
        ));
    };
    text(&mut js, Family::Display, Weight::W700, 16.0, -0.01, 16.0, 12.0, "Gallery (web)");
    for small in [false, true] {
        for (i, &icon) in Icon::ALL.iter().enumerate() {
            let (c, s) = icon_cell(i, small);
            let svg = icon.svg().trim().replace("#fff", "currentColor").replace('"', "\\'").replacen("<svg ", &format!("<svg width=\\'{s}\\' height=\\'{s}\\' "), 1);
            js.push_str(&format!("el('left:{}px;top:{}px;width:{s}px;height:{s}px;line-height:0;color:var(--text)','{svg}');", c.x - s / 2.0, c.y - s / 2.0));
        }
    }
    for (k, (size, x)) in MARKS.into_iter().enumerate() {
        js.push_str(&format!(
            "el('left:{}px;top:{}px;line-height:0','<svg width=\\'{size}\\' height=\\'{size}\\' viewBox=\\'0 0 32 32\\'><defs><linearGradient id=\\'gp{k}\\' x1=\\'0\\' y1=\\'0\\' x2=\\'1\\' y2=\\'1\\'><stop offset=\\'0\\' stop-color=\\'var(--agent-1)\\'/><stop offset=\\'1\\' stop-color=\\'var(--agent-3)\\'/></linearGradient><linearGradient id=\\'gr{k}\\' x1=\\'0\\' y1=\\'0\\' x2=\\'1\\' y2=\\'0\\'><stop offset=\\'0\\' stop-color=\\'var(--agent-1)\\' stop-opacity=\\'0.2\\'/><stop offset=\\'0.5\\' stop-color=\\'var(--agent-2)\\'/><stop offset=\\'1\\' stop-color=\\'var(--agent-3)\\' stop-opacity=\\'0.9\\'/></linearGradient></defs><circle cx=\\'16\\' cy=\\'16\\' r=\\'7.5\\' fill=\\'url(#gp{k})\\'/><ellipse cx=\\'16\\' cy=\\'16\\' rx=\\'14\\' ry=\\'5\\' fill=\\'none\\' stroke=\\'url(#gr{k})\\' stroke-width=\\'2\\' transform=\\'rotate(-24 16 16)\\'/><circle cx=\\'27.2\\' cy=\\'9.8\\' r=\\'1.8\\' fill=\\'var(--text)\\'/></svg>');",
            x - size / 2.0,
            MARK_Y - size / 2.0
        ));
    }
    for (family, weight, size, track, y, s) in FONT_LINES {
        text(&mut js, family, weight, size, track, 16.0, y, s);
    }
    for (i, (var, _)) in swatches(&t).into_iter().enumerate() {
        let r = swatch_rect(i);
        js.push_str(&format!("el('left:{}px;top:{}px;width:{}px;height:{}px;background:var({var})');", r.left(), r.top(), r.width(), r.height()));
    }
    for (i, (var, _)) in gradients(&t).into_iter().enumerate() {
        let r = grad_rect(i);
        js.push_str(&format!("el('left:{}px;top:{}px;width:{}px;height:{}px;border-radius:8px;background:var({var})');", r.left(), r.top(), r.width(), r.height()));
    }
    js.push_str("document.body.appendChild(r);})()");
    js
}

fn main() -> Result<(), String> {
    let mut out = PathBuf::from("shots/gallery.png");
    let mut size = vec2(412.0, 915.0);
    let mut scale = 1.0f32;
    let mut theme = ThemeMode::Dark;
    let mut agent = Agent::Agy;
    let mut font = FontMode::Default;
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--out" => out = value()?.into(),
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once('x').ok_or("size is WxH")?;
                size = vec2(w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
            }
            "--scale" => scale = value()?.parse().map_err(|_| "bad scale")?,
            "--theme" => {
                let v = value()?;
                theme = ThemeMode::ALL.into_iter().find(|t| t.id() == v).ok_or(format!("unknown theme {v}"))?;
            }
            "--agent" => {
                agent = match value()?.as_str() {
                    "agy" => Agent::Agy,
                    "claude" => Agent::Claude,
                    "codex" => Agent::Codex,
                    "local" => Agent::Local,
                    other => return Err(format!("unknown agent {other}")),
                }
            }
            "--font" => font = if value()? == "system" { FontMode::System } else { FontMode::Default },
            "--emit-web-js" => {
                let path = PathBuf::from(value()?);
                if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                }
                std::fs::write(&path, web_js()).map_err(|e| e.to_string())?;
                println!("wrote {}", path.display());
                return Ok(());
            }
            other => return Err(format!("unknown flag {other}")),
        }
    }
    let pal = Theme::of(theme, agent, &CustomPalette::default());
    let title = format!("Gallery (native) {} {:?}", theme.id(), agent);
    let mut harness = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(scale)
        .with_max_steps(8)
        .with_accessibility_check(false)
        .allow_missing_glyphs()
        .with_render_cursor(false)
        .with_context_setup(move |ctx| orbit_egui::fonts::install(ctx, font))
        .wgpu()
        .build_ui(move |ui| {
            style::apply_visuals(ui.ctx(), &pal, pal.light);
            paint(ui, &pal, &title);
        });
    harness.run_steps(3);
    let image = harness.render()?;
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    image.save(&out).map_err(|e| format!("writing {}: {e}", out.display()))?;
    println!("wrote {}", out.display());
    Ok(())
}
