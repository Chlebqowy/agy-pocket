//! The Android host (Kotlin `EguiActivity`) and Rust talking over JNI. On the desktop the
//! values keep their defaults and nothing is called.
//!
//! In: safe-area insets, native text field events. Out: native text fields (create, move,
//! style, set text, remove). Kotlin side: `android/app/src/main/java/com/agypocket/app/EguiActivity.kt`.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, Ordering};

/// Safe-area insets (left, top, right, bottom) in physical pixels: system bars, display
/// cutout and the soft keyboard. GameActivity always draws edge-to-edge.
static INSETS: [AtomicI32; 4] = [AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0)];
/// To wake the UI when something arrives from Kotlin (nothing may be animating: Fast mode).
static CTX: OnceLock<egui::Context> = OnceLock::new();

/// Called once the egui context exists.
pub fn attach(ctx: &egui::Context) {
    let _ = CTX.set(ctx.clone());
}

fn wake() {
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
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
    wake();
}

#[cfg(target_os = "android")]
pub use android::*;

#[cfg(target_os = "android")]
mod android {
    use super::{set_insets, wake};
    use crate::text_field::{FieldEvents, FieldHost, FieldSpec};
    use jni::JNIEnv;
    use jni::objects::{JClass, JObject, JString, JValue};
    use jni::sys::{jboolean, jint};
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use winit::platform::android::activity::AndroidApp;

    static ANDROID_APP: OnceLock<AndroidApp> = OnceLock::new();

    /// Called from `android_main` before eframe starts.
    pub fn set_android_app(app: &AndroidApp) {
        let _ = ANDROID_APP.set(app.clone());
    }

    /// Runs `f` with a JNI env and the running activity. The activity comes from
    /// `AndroidApp::activity_as_ptr` (ndk-context's context is the `Application`). A Java
    /// exception is described and cleared: left pending, the next JNI call aborts the process.
    fn with_activity(what: &str, f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<()>) {
        let Some(app) = ANDROID_APP.get() else { return };
        let run = || -> jni::errors::Result<()> {
            // Safety: android-activity initialised ndk-context with the process VM; the activity
            // pointer is a global reference android-activity holds while the activity lives.
            let vm = unsafe { jni::JavaVM::from_raw(ndk_context::android_context().vm().cast()) }?;
            let mut env = vm.attach_current_thread()?;
            let activity = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
            let result = f(&mut env, &activity);
            if env.exception_check()? {
                env.exception_describe()?;
                env.exception_clear()?;
            }
            result
        };
        if let Err(e) = run() {
            log::warn!("{what}: {e}");
        }
    }

    /// Events from the native fields, collected until the UI reads them.
    static INBOX: Mutex<Option<HashMap<i32, FieldEvents>>> = Mutex::new(None);

    fn with_inbox(key: jint, f: impl FnOnce(&mut FieldEvents)) {
        if let Ok(mut inbox) = INBOX.lock() {
            f(inbox.get_or_insert_with(HashMap::new).entry(key).or_default());
        }
        wake();
    }

    /// [`FieldHost`] backed by `EguiActivity`'s `EditText` overlay.
    pub struct NativeFields;

    impl FieldHost for NativeFields {
        fn update(&self, key: i32, s: &FieldSpec) {
            with_activity("updateField", |env, activity| {
                let hint = env.new_string(&s.hint)?;
                let [l, t, w, h] = s.rect;
                let args = [
                    JValue::Int(key),
                    JValue::Int(l),
                    JValue::Int(t),
                    JValue::Int(w),
                    JValue::Int(h),
                    JValue::Int(s.visible_y[0]),
                    JValue::Int(s.visible_y[1]),
                    JValue::Bool(s.multiline.into()),
                    JValue::Object(&hint),
                    JValue::Float(s.text_size_px),
                    JValue::Int(s.text_colour),
                    JValue::Int(s.hint_colour),
                    JValue::Int(s.accent),
                ];
                env.call_method(activity, "updateField", "(IIIIIIIZLjava/lang/String;FIII)V", &args)?;
                Ok(())
            });
        }
        fn set_text(&self, key: i32, text: &str) {
            with_activity("setFieldText", |env, activity| {
                let text = env.new_string(text)?;
                env.call_method(activity, "setFieldText", "(ILjava/lang/String;)V", &[JValue::Int(key), JValue::Object(&text)])?;
                Ok(())
            });
        }
        fn remove(&self, key: i32) {
            with_activity("removeField", |env, activity| {
                env.call_method(activity, "removeField", "(I)V", &[JValue::Int(key)])?;
                Ok(())
            });
        }
        fn take_events(&self, key: i32) -> FieldEvents {
            INBOX.lock().ok().and_then(|mut inbox| inbox.as_mut()?.remove(&key)).unwrap_or_default()
        }
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_com_agypocket_app_EguiActivity_nativeFieldText(mut env: JNIEnv, _class: JClass, key: jint, text: JString) {
        let text: String = match env.get_string(&text) {
            Ok(s) => s.into(),
            Err(e) => return log::warn!("nativeFieldText: {e}"),
        };
        with_inbox(key, |ev| ev.text = Some(text));
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_com_agypocket_app_EguiActivity_nativeFieldFocus(_env: JNIEnv, _class: JClass, key: jint, focused: jboolean) {
        with_inbox(key, |ev| ev.focused = Some(focused != 0));
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_com_agypocket_app_EguiActivity_nativeFieldHeights(_env: JNIEnv, _class: JClass, key: jint, layout: jint, line: jint) {
        with_inbox(key, |ev| ev.heights = Some((layout, line)));
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_com_agypocket_app_EguiActivity_nativeFieldSubmit(_env: JNIEnv, _class: JClass, key: jint) {
        with_inbox(key, |ev| ev.submitted = true);
    }

    /// `EguiActivity.nativeOnInsets(left, top, right, bottom)`.
    #[unsafe(no_mangle)]
    extern "system" fn Java_com_agypocket_app_EguiActivity_nativeOnInsets(_env: JNIEnv, _class: JClass, left: jint, top: jint, right: jint, bottom: jint) {
        set_insets([left, top, right, bottom]);
    }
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
