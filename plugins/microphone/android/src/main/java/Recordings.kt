package app.lairport.microphone

import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMuxer
import app.tauri.plugin.JSObject
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID

/**
 * The files of the recordings, each named by the time it started: an `.aac` file while it records,
 * which stays readable when the app is closed, and an `.m4a` file once it is finished.
 */
object Recordings {
    fun next(folder: File) = File(folder, "${System.currentTimeMillis()}-${UUID.randomUUID()}.aac")

    fun unfinished(folder: File) = files(folder, "aac")

    fun finished(folder: File) = files(folder, "m4a")

    private fun files(folder: File, extension: String) =
        folder.listFiles().orEmpty().filter { it.extension == extension }

    /**
     * Whether the file has one whole frame of sound. A frame's header has its length in 13 bits.
     * A file that `recordings` finished while `stop` waited is gone, and has sound.
     */
    fun hasSound(raw: File): Boolean {
        if (!raw.exists()) return true
        val header = ByteArray(7)
        val read = raw.inputStream().use { it.read(header) }
        if (read < header.size) return false
        val length = (header[3].toInt() and 0x03 shl 11) or
            (header[4].toInt() and 0xff shl 3) or
            (header[5].toInt() and 0xff shr 5)
        return raw.length() >= length
    }

    /** Copies the sound into an `.m4a` file without encoding it again, then deletes the `.aac` file. */
    fun finish(raw: File): File {
        val finished = File(raw.parentFile, raw.nameWithoutExtension + ".m4a")
        if (!raw.exists()) return finished
        val copy = File(raw.path + ".part")
        try {
            copy(raw, copy)
            if (!copy.renameTo(finished)) throw IOException("the file could not be renamed")
        } finally {
            copy.delete()
        }
        raw.delete()
        return finished
    }

    private fun copy(raw: File, to: File) {
        val extractor = MediaExtractor()
        try {
            extractor.setDataSource(raw.path)
            extractor.selectTrack(0)
            val muxer = MediaMuxer(to.path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
            try {
                val track = muxer.addTrack(extractor.getTrackFormat(0))
                muxer.start()
                // The most that a frame's 13-bit length allows.
                val frame = ByteBuffer.allocate(8192)
                val info = MediaCodec.BufferInfo()
                while (true) {
                    val size = extractor.readSampleData(frame, 0)
                    if (size < 0) break
                    info.set(0, size, extractor.sampleTime, MediaCodec.BUFFER_FLAG_KEY_FRAME)
                    muxer.writeSampleData(track, frame, info)
                    extractor.advance()
                }
                muxer.stop()
            } finally {
                muxer.release()
            }
        } finally {
            extractor.release()
        }
    }

    /** What the page gets for a finished recording. Its name has the time it started. */
    fun details(finished: File): JSObject {
        val started = Date(finished.name.substringBefore('-').toLong())
        return JSObject()
            .put("path", finished.path)
            .put("name", "recording-" + SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(started) + ".m4a")
            .put("type", "audio/mp4")
            .put("duration", duration(finished))
            .put("size", finished.length())
    }

    /** Seconds of sound. A pause adds none, as nothing is written then. */
    private fun duration(finished: File): Double {
        val extractor = MediaExtractor()
        try {
            extractor.setDataSource(finished.path)
            return extractor.getTrackFormat(0).getLong(MediaFormat.KEY_DURATION) / 1_000_000.0
        } finally {
            extractor.release()
        }
    }
}
