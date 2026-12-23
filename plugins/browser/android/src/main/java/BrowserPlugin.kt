package app.lairport.browser

import android.app.Activity
import android.net.Uri
import androidx.activity.result.ActivityResult
import androidx.appcompat.app.AppCompatActivity
import androidx.browser.customtabs.CustomTabsIntent
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class OpenArgs {
    lateinit var url: String
}

@TauriPlugin
class BrowserPlugin(private val activity: Activity) : Plugin(activity) {
    /** Whether a page is open. Tauri keeps one result callback for the plugin. */
    @Volatile
    private var busy = false

    @Command
    fun open(invoke: Invoke) {
        if (busy) {
            invoke.reject("The in-app browser is already open.", code = "busy")
            return
        }
        val args = invoke.parseArgs(OpenArgs::class.java)
        // A Custom Tab, in whichever browser supports them; without one, the default browser.
        val tab = CustomTabsIntent.Builder().setShowTitle(true).setShareState(CustomTabsIntent.SHARE_STATE_ON).build()
        tab.intent.data = Uri.parse(args.url)

        busy = true
        try {
            startActivityForResult(invoke, tab.intent, "closed")
        } catch (error: Exception) {
            busy = false
            invoke.reject("The in-app browser could not open: ${error.message}", code = "unavailable")
        }
    }

    /** The user closed the page. */
    @ActivityCallback
    fun closed(invoke: Invoke, result: ActivityResult) {
        busy = false
        invoke.resolve(JSObject())
    }

    /** Android can recreate the activity behind the page, which drops the page's result. */
    override fun onDestroy(activity: AppCompatActivity) {
        busy = false
    }
}
