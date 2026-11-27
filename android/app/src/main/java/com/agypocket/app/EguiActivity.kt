package com.agypocket.app

import android.util.Log
import android.view.KeyEvent
import android.view.View
import androidx.core.view.WindowInsetsCompat
import com.google.androidgamesdk.GameActivity
import com.google.androidgamesdk.gametextinput.InputConnection
import com.google.androidgamesdk.gametextinput.State
import java.lang.reflect.Method

/**
 * Hosts the Rust-drawn (egui) UI: android-activity's GameActivity glue loads
 * `liborbit_egui.so` (manifest meta-data `android.app.lib_name`) and runs `android_main` on its
 * own thread. GameActivity (not NativeActivity) because it brings soft-keyboard / IME support.
 * Android-only features (Termux RUN_COMMAND, file intents, pickers) will be called from Rust
 * through JNI into small Kotlin helpers here (PLAN-egui-android.md A1, A8).
 *
 * Keyboard: GameTextInput (games-activity 4.4.0) restarts the input connection after every key
 * event it handles and on every state update, which cancels the keyboard's key repeat (held
 * backspace) and composition. The two places below do the same work without the restart. The
 * members they need are private or package-private, so they are reached by reflection;
 * recheck them when upgrading games-activity.
 */
class EguiActivity : GameActivity() {
    companion object {
        private const val TAG = "orbit-egui"

        init {
            System.loadLibrary("orbit_egui")
        }

        /** Rust (`android-egui/src/platform.rs`): safe-area insets in physical pixels. */
        @JvmStatic
        external fun nativeOnInsets(left: Int, top: Int, right: Int, bottom: Int)

        /** Rust: repaint now (the IME changed the text; Fast mode doesn't redraw on its own). */
        @JvmStatic
        external fun nativeWake()

        private fun privateMethod(name: String, vararg params: Class<*>): Method? = try {
            InputConnection::class.java.getDeclaredMethod(name, *params).apply { isAccessible = true }
        } catch (e: ReflectiveOperationException) {
            Log.w(TAG, "GameTextInput internals changed: no $name", e)
            null
        }

        private val processKeyEvent by lazy { privateMethod("processKeyEvent", KeyEvent::class.java) }
        private val stateUpdated by lazy { privateMethod("stateUpdated") }
        private val immUpdateSelection by lazy { privateMethod("immUpdateSelection") }
    }

    /** GameTextInput's connection for the egui surface, while the keyboard is in use. */
    private fun inputConnection(): InputConnection? = try {
        val view = mSurfaceView
        view?.javaClass?.getDeclaredField("mInputConnection")?.apply { isAccessible = true }?.get(view) as? InputConnection
    } catch (e: ReflectiveOperationException) {
        Log.w(TAG, "GameTextInput internals changed: no mInputConnection", e)
        null
    }

    /** Tell GameTextInput's listeners (native state + Rust) and the keyboard about a change. */
    private fun publish(ic: InputConnection) {
        stateUpdated?.invoke(ic)
        immUpdateSelection?.invoke(ic)
    }

    /**
     * Called from Rust when the user moves the cursor or selects inside the focused field:
     * moves the IME's selection without the restart that GameActivity.setTextInputState does.
     */
    @Suppress("unused") // called through JNI
    fun setImeSelection(start: Int, end: Int) {
        runOnUiThread {
            val ic = inputConnection() ?: return@runOnUiThread
            ic.setSelection(start, end)
            publish(ic)
        }
    }

    /**
     * Keys the keyboard sends as key events (backspace, enter, arrows, some characters) are
     * handled here exactly like GameTextInput's own key listener does, minus its restartInput()
     * (which made held backspace delete only one character).
     */
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val ic = inputConnection()
        val process = processKeyEvent
        if (ic != null && process != null && ic.softKeyboardActive) {
            if (process.invoke(ic, event) as Boolean) {
                publish(ic)
                return true
            }
        }
        return super.dispatchKeyEvent(event)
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
