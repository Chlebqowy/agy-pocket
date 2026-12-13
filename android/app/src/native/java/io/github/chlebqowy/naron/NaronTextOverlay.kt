package io.github.chlebqowy.naron

import android.app.Activity
import android.content.res.ColorStateList
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.os.Build
import android.text.Layout
import android.text.Selection
import android.text.Spannable
import android.text.SpannableString
import android.text.TextPaint
import android.text.style.BackgroundColorSpan
import android.text.style.ForegroundColorSpan
import android.text.style.LineHeightSpan
import android.text.style.MetricAffectingSpan
import android.text.style.StrikethroughSpan
import android.text.style.UnderlineSpan
import android.util.TypedValue
import android.view.View
import android.widget.FrameLayout
import android.widget.TextView
import androidx.annotation.RequiresApi

/**
 * **This is a native [TextView] overlaid on the egui conversation text**, not egui. It redraws one
 * text block so selection is Android's own. Rust side: `android-egui/src/native_text_overlay.rs`.
 *
 * FONT PARITY: face, weight, size, line height, wrap width, letter spacing, kerning, ligatures,
 * hinting, italics and decorations must all equal what egui draws, or the text jumps or re-wraps
 * when this appears. Change one side's fonts and you must change the other. See "Conversation
 * text overlay" in ARCHITECTURE.md.
 */
@RequiresApi(Build.VERSION_CODES.P)
class NaronTextOverlay(
    private val activity: Activity,
    private val layer: FrameLayout,
    private val sans: Typeface,
    private val geometric: Typeface,
    private val mono: Typeface,
) {
    private var view: TextView? = null
    private var content: Any? = null

    /** Sets the face directly on the paint, so Android's Bold text setting is not added on top
     *  of the weight egui chose. */
    private class FaceSpan(val face: Typeface, val size: Float, val spacing: Float, val italic: Boolean) : MetricAffectingSpan() {
        override fun updateDrawState(paint: TextPaint) = apply(paint)
        override fun updateMeasureState(paint: TextPaint) = apply(paint)
        private fun apply(paint: TextPaint) {
            paint.typeface = face
            paint.textSize = size
            paint.letterSpacing = spacing / size
            // egui's synthetic italic is a skew of the upright face.
            paint.textSkewX = if (italic) -0.25f else 0f
        }
    }

    /** Every line, the first included, is [height] tall with the glyphs centred, as in egui. */
    private class RowHeight(val height: Int) : LineHeightSpan {
        override fun chooseHeight(text: CharSequence, start: Int, end: Int, spanstartv: Int, lineHeight: Int, fm: Paint.FontMetricsInt) {
            val extra = height - (fm.descent - fm.ascent)
            fm.ascent -= extra / 2
            fm.descent = fm.ascent + height
            fm.top = fm.ascent
            fm.bottom = fm.descent
        }
    }

    private fun styled(text: String, runs: IntArray, lineHeight: Int, systemFont: Boolean): SpannableString {
        val out = SpannableString(text)
        for (i in runs.indices step 8) {
            val start = runs[i].coerceIn(0, text.length)
            val end = runs[i + 1].coerceIn(start, text.length)
            val flags = runs[i + 5]
            val isMono = flags and 1 != 0
            val isGeometric = flags and 16 != 0
            val family = if (systemFont) {
                if (isMono) Typeface.MONOSPACE else Typeface.DEFAULT
            } else if (isMono) {
                mono
            } else if (isGeometric) {
                geometric
            } else {
                sans
            }
            fun span(what: Any) = out.setSpan(what, start, end, Spannable.SPAN_EXCLUSIVE_EXCLUSIVE)
            span(FaceSpan(Typeface.create(family, runs[i + 4], false), runs[i + 6].toFloat(), runs[i + 7].toFloat(), flags and 2 != 0))
            span(ForegroundColorSpan(runs[i + 2]))
            if (runs[i + 3] != 0) span(BackgroundColorSpan(runs[i + 3]))
            if (flags and 4 != 0) span(UnderlineSpan())
            if (flags and 8 != 0) span(StrikethroughSpan())
        }
        if (lineHeight > 0) out.setSpan(RowHeight(lineHeight), 0, out.length, Spannable.SPAN_INCLUSIVE_INCLUSIVE)
        return out
    }

    private fun create(accent: Int): TextView = TextView(activity).apply {
        setTextIsSelectable(true)
        background = null
        setPadding(0, 0, 0, 0)
        includeFontPadding = false
        isFallbackLineSpacing = false
        // egui wraps greedily without hyphens.
        breakStrategy = Layout.BREAK_STRATEGY_SIMPLE
        hyphenationFrequency = Layout.HYPHENATION_FREQUENCY_NONE
        // Unrounded advances. Kerning and ligatures stay on, as in egui's shaper.
        paintFlags = paintFlags or Paint.SUBPIXEL_TEXT_FLAG or Paint.LINEAR_TEXT_FLAG
        fontFeatureSettings = null
        highlightColor = (accent and 0x00ffffff) or 0x66000000
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val tint = ColorStateList.valueOf(accent)
            textSelectHandle?.setTintList(tint)
            textSelectHandleLeft?.setTintList(tint)
            textSelectHandleRight?.setTintList(tint)
        }
        layer.addView(this, FrameLayout.LayoutParams(0, FrameLayout.LayoutParams.WRAP_CONTENT))
    }

    fun update(
        left: Int, top: Int, width: Int, visibleTop: Int, visibleBottom: Int, pressX: Int, pressY: Int,
        text: String, runs: IntArray, lineHeight: Int, accent: Int, systemFont: Boolean,
    ) = activity.runOnUiThread {
        val fresh = view == null
        val field = view ?: create(accent).also { view = it }
        val lp = field.layoutParams as FrameLayout.LayoutParams
        if (lp.leftMargin != left || lp.topMargin != top || lp.width != width) {
            lp.leftMargin = left
            lp.topMargin = top
            lp.width = width
            field.layoutParams = lp
        }
        val next = listOf(text, runs.toList(), lineHeight, systemFont)
        if (content != next) {
            content = next
            val start = field.selectionStart
            val end = field.selectionEnd
            if (runs.size >= 8) field.setTextSize(TypedValue.COMPLEX_UNIT_PX, runs[6].toFloat())
            field.setText(styled(text, runs, lineHeight, systemFont), TextView.BufferType.SPANNABLE)
            val spannable = field.text as? Spannable
            if (!fresh && spannable != null && start >= 0 && end >= 0) {
                Selection.setSelection(spannable, minOf(start, text.length), minOf(end, text.length))
            }
        }
        // Scrolled partly out of the transcript: show only the visible part.
        field.post {
            field.clipBounds = Rect(0, visibleTop - top, width, visibleBottom - top)
            field.visibility = if (top < visibleBottom && top + field.height > visibleTop) View.VISIBLE else View.INVISIBLE
            // The finger that long-pressed is on the egui surface, so start Android's selection here.
            if (fresh) {
                field.requestFocus()
                field.performLongClick(pressX.toFloat(), pressY.toFloat())
            }
        }
    }

    fun remove() = activity.runOnUiThread {
        view?.let { layer.removeView(it) }
        view = null
        content = null
    }
}
