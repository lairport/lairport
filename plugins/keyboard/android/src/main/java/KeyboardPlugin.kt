// SPDX-License-Identifier: MIT OR Apache-2.0

package app.lairport.keyboard

import android.app.Activity
import android.view.View
import android.webkit.WebView
import androidx.appcompat.app.AppCompatActivity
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
class KeyboardPlugin(private var activity: Activity) : Plugin(activity) {
    private var webView: WebView? = null
    private var open = false

    /** The keyboard's height in CSS pixels, as the page measures them. */
    private var height = 0

    /** How much of the page the keyboard covers, in CSS pixels. */
    private var covers = 0

    override fun load(webView: WebView) {
        this.webView = webView
        (webView.context as? Activity)?.let { activity = it }
        open = false
        height = 0
        covers = 0
        // A Lairport app resizes the WebView above the keyboard and keeps the insets to itself, so
        // each layout checks the keyboard. In other apps the keyboard may lie over the page with no
        // layout at all, so the insets do too, once any layout they cause is done.
        webView.viewTreeObserver.addOnGlobalLayoutListener { changed(webView) }
        ViewCompat.setOnApplyWindowInsetsListener(webView) { view, insets ->
            view.post { changed(webView) }
            ViewCompat.onApplyWindowInsets(view, insets)
        }
    }

    /**
     * Android can end the activity and make it again while the app runs, such as for new theme
     * colors. Tauri loads each plugin only once, so this asks it to load this one again, with the
     * WebView of the new activity.
     */
    override fun onDestroy(activity: AppCompatActivity) {
        if (activity !== this.activity) return
        webView = null
        handle?.loaded = false
    }

    private fun changed(webView: WebView) {
        // A layout of the old page can still be waiting.
        if (webView !== this.webView) return
        // The root's insets, which the app's own inset handling doesn't consume.
        val insets = ViewCompat.getRootWindowInsets(webView) ?: return
        val isOpen = insets.isVisible(WindowInsetsCompat.Type.ime())
        val keyboard = if (isOpen) insets.getInsets(WindowInsetsCompat.Type.ime()).bottom else 0
        val density = webView.resources.displayMetrics.density
        fun css(pixels: Int) = (max(pixels, 0) / density).roundToInt()

        val below = webView.rootView.height - (topInWindow(webView) + webView.height)
        val overlap = if (isOpen) css(keyboard - below) else 0
        if (overlap != covers) {
            covers = overlap
            setInset(webView)
        }

        val tall = css(keyboard - insets.getInsets(WindowInsetsCompat.Type.navigationBars()).bottom)
        if (isOpen == open && tall == height) return
        open = isOpen
        height = tall
        trigger("change", JSObject().put("open", open).put("height", height))
    }

    /**
     * Where the page's top is in the window once it stands still. A sheet slides its page up with a
     * translation, and nothing is measured again when that ends.
     */
    internal fun topInWindow(webView: WebView): Int {
        val place = IntArray(2)
        webView.getLocationInWindow(place)
        val sliding = generateSequence<View>(webView) { it.parent as? View }.sumOf { it.translationY.toDouble() }
        return place[1] - sliding.roundToInt()
    }

    private fun setInset(webView: WebView) {
        webView.evaluateJavascript("document.documentElement.style.setProperty('--keyboard-inset', '${covers}px')", null)
    }

    /** A new document starts without --keyboard-inset. Only the plugin's Rust calls this. */
    @Command
    fun pageLoaded(invoke: Invoke) {
        activity.runOnUiThread {
            webView?.let { setInset(it) }
            invoke.resolve()
        }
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
