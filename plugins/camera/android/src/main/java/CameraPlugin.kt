package app.lairport.camera

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ContentValues
import android.content.Intent
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickMultipleVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.core.content.FileProvider
import app.tauri.Logger
import app.tauri.PermissionState
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.util.UUID
import java.util.concurrent.Executors

private const val NO_CAMERA_REASON =
    "The camera needs a reason to show your users. Add camera = \"...\" under [permissions] in lairport.toml, then run `lairport sync` and rebuild the app."

/** The camera app saves into the cache through this provider, named so it can't clash with the app's own. */
class CameraFileProvider : FileProvider()

@InvokeArg
class PhotoArgs {
    var camera: String? = null
    var maxSize: Int? = null
    var quality: Double? = null
    var keepLocation: Boolean = false
}

@InvokeArg
class VideoArgs {
    var camera: String? = null
    var maxDuration: Int? = null
}

@InvokeArg
class PickArgs {
    var type: String = "image"
    var limit: Int? = null
    var multiple: Boolean = false
    var maxSize: Int? = null
    var quality: Double? = null
    var keepLocation: Boolean = false
}

@InvokeArg
class SaveArgs {
    lateinit var path: String
    lateinit var name: String
    lateinit var mimeType: String
}

@TauriPlugin(
    permissions = [
        Permission(strings = [Manifest.permission.CAMERA], alias = "camera"),
        // Only Android 9 and earlier need it to add to the photo library.
        Permission(strings = [Manifest.permission.WRITE_EXTERNAL_STORAGE], alias = "storage"),
    ]
)
class CameraPlugin(private val activity: Activity) : Plugin(activity) {
    private val folder: File get() = File(activity.cacheDir, "lairport-camera").apply { mkdirs() }
    private val worker = Executors.newSingleThreadExecutor()

    /** Where the camera app is saving the photo or video it was opened for. */
    private var capture: File? = null

    /**
     * Whether the camera or the picker is open. Tauri keeps one result callback for the plugin,
     * so a second call while one is open would leave the first waiting forever.
     */
    @Volatile
    private var busy = false

    override fun load(webView: WebView) {
        // Files the page never read, from an earlier launch.
        worker.execute { folder.listFiles()?.forEach { it.delete() } }
    }

    @Command
    fun takePhoto(invoke: Invoke) {
        if (start(invoke)) guarded(invoke) { withCamera(invoke, "photoAllowed") }
    }

    @Command
    fun recordVideo(invoke: Invoke) {
        if (start(invoke)) guarded(invoke) { withCamera(invoke, "videoAllowed") }
    }

    @Command
    fun pick(invoke: Invoke) {
        if (start(invoke)) guarded(invoke) {
            val args = invoke.parseArgs(PickArgs::class.java)
            val request = PickVisualMediaRequest.Builder().setMediaType(mediaType(args.type)).build()
            val intent = if (several(args)) {
                picker(args.limit).createIntent(activity, request)
            } else {
                PickVisualMedia().createIntent(activity, request)
            }
            startActivityForResult(invoke, intent, "picked")
        }
    }

    /** Whether the user allows the camera. Tauri's own answer would also hold `storage`. */
    @Command
    override fun checkPermissions(invoke: Invoke) {
        if (isPermissionDeclared("camera")) {
            invoke.resolve(cameraPermission())
        } else {
            invoke.reject(NO_CAMERA_REASON, code = "noReason")
        }
    }

    /**
     * Asks for the camera without opening it. Tauri keeps one permission callback, so a second
     * prompt while one is on screen would leave the first call waiting forever.
     */
    @Command
    override fun requestPermissions(invoke: Invoke) {
        if (start(invoke)) guarded(invoke) { withCamera(invoke, "cameraAnswered") }
    }

    @PermissionCallback
    fun cameraAnswered(invoke: Invoke) {
        busy = false
        invoke.resolve(cameraPermission())
    }

    private fun cameraPermission(): JSObject {
        val state = when (getPermissionState("camera")) {
            PermissionState.GRANTED -> "granted"
            PermissionState.DENIED -> "denied"
            else -> "prompt"
        }
        return JSObject().put("camera", state)
    }

    /**
     * Adds a photo or video to the photo library: Pictures or Movies, in a folder named after the
     * app. Android 10 and later need no permission; earlier versions ask for storage first, which
     * the app declares with `[permissions] save_photos`. Declared here, in the plugin's manifest,
     * Gradle would also give every app READ_EXTERNAL_STORAGE on every version.
     */
    @Command
    fun save(invoke: Invoke) {
        if (Build.VERSION.SDK_INT >= 29 || getPermissionState("storage") == PermissionState.GRANTED) {
            saveToLibrary(invoke)
        } else if (!isPermissionDeclared("storage")) {
            invoke.reject(
                "Saving to the photo library needs a reason to show your users. Add save_photos = \"...\" under [permissions] in lairport.toml, then run `lairport sync` and rebuild the app.",
                code = "noReason"
            )
        } else {
            requestPermissionForAlias("storage", invoke, "storageAllowed")
        }
    }

    @PermissionCallback
    fun storageAllowed(invoke: Invoke) {
        if (getPermissionState("storage") == PermissionState.GRANTED) {
            saveToLibrary(invoke)
        } else {
            invoke.reject(
                "The photo library isn't allowed. Your user can allow it in the app's page in Settings, which native.device.openSettings() opens.",
                code = "permissionDenied"
            )
        }
    }

    private fun saveToLibrary(invoke: Invoke) {
        worker.execute {
            try {
                val args = invoke.parseArgs(SaveArgs::class.java)
                val uri = Library.add(activity, File(args.path), args.name, args.mimeType)
                invoke.resolve(JSObject().put("id", uri.toString()))
            } catch (error: Throwable) {
                invoke.reject("The photo or video could not be saved to the photo library: ${error.message ?: error}", code = "unavailable")
            }
        }
    }

    @ActivityCallback
    fun picked(invoke: Invoke, result: ActivityResult) = guarded(invoke) {
        val args = invoke.parseArgs(PickArgs::class.java)
        val uris = if (several(args)) {
            picker(args.limit).parseResult(result.resultCode, result.data)
        } else {
            listOfNotNull(PickVisualMedia().parseResult(result.resultCode, result.data))
        }
        // Without the system photo picker, Android 10 and earlier open a file chooser with no limit.
        save(invoke, uris.take(args.limit ?: Int.MAX_VALUE), { Media.name(activity, it) }) {
            Media.save(activity, it, folder, args.maxSize, args.quality, args.keepLocation)
        }
    }

    @PermissionCallback
    fun photoAllowed(invoke: Invoke) {
        whenAllowed(invoke) { openCamera(invoke, video = false) }
    }

    @PermissionCallback
    fun videoAllowed(invoke: Invoke) {
        whenAllowed(invoke) { openCamera(invoke, video = true) }
    }

    @ActivityCallback
    fun photoTaken(invoke: Invoke, result: ActivityResult) = guarded(invoke) {
        val args = invoke.parseArgs(PhotoArgs::class.java)
        captured(invoke, result) { Media.savePhoto(it, args.maxSize, args.quality, args.keepLocation) }
    }

    @ActivityCallback
    fun videoRecorded(invoke: Invoke, result: ActivityResult) = guarded(invoke) {
        captured(invoke, result) { Media.saveVideo(it) }
    }

    /**
     * Runs `callback` once the user answers for the camera, or at once when they have allowed it.
     * The camera app needs no permission of its own, but Android refuses it to an app that
     * declares CAMERA without being granted it, and `[permissions] camera` declares it. Without
     * that key, iOS has no prompt text, so both phones ask for it.
     */
    private fun withCamera(invoke: Invoke, callback: String) {
        if (!isPermissionDeclared("camera")) {
            fail(invoke, NO_CAMERA_REASON, code = "noReason")
        } else if (getPermissionState("camera") == PermissionState.GRANTED) {
            when (callback) {
                "photoAllowed" -> photoAllowed(invoke)
                "videoAllowed" -> videoAllowed(invoke)
                else -> cameraAnswered(invoke)
            }
        } else {
            requestPermissionForAlias("camera", invoke, callback)
        }
    }

    private fun whenAllowed(invoke: Invoke, open: () -> Unit) {
        if (getPermissionState("camera") == PermissionState.GRANTED) {
            open()
        } else {
            fail(
                invoke,
                "The camera isn't allowed. Your user can allow it in the app's page in Settings, which native.device.openSettings() opens.",
                code = "permissionDenied"
            )
        }
    }

    private fun openCamera(invoke: Invoke, video: Boolean) = guarded(invoke) {
        val camera: String?
        val intent = if (video) {
            val args = invoke.parseArgs(VideoArgs::class.java)
            camera = args.camera
            Intent(MediaStore.ACTION_VIDEO_CAPTURE).apply {
                args.maxDuration?.let { putExtra(MediaStore.EXTRA_DURATION_LIMIT, it) }
            }
        } else {
            camera = invoke.parseArgs(PhotoArgs::class.java).camera
            Intent(MediaStore.ACTION_IMAGE_CAPTURE)
        }

        if (intent.resolveActivity(activity.packageManager) == null) {
            fail(invoke, "This device has no camera app.", code = "unavailable")
            return@guarded
        }

        val file = File(folder, UUID.randomUUID().toString() + if (video) ".mp4" else ".jpg")
        val uri = FileProvider.getUriForFile(activity, activity.packageName + ".lairport.camera", file)
        intent.putExtra(MediaStore.EXTRA_OUTPUT, uri)
        intent.clipData = ClipData.newRawUri("", uri)
        intent.addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        if (camera == "front") {
            // There is no standard extra for the front camera; these are the ones camera apps read.
            intent.putExtra("android.intent.extras.CAMERA_FACING", 1)
            intent.putExtra("android.intent.extras.LENS_FACING_FRONT", 1)
            intent.putExtra("android.intent.extra.USE_FRONT_CAMERA", true)
        }

        capture = file
        try {
            startActivityForResult(invoke, intent, if (video) "videoRecorded" else "photoTaken")
        } catch (error: Exception) {
            capture = null
            fail(invoke, "The camera could not open: ${error.message}", code = "unavailable")
        }
    }

    private fun captured(invoke: Invoke, result: ActivityResult, keep: (File) -> Media.Saved) {
        val file = capture
        capture = null
        if (file == null || result.resultCode != Activity.RESULT_OK || !file.exists() || file.length() == 0L) {
            file?.delete()
            done(invoke, emptyList(), emptyList())
            return
        }
        save(invoke, listOf(file), { if (it.extension == "mp4") "video.mp4" else "photo.jpg" }, keep)
    }

    /** Marks the camera or picker open, or rejects the call when one already is. */
    private fun start(invoke: Invoke): Boolean {
        if (busy) {
            invoke.reject("The camera or photo picker is already open.", code = "busy")
            return false
        }
        busy = true
        return true
    }

    private fun done(invoke: Invoke, files: List<JSObject>, failed: List<JSObject>) {
        busy = false
        invoke.resolve(JSObject().put("files", JSArray(files)).put("failed", JSArray(failed)))
    }

    private fun fail(invoke: Invoke, message: String, code: String) {
        busy = false
        invoke.reject(message, code)
    }

    /**
     * Runs `body`, and rejects the call when it throws, as an error that got out would leave the
     * camera busy until the app restarts.
     */
    private inline fun guarded(invoke: Invoke, body: () -> Unit) {
        try {
            body()
        } catch (error: Throwable) {
            fail(invoke, "The camera or photo picker failed: ${error.message ?: error}", code = "unavailable")
        }
    }

    /**
     * Saves each item off the main thread, as resizing a photo takes a moment. One that fails is
     * answered by its name, beside those that were saved. Catches every Throwable, as an
     * OutOfMemoryError on this thread would otherwise end the app.
     */
    private fun <T> save(invoke: Invoke, items: List<T>, name: (T) -> String, keep: (T) -> Media.Saved) {
        worker.execute {
            val files = mutableListOf<JSObject>()
            val failed = mutableListOf<JSObject>()
            for (item in items) {
                try {
                    val saved = keep(item)
                    files += JSObject()
                        .put("path", saved.file.absolutePath)
                        .put("name", saved.name)
                        .put("mimeType", saved.mimeType)
                } catch (error: Throwable) {
                    Logger.error("A photo or video could not be saved.", error)
                    failed += JSObject().put("name", name(item)).put("message", error.message ?: error.toString())
                }
            }
            done(invoke, files, failed)
        }
    }

    /** The picker for several items, up to the limit and what the system's picker allows. */
    private fun picker(limit: Int?): PickMultipleVisualMedia {
        val most = if (Build.VERSION.SDK_INT >= 33) MediaStore.getPickImagesMaxLimit() else Int.MAX_VALUE
        return if (limit == null || limit >= most) PickMultipleVisualMedia() else PickMultipleVisualMedia(limit)
    }

    /** Whether the user may pick several items. A limit of one opens the single picker. */
    private fun several(args: PickArgs): Boolean = args.multiple && args.limit != 1

    private fun mediaType(type: String): PickVisualMedia.VisualMediaType = when (type) {
        "video" -> PickVisualMedia.VideoOnly
        "any" -> PickVisualMedia.ImageAndVideo
        else -> PickVisualMedia.ImageOnly
    }
}

/** The phone's photo library, which the Photos and Gallery apps show. */
object Library {
    fun add(activity: Activity, file: File, name: String, mimeType: String): Uri {
        val video = mimeType.startsWith("video/")
        val folder = if (video) Environment.DIRECTORY_MOVIES else Environment.DIRECTORY_PICTURES
        val album = activity.applicationInfo.loadLabel(activity.packageManager).toString().replace(Regex("[\\\\/:*?\"<>|]"), "_")
        val resolver = activity.contentResolver

        if (Build.VERSION.SDK_INT >= 29) {
            val collection = if (video) {
                MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            } else {
                MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            }
            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, name)
                put(MediaStore.MediaColumns.MIME_TYPE, mimeType)
                put(MediaStore.MediaColumns.RELATIVE_PATH, "$folder/$album")
                // Hidden from other apps until every byte is written.
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }
            val uri = requireNotNull(resolver.insert(collection, values)) { "the photo library refused it" }
            try {
                resolver.openOutputStream(uri).use { output ->
                    requireNotNull(output) { "the photo library refused it" }
                    file.inputStream().use { it.copyTo(output) }
                }
                resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
            } catch (error: Throwable) {
                resolver.delete(uri, null, null)
                throw error
            }
            return uri
        }

        // Android 9 and earlier: a file in the shared folder, which the media scanner then adds.
        @Suppress("DEPRECATION")
        val directory = File(Environment.getExternalStoragePublicDirectory(folder), album).apply { mkdirs() }
        var target = File(directory, name)
        var copy = 1
        while (target.exists()) {
            target = File(directory, "${name.substringBeforeLast('.')} ($copy).${name.substringAfterLast('.')}")
            copy++
        }
        file.copyTo(target)
        val scanned = java.util.concurrent.LinkedBlockingQueue<Uri?>()
        MediaScannerConnection.scanFile(activity, arrayOf(target.absolutePath), arrayOf(mimeType)) { _, uri -> scanned.put(uri) }
        return scanned.poll(10, java.util.concurrent.TimeUnit.SECONDS) ?: Uri.fromFile(target)
    }
}
