//! Orbit's Rust-drawn Android UI (egui). For now the S3 spike from `PLAN-egui-android.md`:
//! Orbit's mobile backdrop (nebula, stars, orbit arc), agent/link colour switching, a text
//! field, a composer, a long scrolling list and an fps readout, so S5 can measure frame rate
//! and test the soft keyboard on the phone.
//!
//! Android: `EguiActivity` (GameActivity) loads `liborbit_egui.so` and calls [`android_main`].
//! Desktop: `cargo run` opens the same UI in a window (quick checks without a phone).

pub mod backdrop;
pub mod platform;
pub mod text_field;

use backdrop::{Agent, Backdrop, Link};
use egui::{Color32, Rect, RichText, TextureHandle, TextureOptions, pos2, vec2};
use orbit_core::{color::Rgb, decor};
use std::collections::VecDeque;
use text_field::{TextFieldOptions, text_field};
use std::time::Instant;

/// Full = decorations move (blobs drift); Fast = everything parked, repaint only on input or
/// while a colour transition runs. Same meaning as `<html data-effects>` in the web UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effects {
    Full,
    Fast,
}

pub struct SpikeApp {
    started: Instant,
    effects: Effects,
    backdrop: Backdrop,
    /// Menu-blob tile (`orbit_core::decor::render_blobs`) and the agent-1 colour it was drawn for.
    blobs: Option<(TextureHandle, Color32)>,
    blob_buf: Vec<u8>,
    field: String,
    composer: String,
    /// Recent text/IME events, newest last: shows what the soft keyboard actually delivers.
    input_log: VecDeque<String>,
    /// Frame-to-frame intervals (seconds) for the fps readout.
    frame_dts: VecDeque<f32>,
    last_frame: Option<Instant>,
    frames_since_log: u32,
}

/// The safe content area in points: the screen minus the host's insets (system bars, cutout,
/// soft keyboard; see `platform`). The backdrop still fills the whole screen. Not an
/// `egui::Margin`: its fields are `i8` and a keyboard inset is taller than 127 pt.
fn safe_area(ctx: &egui::Context, screen: Rect) -> Rect {
    let ppp = ctx.pixels_per_point();
    let [l, t, r, b] = platform::insets_px().map(|v| v / ppp);
    let safe = Rect::from_min_max(pos2(screen.min.x + l, screen.min.y + t), pos2(screen.max.x - r, screen.max.y - b));
    if safe.width() < 100.0 || safe.height() < 100.0 { screen } else { safe }
}

impl SpikeApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        platform::attach(&cc.egui_ctx);
        Self {
            started: Instant::now(),
            effects: Effects::Full,
            backdrop: Backdrop::new(Agent::Claude, Link::Phone),
            blobs: None,
            blob_buf: Vec::new(),
            field: String::new(),
            composer: String::new(),
            input_log: VecDeque::new(),
            frame_dts: VecDeque::new(),
            last_frame: None,
            frames_since_log: 0,
        }
    }

    /// Records the frame interval; returns it (seconds) for the springs.
    fn note_frame(&mut self) -> f32 {
        let now = Instant::now();
        let dt = self.last_frame.map(|p| (now - p).as_secs_f32()).unwrap_or(0.0);
        if self.last_frame.is_some() {
            self.frame_dts.push_back(dt);
            while self.frame_dts.len() > 120 {
                self.frame_dts.pop_front();
            }
            // fps log for measurements (`adb logcat -s orbit-egui`), about every 2 s when animating
            self.frames_since_log += 1;
            if self.frames_since_log >= 120 {
                self.frames_since_log = 0;
                let (fps, worst) = self.frame_stats();
                log::info!("fps {fps:.1} worst {worst:.1} ms effects {:?}", self.effects);
            }
        }
        self.last_frame = Some(now);
        dt
    }

    /// (average fps, worst frame in ms) over the last ~120 frames.
    fn frame_stats(&self) -> (f32, f32) {
        if self.frame_dts.is_empty() {
            return (0.0, 0.0);
        }
        let sum: f32 = self.frame_dts.iter().sum();
        let worst = self.frame_dts.iter().copied().fold(0.0, f32::max);
        (self.frame_dts.len() as f32 / sum, worst * 1000.0)
    }

    fn log_input(&mut self, ctx: &egui::Context) {
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            let line = match ev {
                egui::Event::Text(t) => format!("Text {t:?}"),
                egui::Event::Ime(ime) => format!("Ime {ime:?}"),
                egui::Event::Paste(t) => format!("Paste {t:?}"),
                egui::Event::Key { key, pressed: true, .. } => format!("Key {key:?}"),
                _ => continue,
            };
            self.note_input(line);
        }
    }

    fn note_input(&mut self, line: String) {
        log::info!("input: {line}");
        self.input_log.push_back(line);
        while self.input_log.len() > 8 {
            self.input_log.pop_front();
        }
    }

    /// The blob tile in the current (animated) agent colours; redrawn only when they change.
    fn blob_texture(&mut self, ctx: &egui::Context) -> egui::TextureId {
        let key = self.backdrop.token(0);
        if let Some((tex, k)) = &self.blobs
            && *k == key
        {
            return tex.id();
        }
        let rgb = |c: Color32| Rgb(c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
        let agent = [0, 1, 2].map(|i| rgb(self.backdrop.token(i)));
        decor::render_blobs(96, 96, agent, [0.18, 0.15, 0.11], &mut self.blob_buf);
        let image = egui::ColorImage::from_rgba_unmultiplied([96, 96], &self.blob_buf);
        match &mut self.blobs {
            Some((tex, k)) => {
                tex.set(image, TextureOptions::LINEAR);
                *k = key;
            }
            None => self.blobs = Some((ctx.load_texture("orbit-blobs", image, TextureOptions::LINEAR), key)),
        }
        self.blobs.as_ref().map(|(t, _)| t.id()).unwrap_or_default()
    }

    /// A glass panel with the menu blobs drifting under its content (`fx-drift`, 13 s
    /// alternate) in Full mode, parked in Fast mode.
    fn blob_panel(&mut self, ui: &mut egui::Ui, add: impl FnOnce(&mut Self, &mut egui::Ui)) {
        let tex = self.blob_texture(ui.ctx());
        let glass = self.backdrop.token(7).gamma_multiply(0.7);
        let t = match self.effects {
            Effects::Full => self.started.elapsed().as_secs_f32(),
            Effects::Fast => 0.0,
        };
        // ease-in-out alternate over 13 s through three keyframes (as fx-drift)
        let phase = (t / 13.0) % 2.0;
        let p = if phase < 1.0 { phase } else { 2.0 - phase };
        let p = p * p * (3.0 - 2.0 * p);
        let (dx, dy, s) = if p < 0.5 {
            let k = p * 2.0;
            (0.08 + (-0.06 - 0.08) * k, 0.06 + (0.02 - 0.06) * k, 1.0 + 0.06 * k)
        } else {
            let k = (p - 0.5) * 2.0;
            (-0.06 + (0.02 + 0.06) * k, 0.02 + (-0.08 - 0.02) * k, 1.06 - 0.06 * k)
        };
        // Glass + blobs go into a slot reserved before the content, so they paint under it.
        let slot = ui.painter().add(egui::Shape::Noop);
        let frame = egui::Frame::new().corner_radius(14).inner_margin(egui::Margin::same(10));
        let mut prepared = frame.begin(ui);
        add(self, &mut prepared.content_ui);
        let r = prepared.end(ui).rect;
        // Oversized tile (170%) centred on the panel, then the drift transform. Instead of
        // clipping, show only the part of the tile under the panel (UV crop).
        let tile = Rect::from_center_size(r.center() + vec2(dx * r.width() * 1.7, dy * r.height() * 1.7), r.size() * 1.7 * s);
        let uv = |p: egui::Pos2| pos2((p.x - tile.min.x) / tile.width(), (p.y - tile.min.y) / tile.height());
        let mut mesh = egui::Mesh::with_texture(tex);
        mesh.add_rect_with_uv(r.shrink(4.0), Rect::from_min_max(uv(r.shrink(4.0).min), uv(r.shrink(4.0).max)), Color32::WHITE);
        let glass_shape = egui::Shape::rect_filled(r, 14, glass);
        ui.painter().set(slot, egui::Shape::Vec(vec![glass_shape, egui::Shape::mesh(mesh)]));
    }
}

impl eframe::App for SpikeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dt = self.note_frame();
        self.log_input(&ctx);

        let moving = self.backdrop.step(dt);
        let screen = ctx.content_rect();
        self.backdrop.paint(&ctx, &ctx.layer_painter(egui::LayerId::background()), screen);
        if moving || self.effects == Effects::Full {
            ctx.request_repaint();
        }

        let accent = self.backdrop.token(1);
        let area = safe_area(&ctx, screen).shrink(12.0);
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| self.spike_ui(ui, accent));
        });
        text_field::end_frame(&ctx);
    }
}

impl SpikeApp {
    fn spike_ui(&mut self, ui: &mut egui::Ui, accent: Color32) {
        {
            ui.visuals_mut().selection.bg_fill = accent;
            let (fps, worst) = self.frame_stats();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{fps:.0} fps · worst {worst:.0} ms")).monospace().strong());
                let label = match self.effects {
                    Effects::Full => "Effects: Full",
                    Effects::Fast => "Effects: Fast",
                };
                if ui.button(label).clicked() {
                    self.effects = if self.effects == Effects::Full { Effects::Fast } else { Effects::Full };
                }
                let mut follow = self.backdrop.follow_agent();
                if ui.checkbox(&mut follow, "Agent colours").changed() {
                    self.backdrop.set_follow_agent(follow, self.effects == Effects::Fast);
                }
            });
            ui.horizontal_wrapped(|ui| {
                let (mut agent, mut link) = (self.backdrop.agent(), self.backdrop.link());
                for (a, name) in [(Agent::Agy, "agy"), (Agent::Claude, "Claude"), (Agent::Codex, "Codex"), (Agent::Local, "Local")] {
                    if ui.selectable_label(agent == a, name).clicked() {
                        agent = a;
                    }
                }
                ui.separator();
                for (l, name) in [(Link::Phone, "Phone"), (Link::Pc, "PC")] {
                    if ui.selectable_label(link == l, name).clicked() {
                        link = l;
                    }
                }
                self.backdrop.set(agent, link, self.effects == Effects::Fast);
            });
            ui.add_space(6.0);
            self.blob_panel(ui, |app, ui| {
                ui.set_width(ui.available_width());
                let field = TextFieldOptions { hint: "Single-line field", accent, ..Default::default() };
                let out = field_box(ui, |ui| text_field(ui, "spike-field", &mut app.field, &field));
                if out.changed {
                    app.note_input(format!("field {:?}", app.field));
                }
                if out.submitted {
                    app.note_input("field: Done".to_owned());
                }
                ui.add_space(4.0);
                let composer = TextFieldOptions {
                    hint: "Composer: type, select, paste, emoji",
                    multiline: true,
                    min_rows: 2,
                    max_rows: 6,
                    accent,
                    ..Default::default()
                };
                if field_box(ui, |ui| text_field(ui, "spike-composer", &mut app.composer, &composer)).changed {
                    app.note_input(format!("composer {:?}", app.composer));
                }
                ui.add_space(4.0);
                ui.label(RichText::new("Input events (newest last)").small());
                if app.input_log.is_empty() {
                    ui.label(RichText::new("none yet").small().weak());
                }
                for line in &app.input_log {
                    ui.label(RichText::new(line).small().monospace());
                }
            });
            ui.add_space(6.0);
            let row_h = 44.0;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, 2000, |ui, rows| {
                for i in rows {
                    egui::Frame::new()
                        .fill(Color32::from_black_alpha(if i % 2 == 0 { 70 } else { 40 }))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_min_size(vec2(ui.available_width(), row_h - 16.0));
                            ui.label(format!("Message {i}: scroll test row with some text to wrap on a narrow phone screen"));
                        });
                }
            });
        }
    }
}

/// The dark rounded box a text field sits in (the native field itself is transparent).
fn field_box<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(Color32::from_black_alpha(170))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Window title / app id used by both entry points.
pub const APP_NAME: &str = "Orbit Native";

/// Android entry point, called by android-activity on the GameActivity's native thread.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("orbit-egui"));
    platform::set_android_app(&app);
    let options = eframe::NativeOptions {
        android_app: Some(app),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(APP_NAME, options, Box::new(|cc| Ok(Box::new(SpikeApp::new(cc))))) {
        log::error!("eframe failed: {e}");
    }
}
