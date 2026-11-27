package com.agypocket.app

import android.view.View
import androidx.core.view.WindowInsetsCompat
import com.google.androidgamesdk.GameActivity
import com.google.androidgamesdk.gametextinput.State

/**
 * Hosts the Rust-drawn (egui) UI: android-activity's GameActivity glue loads
 * `liborbit_egui.so` (manifest meta-data `android.app.lib_name`) and runs `android_main` on its
 * own thread. GameActivity (not NativeActivity) because it brings soft-keyboard / IME support.
 * Android-only features (Termux RUN_COMMAND, file intents, pickers) will be called from Rust
 * through JNI into small Kotlin helpers here (PLAN-egui-android.md A1, A8).
 */
class EguiActivity : GameActivity() {
    companion object {
        init {
            System.loadLibrary("orbit_egui")
        }

        /** Rust (`android-egui/src/lib.rs`): safe-area insets in physical pixels. */
        @JvmStatic
        external fun nativeOnInsets(left: Int, top: Int, right: Int, bottom: Int)

        /** Rust: repaint now (the IME changed the text; Fast mode doesn't redraw on its own). */
        @JvmStatic
        external fun nativeWake()
    }

    /** GameTextInput listener: every IME edit (typing, autocorrect, paste, composition). */
    override fun stateChanged(newState: State, dismissed: Boolean) {
        super.stateChanged(newState, dismissed)
        nativeWake()
    }

    /**
     * GameActivity always draws edge-to-edge (the backdrop fills the screen, under the system
     * bars). The UI itself keeps out of the system bars, display cutout and soft keyboard.
     */
    override fun onApplyWindowInsets(v: View, insets: WindowInsetsCompat): WindowInsetsCompat {
        val result = super.onApplyWindowInsets(v, insets)
        val types = WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or
            WindowInsetsCompat.Type.ime()
        val i = insets.getInsets(types)
        nativeOnInsets(i.left, i.top, i.right, i.bottom)
        return result
    }
}
