package app.lairport.camera

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.net.Uri
import android.os.Build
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

    private val HEIC = setOf("image/heic", "image/heif", "image/heic-sequence", "image/heif-sequence")

    /** The photos whose location `removeLocation` can remove, and the images that never have one. */
    private val REMOVABLE = setOf("image/jpeg", "image/png", "image/webp")
    private val UNLOCATED = setOf("image/gif", "image/bmp", "image/x-ms-bmp", "image/svg+xml")

    private val LOCATION_TAGS = listOf(
        ExifInterface.TAG_GPS_VERSION_ID,
        ExifInterface.TAG_GPS_LATITUDE_REF,
        ExifInterface.TAG_GPS_LATITUDE,
        ExifInterface.TAG_GPS_LONGITUDE_REF,
        ExifInterface.TAG_GPS_LONGITUDE,
        ExifInterface.TAG_GPS_ALTITUDE_REF,
        ExifInterface.TAG_GPS_ALTITUDE,
        ExifInterface.TAG_GPS_TIMESTAMP,
        ExifInterface.TAG_GPS_SATELLITES,
        ExifInterface.TAG_GPS_STATUS,
        ExifInterface.TAG_GPS_MEASURE_MODE,
        ExifInterface.TAG_GPS_DOP,
        ExifInterface.TAG_GPS_SPEED_REF,
        ExifInterface.TAG_GPS_SPEED,
        ExifInterface.TAG_GPS_TRACK_REF,
        ExifInterface.TAG_GPS_TRACK,
        ExifInterface.TAG_GPS_IMG_DIRECTION_REF,
        ExifInterface.TAG_GPS_IMG_DIRECTION,
        ExifInterface.TAG_GPS_MAP_DATUM,
        ExifInterface.TAG_GPS_DEST_LATITUDE_REF,
        ExifInterface.TAG_GPS_DEST_LATITUDE,
        ExifInterface.TAG_GPS_DEST_LONGITUDE_REF,
        ExifInterface.TAG_GPS_DEST_LONGITUDE,
        ExifInterface.TAG_GPS_DEST_BEARING_REF,
        ExifInterface.TAG_GPS_DEST_BEARING,
        ExifInterface.TAG_GPS_DEST_DISTANCE_REF,
        ExifInterface.TAG_GPS_DEST_DISTANCE,
        ExifInterface.TAG_GPS_PROCESSING_METHOD,
        ExifInterface.TAG_GPS_AREA_INFORMATION,
        ExifInterface.TAG_GPS_DATESTAMP,
        ExifInterface.TAG_GPS_DIFFERENTIAL,
        ExifInterface.TAG_GPS_H_POSITIONING_ERROR,
    )

    /** Copies a picked photo or video into `folder`, and keeps it as `keepPhoto` says. */
    fun save(context: Context, uri: Uri, folder: File, maxSize: Int?, quality: Double?, keepLocation: Boolean): Saved {
        val resolver = context.contentResolver
        val mimeType = resolver.getType(uri) ?: "application/octet-stream"
        val extension = MimeTypeMap.getSingleton().getExtensionFromMimeType(mimeType) ?: "bin"
        val name = displayName(context, uri) ?: "${UUID.randomUUID()}.$extension"
        val file = File(folder, "${UUID.randomUUID()}.$extension")

        return deletingOnFailure(file) {
            resolver.openInputStream(uri).use { input ->
                requireNotNull(input) { "the photo library returned nothing" }
                file.outputStream().use { input.copyTo(it) }
            }
            keepPhoto(Saved(file, name, mimeType), maxSize, quality, keepLocation)
        }
    }

    /** A photo the camera app took, kept as `keepPhoto` says. */
    fun savePhoto(file: File, maxSize: Int?, quality: Double?, keepLocation: Boolean): Saved = deletingOnFailure(file) {
        keepPhoto(Saved(file, "photo-${System.currentTimeMillis()}.jpg", "image/jpeg"), maxSize, quality, keepLocation)
    }

    /**
     * The photo as the page gets it. It becomes a JPEG when `maxSize` is given, when it is HEIC,
     * which browsers and most servers can't show, or when its location can't be removed any other
     * way. Anything else, such as a video, stays as it is.
     */
    private fun keepPhoto(saved: Saved, maxSize: Int?, quality: Double?, keepLocation: Boolean): Saved {
        val mimeType = saved.mimeType
        if (!mimeType.startsWith("image/") || mimeType == "image/gif") return saved
        // Android 8.1 and earlier can't decode HEIC, so there it can only stay as it is, location and all.
        if (mimeType in HEIC && Build.VERSION.SDK_INT < 28 && keepLocation) return saved

        val asItIs = maxSize == null && mimeType !in HEIC &&
            (keepLocation || mimeType in UNLOCATED || (mimeType in REMOVABLE && removed(saved.file)))
        if (asItIs) return saved
        return Saved(encode(saved.file, maxSize, quality), saved.name.substringBeforeLast('.') + ".jpg", "image/jpeg")
    }

    /** Whether the location is gone, or `false` when it is not certain that it is. */
    private fun removed(file: File): Boolean = runCatching { removeLocation(file) }.getOrDefault(false)

    /**
     * Removes the location from a JPEG, PNG, or WebP, without encoding it again. The rest of its
     * EXIF stays, such as the orientation. `false` when its XMP, which is text, has a location too:
     * ExifInterface leaves that in the file, whatever happens to `TAG_XMP`.
     */
    fun removeLocation(file: File): Boolean {
        if (file.readText(Charsets.ISO_8859_1).contains("GPSLatitude")) return false
        val exif = ExifInterface(file.absolutePath)
        val tags = LOCATION_TAGS.filter { exif.hasAttribute(it) }
        if (tags.isNotEmpty()) {
            tags.forEach { exif.setAttribute(it, null) }
            exif.saveAttributes()
        }
        return true
    }

    /** Runs `save`, and deletes `file` when it throws, so a failed item leaves nothing behind. */
    private inline fun <T> deletingOnFailure(file: File, save: () -> T): T {
        try {
            return save()
        } catch (error: Throwable) {
            file.delete()
            throw error
        }
    }

    /** A video the camera app recorded. */
    fun saveVideo(file: File): Saved = Saved(file, "video-${System.currentTimeMillis()}.mp4", "video/mp4")

    /**
     * Rewrites the photo in `file` as a JPEG no wider or taller than `maxSize`, or at full size
     * without it, turned upright, as the EXIF orientation says. A JPEG written here has no EXIF
     * left, so no location either.
     */
    fun encode(file: File, maxSize: Int?, quality: Double?): File {
        val limit = maxSize ?: Int.MAX_VALUE
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, bounds)
        require(bounds.outWidth > 0 && bounds.outHeight > 0) { "the photo could not be decoded" }

        // Decode at the smallest power of two that stays at or above the limit, then scale exactly.
        var sample = 1
        while (max(bounds.outWidth, bounds.outHeight) / (sample * 2) >= limit) {
            sample *= 2
        }
        val decoded = BitmapFactory.decodeFile(file.absolutePath, BitmapFactory.Options().apply { inSampleSize = sample })
            ?: throw IllegalArgumentException("the photo could not be decoded")

        val matrix = Matrix()
        val longest = max(decoded.width, decoded.height)
        if (longest > limit) {
            val scale = limit.toFloat() / longest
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

        val percent = ((quality ?: if (maxSize == null) 1.0 else 0.8).coerceIn(0.0, 1.0) * 100).roundToInt()
        val encoded = File(file.parentFile, "${UUID.randomUUID()}.jpg")
        deletingOnFailure(encoded) {
            encoded.outputStream().use {
                check(upright.compress(Bitmap.CompressFormat.JPEG, percent, it)) { "the photo could not be written" }
            }
        }
        if (upright !== decoded) upright.recycle()
        decoded.recycle()
        file.delete()
        return encoded
    }

    /** What to call an item that could not be saved. */
    fun name(context: Context, uri: Uri): String =
        runCatching { displayName(context, uri) }.getOrNull() ?: uri.lastPathSegment ?: "photo or video"

    private fun displayName(context: Context, uri: Uri): String? =
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        }
}
