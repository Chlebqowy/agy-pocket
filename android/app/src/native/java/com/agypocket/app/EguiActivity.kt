package com.agypocket.app

import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.text.Editable
import android.text.InputType
import android.text.Spannable
import android.text.TextWatcher
import android.text.method.PasswordTransformationMethod
import android.text.style.ForegroundColorSpan
import android.util.Base64
import android.util.TypedValue
import org.json.JSONObject
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.MimeTypeMap
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.Toast
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.core.view.WindowInsetsCompat
import com.google.androidgamesdk.GameActivity
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

/**
 * Hosts the Rust-drawn (egui) UI: android-activity's GameActivity glue loads
 * `liborbit_egui.so` (manifest meta-data `android.app.lib_name`) and runs `android_main` on its
 * own thread. Android-only features are called from Rust through JNI into small Kotlin helpers
 * here: Termux control ([startTermuxBridge], [bootstrapTermux], [openTermux], shared with the
 * WebView app through [Termux]), the clipboard; later file intents and pickers (PLAN A8).
 *
 * Text input: every text field is a native [EditText] in [fieldLayer], laid over the egui
 * surface and positioned/styled by Rust (`android-egui/src/text_field.rs`) through
 * [updateField] / [setFieldText] / [removeField]; edits, focus, size and the Done key go back
 * through the `nativeField*` functions. So text editing is Android's own (handles, toolbar,
 * magnifier, double-tap, shortcuts, autofill, every keyboard). The overlay has no background
 * and only its fields take touches, so everything else reaches the egui surface below.
 */
class EguiActivity : GameActivity() {
    companion object {
        init {
            System.loadLibrary("orbit_egui")
        }

        /** Rust (`android-egui/src/platform.rs`): safe-area insets in physical pixels. */
        @JvmStatic external fun nativeOnInsets(left: Int, top: Int, right: Int, bottom: Int)
        @JvmStatic external fun nativeOnTypography(scale: Float, weightAdjustment: Int)

        @JvmStatic external fun nativeFieldText(key: Int, text: String)
        @JvmStatic external fun nativeFieldFocus(key: Int, focused: Boolean)
        /** Text layout height and line height, physical pixels (multiline fields grow). */
        @JvmStatic external fun nativeFieldHeights(key: Int, layoutHeight: Int, lineHeight: Int)
        /** The keyboard's action key (Done) on a single-line field. */
        @JvmStatic external fun nativeFieldSubmit(key: Int)
        /** 1-based logical cursor line in code mode. */
        @JvmStatic external fun nativeFieldCursorLine(key: Int, line: Int)
    }

    private lateinit var fieldLayer: FrameLayout
    private val fields = HashMap<Int, EditText>()

    /** The web UI's fonts (`--font-sans` Inter, `--font-mono` JetBrains Mono), shipped as APK
     *  assets by Gradle from `android-egui/assets/fonts`; system fonts if they're missing. */
    private val interTypeface: Typeface by lazy {
        runCatching { Typeface.createFromAsset(assets, "fonts/Inter-Regular.ttf") }.getOrDefault(Typeface.DEFAULT)
    }
    private val monoTypeface: Typeface by lazy {
        runCatching { Typeface.createFromAsset(assets, "fonts/JetBrainsMono-Regular.ttf") }.getOrDefault(Typeface.MONOSPACE)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        reportTypography(resources.configuration)
        fieldLayer = FrameLayout(this)
        addContentView(fieldLayer, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        // Orbit Native is its own app (com.orbit.app): it needs its own RUN_COMMAND grant.
        if (ContextCompat.checkSelfPermission(this, Termux.PERMISSION_RUN) != PackageManager.PERMISSION_GRANTED) {
            ActivityCompat.requestPermissions(this, arrayOf(Termux.PERMISSION_RUN), 1001)
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        reportTypography(newConfig)
    }

    private fun reportTypography(config: Configuration) {
        val adjustment = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
            config.fontWeightAdjustment != Configuration.FONT_WEIGHT_ADJUSTMENT_UNDEFINED
        ) config.fontWeightAdjustment else 0
        nativeOnTypography(config.fontScale, adjustment)
    }

    /** Rust: start (or restart) the Termux bridge. False if the command couldn't be sent. */
    @Suppress("unused") // called through JNI
    fun startTermuxBridge(restart: Boolean): Boolean = Termux.startBridge(this, restart)

    /** Rust: first-time Termux setup with the bundled bridge; opens Termux. */
    @Suppress("unused") // called through JNI
    fun bootstrapTermux(): Boolean = Termux.bootstrap(this)

    @Suppress("unused") // called through JNI
    fun openTermux(): Boolean = Termux.open(this)

    /** Rust: whether this app may send Termux RUN_COMMAND intents. */
    @Suppress("unused") // called through JNI
    fun hasTermuxPermission(): Boolean =
        ContextCompat.checkSelfPermission(this, Termux.PERMISSION_RUN) == PackageManager.PERMISSION_GRANTED

    /** Rust: bundled bridge build tag (`assets/bridge/bridge-version.txt`). */
    @Suppress("unused") // called through JNI
    fun getAppBuildTag(): String = Termux.bundledBuildTag(this)

    /** Rust: JSON map of bundled bridge assets filename -> base64 for `bridge:update_files`. */
    @Suppress("unused") // called through JNI
    fun getBundledBridgeJson(): String = try {
        val obj = JSONObject()
        val names = assets.list("bridge") ?: emptyArray()
        for (name in names) {
            val bytes = assets.open("bridge/$name").use { it.readBytes() }
            obj.put(name, Base64.encodeToString(bytes, Base64.NO_WRAP))
        }
        obj.toString()
    } catch (_: Exception) {
        "{}"
    }

    @Suppress("unused") // called through JNI
    fun copyToClipboard(text: String) {
        runOnUiThread { Termux.copyToClipboard(this, text) }
    }

    @Suppress("unused") // called through JNI
    fun openUrl(url: String): Boolean {
        val clean = url.trim()
        if (!clean.startsWith("http://") && !clean.startsWith("https://")) return false
        runOnUiThread {
            try {
                startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(clean)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            } catch (_: Exception) {}
        }
        return true
    }

    @Suppress("unused") // called through JNI
    fun moveAppToBack() {
        runOnUiThread { moveTaskToBack(true) }
    }

    /** Rust (PLAN E2): dismiss focused native EditText / soft keyboard; true if one was active. */
    @Suppress("unused") // called through JNI
    fun hideSoftKeyboard(): Boolean {
        val focused = fields.values.firstOrNull { it.hasFocus() } ?: currentFocus
        if (focused == null) return false
        runOnUiThread {
            getSystemService(InputMethodManager::class.java)?.hideSoftInputFromWindow(focused.windowToken, 0)
            focused.clearFocus()
        }
        return true
    }

    /** Rust (PLAN A9): open the hybrid WebView activity for Editor, Shell, or TUI tabs. */
    @Suppress("unused") // called through JNI
    fun openWebTab(tab: String, backend: String, file: String, editorMode: String): Boolean {
        runOnUiThread {
            try {
                val intent = Intent(this, MainActivity::class.java).apply {
                    putExtra("orbit_tab", tab)
                    putExtra("orbit_backend", backend)
                    putExtra("orbit_file", file)
                    putExtra("orbit_editor_mode", editorMode)
                }
                startActivity(intent)
            } catch (e: Exception) {
                Toast.makeText(this, "Could not open $tab tab: ${e.message}", Toast.LENGTH_SHORT).show()
            }
        }
        return true
    }

    /** Rust (PLAN A8): download a file from the bridge and open it in the default Android app. */
    @Suppress("unused") // called through JNI
    fun openRemoteFile(downloadUrl: String, fileName: String, mimeType: String, authToken: String): Boolean {
        Thread {
            try {
                val conn = (URL(downloadUrl).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 8000
                    readTimeout = 20000
                    if (authToken.isNotBlank()) {
                        setRequestProperty("Authorization", "Bearer $authToken")
                    }
                }
                val code = conn.responseCode
                if (code !in 200..299) throw RuntimeException("HTTP $code")
                val safeName = fileName.replace(Regex("[^A-Za-z0-9._-]"), "_").ifBlank { "file.txt" }
                val dir = File(cacheDir, "shared").apply { mkdirs() }
                val outFile = File(dir, safeName)
                conn.inputStream.use { input ->
                    outFile.outputStream().use { output -> input.copyTo(output) }
                }
                conn.disconnect()

                val uri = FileProvider.getUriForFile(this, "${packageName}.fileprovider", outFile)
                val ext = safeName.substringAfterLast('.', "").lowercase()
                val guessed = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext)
                val resolvedMime = when {
                    mimeType.isNotBlank() && mimeType != "application/octet-stream" -> mimeType
                    !guessed.isNullOrBlank() -> guessed
                    else -> "text/plain"
                }
                val intent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(uri, resolvedMime)
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                try {
                    startActivity(intent)
                } catch (_: Exception) {
                    val fallback = Intent(Intent.ACTION_VIEW).apply {
                        setDataAndType(uri, "*/*")
                        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    startActivity(Intent.createChooser(fallback, "Open $safeName").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                }
            } catch (e: Exception) {
                runOnUiThread {
                    Toast.makeText(this, "Could not open file: ${e.message}", Toast.LENGTH_LONG).show()
                }
            }
        }.start()
        return true
    }

    /** Native EditText with a 60fps scroll-locked line-number gutter, orbital focused-line prompt aura, and live syntax spans for code mode. */
    private inner class OrbitCodeEditText(ctx: android.content.Context) : EditText(ctx) {
        var fieldKey: Int = -1
        var codeMode: Boolean = false
        var accentColor: Int = Color.rgb(0x4f, 0xa8, 0xff)
        var isLightTheme: Boolean = false
        private var lastReportedLine: Int = -1
        private var highlighting = false
        private val gutterPaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val gutterBgPaint = Paint()
        private val lineBgPaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val dividerPaint = Paint()
        private val syntaxGradPaint = Paint()
        private val bandRect = RectF()
        private val railRect = RectF()
        private val haloRect = RectF()
        private val edgeRect = RectF()

        private fun dp(v: Float): Float = v * resources.displayMetrics.density

        private fun gutterWidthPx(): Float {
            gutterPaint.textSize = textSize * 0.90f
            gutterPaint.typeface = typeface
            return maxOf(dp(24f), gutterPaint.measureText("999") + dp(8f))
        }

        fun updateCodePadding() {
            val leftPad = if (codeMode) (gutterWidthPx() + dp(4f)).toInt() else 0
            if (paddingLeft != leftPad) {
                setPadding(leftPad, if (codeMode) dp(4f).toInt() else 0, if (codeMode) dp(4f).toInt() else 0, if (codeMode) dp(8f).toInt() else 0)
            }
        }

        fun configureCodeMode(enable: Boolean, accent: Int, textColour: Int) {
            val light = (Color.red(textColour) * 299 + Color.green(textColour) * 587 + Color.blue(textColour) * 114) / 1000 < 128
            val changed = (codeMode != enable) || (accentColor != accent) || (isLightTheme != light)
            codeMode = enable
            accentColor = accent
            isLightTheme = light
            updateCodePadding()
            if (changed) {
                if (enable) applySyntaxHighlight(text) else clearSyntaxHighlight(text)
                invalidate()
            }
        }

        fun clearSyntaxHighlight(ed: Editable?) {
            if (ed == null || highlighting) return
            highlighting = true
            try {
                for (sp in ed.getSpans(0, ed.length, ForegroundColorSpan::class.java)) ed.removeSpan(sp)
            } finally {
                highlighting = false
            }
        }

        fun applySyntaxHighlight(ed: Editable?) {
            if (!codeMode || ed == null || highlighting || ed.length > 60_000) return
            highlighting = true
            try {
                for (sp in ed.getSpans(0, ed.length, ForegroundColorSpan::class.java)) ed.removeSpan(sp)
                val src = ed.toString()
                val cComment = if (isLightTheme) Color.rgb(0x6e, 0x77, 0x81) else Color.rgb(0x6b, 0x7c, 0x99)
                val cString = if (isLightTheme) Color.rgb(0x0a, 0x7a, 0x42) else Color.rgb(0x86, 0xef, 0xac)
                val cKeyword = if (isLightTheme) Color.rgb(0x82, 0x30, 0xc2) else Color.rgb(0xc0, 0x84, 0xfc)
                val cNumber = if (isLightTheme) Color.rgb(0xb4, 0x53, 0x09) else Color.rgb(0xfb, 0xbf, 0x24)
                val cType = if (isLightTheme) Color.rgb(0x03, 0x69, 0xa1) else Color.rgb(0x67, 0xe8, 0xf9)
                val cAttr = if (isLightTheme) Color.rgb(0xc2, 0x41, 0x0c) else Color.rgb(0xfb, 0x92, 0x3c)
                fun span(s: Int, e: Int, col: Int) {
                    if (e > s) ed.setSpan(ForegroundColorSpan(col), s, e, Spannable.SPAN_EXCLUSIVE_EXCLUSIVE)
                }
                val kw = Regex("\\b(fn|let|mut|pub|struct|enum|impl|trait|use|mod|crate|self|Self|super|where|if|else|match|for|while|loop|break|continue|return|async|await|const|static|type|as|in|ref|move|unsafe|extern|import|export|from|default|function|class|extends|interface|var|new|try|catch|finally|throw|def|lambda|pass|with|yield|raise|True|False|None|true|false|null|undefined|Some|Ok|Err)\\b")
                val num = Regex("\\b(0x[0-9a-fA-F_]+|\\d[\\d_]*(\\.\\d[\\d_]*)?)\\b")
                val typ = Regex("\\b[A-Z][A-Za-z0-9_]*\\b")
                val attr = Regex("(#\\[[^\\]]*\\]|@[A-Za-z_][A-Za-z0-9_]*)")
                val str = Regex("\"([^\"\\\\]|\\\\.)*\"|'([^'\\\\]|\\\\.)*'|`([^`\\\\]|\\\\.)*`")
                val cmt = Regex("(//[^\\n]*|/\\*[\\s\\S]*?\\*/|(?<=^|[\\s;])#[^\\n]*)", RegexOption.MULTILINE)
                for (m in typ.findAll(src)) span(m.range.first, m.range.last + 1, cType)
                for (m in num.findAll(src)) span(m.range.first, m.range.last + 1, cNumber)
                for (m in kw.findAll(src)) span(m.range.first, m.range.last + 1, cKeyword)
                for (m in attr.findAll(src)) span(m.range.first, m.range.last + 1, cAttr)
                for (m in str.findAll(src)) span(m.range.first, m.range.last + 1, cString)
                for (m in cmt.findAll(src)) span(m.range.first, m.range.last + 1, cComment)
            } finally {
                highlighting = false
            }
        }

        override fun onSelectionChanged(selStart: Int, selEnd: Int) {
            super.onSelectionChanged(selStart, selEnd)
            if (codeMode) {
                if (fieldKey >= 0 && selStart >= 0) {
                    val src = text
                    if (src != null) {
                        val end = selStart.coerceAtMost(src.length)
                        var line = 1
                        for (i in 0 until end) {
                            if (src[i] == '\n') line++
                        }
                        if (line != lastReportedLine) {
                            lastReportedLine = line
                            nativeFieldCursorLine(fieldKey, line)
                        }
                    }
                }
                invalidate()
            }
        }

        private fun blendColor(c: Int, target: Int, t: Float): Int {
            val r = (Color.red(c) + (Color.red(target) - Color.red(c)) * t).toInt().coerceIn(0, 255)
            val g = (Color.green(c) + (Color.green(target) - Color.green(c)) * t).toInt().coerceIn(0, 255)
            val b = (Color.blue(c) + (Color.blue(target) - Color.blue(c)) * t).toInt().coerceIn(0, 255)
            return Color.rgb(r, g, b)
        }

        private fun withAlpha(c: Int, alphaFrac: Float): Int =
            Color.argb((alphaFrac * 255f).toInt().coerceIn(0, 255), Color.red(c), Color.green(c), Color.blue(c))

        override fun onDraw(canvas: Canvas) {
            if (!codeMode) {
                super.onDraw(canvas)
                return
            }
            val lay = layout
            val gutterW = gutterWidthPx()
            val sx = scrollX.toFloat()
            val sy = scrollY.toFloat()
            val selMin = minOf(selectionStart, selectionEnd).coerceIn(0, text.length)
            val selMax = maxOf(selectionStart, selectionEnd).coerceIn(0, text.length)
            val selStartLine = if (lay != null && selectionStart >= 0) lay.getLineForOffset(selMin) else -1
            val selEndLine = if (lay != null && selectionEnd >= 0) lay.getLineForOffset(selMax) else selStartLine

            // 1. Orbital prompt aura behind focused/selected line(s) (matches terminal.rs::paint_prompt_effect)
            if (lay != null && selStartLine >= 0 && selStartLine < lay.lineCount) {
                val endL = selEndLine.coerceIn(selStartLine, lay.lineCount - 1)
                val top = lay.getLineTop(selStartLine) + totalPaddingTop.toFloat() - dp(1.5f)
                val bot = lay.getLineBottom(endL) + totalPaddingTop.toFloat() + dp(1.5f)
                val left = sx + gutterW + dp(2f)
                val right = sx + width.toFloat() - dp(2f)
                if (right > left + dp(4f) && bot > top + dp(2f)) {
                    val radius = dp(6f)
                    val a1 = accentColor
                    val a0 = blendColor(a1, Color.WHITE, if (isLightTheme) 0.08f else 0.20f)
                    val a2 = blendColor(a1, Color.WHITE, if (isLightTheme) 0.16f else 0.34f)
                    bandRect.set(left, top, right, bot)

                    // 1a. Base agent-tinted horizontal aura band
                    lineBgPaint.shader = LinearGradient(
                        left, top, right, top,
                        intArrayOf(withAlpha(a0, 0.16f), withAlpha(a1, 0.08f), withAlpha(a2, 0.03f)),
                        floatArrayOf(0f, 0.45f, 1f),
                        Shader.TileMode.CLAMP,
                    )
                    canvas.drawRoundRect(bandRect, radius, radius, lineBgPaint)

                    // 1b. Soft cursor-tracking halo centered under the caret
                    val haloW = dp(56f)
                    val rawCursorX = lay.getPrimaryHorizontal(selMin) + totalPaddingLeft.toFloat()
                    val haloCx = rawCursorX.coerceIn(left + dp(8f), right - dp(8f))
                    val hLeft = (haloCx - haloW * 0.5f).coerceAtLeast(left)
                    val hRight = (haloCx + haloW * 0.5f).coerceAtMost(right)
                    if (hRight > hLeft + dp(2f)) {
                        haloRect.set(hLeft, top, hRight, bot)
                        lineBgPaint.shader = LinearGradient(
                            hLeft, top, hRight, top,
                            intArrayOf(Color.TRANSPARENT, withAlpha(a0, 0.18f), Color.TRANSPARENT),
                            floatArrayOf(0f, 0.5f, 1f),
                            Shader.TileMode.CLAMP,
                        )
                        canvas.drawRoundRect(haloRect, radius, radius, lineBgPaint)
                    }

                    // 1c. Subtle top & bottom luminous hairlines
                    val eLeft = left + dp(6f)
                    val eRight = (right - dp(6f)).coerceAtLeast(eLeft)
                    val lineH = dp(1f)
                    if (eRight > eLeft) {
                        lineBgPaint.shader = LinearGradient(
                            eLeft, top, eRight, top,
                            intArrayOf(withAlpha(a0, 0.26f), withAlpha(a1, 0.15f), Color.TRANSPARENT),
                            floatArrayOf(0f, 0.55f, 1f),
                            Shader.TileMode.CLAMP,
                        )
                        edgeRect.set(eLeft, top, eRight, top + lineH)
                        canvas.drawRect(edgeRect, lineBgPaint)
                        edgeRect.set(eLeft, bot - lineH, eRight, bot)
                        canvas.drawRect(edgeRect, lineBgPaint)
                    }

                    // 1d. Left vertical gradient orbital accent rail
                    val rInsetY = dp(3f)
                    val rTop = top + rInsetY
                    val rBot = (bot - rInsetY).coerceAtLeast(rTop + dp(4f))
                    railRect.set(left + dp(1f), rTop, left + dp(3.5f), rBot)
                    lineBgPaint.shader = LinearGradient(
                        railRect.left, rTop, railRect.left, rBot,
                        intArrayOf(a0, a1),
                        null,
                        Shader.TileMode.CLAMP,
                    )
                    canvas.drawRoundRect(railRect, dp(1.25f), dp(1.25f), lineBgPaint)
                    lineBgPaint.shader = null
                }
            }

            // 2. Draw native text, selection, and cursor
            super.onDraw(canvas)

            // 2b. Subtle theme/agent-harmonized diagonal syntax gradient (derived strictly from accentColor so it never muddies terracotta/purple themes with cyan/green)
            val rA = Color.red(accentColor)
            val gA = Color.green(accentColor)
            val bA = Color.blue(accentColor)
            val c1 = Color.argb(if (isLightTheme) 24 else 30, rA, gA, bA)
            val c2 = Color.argb(if (isLightTheme) 10 else 14, (rA + 255) / 2, (gA + 255) / 2, (bA + 255) / 2)
            val c3 = Color.argb(0, rA, gA, bA)
            syntaxGradPaint.shader = LinearGradient(
                sx + gutterW, sy,
                sx + width.toFloat(), sy + height.toFloat(),
                intArrayOf(c1, c2, c3),
                floatArrayOf(0f, 0.55f, 1f),
                Shader.TileMode.CLAMP,
            )
            canvas.drawRect(sx + gutterW, sy, sx + width.toFloat(), sy + height.toFloat(), syntaxGradPaint)

            // 3. Draw scroll-locked gutter + line numbers on top of the left margin
            gutterBgPaint.color = if (isLightTheme) Color.argb(235, 0xe8, 0xec, 0xf7) else Color.argb(235, 0x0f, 0x13, 0x24)
            canvas.drawRect(sx, sy, sx + gutterW, sy + height.toFloat(), gutterBgPaint)
            dividerPaint.color = if (isLightTheme) Color.argb(45, 0x16, 0x1a, 0x33) else Color.argb(38, 0xff, 0xff, 0xff)
            dividerPaint.strokeWidth = dp(1f)
            canvas.drawLine(sx + gutterW, sy, sx + gutterW, sy + height.toFloat(), dividerPaint)

            if (lay != null) {
                val firstVis = lay.getLineForVertical((scrollY - totalPaddingTop).coerceAtLeast(0))
                val lastVis = lay.getLineForVertical((scrollY + height - totalPaddingTop).coerceAtLeast(0))
                val src = text
                // Compute logical 1-based line number at firstVis
                var logicalLine = 1
                val firstStart = lay.getLineStart(firstVis)
                for (i in 0 until firstStart.coerceAtMost(src.length)) {
                    if (src[i] == '\n') logicalLine++
                }
                val mutedCol = if (isLightTheme) Color.argb(140, 0x16, 0x1a, 0x33) else Color.argb(135, 0xd8, 0xe2, 0xff)
                gutterPaint.textSize = textSize * 0.90f
                gutterPaint.textAlign = Paint.Align.RIGHT
                for (vLine in firstVis..lastVis) {
                    val start = lay.getLineStart(vLine)
                    val isLogicalStart = (vLine == 0) || (start > 0 && start - 1 < src.length && src[start - 1] == '\n')
                    if (vLine > firstVis && isLogicalStart) logicalLine++
                    if (isLogicalStart) {
                        val isSelected = selStartLine >= 0 && vLine in selStartLine..selEndLine
                        gutterPaint.typeface = if (isSelected) Typeface.create(typeface, Typeface.BOLD) else typeface
                        gutterPaint.color = if (isSelected) accentColor else mutedCol
                        val base = lay.getLineBaseline(vLine) + totalPaddingTop.toFloat()
                        canvas.drawText(logicalLine.toString(), sx + gutterW - dp(4f), base, gutterPaint)
                    }
                }
            }
        }
    }

    private fun createField(key: Int): EditText = OrbitCodeEditText(this).apply {
        fieldKey = key
        background = null
        setPadding(0, 0, 0, 0)
        gravity = Gravity.TOP or Gravity.START
        addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
            override fun afterTextChanged(s: Editable?) {
                if (codeMode) applySyntaxHighlight(s)
                nativeFieldText(key, s?.toString() ?: "")
                post { reportHeights(key, this@apply) }
            }
        })
        setOnFocusChangeListener { _, hasFocus -> nativeFieldFocus(key, hasFocus) }
        setOnEditorActionListener { _, actionId, _ ->
            if (actionId == EditorInfo.IME_ACTION_DONE) {
                nativeFieldSubmit(key)
                true
            } else {
                false
            }
        }
        addOnLayoutChangeListener { v, _, _, _, _, _, _, _, _ -> reportHeights(key, v as EditText) }
        fieldLayer.addView(this, FrameLayout.LayoutParams(0, 0))
    }

    private fun reportHeights(key: Int, field: EditText) {
        val layout = field.layout ?: return
        nativeFieldHeights(key, layout.height + field.totalPaddingTop + field.totalPaddingBottom, field.lineHeight)
    }

    /** Rust: create or move/restyle field [key]. Rect and visible band in surface pixels. */
    @Suppress("unused") // called through JNI
    fun updateField(
        key: Int, left: Int, top: Int, width: Int, height: Int, visibleTop: Int, visibleBottom: Int,
        multiline: Boolean, hint: String, textSizePx: Float, textColour: Int, hintColour: Int, accent: Int,
        kind: Int, systemFont: Boolean,
    ) {
        runOnUiThread {
            val field = fields.getOrPut(key) { createField(key) }
            (field.layoutParams as FrameLayout.LayoutParams).let { lp ->
                if (lp.leftMargin != left || lp.topMargin != top || lp.width != width || lp.height != height) {
                    lp.leftMargin = left
                    lp.topMargin = top
                    lp.width = width
                    lp.height = height
                    field.layoutParams = lp
                }
            }
            // Partly scrolled out of its egui scroll area: show only the visible band.
            field.clipBounds = if (visibleTop > top || visibleBottom < top + height) {
                Rect(0, visibleTop - top, width, visibleBottom - top)
            } else {
                null
            }
            field.visibility = if (visibleBottom > visibleTop) View.VISIBLE else View.INVISIBLE
            // kind (Rust `FieldKind`): 0 text, 1 URL, 2 secret (token/password), 3 code
            val type = when (kind) {
                1 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
                2 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
                3 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or
                    (if (multiline) InputType.TYPE_TEXT_FLAG_MULTI_LINE else 0)
                else -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or
                    InputType.TYPE_TEXT_FLAG_AUTO_CORRECT or (if (multiline) InputType.TYPE_TEXT_FLAG_MULTI_LINE else 0)
            }
            if (field.inputType != type) {
                field.inputType = type
                field.isSingleLine = !multiline
                // setSingleLine replaces the transformation, so the dots go back on after it
                field.transformationMethod = if (kind == 2) PasswordTransformationMethod.getInstance() else null
                field.imeOptions = if (multiline) EditorInfo.IME_ACTION_NONE else EditorInfo.IME_ACTION_DONE
                field.gravity = if (kind == 3 && multiline) (Gravity.TOP or Gravity.START) else (Gravity.CENTER_VERTICAL or Gravity.START)
            }
            if (field is OrbitCodeEditText) {
                field.configureCodeMode(kind == 3 && multiline, accent, textColour)
            }
            // Settings -> Font: Orbit (Inter / JetBrains Mono) or System (Roboto / monospace)
            val face = when {
                kind == 3 && systemFont -> Typeface.MONOSPACE
                kind == 3 -> monoTypeface
                systemFont -> Typeface.DEFAULT
                else -> interTypeface
            }
            if (field.typeface != face) field.typeface = face
            if (field.hint?.toString() != hint) field.hint = hint
            if (field.textSize != textSizePx) {
                field.setTextSize(TypedValue.COMPLEX_UNIT_PX, textSizePx)
                if (field is OrbitCodeEditText && field.codeMode) {
                    field.updateCodePadding()
                }
            }
            if (field.currentTextColor != textColour) field.setTextColor(textColour)
            if (field.currentHintTextColor != hintColour) field.setHintTextColor(hintColour)
            applyAccent(field, accent)
        }
    }

    private val fieldAccent = HashMap<EditText, Int>()

    /** Cursor, selection handles and highlight in the agent's accent colour. */
    private fun applyAccent(field: EditText, accent: Int) {
        if (fieldAccent[field] == accent) return
        fieldAccent[field] = accent
        field.highlightColor = Color.argb(0x66, Color.red(accent), Color.green(accent), Color.blue(accent))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val density = resources.displayMetrics.density
            field.textCursorDrawable = GradientDrawable().apply {
                setColor(accent)
                setSize((2 * density).toInt(), 0)
            }
            val tint = ColorStateList.valueOf(accent)
            field.textSelectHandle?.setTintList(tint)
            field.textSelectHandleLeft?.setTintList(tint)
            field.textSelectHandleRight?.setTintList(tint)
        }
    }

    /** Rust: the app changed the text (e.g. cleared it after Send); cursor goes to the end. */
    @Suppress("unused") // called through JNI
    fun setFieldText(key: Int, text: String) {
        runOnUiThread {
            val field = fields.getOrPut(key) { createField(key) }
            if (field.text.toString() != text) {
                field.setText(text)
                field.setSelection(text.length)
            }
        }
    }

    /** Rust: focus the new inline rename field and open the Android keyboard. */
    @Suppress("unused") // called through JNI
    fun focusField(key: Int) {
        runOnUiThread {
            val field = fields[key] ?: return@runOnUiThread
            field.post {
                if (fields[key] === field && field.requestFocus()) {
                    field.setSelection(field.length())
                    getSystemService(InputMethodManager::class.java)?.showSoftInput(field, InputMethodManager.SHOW_IMPLICIT)
                }
            }
        }
    }

    /** Rust: the field isn't drawn any more. */
    @Suppress("unused") // called through JNI
    fun removeField(key: Int) {
        runOnUiThread {
            val field = fields.remove(key) ?: return@runOnUiThread
            fieldAccent.remove(field)
            if (field.hasFocus()) {
                getSystemService(InputMethodManager::class.java)?.hideSoftInputFromWindow(field.windowToken, 0)
            }
            fieldLayer.removeView(field)
        }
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
