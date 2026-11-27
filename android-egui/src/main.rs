//! Desktop runner: the same UI as on Android, in a phone-sized window (quick checks).

#[cfg(not(target_os = "android"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([412.0, 900.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(orbit_egui::APP_NAME, options, Box::new(|cc| Ok(Box::new(orbit_egui::SpikeApp::new(cc)))))
}

#[cfg(target_os = "android")]
fn main() {}
