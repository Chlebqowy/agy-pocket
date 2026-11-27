//! Headless screenshot of the app (egui_kittest + offscreen wgpu, no window opens).
//!
//! cargo run --example screenshot -- --out shots/main.png [--size 412x915] [--scale 2.625]
//!     [--click "Codex"]... [--type "text"] [--frames 30]
//! Steps run in order; after each one the app runs `--frames` frames (Full mode never settles,
//! so this counts frames instead of waiting for idle).

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::path::PathBuf;

enum Step {
    Click(String),
    Type(String),
}

fn main() -> Result<(), String> {
    let mut out = PathBuf::from("shots/main.png");
    let mut size = egui::vec2(412.0, 915.0);
    let mut scale = 1.0f32;
    let mut frames = 30usize;
    let mut steps = Vec::new();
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
            other => return Err(format!("unknown flag {other}")),
        }
    }

    let mut harness = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(scale)
        .with_max_steps(frames as u64 + 4)
        .with_accessibility_check(false)
        .allow_missing_glyphs()
        .with_render_cursor(false)
        .wgpu()
        .build_eframe(|cc| orbit_egui::OrbitApp::new(cc));
    harness.run_steps(frames);
    for step in &steps {
        match step {
            Step::Click(label) => harness.get_by_label(label).click(),
            Step::Type(text) => harness.event(egui::Event::Text(text.clone())),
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
