package app.lairport.keyboard

import android.app.Activity
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import kotlin.math.max
import kotlin.math.roundToInt

@TauriPlugin
class KeyboardPlugin(private val activity: Activity) : Plugin(activity) {
    private var webView: WebView? = null
    private var open = false

    /** The keyboard's height in CSS pixels, as the page measures them. */
    private var height = 0

    // The app already resizes the WebView above the keyboard, so the page's --keyboard-inset stays
    // unset (0px) here; only iOS lays the keyboard over the page. Each layout checks the keyboard.
    override fun load(webView: WebView) {
        this.webView = webView
        webView.viewTreeObserver.addOnGlobalLayoutListener { changed(webView) }
    }

    private fun changed(webView: WebView) {
        // The root's insets, which the app's own inset handling doesn't consume.
        val insets = ViewCompat.getRootWindowInsets(webView) ?: return
        val isOpen = insets.isVisible(WindowInsetsCompat.Type.ime())
        val pixels = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom -
            insets.getInsets(WindowInsetsCompat.Type.navigationBars()).bottom
        val css = if (isOpen) (max(pixels, 0) / webView.resources.displayMetrics.density).roundToInt() else 0
        if (isOpen == open && css == height) return
        open = isOpen
        height = css
        trigger("change", JSObject().put("open", open).put("height", height))
    }

    @Command
    fun hide(invoke: Invoke) {
        activity.runOnUiThread {
            val view = webView ?: activity.window.decorView
            WindowCompat.getInsetsController(activity.window, view).hide(WindowInsetsCompat.Type.ime())
            invoke.resolve()
        }
    }

    /** Android's keyboard has no accessory bar. */
    @Command
    fun accessoryBar(invoke: Invoke) {
        invoke.resolve()
    }
}
