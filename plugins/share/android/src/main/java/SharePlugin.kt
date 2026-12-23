package app.lairport.share

import android.app.Activity
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.webkit.MimeTypeMap
import androidx.activity.result.ActivityResult
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

/** Shared files reach the other app through this provider, named so it can't clash with the app's own. */
class ShareFileProvider : FileProvider()

@InvokeArg
class SharedFile {
    lateinit var path: String
    lateinit var mimeType: String
}

@InvokeArg
class ShareArgs {
    var title: String? = null
    var text: String? = null
    var url: String? = null
    var files: Array<SharedFile> = arrayOf()
}

@TauriPlugin
class SharePlugin(private val activity: Activity) : Plugin(activity) {
    /** Whether the user picked an app in the open sheet, which the chooser reports by broadcast. */
    @Volatile
    private var chosen = false

    private val action get() = activity.packageName + ".lairport.share.CHOSEN"

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            chosen = true
        }
    }

    @Command
    fun share(invoke: Invoke) {
        val args = invoke.parseArgs(ShareArgs::class.java)
        val uris = args.files.map {
            FileProvider.getUriForFile(activity, activity.packageName + ".lairport.share", File(it.path))
        }
        val text = listOfNotNull(args.text, args.url).joinToString("\n").ifEmpty { null }

        val intent = when {
            uris.size > 1 -> Intent(Intent.ACTION_SEND_MULTIPLE).apply {
                putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList<Uri>(uris))
            }
            uris.size == 1 -> Intent(Intent.ACTION_SEND).apply { putExtra(Intent.EXTRA_STREAM, uris[0]) }
            else -> Intent(Intent.ACTION_SEND)
        }.apply {
            type = mimeType(args)
            text?.let { putExtra(Intent.EXTRA_TEXT, it) }
            // EXTRA_TITLE is the sheet's preview title; EXTRA_SUBJECT fills an email's subject.
            args.title?.let { putExtra(Intent.EXTRA_TITLE, it); putExtra(Intent.EXTRA_SUBJECT, it) }
            if (uris.isNotEmpty()) {
                // The chooser's preview and the receiving app both need to read the files.
                clipData = ClipData.newRawUri(null, uris[0]).apply { uris.drop(1).forEach { addItem(ClipData.Item(it)) } }
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
        }

        // FLAG_MUTABLE lets the chooser add the chosen app to the broadcast.
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
        val callback = PendingIntent.getBroadcast(activity, 0, Intent(action).setPackage(activity.packageName), flags)
        // Tauri may have rejected the last call without a word to this plugin, so its receiver may still be here.
        finish()
        ContextCompat.registerReceiver(activity.applicationContext, receiver, android.content.IntentFilter(action), ContextCompat.RECEIVER_NOT_EXPORTED)

        chosen = false
        try {
            startActivityForResult(invoke, Intent.createChooser(intent, args.title, callback.intentSender), "closed")
        } catch (error: Exception) {
            finish()
            invoke.reject("The share sheet could not open: ${error.message}", code = "unavailable")
        }
    }

    /** The sheet closed. Its result code is always \"cancelled\", so the broadcast says whether the user shared. */
    @ActivityCallback
    fun closed(invoke: Invoke, result: ActivityResult) {
        val shared = chosen
        finish()
        invoke.resolve(JSObject().put("shared", shared))
    }

    /** Android can recreate the activity behind the sheet, which drops the sheet's result. */
    override fun onDestroy(activity: AppCompatActivity) {
        finish()
    }

    private fun finish() {
        try {
            activity.applicationContext.unregisterReceiver(receiver)
        } catch (_: IllegalArgumentException) {
            // Never registered.
        }
    }

    // One type for every file, or the part they share, such as image/any for a JPEG and a PNG.
    private fun mimeType(args: ShareArgs): String {
        val types = args.files.map { it.mimeType.ifEmpty { typeByName(it.path) } }.distinct()
        return when {
            types.isEmpty() -> "text/plain"
            types.size == 1 -> types[0]
            types.map { it.substringBefore('/') }.distinct().size == 1 -> types[0].substringBefore('/') + "/*"
            else -> "*/*"
        }
    }

    private fun typeByName(path: String): String {
        val extension = File(path).extension.lowercase()
        return MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension) ?: "application/octet-stream"
    }
}
