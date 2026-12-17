package io.github.chlebqowy.naron

import android.content.ContentResolver
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import java.io.ByteArrayOutputStream
import java.io.IOException

/**
 * A chosen picture as a PNG or JPEG the agents accept: any format Android reads (HEIC too), upright,
 * at most [MAX_SIDE] pixels a side. Encoding it again also drops its metadata, such as the location.
 */
internal object PickedImage {
    private const val MAX_SIDE = 2000
    /** The bridge hands larger files to the agent as a path only (`IMAGE_INLINE_MAX_BYTES`). */
    private const val MAX_BYTES = 3_500_000

    fun read(resolver: ContentResolver, uri: Uri): Pair<String, ByteArray> {
        val bitmap = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) decode(resolver, uri) else decodeOld(resolver, uri)
        val bytes = if (resolver.getType(uri) == "image/png") encodePng(bitmap) ?: encodeJpeg(bitmap) else encodeJpeg(bitmap)
        return name(resolver, uri) to bytes
    }

    private fun name(resolver: ContentResolver, uri: Uri): String =
        runCatching {
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
        }.getOrNull()?.takeUnless { it.substringBeforeLast('.').all(Char::isDigit) } ?: "Image" // the photo picker's names are numbers

    @androidx.annotation.RequiresApi(Build.VERSION_CODES.P)
    private fun decode(resolver: ContentResolver, uri: Uri): Bitmap =
        ImageDecoder.decodeBitmap(ImageDecoder.createSource(resolver, uri)) { decoder, info, _ ->
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            val (w, h) = info.size.width to info.size.height
            val scale = MAX_SIDE / maxOf(w, h).toFloat()
            if (scale < 1f) decoder.setTargetSize((w * scale).toInt().coerceAtLeast(1), (h * scale).toInt().coerceAtLeast(1))
        }

    private fun decodeOld(resolver: ContentResolver, uri: Uri): Bitmap {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
        val side = maxOf(bounds.outWidth, bounds.outHeight)
        val options = BitmapFactory.Options().apply {
            inSampleSize = 1
            while (side / (inSampleSize * 2) >= MAX_SIDE) inSampleSize *= 2
        }
        val bitmap = resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) } ?: throw IOException("unknown format")
        val turn = when (resolver.openInputStream(uri)?.use { ExifInterface(it).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1) }) {
            ExifInterface.ORIENTATION_ROTATE_90 -> 90f
            ExifInterface.ORIENTATION_ROTATE_180 -> 180f
            ExifInterface.ORIENTATION_ROTATE_270 -> 270f
            else -> 0f
        }
        val scale = minOf(1f, MAX_SIDE / maxOf(bitmap.width, bitmap.height).toFloat())
        val matrix = Matrix().apply { postScale(scale, scale); postRotate(turn) }
        return Bitmap.createBitmap(bitmap, 0, 0, bitmap.width, bitmap.height, matrix, true)
    }

    private fun encodePng(bitmap: Bitmap): ByteArray? =
        ByteArrayOutputStream().also { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray().takeIf { it.size <= MAX_BYTES }

    private fun encodeJpeg(bitmap: Bitmap): ByteArray {
        val opaque = if (!bitmap.hasAlpha()) bitmap else Bitmap.createBitmap(bitmap.width, bitmap.height, Bitmap.Config.ARGB_8888).also {
            Canvas(it).apply { drawColor(Color.WHITE); drawBitmap(bitmap, 0f, 0f, null) }
        }
        return ByteArrayOutputStream().also { opaque.compress(Bitmap.CompressFormat.JPEG, 88, it) }.toByteArray()
    }
}
