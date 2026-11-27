package com.agypocket.app

import android.content.ClipData
import android.content.ClipboardManager
import android.graphics.Rect
import android.util.Log
import android.view.ActionMode
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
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

        /** Rust: the system closed the selection toolbar (item used, Back). */
        @JvmStatic
        external fun nativeMenuClosed()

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

    // ---- Selection toolbar (Cut / Copy / Paste / Select all), shown and moved by Rust ----

    private var selectionMode: ActionMode? = null
    private val selectionRect = Rect()
    private var menuHasSelection = false
    /** True while Rust itself closes the toolbar (not reported back as "closed by the user"). */
    private var closingFromRust = false

    private val selectionCallback = object : ActionMode.Callback2() {
        override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean = true

        override fun onPrepareActionMode(mode: ActionMode, menu: Menu): Boolean {
            menu.clear()
            // System strings, so labels follow the phone's language like any text field.
            if (menuHasSelection) {
                menu.add(Menu.NONE, android.R.id.cut, 0, android.R.string.cut)
                menu.add(Menu.NONE, android.R.id.copy, 1, android.R.string.copy)
            }
            val clipboard = getSystemService(ClipboardManager::class.java)
            if (clipboard?.hasPrimaryClip() == true) {
                menu.add(Menu.NONE, android.R.id.paste, 2, android.R.string.paste)
            }
            menu.add(Menu.NONE, android.R.id.selectAll, 3, android.R.string.selectAll)
            return true
        }

        override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
            val ic = inputConnection() ?: return false
            val clipboard = getSystemService(ClipboardManager::class.java)
            when (item.itemId) {
                android.R.id.copy, android.R.id.cut -> {
                    val text = ic.getSelectedText(0) ?: return true
                    clipboard?.setPrimaryClip(ClipData.newPlainText(null, text))
                    if (item.itemId == android.R.id.cut) ic.commitText("", 1)
                }
                android.R.id.paste -> {
                    val text = clipboard?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this@EguiActivity)
                    if (!text.isNullOrEmpty()) ic.commitText(text, 1)
                }
                android.R.id.selectAll -> ic.setSelection(0, ic.editable?.length ?: 0)
                else -> return false
            }
            publish(ic)
            // Select all keeps a selection, so Rust shows the toolbar again for it.
            mode.finish()
            return true
        }

        override fun onDestroyActionMode(mode: ActionMode) {
            if (selectionMode === mode) selectionMode = null
            if (!closingFromRust) nativeMenuClosed()
        }

        override fun onGetContentRect(mode: ActionMode, view: View, outRect: Rect) {
            outRect.set(selectionRect)
        }
    }

    /** Rust: show or move the toolbar above [left, top, right, bottom] (surface pixels). */
    @Suppress("unused") // called through JNI
    fun showSelectionMenu(left: Int, top: Int, right: Int, bottom: Int, hasSelection: Boolean) {
        runOnUiThread {
            selectionRect.set(left, top, right, bottom)
            val mode = selectionMode
            if (mode != null && menuHasSelection == hasSelection) {
                mode.invalidateContentRect()
                return@runOnUiThread
            }
            menuHasSelection = hasSelection
            if (mode != null) {
                mode.invalidate()
                mode.invalidateContentRect()
            } else {
                selectionMode = mSurfaceView?.startActionMode(selectionCallback, ActionMode.TYPE_FLOATING)
            }
        }
    }

    /** Rust: the selection is gone (or being dragged): hide the toolbar. */
    @Suppress("unused") // called through JNI
    fun hideSelectionMenu() {
        runOnUiThread {
            closingFromRust = true
            selectionMode?.finish()
            selectionMode = null
            closingFromRust = false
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
