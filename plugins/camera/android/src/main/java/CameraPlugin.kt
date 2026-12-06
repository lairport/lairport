package app.lairport.camera

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.Intent
import android.os.Build
import android.provider.MediaStore
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickMultipleVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.core.content.FileProvider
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

/** The camera app saves into the cache through this provider, named so it can't clash with the app's own. */
class CameraFileProvider : FileProvider()

@InvokeArg
class PhotoArgs {
    var camera: String? = null
    var maxSize: Int? = null
    var quality: Double = 0.8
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
    var quality: Double = 0.8
}

@TauriPlugin(permissions = [Permission(strings = [Manifest.permission.CAMERA], alias = "camera")])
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
        if (start(invoke)) withCamera(invoke, "photoAllowed")
    }

    @Command
    fun recordVideo(invoke: Invoke) {
        if (start(invoke)) withCamera(invoke, "videoAllowed")
    }

    @Command
    fun pick(invoke: Invoke) {
        if (!start(invoke)) return
        val args = invoke.parseArgs(PickArgs::class.java)
        val request = PickVisualMediaRequest.Builder().setMediaType(mediaType(args.type)).build()
        val intent = if (several(args)) {
            picker(args.limit).createIntent(activity, request)
        } else {
            PickVisualMedia().createIntent(activity, request)
        }
        try {
            startActivityForResult(invoke, intent, "picked")
        } catch (error: Exception) {
            fail(invoke, "The photo picker could not open: ${error.message}")
        }
    }

    @ActivityCallback
    fun picked(invoke: Invoke, result: ActivityResult) {
        val args = invoke.parseArgs(PickArgs::class.java)
        val uris = if (several(args)) {
            picker(args.limit).parseResult(result.resultCode, result.data)
        } else {
            listOfNotNull(PickVisualMedia().parseResult(result.resultCode, result.data))
        }
        // Without the system photo picker, Android 10 and earlier open a file chooser with no limit.
        save(invoke) { uris.take(args.limit ?: Int.MAX_VALUE).map { Media.save(activity, it, folder, args.maxSize, args.quality) } }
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
    fun photoTaken(invoke: Invoke, result: ActivityResult) {
        val args = invoke.parseArgs(PhotoArgs::class.java)
        captured(invoke, result) { Media.savePhoto(it, folder, args.maxSize, args.quality) }
    }

    @ActivityCallback
    fun videoRecorded(invoke: Invoke, result: ActivityResult) {
        captured(invoke, result) { Media.saveVideo(it) }
    }

    /**
     * Opens the camera once the user allows it. The camera app needs no permission of its own,
     * but Android refuses it to an app that declares CAMERA without being granted it, and
     * `[permissions] camera` declares it. Without that key, iOS has no prompt text, so both
     * phones ask for it.
     */
    private fun withCamera(invoke: Invoke, callback: String) {
        if (!isPermissionDeclared("camera")) {
            fail(invoke,
                "The camera needs a reason to show your users. Add camera = \"...\" under [permissions] in lairport.toml, then run `lairport sync` and rebuild the app."
            )
        } else if (getPermissionState("camera") == PermissionState.GRANTED) {
            if (callback == "photoAllowed") photoAllowed(invoke) else videoAllowed(invoke)
        } else {
            requestPermissionForAlias("camera", invoke, callback)
        }
    }

    private fun whenAllowed(invoke: Invoke, open: () -> Unit) {
        if (getPermissionState("camera") == PermissionState.GRANTED) {
            open()
        } else {
            done(invoke, emptyList())
        }
    }

    private fun openCamera(invoke: Invoke, video: Boolean) {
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
            fail(invoke, "This device has no camera app.")
            return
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
            fail(invoke, "The camera could not open: ${error.message}")
        }
    }

    private fun captured(invoke: Invoke, result: ActivityResult, keep: (File) -> Media.Saved) {
        val file = capture
        capture = null
        if (file == null || result.resultCode != Activity.RESULT_OK || !file.exists() || file.length() == 0L) {
            file?.delete()
            done(invoke, emptyList())
            return
        }
        save(invoke) { listOf(keep(file)) }
    }

    /** Marks the camera or picker open, or rejects the call when one already is. */
    private fun start(invoke: Invoke): Boolean {
        if (busy) {
            invoke.reject("The camera or photo picker is already open.")
            return false
        }
        busy = true
        return true
    }

    private fun done(invoke: Invoke, files: List<Media.Saved>) {
        busy = false
        invoke.resolve(saved(files))
    }

    private fun fail(invoke: Invoke, message: String) {
        busy = false
        invoke.reject(message)
    }

    /**
     * Saves off the main thread, as resizing a photo takes a moment. Catches every Throwable, as
     * an OutOfMemoryError on this thread would otherwise end the app.
     */
    private fun save(invoke: Invoke, files: () -> List<Media.Saved>) {
        worker.execute {
            try {
                done(invoke, files())
            } catch (error: Throwable) {
                fail(invoke, "The photo or video could not be saved: ${error.message ?: error}")
            }
        }
    }

    private fun saved(files: List<Media.Saved>): JSObject {
        val list = JSArray()
        for (file in files) {
            list.put(
                JSObject()
                    .put("path", file.file.absolutePath)
                    .put("name", file.name)
                    .put("mimeType", file.mimeType)
            )
        }
        return JSObject().put("files", list)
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
