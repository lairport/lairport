package app.lairport.camera

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.ParcelFileDescriptor
import androidx.exifinterface.media.ExifInterface
import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A photo library that holds the file in `picked`. */
class PhotoLibrary : ContentProvider() {
    override fun onCreate() = true
    override fun getType(uri: Uri) = mimeType
    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor =
        ParcelFileDescriptor.open(picked, ParcelFileDescriptor.MODE_READ_ONLY)
    override fun query(uri: Uri, columns: Array<String>?, where: String?, values: Array<String>?, order: String?) = null
    override fun insert(uri: Uri, values: ContentValues?) = null
    override fun update(uri: Uri, values: ContentValues?, where: String?, args: Array<String>?) = 0
    override fun delete(uri: Uri, where: String?, args: Array<String>?) = 0

    companion object {
        lateinit var picked: File
        lateinit var mimeType: String
    }
}

/** Run in an app's `gen/android` with `./gradlew :tauri-plugin-lairport-camera:testDebugUnitTest`. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], manifest = Config.NONE)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class MediaTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private lateinit var folder: File

    @Before
    fun openTheLibrary() {
        folder = temporary.newFolder("saved")
        Robolectric.buildContentProvider(PhotoLibrary::class.java).create("library")
    }

    private fun pick(bytes: ByteArray, mimeType: String, keepLocation: Boolean = false): Media.Saved {
        PhotoLibrary.picked = temporary.newFile().apply { writeBytes(bytes) }
        PhotoLibrary.mimeType = mimeType
        val context: Context = RuntimeEnvironment.getApplication()
        return Media.save(context, Uri.parse("content://library/1"), folder, null, null, keepLocation)
    }

    private fun jpeg(): File = temporary.newFile("photo.jpg").apply {
        outputStream().use { Bitmap.createBitmap(20, 10, Bitmap.Config.ARGB_8888).compress(Bitmap.CompressFormat.JPEG, 90, it) }
    }

    /** A TIFF with one directory for each list of tags. No picture, as Android can't decode one. */
    private fun tiff(vararg directories: List<Int>, order: ByteOrder = ByteOrder.LITTLE_ENDIAN, after: String = ""): ByteArray {
        val buffer = ByteBuffer.allocate(8 + directories.sumOf { 6 + it.size * 12 }).order(order)
        buffer.put((if (order == ByteOrder.LITTLE_ENDIAN) "II" else "MM").toByteArray()).putShort(42).putInt(8)
        directories.forEachIndexed { index, tags ->
            buffer.putShort(tags.size.toShort())
            tags.forEach { buffer.putShort(it.toShort()).putShort(4).putInt(1).putInt(0) }
            buffer.putInt(if (index == directories.lastIndex) 0 else buffer.position() + 4)
        }
        return buffer.array() + after.toByteArray()
    }

    @Test
    fun `keeps a photo larger than the memory as it is`() {
        val photo = jpeg()
        // Longer than the memory the tests have, and mostly a hole, so it takes no room on the disk.
        val length = Runtime.getRuntime().maxMemory()
        RandomAccessFile(photo, "rw").use { it.setLength(length) }

        val saved = Media.savePhoto(photo, null, null, false)

        assertEquals(photo, saved.file)
        assertEquals(length, photo.length())
    }

    @Test
    fun `finds a location in the XMP wherever it is in the file`() {
        // 65536 is the size of a read, so these are at the end of one, across two, and in the next.
        for (text in listOf("GPSLatitude", "MotionPhoto", "MicroVideo")) {
            for (offset in listOf(65525, 65526, 65530, 65535, 65536)) {
                val photo = temporary.newFile()
                photo.writeBytes(ByteArray(offset) + text.toByteArray())
                assertFalse("$text at $offset", Media.removeLocation(photo))
            }
        }
    }

    @Test
    fun `saves a motion photo without the video behind it`() {
        val motion = File("../tests/fixtures/motion.jpg").readBytes()

        val saved = pick(motion, "image/jpeg")
        val bytes = saved.file.readBytes()

        assertEquals("image/jpeg", saved.mimeType)
        assertNotNull(BitmapFactory.decodeByteArray(bytes, 0, bytes.size))
        assertFalse("ftyp" in String(bytes, Charsets.ISO_8859_1))
        assertEquals(listOf(saved.file), folder.listFiles()!!.toList())

        assertArrayEquals(motion, pick(motion, "image/jpeg", keepLocation = true).file.readBytes())
    }

    @Test
    fun `removes the location and keeps the orientation`() {
        val photo = jpeg()
        ExifInterface(photo.absolutePath).apply {
            setLatLong(43.65, -79.38)
            setAttribute(ExifInterface.TAG_ORIENTATION, "6")
            saveAttributes()
        }

        val exif = ExifInterface(Media.savePhoto(photo, null, null, false).file.absolutePath)

        assertEquals(null, exif.latLong)
        assertEquals(6, exif.getAttributeInt(ExifInterface.TAG_ORIENTATION, 0))
    }

    @Test
    fun `keeps a TIFF without a location as it is`() {
        for (order in listOf(ByteOrder.LITTLE_ENDIAN, ByteOrder.BIG_ENDIAN)) {
            val scan = tiff(listOf(256, 257), listOf(256), order = order)
            val saved = pick(scan, "image/tiff")

            assertEquals("image/tiff", saved.mimeType)
            assertArrayEquals(scan, saved.file.readBytes())
        }
    }

    @Test
    fun `refuses a photo whose location it can't remove, and says how to get it`() {
        val loop = tiff(listOf(256)).also { it[22] = 8 }
        val refused = mapOf(
            "a location" to tiff(listOf(256, 34853)),
            "a location on the second page" to tiff(listOf(256), listOf(256, 34853)),
            "a location in the XMP" to tiff(listOf(256), after = "exif:GPSLatitude"),
            "directories in a loop" to loop,
            "a file cut short" to tiff(listOf(256, 257)).copyOf(20),
            "another format" to "not a TIFF".toByteArray(),
        )
        for ((case, bytes) in refused) {
            val error = assertThrows(case, IllegalArgumentException::class.java) { pick(bytes, "image/tiff") }
            assertEquals(
                case,
                "its location could not be removed. Pass `keepLocation: true` to get the original",
                error.message,
            )
            assertTrue(case, folder.list()!!.isEmpty())
            assertArrayEquals(case, bytes, pick(bytes, "image/tiff", keepLocation = true).file.apply { deleteOnExit() }.readBytes())
            folder.listFiles()!!.forEach { it.delete() }
        }
    }
}
