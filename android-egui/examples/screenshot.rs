//! Headless screenshot of the app (egui_kittest + offscreen wgpu, no window opens).
//!
//! cargo run --example screenshot -- --out shots/main.png [--size 412x915] [--scale 2.625]
//!     [--click "Codex"]... [--type "text"] [--scroll X,Y,DOWN] [--frames 30]
//!
//! Demo states (same as the web's `#state=...` hash, see `src/demo.rs`; no bridge needed):
//!     --hash "state=populated&open=drawer"        one string, parsed like the web
//!     --state populated --agent claude --target pc --open drawer|settings --theme light
//!     --font system --effects fast --unavailable agy,codex --settings-tab look --time 3.0
//! The separate flags are joined into a hash; `--time` fixes the animation clock (seconds).
//! Steps run in order; after each one the app runs `--frames` frames (Full mode never settles,
//! so this counts frames instead of waiting for idle).

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::path::PathBuf;

enum Step {
    Click(String),
    Type(String),
    /// Wheel at a point, by this many points down.
    Scroll(egui::Pos2, f32),
}

fn main() -> Result<(), String> {
    let mut out = PathBuf::from("shots/main.png");
    let mut size = egui::vec2(412.0, 915.0);
    let mut scale = 1.0f32;
    let mut frames = 30usize;
    let mut steps = Vec::new();
    let mut hash: Vec<String> = Vec::new();
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--out" => out = value()?.into(),
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once('x').ok_or("size is WxH")?;
                size = egui::vec2(w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?);
            }
            "--scale" => scale = value()?.parse().map_err(|_| "bad scale")?,
            "--frames" => frames = value()?.parse().map_err(|_| "bad frame count")?,
            "--click" => steps.push(Step::Click(value()?)),
            "--type" => steps.push(Step::Type(value()?)),
            "--scroll" => {
                let v = value()?;
                let n: Vec<f32> = v.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                let [x, y, down] = n[..] else { return Err("scroll is X,Y,DOWN".into()) };
                steps.push(Step::Scroll(egui::pos2(x, y), down));
            }
            "--hash" => hash.push(value()?.trim_start_matches('#').to_owned()),
            "--state" | "--agent" | "--target" | "--open" | "--theme" | "--font" | "--effects" | "--unavailable"
            | "--settings-tab" | "--time" | "--perf" => hash.push(format!("{}={}", &flag[2..], value()?)),
            other => return Err(format!("unknown flag {other}")),
        }
    }

    let demo = if hash.is_empty() {
        None
    } else {
        Some(naron_egui::DemoOptions::from_hash(&hash.join("&")).ok_or("demo hash needs state=...")?)
    };
    let mut harness = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(scale)
        .with_max_steps(frames as u64 + 4)
        .with_accessibility_check(false)
        .allow_missing_glyphs()
        .with_render_cursor(false)
        .wgpu()
        .build_eframe(move |cc| match demo {
            Some(opts) => naron_egui::NaronApp::with_demo(cc, opts),
            None => naron_egui::NaronApp::new(cc),
        });
    harness.run_steps(frames);
    for step in &steps {
        match step {
            Step::Click(label) => harness.get_by_label(label).click(),
            Step::Type(text) => harness.event(egui::Event::Text(text.clone())),
            Step::Scroll(at, down) => {
                harness.event(egui::Event::PointerMoved(*at));
                harness.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -down),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        harness.run_steps(frames);
    }
    let image = harness.render()?;
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    image.save(&out).map_err(|e| format!("writing {}: {e}", out.display()))?;
    println!("wrote {}", out.display());
    Ok(())
}
