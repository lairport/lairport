package app.lairport.camera

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.net.Uri
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.exifinterface.media.ExifInterface
import java.io.File
import java.util.UUID
import kotlin.math.max
import kotlin.math.roundToInt

/** Saves photos and videos into the plugin's cache folder, where `read` hands them to the page. */
object Media {
    class Saved(val file: File, val name: String, val mimeType: String)

    /** Copies a picked photo or video into `folder`, shrinking a photo to `maxSize` when given. */
    fun save(context: Context, uri: Uri, folder: File, maxSize: Int?, quality: Double): Saved {
        val resolver = context.contentResolver
        val mimeType = resolver.getType(uri) ?: "application/octet-stream"
        val extension = MimeTypeMap.getSingleton().getExtensionFromMimeType(mimeType) ?: "bin"
        val name = displayName(context, uri) ?: "${UUID.randomUUID()}.$extension"
        val file = File(folder, "${UUID.randomUUID()}.$extension")

        resolver.openInputStream(uri).use { input ->
            requireNotNull(input) { "the photo library returned nothing" }
            file.outputStream().use { input.copyTo(it) }
        }

        if (maxSize != null && mimeType.startsWith("image/") && mimeType != "image/gif") {
            return Saved(resize(file, maxSize, quality), name.substringBeforeLast('.') + ".jpg", "image/jpeg")
        }
        return Saved(file, name, mimeType)
    }

    /** A photo the camera app took, shrunk to `maxSize` when given. */
    fun savePhoto(file: File, folder: File, maxSize: Int?, quality: Double): Saved {
        val kept = if (maxSize != null) resize(file, maxSize, quality) else file
        return Saved(kept, "photo-${System.currentTimeMillis()}.jpg", "image/jpeg")
    }

    /** A video the camera app recorded. */
    fun saveVideo(file: File): Saved = Saved(file, "video-${System.currentTimeMillis()}.mp4", "video/mp4")

    /**
     * Rewrites the photo in `file` as a JPEG no wider or taller than `maxSize`, turned upright, as
     * the EXIF orientation says. A JPEG written here has no EXIF left, so no location either.
     */
    fun resize(file: File, maxSize: Int, quality: Double): File {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, bounds)
        require(bounds.outWidth > 0 && bounds.outHeight > 0) { "the photo could not be decoded" }

        // Decode at the smallest power of two that stays at or above maxSize, then scale exactly.
        var sample = 1
        while (max(bounds.outWidth, bounds.outHeight) / (sample * 2) >= maxSize) {
            sample *= 2
        }
        val decoded = BitmapFactory.decodeFile(file.absolutePath, BitmapFactory.Options().apply { inSampleSize = sample })
            ?: throw IllegalArgumentException("the photo could not be decoded")

        val matrix = Matrix()
        val longest = max(decoded.width, decoded.height)
        if (longest > maxSize) {
            val scale = maxSize.toFloat() / longest
            matrix.postScale(scale, scale)
        }
        when (ExifInterface(file.absolutePath).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)) {
            ExifInterface.ORIENTATION_ROTATE_90 -> matrix.postRotate(90f)
            ExifInterface.ORIENTATION_ROTATE_180 -> matrix.postRotate(180f)
            ExifInterface.ORIENTATION_ROTATE_270 -> matrix.postRotate(270f)
            ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> matrix.postScale(-1f, 1f)
            ExifInterface.ORIENTATION_FLIP_VERTICAL -> matrix.postScale(1f, -1f)
            ExifInterface.ORIENTATION_TRANSPOSE -> { matrix.postRotate(90f); matrix.postScale(-1f, 1f) }
            ExifInterface.ORIENTATION_TRANSVERSE -> { matrix.postRotate(270f); matrix.postScale(-1f, 1f) }
        }
        val upright = Bitmap.createBitmap(decoded, 0, 0, decoded.width, decoded.height, matrix, true)

        val resized = File(file.parentFile, "${UUID.randomUUID()}.jpg")
        resized.outputStream().use {
            upright.compress(Bitmap.CompressFormat.JPEG, (quality.coerceIn(0.0, 1.0) * 100).roundToInt(), it)
        }
        if (upright !== decoded) upright.recycle()
        decoded.recycle()
        file.delete()
        return resized
    }

    private fun displayName(context: Context, uri: Uri): String? =
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        }
}
