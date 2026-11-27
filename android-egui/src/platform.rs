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

/// The IME host for [`crate::ime::ImeBridge`]: GameTextInput on Android, none on the desktop.
pub struct PlatformIme;

#[cfg(target_os = "android")]
static ANDROID_APP: OnceLock<winit::platform::android::activity::AndroidApp> = OnceLock::new();

/// Called from `android_main` before eframe starts.
#[cfg(target_os = "android")]
pub fn set_android_app(app: &winit::platform::android::activity::AndroidApp) {
    let _ = ANDROID_APP.set(app.clone());
}

#[cfg(target_os = "android")]
impl crate::ime::ImeHost for PlatformIme {
    fn get(&self) -> Option<crate::ime::ImeState> {
        let s = ANDROID_APP.get()?.text_input_state();
        Some(crate::ime::ImeState {
            text: s.text,
            selection: (s.selection.start, s.selection.end),
            compose: s.compose_region.map(|c| (c.start, c.end)),
        })
    }
    fn set(&self, state: crate::ime::ImeState) {
        use winit::platform::android::activity::input::{TextInputState, TextSpan};
        if let Some(app) = ANDROID_APP.get() {
            app.set_text_input_state(TextInputState {
                text: state.text,
                selection: TextSpan { start: state.selection.0, end: state.selection.1 },
                compose_region: state.compose.map(|(start, end)| TextSpan { start, end }),
            });
        }
    }
    fn set_selection(&self, start: usize, end: usize) {
        call_activity("setImeSelection", "(II)V", &[(start as i32).into(), (end as i32).into()]);
    }
    fn show_menu(&self, [l, t, r, b]: [i32; 4], has_selection: bool) {
        call_activity("showSelectionMenu", "(IIIIZ)V", &[l.into(), t.into(), r.into(), b.into(), has_selection.into()]);
    }
    fn hide_menu(&self) {
        call_activity("hideSelectionMenu", "()V", &[]);
    }
    fn take_menu_closed(&self) -> bool {
        MENU_CLOSED.swap(false, Ordering::Relaxed)
    }
}

/// Set by `EguiActivity.nativeMenuClosed()` when the system closed the selection toolbar.
#[cfg(target_os = "android")]
static MENU_CLOSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_com_agypocket_app_EguiActivity_nativeMenuClosed(_env: *mut std::ffi::c_void, _class: *mut std::ffi::c_void) {
    MENU_CLOSED.store(true, Ordering::Relaxed);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

/// Calls `EguiActivity.<method>` (returning Unit) on the running activity; failures are logged.
#[cfg(target_os = "android")]
fn call_activity(method: &str, sig: &str, args: &[jni::objects::JValue]) {
    if let Err(e) = try_call_activity(method, sig, args) {
        log::warn!("{method}: {e}");
    }
}

/// Calls `EguiActivity.<method>` on the running activity.
/// The activity comes from `AndroidApp::activity_as_ptr` (ndk-context's context is the
/// `Application`, which doesn't have the method). A Java exception is logged and cleared:
/// left pending, the next JNI call aborts the process.
#[cfg(target_os = "android")]
fn try_call_activity(method: &str, sig: &str, args: &[jni::objects::JValue]) -> Result<(), jni::errors::Error> {
    let Some(app) = ANDROID_APP.get() else { return Ok(()) };
    // Safety: android-activity initialised ndk-context with the process VM; the activity
    // pointer is a global reference held by android-activity while the activity lives.
    let vm = unsafe { jni::JavaVM::from_raw(ndk_context::android_context().vm().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { jni::objects::JObject::from_raw(app.activity_as_ptr().cast()) };
    let result = env.call_method(&activity, method, sig, args);
    if env.exception_check()? {
        env.exception_describe()?;
        env.exception_clear()?;
    }
    result.map(|_| ())
}

#[cfg(not(target_os = "android"))]
impl crate::ime::ImeHost for PlatformIme {
    fn get(&self) -> Option<crate::ime::ImeState> {
        None
    }
    fn set(&self, _state: crate::ime::ImeState) {}
    fn set_selection(&self, _start: usize, _end: usize) {}
}

/// `EguiActivity.nativeWake()`: the IME edited the text (GameActivity `stateChanged`); repaint
/// so the edit shows even when nothing animates (Fast mode).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
extern "system" fn Java_com_agypocket_app_EguiActivity_nativeWake(_env: *mut std::ffi::c_void, _class: *mut std::ffi::c_void) {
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
