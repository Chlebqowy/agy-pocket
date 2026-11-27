//! Values the Android host (Kotlin `EguiActivity`) pushes into Rust through JNI, read by the UI
//! every frame. On the desktop they keep their defaults.
//!
//! JNI exports take raw `jint` (i32) arguments, so no JNI crate is needed for them.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, Ordering};

/// Safe-area insets (left, top, right, bottom) in physical pixels: system bars, display
/// cutout and the soft keyboard. GameActivity always draws edge-to-edge.
static INSETS: [AtomicI32; 4] = [AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0)];
/// To wake the UI when an inset changes (keyboard sliding in while nothing else animates).
static CTX: OnceLock<egui::Context> = OnceLock::new();

/// Called once the egui context exists.
pub fn attach(ctx: &egui::Context) {
    let _ = CTX.set(ctx.clone());
}

/// (left, top, right, bottom) in physical pixels.
pub fn insets_px() -> [f32; 4] {
    INSETS.each_ref().map(|a| a.load(Ordering::Relaxed) as f32)
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))] // only the JNI export (and tests) call it
fn set_insets(v: [i32; 4]) {
    for (a, v) in INSETS.iter().zip(v) {
        a.store(v.max(0), Ordering::Relaxed);
    }
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

/// `EguiActivity.nativeOnInsets(left, top, right, bottom)` (a static `external fun`).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_com_agypocket_app_EguiActivity_nativeOnInsets(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) {
    set_insets([left, top, right, bottom]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insets_round_trip_and_clamp() {
        set_insets([0, 96, 0, -5]);
        assert_eq!(insets_px(), [0.0, 96.0, 0.0, 0.0]);
        set_insets([0; 4]);
    }
}
