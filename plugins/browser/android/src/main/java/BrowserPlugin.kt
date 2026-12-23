package app.lairport.browser

import android.app.Activity
import android.graphics.Color
import android.net.Uri
import androidx.activity.result.ActivityResult
import androidx.browser.customtabs.CustomTabColorSchemeParams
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

    /** `#rrggbb`. */
    var toolbarColor: String? = null
    var colorScheme: String? = null
}

@TauriPlugin
class BrowserPlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun open(invoke: Invoke) {
        val args = invoke.parseArgs(OpenArgs::class.java)
        // A Custom Tab, in whichever browser supports them; without one, the default browser.
        val builder = CustomTabsIntent.Builder().setShowTitle(true).setShareState(CustomTabsIntent.SHARE_STATE_ON)
        args.toolbarColor?.let {
            val colors = CustomTabColorSchemeParams.Builder().setToolbarColor(Color.parseColor(it)).build()
            builder.setDefaultColorSchemeParams(colors)
        }
        when (args.colorScheme) {
            "light" -> builder.setColorScheme(CustomTabsIntent.COLOR_SCHEME_LIGHT)
            "dark" -> builder.setColorScheme(CustomTabsIntent.COLOR_SCHEME_DARK)
            "system" -> builder.setColorScheme(CustomTabsIntent.COLOR_SCHEME_SYSTEM)
        }
        val tab = builder.build()
        tab.intent.data = Uri.parse(args.url)

        try {
            startActivityForResult(invoke, tab.intent, "closed")
        } catch (error: Exception) {
            invoke.reject("The in-app browser could not open: ${error.message}", code = "unavailable")
        }
    }

    /** The user closed the page. */
    @ActivityCallback
    fun closed(invoke: Invoke, result: ActivityResult) {
        invoke.resolve(JSObject())
    }
}
