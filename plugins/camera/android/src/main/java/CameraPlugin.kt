package app.lairport.camera

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickMultipleVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.appcompat.app.AppCompatActivity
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
import org.json.JSONObject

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

    /** The last call that opened a permission prompt, the camera or the picker. Rust lets one open at a time. */
    private var pending: Invoke? = null

    /** The call that waits for the answer to a permission prompt, and the name of the callback that takes it. */
    private class Asking(val invoke: Invoke, val callback: String)

    private var asking: Asking? = null
    private val main = Handler(Looper.getMainLooper())
    private val answerLost = Runnable { answer() }

    override fun load(webView: WebView) {
        // Files the page never read, from an earlier launch. The camera's last one waits for `restored`.
        val waiting = remembered()?.file
        worker.execute { folder.listFiles()?.forEach { if (it != waiting) it.delete() } }
    }

    /**
     * Answers the open call when the app's screen closes for good, as nothing else answers one with
     * a permission prompt open. Tauri ignores a second answer. When Android only makes the screen
     * again, the prompt's answer still arrives, and `restored` finds what the camera took.
     */
    override fun onDestroy(activity: AppCompatActivity) {
        val call = pending ?: return
        if (activity.isFinishing && call.activity === activity) {
            pending = null
            asking = null
            call.reject("The app's screen closed before the camera or photo picker answered.", code = "closed")
        }
    }

    /**
     * Answers a call whose prompt closed without telling it. Tauri keeps one permission callback for
     * the app, so another plugin that asks meanwhile, such as the microphone, takes this one's.
     * Android gives the answer before the app's screen resumes. A screen that Android makes again
     * resumes for a moment behind an open prompt, so this waits, and `onPause` stops it.
     */
    override fun onResume(activity: AppCompatActivity) {
        if (asking != null) main.postDelayed(answerLost, 500)
    }

    override fun onPause(activity: AppCompatActivity) = main.removeCallbacks(answerLost)

    @Command
    fun takePhoto(invoke: Invoke) = guarded(invoke) {
        pending = invoke
        withCamera(invoke, "photoAllowed")
    }

    @Command
    fun recordVideo(invoke: Invoke) = guarded(invoke) {
        pending = invoke
        withCamera(invoke, "videoAllowed")
    }

    @Command
    fun pick(invoke: Invoke) = guarded(invoke) {
        pending = invoke
        val args = invoke.parseArgs(PickArgs::class.java)
        val request = PickVisualMediaRequest.Builder().setMediaType(mediaType(args.type)).build()
        val intent = if (several(args)) {
            picker(args.limit).createIntent(activity, request)
        } else {
            PickVisualMedia().createIntent(activity, request)
        }
        startActivityForResult(invoke, intent, "picked")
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

    /** Asks for the camera without opening it. */
    @Command
    override fun requestPermissions(invoke: Invoke) = guarded(invoke) {
        pending = invoke
        withCamera(invoke, "cameraAnswered")
    }

    @PermissionCallback
    fun cameraAnswered(invoke: Invoke) {
        if (answered(invoke)) invoke.resolve(cameraPermission())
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
     * app. Android 10 and later need no permission. Earlier versions need storage, which the app
     * declares with `[permissions] save_photos`. Declared here, in the plugin's manifest, Gradle
     * would also give every app READ_EXTERNAL_STORAGE on every version. Until the user allows it,
     * this answers no `id`, and Rust calls `allowSaving` first.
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
            invoke.resolve(JSObject())
        }
    }

    /** Asks for storage, so `save` can add to the photo library on Android 9 and earlier. */
    @Command
    fun allowSaving(invoke: Invoke) = guarded(invoke) {
        pending = invoke
        ask("storage", invoke, "storageAllowed")
    }

    @PermissionCallback
    fun storageAllowed(invoke: Invoke) {
        if (!answered(invoke)) return
        if (getPermissionState("storage") == PermissionState.GRANTED) {
            invoke.resolve(JSObject())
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
        if (answered(invoke)) whenAllowed(invoke) { openCamera(invoke, video = false) }
    }

    @PermissionCallback
    fun videoAllowed(invoke: Invoke) {
        if (answered(invoke)) whenAllowed(invoke) { openCamera(invoke, video = true) }
    }

    @ActivityCallback
    fun captured(invoke: Invoke, result: ActivityResult) = guarded(invoke) {
        val capture = remembered()
        forget()
        if (capture == null || result.resultCode != Activity.RESULT_OK || capture.file.length() == 0L) {
            capture?.file?.delete()
            done(invoke, emptyList(), emptyList())
            return@guarded
        }
        save(invoke, capture)
    }

    /**
     * The photo or video the camera took while the app was ended behind it, once. While its file is
     * empty, the camera may still be open, so it isn't forgotten yet.
     */
    @Command
    fun restored(invoke: Invoke) = guarded(invoke) {
        val capture = remembered()
        if (capture == null || capture.file.length() == 0L) {
            done(invoke, emptyList(), emptyList())
            return@guarded
        }
        forget()
        save(invoke, capture)
    }

    /**
     * Runs `callback` once the user answers for the camera, or at once when they have allowed it.
     * The camera app needs no permission of its own, but Android refuses it to an app that
     * declares CAMERA without being granted it, and `[permissions] camera` declares it. Without
     * that key, iOS has no prompt text, so both phones ask for it.
     */
    private fun withCamera(invoke: Invoke, callback: String) {
        if (!isPermissionDeclared("camera")) {
            invoke.reject(NO_CAMERA_REASON, code = "noReason")
        } else {
            ask("camera", invoke, callback)
        }
    }

    /** Runs `callback` once the user answers for the permission, or at once when they have allowed it. */
    private fun ask(alias: String, invoke: Invoke, callback: String) {
        asking = Asking(invoke, callback)
        if (getPermissionState(alias) == PermissionState.GRANTED) {
            answer()
        } else {
            requestPermissionForAlias(alias, invoke, callback)
        }
    }

    private fun answer() {
        val call = asking ?: return
        when (call.callback) {
            "photoAllowed" -> photoAllowed(call.invoke)
            "videoAllowed" -> videoAllowed(call.invoke)
            "storageAllowed" -> storageAllowed(call.invoke)
            else -> cameraAnswered(call.invoke)
        }
    }

    /** Whether this is the first answer for `invoke`. Tauri gives a call that took another's callback two. */
    private fun answered(invoke: Invoke): Boolean {
        if (asking?.invoke !== invoke) return false
        asking = null
        return true
    }

    private fun whenAllowed(invoke: Invoke, open: () -> Unit) {
        if (getPermissionState("camera") == PermissionState.GRANTED) {
            open()
        } else {
            invoke.reject(
                "The camera isn't allowed. Your user can allow it in the app's page in Settings, which native.device.openSettings() opens.",
                code = "permissionDenied"
            )
        }
    }

    private fun openCamera(invoke: Invoke, video: Boolean) = guarded(invoke) {
        val camera: String?
        val capture: Capture
        val intent = if (video) {
            val args = invoke.parseArgs(VideoArgs::class.java)
            camera = args.camera
            capture = Capture(File(folder, "${UUID.randomUUID()}.mp4"), video = true)
            Intent(MediaStore.ACTION_VIDEO_CAPTURE).apply {
                args.maxDuration?.let { putExtra(MediaStore.EXTRA_DURATION_LIMIT, it) }
            }
        } else {
            val args = invoke.parseArgs(PhotoArgs::class.java)
            camera = args.camera
            capture = Capture(File(folder, "${UUID.randomUUID()}.jpg"), video = false, args.maxSize, args.quality, args.keepLocation)
            Intent(MediaStore.ACTION_IMAGE_CAPTURE)
        }

        if (intent.resolveActivity(activity.packageManager) == null) {
            invoke.reject("This device has no camera app.", code = "unavailable")
            return@guarded
        }

        val uri = FileProvider.getUriForFile(activity, activity.packageName + ".lairport.camera", capture.file)
        intent.putExtra(MediaStore.EXTRA_OUTPUT, uri)
        intent.clipData = ClipData.newRawUri("", uri)
        intent.addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        if (camera == "front") {
            // There is no standard extra for the front camera; these are the ones camera apps read.
            intent.putExtra("android.intent.extras.CAMERA_FACING", 1)
            intent.putExtra("android.intent.extras.LENS_FACING_FRONT", 1)
            intent.putExtra("android.intent.extra.USE_FRONT_CAMERA", true)
        }

        remember(capture)
        try {
            startActivityForResult(invoke, intent, "captured")
        } catch (error: Exception) {
            forget()
            invoke.reject("The camera could not open: ${error.message}", code = "unavailable")
        }
    }

    /**
     * Writes down what the camera app was opened for, as Android may end this app behind it. An app
     * put in the background has this on disk before Android can end it.
     */
    private fun remember(capture: Capture) = record.edit().putString("capture", capture.toJson()).apply()

    private fun remembered(): Capture? = record.getString("capture", null)?.let { Capture.of(it) }

    private fun forget() = record.edit().remove("capture").apply()

    private val record get() = activity.getSharedPreferences("lairport_camera", Context.MODE_PRIVATE)

    private fun save(invoke: Invoke, capture: Capture) =
        save(invoke, listOf(capture), { if (it.video) "video.mp4" else "photo.jpg" }) { it.save() }

    private fun done(invoke: Invoke, files: List<JSObject>, failed: List<JSObject>) {
        invoke.resolve(JSObject().put("files", JSArray(files)).put("failed", JSArray(failed)))
    }

    /**
     * Runs `body`, and rejects the call when it throws, as an error that got out of a callback
     * would leave the call open, and the camera busy, until the app restarts.
     */
    private inline fun guarded(invoke: Invoke, body: () -> Unit) {
        try {
            body()
        } catch (error: Throwable) {
            if (asking?.invoke === invoke) asking = null
            invoke.reject("The camera or photo picker failed: ${error.message ?: error}", code = "unavailable")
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

/** The photo or video the camera app was opened for: where it goes, and how the page wants it. */
class Capture(
    val file: File,
    val video: Boolean,
    private val maxSize: Int? = null,
    private val quality: Double? = null,
    private val keepLocation: Boolean = false,
) {
    fun save(): Media.Saved = if (video) Media.saveVideo(file) else Media.savePhoto(file, maxSize, quality, keepLocation)

    fun toJson(): String = JSONObject()
        .put("path", file.path)
        .put("kind", if (video) "video" else "photo")
        .put("maxSize", maxSize)
        .put("quality", quality)
        .put("keepLocation", keepLocation)
        .toString()

    companion object {
        fun of(json: String): Capture = JSONObject(json).run {
            Capture(
                File(getString("path")),
                video = getString("kind") == "video",
                maxSize = if (has("maxSize")) getInt("maxSize") else null,
                quality = if (has("quality")) getDouble("quality") else null,
                keepLocation = getBoolean("keepLocation"),
            )
        }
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
