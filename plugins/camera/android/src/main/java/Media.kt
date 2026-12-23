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
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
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

    /**
     * What the text of a photo has when it can hold a location that `ExifInterface` leaves there: in
     * its XMP, or in the video behind a motion photo.
     */
    private val LOCATED_TEXTS = listOf("GPSLatitude", "MotionPhoto", "MicroVideo")

    /** The TIFF tag that says where a photo's location is. */
    private const val GPS_DIRECTORY = 0x8825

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
     * way. Anything else, such as a video, stays as it is. Throws when only the original is left to
     * give, location and all.
     */
    private fun keepPhoto(saved: Saved, maxSize: Int?, quality: Double?, keepLocation: Boolean): Saved {
        val mimeType = saved.mimeType
        if (!mimeType.startsWith("image/") || mimeType == "image/gif") return saved
        // Android 8.1 and earlier can't decode HEIC, so there it can only stay as it is, location and all.
        val original = if (mimeType in HEIC) Build.VERSION.SDK_INT < 28 else maxSize == null
        if (original && (keepLocation || unlocated(saved))) return saved

        val jpeg = try {
            encode(saved.file, maxSize, quality)
        } catch (error: IllegalArgumentException) {
            if (!original) throw error
            throw IllegalArgumentException("its location could not be removed. Pass `keepLocation: true` to get the original", error)
        }
        return Saved(jpeg, saved.name.substringBeforeLast('.') + ".jpg", "image/jpeg")
    }

    /**
     * Whether the photo has no location, once it is removed if it can be. `false` when that is not
     * certain. Running out of memory says nothing about the location, so that is thrown.
     */
    private fun unlocated(saved: Saved): Boolean = try {
        when (saved.mimeType) {
            in UNLOCATED -> true
            in REMOVABLE -> removeLocation(saved.file)
            else -> isUnlocatedTiff(saved.file) && !contains(saved.file, listOf("GPSLatitude"))
        }
    } catch (error: Exception) {
        false
    }

    /**
     * Removes the location from a JPEG, PNG, or WebP, without encoding it again. The rest of its
     * EXIF stays, such as the orientation. `false` when its XMP, which is text, has a location too:
     * ExifInterface leaves that in the file, whatever happens to `TAG_XMP`. Also `false` for a motion
     * photo, which has a video behind the picture, with a location of its own.
     */
    fun removeLocation(file: File): Boolean {
        if (contains(file, LOCATED_TEXTS)) return false
        val exif = ExifInterface(file.absolutePath)
        val tags = LOCATION_TAGS.filter { exif.hasAttribute(it) }
        if (tags.isNotEmpty()) {
            tags.forEach { exif.setAttribute(it, null) }
            exif.saveAttributes()
        }
        return true
    }

    /** Whether any of `texts` is in `file`, which is read in parts, as a photo can be larger than the memory. */
    private fun contains(file: File, texts: List<String>): Boolean = file.inputStream().use { input ->
        val buffer = ByteArray(64 * 1024)
        val longest = texts.maxOf { it.length }
        var kept = 0
        while (true) {
            val read = input.read(buffer, kept, buffer.size - kept)
            if (read < 0) break
            val length = kept + read
            val part = String(buffer, 0, length, Charsets.ISO_8859_1)
            if (texts.any { it in part }) return true
            // A text may start at the end of this part, and go on in the next.
            kept = minOf(length, longest - 1)
            buffer.copyInto(buffer, 0, length - kept, length)
        }
        false
    }

    /**
     * Whether `file` is a TIFF, as many raw photos are too, and none of its pages has a location in
     * its EXIF. Reads only the directories: ExifInterface would hold all of the file before them.
     */
    private fun isUnlocatedTiff(file: File): Boolean = RandomAccessFile(file, "r").use { tiff ->
        val header = ByteArray(8).also { tiff.readFully(it) }
        val order = when (String(header, 0, 2, Charsets.ISO_8859_1)) {
            "II" -> ByteOrder.LITTLE_ENDIAN
            "MM" -> ByteOrder.BIG_ENDIAN
            else -> return false
        }
        fun read(size: Int) = ByteBuffer.wrap(ByteArray(size).also { tiff.readFully(it) }).order(order)

        val start = ByteBuffer.wrap(header).order(order)
        if (start.getShort(2).toInt() != 42) return false
        var next = start.getInt(4)
        val seen = mutableSetOf<Int>()
        while (next != 0) {
            if (!seen.add(next)) return false
            tiff.seek(next.toLong() and 0xFFFFFFFFL)
            val count = read(2).short.toInt() and 0xFFFF
            val directory = read(count * 12 + 4)
            if ((0 until count).any { directory.getShort(it * 12).toInt() and 0xFFFF == GPS_DIRECTORY }) return false
            next = directory.getInt(count * 12)
        }
        seen.isNotEmpty()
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
